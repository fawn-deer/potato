//! 答卷 / 逐题答案 / 判分结果 / 阅卷 / 成绩 仓储。

use potato_core::sampling::{sample_paper_with_seed, FrozenQuestion};
use potato_core::{AppError, AppResult};
use potato_entity::{
    answer_item, answer_sheet, exam, exam_candidate, exam_event,
    enums::{EventType, SheetStatus, SubmitType},
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, TransactionTrait,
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
pub async fn submit(
    db: &DatabaseConnection,
    sheet_id: i32,
    submit_type: &str,
) -> AppResult<bool> {
    let result = answer_sheet::Entity::update_many()
        .filter(answer_sheet::Column::Id.eq(sheet_id))
        .filter(answer_sheet::Column::Status.eq(SHEET_IN_PROGRESS))
        .set(answer_sheet::ActiveModel {
            status: Set(SHEET_SUBMITTED),
            submit_at: Set(Some(now_rfc3339())),
            submit_type: Set(Some(SubmitType::parse(submit_type))),
            ..Default::default()
        })
        .exec(db)
        .await
        .map_err(map_err)?;
    Ok(result.rows_affected > 0)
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
pub async fn settle_expired(
    db: &DatabaseConnection,
    sheet: &answer_sheet::Model,
) -> AppResult<bool> {
    let started = super::parse_rfc3339(&sheet.started_at)?;
    let exam = exam::Entity::find_by_id(sheet.exam_id)
        .one(db)
        .await
        .map_err(map_err)?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let now = chrono::Utc::now();
    if (now - started).num_seconds() < exam.duration_minutes * 60 {
        return Ok(false);
    }
    let result = answer_sheet::Entity::update_many()
        .filter(answer_sheet::Column::Id.eq(sheet.id))
        .filter(answer_sheet::Column::Status.eq(SHEET_IN_PROGRESS))
        .set(answer_sheet::ActiveModel {
            status: Set(SHEET_SUBMITTED),
            submit_at: Set(Some(now_rfc3339())),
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
/// 失败时 score_attempts += 1，连续 3 次 → score_failed。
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
            let Ok(q) = serde_json::from_str::<FrozenQuestion>(&item.question_snapshot) else {
                continue;
            };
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
            let mut active: answer_sheet::ActiveModel = sheet.into();
            active.objective_score_x100 = Set(objective);
            active.status = Set(if has_subjective {
                SHEET_PENDING
            } else {
                SHEET_GRADED
            });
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
            active.score_error = Set(None);
            active.update(&txn).await.map_err(map_err)?;
            txn.commit().await.map_err(map_err)?;
        }
        Err(e) => {
            let attempts = sheet.score_attempts + 1;
            let mut active: answer_sheet::ActiveModel = sheet.into();
            active.score_attempts = Set(attempts);
            active.score_error = Set(Some(e.to_string()));
            if attempts >= 3 {
                active.status = Set(SHEET_FAILED);
            }
            active.update(db).await.map_err(map_err)?;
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
    /// 客观题分，单位分。
    pub objective_score: f64,
    /// 主观题分，单位分。
    pub subjective_score: f64,
    /// 总分，单位分。
    pub total_score: f64,
    /// 是否及格。
    pub is_pass: Option<bool>,
    /// 答卷状态。
    pub status: SheetStatus,
    /// 切屏次数。
    pub switch_count: i64,
    /// 交卷时间。
    pub submit_at: Option<String>,
}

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
        rows.push(GradingPersonRow {
            name: c.name.clone(),
            account: c.account.clone(),
            switches,
            is_pass: s.is_pass.map(|v| v != 0),
            objective_score: s.objective_score_x100 as f64 / 100.0,
            subjective_score: s.subjective_score_x100 as f64 / 100.0,
            total_score: s.total_score_x100 as f64 / 100.0,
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
    /// 待处理数量。
    pub pending: u64,
    /// 已阅卷数量。
    pub graded: u64,
    /// 总数量。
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
    let total = answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
        .count(db)
        .await
        .map_err(map_err)?;
    Ok(GradingSummary {
        pending,
        graded,
        total,
    })
}

/// 按题视图：本场未评分的主观题，按 question_id 分组。
#[derive(Debug, Clone, serde::Serialize)]
pub struct GradingQuestionGroup {
    pub question_id: Option<i32>,
    /// 对外标识，26 位 ULID。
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

pub async fn grading_by_question(
    db: &DatabaseConnection,
    exam_id: i32,
    page: u64,
    page_size: u64,
) -> AppResult<(Vec<GradingQuestionGroup>, u64)> {
    let sheets = answer_sheet::Entity::find()
        .filter(answer_sheet::Column::ExamId.eq(exam_id))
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
            let key = q.get("public_id").and_then(|v| v.as_str()).map(str::to_owned)
                .unwrap_or_else(|| item.public_id.clone());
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

/// 单题打分（按人视图）：校验 0 ≤ score ≤ 满分。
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
    /// 客观题分，单位分。
    pub objective_score: f64,
    /// 主观题分，单位分。
    pub subjective_score: f64,
    /// 总分，单位分。
    pub total_score: f64,
    /// 是否及格。
    pub is_pass: Option<bool>,
    /// 切屏次数。
    pub switch_count: i64,
}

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
        match pass_filter.unwrap_or("all") {
            "pass" if s.is_pass.unwrap_or(0) == 0 => continue,
            "fail" if s.is_pass.unwrap_or(0) != 0 => continue,
            "pending" if s.status != SHEET_PENDING && s.status != SHEET_SUBMITTED => continue,
            _ => {}
        }
        let switches = switch_count(db, s.id).await?;
        rows.push(ResultRow {
            name: c.name.clone(),
            account: c.account.clone(),
            switches,
            public_id: s.public_id.clone(),
            status: s.status,
            submit_at: s.submit_at.clone(),
            score_error: s.score_error.clone(),
            is_pass: s.is_pass.map(|v| v != 0),
            objective_score: s.objective_score_x100 as f64 / 100.0,
            subjective_score: s.subjective_score_x100 as f64 / 100.0,
            total_score: s.total_score_x100 as f64 / 100.0,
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

/// 题目正确率（限本场，最多 12 题，按作答次数排序）。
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
        .all(db)
        .await
        .map_err(map_err)?;
    let mut map: std::collections::HashMap<String, QuestionStatRow> = std::collections::HashMap::new();
    for s in sheets {
        let snapshot: Vec<FrozenQuestion> = serde_json::from_str(&s.paper_snapshot).unwrap_or_default();
        for item in items_of(db, s.id).await? {
            if item.answer.is_none() {
                continue;
            }
            let Some(q) = snapshot.iter().find(|f| f.question_id == item.question_id && f.question_id.is_some()) else { continue };
            if q.qtype == potato_core::sampling::QuestionType::Essay {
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
    rows.sort_by(|a, b| b.answered.cmp(&a.answered));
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

    /// 建一张已交卷的答卷，逐题写入快照与作答。
    async fn submitted_sheet(
        db: &DatabaseConnection,
        exam_id: i32,
        candidate_id: i32,
        items: &[(FrozenQuestion, Option<&str>)],
    ) -> answer_sheet::Model {
        let sheet = answer_sheet::ActiveModel {
            public_id: Set(new_ulid()),
            exam_id: Set(exam_id),
            candidate_id: Set(candidate_id),
            paper_snapshot: Set(serde_json::to_string(&items.iter().map(|(q, _)| q).collect::<Vec<_>>()).unwrap()),
            started_at: Set(now_rfc3339()),
            submit_at: Set(Some(now_rfc3339())),
            submit_type: Set(Some(SubmitType::Manual)),
            objective_score_x100: Set(0),
            subjective_score_x100: Set(0),
            total_score_x100: Set(0),
            is_pass: Set(None),
            status: Set(SHEET_SUBMITTED),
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
}
