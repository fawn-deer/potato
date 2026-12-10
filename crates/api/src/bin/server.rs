//! 服务启动入口。

use std::net::SocketAddr;
use std::sync::Arc;

use sea_orm::EntityTrait;

use potato_api::{config::AppConfig, init_logging, state::JobContextImpl, AppState};
use potato_db::{sqlite_file_path, DbConn, RunMode};
use potato_jobs::JobScheduler;
use potato_queue::ScoreQueue;
use potato_store::{MemoryStore, RedisStore, Store};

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
    let config_path = std::env::args().nth(1);
    let config = AppConfig::load(config_path.as_deref())?;
    init_logging(config.log.format);
    let mode = config.mode.mode;
    let redis_configured = !config.redis.url.trim().is_empty();
    let _file_lock = if mode == RunMode::Standalone {
        acquire_file_lock(&config.database.dsn)?
    } else {
        None
    };

    let db = DbConn::connect_with_mode(
        mode,
        &config.database.dsn,
        redis_configured,
        config.database.create_if_missing,
    )
    .await?;
    if mode == RunMode::Standalone {
        db.migrate().await?;
    }

    let store: Arc<dyn Store> = if redis_configured {
        let store = Arc::new(RedisStore::connect(&config.redis.url, config.redis.database).await?);
        tracing::info!("会话与缓存使用 Redis 存储");
        store
    } else {
        tracing::info!("会话与缓存使用内存存储");
        Arc::new(MemoryStore::new())
    };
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
