//! 培训考试系统 Web 层：HTTP 路由、处理器、启动入口。

pub mod config;
pub mod dto;
pub mod error;
pub mod excel;
pub mod handler;
pub mod middleware;
pub mod router;
pub mod state;
pub mod static_files;

pub use router::app_router;
pub use state::{AppState, JobContextImpl};
