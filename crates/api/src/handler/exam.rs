//! 考生端：入场、登录、会话、答题、交卷、成绩单。

use axum::extract::{Path, State};
use axum::Json;
use potato_core::{
    notice::{build_notice_items, NoticeInput},
    rules::{can_enter, remaining_seconds},
    sampling::{paper_stat, to_public},
    AppError,
};
use potato_db::repos;
use potato_entity::exam;
use std::time::Duration;

use crate::dto::{ExamLoginDto, ExamLoginRequest, ExamSessionDto, ResultDto, SubmitDto};
use crate::error::{into_json, ApiResult};
use crate::middleware::Candidate;
use crate::state::AppState;

/// 计算当前时间。
fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

/// 读取考试（按 ULID）。
async fn find_exam_by_ulid(state: &AppState, public_id: &str) -> Result<exam::Model, AppError> {
    crate::state::require_ulid(public_id)?;
    repos::exam::find_by_public_id(&state.db, public_id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))
}

/// 考试入场信息（不含名单与题目）。
pub async fn entry(
    State(state): State<AppState>,
    Path(public_id): Path<String>,
) -> ApiResult<crate::dto::EntryDto> {
    let exam = find_exam_by_ulid(&state, &public_id).await?;
    let frozen = frozen_of(&state, &exam).await?;
    let stat = paper_stat(&frozen);
    let strategy = state.multi_strategy(&exam).await;
    let allow = state.allow_query().await;
    let input = NoticeInput {
        duration_minutes: exam.duration_minutes,
        pass_score_x100: exam.pass_score_x100,
        stat: &stat,
        multi_score_strategy: strategy.as_str(),
        allow_query: allow,
        extra_notice: exam.notice.as_deref().unwrap_or(""),
    };
    into_json(crate::dto::EntryDto {
        exam_name: exam.name,
        session_name: exam.session_name,
        duration_minutes: exam.duration_minutes,
        pass_score: exam.pass_score_x100 as f64 / 100.0,
        notices: build_notice_items(&input),
        status: crate::dto::ExamStatusDto::from_code(exam.status.code()),
    })
}

/// 取得考试冻结卷面。
async fn frozen_of(
    state: &AppState,
    exam: &exam::Model,
) -> Result<potato_core::sampling::FrozenPaper, AppError> {
    if let Some(template) = exam.paper_template.as_deref() {
        serde_json::from_str(template).map_err(|_| AppError::Internal("卷面模板非法".into()))
    } else {
        repos::paper::freeze(&state.db, exam.paper_id).await
    }
}

/// 考生登录。
pub async fn login(
    State(state): State<AppState>,
    Json(body): Json<ExamLoginRequest>,
) -> ApiResult<ExamLoginDto> {
    let exam = find_exam_by_ulid(&state, &body.public_id).await?;
    let candidate = repos::exam::find_candidate(&state.db, exam.id, &body.account)
        .await?
        .filter(|c| c.status == potato_entity::enums::RecordStatus::Enabled)
        .ok_or_else(|| AppError::NotFound("考生不在本场名单".into()))?;
    crate::handler::admin::general::verify_password(&body.password, &exam.unified_password_hash)?;

    let existing = repos::sheet::find_sheet(&state.db, exam.id, candidate.id).await?;
    if let Some(sheet) = existing.as_ref().filter(|s| s.status != repos::sheet::SHEET_IN_PROGRESS) {
        let sid = repos::new_ulid();
        let session = crate::state::CandidateSession {
            candidate_id: candidate.id,
            exam_id: exam.id,
            attempt_id: sheet.public_id.clone(),
        };
        let ttl = Duration::from_secs((exam.duration_minutes as u64 + 10) * 60);
        state.put_candidate_session(&sid, &session, ttl).await?;
        return into_json(ExamLoginDto {
            sid,
            attempt_id: Some(sheet.public_id.clone()),
            finished: true,
        });
    }

    if exam.status == potato_entity::enums::ExamStatus::Draft
        || exam.status == potato_entity::enums::ExamStatus::Ended
    {
        return Err(AppError::Conflict("本场考试未开放或已结束".into()).into());
    }
    let earliest = repos::parse_rfc3339(&exam.earliest_enter_at)?;
    let latest = repos::parse_rfc3339(&exam.latest_enter_at)?;
    can_enter(&now(), &earliest, &latest)?;

    let sheet = repos::sheet::start_or_get_sheet(&state.db, &exam, &candidate).await?;
    let finished = sheet.is_none();
    let attempt_id = sheet.as_ref().map(|s| s.public_id.clone());
    let sid = repos::new_ulid();
    let session = crate::state::CandidateSession {
        candidate_id: candidate.id,
        exam_id: exam.id,
        attempt_id: sheet.as_ref().map(|s| s.public_id.clone()).unwrap_or_default(),
    };
    let ttl = Duration::from_secs((exam.duration_minutes as u64 + 10) * 60);
    state.put_candidate_session(&sid, &session, ttl).await?;
    into_json(ExamLoginDto {
        sid,
        attempt_id,
        finished,
    })
}

/// 当前会话。
pub async fn session(
    State(state): State<AppState>,
    candidate: Candidate,
) -> ApiResult<ExamSessionDto> {
    let session = &candidate.0;
    let exam = repos::exam::find_by_id(&state.db, session.exam_id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let sheet = repos::sheet::find_sheet_by_public_id(&state.db, &session.attempt_id)
        .await?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    ensure_sheet_owner(&exam, &sheet, session)?;

    let started = repos::parse_rfc3339(&sheet.started_at)?;
    let left = remaining_seconds(exam.duration_minutes, &started, &now());
    let items = repos::sheet::items_of(&state.db, sheet.id).await?;
    let switches = repos::sheet::switch_count(&state.db, sheet.id).await?;
    let mut answers = std::collections::HashMap::new();
    for item in items {
        if let Some(answer) = item.answer {
            let value: serde_json::Value = serde_json::from_str(&answer).unwrap_or(serde_json::Value::Null);
            answers.insert(item.public_id, value);
        }
    }
    into_json(ExamSessionDto {
        exam_name: exam.name,
        session_name: exam.session_name,
        attempt_id: sheet.public_id,
        remaining_seconds: left,
        status: crate::dto::SheetStatusDto::parse(sheet.status.as_str()),
        answers,
        switches,
    })
}

/// 校验答卷归属当前会话，防止跨场访问。
fn ensure_sheet_owner(
    exam: &exam::Model,
    sheet: &potato_entity::answer_sheet::Model,
    session: &crate::state::CandidateSession,
) -> Result<(), AppError> {
    if sheet.exam_id != exam.id || exam.id != session.exam_id || sheet.candidate_id != session.candidate_id {
        return Err(AppError::NotFound("答卷不存在".into()));
    }
    Ok(())
}

/// 试卷快照（不含答案与解析）。
pub async fn paper(State(state): State<AppState>, candidate: Candidate) -> ApiResult<crate::dto::PaperDto> {
    let session = &candidate.0;
    let exam = repos::exam::find_by_id(&state.db, session.exam_id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let sheet = repos::sheet::find_sheet_by_public_id(&state.db, &session.attempt_id)
        .await?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    ensure_sheet_owner(&exam, &sheet, session)?;
    let snapshot: Vec<potato_core::sampling::FrozenQuestion> =
        serde_json::from_str(&sheet.paper_snapshot)
            .map_err(|_| AppError::Internal("答卷快照非法".into()))?;
    let items_db = repos::sheet::items_of(&state.db, sheet.id).await?;
    let item_by_index = |index: usize| -> String {
        items_db.get(index).map(|i| i.public_id.clone()).unwrap_or_default()
    };
    let public: Vec<crate::dto::PaperItemDto> = snapshot
        .iter()
        .enumerate()
        .map(|(index, q)| {
            let view = to_public(q);
            crate::dto::PaperItemDto {
                public_id: view.public_id,
                item_public_id: item_by_index(index),
                qtype: view.qtype,
                stem: view.stem,
                options: view.options,
                score_x100: view.score_x100,
            }
        })
        .collect();
    into_json(crate::dto::PaperDto {
        items: public,
        shuffle_questions: exam
            .paper_template
            .as_deref()
            .and_then(|s| serde_json::from_str::<potato_core::sampling::FrozenPaper>(s).ok())
            .map(|p| p.shuffle_questions)
            .unwrap_or(false),
    })
}

/// 保存答案。
pub async fn save_answer(
    State(state): State<AppState>,
    candidate: Candidate,
    Path(item_public_id): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<crate::dto::AnswerSavedDto> {
    crate::state::require_ulid(&item_public_id)?;
    let session = &candidate.0;
    let exam = repos::exam::find_by_id(&state.db, session.exam_id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let sheet = repos::sheet::find_sheet_by_public_id(&state.db, &session.attempt_id)
        .await?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    ensure_sheet_owner(&exam, &sheet, session)?;
    let answer = body.get("answer").cloned().unwrap_or(body);
    repos::sheet::save_answer(&state.db, &sheet, &item_public_id, &answer).await?;
    let started = repos::parse_rfc3339(&sheet.started_at)?;
    into_json(crate::dto::AnswerSavedDto {
        remaining_seconds: remaining_seconds(exam.duration_minutes, &started, &now()),
    })
}

/// 记录行为事件。
pub async fn record_event(
    State(state): State<AppState>,
    candidate: Candidate,
    Json(body): Json<crate::dto::EventRequest>,
) -> ApiResult<()> {
    let session = &candidate.0;
    let sheet = repos::sheet::find_sheet_by_public_id(&state.db, &session.attempt_id)
        .await?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    if sheet.candidate_id != session.candidate_id || sheet.exam_id != session.exam_id {
        return Err(AppError::NotFound("答卷不存在".into()).into());
    }
    let detail = body.detail.as_deref();
    let event_type = body.event_type;
    if event_type == crate::dto::EventTypeDto::SwitchScreen {
        let count = repos::sheet::switch_count(&state.db, sheet.id).await?;
        let threshold = repos::setting::get_switch_warn_threshold(&state.db)
            .await
            .unwrap_or(repos::setting::DEFAULT_SWITCH_WARN_THRESHOLD);
        if threshold > 0 && count as i64 + 1 >= threshold {
            let warning = format!("切屏次数达到提醒阈值（{count}/{threshold}）");
            let merged = match detail {
                Some(d) if !d.is_empty() => format!("{d}；{warning}"),
                _ => warning,
            };
            repos::sheet::record_event(&state.db, sheet.id, event_type.as_str(), Some(&merged)).await?;
            return Ok(Json(potato_types::ApiEnvelope::ok_empty()));
        }
    }
    repos::sheet::record_event(&state.db, sheet.id, event_type.as_str(), detail).await?;
    Ok(Json(potato_types::ApiEnvelope::ok_empty()))
}

/// 交卷（幂等）。
pub async fn submit(
    State(state): State<AppState>,
    candidate: Candidate,
) -> ApiResult<SubmitDto> {
    let session = &candidate.0;
    let sheet = repos::sheet::find_sheet_by_public_id(&state.db, &session.attempt_id)
        .await?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    if sheet.candidate_id != session.candidate_id || sheet.exam_id != session.exam_id {
        return Err(AppError::NotFound("答卷不存在".into()).into());
    }
    let changed = repos::sheet::submit(&state.db, sheet.id, "manual").await?;
    if changed {
        repos::sheet::record_event(&state.db, sheet.id, "submit", None).await?;
        state.enqueue_score(sheet.id).await?;
    }
    into_json(SubmitDto { submitted: true })
}

/// 成绩单。
pub async fn result(
    State(state): State<AppState>,
    candidate: Candidate,
) -> ApiResult<ResultDto> {
    let session = &candidate.0;
    let exam = repos::exam::find_by_id(&state.db, session.exam_id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let sheet = repos::sheet::find_sheet_by_public_id(&state.db, &session.attempt_id)
        .await?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    ensure_sheet_owner(&exam, &sheet, session)?;
    let person = repos::exam::find_candidate_by_id(&state.db, session.candidate_id)
        .await?
        .ok_or_else(|| AppError::NotFound("考生不存在".into()))?;
    let started = repos::parse_rfc3339(&sheet.started_at)?;
    let submit_at = sheet.submit_at.as_deref().map(repos::parse_rfc3339).transpose()?;
    let duration_seconds = submit_at
        .map(|t| (t - started).num_seconds())
        .unwrap_or_else(|| (now() - started).num_seconds());
    let switches = repos::sheet::switch_count(&state.db, sheet.id).await?;
    let allow = state.allow_query().await;
    let status = crate::dto::SheetStatusDto::parse(sheet.status.as_str());

    let (total, objective, subjective, is_pass, message) = if !allow {
        (
            None,
            None,
            None,
            None,
            Some(crate::dto::query_closed_message()),
        )
    } else {
        match status {
            crate::dto::SheetStatusDto::Submitted => {
                (None, None, None, None, Some(crate::dto::scoring_message()))
            }
            crate::dto::SheetStatusDto::PendingGrading => (
                None,
                Some(sheet.objective_score_x100 as f64 / 100.0),
                None,
                None,
                Some(crate::dto::pending_message()),
            ),
            crate::dto::SheetStatusDto::ScoreFailed => {
                (None, None, None, None, Some(crate::dto::failed_message()))
            }
            crate::dto::SheetStatusDto::Graded => (
                Some(sheet.total_score_x100 as f64 / 100.0),
                Some(sheet.objective_score_x100 as f64 / 100.0),
                Some(sheet.subjective_score_x100 as f64 / 100.0),
                sheet.is_pass.map(|v| v != 0),
                None,
            ),
            crate::dto::SheetStatusDto::InProgress => {
                (None, None, None, None, Some(crate::dto::scoring_message()))
            }
        }
    };

    into_json(ResultDto {
        name: person.name,
        session_name: exam.session_name,
        exam_name: exam.name,
        status,
        total_score: total,
        objective_score: objective,
        subjective_score: subjective,
        pass_score: exam.pass_score_x100 as f64 / 100.0,
        is_pass,
        started_at: sheet.started_at,
        submit_at: sheet.submit_at,
        duration_seconds,
        submit_type: sheet.submit_type.and_then(|t| crate::dto::SubmitTypeDto::parse(Some(t.as_str()))),
        switches,
        allow_query: allow,
        message,
    })
}

