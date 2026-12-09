//! 应用共享状态与后台任务上下文。

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use potato_core::{AppError, AppResult, rules::ExamStatus};
use potato_db::repos;
use potato_entity::{answer_sheet, exam};
use potato_jobs::JobContext;
use potato_queue::ScoreQueue;
use potato_store::Store;
use sea_orm::{DatabaseConnection, EntityTrait};

use crate::config::AppConfig;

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
    /// 考试对外标识校验集合的占位字段，保留扩展能力。
    pub _unused: (),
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
            _unused: (),
        }
    }

    /// 写入管理端会话。
    pub async fn put_admin_session(&self, sid: &str, session: &AdminSession, ttl: Duration) -> AppResult<()> {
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
        let session: CandidateSession = serde_json::from_slice(&bytes)
            .map_err(|_| AppError::Unauthorized)?;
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
    pub async fn multi_strategy(&self, exam_model: &exam::Model) -> String {
        exam_model
            .multi_score_strategy
            .clone()
            .unwrap_or_else(|| self.config.exam.multi_score_strategy_default.clone())
    }

    /// 当前考试是否允许考生查分。
    pub async fn allow_query(&self) -> bool {
        match repos::setting::get(&self.db, "allow_query").await {
            Ok(Some(v)) => v == "true" || v == "1",
            _ => self.config.exam.allow_query_default,
        }
    }

    /// 判分任务入口：标记去重后入队。
    pub async fn enqueue_score(&self, sheet_id: i32) -> AppResult<()> {
        let key = potato_store::score_pending_key(sheet_id as i64);
        if !self
            .store
            .set_nx(&key, b"1", Duration::from_secs(600))
            .await?
        {
            return Ok(());
        }
        self.queue.enqueue(sheet_id as i64);
        Ok(())
    }

    /// 完成判分后清理去重键。
    pub async fn clear_score_pending(&self, sheet_id: i32) -> AppResult<()> {
        self.store
            .del(&potato_store::score_pending_key(sheet_id as i64))
            .await
    }
}

/// 后台任务执行上下文。
pub struct JobContextImpl {
    /// 共享状态。
    pub state: AppState,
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

    async fn advance_published(&self) -> AppResult<u64> {
        let now = chrono::Utc::now();
        let exams: Vec<exam::Model> = exam::Entity::find()
            .filter(exam::Column::Status.eq(ExamStatus::Published as i32))
            .all(&self.state.db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let mut count = 0;
        for e in exams {
            let earliest = repos::parse_rfc3339(&e.earliest_enter_at)?;
            if now >= earliest {
                repos::exam::advance_if_published(&self.state.db, e.id).await?;
                count += 1;
            }
        }
        Ok(count)
    }

    async fn settle_expired(&self) -> AppResult<u64> {
        use sea_orm::EntityTrait;
        let sheets: Vec<answer_sheet::Model> = answer_sheet::Entity::find()
            .filter(answer_sheet::Column::Status.eq(repos::sheet::SHEET_IN_PROGRESS))
            .all(&self.state.db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let mut count = 0;
        for s in sheets {
            if repos::sheet::settle_expired(&self.state.db, &s).await? {
                self.state.enqueue_score(s.id).await?;
                count += 1;
            }
        }
        Ok(count)
    }

    async fn score_pending(&self) -> AppResult<u64> {
        let sheets = repos::sheet::list_submitted(&self.state.db).await?;
        let mut count = 0;
        for s in sheets {
            let key = potato_store::score_pending_key(s.id as i64);
            if self.state.store.get(&key).await?.is_some() {
                continue;
            }
            let exam_model = exam::Entity::find_by_id(s.exam_id)
                .one(&self.state.db)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?;
            let Some(e) = exam_model else { continue };
            let strategy = self.state.multi_strategy(&e).await;
            repos::sheet::score_sheet(&self.state.db, s.id, &strategy).await?;
            self.state.clear_score_pending(s.id).await?;
            count += 1;
        }
        Ok(count)
    }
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
