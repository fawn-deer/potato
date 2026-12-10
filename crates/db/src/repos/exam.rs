//! 考试场次与名单仓储。

use potato_core::{AppError, AppResult};
use potato_entity::enums::{ExamStatus, MultiScoreStrategy, RecordStatus};
use potato_entity::{exam, exam_candidate};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, Condition, DatabaseConnection, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, TransactionTrait,
};

use super::{map_err, new_ulid, now_rfc3339, pagination, parse_rfc3339};

#[derive(Debug, Clone, Default)]
pub struct ExamFilter {
    /// 搜索关键词。
    pub kw: Option<String>,
}

pub async fn list(
    db: &DatabaseConnection,
    filter: ExamFilter,
    page: u64,
    page_size: u64,
) -> AppResult<(Vec<exam::Model>, u64)> {
    let (page, page_size, _offset) = pagination(page, page_size, 10, &[10, 20, 50]);
    let mut q = exam::Entity::find();
    if let Some(kw) = filter.kw.as_deref().filter(|s| !s.is_empty()) {
        q = q.filter(
            Condition::any()
                .add(exam::Column::Name.contains(kw))
                .add(exam::Column::SessionName.contains(kw)),
        );
    }
    let total = q.clone().count(db).await.map_err(map_err)?;
    let page = super::clamp_page(page, total, page_size);
    let offset = (page - 1) * page_size;
    let items = q
        .order_by_desc(exam::Column::CreatedAt)
        .limit(page_size)
        .offset(offset)
        .all(db)
        .await
        .map_err(map_err)?;
    Ok((items, total))
}

pub async fn find_by_id(db: &DatabaseConnection, id: i32) -> AppResult<Option<exam::Model>> {
    exam::Entity::find_by_id(id).one(db).await.map_err(map_err)
}

pub async fn find_by_public_id(
    db: &DatabaseConnection,
    public_id: &str,
) -> AppResult<Option<exam::Model>> {
    exam::Entity::find()
        .filter(exam::Column::PublicId.eq(public_id))
        .one(db)
        .await
        .map_err(map_err)
}

/// 试卷是否被任何考试引用（发布锁定用）。
pub async fn is_paper_referenced<C>(db: &C, paper_id: i32) -> AppResult<bool>
where
    C: sea_orm::ConnectionTrait,
{
    let n = exam::Entity::find()
        .filter(exam::Column::PaperId.eq(paper_id))
        .count(db)
        .await
        .map_err(map_err)?;
    Ok(n > 0)
}

#[derive(Debug, Clone)]
pub struct NewExam {
    /// 名称。
    pub name: String,
    /// 场次名称。
    pub session_name: String,
    /// 试卷自增 ID。
    pub paper_id: i32,
    /// 最早进入时间，RFC3339 字符串。
    pub earliest_enter_at: String,
    /// 最晚进入时间，RFC3339 字符串。
    pub latest_enter_at: String,
    /// 考试时长，单位分钟。
    pub duration_minutes: i64,
    /// 补充说明文本。
    pub notice: Option<String>,
    /// 及格线，单位百分之一分。
    pub pass_score_x100: i64,
    /// 本场统一口令 argon2 哈希。
    pub unified_password_hash: String,
    /// 多选判分策略字符串。
    pub multi_score_strategy: Option<MultiScoreStrategy>,
}

pub async fn create(db: &DatabaseConnection, new: NewExam) -> AppResult<exam::Model> {
    if new.name.trim().is_empty() || new.session_name.trim().is_empty() {
        return Err(AppError::BadRequest("考试名称与场次不能为空".into()));
    }
    parse_rfc3339(&new.earliest_enter_at)?;
    parse_rfc3339(&new.latest_enter_at)?;
    if new.duration_minutes <= 0 {
        return Err(AppError::BadRequest("考试时长必须大于 0".into()));
    }
    if new.pass_score_x100 < 0 {
        return Err(AppError::BadRequest("及格线不能为负".into()));
    }
    let now = now_rfc3339();
    let active = exam::ActiveModel {
        public_id: Set(new_ulid()),
        name: Set(new.name.trim().to_owned()),
        session_name: Set(new.session_name.trim().to_owned()),
        paper_id: Set(new.paper_id),
        earliest_enter_at: Set(new.earliest_enter_at),
        latest_enter_at: Set(new.latest_enter_at),
        duration_minutes: Set(new.duration_minutes),
        notice: Set(new.notice),
        pass_score_x100: Set(new.pass_score_x100),
        unified_password_hash: Set(new.unified_password_hash),
        multi_score_strategy: Set(new.multi_score_strategy),
        paper_template: Set(None),
        status: Set(ExamStatus::Draft),
        created_at: Set(now.clone()),
        updated_at: Set(now),
        ..Default::default()
    };
    active.insert(db).await.map_err(map_err)
}

/// 更新考试（草稿可改 paper_id；已开始禁止换卷与改关键字段）。
#[derive(Debug, Clone, Default)]
pub struct ExamPatch {
    pub name: Option<String>,
    /// 场次名称。
    pub session_name: Option<String>,
    /// 试卷自增 ID。
    pub paper_id: Option<i32>,
    /// 最早进入时间，RFC3339 字符串。
    pub earliest_enter_at: Option<String>,
    /// 最晚进入时间，RFC3339 字符串。
    pub latest_enter_at: Option<String>,
    /// 考试时长，单位分钟。
    pub duration_minutes: Option<i64>,
    /// 补充说明文本。
    pub notice: Option<Option<String>>,
    /// 及格线，单位百分之一分。
    pub pass_score_x100: Option<i64>,
    /// 本场统一口令 argon2 哈希。
    pub unified_password_hash: Option<String>,
    /// 多选判分策略字符串。
    pub multi_score_strategy: Option<Option<MultiScoreStrategy>>,
}

pub async fn update(
    db: &DatabaseConnection,
    id: i32,
    patch: ExamPatch,
) -> AppResult<exam::Model> {
    let model = find_by_id(db, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("考试 {id} 不存在")))?;
    let started = model.status >= ExamStatus::Ongoing;
    if started {
        if let Some(pid) = patch.paper_id {
            if pid != model.paper_id {
                return Err(AppError::Conflict("考试已开始，卷面已冻结，不能更换试卷".into()));
            }
        }
    }
    let mut active: exam::ActiveModel = model.into();
    if let Some(v) = patch.name {
        active.name = Set(v);
    }
    if let Some(v) = patch.session_name {
        active.session_name = Set(v);
    }
    if let Some(v) = patch.paper_id {
        active.paper_id = Set(v);
    }
    if let Some(v) = patch.earliest_enter_at {
        parse_rfc3339(&v)?;
        active.earliest_enter_at = Set(v);
    }
    if let Some(v) = patch.latest_enter_at {
        parse_rfc3339(&v)?;
        active.latest_enter_at = Set(v);
    }
    if let Some(v) = patch.duration_minutes {
        if v <= 0 {
            return Err(AppError::BadRequest("考试时长必须大于 0".into()));
        }
        active.duration_minutes = Set(v);
    }
    if let Some(v) = patch.notice {
        active.notice = Set(v);
    }
    if let Some(v) = patch.pass_score_x100 {
        active.pass_score_x100 = Set(v);
    }
    if let Some(v) = patch.unified_password_hash {
        active.unified_password_hash = Set(v);
    }
    if let Some(v) = patch.multi_score_strategy {
        active.multi_score_strategy = Set(v);
    }
    active.updated_at = Set(now_rfc3339());
    active.update(db).await.map_err(map_err)
}

/// 删除考试（仅草稿可删）。
pub async fn delete(db: &DatabaseConnection, id: i32) -> AppResult<()> {
    let model = find_by_id(db, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("考试 {id} 不存在")))?;
    if model.status != ExamStatus::Draft {
        return Err(AppError::Conflict("仅草稿考试可删除".into()));
    }
    let txn = db.begin().await.map_err(map_err)?;
    exam_candidate::Entity::delete_many()
        .filter(exam_candidate::Column::ExamId.eq(id))
        .exec(&txn)
        .await
        .map_err(map_err)?;
    exam::Entity::delete_by_id(id)
        .exec(&txn)
        .await
        .map_err(map_err)?;
    txn.commit().await.map_err(map_err)?;
    Ok(())
}

/// 发布：冻结卷面、校验名单、设置状态（发布时若已到进入时间 → ongoing）。
pub async fn publish(
    db: &DatabaseConnection,
    id: i32,
    template_json: &str,
    ongoing: bool,
) -> AppResult<exam::Model> {
    let model = find_by_id(db, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("考试 {id} 不存在")))?;
    if model.status != ExamStatus::Draft {
        return Err(AppError::Conflict("仅草稿考试可发布".into()));
    }
    let n = count_candidates(db, id).await?;
    if n == 0 {
        return Err(AppError::RosterInvalid("本场名单为空，不能发布".into()));
    }
    let mut active: exam::ActiveModel = model.into();
    active.paper_template = Set(Some(template_json.to_owned()));
    active.status = Set(if ongoing {
        ExamStatus::Ongoing
    } else {
        ExamStatus::Published
    });
    active.updated_at = Set(now_rfc3339());
    active.update(db).await.map_err(map_err)
}

/// 结束考试（可选置为待阅卷）。
pub async fn close(db: &DatabaseConnection, id: i32, pending_grading: bool) -> AppResult<exam::Model> {
    let model = find_by_id(db, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("考试 {id} 不存在")))?;
    if model.status == ExamStatus::Draft {
        return Err(AppError::Conflict("草稿考试不能结束".into()));
    }
    let mut active: exam::ActiveModel = model.into();
    active.status = Set(if pending_grading {
        ExamStatus::PendingGrading
    } else {
        ExamStatus::Ended
    });
    active.updated_at = Set(now_rfc3339());
    active.update(db).await.map_err(map_err)
}

/// 条件更新考试状态（ticker A 阶段用）：published → ongoing，返回影响行数。
pub async fn advance_if_published_counted(db: &DatabaseConnection, id: i32) -> AppResult<u64> {
    let result = exam::Entity::update_many()
        .filter(exam::Column::Id.eq(id))
        .filter(exam::Column::Status.eq(ExamStatus::Published as i32))
        .set(exam::ActiveModel {
            status: Set(ExamStatus::Ongoing),
            updated_at: Set(now_rfc3339()),
            ..Default::default()
        })
        .exec(db)
        .await
        .map_err(map_err)?;
    Ok(result.rows_affected)
}

/// 条件更新考试状态（ticker A 阶段用）；丢弃行数，保留给不需要计数的调用方。
pub async fn advance_if_published(db: &DatabaseConnection, id: i32) -> AppResult<()> {
    let _ = advance_if_published_counted(db, id).await?;
    Ok(())
}

pub async fn set_status(db: &DatabaseConnection, id: i32, status: ExamStatus) -> AppResult<()> {
    let _ = exam::Entity::update_many()
        .filter(exam::Column::Id.eq(id))
        .set(exam::ActiveModel {
            status: Set(status),
            updated_at: Set(now_rfc3339()),
            ..Default::default()
        })
        .exec(db)
        .await
        .map_err(map_err)?;
    Ok(())
}

// ---- 名单 ----

pub async fn count_candidates(db: &DatabaseConnection, exam_id: i32) -> AppResult<u64> {
    exam_candidate::Entity::find()
        .filter(exam_candidate::Column::ExamId.eq(exam_id))
        .count(db)
        .await
        .map_err(map_err)
}

pub async fn list_candidates(
    db: &DatabaseConnection,
    exam_id: i32,
) -> AppResult<Vec<exam_candidate::Model>> {
    exam_candidate::Entity::find()
        .filter(exam_candidate::Column::ExamId.eq(exam_id))
        .order_by_asc(exam_candidate::Column::Id)
        .all(db)
        .await
        .map_err(map_err)
}

pub async fn find_candidate(
    db: &DatabaseConnection,
    exam_id: i32,
    account: &str,
) -> AppResult<Option<exam_candidate::Model>> {
    exam_candidate::Entity::find()
        .filter(exam_candidate::Column::ExamId.eq(exam_id))
        .filter(exam_candidate::Column::Account.eq(account))
        .one(db)
        .await
        .map_err(map_err)
}

pub async fn find_candidate_by_id(
    db: &DatabaseConnection,
    id: i32,
) -> AppResult<Option<exam_candidate::Model>> {
    exam_candidate::Entity::find_by_id(id).one(db).await.map_err(map_err)
}

/// 名单导入：返回 (成功数, 跳过明细 (行号, 原因))。
/// 空账号 / 文件内重复 / 本场已存在 → 跳过；不删除旧人员。
pub async fn import_candidates(
    db: &DatabaseConnection,
    exam_id: i32,
    rows: Vec<super::sheet::RosterRow>,
) -> AppResult<(usize, Vec<(usize, String)>)> {
    let txn = db.begin().await.map_err(map_err)?;
    let mut seen = std::collections::HashSet::new();
    let mut skipped = Vec::new();
    let mut inserted = 0usize;

    // 预先加载本场已有账号（避免逐行查库）
    let existing: std::collections::HashSet<String> = exam_candidate::Entity::find()
        .filter(exam_candidate::Column::ExamId.eq(exam_id))
        .all(&txn)
        .await
        .map_err(map_err)?
        .into_iter()
        .map(|m| m.account)
        .collect();

    for (idx, row) in rows.iter().enumerate() {
        let line = idx + 1;
        let account = row.account.trim();
        if account.is_empty() {
            skipped.push((line, "账号为空".into()));
            continue;
        }
        if !seen.insert(account.to_owned()) {
            skipped.push((line, "文件内账号重复".into()));
            continue;
        }
        if existing.contains(account) {
            skipped.push((line, "本场已存在该账号".into()));
            continue;
        }
        let active = exam_candidate::ActiveModel {
            exam_id: Set(exam_id),
            name: Set(if row.name.trim().is_empty() {
                account.to_owned()
            } else {
                row.name.trim().to_owned()
            }),
            account: Set(account.to_owned()),
            dept: Set(row.dept.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)),
            status: Set(RecordStatus::Enabled),
            attempt_limit: Set(1),
            attempts_used: Set(0),
            ..Default::default()
        };
        active.insert(&txn).await.map_err(map_err)?;
        inserted += 1;
    }
    txn.commit().await.map_err(map_err)?;
    Ok((inserted, skipped))
}

pub async fn add_candidate(
    db: &DatabaseConnection,
    exam_id: i32,
    name: &str,
    account: &str,
    dept: Option<&str>,
) -> AppResult<exam_candidate::Model> {
    let account = account.trim();
    if account.is_empty() || name.trim().is_empty() {
        return Err(AppError::BadRequest("姓名与账号不能为空".into()));
    }
    if find_candidate(db, exam_id, account).await?.is_some() {
        return Err(AppError::Conflict(format!("本场已存在账号: {account}")));
    }
    let active = exam_candidate::ActiveModel {
        exam_id: Set(exam_id),
        name: Set(name.trim().to_owned()),
        account: Set(account.to_owned()),
        dept: Set(dept.map(str::to_owned)),
        status: Set(RecordStatus::Enabled),
        attempt_limit: Set(1),
        attempts_used: Set(0),
        ..Default::default()
    };
    active.insert(db).await.map_err(map_err)
}

pub async fn remove_candidate(db: &DatabaseConnection, exam_id: i32, cid: i32) -> AppResult<()> {
    let model = find_candidate_by_id(db, cid)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("名单记录 {cid} 不存在")))?;
    if model.exam_id != exam_id {
        return Err(AppError::NotFound("名单记录不属于本场考试".into()));
    }
    exam_candidate::Entity::delete_by_id(cid)
        .exec(db)
        .await
        .map_err(map_err)?;
    Ok(())
}

/// 可复制的历史场次：同考试名称且开始时间早于本场，按开始时间倒序。
pub async fn copyable_exams(
    db: &DatabaseConnection,
    exam_id: i32,
) -> AppResult<Vec<exam::Model>> {
    let target = find_by_id(db, exam_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("考试 {exam_id} 不存在")))?;
    exam::Entity::find()
        .filter(exam::Column::Name.eq(&target.name))
        .filter(exam::Column::EarliestEnterAt.lt(&target.earliest_enter_at))
        .filter(exam::Column::Id.ne(exam_id))
        .order_by_desc(exam::Column::EarliestEnterAt)
        .all(db)
        .await
        .map_err(map_err)
}

/// 从历史场次复制名单；按账号去重。
pub async fn copy_candidates(
    db: &DatabaseConnection,
    target_exam_id: i32,
    source_exam_id: i32,
) -> AppResult<usize> {
    let existing = exam_candidate::Entity::find()
        .filter(exam_candidate::Column::ExamId.eq(target_exam_id))
        .all(db)
        .await
        .map_err(map_err)?
        .into_iter()
        .map(|m| m.account)
        .collect::<std::collections::HashSet<_>>();
    let source = list_candidates(db, source_exam_id).await?;
    let txn = db.begin().await.map_err(map_err)?;
    let mut inserted = 0usize;
    let mut seen = std::collections::HashSet::new();
    for c in source {
        if existing.contains(&c.account) || !seen.insert(c.account.clone()) {
            continue;
        }
        let active = exam_candidate::ActiveModel {
            exam_id: Set(target_exam_id),
            name: Set(c.name),
            account: Set(c.account),
            dept: Set(c.dept),
            status: Set(RecordStatus::Enabled),
            attempt_limit: Set(1),
            attempts_used: Set(0),
            ..Default::default()
        };
        active.insert(&txn).await.map_err(map_err)?;
        inserted += 1;
    }
    txn.commit().await.map_err(map_err)?;
    Ok(inserted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm_migration::MigratorTrait;

    /// 建库并执行迁移。
    async fn test_db() -> DatabaseConnection {
        let conn = sea_orm::Database::connect("sqlite::memory:")
            .await
            .expect("连接内存库");
        potato_migration::Migrator::up(&conn, None)
            .await
            .expect("执行迁移");
        conn
    }

    /// 建一场带一名考生的草稿考试。
    async fn draft_exam(db: &DatabaseConnection) -> exam::Model {
        let paper = super::super::paper::create(db, "状态推进测试卷", 10000)
            .await
            .expect("建试卷");
        let now = chrono::Utc::now();
        let e = create(
            db,
            NewExam {
                name: "状态推进考试".to_owned(),
                session_name: "第 1 场".to_owned(),
                paper_id: paper.id,
                earliest_enter_at: (now - chrono::Duration::hours(1)).to_rfc3339(),
                latest_enter_at: (now + chrono::Duration::hours(1)).to_rfc3339(),
                duration_minutes: 60,
                notice: None,
                pass_score_x100: 6000,
                unified_password_hash: "not-used".to_owned(),
                multi_score_strategy: None,
            },
        )
        .await
        .expect("建考试");
        add_candidate(db, e.id, "张伟", "A001", None)
            .await
            .expect("加名单");
        e
    }

    #[tokio::test]
    async fn advance_if_published_counted_reports_rows_affected() {
        let db = test_db().await;
        let e = draft_exam(&db).await;

        // 草稿未发布：条件不满足，影响 0 行。
        assert_eq!(
            advance_if_published_counted(&db, e.id).await.expect("推进草稿考试"),
            0,
            "未发布的考试不推进"
        );
        assert_eq!(
            find_by_id(&db, e.id).await.unwrap().unwrap().status,
            ExamStatus::Draft
        );

        publish(&db, e.id, "[]", false).await.expect("发布考试");

        assert_eq!(
            advance_if_published_counted(&db, e.id).await.expect("推进已发布考试"),
            1,
            "已发布考试推进为进行中，影响 1 行"
        );
        assert_eq!(
            find_by_id(&db, e.id).await.unwrap().unwrap().status,
            ExamStatus::Ongoing
        );

        assert_eq!(
            advance_if_published_counted(&db, e.id).await.expect("重复推进"),
            0,
            "重复调用第二次不再影响行"
        );

        // 薄封装保持原签名，丢弃计数。
        advance_if_published(&db, e.id).await.expect("旧接口仍可用");
    }
}

