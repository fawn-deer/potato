//! 请求中间件：会话校验与响应审计。

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{header, HeaderValue, Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Json, RequestExt};
use std::sync::Arc;

use crate::error::ApiError;
use crate::state::{AdminSession, AppState, CandidateSession};

/// 会话请求头名称。
pub const SESSION_HEADER: &str = "x-session-id";

/// 管理端会话提取器：从请求扩展中读取校验后的会话。
#[derive(Debug, Clone)]
pub struct Admin(pub AdminSession);

#[async_trait::async_trait]
impl<S> FromRequestParts<S> for Admin
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<AdminSession>()
            .cloned()
            .map(Admin)
            .ok_or_else(|| potato_core::AppError::Unauthorized.into())
    }
}

/// 考生端会话提取器：从请求扩展中读取校验后的会话。
#[derive(Debug, Clone)]
pub struct Candidate(pub CandidateSession);

#[async_trait::async_trait]
impl<S> FromRequestParts<S> for Candidate
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<CandidateSession>()
            .cloned()
            .map(Candidate)
            .ok_or_else(|| potato_core::AppError::Unauthorized.into())
    }
}

/// 读取会话请求头。
pub fn sid_from_parts(parts: &Parts) -> Option<String> {
    parts
        .headers
        .get(SESSION_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

/// 管理端会话校验中间件。
pub async fn require_admin_session(
    State(state): State<AppState>,
    mut request: Request<axum::body::Body>,
    next: Next,
) -> Result<Response, ApiError> {
    let sid = request
        .headers()
        .get(SESSION_HEADER)
        .and_then(|v| v.to_str().ok())
        .ok_or(potato_core::AppError::Unauthorized)?
        .to_owned();
    let session = state.get_admin_session(&sid).await?.ok_or(potato_core::AppError::Unauthorized)?;
    request.extensions_mut().insert(session);
    Ok(next.run(request).await)
}

/// 考生端会话校验中间件；单设备互踢由 AppState 完成。
pub async fn require_candidate_session(
    State(state): State<AppState>,
    mut request: Request<axum::body::Body>,
    next: Next,
) -> Result<Response, ApiError> {
    let sid = request
        .headers()
        .get(SESSION_HEADER)
        .and_then(|v| v.to_str().ok())
        .ok_or(potato_core::AppError::Unauthorized)?
        .to_owned();
    let session = state.get_candidate_session(&sid).await?;
    request.extensions_mut().insert(session);
    Ok(next.run(request).await)
}

use axum::extract::State;

/// 为响应补充基础安全头。
pub async fn security_headers(request: Request<axum::body::Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("x-frame-options", HeaderValue::from_static("SAMEORIGIN"));
    response
}

/// 统一管理 404：未被任何路由匹配时返回错误信封。
pub async fn fallback() -> Response {
    let err = potato_core::AppError::NotFound("资源不存在".into());
    ApiError::from(err).into_response()
}

/// 请求体大小上限错误映射占位。
pub async fn payload_too_large() -> Response {
    (
        StatusCode::PAYLOAD_TOO_LARGE,
        Json(potato_types::err(40001, "请求体过大")),
    )
        .into_response()
}

/// 审计日志辅助类型，供 handler 直接写入。
#[derive(Clone)]
pub struct AuditWriter {
    /// 数据库连接。
    pub db: sea_orm::DatabaseConnection,
    /// 共享配置。
    pub config: Arc<crate::config::AppConfig>,
}
