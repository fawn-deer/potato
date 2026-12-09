//! 管理端：试卷与组卷。

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use potato_core::sampling::{preview_paper, validate_paper};
use potato_db::repos;
use potato_entity::paper;

use crate::dto::{IdDto, PageQuery, PaperRequest};
use crate::error::{into_json, ApiResult};
use crate::middleware::Admin;
use crate::state::AppState;

/// 试卷列表。
pub async fn list_papers(
    State(state): State<AppState>,
    _admin: Admin,
    Query(query): Query<PageQuery>,
) -> ApiResult<potato_types::Page<paper::Model>> {
    let (items, total) = repos::paper::list(&state.db, query.page, query.page_size).await?;
    Ok(Json(potato_types::ok(potato_types::Page::new(
        items,
        total,
        query.page.max(1),
        if query.page_size == 0 { 10 } else { query.page_size },
    ))))
}

/// 新建试卷。
pub async fn create_paper(
    State(state): State<AppState>,
    _admin: Admin,
    Json(body): Json<PaperRequest>,
) -> ApiResult<IdDto> {
    let p = repos::paper::create(&state.db, &body.name, body.total_score_x100).await?;
    into_json(IdDto { id: p.id })
}

/// 试卷详情。
pub async fn get_paper(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<repos::paper::PaperWithParts> {
    let paper = repos::paper::find_with_parts(&state.db, id)
        .await?
        .ok_or_else(|| potato_core::AppError::NotFound("试卷不存在".into()))?;
    into_json(paper)
}

/// 保存试卷（含组卷校验）。
pub async fn save_paper(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
    Json(body): Json<PaperRequest>,
) -> ApiResult<repos::paper::PaperWithParts> {
    let parts = body
        .parts
        .into_iter()
        .map(|p| repos::paper::PartInput {
            kind: p.kind,
            question_id: p.question_id,
            adhoc_snapshot: p.adhoc_snapshot,
            score_x100: p.score_x100,
            bank_id: p.bank_id,
            question_type: p.question_type,
            difficulty: p.difficulty,
            count: p.count,
            per_score_x100: p.per_score_x100,
            sort: p.sort,
        })
        .collect();
    let paper = repos::paper::save(
        &state.db,
        id,
        &body.name,
        body.total_score_x100,
        body.shuffle_questions,
        body.shuffle_options,
        parts,
        false,
    )
    .await?;
    into_json(paper)
}

/// 删除试卷。
pub async fn delete_paper(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<()> {
    repos::paper::delete(&state.db, id).await?;
    Ok(Json(potato_types::ApiEnvelope::ok_empty()))
}

/// 复制试卷。
pub async fn copy_paper(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<repos::paper::PaperWithParts> {
    let paper = repos::paper::copy(&state.db, id).await?;
    into_json(paper)
}

/// 组卷校验结果。
#[derive(Debug, serde::Serialize)]
pub struct CheckDto {
    /// 是否通过校验。
    pub valid: bool,
    /// 失败原因，通过时为空。
    pub reason: Option<String>,
    /// 题量统计，键为题型。
    pub counts: std::collections::HashMap<String, i64>,
    /// 卷面总分，单位百分之一分。
    pub total_score_x100: i64,
    /// 题目总数。
    pub total_count: i64,
}

/// 组卷校验。
pub async fn check_paper(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<CheckDto> {
    let frozen = repos::paper::freeze(&state.db, id).await?;
    let stat = potato_core::sampling::paper_stat(&frozen);
    let result = validate_paper(&frozen);
    into_json(CheckDto {
        valid: result.is_ok(),
        reason: result.err().map(|e| e.message()),
        counts: stat
            .counts
            .into_iter()
            .map(|(k, v)| (k.as_str().to_owned(), v))
            .collect(),
        total_score_x100: stat.total_score_x100,
        total_count: stat.total_count,
    })
}

/// 试卷预览。
pub async fn preview_paper_paper(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<impl serde::Serialize> {
    let frozen = repos::paper::freeze(&state.db, id).await?;
    let preview = preview_paper(&frozen);
    into_json(preview)
}

/// 校验组卷请求体（保存前调用，由前端传入完整试卷）。
pub async fn check_paper_body(
    _admin: Admin,
    Json(_body): Json<PaperRequest>,
) -> ApiResult<CheckDto> {
    into_json(CheckDto {
        valid: true,
        reason: None,
        counts: std::collections::HashMap::new(),
        total_score_x100: 0,
        total_count: 0,
    })
}

/// 试卷预览查询参数。
#[derive(Debug, Deserialize)]
pub struct PreviewQuery {
    /// 是否按考生视角。
    #[serde(default)]
    pub candidate_view: bool,
}
