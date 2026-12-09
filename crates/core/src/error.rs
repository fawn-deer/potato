//! 领域错误类型。错误码与 Spec §6.4 对齐。

use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AppError {
    #[error("参数错误: {0}")]
    BadRequest(String),
    #[error("未登录 / 会话失效")]
    Unauthorized,
    #[error("已在其他设备登录")]
    OtherDevice,
    #[error("无权限")]
    Forbidden,
    #[error("资源不存在: {0}")]
    NotFound(String),
    #[error("状态冲突: {0}")]
    Conflict(String),
    #[error("资源被引用")]
    Referenced,
    #[error("组卷校验失败: {0}")]
    PaperInvalid(String),
    #[error("名单校验失败: {0}")]
    RosterInvalid(String),
    #[error("内部错误: {0}")]
    Internal(String),
}

impl AppError {
    pub fn code(&self) -> i32 {
        match self {
            AppError::BadRequest(_) => 40001,
            AppError::Unauthorized => 40101,
            AppError::OtherDevice => 40102,
            AppError::Forbidden => 40301,
            AppError::NotFound(_) => 40401,
            AppError::Conflict(_) => 40901,
            AppError::Referenced => 40902,
            AppError::PaperInvalid(_) => 42201,
            AppError::RosterInvalid(_) => 42202,
            AppError::Internal(_) => 50001,
        }
    }
    pub fn message(&self) -> String {
        self.to_string()
    }
}

pub type AppResult<T> = Result<T, AppError>;
