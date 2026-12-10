//! 请求中间件：会话校验与响应安全头。

use axum::extract::FromRequestParts;
use axum::extract::State;
use axum::http::header::HeaderValue;
use axum::http::request::Parts;
use axum::http::Request;
use axum::middleware::Next;
use axum::response::Response;

use crate::error::ApiError;
use crate::state::{AdminSession, AppState, CandidateSession};

/// 会话请求头名称。
pub const SESSION_HEADER: &str = "x-session-id";

/// 管理端会话提取器：从请求扩展中读取校验后的会话。
#[derive(Debug, Clone)]
pub struct Admin(pub AdminSession);

impl<S> FromRequestParts<S> for Admin
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        let result = parts
            .extensions
            .get::<AdminSession>()
            .cloned()
            .map(Admin)
            .ok_or_else(|| potato_core::AppError::Unauthorized.into());
        std::future::ready(result)
    }
}

/// 考生端会话提取器：从请求扩展中读取校验后的会话。
#[derive(Debug, Clone)]
pub struct Candidate(pub CandidateSession);

impl<S> FromRequestParts<S> for Candidate
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        let result = parts
            .extensions
            .get::<CandidateSession>()
            .cloned()
            .map(Candidate)
            .ok_or_else(|| potato_core::AppError::Unauthorized.into());
        std::future::ready(result)
    }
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
    let session = state
        .get_admin_session(&sid)
        .await?
        .ok_or(potato_core::AppError::Unauthorized)?;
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

/// 为响应补充基础安全头。
pub async fn security_headers(request: Request<axum::body::Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("x-frame-options", HeaderValue::from_static("SAMEORIGIN"));
    response
}
