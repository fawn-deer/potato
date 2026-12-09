//! 服务启动入口。

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use sea_orm::EntityTrait;

use potato_api::{config::AppConfig, state, state::JobContextImpl, AppState};
use potato_db::{sqlite_file_path, DbConn, RunMode};
use potato_jobs::JobScheduler;
use potato_queue::ScoreQueue;
use potato_store::MemoryStore;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// 初始化 tracing：stdout JSON 输出。
fn init_tracing() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .json()
                .with_target(true),
        )
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
}

/// standalone 模式对数据目录取排他锁。
fn acquire_file_lock(dsn: &str) -> anyhow::Result<Option<std::fs::File>> {
    use fs2::FileExt;
    let Some(path) = sqlite_file_path(dsn) else {
        return Ok(None);
    };
    let parent = path.parent().unwrap_or(std::path::Path::new("."));
    std::fs::create_dir_all(parent)?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .open(parent.join("exam.db.lock"))?;
    match file.try_lock_exclusive() {
        Ok(()) => Ok(Some(file)),
        Err(_) => anyhow::bail!("数据目录已被另一个实例锁定"),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();
    let config_path = std::env::args().nth(1);
    let config = AppConfig::load(config_path.as_deref())?;
    let mode = config.mode.mode;
    let redis_configured = !config.redis.url.trim().is_empty();
    let _file_lock = if mode == RunMode::Standalone {
        acquire_file_lock(&config.database.dsn)?
    } else {
        None
    };

    let db = DbConn::connect_with_mode(mode, &config.database.dsn, redis_configured).await?;
    if mode == RunMode::Standalone {
        db.migrate().await?;
    }

    let store: Arc<dyn potato_store::Store> = Arc::new(MemoryStore::new());
    let queue = ScoreQueue::new(1024);
    let app_state = AppState::new(db.conn.clone(), store, queue, config);

    spawn_score_worker(app_state.clone());

    let ctx = Arc::new(JobContextImpl {
        state: app_state.clone(),
    });
    let scheduler = JobScheduler::new(ctx);
    let job_handle = scheduler.spawn();

    let listen = app_state.config.server.listen.clone();
    let addr: SocketAddr = listen
        .parse()
        .map_err(|_| anyhow::anyhow!("监听地址非法: {listen}"))?;
    let app = potato_api::app_router(app_state);
    tracing::info!(%addr, "服务启动");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tokio::select! {
        result = axum::serve(listener, app) => result?,
        _ = job_handle => tracing::warn!("后台调度器已退出"),
    }
    Ok(())
}

/// 启动进程内判分 worker。
fn spawn_score_worker(state: AppState) {
    tokio::spawn(async move {
        let mut receiver = match state.queue.drain().await {
            Some(r) => r,
            None => return,
        };
        while let Some(sheet_id) = receiver.recv().await {
            let result = async {
                let sheets = potato_db::repos::sheet::list_submitted(&state.db).await?;
                let Some(sheet) = sheets.into_iter().find(|s| s.id as i64 == sheet_id) else {
                    return Ok::<_, potato_core::AppError>(());
                };
                let exam = potato_entity::exam::Entity::find_by_id(sheet.exam_id)
                    .one(&state.db)
                    .await
                    .map_err(|e| potato_core::AppError::Internal(e.to_string()))?;
                let Some(exam) = exam else { return Ok(()) };
                let strategy = state.multi_strategy(&exam).await.as_str().to_owned();
                potato_db::repos::sheet::score_sheet(&state.db, sheet.id, &strategy).await?;
                state.clear_score_pending(sheet.id).await?;
                Ok(())
            }
            .await;
            if let Err(e) = result {
                tracing::warn!(error = %e, sheet_id, "判分失败");
            }
        }
    });
}

/// 占位：显式保留 Duration 导入便于后续扩展 worker 参数。
#[allow(dead_code)]
fn _timeout() -> Duration {
    Duration::from_secs(60)
}

/// 占位：显式保留 state 模块导入。
#[allow(dead_code)]
fn _state_mod() {
    let _ = state::reject_internal_id("1");
}
