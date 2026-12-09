//! 培训考试系统 Web 层：HTTP 路由、处理器、启动入口。

pub mod config;
pub mod download;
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

/// 按配置初始化全局日志订阅。
///
/// 日志级别取自 `RUST_LOG`；未设置时为 `info`，且屏蔽 `sqlx` 的 INFO 查询日志。
/// `RUST_LOG=sqlx=debug` 可开启 sqlx 查询日志。
pub fn init_logging(format: config::LogFormat) {
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;
    use tracing_subscriber::Layer;

    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,sqlx=warn"));
    let layer: Box<dyn Layer<tracing_subscriber::Registry> + Send + Sync> = match format {
        config::LogFormat::Text => tracing_subscriber::fmt::layer().with_target(true).boxed(),
        config::LogFormat::Json => tracing_subscriber::fmt::layer().json().with_target(true).boxed(),
    };
    tracing_subscriber::registry()
        .with(layer.with_filter(filter))
        .init();
}
