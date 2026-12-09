//! 领域错误到 HTTP 响应的映射。

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use potato_core::AppError;
use potato_types::ApiEnvelope;

/// 统一 HTTP 错误响应。
pub struct ApiError {
    /// 领域错误。
    pub error: AppError,
}

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        Self { error }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let code = self.error.code();
        let message = self.error.message();
        let status = match self.error {
            AppError::BadRequest(_) | AppError::RosterInvalid(_) | AppError::PaperInvalid(_) => {
                StatusCode::BAD_REQUEST
            }
            AppError::Unauthorized | AppError::OtherDevice => StatusCode::UNAUTHORIZED,
            AppError::Forbidden => StatusCode::FORBIDDEN,
            AppError::NotFound(_) => StatusCode::NOT_FOUND,
            AppError::Conflict(_) | AppError::Referenced => StatusCode::CONFLICT,
            AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let body = ApiEnvelope::<()> {
            code,
            message,
            data: None,
        };
        (status, Json(body)).into_response()
    }
}

/// handler 返回类型。
pub type ApiResult<T> = Result<Json<ApiEnvelope<T>>, ApiError>;

/// 把仓储结果直接映射为 handler 结果。
pub fn into_json<T>(value: T) -> ApiResult<T> {
    Ok(Json(potato_types::ok(value)))
}
