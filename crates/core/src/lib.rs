//! 纯业务逻辑：判分、抽题、状态机、须知生成，不依赖 DB / ORM。

pub mod error;
pub mod notice;
pub mod rules;
pub mod sampling;
pub mod scoring;

pub use error::{AppError, AppResult};
