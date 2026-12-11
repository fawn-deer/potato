//! 路由注册。

use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put};
use axum::Router;

use crate::error::{into_json, ApiError, ApiResult};
use crate::handler::admin::{exam as admin_exam, general as admin_general, paper as admin_paper};
use crate::handler::exam as exam_handler;
use crate::middleware;
use crate::state::AppState;

/// 健康检查响应。
#[derive(Debug, serde::Serialize)]
pub struct HealthDto {
    /// 服务状态字符串。
    pub status: crate::dto::HealthStatusDto,
}

/// 就绪探针里的判分队列快照。
#[derive(Debug, serde::Serialize)]
pub struct QueueDto {
    /// 当前排队条目数。
    pub len: usize,
    /// 队列容量。
    pub capacity: usize,
    /// 累计丢弃条目数。
    pub dropped: u64,
    /// 接收端是否已关闭。
    pub closed: bool,
}

/// 就绪探针响应：只暴露状态与计数，不泄露连接串。
#[derive(Debug, serde::Serialize)]
pub struct ReadyDto {
    /// `ok` 表示全部依赖可用；`degraded` 表示有依赖不可用。
    pub status: &'static str,
    /// 判分队列统计。
    pub queue: QueueDto,
    /// 数据库连通性。
    pub db: &'static str,
}

/// 存活探针。
pub async fn healthz() -> ApiResult<HealthDto> {
    into_json(HealthDto {
        status: crate::dto::HealthStatusDto::Ok,
    })
}

/// 就绪探针：数据库连通性 + 判分队列统计。
pub async fn readyz(State(state): State<AppState>) -> ApiResult<ReadyDto> {
    let db_ok = potato_db::repos::check_connection(&state.db).await.is_ok();
    let stats = state.queue.stats();
    into_json(ReadyDto {
        status: if db_ok { "ok" } else { "degraded" },
        queue: QueueDto {
            len: stats.len,
            capacity: stats.capacity,
            dropped: stats.dropped,
            closed: stats.closed,
        },
        db: if db_ok { "ok" } else { "error" },
    })
}

/// 构建完整应用路由。
pub fn app_router(state: AppState) -> Router {
    let admin_public = Router::new()
        .route("/auth/login", post(admin_general::login))
        .route("/init/status", get(admin_general::init_status))
        .route("/init", post(admin_general::init));

    let admin_protected = Router::new()
        .route("/auth/logout", post(admin_general::logout))
        .route("/me", get(admin_general::me))
        .route(
            "/banks",
            get(admin_general::list_banks).post(admin_general::create_bank),
        )
        .route(
            "/banks/{id}",
            put(admin_general::update_bank).delete(admin_general::delete_bank),
        )
        .route(
            "/questions",
            get(admin_general::list_questions).post(admin_general::create_question),
        )
        .route(
            "/questions/{id}",
            put(admin_general::update_question).delete(admin_general::delete_question),
        )
        .route("/questions/import", post(admin_general::import_questions))
        .route("/questions/export", get(admin_general::export_questions))
        .route("/questions/template", get(admin_general::question_template))
        .route(
            "/papers",
            get(admin_paper::list_papers).post(admin_paper::create_paper),
        )
        .route(
            "/papers/{id}",
            get(admin_paper::get_paper)
                .put(admin_paper::save_paper)
                .delete(admin_paper::delete_paper),
        )
        .route("/papers/{id}/copy", post(admin_paper::copy_paper))
        .route("/papers/{id}/check", post(admin_paper::check_paper))
        .route(
            "/papers/{id}/preview",
            post(admin_paper::preview_paper_paper),
        )
        .route(
            "/exams",
            get(admin_exam::list_exams).post(admin_exam::create_exam),
        )
        .route("/exams/stats", get(admin_exam::exam_stats))
        .route(
            "/exams/{id}",
            get(admin_exam::get_exam)
                .put(admin_exam::update_exam)
                .delete(admin_exam::delete_exam),
        )
        .route("/exams/{id}/publish", post(admin_exam::publish_exam))
        .route("/exams/{id}/close", post(admin_exam::close_exam))
        .route("/exams/{id}/qrcode", get(admin_exam::exam_qrcode))
        .route("/exams/{id}/preview", get(admin_exam::exam_preview))
        .route(
            "/exams/{id}/candidates",
            get(admin_exam::list_candidates).post(admin_exam::add_candidate),
        )
        .route(
            "/exams/{id}/candidates/import",
            post(admin_exam::import_candidates),
        )
        .route(
            "/exams/{id}/candidates/template",
            get(admin_exam::candidate_template),
        )
        .route(
            "/exams/{id}/candidates/copyable",
            get(admin_exam::copyable_exams),
        )
        .route(
            "/exams/{id}/candidates/copy",
            post(admin_exam::copy_candidates),
        )
        .route(
            "/exams/{id}/candidates/{cid}",
            delete(admin_exam::remove_candidate),
        )
        .route(
            "/exams/{id}/candidates/{cid}/retake",
            post(admin_exam::retake_candidate),
        )
        .route("/exams/{id}/grading", get(admin_exam::grading))
        .route(
            "/exams/{id}/grading/sheet",
            post(admin_exam::grade_by_person),
        )
        .route(
            "/exams/{id}/grading/question",
            post(admin_exam::grade_by_question),
        )
        .route(
            "/exams/{id}/sheets/{account}",
            get(admin_exam::sheet_detail),
        )
        .route("/exams/{id}/results", get(admin_exam::results))
        .route(
            "/exams/{id}/results/export",
            get(admin_exam::export_results),
        )
        .route("/exams/{id}/results/stats", get(admin_exam::result_stats))
        .route(
            "/exams/{id}/results/question-stats",
            get(admin_exam::question_stats),
        )
        .route(
            "/sheets/{public_id}/rescore",
            post(admin_exam::rescore_sheet),
        )
        .route(
            "/settings",
            get(admin_general::get_settings).put(admin_general::put_settings),
        )
        .route(
            "/admins",
            get(admin_general::list_admins).post(admin_general::create_admin),
        )
        .route("/admins/{id}", put(admin_general::update_admin))
        .route(
            "/admins/{id}/reset-password",
            post(admin_general::reset_admin_password),
        )
        .route("/audit-logs", get(admin_general::audit_logs))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            middleware::require_admin_session,
        ));

    let admin = Router::new().merge(admin_public).merge(admin_protected);

    let exam_public = Router::new()
        .route("/entry/{public_id}", get(exam_handler::entry))
        .route("/login", post(exam_handler::login));

    let exam_protected = Router::new()
        .route("/session", get(exam_handler::session))
        .route("/paper", get(exam_handler::paper))
        .route("/answers/{item_public_id}", put(exam_handler::save_answer))
        .route("/events", post(exam_handler::record_event))
        .route("/submit", post(exam_handler::submit))
        .route("/result", get(exam_handler::result))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            middleware::require_candidate_session,
        ));

    let exam = Router::new().merge(exam_public).merge(exam_protected);

    Router::new()
        .route("/", get(crate::static_files::index_html))
        .route("/e/{ulid}", get(crate::static_files::index_html))
        .route("/assets/{*path}", get(crate::static_files::static_asset))
        .route("/favicon.svg", get(crate::static_files::static_asset))
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .nest("/api/admin", admin)
        .nest("/api/exam", exam)
        .fallback(fallback)
        .layer(axum::middleware::from_fn(middleware::security_headers))
        .with_state(state)
}

/// 未匹配路由：API 路径返回 JSON 错误，其余路径返回前端入口页。
pub async fn fallback(
    uri: axum::http::Uri,
    method: axum::http::Method,
) -> axum::response::Response {
    let path = uri.path();
    if path.starts_with("/api/") || method != axum::http::Method::GET {
        return ApiError::from(potato_core::AppError::NotFound("资源不存在".into()))
            .into_response();
    }
    crate::static_files::index_html().await
}
