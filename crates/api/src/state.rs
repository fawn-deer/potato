//! 应用共享状态与后台任务上下文。

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use potato_core::{rules::ExamStatus, AppError, AppResult};
use potato_db::{repos, RunMode};
use potato_entity::{answer_sheet, exam};
use potato_jobs::JobContext;
use potato_queue::ScoreQueue;
use potato_store::{build_config, Store, SCORE_PENDING_TTL};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use crate::config::AppConfig;

/// 阶段循环中检查租约丢失标志的间隔（每处理多少条检查一次）。
pub const LEASE_CHECK_EVERY: usize = 50;

pub use potato_jobs::StageReport;

/// 管理端会话值。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AdminSession {
    /// 自增管理员 ID。
    pub id: i32,
    /// 管理员账号。
    pub username: String,
}

/// 考生端会话值。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CandidateSession {
    /// 自增考生 ID，仅在服务端使用。
    pub candidate_id: i32,
    /// 自增考试 ID，仅在服务端使用。
    pub exam_id: i32,
    /// 答卷对外标识。
    pub attempt_id: String,
}

/// 应用共享状态。
#[derive(Clone)]
pub struct AppState {
    /// 数据库连接。
    pub db: DatabaseConnection,
    /// 会话与锁存储。
    pub store: Arc<dyn Store>,
    /// 判分队列。
    pub queue: ScoreQueue,
    /// 运行配置。
    pub config: Arc<AppConfig>,
    /// 调度器租约是否已在执行中丢失；心跳续期失败时置位。
    lease_lost: Arc<AtomicBool>,
}

impl AppState {
    /// 构造共享状态。
    pub fn new(
        db: DatabaseConnection,
        store: Arc<dyn Store>,
        queue: ScoreQueue,
        config: AppConfig,
    ) -> Self {
        Self {
            db,
            store,
            queue,
            config: Arc::new(config),
            lease_lost: Arc::new(AtomicBool::new(false)),
        }
    }

    /// 调度器租约当前是否已丢失。
    pub fn lease_lost(&self) -> bool {
        self.lease_lost.load(Ordering::SeqCst)
    }

    /// 标记调度器租约已丢失（心跳续期失败时由调度器调用）。
    pub fn mark_lease_lost(&self) {
        self.lease_lost.store(true, Ordering::SeqCst);
    }

    /// 清除租约丢失标志（每一轮调度开始时调用）。
    pub fn clear_lease_lost(&self) {
        self.lease_lost.store(false, Ordering::SeqCst);
    }

    /// 写入管理端会话。
    pub async fn put_admin_session(
        &self,
        sid: &str,
        session: &AdminSession,
        ttl: Duration,
    ) -> AppResult<()> {
        let key = potato_store::sess_admin_key(sid);
        let bytes = serde_json::to_vec(session)
            .map_err(|e| AppError::Internal(format!("会话序列化失败: {e}")))?;
        self.store.set(&key, &bytes, ttl).await
    }

    /// 读取管理端会话。
    pub async fn get_admin_session(&self, sid: &str) -> AppResult<Option<AdminSession>> {
        let key = potato_store::sess_admin_key(sid);
        match self.store.get(&key).await? {
            Some(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| AppError::Unauthorized),
            None => Ok(None),
        }
    }

    /// 删除管理端会话。
    pub async fn del_admin_session(&self, sid: &str) -> AppResult<()> {
        self.store.del(&potato_store::sess_admin_key(sid)).await
    }

    /// 写入考生会话并覆盖当前会话键，实现单设备互踢。
    pub async fn put_candidate_session(
        &self,
        sid: &str,
        session: &CandidateSession,
        ttl: Duration,
    ) -> AppResult<()> {
        let bytes = serde_json::to_vec(session)
            .map_err(|e| AppError::Internal(format!("会话序列化失败: {e}")))?;
        self.store
            .set(&potato_store::sess_cand_key(sid), &bytes, ttl)
            .await?;
        self.store
            .set(
                &potato_store::sess_cur_key(session.candidate_id as i64),
                sid.as_bytes(),
                ttl,
            )
            .await
    }

    /// 读取考生会话；校验 sid 与当前会话键是否一致。
    pub async fn get_candidate_session(&self, sid: &str) -> AppResult<CandidateSession> {
        let bytes = self
            .store
            .get(&potato_store::sess_cand_key(sid))
            .await?
            .ok_or(AppError::Unauthorized)?;
        let session: CandidateSession =
            serde_json::from_slice(&bytes).map_err(|_| AppError::Unauthorized)?;
        let current = self
            .store
            .get(&potato_store::sess_cur_key(session.candidate_id as i64))
            .await?;
        match current {
            Some(v) if v == sid.as_bytes() => Ok(session),
            Some(_) => Err(AppError::OtherDevice),
            None => Err(AppError::Unauthorized),
        }
    }

    /// 当前考试的多选判分策略字符串。
    pub async fn multi_strategy(
        &self,
        exam_model: &exam::Model,
    ) -> potato_entity::enums::MultiScoreStrategy {
        match exam_model.multi_score_strategy {
            Some(s) => s,
            None => match repos::setting::get_multi_score_strategy(&self.db).await {
                Ok(s) if s == "partial" => potato_entity::enums::MultiScoreStrategy::Partial,
                _ => potato_entity::enums::MultiScoreStrategy::NoPartial,
            },
        }
    }

    /// 当前考试是否允许考生查分。
    pub async fn allow_query(&self) -> bool {
        repos::setting::get_allow_query(&self.db)
            .await
            .unwrap_or(repos::setting::DEFAULT_ALLOW_QUERY)
    }

    /// 判分任务入口：标记去重后入队。
    ///
    /// 队列满时不静默丢弃：立即删除去重键，让调度器的兜底扫描能在下一轮接手。
    pub async fn enqueue_score(&self, sheet_id: i32) -> AppResult<()> {
        let key = potato_store::score_pending_key(sheet_id as i64);
        if !self.store.set_nx(&key, b"1", SCORE_PENDING_TTL).await? {
            return Ok(());
        }
        if !self.queue.try_enqueue(sheet_id as i64) {
            self.store.del(&key).await?;
            tracing::warn!(sheet_id, "判分队列已满，等待调度器兜底");
        }
        Ok(())
    }

    /// 完成判分后清理去重键。
    pub async fn clear_score_pending(&self, sheet_id: i32) -> AppResult<()> {
        self.store
            .del(&potato_store::score_pending_key(sheet_id as i64))
            .await
    }
}

/// 按考试读取多选判分策略：考试级非空优先，否则回退全局配置。
///
/// 调度器、进程内 worker 与 `job score` 三处判分入口共用本函数，
/// 避免任何一处直读全局策略而忽略考试级设置。
pub async fn exam_multi_strategy(db: &DatabaseConnection, exam_id: i32) -> AppResult<String> {
    let model = exam::Entity::find_by_id(exam_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound(format!("考试 {exam_id} 不存在")))?;
    match model.multi_score_strategy {
        Some(s) => Ok(s.as_str().to_owned()),
        None => repos::setting::get_multi_score_strategy(db).await,
    }
}

/// 单张答卷的判分结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScoreOutcome {
    /// 判分成功：已出分或转待阅卷。
    Graded,
    /// 无需处理：已被并发处理，或仍在进程内队列里。
    Skipped,
    /// 判分失败：错误已计入 `score_attempts`，等待下一轮重试。
    Failed,
}

/// 按答卷所属考试的策略判分一张待判分答卷，并回查落库结果。
///
/// `repos::sheet::score_sheet` 把判分错误计入 `score_attempts` 后返回 `Ok(())`，
/// 因此这里必须回查状态，才能把「判分失败」与「判分成功」区分开。
/// 进程内 worker 与调度器共用本函数；调用方负责清理去重键与计数隔离。
pub async fn score_sheet_once(
    db: &DatabaseConnection,
    sheet: &answer_sheet::Model,
) -> AppResult<ScoreOutcome> {
    let strategy = exam_multi_strategy(db, sheet.exam_id).await?;
    repos::sheet::score_sheet(db, sheet.id, &strategy).await?;
    let after = answer_sheet::Entity::find_by_id(sheet.id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(match after {
        Some(model) if model.status == potato_entity::enums::SheetStatus::Submitted => {
            if model.score_attempts > 0 {
                tracing::warn!(
                    sheet_id = sheet.id,
                    attempts = model.score_attempts,
                    error = ?model.score_error,
                    "判分失败，已计入尝试次数"
                );
                ScoreOutcome::Failed
            } else {
                ScoreOutcome::Skipped
            }
        }
        Some(_) => ScoreOutcome::Graded,
        None => ScoreOutcome::Skipped,
    })
}

/// 后台任务执行上下文。
pub struct JobContextImpl {
    /// 共享状态。
    pub state: AppState,
}

impl JobContextImpl {
    /// 构造任务上下文。
    pub fn new(state: AppState) -> Self {
        Self { state }
    }

    /// 判分单张已交卷答卷。
    ///
    /// 去重键存在说明该答卷已在进程内队列中，交给 worker 处理。
    async fn score_one(&self, sheet: &answer_sheet::Model) -> AppResult<ScoreOutcome> {
        let key = potato_store::score_pending_key(sheet.id as i64);
        if self.state.store.get(&key).await?.is_some() {
            return Ok(ScoreOutcome::Skipped);
        }
        let outcome = score_sheet_once(&self.state.db, sheet).await?;
        self.state.clear_score_pending(sheet.id).await?;
        Ok(outcome)
    }
}

#[async_trait]
impl JobContext for JobContextImpl {
    async fn acquire_lock(&self, key: &str, token: &[u8], ttl: Duration) -> AppResult<bool> {
        self.state.store.set_nx(key, token, ttl).await
    }

    async fn renew_lock(&self, key: &str, token: &[u8], ttl: Duration) -> AppResult<bool> {
        self.state.store.renew_if_equal(key, token, ttl).await
    }

    async fn release_lock(&self, key: &str, token: &[u8]) -> AppResult<()> {
        self.state.store.del_if_equal(key, token).await
    }

    fn lease_lost(&self) -> bool {
        self.state.lease_lost()
    }

    fn mark_lease_lost(&self) {
        self.state.mark_lease_lost();
    }

    async fn advance_published(&self) -> AppResult<StageReport> {
        // 每轮开始时清除上一轮残留的租约丢失标志。
        self.state.clear_lease_lost();
        let now = chrono::Utc::now();
        let exams: Vec<exam::Model> = exam::Entity::find()
            .filter(exam::Column::Status.eq(ExamStatus::Published as i32))
            .all(&self.state.db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let mut report = StageReport::default();
        for e in exams {
            let earliest = match repos::parse_rfc3339(&e.earliest_enter_at) {
                Ok(v) => v,
                Err(err) => {
                    report.failed += 1;
                    tracing::error!(
                        exam_id = e.id,
                        earliest_enter_at = %e.earliest_enter_at,
                        error = %err,
                        "最早进入时间非法，跳过状态推进"
                    );
                    continue;
                }
            };
            if now < earliest {
                report.skipped += 1;
                continue;
            }
            match repos::exam::advance_if_published_counted(&self.state.db, e.id).await {
                // 累加真实受影响行数，重复推进不会虚增计数。
                Ok(rows) => report.ok += rows,
                Err(err) => {
                    report.failed += 1;
                    tracing::error!(exam_id = e.id, error = %err, "考试状态推进失败");
                }
            }
        }
        Ok(report)
    }

    async fn settle_expired(&self) -> AppResult<StageReport> {
        let sheets = repos::sheet::list_in_progress(&self.state.db).await?;
        let mut report = StageReport::default();
        for (idx, s) in sheets.iter().enumerate() {
            if idx % LEASE_CHECK_EVERY == 0 && self.state.lease_lost() {
                tracing::warn!(processed = idx, "租约已丢失，提前结束超时结算阶段");
                break;
            }
            // 开始时间非法属于坏数据：逐条计失败，不影响其余答卷。
            if let Err(err) = repos::parse_rfc3339(&s.started_at) {
                report.failed += 1;
                tracing::error!(
                    sheet_id = s.id,
                    exam_id = s.exam_id,
                    started_at = %s.started_at,
                    error = %err,
                    "答卷开始时间非法，跳过超时结算"
                );
                continue;
            }
            match repos::sheet::settle_expired(&self.state.db, s).await {
                Ok(true) => {
                    report.ok += 1;
                    if let Err(err) = self.state.enqueue_score(s.id).await {
                        // 结算已落库，入队失败由调度器兜底，不影响结算计数。
                        tracing::error!(sheet_id = s.id, error = %err, "超时结算后入队失败");
                    }
                }
                Ok(false) => report.skipped += 1,
                Err(err) => {
                    report.failed += 1;
                    tracing::error!(sheet_id = s.id, exam_id = s.exam_id, error = %err, "超时结算失败");
                }
            }
        }
        Ok(report)
    }

    async fn score_pending(&self) -> AppResult<StageReport> {
        let sheets = repos::sheet::list_submitted(&self.state.db).await?;
        let mut report = StageReport::default();
        for (idx, s) in sheets.iter().enumerate() {
            if idx % LEASE_CHECK_EVERY == 0 && self.state.lease_lost() {
                tracing::warn!(processed = idx, "租约已丢失，提前结束判分阶段");
                break;
            }
            match self.score_one(s).await {
                Ok(ScoreOutcome::Graded) => report.ok += 1,
                Ok(ScoreOutcome::Skipped) => report.skipped += 1,
                Ok(ScoreOutcome::Failed) => report.failed += 1,
                Err(err) => {
                    report.failed += 1;
                    tracing::error!(sheet_id = s.id, exam_id = s.exam_id, error = %err, "答卷判分失败");
                }
            }
        }
        Ok(report)
    }
}

/// 静态校验运行配置，返回全部错误；空列表表示通过。
///
/// 纯函数：不建立任何网络连接，可在单元测试与 `job check-config` 中直接调用。
pub fn validate_config(cfg: &AppConfig) -> Vec<String> {
    let mut errors = Vec::new();

    // server.listen 必须是可解析的 host:port。
    let listen = cfg.server.listen.trim();
    if listen.parse::<SocketAddr>().is_err() {
        errors.push(format!("server.listen 不是合法的 host:port: {listen}"));
    }

    // public_base_url 允许留空；非空时必须是 http(s) 绝对地址。
    let base = cfg.server.public_base_url.trim();
    if !base.is_empty() {
        let scheme_ok = base.starts_with("http://") || base.starts_with("https://");
        let host = base.split_once("://").map(|(_, rest)| rest).unwrap_or("");
        let host_ok = !host.is_empty() && !host.starts_with('/');
        if !scheme_ok || !host_ok || base.chars().any(char::is_whitespace) {
            errors.push(format!(
                "server.public_base_url 必须是 http:// 或 https:// 开头的绝对地址: {}",
                cfg.server.public_base_url
            ));
        }
    }

    // database.dsn 只接受已知协议前缀。
    let dsn = cfg.database.dsn.trim();
    match dsn
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase())
    {
        Some(scheme)
            if matches!(
                scheme.as_str(),
                "sqlite" | "postgres" | "postgresql" | "mysql"
            ) => {}
        Some(scheme) => errors.push(format!(
            "database.dsn 协议不受支持: {scheme}（仅允许 sqlite / postgres / postgresql / mysql）"
        )),
        None => errors.push(format!("database.dsn 缺少协议前缀: {dsn}")),
    }

    // Redis：非空时校验连接串与库号范围，仅做静态解析，不连接。
    let redis_url = cfg.redis.url.trim();
    if !redis_url.is_empty() {
        let scheme = redis_url
            .split_once("://")
            .map(|(scheme, _)| scheme.to_ascii_lowercase());
        if !matches!(
            scheme.as_deref(),
            Some("redis" | "rediss" | "redis-sentinel" | "redis-cluster")
        ) {
            errors.push(format!(
                "redis.url 协议不受支持: {redis_url}（应为 redis:// 或 rediss:// 或 redis-sentinel:// 或 redis-cluster://）"
            ));
        }
        if let Err(e) = build_config(redis_url, cfg.redis.database) {
            errors.push(format!("redis.url 非法: {e}"));
        }
        if let Some(db) = cfg.redis.database {
            if db > 15 {
                errors.push(format!("redis.database 超出范围 0-15: {db}"));
            }
        }
    }

    // cluster 模式：禁止 SQLite，必须配置 Redis。
    if cfg.mode.mode == RunMode::Cluster {
        if dsn.to_ascii_lowercase().starts_with("sqlite:") {
            errors.push("cluster 模式禁止使用 SQLite".to_owned());
        }
        if redis_url.is_empty() {
            errors.push("cluster 模式必须配置 Redis 地址（redis.url）".to_owned());
        }
    }

    errors
}

/// 路径参数校验：禁止考生端出现自增 ID。
pub fn reject_internal_id(s: &str) -> AppResult<()> {
    if s.parse::<i64>().is_ok() {
        return Err(AppError::NotFound("资源不存在".into()));
    }
    Ok(())
}

/// 校验 ULID 格式。
pub fn require_ulid(s: &str) -> AppResult<()> {
    if !repos::is_valid_ulid(s) {
        return Err(AppError::NotFound("资源不存在".into()));
    }
    Ok(())
}

/// 去重辅助（供导入和复制使用）。
pub fn dedup<T: Eq + std::hash::Hash + Clone>(items: Vec<T>) -> Vec<T> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|x| seen.insert(x.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use potato_core::sampling::{Difficulty, FrozenOption, FrozenQuestion, QuestionType};
    use potato_db::DbConn;
    use potato_entity::answer_item;
    use potato_entity::enums::{MultiScoreStrategy, SheetStatus, SubmitType};
    use potato_entity::exam_candidate;
    use potato_store::MemoryStore;
    use sea_orm::{ActiveModelTrait, ActiveValue::Set};

    /// 串行化使用全局 `MemoryStore` 的测试。
    static STORE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// 建一个完成迁移的内存库并返回共享状态。
    ///
    /// `MemoryStore` 的键值表是进程级全局的，这里串行化并清空，避免并行测试
    /// 因答卷 ID 相同而互相看到对方的判分去重键。
    async fn test_state() -> (AppState, tokio::sync::MutexGuard<'static, ()>) {
        test_state_with_queue(16).await
    }

    async fn test_state_with_queue(
        capacity: usize,
    ) -> (AppState, tokio::sync::MutexGuard<'static, ()>) {
        let guard = STORE_LOCK.lock().await;
        let db = DbConn::connect_with_mode(RunMode::Standalone, "sqlite::memory:", false, false)
            .await
            .expect("连接内存库");
        db.migrate().await.expect("执行迁移");
        let store = MemoryStore::new();
        store.clear().await;
        (
            AppState::new(
                db.conn.clone(),
                Arc::new(store),
                ScoreQueue::new(capacity),
                AppConfig::default(),
            ),
            guard,
        )
    }

    async fn create_exam(state: &AppState, strategy: Option<MultiScoreStrategy>) -> exam::Model {
        let paper = repos::paper::create(&state.db, "单元测试卷", 10000)
            .await
            .expect("建试卷");
        let now = chrono::Utc::now();
        repos::exam::create(
            &state.db,
            repos::exam::NewExam {
                name: "策略测试考试".to_owned(),
                session_name: "第 1 场".to_owned(),
                paper_id: paper.id,
                earliest_enter_at: (now - chrono::Duration::hours(1)).to_rfc3339(),
                latest_enter_at: (now + chrono::Duration::hours(1)).to_rfc3339(),
                duration_minutes: 60,
                notice: None,
                pass_score_x100: 6000,
                unified_password_hash: "unused".to_owned(),
                multi_score_strategy: strategy,
            },
        )
        .await
        .expect("建考试")
    }

    async fn add_candidate(state: &AppState, exam_id: i32, account: &str) -> exam_candidate::Model {
        repos::exam::add_candidate(&state.db, exam_id, "考生", account, None)
            .await
            .expect("加名单")
    }

    fn multi_snapshot(score_x100: i64) -> FrozenQuestion {
        FrozenQuestion {
            public_id: repos::new_ulid(),
            question_id: None,
            qtype: QuestionType::Multiple,
            stem: "多选题题干".to_owned(),
            options: ["A", "B", "C", "D"]
                .iter()
                .map(|label| FrozenOption {
                    label: (*label).to_owned(),
                    content: format!("选项 {label}"),
                    is_correct: *label != "D",
                })
                .collect(),
            answer: vec!["A".to_owned(), "B".to_owned(), "C".to_owned()],
            analysis: String::new(),
            score_x100,
            difficulty: Difficulty::Easy,
        }
    }

    fn radio_snapshot(score_x100: i64) -> FrozenQuestion {
        FrozenQuestion {
            public_id: repos::new_ulid(),
            question_id: None,
            qtype: QuestionType::Radio,
            stem: "单选题题干".to_owned(),
            options: ["A", "B"]
                .iter()
                .map(|label| FrozenOption {
                    label: (*label).to_owned(),
                    content: format!("选项 {label}"),
                    is_correct: *label == "A",
                })
                .collect(),
            answer: vec!["A".to_owned()],
            analysis: String::new(),
            score_x100,
            difficulty: Difficulty::Easy,
        }
    }

    async fn insert_sheet(
        state: &AppState,
        exam_id: i32,
        candidate_id: i32,
        status: SheetStatus,
        started_at: &str,
        items: &[(FrozenQuestion, Option<String>)],
    ) -> answer_sheet::Model {
        let submitted = status != SheetStatus::InProgress;
        let now = chrono::Utc::now().to_rfc3339();
        let sheet = answer_sheet::ActiveModel {
            public_id: Set(repos::new_ulid()),
            exam_id: Set(exam_id),
            candidate_id: Set(candidate_id),
            paper_snapshot: Set("[]".to_owned()),
            started_at: Set(started_at.to_owned()),
            submit_at: Set(submitted.then_some(now)),
            submit_type: Set(submitted.then_some(SubmitType::Manual)),
            objective_score_x100: Set(0),
            subjective_score_x100: Set(0),
            total_score_x100: Set(0),
            is_pass: Set(None),
            status: Set(status),
            score_attempts: Set(0),
            score_error: Set(None),
            graded_at: Set(None),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .expect("建答卷");
        for (q, answer) in items {
            answer_item::ActiveModel {
                public_id: Set(repos::new_ulid()),
                sheet_id: Set(sheet.id),
                question_id: Set(q.question_id),
                question_snapshot: Set(serde_json::to_string(q).expect("序列化快照")),
                answer: Set(answer.clone()),
                score_x100: Set(None),
                is_correct: Set(None),
                graded_by: Set(None),
                graded_at: Set(None),
                comment: Set(None),
                ..Default::default()
            }
            .insert(&state.db)
            .await
            .expect("建答案项");
        }
        sheet
    }

    async fn insert_broken_item(state: &AppState, sheet_id: i32) {
        answer_item::ActiveModel {
            public_id: Set(repos::new_ulid()),
            sheet_id: Set(sheet_id),
            question_id: Set(None),
            question_snapshot: Set("{不是合法的题目快照".to_owned()),
            answer: Set(Some(r#"["A"]"#.to_owned())),
            score_x100: Set(None),
            is_correct: Set(None),
            graded_by: Set(None),
            graded_at: Set(None),
            comment: Set(None),
            ..Default::default()
        }
        .insert(&state.db)
        .await
        .expect("建非法快照作答项");
    }

    async fn reload_sheet(state: &AppState, id: i32) -> answer_sheet::Model {
        answer_sheet::Entity::find_by_id(id)
            .one(&state.db)
            .await
            .expect("查答卷")
            .expect("答卷存在")
    }

    #[test]
    fn validate_config_accepts_valid_standalone_and_cluster() {
        let mut cfg = AppConfig::default();
        assert!(
            validate_config(&cfg).is_empty(),
            "默认 standalone 配置应通过"
        );

        cfg.server.public_base_url = "https://exam.example.com".to_owned();
        cfg.redis.url = "redis://127.0.0.1:6379/3".to_owned();
        cfg.redis.database = Some(3);
        assert!(
            validate_config(&cfg).is_empty(),
            "带 Redis 与公网地址的 standalone 应通过"
        );

        cfg.mode.mode = RunMode::Cluster;
        cfg.database.dsn = "postgres://user:pass@localhost:5432/exam".to_owned();
        assert!(validate_config(&cfg).is_empty(), "合法 cluster 配置应通过");
    }

    #[test]
    fn validate_config_reports_invalid_listen_and_public_url() {
        let mut cfg = AppConfig::default();
        cfg.server.listen = "not-an-address".to_owned();
        cfg.server.public_base_url = "example.com".to_owned();
        let errors = validate_config(&cfg);
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(errors.iter().any(|e| e.contains("server.listen")));
        assert!(errors.iter().any(|e| e.contains("public_base_url")));

        cfg.server.public_base_url = "http://".to_owned();
        let errors = validate_config(&cfg);
        assert!(
            errors.iter().any(|e| e.contains("public_base_url")),
            "缺少主机名的地址应被拒绝: {errors:?}"
        );
    }

    #[test]
    fn validate_config_reports_invalid_redis_and_database() {
        let mut cfg = AppConfig::default();
        cfg.redis.url = "http://127.0.0.1:6379".to_owned();
        cfg.redis.database = Some(99);
        cfg.database.dsn = "oracle://localhost/x".to_owned();
        let errors = validate_config(&cfg);
        assert!(errors.iter().any(|e| e.contains("redis.url")), "{errors:?}");
        assert!(
            errors.iter().any(|e| e.contains("redis.database")),
            "{errors:?}"
        );
        assert!(
            errors.iter().any(|e| e.contains("database.dsn")),
            "{errors:?}"
        );

        let mut dsn_without_scheme = AppConfig::default();
        dsn_without_scheme.database.dsn = "/tmp/exam.db".to_owned();
        let errors = validate_config(&dsn_without_scheme);
        assert!(
            errors.iter().any(|e| e.contains("database.dsn")),
            "{errors:?}"
        );
    }

    #[test]
    fn validate_config_rejects_cluster_without_redis_or_with_sqlite() {
        let mut cfg = AppConfig::default();
        cfg.mode.mode = RunMode::Cluster;
        let errors = validate_config(&cfg);
        assert!(errors.len() >= 2, "{errors:?}");
        assert!(errors.iter().any(|e| e.contains("SQLite")), "{errors:?}");
        assert!(errors.iter().any(|e| e.contains("Redis")), "{errors:?}");
    }

    #[tokio::test]
    async fn exam_strategy_prefers_exam_level_then_global() {
        let (state, _guard) = test_state().await;
        repos::setting::set(&state.db, "multi_score_strategy", "no_partial")
            .await
            .expect("写全局策略");
        let partial_exam = create_exam(&state, Some(MultiScoreStrategy::Partial)).await;
        assert_eq!(
            exam_multi_strategy(&state.db, partial_exam.id)
                .await
                .unwrap(),
            "partial",
            "考试级策略优先于全局 no_partial"
        );

        let inherit_exam = create_exam(&state, None).await;
        assert_eq!(
            exam_multi_strategy(&state.db, inherit_exam.id)
                .await
                .unwrap(),
            "no_partial",
            "考试级为空时回退全局"
        );

        repos::setting::set(&state.db, "multi_score_strategy", "partial")
            .await
            .expect("改全局策略");
        assert_eq!(
            exam_multi_strategy(&state.db, inherit_exam.id)
                .await
                .unwrap(),
            "partial",
            "全局策略变化后跟随"
        );

        assert!(
            exam_multi_strategy(&state.db, 999_999).await.is_err(),
            "考试不存在应报错"
        );
    }

    #[tokio::test]
    async fn score_pending_uses_exam_level_partial_strategy() {
        let (state, _guard) = test_state().await;
        repos::setting::set(&state.db, "multi_score_strategy", "no_partial")
            .await
            .expect("写全局策略");
        let exam = create_exam(&state, Some(MultiScoreStrategy::Partial)).await;
        let candidate = add_candidate(&state, exam.id, "A001").await;
        let sheet = insert_sheet(
            &state,
            exam.id,
            candidate.id,
            SheetStatus::Submitted,
            &chrono::Utc::now().to_rfc3339(),
            &[(multi_snapshot(10000), Some(r#"["A","B"]"#.to_owned()))],
        )
        .await;

        let report = JobContextImpl::new(state.clone())
            .score_pending()
            .await
            .expect("判分阶段");
        assert_eq!(report.ok, 1);
        assert_eq!(report.failed, 0);

        let got = reload_sheet(&state, sheet.id).await;
        assert_eq!(got.status, SheetStatus::Graded);
        assert_eq!(
            got.objective_score_x100, 5000,
            "考试级 partial 策略下少选应得一半分（50%），而不是 0"
        );
    }

    #[tokio::test]
    async fn score_pending_isolates_broken_snapshot() {
        let (state, _guard) = test_state().await;
        let exam = create_exam(&state, None).await;
        let bad_candidate = add_candidate(&state, exam.id, "B001").await;
        let good_candidate = add_candidate(&state, exam.id, "B002").await;
        let bad_sheet = insert_sheet(
            &state,
            exam.id,
            bad_candidate.id,
            SheetStatus::Submitted,
            &chrono::Utc::now().to_rfc3339(),
            &[],
        )
        .await;
        insert_broken_item(&state, bad_sheet.id).await;
        let good_sheet = insert_sheet(
            &state,
            exam.id,
            good_candidate.id,
            SheetStatus::Submitted,
            &chrono::Utc::now().to_rfc3339(),
            &[(radio_snapshot(10000), Some(r#"["A"]"#.to_owned()))],
        )
        .await;

        let report = JobContextImpl::new(state.clone())
            .score_pending()
            .await
            .expect("判分阶段");
        assert_eq!(report.ok, 1, "好卷应成功");
        assert_eq!(report.failed, 1, "坏卷应计失败但不中断整轮");

        let bad = reload_sheet(&state, bad_sheet.id).await;
        assert_eq!(bad.status, SheetStatus::Submitted, "坏卷保持待判分以便重试");
        assert_eq!(bad.score_attempts, 1);
        let good = reload_sheet(&state, good_sheet.id).await;
        assert_eq!(good.status, SheetStatus::Graded);
        assert_eq!(good.objective_score_x100, 10000);
    }

    #[tokio::test]
    async fn settle_expired_isolates_broken_started_at() {
        let (state, _guard) = test_state().await;
        let exam = create_exam(&state, None).await;
        let bad_candidate = add_candidate(&state, exam.id, "C001").await;
        let good_candidate = add_candidate(&state, exam.id, "C002").await;
        let bad_sheet = insert_sheet(
            &state,
            exam.id,
            bad_candidate.id,
            SheetStatus::InProgress,
            "不是时间",
            &[],
        )
        .await;
        let old = chrono::Utc::now() - chrono::Duration::hours(3);
        let good_sheet = insert_sheet(
            &state,
            exam.id,
            good_candidate.id,
            SheetStatus::InProgress,
            &old.to_rfc3339(),
            &[],
        )
        .await;

        let report = JobContextImpl::new(state.clone())
            .settle_expired()
            .await
            .expect("结算阶段");
        assert_eq!(report.ok, 1, "真超时答卷应结算");
        assert_eq!(report.failed, 1, "坏 started_at 应计失败");
        assert_eq!(
            reload_sheet(&state, bad_sheet.id).await.status,
            SheetStatus::InProgress
        );
        assert_eq!(
            reload_sheet(&state, good_sheet.id).await.status,
            SheetStatus::Submitted
        );
    }

    #[tokio::test]
    async fn score_pending_stops_when_lease_lost() {
        let (state, _guard) = test_state().await;
        let exam = create_exam(&state, None).await;
        let candidate = add_candidate(&state, exam.id, "D001").await;
        let sheet = insert_sheet(
            &state,
            exam.id,
            candidate.id,
            SheetStatus::Submitted,
            &chrono::Utc::now().to_rfc3339(),
            &[(radio_snapshot(10000), Some(r#"["A"]"#.to_owned()))],
        )
        .await;

        state.mark_lease_lost();
        let report = JobContextImpl::new(state.clone())
            .score_pending()
            .await
            .expect("判分阶段");
        assert_eq!(report.ok, 0, "租约丢失后不再处理新答卷");
        assert_eq!(
            reload_sheet(&state, sheet.id).await.status,
            SheetStatus::Submitted
        );
    }

    #[tokio::test]
    async fn enqueue_score_releases_key_when_queue_full() {
        let (state, _guard) = test_state_with_queue(1).await;
        state.enqueue_score(1).await.expect("第一次入队");
        state.enqueue_score(2).await.expect("第二次入队");
        assert_eq!(state.queue.stats().dropped, 1, "队列满应计数丢弃");
        assert!(
            state
                .store
                .get(&potato_store::score_pending_key(2))
                .await
                .unwrap()
                .is_none(),
            "队列满时必须立即删除去重键，不能等 10 分钟"
        );
        assert!(
            state
                .store
                .get(&potato_store::score_pending_key(1))
                .await
                .unwrap()
                .is_some(),
            "已入队条目的去重键应保留"
        );
    }
}
