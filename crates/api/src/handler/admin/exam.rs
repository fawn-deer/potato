//! 管理端：考试场次、名单、阅卷、成绩。

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use potato_core::AppError;
use potato_db::repos;
use potato_entity::exam;
use potato_entity::exam_candidate;

use crate::dto::{
    CandidateRequest, CopyCandidatesRequest, ExamRequest, GradeByPersonRequest,
    GradeByQuestionRequest, GradingModeDto, IdDto, PassFilterDto, RetakeDto,
};
use crate::error::{into_json, ApiError, ApiResult};
use crate::middleware::Admin;
use crate::state::{AdminSession, AppState};

/// 考试列表查询参数。
#[derive(Debug, Deserialize)]
pub struct ExamQuery {
    /// 关键词。
    #[serde(default)]
    pub kw: Option<String>,
    /// 页码。
    #[serde(default = "first_page")]
    pub page: u64,
    /// 每页条数。
    #[serde(default)]
    pub page_size: u64,
}

fn first_page() -> u64 {
    1
}

/// 考试列表。
pub async fn list_exams(
    State(state): State<AppState>,
    _admin: Admin,
    Query(query): Query<ExamQuery>,
) -> ApiResult<potato_types::Page<ExamDto>> {
    let filter = repos::exam::ExamFilter { kw: query.kw };
    let (page, page_size, _) = repos::pagination(query.page, query.page_size, 10, &[10, 20, 50]);
    let (items, total) = repos::exam::list(&state.db, filter, query.page, query.page_size).await?;
    let page = repos::clamp_page(page, total, page_size);
    let mut dtos = Vec::with_capacity(items.len());
    for e in items {
        let roster = repos::exam::count_candidates(&state.db, e.id).await?;
        let submitted = repos::sheet::list_by_exam(&state.db, e.id)
            .await?
            .iter()
            .filter(|s| s.status != repos::sheet::SHEET_IN_PROGRESS)
            .count() as u64;
        let pending = repos::sheet::grading_summary(&state.db, e.id).await?.pending;
        dtos.push(ExamDto {
            id: e.id,
            public_id: e.public_id,
            name: e.name,
            session_name: e.session_name,
            paper_id: e.paper_id,
            earliest_enter_at: e.earliest_enter_at,
            latest_enter_at: e.latest_enter_at,
            duration_minutes: e.duration_minutes,
            pass_score_x100: e.pass_score_x100,
            status: crate::dto::ExamStatusDto::from_code(e.status.code()),
            roster_count: roster,
            submitted_count: submitted,
            pending_count: pending,
        });
    }
    Ok(Json(potato_types::ok(potato_types::Page::new(
        dtos,
        total,
        page,
        page_size,
    ))))
}

/// 考试列表行。
#[derive(Debug, serde::Serialize)]
pub struct ExamDto {
    /// 自增 ID。
    pub id: i32,
    /// 对外 ULID。
    pub public_id: String,
    /// 考试名称。
    pub name: String,
    /// 场次名称。
    pub session_name: String,
    /// 关联试卷 ID。
    pub paper_id: i32,
    /// 最早进入时间。
    pub earliest_enter_at: String,
    /// 最晚进入时间。
    pub latest_enter_at: String,
    /// 时长，单位分钟。
    pub duration_minutes: i64,
    /// 及格线，单位百分之一分。
    pub pass_score_x100: i64,
    /// 考试状态。
    pub status: crate::dto::ExamStatusDto,
    /// 名单人数。
    pub roster_count: u64,
    /// 已交卷数。
    pub submitted_count: u64,
    /// 待阅卷数。
    pub pending_count: u64,
}

/// 新建考试。
pub async fn create_exam(
    State(state): State<AppState>,
    _admin: Admin,
    Json(body): Json<ExamRequest>,
) -> ApiResult<IdDto> {
    let password_hash = crate::handler::admin::general::hash_password(
        body.unified_password.as_deref().unwrap_or("exam2026"),
    )?;
    let new = repos::exam::NewExam {
        name: body.name,
        session_name: body.session_name,
        paper_id: body.paper_id,
        earliest_enter_at: body.earliest_enter_at,
        latest_enter_at: body.latest_enter_at,
        duration_minutes: body.duration_minutes,
        notice: body.notice,
        pass_score_x100: body.pass_score_x100,
        unified_password_hash: password_hash,
        multi_score_strategy: if body.multi_score_strategy == crate::dto::MultiStrategyDto::Inherit { None } else { Some(body.multi_score_strategy.into()) },
    };
    let exam = repos::exam::create(&state.db, new).await?;
    into_json(IdDto { id: exam.id })
}

/// 考试详情。
pub async fn get_exam(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<exam::Model> {
    let exam = repos::exam::find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    into_json(exam)
}

/// 更新考试。
pub async fn update_exam(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
    Json(body): Json<ExamRequest>,
) -> ApiResult<IdDto> {
    let mut patch = repos::exam::ExamPatch {
        name: Some(body.name),
        session_name: Some(body.session_name),
        paper_id: Some(body.paper_id),
        earliest_enter_at: Some(body.earliest_enter_at),
        latest_enter_at: Some(body.latest_enter_at),
        duration_minutes: Some(body.duration_minutes),
        notice: Some(body.notice),
        pass_score_x100: Some(body.pass_score_x100),
        unified_password_hash: None,
        multi_score_strategy: Some(if body.multi_score_strategy == crate::dto::MultiStrategyDto::Inherit {
            None
        } else {
            Some(body.multi_score_strategy.into())
        }),
    };
    if let Some(pw) = body.unified_password.as_deref().filter(|s| !s.is_empty()) {
        patch.unified_password_hash = Some(crate::handler::admin::general::hash_password(pw)?);
    }
    let exam = repos::exam::update(&state.db, id, patch).await?;
    into_json(IdDto { id: exam.id })
}

/// 删除考试。
pub async fn delete_exam(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<()> {
    repos::exam::delete(&state.db, id).await?;
    Ok(Json(potato_types::ApiEnvelope::ok_empty()))
}

/// 发布考试：冻结卷面、校验名单与组卷。
pub async fn publish_exam(
    State(state): State<AppState>,
    admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<IdDto> {
    let model = repos::exam::find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    if repos::exam::count_candidates(&state.db, id).await? == 0 {
        return Err(AppError::RosterInvalid("名单为空".into()).into());
    }
    let frozen = repos::paper::freeze(&state.db, model.paper_id).await?;
    potato_core::sampling::validate_paper(&frozen)?;
    let template = serde_json::to_string(&frozen)
        .map_err(|e| AppError::Internal(format!("卷面冻结失败: {e}")))?;
    let now = chrono::Utc::now();
    let earliest = repos::parse_rfc3339(&model.earliest_enter_at)?;
    let latest = repos::parse_rfc3339(&model.latest_enter_at)?;
    if earliest >= latest {
        return Err(AppError::BadRequest("进入时间窗不合法".into()).into());
    }
    let ongoing = now >= earliest;
    let exam = repos::exam::publish(&state.db, id, &template, ongoing).await?;
    write_audit(&state, &admin.0, potato_entity::enums::AuditAction::PublishExam, &id.to_string());
    into_json(IdDto { id: exam.id })
}

/// 结束考试。
pub async fn close_exam(
    State(state): State<AppState>,
    admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<IdDto> {
    let unfinished = repos::sheet::count_unfinished(&state.db, id).await?;
    let exam = repos::exam::close(&state.db, id, unfinished > 0).await?;
    write_audit(&state, &admin.0, potato_entity::enums::AuditAction::CloseExam, &id.to_string());
    into_json(IdDto { id: exam.id })
}

/// 写审计日志（非阻塞失败忽略）。
fn write_audit(
    state: &AppState,
    admin: &AdminSession,
    action: potato_entity::enums::AuditAction,
    target: &str,
) {
    let db = state.db.clone();
    let operator = admin.username.clone();
    let target = target.to_owned();
    tokio::spawn(async move {
        let _ = repos::admin::insert_audit(
            &db,
            &operator,
            action,
            Some(&target),
            None,
            None,
        )
        .await;
    });
}

/// 生成考试二维码（PNG 图片）。
pub async fn exam_qrcode(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    use image::ImageEncoder;
    let exam = repos::exam::find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let base = state.config.server.public_base_url.trim_end_matches('/');
    let url = format!("{base}/e/{}", exam.public_id);
    let qr = qrcode::QrCode::new(url.as_bytes())
        .map_err(|e| AppError::Internal(format!("二维码生成失败: {e}")))?;
    let image = qr.render::<image::Luma<u8>>().build();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::L8,
        )
        .map_err(|e| AppError::Internal(format!("PNG 编码失败: {e}")))?;
    Ok(([(("content-type", "image/png"))], png))
}

/// 考试预览。
pub async fn exam_preview(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<impl serde::Serialize> {
    let exam = repos::exam::find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let frozen = if let Some(template) = exam.paper_template.as_deref() {
        serde_json::from_str(template)
            .map_err(|_| AppError::Internal("卷面模板非法".into()))?
    } else {
        repos::paper::freeze(&state.db, exam.paper_id).await?
    };
    into_json(potato_core::sampling::preview_paper(&frozen))
}

/// 名单列表。
pub async fn list_candidates(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<Vec<exam_candidate::Model>> {
    into_json(repos::exam::list_candidates(&state.db, id).await?)
}

/// 手工添加名单。
pub async fn add_candidate(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
    Json(body): Json<CandidateRequest>,
) -> ApiResult<IdDto> {
    let c = repos::exam::add_candidate(&state.db, id, &body.name, &body.account, body.dept.as_deref()).await?;
    into_json(IdDto { id: c.id })
}

/// 名单导入：请求体为 Excel 原始字节。
pub async fn import_candidates(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
    request: axum::extract::Request,
) -> ApiResult<crate::dto::RosterImportDto> {
    let bytes = axum::body::to_bytes(request.into_body(), 10 * 1024 * 1024)
        .await
        .map_err(|_| AppError::BadRequest("请求体读取失败".into()))?;
    let rows = crate::excel::parse_roster(&bytes)?;
    let (inserted, skipped) = repos::exam::import_candidates(&state.db, id, rows).await?;
    into_json(crate::dto::RosterImportDto {
        inserted,
        skipped: skipped
            .into_iter()
            .map(|(line, reason)| crate::dto::RosterSkipDto { line, reason })
            .collect(),
    })
}

/// 移除名单人员。
pub async fn remove_candidate(
    State(state): State<AppState>,
    _admin: Admin,
    Path((id, cid)): Path<(i32, i32)>,
) -> ApiResult<()> {
    repos::exam::remove_candidate(&state.db, id, cid).await?;
    Ok(Json(potato_types::ApiEnvelope::ok_empty()))
}

/// 开放补考。
pub async fn retake_candidate(
    State(state): State<AppState>,
    _admin: Admin,
    Path((id, cid)): Path<(i32, i32)>,
) -> ApiResult<RetakeDto> {
    repos::sheet::retake(&state.db, id, cid).await?;
    let candidate = repos::exam::find_candidate_by_id(&state.db, cid)
        .await?
        .ok_or_else(|| AppError::NotFound("考生不存在".into()))?;
    into_json(RetakeDto {
        attempts_used: candidate.attempts_used,
    })
}

/// 可复制的历史场次。
pub async fn copyable_exams(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<Vec<exam::Model>> {
    into_json(repos::exam::copyable_exams(&state.db, id).await?)
}

/// 复制历史名单。
pub async fn copy_candidates(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
    Json(body): Json<CopyCandidatesRequest>,
) -> ApiResult<crate::dto::RosterImportDto> {
    let inserted = repos::exam::copy_candidates(&state.db, id, body.source_exam_id).await?;
    into_json(crate::dto::RosterImportDto {
        inserted,
        skipped: Vec::new(),
    })
}

/// 阅卷查询参数。
#[derive(Debug, Deserialize)]
pub struct GradingQuery {
    /// 视图模式。
    #[serde(default)]
    pub mode: GradingModeDto,
    /// 关键词。
    #[serde(default)]
    pub kw: Option<String>,
    /// 页码。
    #[serde(default = "first_page")]
    pub page: u64,
    /// 每页条数。
    #[serde(default)]
    pub page_size: u64,
}

/// 阅卷汇总与列表。
#[derive(Debug, serde::Serialize)]
pub struct GradingDto<T> {
    /// 列表数据。
    pub items: Vec<T>,
    /// 总数。
    pub total: u64,
    /// 当前页。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 待阅 / 已阅 / 总数统计。
    pub summary: repos::sheet::GradingSummary,
}

/// 阅卷列表。
pub async fn grading(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
    Query(query): Query<GradingQuery>,
) -> ApiResult<serde_json::Value> {
    let (page, page_size, _) = repos::pagination(query.page, query.page_size, 10, &[10, 20, 50]);
    if query.mode == GradingModeDto::Question {
        let (items, total) = repos::sheet::grading_by_question(&state.db, id, query.page, page_size).await?;
        let page = repos::clamp_page(page, total, page_size);
        let summary = repos::sheet::grading_summary(&state.db, id).await?;
        return into_json(serde_json::json!({
            "items": items,
            "total": total,
            "page": page,
            "page_size": page_size,
            "summary": summary,
        }));
    }
    let (items, total, summary) = repos::sheet::grading_by_person(
        &state.db,
        id,
        query.kw.as_deref(),
        query.page,
        page_size,
    )
    .await?;
    let page = repos::clamp_page(page, total, page_size);
    into_json(serde_json::json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
        "summary": summary,
    }))
}

/// 按人提交阅卷。
pub async fn grade_by_person(
    State(state): State<AppState>,
    admin: Admin,
    Path(id): Path<i32>,
    Json(body): Json<GradeByPersonRequest>,
) -> ApiResult<serde_json::Value> {
    let mut graded = 0;
    for score in &body.scores {
        let item = repos::sheet::find_item_by_public_id(&state.db, &score.item_public_id)
            .await?
            .ok_or_else(|| AppError::NotFound("答案项不存在".into()))?;
        let candidate = repos::exam::find_candidate(&state.db, id, &body.account)
            .await?
            .ok_or_else(|| AppError::NotFound("考生不存在".into()))?;
        let owner = repos::sheet::find_sheet(&state.db, id, candidate.id)
            .await?
            .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
        if item.sheet_id != owner.id {
            return Err(AppError::NotFound("答案项不属于该考生".into()).into());
        }
        repos::sheet::grade_item(
            &state.db,
            &score.item_public_id,
            score.score,
            score.comment.as_deref(),
            admin.0.id,
        )
        .await?;
        graded += 1;
    }
    write_audit(&state, &admin.0, potato_entity::enums::AuditAction::SubmitGrading, &id.to_string());
    into_json(serde_json::json!({ "graded": graded }))
}

/// 按题提交阅卷。
pub async fn grade_by_question(
    State(state): State<AppState>,
    admin: Admin,
    Path(id): Path<i32>,
    Json(body): Json<GradeByQuestionRequest>,
) -> ApiResult<serde_json::Value> {
    let mut scores = Vec::new();
    for score in &body.scores {
        let candidate = repos::exam::find_candidate(&state.db, id, &score.account)
            .await?
            .ok_or_else(|| AppError::NotFound("考生不存在".into()))?;
        let sheet = repos::sheet::find_sheet(&state.db, id, candidate.id)
            .await?
            .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
        let items = repos::sheet::items_of(&state.db, sheet.id).await?;
        let item = items
            .into_iter()
            .find(|it| {
                it.question_id
                    .map(|qid| qid.to_string() == body.question_id)
                    .unwrap_or(false)
                    || it.public_id == body.question_id
            })
            .ok_or_else(|| AppError::NotFound("该考生本题答案不存在".into()))?;
        scores.push((item.public_id, score.score, score.comment.clone()));
    }
    let count = repos::sheet::grade_items_batch(&state.db, scores, admin.0.id).await?;
    write_audit(&state, &admin.0, potato_entity::enums::AuditAction::BatchGrading, &id.to_string());
    into_json(serde_json::json!({ "graded": count }))
}

/// 答卷详情。
pub async fn sheet_detail(
    State(state): State<AppState>,
    _admin: Admin,
    Path((id, account)): Path<(i32, String)>,
) -> ApiResult<serde_json::Value> {
    let candidate = repos::exam::find_candidate(&state.db, id, &account)
        .await?
        .ok_or_else(|| AppError::NotFound("考生不存在".into()))?;
    let sheet = repos::sheet::find_sheet(&state.db, id, candidate.id)
        .await?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    let items = repos::sheet::items_of(&state.db, sheet.id).await?;
    into_json(serde_json::json!({
        "sheet": sheet,
        "candidate": candidate,
        "items": items,
    }))
}

/// 判分异常重判。
pub async fn rescore_sheet(
    State(state): State<AppState>,
    _admin: Admin,
    Path(public_id): Path<String>,
) -> ApiResult<serde_json::Value> {
    if !repos::is_valid_ulid(&public_id) {
        return Err(AppError::NotFound("答卷不存在".into()).into());
    }
    let sheet = repos::sheet::find_sheet_by_public_id(&state.db, &public_id)
        .await?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    let exam = repos::exam::find_by_id(&state.db, sheet.exam_id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    repos::sheet::reset_for_rescore(&state.db, sheet.id).await?;
    let strategy = state.multi_strategy(&exam).await;
    repos::sheet::score_sheet(&state.db, sheet.id, strategy.as_str()).await?;
    into_json(serde_json::json!({ "rescore": true }))
}

/// 成绩查询参数。
#[derive(Debug, Deserialize)]
pub struct ResultQuery {
    /// 关键词。
    #[serde(default)]
    pub kw: Option<String>,
    /// 及格筛选。
    #[serde(default)]
    pub pass: PassFilterDto,
    /// 页码。
    #[serde(default = "first_page")]
    pub page: u64,
    /// 每页条数。
    #[serde(default)]
    pub page_size: u64,
}

/// 成绩列表。
pub async fn results(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
    Query(query): Query<ResultQuery>,
) -> ApiResult<serde_json::Value> {
    let (page, page_size, _) = repos::pagination(query.page, query.page_size, 10, &[10, 20, 50]);
    let (items, total, stats) = repos::sheet::results(
        &state.db,
        id,
        query.kw.as_deref(),
        Some(query.pass.as_str()),
        query.page,
        page_size,
    )
    .await?;
    let page = repos::clamp_page(page, total, page_size);
    into_json(serde_json::json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
        "stats": stats,
    }))
}

/// 成绩统计卡片。
pub async fn result_stats(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<repos::sheet::ResultStats> {
    into_json(repos::sheet::result_stats(&state.db, id).await?)
}

/// 题目正确率。
pub async fn question_stats(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<Vec<repos::sheet::QuestionStatRow>> {
    into_json(repos::sheet::question_stats(&state.db, id).await?)
}

/// 成绩导出（CSV，带 BOM）。
pub async fn export_results(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let exam = repos::exam::find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let rows = repos::sheet::results(&state.db, id, None, None, 1, 1000).await?.0;
    let mut csv = String::from("\u{feff}姓名,账号,客观题,主观题,总分,是否及格,切屏次数\n");
    for r in rows {
        if r.sheet.status != repos::sheet::SHEET_GRADED {
            continue;
        }
        csv.push_str(&format!(
            "{},{},{:.1},{:.1},{:.1},{},{}\n",
            r.candidate.name,
            r.candidate.account,
            r.objective_score,
            r.subjective_score,
            r.total_score,
            if r.is_pass.unwrap_or(false) { "是" } else { "否" },
            r.switch_count,
        ));
    }
    let filename = format!("成绩导出-{}.csv", exam.session_name);
    let disposition = format!("attachment; filename*=UTF-8''{filename}");
    Ok((
        [
            ("content-type", "text/csv; charset=utf-8".to_owned()),
            ("content-disposition", disposition),
        ],
        csv,
    ))
}
