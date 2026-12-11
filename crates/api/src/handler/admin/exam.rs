//! 管理端：考试场次、名单、阅卷、成绩。

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use potato_core::{AppError, AppResult};
use potato_db::repos;
use potato_entity::answer_sheet;
use potato_entity::exam;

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
        let summary = repos::sheet::grading_summary(&state.db, e.id).await?;
        dtos.push(exam_dto(
            e,
            roster,
            summary.submitted,
            summary.pending,
            &state.config.server.public_base_url,
        ));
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
    /// 补充须知，每行一条。
    pub notice: Option<String>,
    /// 是否已设置本场统一口令。
    pub has_password: bool,
    /// 本场多选判分策略，空表示跟随全局。
    pub multi_score_strategy: Option<String>,
    /// 考试状态。
    pub status: crate::dto::ExamStatusDto,
    /// 名单人数。
    pub candidate_count: u64,
    /// 名单人数。
    pub roster_count: u64,
    /// 已交卷数。
    pub submitted_count: u64,
    /// 待阅卷数。
    pub pending_count: u64,
    /// 考生入口完整链接（基于 server.public_base_url）。
    pub qr_url: String,
}

/// 由考试实体与统计值构造列表行。
fn exam_dto(
    e: exam::Model,
    roster: u64,
    submitted: u64,
    pending: u64,
    public_base_url: &str,
) -> ExamDto {
    let qr_url = exam_qr_url(public_base_url, &e.public_id);
    ExamDto {
        id: e.id,
        public_id: e.public_id,
        name: e.name,
        session_name: e.session_name,
        paper_id: e.paper_id,
        earliest_enter_at: e.earliest_enter_at,
        latest_enter_at: e.latest_enter_at,
        duration_minutes: e.duration_minutes,
        pass_score_x100: e.pass_score_x100,
        notice: e.notice,
        has_password: !e.unified_password_hash.is_empty(),
        multi_score_strategy: e.multi_score_strategy.map(|s| s.as_str().to_owned()),
        status: crate::dto::ExamStatusDto::from_code(e.status.code()),
        candidate_count: roster,
        roster_count: roster,
        submitted_count: submitted,
        pending_count: pending,
        qr_url,
    }
}

/// 考生入口链接：拼接 public_base_url 与 `/e/{public_id}`；base 为空时返回空串。
fn exam_qr_url(public_base_url: &str, public_id: &str) -> String {
    let base = public_base_url.trim_end_matches('/');
    if base.is_empty() {
        return String::new();
    }
    format!("{base}/e/{public_id}")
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
) -> ApiResult<ExamDto> {
    let exam = repos::exam::find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let roster = repos::exam::count_candidates(&state.db, id).await?;
    let summary = repos::sheet::grading_summary(&state.db, id).await?;
    into_json(exam_dto(
        exam,
        roster,
        summary.submitted,
        summary.pending,
        &state.config.server.public_base_url,
    ))
}

/// 全站考试统计卡片数据。
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct ExamStatsDto {
    /// 参试人数：存在答卷（任意状态）的考生去重数。
    pub people: u64,
    /// 已交卷：状态为 submitted / pending_grading / graded / score_failed 的答卷数。
    pub submitted: u64,
    /// 待阅卷：状态为 pending_grading 的答卷数。
    pub pending: u64,
    /// 及格率：graded 中 is_pass=1 的占比；无 graded 答卷时为 null。
    pub pass_rate: Option<f64>,
}

/// 计算全站考试统计（跨所有考试，与列表筛选无关）。
///
/// - 参试人数只统计真正产生过答卷的考生，不把仅导入名单但从未进入考试的人算进去；
/// - 已交卷排除 `in_progress`；
/// - 及格率分母只取 `graded`，`is_pass` 为空的 graded 行按未及格处理。
async fn compute_stats(db: &sea_orm::DatabaseConnection) -> AppResult<ExamStatsDto> {
    use sea_orm::sea_query::Expr;
    use sea_orm::{EntityTrait, ExprTrait, QuerySelect};
    let db_error = |e: sea_orm::DbErr| AppError::Internal(format!("考试统计失败: {e}"));

    // 去重考生数：一次 count(distinct candidate_id) 覆盖全部答卷状态。
    let people = answer_sheet::Entity::find()
        .select_only()
        .column_as(
            Expr::col(answer_sheet::Column::CandidateId).count_distinct(),
            "n",
        )
        .into_tuple::<i64>()
        .one(db)
        .await
        .map_err(db_error)?
        .unwrap_or(0);
    let people = u64::try_from(people).unwrap_or(0);

    // 状态 + 是否及格分组一次取回，替代原先 4 次 count。
    let rows: Vec<(potato_entity::enums::SheetStatus, Option<i32>, i64)> =
        answer_sheet::Entity::find()
            .select_only()
            .column(answer_sheet::Column::Status)
            .column(answer_sheet::Column::IsPass)
            .column_as(Expr::col(answer_sheet::Column::Id).count(), "n")
            .group_by(answer_sheet::Column::Status)
            .group_by(answer_sheet::Column::IsPass)
            .into_tuple()
            .all(db)
            .await
            .map_err(db_error)?;

    let mut submitted = 0u64;
    let mut pending = 0u64;
    let mut graded = 0u64;
    let mut passed = 0u64;
    for (status, is_pass, n) in rows {
        let n = u64::try_from(n).unwrap_or(0);
        match status {
            repos::sheet::SHEET_PENDING => {
                pending += n;
                submitted += n;
            }
            repos::sheet::SHEET_SUBMITTED | repos::sheet::SHEET_FAILED => submitted += n,
            repos::sheet::SHEET_GRADED => {
                submitted += n;
                graded += n;
                if is_pass == Some(1) {
                    passed += n;
                }
            }
            _ => {}
        }
    }
    let pass_rate = if graded == 0 {
        None
    } else {
        Some(passed as f64 / graded as f64 * 100.0)
    };
    Ok(ExamStatsDto {
        people,
        submitted,
        pending,
        pass_rate,
    })
}

/// 全站考试统计卡片：参试人数、已交卷、待阅卷、及格率。
pub async fn exam_stats(State(state): State<AppState>, _admin: Admin) -> ApiResult<ExamStatsDto> {
    into_json(compute_stats(&state.db).await?)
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

/// 写审计日志（非阻塞，失败只告警不影响业务请求）。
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
        if let Err(e) = repos::admin::insert_audit(
            &db,
            &operator,
            action,
            Some(&target),
            None,
            None,
        )
        .await
        {
            tracing::warn!(error = %e, "审计日志写入失败");
        }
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
    Ok(([("content-type", "image/png")], png))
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

/// 名单列表，附答卷状态。
pub async fn list_candidates(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<Vec<serde_json::Value>> {
    let candidates = repos::exam::list_candidates(&state.db, id).await?;
    let mut rows = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let sheet = repos::sheet::find_sheet(&state.db, id, candidate.id).await?;
        let mut row = serde_json::to_value(&candidate)
            .map_err(|e| AppError::Internal(format!("名单序列化失败: {e}")))?;
        if let Some(obj) = row.as_object_mut() {
            obj.insert(
                "has_sheet".to_owned(),
                serde_json::Value::Bool(sheet.is_some()),
            );
            obj.insert(
                "sheet_status".to_owned(),
                match &sheet {
                    Some(s) => serde_json::Value::String(s.status.as_str().to_owned()),
                    None => serde_json::Value::Null,
                },
            );
        }
        rows.push(row);
    }
    into_json(rows)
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

/// 下载名单导入 Excel 模板：表头为姓名 / 账号 / 部门，含一行示例。
/// 部门可留空；第一行为表头，导入时跳过。
pub async fn candidate_template(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    repos::exam::find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::NotFound("考试不存在".into()))?;
    let bytes = crate::excel::roster_template()?;
    let disposition = crate::download::attachment("名单导入模板.xlsx", "roster-template.xlsx");
    Ok((
        [
            ("content-type", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned()),
            ("content-disposition", disposition),
        ],
        bytes,
    ))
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
    let candidate = repos::exam::find_candidate(&state.db, id, &body.account)
        .await?
        .ok_or_else(|| AppError::NotFound("考生不存在".into()))?;
    let owner = repos::sheet::find_sheet(&state.db, id, candidate.id)
        .await?
        .ok_or_else(|| AppError::NotFound("答卷不存在".into()))?;
    if owner.status == repos::sheet::SHEET_IN_PROGRESS {
        return Err(AppError::Conflict("该考生尚未交卷，无法阅卷".into()).into());
    }
    let mut graded = 0;
    for score in &body.scores {
        let item = repos::sheet::find_item_by_public_id(&state.db, &score.item_public_id)
            .await?
            .ok_or_else(|| AppError::NotFound("答案项不存在".into()))?;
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

/// 按题提交阅卷：question_id 为题目快照 public_id，对同一题的作答项批量落分。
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
        if sheet.status == repos::sheet::SHEET_IN_PROGRESS {
            return Err(AppError::Conflict("答卷尚未交卷，无法阅卷".into()).into());
        }
        let items = repos::sheet::items_of(&state.db, sheet.id).await?;
        let item = items
            .into_iter()
            .find(|it| {
                // 主键为题目快照 public_id；历史脏数据快照缺失时才退化到答案项标识。
                repos::sheet::item_question_public_id(it).as_deref() == Some(body.question_id.as_str())
                    || it.public_id == body.question_id
            })
            .ok_or_else(|| AppError::NotFound("该考生本题答案不存在".into()))?;
        scores.push((item.public_id, score.score, score.comment.clone()));
    }
    let count = repos::sheet::grade_items_batch(&state.db, scores, admin.0.id).await?;
    write_audit(&state, &admin.0, potato_entity::enums::AuditAction::BatchGrading, &id.to_string());
    into_json(serde_json::json!({ "graded": count }))
}

/// 逐题作答原值：可 JSON 解析时输出解析值，否则原字符串。
fn answer_json(answer: Option<&str>) -> serde_json::Value {
    match answer.map(str::trim).filter(|s| !s.is_empty()) {
        None => serde_json::Value::String(String::new()),
        Some(raw) => serde_json::from_str::<serde_json::Value>(raw)
            .unwrap_or_else(|_| serde_json::Value::String(raw.to_owned())),
    }
}

/// 答卷详情（扁平结构，供管理端答卷与批阅弹窗使用）。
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
    let switches = repos::sheet::switch_count(&state.db, sheet.id).await?;
    let duration_seconds = match sheet.submit_at.as_deref() {
        Some(submit_at) => {
            let started = repos::parse_rfc3339(&sheet.started_at)?;
            let submitted = repos::parse_rfc3339(submit_at)?;
            (submitted - started).num_seconds()
        }
        None => 0,
    };
    let rows: Vec<serde_json::Value> = items
        .iter()
        .map(|item| {
            let snap: serde_json::Value =
                serde_json::from_str(&item.question_snapshot).unwrap_or_default();
            let qtype = snap.get("qtype").and_then(|v| v.as_str()).unwrap_or("");
            let is_subjective = qtype == "essay" || qtype == "subjective";
            let full_score =
                snap.get("score_x100").and_then(|v| v.as_i64()).unwrap_or(0) as f64 / 100.0;
            let got = item.score_x100.map(|v| v as f64 / 100.0);
            serde_json::json!({
                "item_public_id": item.public_id.clone(),
                "qid": item.question_id,
                "type": qtype,
                "qtype": qtype,
                "stem": snap.get("stem").and_then(|v| v.as_str()).unwrap_or(""),
                "score": full_score,
                "answer": answer_json(item.answer.as_deref()),
                "objective_score": if is_subjective { None } else { got },
                "subjective_score": if is_subjective { got } else { None },
                "comment": item.comment.clone(),
                "is_correct": item.is_correct.map(|v| v != 0).unwrap_or(false),
                "options": snap.get("options").cloned().unwrap_or_else(|| serde_json::Value::Array(Vec::new())),
            })
        })
        .collect();
    // 未出分（待阅卷 / 作答中 / 判分失败）时不返回分数，前端显示「—」。
    let graded = sheet.status == repos::sheet::SHEET_GRADED;
    let score = |x100: i64| graded.then_some(x100 as f64 / 100.0);
    into_json(serde_json::json!({
        "account": candidate.account,
        "name": candidate.name,
        "objective_score": score(sheet.objective_score_x100),
        "subjective_score": score(sheet.subjective_score_x100),
        "total_score": score(sheet.total_score_x100),
        "status": sheet.status.as_str(),
        "submit_at": sheet.submit_at.clone(),
        "duration_seconds": duration_seconds,
        "submit_type": sheet.submit_type.map(|t| t.as_str()),
        "switches": switches,
        "public_id": sheet.public_id.clone(),
        "score_error": sheet.score_error.clone(),
        "items": rows,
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
        // 未出分答卷已在上方过滤，此处分数缺失时退化为空字符串。
        let cell = |v: Option<f64>| v.map(|v| format!("{v:.1}")).unwrap_or_default();
        csv.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            r.candidate.name,
            r.candidate.account,
            cell(r.objective_score),
            cell(r.subjective_score),
            cell(r.total_score),
            if r.is_pass.unwrap_or(false) { "是" } else { "否" },
            r.switch_count,
        ));
    }
    let disposition = crate::download::attachment(
        &format!("成绩导出-{}.csv", exam.session_name),
        "results.csv",
    );
    Ok((
        [
            ("content-type", "text/csv; charset=utf-8".to_owned()),
            ("content-disposition", disposition),
        ],
        csv,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use potato_db::{DbConn, RunMode};
    use potato_entity::enums::SheetStatus;
    use sea_orm::{ActiveModelTrait, ActiveValue::Set};

    /// 建一个完成迁移的内存库。
    async fn test_db() -> sea_orm::DatabaseConnection {
        let db = DbConn::connect_with_mode(RunMode::Standalone, "sqlite::memory:", false, false)
            .await
            .expect("连接内存库");
        db.migrate().await.expect("执行迁移");
        db.conn
    }

    /// 建一场考试与名单，返回 (考试 ID, 名单 ID 列表)。
    async fn test_exam(db: &sea_orm::DatabaseConnection, accounts: &[&str]) -> (i32, Vec<i32>) {
        let paper = repos::paper::create(db, "统计测试卷", 10000)
            .await
            .expect("建试卷");
        let now = chrono::Utc::now();
        let exam = repos::exam::create(
            db,
            repos::exam::NewExam {
                name: "统计测试考试".to_owned(),
                session_name: "第 1 场".to_owned(),
                paper_id: paper.id,
                earliest_enter_at: (now - chrono::Duration::hours(1)).to_rfc3339(),
                latest_enter_at: (now + chrono::Duration::hours(1)).to_rfc3339(),
                duration_minutes: 60,
                notice: None,
                pass_score_x100: 6000,
                unified_password_hash: "unused".to_owned(),
                multi_score_strategy: None,
            },
        )
        .await
        .expect("建考试");
        let mut ids = Vec::new();
        for account in accounts {
            let c = repos::exam::add_candidate(db, exam.id, "考生", account, None)
                .await
                .expect("加名单");
            ids.push(c.id);
        }
        (exam.id, ids)
    }

    /// 直接插入一张指定状态的答卷，模拟考生进入考试后的数据。
    async fn add_sheet(
        db: &sea_orm::DatabaseConnection,
        exam_id: i32,
        candidate_id: i32,
        status: SheetStatus,
        is_pass: Option<i32>,
    ) {
        answer_sheet::ActiveModel {
            public_id: Set(potato_db::repos::new_ulid()),
            exam_id: Set(exam_id),
            candidate_id: Set(candidate_id),
            paper_snapshot: Set("{}".to_owned()),
            started_at: Set(chrono::Utc::now().to_rfc3339()),
            submit_at: Set(None),
            submit_type: Set(None),
            objective_score_x100: Set(0),
            subjective_score_x100: Set(0),
            total_score_x100: Set(0),
            is_pass: Set(is_pass),
            status: Set(status),
            score_attempts: Set(0),
            score_error: Set(None),
            graded_at: Set(None),
            ..Default::default()
        }
        .insert(db)
        .await
        .expect("插入答卷");
    }

    #[tokio::test]
    async fn stats_roster_without_sheets_counts_zero_people() {
        let db = test_db().await;
        let (_exam, _candidates) = test_exam(&db, &["A001", "A002"]).await;

        let stats = compute_stats(&db).await.expect("统计");
        assert_eq!(stats.people, 0, "只有名单没有答卷时参试人数应为 0");
        assert_eq!(stats.submitted, 0);
        assert_eq!(stats.pending, 0);
        assert_eq!(stats.pass_rate, None);
    }

    #[tokio::test]
    async fn stats_in_progress_sheet_counts_people_but_not_submitted() {
        let db = test_db().await;
        let (exam, candidates) = test_exam(&db, &["A001"]).await;
        add_sheet(&db, exam, candidates[0], SheetStatus::InProgress, None).await;

        let stats = compute_stats(&db).await.expect("统计");
        assert_eq!(stats.people, 1);
        assert_eq!(stats.submitted, 0, "作答中不应计入已交卷");
        assert_eq!(stats.pending, 0);
        assert_eq!(stats.pass_rate, None);
    }

    #[tokio::test]
    async fn stats_submitted_and_pending_counts() {
        let db = test_db().await;
        let (exam, candidates) = test_exam(&db, &["A001", "A002", "A003"]).await;
        add_sheet(&db, exam, candidates[0], SheetStatus::Submitted, None).await;
        add_sheet(&db, exam, candidates[1], SheetStatus::PendingGrading, None).await;
        add_sheet(&db, exam, candidates[2], SheetStatus::ScoreFailed, None).await;

        let stats = compute_stats(&db).await.expect("统计");
        assert_eq!(stats.people, 3);
        assert_eq!(
            stats.submitted, 3,
            "已交卷含 submitted/pending/graded/failed"
        );
        assert_eq!(stats.pending, 1, "待阅卷只含 pending_grading");
        assert_eq!(stats.pass_rate, None, "无 graded 答卷时及格率为空");
    }

    #[tokio::test]
    async fn stats_pass_rate_uses_graded_only() {
        let db = test_db().await;
        let (exam, candidates) = test_exam(&db, &["A001", "A002", "A003"]).await;
        add_sheet(&db, exam, candidates[0], SheetStatus::Graded, Some(1)).await;
        add_sheet(&db, exam, candidates[1], SheetStatus::Graded, Some(0)).await;
        // 未交卷的作答中答卷不参与及格率分母。
        add_sheet(&db, exam, candidates[2], SheetStatus::InProgress, None).await;

        let stats = compute_stats(&db).await.expect("统计");
        assert_eq!(stats.people, 3);
        assert_eq!(stats.submitted, 2);
        assert_eq!(stats.pass_rate, Some(50.0));
    }

    #[tokio::test]
    async fn stats_graded_without_is_pass_counts_as_failed() {
        let db = test_db().await;
        let (exam, candidates) = test_exam(&db, &["A001", "A002"]).await;
        add_sheet(&db, exam, candidates[0], SheetStatus::Graded, Some(1)).await;
        add_sheet(&db, exam, candidates[1], SheetStatus::Graded, None).await;

        let stats = compute_stats(&db).await.expect("统计");
        assert_eq!(
            stats.pass_rate,
            Some(50.0),
            "is_pass 为空的 graded 按未及格处理"
        );
    }
}
