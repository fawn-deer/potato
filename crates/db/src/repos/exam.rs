//! 考试场次与名单仓储。

use potato_core::{AppError, AppResult};
use potato_entity::enums::{ExamStatus, MultiScoreStrategy, RecordStatus};
use potato_entity::{answer_item, answer_sheet, exam, exam_candidate, exam_event};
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

/// 移除名单：同一事务内删除该考生在本场的全部关联数据。
///
/// 顺序：行为事件 → 作答项 → 答卷（可能多份历史/当前答卷）→ 名单。
/// 移除名单会同时删除该考生的答卷、作答与行为事件，且不可恢复。
pub async fn remove_candidate(db: &DatabaseConnection, exam_id: i32, cid: i32) -> AppResult<()> {
    let model = find_candidate_by_id(db, cid)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("名单记录 {cid} 不存在")))?;
    if model.exam_id != exam_id {
        return Err(AppError::NotFound("名单记录不属于本场考试".into()));
    }
    let txn = db.begin().await.map_err(map_err)?;
    // 同一考生可能有多份历史答卷，先收集本场全部答卷 ID。
    let sheet_ids: Vec<i32> = answer_sheet::Entity::find()
        .select_only()
        .column(answer_sheet::Column::Id)
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .filter(answer_sheet::Column::CandidateId.eq(cid))
        .into_tuple::<i32>()
        .all(&txn)
        .await
        .map_err(map_err)?;
    if !sheet_ids.is_empty() {
        exam_event::Entity::delete_many()
            .filter(exam_event::Column::SheetId.is_in(sheet_ids.clone()))
            .exec(&txn)
            .await
            .map_err(map_err)?;
        answer_item::Entity::delete_many()
            .filter(answer_item::Column::SheetId.is_in(sheet_ids))
            .exec(&txn)
            .await
            .map_err(map_err)?;
    }
    answer_sheet::Entity::delete_many()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .filter(answer_sheet::Column::CandidateId.eq(cid))
        .exec(&txn)
        .await
        .map_err(map_err)?;
    exam_candidate::Entity::delete_by_id(cid)
        .exec(&txn)
        .await
        .map_err(map_err)?;
    txn.commit().await.map_err(map_err)?;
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

    /// 建一张答卷。
    async fn add_sheet(
        db: &DatabaseConnection,
        exam_id: i32,
        candidate_id: i32,
        status: potato_entity::enums::SheetStatus,
    ) -> answer_sheet::Model {
        answer_sheet::ActiveModel {
            public_id: Set(new_ulid()),
            exam_id: Set(exam_id),
            candidate_id: Set(candidate_id),
            paper_snapshot: Set("{}".to_owned()),
            started_at: Set(now_rfc3339()),
            submit_at: Set(None),
            submit_type: Set(None),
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
        .insert(db)
        .await
        .expect("建答卷")
    }

    /// 建一条作答项。
    async fn add_item(db: &DatabaseConnection, sheet_id: i32) -> answer_item::Model {
        answer_item::ActiveModel {
            public_id: Set(new_ulid()),
            sheet_id: Set(sheet_id),
            question_id: Set(None),
            question_snapshot: Set("{}".to_owned()),
            answer: Set(None),
            score_x100: Set(None),
            is_correct: Set(None),
            graded_by: Set(None),
            graded_at: Set(None),
            comment: Set(None),
            ..Default::default()
        }
        .insert(db)
        .await
        .expect("建作答项")
    }

    /// 建一条行为事件。
    async fn add_event(db: &DatabaseConnection, sheet_id: i32) -> exam_event::Model {
        exam_event::ActiveModel {
            sheet_id: Set(sheet_id),
            event_type: Set(potato_entity::enums::EventType::Enter),
            occurred_at: Set(now_rfc3339()),
            detail: Set(None),
            ..Default::default()
        }
        .insert(db)
        .await
        .expect("建行为事件")
    }

    /// 统计某考生在本场的答卷数。
    async fn sheet_count(db: &DatabaseConnection, exam_id: i32, cid: i32) -> u64 {
        answer_sheet::Entity::find()
            .filter(answer_sheet::Column::ExamId.eq(exam_id))
            .filter(answer_sheet::Column::CandidateId.eq(cid))
            .count(db)
            .await
            .expect("统计答卷")
    }

    #[tokio::test]
    async fn remove_candidate_deletes_sheets_items_and_events_only_for_that_candidate() {
        let db = test_db().await;
        let e = draft_exam(&db).await;
        let removed = find_candidate(&db, e.id, "A001")
            .await
            .expect("查名单")
            .expect("名单存在");
        let kept = add_candidate(&db, e.id, "李四", "A002", None)
            .await
            .expect("加第二名考生");

        // 被移除考生：一张答卷 + 2 条作答项 + 2 条事件。
        let removed_sheet = add_sheet(
            &db,
            e.id,
            removed.id,
            potato_entity::enums::SheetStatus::Graded,
        )
        .await;
        let removed_items = vec![
            add_item(&db, removed_sheet.id).await,
            add_item(&db, removed_sheet.id).await,
        ];
        let removed_events = vec![
            add_event(&db, removed_sheet.id).await,
            add_event(&db, removed_sheet.id).await,
        ];
        // 其它考生：同样有答卷、作答项与事件，移除后必须原样保留。
        let kept_sheet = add_sheet(
            &db,
            e.id,
            kept.id,
            potato_entity::enums::SheetStatus::Submitted,
        )
        .await;
        let kept_item = add_item(&db, kept_sheet.id).await;
        let kept_event = add_event(&db, kept_sheet.id).await;

        remove_candidate(&db, e.id, removed.id)
            .await
            .expect("移除名单");

        assert!(
            exam_candidate::Entity::find_by_id(removed.id)
                .one(&db)
                .await
                .expect("查名单")
                .is_none(),
            "名单记录应删除"
        );
        assert_eq!(sheet_count(&db, e.id, removed.id).await, 0, "答卷应删除");
        for item in &removed_items {
            assert!(
                answer_item::Entity::find_by_id(item.id)
                    .one(&db)
                    .await
                    .expect("查作答项")
                    .is_none(),
                "作答项应删除"
            );
        }
        for event in &removed_events {
            assert!(
                exam_event::Entity::find_by_id(event.id)
                    .one(&db)
                    .await
                    .expect("查行为事件")
                    .is_none(),
                "行为事件应删除"
            );
        }

        assert!(
            exam_candidate::Entity::find_by_id(kept.id)
                .one(&db)
                .await
                .expect("查名单")
                .is_some(),
            "其它考生名单不应受影响"
        );
        assert_eq!(sheet_count(&db, e.id, kept.id).await, 1, "其它考生答卷保留");
        assert!(
            answer_item::Entity::find_by_id(kept_item.id)
                .one(&db)
                .await
                .expect("查作答项")
                .is_some(),
            "其它考生作答项保留"
        );
        assert!(
            exam_event::Entity::find_by_id(kept_event.id)
                .one(&db)
                .await
                .expect("查行为事件")
                .is_some(),
            "其它考生行为事件保留"
        );
        assert!(find_by_id(&db, e.id).await.expect("查考试").is_some(), "考试本身保留");
    }

    #[tokio::test]
    async fn remove_candidate_missing_or_wrong_exam_returns_not_found() {
        let db = test_db().await;
        let e1 = draft_exam(&db).await;
        let e2 = draft_exam(&db).await;
        let c1 = find_candidate(&db, e1.id, "A001")
            .await
            .expect("查名单")
            .expect("名单存在");

        let err = remove_candidate(&db, e2.id, c1.id)
            .await
            .expect_err("名单不属于该考试");
        assert!(matches!(err, AppError::NotFound(_)), "应返回 NotFound");

        let err = remove_candidate(&db, e1.id, 999_999)
            .await
            .expect_err("名单不存在");
        assert!(matches!(err, AppError::NotFound(_)), "应返回 NotFound");

        assert!(
            find_candidate(&db, e1.id, "A001")
                .await
                .expect("查名单")
                .is_some(),
            "校验失败时不应删除名单"
        );
    }
}

