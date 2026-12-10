//! 答卷 / 逐题答案 / 判分结果 / 阅卷 / 成绩 仓储。

use potato_core::sampling::{sample_paper_with_seed, FrozenQuestion};
use potato_core::{AppError, AppResult};
use potato_entity::{
    answer_item, answer_sheet, exam, exam_candidate, exam_event,
    enums::{EventType, SheetStatus, SubmitType},
};
use sea_orm::{
    sea_query::Expr, ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection,
    EntityTrait, ExprTrait, PaginatorTrait, QueryFilter, QueryOrder, TransactionTrait,
};

use super::{map_err, new_ulid, now_rfc3339, pagination};

pub const SHEET_IN_PROGRESS: SheetStatus = SheetStatus::InProgress;
pub const SHEET_SUBMITTED: SheetStatus = SheetStatus::Submitted;
pub const SHEET_PENDING: SheetStatus = SheetStatus::PendingGrading;
pub const SHEET_GRADED: SheetStatus = SheetStatus::Graded;
pub const SHEET_FAILED: SheetStatus = SheetStatus::ScoreFailed;

/// 名单导入行（Excel 解析结果）。
#[derive(Debug, Clone, Default)]
pub struct RosterRow {
    pub name: String,
    /// 考生账号。
    pub account: String,
    /// 企业或部门。
    pub dept: Option<String>,
}

/// 从冻结卷面抽题并为考生创建答卷 + 逐题答案。
/// 若该考生已有答卷：in_progress → 返回原答卷；已交卷 → 返回 None（调用方返回 finished=true）。
pub async fn start_or_get_sheet(
    db: &DatabaseConnection,
    exam_model: &exam::Model,
    candidate: &exam_candidate::Model,
) -> AppResult<Option<answer_sheet::Model>> {
    if let Some(existing) = find_sheet(db, exam_model.id, candidate.id).await? {
        return if existing.status == SHEET_IN_PROGRESS {
            Ok(Some(existing))
        } else {
            Ok(None)
        };
    }

    let frozen: potato_core::sampling::FrozenPaper = serde_json::from_str(
        exam_model
            .paper_template
            .as_deref()
            .ok_or_else(|| AppError::Internal("考试未冻结卷面模板".into()))?,
    )
    .map_err(|_| AppError::Internal("卷面模板 JSON 非法".into()))?;

    let sheet_public_id = new_ulid();
    let seed = format!("{}:{}", candidate.account, sheet_public_id);
    let sampled = sample_paper_with_seed(&frozen, &seed)?;
    let snapshot = serde_json::to_string(&sampled)
        .map_err(|e| AppError::Internal(format!("快照序列化失败: {e}")))?;
    let now = now_rfc3339();
    let txn = db.begin().await.map_err(map_err)?;
    let sheet = answer_sheet::ActiveModel {
        public_id: Set(sheet_public_id),
        exam_id: Set(exam_model.id),
        candidate_id: Set(candidate.id),
        paper_snapshot: Set(snapshot),
        started_at: Set(now.clone()),
        submit_at: Set(None),
        submit_type: Set(None),
        objective_score_x100: Set(0),
        subjective_score_x100: Set(0),
        total_score_x100: Set(0),
        is_pass: Set(None),
        status: Set(SHEET_IN_PROGRESS),
        score_attempts: Set(0),
        score_error: Set(None),
        graded_at: Set(None),
        ..Default::default()
    };
    let insert = answer_sheet::Entity::insert(sheet)
        .on_conflict(
            sea_orm::sea_query::OnConflict::columns([
                answer_sheet::Column::ExamId,
                answer_sheet::Column::CandidateId,
            ])
            .do_nothing()
            .to_owned(),
        )
        .exec_without_returning(&txn)
        .await;
    match insert {
        Ok(affected) if affected > 0 => {}
        Ok(_) => {
            let _ = txn.commit().await;
            return match find_sheet(db, exam_model.id, candidate.id).await? {
                Some(existing) if existing.status == SHEET_IN_PROGRESS => Ok(Some(existing)),
                Some(_) => Ok(None),
                None => Err(AppError::Internal("答卷创建失败".into())),
            };
        }
        Err(e) => {
            let _ = txn.rollback().await;
            return match find_sheet(db, exam_model.id, candidate.id).await? {
                Some(existing) if existing.status == SHEET_IN_PROGRESS => Ok(Some(existing)),
                Some(_) => Ok(None),
                None => Err(map_err(e)),
            };
        }
    }
    let sheet = find_sheet(&txn, exam_model.id, candidate.id)
        .await?
        .ok_or_else(|| AppError::Internal("答卷创建失败".into()))?;
    for q in sampled.iter() {
        let item = answer_item::ActiveModel {
            public_id: Set(new_ulid()),
            sheet_id: Set(sheet.id),
            question_id: Set(q.question_id),
            question_snapshot: Set(serde_json::to_string(q)
                .map_err(|e| AppError::Internal(format!("题目快照序列化失败: {e}")))?),
            answer: Set(None),
            score_x100: Set(None),
            is_correct: Set(None),
            graded_by: Set(None),
            graded_at: Set(None),
            comment: Set(None),
            ..Default::default()
        };
        item.insert(&txn).await.map_err(map_err)?;
    }
    txn.commit().await.map_err(map_err)?;
    Ok(Some(sheet))
}

pub async fn find_sheet<C>(db: &C, exam_id: i32, candidate_id: i32) -> AppResult<Option<answer_sheet::Model>>
where
    C: sea_orm::ConnectionTrait,
{
    answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .filter(answer_sheet::Column::CandidateId.eq(candidate_id))
        .one(db)
        .await
        .map_err(map_err)
}

pub async fn find_sheet_by_public_id(
    db: &DatabaseConnection,
    public_id: &str,
) -> AppResult<Option<answer_sheet::Model>> {
    answer_sheet::Entity::find()
        .filter(answer_sheet::Column::PublicId.eq(public_id))
        .one(db)
        .await
        .map_err(map_err)
}

pub async fn find_item_by_public_id(
    db: &DatabaseConnection,
    public_id: &str,
) -> AppResult<Option<answer_item::Model>> {
    answer_item::Entity::find()
        .filter(answer_item::Column::PublicId.eq(public_id))
        .one(db)
        .await
        .map_err(map_err)
}

pub async fn items_of(db: &DatabaseConnection, sheet_id: i32) -> AppResult<Vec<answer_item::Model>> {
    answer_item::Entity::find()
        .filter(answer_item::Column::SheetId.eq(sheet_id))
        .order_by_asc(answer_item::Column::Id)
        .all(db)
        .await
        .map_err(map_err)
}

/// 保存答案；只允许 in_progress；返回该答卷。
pub async fn save_answer(
    db: &DatabaseConnection,
    sheet: &answer_sheet::Model,
    item_public_id: &str,
    answer: &serde_json::Value,
) -> AppResult<()> {
    if sheet.status != SHEET_IN_PROGRESS {
        return Err(AppError::Conflict("答卷已交卷，不能修改答案".into()));
    }
    let item = find_item_by_public_id(db, item_public_id)
        .await?
        .ok_or_else(|| AppError::NotFound("答案项不存在".into()))?;
    if item.sheet_id != sheet.id {
        return Err(AppError::NotFound("答案项不属于当前答卷".into()));
    }
    let mut active: answer_item::ActiveModel = item.into();
    active.answer = Set(Some(answer.to_string()));
    active.update(db).await.map_err(map_err)?;
    Ok(())
}

/// 记录考试行为事件。
pub async fn record_event(
    db: &DatabaseConnection,
    sheet_id: i32,
    event_type: &str,
    detail: Option<&str>,
) -> AppResult<()> {
    let active = exam_event::ActiveModel {
        sheet_id: Set(sheet_id),
        event_type: Set(EventType::parse(event_type)),
        occurred_at: Set(now_rfc3339()),
        detail: Set(detail.map(str::to_owned)),
        ..Default::default()
    };
    active.insert(db).await.map_err(map_err)?;
    Ok(())
}

/// 切屏次数。
pub async fn switch_count(db: &DatabaseConnection, sheet_id: i32) -> AppResult<i64> {
    exam_event::Entity::find()
        .filter(exam_event::Column::SheetId.eq(sheet_id))
        .filter(exam_event::Column::EventType.eq("switch_screen"))
        .count(db)
        .await
        .map_err(map_err)
        .map(|n| n as i64)
}

/// 条件交卷：仅 status=in_progress 时写入；影响 0 行表示已交卷（幂等）。
/// 返回 true 表示本次真正交卷，false 表示此前已交卷。
///
/// 「置为 submitted」与「写 submit 事件」在同一事务内完成，避免状态已变而事件缺失；
/// 入队判分由调用方在事务提交后执行（失败不影响答卷状态）。
pub async fn submit(
    db: &DatabaseConnection,
    sheet_id: i32,
    submit_type: &str,
) -> AppResult<bool> {
    let txn = db.begin().await.map_err(map_err)?;
    let result = answer_sheet::Entity::update_many()
        .filter(answer_sheet::Column::Id.eq(sheet_id))
        .filter(answer_sheet::Column::Status.eq(SHEET_IN_PROGRESS))
        .set(answer_sheet::ActiveModel {
            status: Set(SHEET_SUBMITTED),
            submit_at: Set(Some(now_rfc3339())),
            submit_type: Set(Some(SubmitType::parse(submit_type))),
            ..Default::default()
        })
        .exec(&txn)
        .await
        .map_err(map_err)?;
    if result.rows_affected == 0 {
        txn.rollback().await.map_err(map_err)?;
        return Ok(false);
    }
    let event = exam_event::ActiveModel {
        sheet_id: Set(sheet_id),
        event_type: Set(EventType::Submit),
        occurred_at: Set(now_rfc3339()),
        detail: Set(None),
        ..Default::default()
    };
    event.insert(&txn).await.map_err(map_err)?;
    txn.commit().await.map_err(map_err)?;
    Ok(true)
}

/// 列出作答中的答卷。
pub async fn list_in_progress(db: &DatabaseConnection) -> AppResult<Vec<answer_sheet::Model>> {
    answer_sheet::Entity::find()
        .filter(answer_sheet::Column::Status.eq(SHEET_IN_PROGRESS))
        .order_by_asc(answer_sheet::Column::Id)
        .all(db)
        .await
        .map_err(map_err)
}

/// ticker B 阶段：超时结算（in_progress 且超时）。
/// 交卷时间取「开始时间 + 时长」而非发现时刻，避免用时虚高；并 clamp 到当前时间。
pub async fn settle_expired(
    db: &DatabaseConnection,
    sheet: &answer_sheet::Model,
) -> AppResult<bool> {
    // started_at 非法时无法判定是否超时：只告警，不中断整批（调用方逐条容错）。
    let started = match super::parse_rfc3339(&sheet.started_at) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(
                sheet_id = sheet.id,
                started_at = %sheet.started_at,
                error = %e,
                "答卷开始时间非法，跳过超时结算"
            );
            return Ok(false);
        }
    };
    let exam = exam::Entity::find_by_id(sheet.exam_id)
        .one(db)
        .await
        .map_err(map_err)?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let now = chrono::Utc::now();
    let deadline = started + chrono::Duration::minutes(exam.duration_minutes);
    if now < deadline {
        return Ok(false);
    }
    // 理论交卷时刻 = 截止时刻；保守 clamp 到当前时间（不能超过 now）。
    let submit_at = if deadline < now { deadline } else { now }.to_rfc3339();
    let result = answer_sheet::Entity::update_many()
        .filter(answer_sheet::Column::Id.eq(sheet.id))
        .filter(answer_sheet::Column::Status.eq(SHEET_IN_PROGRESS))
        .set(answer_sheet::ActiveModel {
            status: Set(SHEET_SUBMITTED),
            submit_at: Set(Some(submit_at)),
            submit_type: Set(Some(SubmitType::Timeout)),
            ..Default::default()
        })
        .exec(db)
        .await
        .map_err(map_err)?;
    Ok(result.rows_affected > 0)
}

/// 列出待判分答卷（status=submitted）。
pub async fn list_submitted(db: &DatabaseConnection) -> AppResult<Vec<answer_sheet::Model>> {
    answer_sheet::Entity::find()
        .filter(answer_sheet::Column::Status.eq(SHEET_SUBMITTED))
        .order_by_asc(answer_sheet::Column::Id)
        .all(db)
        .await
        .map_err(map_err)
}

/// 按 id 查询仍处于待判分状态的答卷。
pub async fn find_submitted_by_id(
    db: &DatabaseConnection,
    id: i32,
) -> AppResult<Option<answer_sheet::Model>> {
    answer_sheet::Entity::find_by_id(id)
        .filter(answer_sheet::Column::Status.eq(SHEET_SUBMITTED))
        .one(db)
        .await
        .map_err(map_err)
}

/// 列出本场答卷。
pub async fn list_by_exam(
    db: &DatabaseConnection,
    exam_id: i32,
) -> AppResult<Vec<answer_sheet::Model>> {
    answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .order_by_desc(answer_sheet::Column::SubmitAt)
        .all(db)
        .await
        .map_err(map_err)
}

/// 判分并落库：逐题算客观分，主观题留空；全部无主观题 → graded，否则 pending_grading。
/// 失败时 score_attempts 原子 +1，连续 3 次 → score_failed。
pub async fn score_sheet(
    db: &DatabaseConnection,
    sheet_id: i32,
    multi_strategy: &str,
) -> AppResult<()> {
    let sheet = answer_sheet::Entity::find_by_id(sheet_id)
        .one(db)
        .await
        .map_err(map_err)?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    if sheet.status != SHEET_SUBMITTED {
        return Ok(());
    }
    // 判分是纯函数调用；仅把结果逐题落库。任何错误计入 score_attempts。
    let scoring = async {
        let items = items_of(db, sheet.id).await?;
        let mut objective = 0i64;
        let mut has_subjective = false;
        let mut updates: Vec<answer_item::ActiveModel> = Vec::new();
        for item in &items {
            // 逐题按自身快照判分：自建题 question_id 为空，无法用卷面快照的 question_id 匹配。
            // 快照损坏不能跳过：否则整卷会按 0 分入库，必须走判分失败重试链路。
            let q = serde_json::from_str::<FrozenQuestion>(&item.question_snapshot).map_err(|e| {
                AppError::Internal(format!(
                    "答卷 {} 的作答项 {} 快照解析失败: {e}",
                    sheet.id, item.public_id
                ))
            })?;
            let is_subjective = q.qtype == potato_core::sampling::QuestionType::Essay;
            if is_subjective {
                has_subjective = true;
                continue;
            }
            let answer = item
                .answer
                .as_deref()
                .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
                .unwrap_or_default();
            if let Some(got) = potato_core::scoring::score_objective(
                q.qtype.as_str(),
                &q.answer,
                &answer,
                q.score_x100,
                multi_strategy,
            )? {
                objective += got;
                let correct = got == q.score_x100;
                let mut ai: answer_item::ActiveModel = item.clone().into();
                ai.score_x100 = Set(Some(got));
                ai.is_correct = Set(Some(if correct { 1 } else { 0 }));
                updates.push(ai);
            }
        }
        Ok::<_, AppError>((objective, has_subjective, updates))
    }
    .await;

    match scoring {
        Ok((objective, has_subjective, updates)) => {
            let exam_id = sheet.exam_id;
            let txn = db.begin().await.map_err(map_err)?;
            for ai in updates {
                ai.update(&txn).await.map_err(map_err)?;
            }
            // 只写判分相关列，且限定仍处于待判分状态，避免覆盖并发写入的整行数据。
            let mut active = answer_sheet::ActiveModel {
                objective_score_x100: Set(objective),
                status: Set(if has_subjective {
                    SHEET_PENDING
                } else {
                    SHEET_GRADED
                }),
                score_attempts: Set(0),
                score_error: Set(None),
                ..Default::default()
            };
            if !has_subjective {
                // 总分 = 客观分；及格判定需要 pass_score
                let exam = exam::Entity::find_by_id(exam_id)
                    .one(&txn)
                    .await
                    .map_err(map_err)?;
                if let Some(e) = exam {
                    active.total_score_x100 = Set(objective);
                    active.is_pass = Set(Some(if objective >= e.pass_score_x100 { 1 } else { 0 }));
                    active.graded_at = Set(Some(now_rfc3339()));
                }
            }
            answer_sheet::Entity::update_many()
                .filter(answer_sheet::Column::Id.eq(sheet.id))
                .filter(answer_sheet::Column::Status.eq(SHEET_SUBMITTED))
                .set(active)
                .exec(&txn)
                .await
                .map_err(map_err)?;
            txn.commit().await.map_err(map_err)?;
        }
        Err(e) => {
            // 失败计数原子 +1（不整行覆盖），并记录本次错误信息。
            let bumped = answer_sheet::Entity::update_many()
                .col_expr(
                    answer_sheet::Column::ScoreAttempts,
                    Expr::col(answer_sheet::Column::ScoreAttempts).add(1),
                )
                .filter(answer_sheet::Column::Id.eq(sheet.id))
                .filter(answer_sheet::Column::Status.eq(SHEET_SUBMITTED))
                .set(answer_sheet::ActiveModel {
                    score_error: Set(Some(e.to_string())),
                    ..Default::default()
                })
                .exec(db)
                .await
                .map_err(map_err)?;
            if bumped.rows_affected == 0 {
                // 已被其它流程改写（已判分 / 已失败），不覆盖。
                return Ok(());
            }
            let attempts = answer_sheet::Entity::find_by_id(sheet.id)
                .one(db)
                .await
                .map_err(map_err)?
                .map(|s| s.score_attempts)
                .unwrap_or(0);
            if attempts >= 3 {
                // 与 status = submitted 同一条件，避免覆盖已 graded 的行。
                answer_sheet::Entity::update_many()
                    .filter(answer_sheet::Column::Id.eq(sheet.id))
                    .filter(answer_sheet::Column::Status.eq(SHEET_SUBMITTED))
                    .set(answer_sheet::ActiveModel {
                        status: Set(SHEET_FAILED),
                        ..Default::default()
                    })
                    .exec(db)
                    .await
                    .map_err(map_err)?;
            }
        }
    }
    Ok(())
}

/// 手动重判：重置计数并回到 submitted，由调用方再触发 score_sheet。
pub async fn reset_for_rescore(db: &DatabaseConnection, sheet_id: i32) -> AppResult<()> {
    let sheet = answer_sheet::Entity::find_by_id(sheet_id)
        .one(db)
        .await
        .map_err(map_err)?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    let mut active: answer_sheet::ActiveModel = sheet.into();
    active.status = Set(SHEET_SUBMITTED.to_owned());
    active.score_attempts = Set(0);
    active.score_error = Set(None);
    active.update(db).await.map_err(map_err)?;
    Ok(())
}

/// 补考：作废旧答卷（答卷、答案项、行为事件删除），attempts_used += 1。
pub async fn retake(db: &DatabaseConnection, exam_id: i32, candidate_id: i32) -> AppResult<()> {
    let txn = db.begin().await.map_err(map_err)?;
    if let Some(sheet) = find_sheet(&txn, exam_id, candidate_id).await? {
        exam_event::Entity::delete_many()
            .filter(exam_event::Column::SheetId.eq(sheet.id))
            .exec(&txn)
            .await
            .map_err(map_err)?;
        answer_item::Entity::delete_many()
            .filter(answer_item::Column::SheetId.eq(sheet.id))
            .exec(&txn)
            .await
            .map_err(map_err)?;
        answer_sheet::Entity::delete_by_id(sheet.id)
            .exec(&txn)
            .await
            .map_err(map_err)?;
    }
    let candidate = exam_candidate::Entity::find_by_id(candidate_id)
        .one(&txn)
        .await
        .map_err(map_err)?
        .ok_or_else(|| AppError::NotFound("考生不存在".into()))?;
    let attempts_used = candidate.attempts_used + 1;
    let mut active: exam_candidate::ActiveModel = candidate.into();
    active.attempts_used = Set(attempts_used);
    active.update(&txn).await.map_err(map_err)?;
    txn.commit().await.map_err(map_err)?;
    Ok(())
}

// ---- 阅卷 ----

#[derive(Debug, Clone, serde::Serialize)]
pub struct GradingPersonRow {
    /// 考生姓名。
    pub name: String,
    /// 考生账号。
    pub account: String,
    /// 切屏次数。
    pub switches: i64,
    /// 答卷数据。
    pub sheet: answer_sheet::Model,
    /// 考生数据。
    pub candidate: exam_candidate::Model,
    /// 客观题分，单位分；未出分为 null。
    pub objective_score: Option<f64>,
    /// 主观题分，单位分；未出分为 null。
    pub subjective_score: Option<f64>,
    /// 总分，单位分；未出分为 null。
    pub total_score: Option<f64>,
    /// 是否及格。
    pub is_pass: Option<bool>,
    /// 答卷状态。
    pub status: SheetStatus,
    /// 切屏次数。
    pub switch_count: i64,
    /// 交卷时间。
    pub submit_at: Option<String>,
}

/// 按人阅卷列表：仅统计已交卷的答卷，作答中（in_progress）不进阅卷池。
pub async fn grading_by_person(
    db: &DatabaseConnection,
    exam_id: i32,
    kw: Option<&str>,
    page: u64,
    page_size: u64,
) -> AppResult<(Vec<GradingPersonRow>, u64, GradingSummary)> {
    let (page, page_size, _offset) = pagination(page, page_size, 10, &[10, 20, 50]);
    let sheets = list_by_exam(db, exam_id).await?;
    let mut rows = Vec::new();
    for s in sheets {
        if s.status == SHEET_IN_PROGRESS {
            continue;
        }
        let Some(c) = exam_candidate::Entity::find_by_id(s.candidate_id)
            .one(db)
            .await
            .map_err(map_err)?
        else { continue };
        if let Some(k) = kw.filter(|k| !k.is_empty()) {
            if !c.name.contains(k) && !c.account.contains(k) {
                continue;
            }
        }
        let switches = switch_count(db, s.id).await?;
        // 未出分（待阅卷 / 判分失败等）不下发分数，与成绩列表、答卷详情保持一致。
        let graded = s.status == SHEET_GRADED;
        let score = |x100: i64| graded.then_some(x100 as f64 / 100.0);
        rows.push(GradingPersonRow {
            name: c.name.clone(),
            account: c.account.clone(),
            switches,
            is_pass: s.is_pass.map(|v| v != 0),
            objective_score: score(s.objective_score_x100),
            subjective_score: score(s.subjective_score_x100),
            total_score: score(s.total_score_x100),
            sheet: s,
            candidate: c,
            status: SheetStatus::InProgress,
            switch_count: switches,
            submit_at: None,
        });
    }
    for r in &mut rows {
        r.submit_at = r.sheet.submit_at.clone();
        r.status = r.sheet.status;
    }
    let summary = grading_summary(db, exam_id).await?;
    let total = rows.len() as u64;
    let page = super::clamp_page(page, total, page_size);
    let start = ((page - 1) * page_size) as usize;
    let end = (start + page_size as usize).min(rows.len());
    Ok((rows[start..end].to_vec(), total, summary))
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct GradingSummary {
    /// 待阅卷数量（status=pending_grading）。
    pub pending: u64,
    /// 已阅卷数量（status=graded）。
    pub graded: u64,
    /// 已交卷数量（status≠in_progress，含待阅卷 / 已出分 / 判分失败）。
    pub submitted: u64,
    /// 本场全部答卷数量（含作答中）。
    pub total: u64,
}

/// 结束考试时判定是否需要进入待阅卷：存在已交卷、待阅卷或判分异常的答卷。
pub async fn count_unfinished(db: &DatabaseConnection, exam_id: i32) -> AppResult<u64> {
    answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .filter(answer_sheet::Column::Status.is_in([
            SHEET_SUBMITTED,
            SHEET_PENDING,
            SHEET_FAILED,
        ]))
        .count(db)
        .await
        .map_err(map_err)
}

pub async fn grading_summary(db: &DatabaseConnection, exam_id: i32) -> AppResult<GradingSummary> {
    let pending = answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .filter(answer_sheet::Column::Status.eq(SHEET_PENDING))
        .count(db)
        .await
        .map_err(map_err)?;
    let graded = answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .filter(answer_sheet::Column::Status.eq(SHEET_GRADED))
        .count(db)
        .await
        .map_err(map_err)?;
    // 已交卷口径：排除作答中的答卷，与阅卷列表 / 成绩列表保持一致。
    let submitted = answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .filter(answer_sheet::Column::Status.ne(SHEET_IN_PROGRESS))
        .count(db)
        .await
        .map_err(map_err)?;
    let total = answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .count(db)
        .await
        .map_err(map_err)?;
    Ok(GradingSummary {
        pending,
        graded,
        submitted,
        total,
    })
}

/// 按题视图：本场未评分的主观题，按题目快照 public_id 分组。
#[derive(Debug, Clone, serde::Serialize)]
pub struct GradingQuestionGroup {
    /// 题库题自增 ID；自建题为空，仅作展示，阅卷键使用 public_id。
    pub question_id: Option<i32>,
    /// 题目快照的对外标识（阅卷提交键），同一题的多个答卷快照一致。
    pub public_id: String,
    /// 题目快照 JSON 字符串。
    pub question_snapshot: String,
    /// 题干文本。
    pub stem: String,
    /// 题目类型。
    pub qtype: potato_core::sampling::QuestionType,
    /// 分值，单位百分之一分。
    pub score_x100: i64,
    /// 未评分份数。
    pub ungraded_count: usize,
    /// 待阅份数，与 ungraded_count 相同。
    pub pending_count: usize,
    /// 本题满分，单位分。
    pub full_score: f64,
    /// 待阅的逐份作答。
    pub items: Vec<GradingQuestionItem>,
}

/// 按题视图中的单份作答。
#[derive(Debug, Clone, serde::Serialize)]
pub struct GradingQuestionItem {
    /// 考生账号。
    pub account: String,
    /// 考生姓名。
    pub name: String,
    /// 作答文本，选项类作答以「、」连接。
    pub answer: String,
    /// 作答项对外标识，26 位 ULID。
    pub item_public_id: String,
    /// 所属答卷状态（待阅卷 / 已出分等）。
    pub status: SheetStatus,
}

/// 题目快照中的对外标识；快照非法或缺少 public_id 时返回 None。
pub fn snapshot_public_id(snapshot: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(snapshot).ok()?;
    value
        .get("public_id")
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .filter(|s| !s.is_empty())
}

/// 答案项对应题目的快照对外标识，阅卷按题分组的稳定键。
pub fn item_question_public_id(item: &answer_item::Model) -> Option<String> {
    snapshot_public_id(&item.question_snapshot)
}

/// 逐题作答转展示文本：数组以「、」连接，字符串原样，空作答返回空串。
fn answer_text(answer: Option<&str>) -> String {
    let Some(raw) = answer.map(str::trim).filter(|s| !s.is_empty()) else {
        return String::new();
    };
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(serde_json::Value::Array(values)) => values
            .iter()
            .map(|v| match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
            .join("、"),
        Ok(serde_json::Value::String(s)) => s,
        Ok(other) => other.to_string(),
        Err(_) => raw.to_owned(),
    }
}

/// 按题阅卷列表：仅取已交卷的答卷，按题目快照 public_id 分组。
pub async fn grading_by_question(
    db: &DatabaseConnection,
    exam_id: i32,
    page: u64,
    page_size: u64,
) -> AppResult<(Vec<GradingQuestionGroup>, u64)> {
    let sheets = answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .filter(answer_sheet::Column::Status.ne(SHEET_IN_PROGRESS))
        .all(db)
        .await
        .map_err(map_err)?;
    let mut groups: std::collections::HashMap<String, GradingQuestionGroup> =
        std::collections::HashMap::new();
    for s in sheets {
        let candidate = exam_candidate::Entity::find_by_id(s.candidate_id)
            .one(db)
            .await
            .map_err(map_err)?;
        for item in items_of(db, s.id).await? {
            if item.score_x100.is_some() {
                continue;
            }
            let q: serde_json::Value = serde_json::from_str(&item.question_snapshot).unwrap_or_default();
            let qtype = potato_core::sampling::QuestionType::from(q.get("qtype").and_then(|v| v.as_str()).unwrap_or(""));
            if qtype != "essay" && qtype != "subjective" {
                continue;
            }
            // 分组键统一为题目快照 public_id；快照缺失时才退化到答案项自身的标识。
            let key = item_question_public_id(&item).unwrap_or_else(|| item.public_id.clone());
            let stem = q.get("stem").and_then(|v| v.as_str()).unwrap_or("").to_owned();
            let score = q.get("score_x100").and_then(|v| v.as_i64()).unwrap_or(0);
            let group = groups.entry(key.clone()).or_insert_with(|| GradingQuestionGroup {
                question_id: item.question_id,
                public_id: key.clone(),
                question_snapshot: item.question_snapshot.clone(),
                stem,
                qtype,
                score_x100: score,
                ungraded_count: 0,
                pending_count: 0,
                full_score: score as f64 / 100.0,
                items: Vec::new(),
            });
            group.ungraded_count += 1;
            group.pending_count = group.ungraded_count;
            if let Some(c) = &candidate {
                group.items.push(GradingQuestionItem {
                    account: c.account.clone(),
                    name: c.name.clone(),
                    answer: answer_text(item.answer.as_deref()),
                    item_public_id: item.public_id.clone(),
                    status: s.status,
                });
            }
        }
    }
    let mut rows: Vec<_> = groups.into_values().collect();
    rows.sort_by(|a, b| a.public_id.cmp(&b.public_id));
    let total = rows.len() as u64;
    let (page, page_size, _offset) = pagination(page, page_size, 10, &[10, 20, 50]);
    let page = super::clamp_page(page, total, page_size);
    let offset = ((page - 1) * page_size) as usize;
    let items = rows
        .into_iter()
        .skip(offset)
        .take(page_size as usize)
        .collect();
    Ok((items, total))
}

/// 单题打分：要求答卷已交卷，且 0 ≤ score ≤ 满分。
pub async fn grade_item(
    db: &DatabaseConnection,
    item_public_id: &str,
    score_x100: i64,
    comment: Option<&str>,
    graded_by: i32,
) -> AppResult<()> {
    let item = find_item_by_public_id(db, item_public_id)
        .await?
        .ok_or_else(|| AppError::NotFound("答案项不存在".into()))?;
    let sheet = answer_sheet::Entity::find_by_id(item.sheet_id)
        .one(db)
        .await
        .map_err(map_err)?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    if sheet.status == SHEET_IN_PROGRESS {
        return Err(AppError::Conflict("答卷尚未交卷，无法阅卷".into()));
    }
    let q: serde_json::Value = serde_json::from_str(&item.question_snapshot).unwrap_or_default();
    let full = q.get("score_x100").and_then(|v| v.as_i64()).unwrap_or(0);
    if score_x100 < 0 || score_x100 > full {
        return Err(AppError::BadRequest(format!("得分必须在 0 ~ {full} 之间")));
    }
    let mut active: answer_item::ActiveModel = item.clone().into();
    active.score_x100 = Set(Some(score_x100));
    active.graded_by = Set(Some(graded_by));
    active.graded_at = Set(Some(now_rfc3339()));
    active.comment = Set(comment.map(str::to_owned));
    active.update(db).await.map_err(map_err)?;

    finalize_manual_grading(db, item.sheet_id).await?;
    Ok(())
}

/// 按题批量打分：scores 中每项是 (item_public_id, score, comment)。
pub async fn grade_items_batch(
    db: &DatabaseConnection,
    scores: Vec<(String, i64, Option<String>)>,
    graded_by: i32,
) -> AppResult<usize> {
    let mut touched = std::collections::HashSet::new();
    let mut count = 0;
    for (public_id, score, comment) in scores {
        grade_item(db, &public_id, score, comment.as_deref(), graded_by).await?;
        if let Some(item) = find_item_by_public_id(db, &public_id).await? {
            touched.insert(item.sheet_id);
        }
        count += 1;
    }
    if count == 0 {
        return Err(AppError::BadRequest("至少提交一份有效分数".into()));
    }
    Ok(count)
}

/// 汇总主观分 → 总分 → 及格判定；若本场全部 graded → 考试状态 graded。
async fn finalize_manual_grading(db: &DatabaseConnection, sheet_id: i32) -> AppResult<()> {
    let sheet = answer_sheet::Entity::find_by_id(sheet_id)
        .one(db)
        .await
        .map_err(map_err)?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    let items = items_of(db, sheet_id).await?;
    let subjective_done = items.iter().all(|i| {
        let q: serde_json::Value = serde_json::from_str(&i.question_snapshot).unwrap_or_default();
        let qtype = q.get("qtype").and_then(|v| v.as_str()).unwrap_or("");
        qtype != "essay" && qtype != "subjective" || i.score_x100.is_some()
    });
    if !subjective_done {
        return Ok(());
    }
    let subjective: i64 = items
        .iter()
        .filter_map(|i| {
            let q: serde_json::Value = serde_json::from_str(&i.question_snapshot).ok()?;
            let qtype = q.get("qtype").and_then(|v| v.as_str()).unwrap_or("");
            if qtype == "essay" || qtype == "subjective" {
                i.score_x100
            } else {
                None
            }
        })
        .sum();
    let objective = sheet.objective_score_x100;
    let exam = exam::Entity::find_by_id(sheet.exam_id)
        .one(db)
        .await
        .map_err(map_err)?;
    let total = objective + subjective;
    let mut active: answer_sheet::ActiveModel = sheet.into();
    active.subjective_score_x100 = Set(subjective);
    active.total_score_x100 = Set(total);
    active.status = Set(SHEET_GRADED);
    active.graded_at = Set(Some(now_rfc3339()));
    if let Some(e) = &exam {
        active.is_pass = Set(Some(if total >= e.pass_score_x100 { 1 } else { 0 }));
    }
    active.update(db).await.map_err(map_err)?;

    // 本场全部 graded → 考试 graded
    let eid = exam.as_ref().map(|e| e.id).unwrap_or(-1);
    let remaining = answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(eid))
        .filter(answer_sheet::Column::Status.ne(SHEET_GRADED))
        .count(db)
        .await
        .map_err(map_err)?;
    if remaining == 0 {
        super::exam::set_status(db, eid, potato_entity::enums::ExamStatus::Graded).await?;
    }
    Ok(())
}

// ---- 成绩 ----

#[derive(Debug, Clone, serde::Serialize)]
pub struct ResultStats {
    /// 已阅卷数量。
    pub graded: u64,
    /// 及格人数。
    pub passed: u64,
    /// 平均分，单位分。
    pub avg: f64,
    /// 最高分，单位分。
    pub max: f64,
    /// 最低分，单位分。
    pub min: f64,
    /// 待处理数量。
    pub pending: u64,
}

pub async fn result_stats(db: &DatabaseConnection, exam_id: i32) -> AppResult<ResultStats> {
    let sheets = answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .all(db)
        .await
        .map_err(map_err)?;
    let graded: Vec<_> = sheets.iter().filter(|s| s.status == SHEET_GRADED).collect();
    let passed = graded.iter().filter(|s| s.is_pass.unwrap_or(0) != 0).count() as u64;
    let pending = sheets.iter().filter(|s| s.status == SHEET_PENDING).count() as u64;
    let (avg, max, min) = if graded.is_empty() {
        (0.0, 0.0, 0.0)
    } else {
        let sum: i64 = graded.iter().map(|s| s.total_score_x100).sum();
        let max = graded.iter().map(|s| s.total_score_x100).max().unwrap_or(0);
        let min = graded.iter().map(|s| s.total_score_x100).min().unwrap_or(0);
        (
            sum as f64 / graded.len() as f64 / 100.0,
            max as f64 / 100.0,
            min as f64 / 100.0,
        )
    };
    Ok(ResultStats {
        graded: graded.len() as u64,
        passed,
        avg,
        max,
        min,
        pending,
    })
}

/// 成绩列表行。未出分的答卷分数字段为 null，前端显示「—」。
#[derive(Debug, Clone, serde::Serialize)]
pub struct ResultRow {
    /// 考生姓名。
    pub name: String,
    /// 考生账号。
    pub account: String,
    /// 切屏次数。
    pub switches: i64,
    /// 答卷对外标识，26 位 ULID。
    pub public_id: String,
    /// 答卷状态。
    pub status: SheetStatus,
    /// 交卷时间，RFC3339 字符串。
    pub submit_at: Option<String>,
    /// 判分错误说明。
    pub score_error: Option<String>,
    /// 答卷数据。
    pub sheet: answer_sheet::Model,
    /// 考生数据。
    pub candidate: exam_candidate::Model,
    /// 客观题分，单位分；未出分为 null。
    pub objective_score: Option<f64>,
    /// 主观题分，单位分；未出分为 null。
    pub subjective_score: Option<f64>,
    /// 总分，单位分；未出分为 null。
    pub total_score: Option<f64>,
    /// 是否及格；未出分为 null。
    pub is_pass: Option<bool>,
    /// 切屏次数。
    pub switch_count: i64,
}

/// 成绩列表：排除作答中的答卷；及格筛选只命中已出分的答卷。
pub async fn results(
    db: &DatabaseConnection,
    exam_id: i32,
    kw: Option<&str>,
    pass_filter: Option<&str>,
    page: u64,
    page_size: u64,
) -> AppResult<(Vec<ResultRow>, u64, ResultStats)> {
    let sheets = list_by_exam(db, exam_id).await?;
    let mut rows = Vec::new();
    for s in sheets {
        if s.status == SHEET_IN_PROGRESS {
            continue;
        }
        let Some(c) = exam_candidate::Entity::find_by_id(s.candidate_id)
            .one(db)
            .await
            .map_err(map_err)?
        else { continue };
        if let Some(k) = kw.filter(|k| !k.is_empty()) {
            if !c.name.contains(k) && !c.account.contains(k) {
                continue;
            }
        }
        // is_pass 为空表示待阅卷 / 判分失败：既不算及格也不算不及格。
        match pass_filter.unwrap_or("all") {
            "pass" if s.is_pass != Some(1) => continue,
            "fail" if s.is_pass != Some(0) => continue,
            "pending" if s.status != SHEET_PENDING && s.status != SHEET_SUBMITTED => continue,
            _ => {}
        }
        let switches = switch_count(db, s.id).await?;
        let graded = s.status == SHEET_GRADED;
        let score = |x100: i64| graded.then_some(x100 as f64 / 100.0);
        rows.push(ResultRow {
            name: c.name.clone(),
            account: c.account.clone(),
            switches,
            public_id: s.public_id.clone(),
            status: s.status,
            submit_at: s.submit_at.clone(),
            score_error: s.score_error.clone(),
            is_pass: s.is_pass.map(|v| v != 0),
            objective_score: score(s.objective_score_x100),
            subjective_score: score(s.subjective_score_x100),
            total_score: score(s.total_score_x100),
            sheet: s,
            candidate: c,
            switch_count: switches,
        });
    }
    let stats = result_stats(db, exam_id).await?;
    let total = rows.len() as u64;
    let (page, page_size, _) = pagination(page, page_size, 10, &[10, 20, 50]);
    let page = super::clamp_page(page, total, page_size);
    let start = ((page - 1) * page_size) as usize;
    let end = (start + page_size as usize).min(rows.len());
    Ok((rows[start..end].to_vec(), total, stats))
}

/// 题目正确率（限本场已交卷答卷，最多 12 题，按作答次数排序）。
/// 聚合键为题目快照 public_id，因此自建题（question_id 为空）同样计入。
#[derive(Debug, Clone, serde::Serialize)]
pub struct QuestionStatRow {
    pub public_id: String,
    /// 题干文本。
    pub stem: String,
    /// 题目类型。
    pub qtype: potato_core::sampling::QuestionType,
    /// 作答次数。
    pub answered: u64,
    /// 正确次数。
    pub correct: u64,
    /// 正确率。
    pub rate: f64,
}

pub async fn question_stats(db: &DatabaseConnection, exam_id: i32) -> AppResult<Vec<QuestionStatRow>> {
    let sheets = answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .filter(answer_sheet::Column::Status.ne(SHEET_IN_PROGRESS))
        .all(db)
        .await
        .map_err(map_err)?;
    let mut map: std::collections::HashMap<String, QuestionStatRow> = std::collections::HashMap::new();
    for s in sheets {
        for item in items_of(db, s.id).await? {
            if item.answer.is_none() {
                continue;
            }
            // 逐题按自身快照聚合：题库题与自建题共用 public_id 口径。
            let Ok(q) = serde_json::from_str::<FrozenQuestion>(&item.question_snapshot) else {
                continue;
            };
            if q.public_id.is_empty() {
                continue;
            }
            let entry = map.entry(q.public_id.clone()).or_insert_with(|| QuestionStatRow {
                public_id: q.public_id.clone(),
                stem: q.stem.clone(),
                qtype: q.qtype,
                answered: 0,
                correct: 0,
                rate: 0.0,
            });
            entry.answered += 1;
            // 主观题没有对错标记，作答次数计入，正确次数与正确率保持 0（前端按题型显示「—」）。
            if item.is_correct.unwrap_or(0) != 0 {
                entry.correct += 1;
            }
        }
    }
    let mut rows: Vec<_> = map.into_values().collect();
    for r in &mut rows {
        r.rate = if r.answered == 0 {
            0.0
        } else {
            r.correct as f64 / r.answered as f64
        };
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.answered));
    rows.truncate(12);
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use potato_core::sampling::{Difficulty, FrozenOption, QuestionType};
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

    /// 单选快照：A 为正确选项，其余为错误选项。
    fn radio_snapshot(question_id: Option<i32>, score_x100: i64) -> FrozenQuestion {
        FrozenQuestion {
            public_id: new_ulid(),
            question_id,
            qtype: QuestionType::Radio,
            stem: "单选题题干".to_owned(),
            options: ["A", "B", "C", "D"]
                .iter()
                .map(|label| FrozenOption {
                    label: (*label).to_owned(),
                    content: format!("选项 {label}"),
                    is_correct: *label == "A",
                })
                .collect(),
            answer: vec!["A".to_owned()],
            analysis: "解析".to_owned(),
            score_x100,
            difficulty: Difficulty::Easy,
        }
    }

    /// 建一场考试，返回 (考试, 考生)。
    async fn test_exam(
        db: &DatabaseConnection,
        pass_score_x100: i64,
    ) -> (exam::Model, exam_candidate::Model) {
        let paper = super::super::paper::create(db, "单元测试卷", 10000)
            .await
            .expect("建试卷");
        let now = chrono::Utc::now();
        let e = super::super::exam::create(
            db,
            super::super::exam::NewExam {
                name: "单元测试考试".to_owned(),
                session_name: "第 1 场".to_owned(),
                paper_id: paper.id,
                earliest_enter_at: (now - chrono::Duration::hours(1)).to_rfc3339(),
                latest_enter_at: (now + chrono::Duration::hours(1)).to_rfc3339(),
                duration_minutes: 60,
                notice: None,
                pass_score_x100,
                unified_password_hash: "not-used".to_owned(),
                multi_score_strategy: None,
            },
        )
        .await
        .expect("建考试");
        let c = super::super::exam::add_candidate(db, e.id, "张伟", "A001", None)
            .await
            .expect("加名单");
        (e, c)
    }

    /// 建一张指定状态的答卷，逐题写入快照与作答。
    async fn sheet_with_status(
        db: &DatabaseConnection,
        exam_id: i32,
        candidate_id: i32,
        status: SheetStatus,
        items: &[(FrozenQuestion, Option<&str>)],
    ) -> answer_sheet::Model {
        let submitted = status != SHEET_IN_PROGRESS;
        let sheet = answer_sheet::ActiveModel {
            public_id: Set(new_ulid()),
            exam_id: Set(exam_id),
            candidate_id: Set(candidate_id),
            paper_snapshot: Set(serde_json::to_string(&items.iter().map(|(q, _)| q).collect::<Vec<_>>()).unwrap()),
            started_at: Set(now_rfc3339()),
            submit_at: Set(submitted.then(now_rfc3339)),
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
        .insert(db)
        .await
        .expect("建答卷");
        for (q, answer) in items {
            answer_item::ActiveModel {
                public_id: Set(new_ulid()),
                sheet_id: Set(sheet.id),
                question_id: Set(q.question_id),
                question_snapshot: Set(serde_json::to_string(q).unwrap()),
                answer: Set(answer.map(str::to_owned)),
                score_x100: Set(None),
                is_correct: Set(None),
                graded_by: Set(None),
                graded_at: Set(None),
                comment: Set(None),
                ..Default::default()
            }
            .insert(db)
            .await
            .expect("建答案项");
        }
        sheet
    }

    /// 建一张已交卷的答卷（status=submitted）。
    async fn submitted_sheet(
        db: &DatabaseConnection,
        exam_id: i32,
        candidate_id: i32,
        items: &[(FrozenQuestion, Option<&str>)],
    ) -> answer_sheet::Model {
        sheet_with_status(db, exam_id, candidate_id, SHEET_SUBMITTED, items).await
    }

    /// 建一张指定状态的答卷，并指定 started_at（超时结算用）。
    async fn sheet_started_at(
        db: &DatabaseConnection,
        exam_id: i32,
        candidate_id: i32,
        status: SheetStatus,
        started_at: &str,
    ) -> answer_sheet::Model {
        answer_sheet::ActiveModel {
            public_id: Set(new_ulid()),
            exam_id: Set(exam_id),
            candidate_id: Set(candidate_id),
            paper_snapshot: Set("[]".to_owned()),
            started_at: Set(started_at.to_owned()),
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

    /// 往答卷塞一个快照非法的作答项，返回其 public_id。
    async fn broken_snapshot_item(db: &DatabaseConnection, sheet_id: i32) -> String {
        let public_id = new_ulid();
        answer_item::ActiveModel {
            public_id: Set(public_id.clone()),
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
        .insert(db)
        .await
        .expect("建非法快照作答项");
        public_id
    }

    async fn reload_sheet(db: &DatabaseConnection, id: i32) -> answer_sheet::Model {
        answer_sheet::Entity::find_by_id(id)
            .one(db)
            .await
            .expect("查答卷")
            .expect("答卷存在")
    }

    /// 主观题快照。
    fn essay_snapshot(question_id: Option<i32>, score_x100: i64) -> FrozenQuestion {
        let mut q = radio_snapshot(question_id, score_x100);
        q.qtype = QuestionType::Essay;
        q.stem = "主观题题干".to_owned();
        q.options = vec![];
        q.answer = vec![];
        q
    }

    /// 再给本场考试加一名考生。
    async fn extra_candidate(
        db: &DatabaseConnection,
        exam_id: i32,
        name: &str,
        account: &str,
    ) -> exam_candidate::Model {
        super::super::exam::add_candidate(db, exam_id, name, account, None)
            .await
            .expect("加名单")
    }

    #[tokio::test]
    async fn score_sheet_grades_adhoc_question_without_question_id() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        // 自建题：question_id 为空，卷面快照为空数组。
        let sheet = submitted_sheet(&db, e.id, c.id, &[(radio_snapshot(None, 10000), Some(r#"["A"]"#))]).await;
        score_sheet(&db, sheet.id, "no_partial").await.expect("判分");

        let got = answer_sheet::Entity::find_by_id(sheet.id)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(got.objective_score_x100, 10000, "自建题单选答对应得满分");
        assert_eq!(got.total_score_x100, 10000);
        assert_eq!(got.is_pass, Some(1));
        assert_eq!(got.status, SHEET_GRADED);
        let item = items_of(&db, sheet.id).await.unwrap().remove(0);
        assert_eq!(item.score_x100, Some(10000));
        assert_eq!(item.is_correct, Some(1));
    }

    #[tokio::test]
    async fn score_sheet_gives_zero_for_wrong_adhoc_answer() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        let sheet = submitted_sheet(&db, e.id, c.id, &[(radio_snapshot(None, 10000), Some(r#"["B"]"#))]).await;
        score_sheet(&db, sheet.id, "no_partial").await.expect("判分");

        let got = answer_sheet::Entity::find_by_id(sheet.id)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(got.objective_score_x100, 0);
        assert_eq!(got.total_score_x100, 0);
        assert_eq!(got.is_pass, Some(0));
        let item = items_of(&db, sheet.id).await.unwrap().remove(0);
        assert_eq!(item.score_x100, Some(0));
        assert_eq!(item.is_correct, Some(0));
    }

    #[tokio::test]
    async fn score_sheet_still_grades_bank_question_and_skips_essay() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        let mut essay = radio_snapshot(None, 2000);
        essay.qtype = QuestionType::Essay;
        essay.options = vec![];
        essay.answer = vec![];
        let sheet = submitted_sheet(
            &db,
            e.id,
            c.id,
            &[
                (radio_snapshot(Some(7), 3000), Some(r#"["A"]"#)),
                (essay, Some(r#"["我的答案"]"#)),
            ],
        )
        .await;
        score_sheet(&db, sheet.id, "no_partial").await.expect("判分");

        let got = answer_sheet::Entity::find_by_id(sheet.id)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(got.objective_score_x100, 3000, "题库题判分不受影响");
        assert_eq!(got.status, SHEET_PENDING, "含主观题进入待阅卷");
        assert_eq!(got.total_score_x100, 0, "主观题未阅时不结算总分");
    }

    #[tokio::test]
    async fn score_sheet_honors_multi_strategy_for_adhoc_question() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        let mut q = radio_snapshot(None, 4000);
        q.qtype = QuestionType::Multiple;
        q.answer = vec!["A".to_owned(), "C".to_owned()];
        let sheet = submitted_sheet(&db, e.id, c.id, &[(q, Some(r#"["A"]"#))]).await;

        score_sheet(&db, sheet.id, "partial").await.expect("判分");
        let got = answer_sheet::Entity::find_by_id(sheet.id)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(got.objective_score_x100, 2000, "少选无错选按 partial 得半分");
        let item = items_of(&db, sheet.id).await.unwrap().remove(0);
        assert_eq!(item.is_correct, Some(0), "半分不计为正确");
    }

    #[tokio::test]
    async fn retake_deletes_behavior_events_with_old_sheet() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        let sheet = submitted_sheet(
            &db,
            e.id,
            c.id,
            &[(radio_snapshot(None, 10000), Some(r#"["A"]"#))],
        )
        .await;
        let old_sheet_id = sheet.id;
        record_event(&db, old_sheet_id, "switch_screen", None)
            .await
            .expect("记切屏事件");
        record_event(&db, old_sheet_id, "switch_screen", None)
            .await
            .expect("记切屏事件");
        assert_eq!(switch_count(&db, old_sheet_id).await.unwrap(), 2);

        retake(&db, e.id, c.id).await.expect("补考");

        assert_eq!(
            switch_count(&db, old_sheet_id).await.unwrap(),
            0,
            "旧答卷的行为事件随答卷删除"
        );
        assert!(
            answer_sheet::Entity::find_by_id(old_sheet_id)
                .one(&db)
                .await
                .unwrap()
                .is_none(),
            "旧答卷已删除"
        );
        assert!(items_of(&db, old_sheet_id).await.unwrap().is_empty(), "旧答案项已删除");
        let candidate = exam_candidate::Entity::find_by_id(c.id)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(candidate.attempts_used, 1);

        // 新答卷复用同一 rowid 时，不应继承旧答卷的切屏事件。
        let reused = answer_sheet::ActiveModel {
            id: Set(old_sheet_id),
            public_id: Set(new_ulid()),
            exam_id: Set(e.id),
            candidate_id: Set(c.id),
            paper_snapshot: Set("[]".to_owned()),
            started_at: Set(now_rfc3339()),
            submit_at: Set(None),
            submit_type: Set(None),
            objective_score_x100: Set(0),
            subjective_score_x100: Set(0),
            total_score_x100: Set(0),
            is_pass: Set(None),
            status: Set(SHEET_IN_PROGRESS),
            score_attempts: Set(0),
            score_error: Set(None),
            graded_at: Set(None),
        }
        .insert(&db)
        .await
        .expect("建新答卷");
        assert_eq!(reused.id, old_sheet_id);
        assert_eq!(switch_count(&db, reused.id).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn grading_summary_counts_only_submitted_sheets() {
        let db = test_db().await;
        let (e, c1) = test_exam(&db, 6000).await;
        let c2 = extra_candidate(&db, e.id, "李四", "A002").await;
        let c3 = extra_candidate(&db, e.id, "王五", "A003").await;
        sheet_with_status(&db, e.id, c1.id, SHEET_IN_PROGRESS, &[]).await;
        sheet_with_status(
            &db,
            e.id,
            c2.id,
            SHEET_SUBMITTED,
            &[(radio_snapshot(None, 10000), Some(r#"["A"]"#))],
        )
        .await;
        sheet_with_status(
            &db,
            e.id,
            c3.id,
            SHEET_PENDING,
            &[(essay_snapshot(None, 2000), Some(r#"["答"]"#))],
        )
        .await;

        let summary = grading_summary(&db, e.id).await.expect("阅卷汇总");
        assert_eq!(summary.submitted, 2, "已交卷口径不含 in_progress");
        assert_eq!(summary.total, 3, "total 仍为本场全部答卷");
        assert_eq!(summary.pending, 1);
        assert_eq!(summary.graded, 0);
    }

    #[tokio::test]
    async fn grading_by_person_excludes_in_progress() {
        let db = test_db().await;
        let (e, c1) = test_exam(&db, 6000).await;
        let c2 = extra_candidate(&db, e.id, "李四", "A002").await;
        sheet_with_status(&db, e.id, c1.id, SHEET_IN_PROGRESS, &[]).await;
        sheet_with_status(
            &db,
            e.id,
            c2.id,
            SHEET_SUBMITTED,
            &[(radio_snapshot(None, 10000), Some(r#"["A"]"#))],
        )
        .await;

        let (rows, total, summary) = grading_by_person(&db, e.id, None, 1, 10)
            .await
            .expect("按人阅卷列表");
        assert_eq!(total, 1, "作答中的答卷不进阅卷池");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].account, "A002");
        assert_eq!(rows[0].status, SHEET_SUBMITTED, "行内带答卷状态");
        assert_eq!(summary.submitted, 1);
        assert!(rows.iter().all(|r| r.status != SHEET_IN_PROGRESS));
    }

    #[tokio::test]
    async fn grading_by_person_hides_scores_until_graded() {
        let db = test_db().await;
        let (e, c1) = test_exam(&db, 6000).await;
        let c2 = extra_candidate(&db, e.id, "李四", "A002").await;
        let c3 = extra_candidate(&db, e.id, "王五", "A003").await;
        // 待阅卷：主观题未落分，三个分数字段都应为 None（与成绩列表、答卷详情一致）。
        sheet_with_status(
            &db,
            e.id,
            c1.id,
            SHEET_PENDING,
            &[(essay_snapshot(None, 2000), Some(r#"["答"]"#))],
        )
        .await;
        // 判分失败：同样不下发分数。
        sheet_with_status(
            &db,
            e.id,
            c3.id,
            SHEET_FAILED,
            &[(radio_snapshot(None, 10000), Some(r#"["A"]"#))],
        )
        .await;
        // 已出分：纯客观题判分后直接进入 graded。
        let graded = submitted_sheet(
            &db,
            e.id,
            c2.id,
            &[(radio_snapshot(None, 10000), Some(r#"["A"]"#))],
        )
        .await;
        score_sheet(&db, graded.id, "no_partial").await.expect("判分");

        let (rows, total, _) = grading_by_person(&db, e.id, None, 1, 10)
            .await
            .expect("按人阅卷列表");
        assert_eq!(total, 3);

        let pending_row = rows
            .iter()
            .find(|r| r.status == SHEET_PENDING)
            .expect("待阅卷行");
        assert_eq!(pending_row.objective_score, None, "待阅卷不下发 0.0");
        assert_eq!(pending_row.subjective_score, None);
        assert_eq!(pending_row.total_score, None);

        let failed_row = rows
            .iter()
            .find(|r| r.status == SHEET_FAILED)
            .expect("判分失败行");
        assert_eq!(failed_row.objective_score, None, "判分失败不下发 0.0");
        assert_eq!(failed_row.subjective_score, None);
        assert_eq!(failed_row.total_score, None);

        let graded_row = rows
            .iter()
            .find(|r| r.status == SHEET_GRADED)
            .expect("已出分行");
        assert_eq!(graded_row.objective_score, Some(100.0));
        assert_eq!(graded_row.subjective_score, Some(0.0));
        assert_eq!(graded_row.total_score, Some(100.0));
    }

    #[tokio::test]
    async fn grading_by_question_excludes_in_progress() {
        let db = test_db().await;
        let (e, c1) = test_exam(&db, 6000).await;
        let c2 = extra_candidate(&db, e.id, "李四", "A002").await;
        let essay = essay_snapshot(None, 2000);
        // 同一道题（同一份快照）分别出现在作答中与待阅卷答卷里。
        sheet_with_status(
            &db,
            e.id,
            c1.id,
            SHEET_IN_PROGRESS,
            &[(essay.clone(), Some(r#"["未交卷作答"]"#))],
        )
        .await;
        sheet_with_status(
            &db,
            e.id,
            c2.id,
            SHEET_PENDING,
            &[(essay.clone(), Some(r#"["已交卷作答"]"#))],
        )
        .await;

        let (groups, total) = grading_by_question(&db, e.id, 1, 10)
            .await
            .expect("按题阅卷列表");
        assert_eq!(total, 1, "只有一道题待阅");
        let group = &groups[0];
        assert_eq!(group.public_id, essay.public_id, "分组键为快照 public_id");
        assert_eq!(group.ungraded_count, 1, "作答中答卷不计入待阅份数");
        assert_eq!(group.items.len(), 1);
        assert_eq!(group.items[0].account, "A002");
        assert_eq!(group.items[0].status, SHEET_PENDING);
    }

    #[tokio::test]
    async fn grade_item_rejects_in_progress_sheet() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        let sheet = sheet_with_status(
            &db,
            e.id,
            c.id,
            SHEET_IN_PROGRESS,
            &[(essay_snapshot(None, 2000), Some(r#"["答"]"#))],
        )
        .await;
        let item = items_of(&db, sheet.id).await.unwrap().remove(0);

        let err = grade_item(&db, &item.public_id, 1000, None, 1)
            .await
            .expect_err("未交卷答卷不能打分");
        assert!(
            matches!(&err, AppError::Conflict(m) if m.contains("尚未交卷")),
            "应返回状态冲突错误，实际: {err:?}"
        );
        let after = items_of(&db, sheet.id).await.unwrap().remove(0);
        assert_eq!(after.score_x100, None, "未落分");
    }

    #[tokio::test]
    async fn results_exclude_in_progress_and_filter_by_pass() {
        let db = test_db().await;
        let (e, c1) = test_exam(&db, 6000).await;
        let c2 = extra_candidate(&db, e.id, "李四", "A002").await;
        let c3 = extra_candidate(&db, e.id, "王五", "A003").await;
        let c4 = extra_candidate(&db, e.id, "赵六", "A004").await;

        // 作答中：不进成绩列表。
        sheet_with_status(&db, e.id, c1.id, SHEET_IN_PROGRESS, &[]).await;
        // 待阅卷（is_pass 为空、分数未出）。
        sheet_with_status(
            &db,
            e.id,
            c2.id,
            SHEET_PENDING,
            &[(essay_snapshot(None, 2000), Some(r#"["答"]"#))],
        )
        .await;
        // 已出分的及格 / 不及格答卷各一份。
        let pass = submitted_sheet(&db, e.id, c3.id, &[(radio_snapshot(None, 10000), Some(r#"["A"]"#))]).await;
        score_sheet(&db, pass.id, "no_partial").await.expect("判分");
        let fail = submitted_sheet(&db, e.id, c4.id, &[(radio_snapshot(None, 10000), Some(r#"["B"]"#))]).await;
        score_sheet(&db, fail.id, "no_partial").await.expect("判分");

        let (rows, total, _) = results(&db, e.id, None, Some("all"), 1, 10)
            .await
            .expect("成绩列表");
        assert_eq!(total, 3, "作答中答卷不进成绩列表");
        assert!(rows.iter().all(|r| r.status != SHEET_IN_PROGRESS));
        let pending_row = rows.iter().find(|r| r.status == SHEET_PENDING).expect("待阅卷行");
        assert_eq!(pending_row.is_pass, None);
        assert_eq!(pending_row.total_score, None, "未出分不返回 0.0");
        assert_eq!(pending_row.objective_score, None);
        assert_eq!(pending_row.subjective_score, None);
        let pass_row = rows.iter().find(|r| r.account == "A003").expect("及格行");
        assert_eq!(pass_row.is_pass, Some(true));
        assert_eq!(pass_row.total_score, Some(100.0));

        let (fail_rows, fail_total, _) = results(&db, e.id, None, Some("fail"), 1, 10)
            .await
            .expect("不及格筛选");
        assert_eq!(fail_total, 1, "只有 is_pass=0 命中不及格");
        assert_eq!(fail_rows[0].account, "A004");
        assert!(fail_rows.iter().all(|r| r.is_pass == Some(false)));

        let (pass_rows, pass_total, _) = results(&db, e.id, None, Some("pass"), 1, 10)
            .await
            .expect("及格筛选");
        assert_eq!(pass_total, 1);
        assert_eq!(pass_rows[0].account, "A003");
        assert!(pass_rows.iter().all(|r| r.is_pass == Some(true)));
    }

    #[tokio::test]
    async fn question_stats_include_adhoc_question() {
        let db = test_db().await;
        let (e, c1) = test_exam(&db, 6000).await;
        let c2 = extra_candidate(&db, e.id, "李四", "A002").await;
        let adhoc = radio_snapshot(None, 3000);
        let bank = radio_snapshot(Some(7), 3000);
        let essay = essay_snapshot(None, 2000);

        let sheet = submitted_sheet(
            &db,
            e.id,
            c1.id,
            &[
                (adhoc.clone(), Some(r#"["A"]"#)),
                (bank.clone(), Some(r#"["A"]"#)),
                (essay.clone(), Some(r#"["主观作答"]"#)),
            ],
        )
        .await;
        score_sheet(&db, sheet.id, "no_partial").await.expect("判分");
        // 作答中答卷的作答不计入正确率。
        sheet_with_status(
            &db,
            e.id,
            c2.id,
            SHEET_IN_PROGRESS,
            &[(adhoc.clone(), Some(r#"["B"]"#))],
        )
        .await;

        let rows = question_stats(&db, e.id).await.expect("题目正确率");
        assert_eq!(rows.len(), 3, "两道客观题与一道主观题都进统计");
        let adhoc_row = rows
            .iter()
            .find(|r| r.public_id == adhoc.public_id)
            .expect("自建题（question_id 为空）必须进入统计");
        assert_eq!(adhoc_row.answered, 1);
        assert_eq!(adhoc_row.correct, 1);
        assert_eq!(adhoc_row.rate, 1.0);
        assert!(rows.iter().any(|r| r.public_id == bank.public_id));
        let essay_row = rows
            .iter()
            .find(|r| r.public_id == essay.public_id)
            .expect("主观题行也列出，仅不计正确率");
        assert_eq!(essay_row.answered, 1);
        assert_eq!(essay_row.correct, 0);
    }

    #[tokio::test]
    async fn grade_by_question_batches_same_snapshot_public_id() {
        let db = test_db().await;
        let (e, c1) = test_exam(&db, 6000).await;
        let c2 = extra_candidate(&db, e.id, "李四", "A002").await;
        // 随机抽题场景下同一道题在不同答卷里的快照 public_id 一致，可作为阅卷键。
        let essay = essay_snapshot(Some(9), 2000);
        let s1 = sheet_with_status(
            &db,
            e.id,
            c1.id,
            SHEET_PENDING,
            &[(essay.clone(), Some(r#"["张三的作答"]"#))],
        )
        .await;
        let s2 = sheet_with_status(
            &db,
            e.id,
            c2.id,
            SHEET_PENDING,
            &[(essay.clone(), Some(r#"["李四的作答"]"#))],
        )
        .await;

        let i1 = items_of(&db, s1.id).await.unwrap().remove(0);
        let i2 = items_of(&db, s2.id).await.unwrap().remove(0);
        assert_eq!(item_question_public_id(&i1).as_deref(), Some(essay.public_id.as_str()));
        assert_eq!(
            item_question_public_id(&i2).as_deref(),
            Some(essay.public_id.as_str()),
            "同一题在多份答卷的快照 public_id 一致"
        );

        let count = grade_items_batch(
            &db,
            vec![
                (i1.public_id.clone(), 2000, Some("满分".to_owned())),
                (i2.public_id.clone(), 1000, None),
            ],
            1,
        )
        .await
        .expect("按题批量打分");
        assert_eq!(count, 2);
        let got1 = answer_sheet::Entity::find_by_id(s1.id).one(&db).await.unwrap().unwrap();
        let got2 = answer_sheet::Entity::find_by_id(s2.id).one(&db).await.unwrap().unwrap();
        assert_eq!(got1.subjective_score_x100, 2000);
        assert_eq!(got1.status, SHEET_GRADED);
        assert_eq!(got2.subjective_score_x100, 1000);
        assert_eq!(got2.status, SHEET_GRADED);
    }

    #[tokio::test]
    async fn score_sheet_records_error_on_invalid_snapshot() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        let sheet = submitted_sheet(&db, e.id, c.id, &[]).await;
        let item_public_id = broken_snapshot_item(&db, sheet.id).await;

        score_sheet(&db, sheet.id, "no_partial").await.expect("判分调用本身不报错");

        let got = reload_sheet(&db, sheet.id).await;
        assert_eq!(got.score_attempts, 1, "解析失败计一次尝试");
        assert_eq!(got.status, SHEET_SUBMITTED, "未达三次仍待判分，不按 0 分入库");
        assert_eq!(got.objective_score_x100, 0);
        let err = got.score_error.expect("应记录错误信息");
        assert!(err.contains("快照解析失败"), "错误应说明快照解析失败: {err}");
        assert!(err.contains(&item_public_id), "错误应包含作答项 public_id: {err}");
        assert!(err.contains(&sheet.id.to_string()), "错误应包含答卷 id: {err}");
    }

    #[tokio::test]
    async fn score_sheet_marks_failed_after_three_invalid_snapshots() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        let sheet = submitted_sheet(&db, e.id, c.id, &[]).await;
        broken_snapshot_item(&db, sheet.id).await;

        score_sheet(&db, sheet.id, "no_partial").await.expect("第 1 次判分");
        assert_eq!(reload_sheet(&db, sheet.id).await.score_attempts, 1);
        score_sheet(&db, sheet.id, "no_partial").await.expect("第 2 次判分");
        let second = reload_sheet(&db, sheet.id).await;
        assert_eq!(second.score_attempts, 2);
        assert_eq!(second.status, SHEET_SUBMITTED, "两次失败仍待判分");
        score_sheet(&db, sheet.id, "no_partial").await.expect("第 3 次判分");

        let got = reload_sheet(&db, sheet.id).await;
        assert_eq!(got.score_attempts, 3);
        assert_eq!(got.status, SHEET_FAILED, "连续三次失败转 score_failed");
    }

    #[tokio::test]
    async fn score_sheet_clears_attempts_on_success() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        let sheet = submitted_sheet(&db, e.id, c.id, &[(radio_snapshot(None, 10000), Some(r#"["A"]"#))]).await;
        // 模拟前两次判分失败留下的计数。
        answer_sheet::Entity::update_many()
            .filter(answer_sheet::Column::Id.eq(sheet.id))
            .set(answer_sheet::ActiveModel {
                score_attempts: Set(2),
                score_error: Set(Some("上一次失败".to_owned())),
                ..Default::default()
            })
            .exec(&db)
            .await
            .expect("预置失败计数");

        score_sheet(&db, sheet.id, "no_partial").await.expect("判分");

        let got = reload_sheet(&db, sheet.id).await;
        assert_eq!(got.status, SHEET_GRADED);
        assert_eq!(got.score_attempts, 0, "成功后清零尝试次数");
        assert_eq!(got.score_error, None, "成功后清空错误信息");
    }

    #[tokio::test]
    async fn settle_expired_uses_deadline_as_submit_at() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        super::super::exam::update(
            &db,
            e.id,
            super::super::exam::ExamPatch {
                duration_minutes: Some(10),
                ..Default::default()
            },
        )
        .await
        .expect("改考试时长");
        let started = chrono::Utc::now() - chrono::Duration::minutes(30);
        let sheet = sheet_started_at(&db, e.id, c.id, SHEET_IN_PROGRESS, &started.to_rfc3339()).await;

        assert!(settle_expired(&db, &sheet).await.expect("超时结算"), "超时答卷应结算");

        let got = reload_sheet(&db, sheet.id).await;
        assert_eq!(got.status, SHEET_SUBMITTED);
        assert_eq!(got.submit_type, Some(SubmitType::Timeout));
        let submit_at = super::super::parse_rfc3339(got.submit_at.as_deref().expect("交卷时间"))
            .expect("交卷时间合法");
        let now = chrono::Utc::now();
        assert!(
            submit_at < now - chrono::Duration::minutes(15),
            "交卷时间取截止时刻（约 20 分钟前），不应是发现时刻: {submit_at}"
        );
        assert!(
            submit_at >= started + chrono::Duration::minutes(10),
            "交卷时间不得早于 started_at + 时长: {submit_at}"
        );
    }

    #[tokio::test]
    async fn settle_expired_skips_broken_started_at_without_error() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        let sheet = sheet_started_at(&db, e.id, c.id, SHEET_IN_PROGRESS, "不是时间").await;

        assert!(
            !settle_expired(&db, &sheet).await.expect("坏 started_at 不返回错误"),
            "无法判定超时，按未结算处理"
        );
        assert_eq!(reload_sheet(&db, sheet.id).await.status, SHEET_IN_PROGRESS);
    }

    #[tokio::test]
    async fn find_submitted_by_id_only_returns_submitted() {
        let db = test_db().await;
        let (e, c1) = test_exam(&db, 6000).await;
        let c2 = extra_candidate(&db, e.id, "李四", "A002").await;
        let c3 = extra_candidate(&db, e.id, "王五", "A003").await;
        let submitted = submitted_sheet(&db, e.id, c1.id, &[]).await;
        let in_progress = sheet_with_status(&db, e.id, c2.id, SHEET_IN_PROGRESS, &[]).await;
        let pending = sheet_with_status(&db, e.id, c3.id, SHEET_PENDING, &[]).await;

        let found = find_submitted_by_id(&db, submitted.id)
            .await
            .expect("查询待判分答卷")
            .expect("submitted 答卷应返回");
        assert_eq!(found.id, submitted.id);
        assert_eq!(found.status, SHEET_SUBMITTED);
        assert!(find_submitted_by_id(&db, in_progress.id).await.unwrap().is_none());
        assert!(find_submitted_by_id(&db, pending.id).await.unwrap().is_none());
        assert!(find_submitted_by_id(&db, 99999).await.unwrap().is_none());
    }

    /// 统计某答卷某类型事件条数。
    async fn event_count(db: &DatabaseConnection, sheet_id: i32, event_type: &str) -> u64 {
        exam_event::Entity::find()
            .filter(exam_event::Column::SheetId.eq(sheet_id))
            .filter(exam_event::Column::EventType.eq(event_type))
            .count(db)
            .await
            .expect("统计事件")
    }

    #[tokio::test]
    async fn submit_writes_single_event_and_is_idempotent() {
        let db = test_db().await;
        let (e, c) = test_exam(&db, 6000).await;
        let sheet = sheet_with_status(&db, e.id, c.id, SHEET_IN_PROGRESS, &[]).await;

        assert!(submit(&db, sheet.id, "manual").await.expect("首次交卷"), "作答中答卷应交卷成功");

        let got = reload_sheet(&db, sheet.id).await;
        assert_eq!(got.status, SHEET_SUBMITTED, "交卷后状态为 submitted");
        assert_eq!(event_count(&db, sheet.id, "submit").await, 1, "首次交卷写 1 条 submit 事件");

        assert!(
            !submit(&db, sheet.id, "manual").await.expect("重复交卷幂等"),
            "已交卷答卷重复提交不改变状态"
        );
        assert_eq!(
            event_count(&db, sheet.id, "submit").await,
            1,
            "重复提交不重复写 submit 事件"
        );
    }
}
