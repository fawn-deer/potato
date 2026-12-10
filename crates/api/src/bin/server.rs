//! 服务启动入口。

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::task::JoinHandle;

use potato_api::state::{score_sheet_once, JobContextImpl, ScoreOutcome};
use potato_api::{config::AppConfig, init_logging, AppState};
use potato_core::AppResult;
use potato_db::{repos, sqlite_file_path, DbConn, RunMode};
use potato_jobs::{JobContext, JobScheduler};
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
        // 锁文件内容无意义，只需保证 inode 稳定，不能截断。
        .truncate(false)
        .open(parent.join("exam.db.lock"))?;
    match file.try_lock_exclusive() {
        Ok(()) => Ok(Some(file)),
        Err(_) => anyhow::bail!("数据目录已被另一个实例锁定"),
    }
}

/// 持有一个后台任务句柄，离开作用域时取消它，避免监督者被取消后留下孤儿任务。
struct AbortOnDrop(Option<JoinHandle<()>>);

impl AbortOnDrop {
    fn new(handle: JoinHandle<()>) -> Self {
        Self(Some(handle))
    }

    /// 等待任务结束。
    async fn join(&mut self) -> Result<(), tokio::task::JoinError> {
        match self.0.as_mut() {
            Some(handle) => handle.await,
            None => std::future::pending().await,
        }
    }
}

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.abort();
        }
    }
}

/// 监督循环的重启退避：1s、2s、3s、4s，最长 5s。
fn restart_backoff(restarts: u32) -> Duration {
    Duration::from_secs(u64::from(1 + restarts.min(4)))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config_path = std::env::args().nth(1);
    let config = AppConfig::load(config_path.as_deref())?;
    init_logging(config.log.format);
    let mode = config.mode.mode;
    let redis_configured = !config.redis.url.trim().is_empty();
    // 与 DbConn 用同一套解析：留空时数据库落在可执行文件同目录（文件锁也要锁那个目录）。
    let dsn = potato_db::resolve_dsn_for_current_exe(&config.database.dsn);
    let _file_lock = if mode == RunMode::Standalone {
        acquire_file_lock(&dsn)?
    } else {
        None
    };

    let db = DbConn::connect_with_mode(
        mode,
        &dsn,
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

    let worker = spawn_score_worker(app_state.clone());
    let scheduler = spawn_scheduler_supervised(Arc::new(JobContextImpl::new(app_state.clone())));

    let listen = app_state.config.server.listen.clone();
    let addr: SocketAddr = listen
        .parse()
        .map_err(|_| anyhow::anyhow!("监听地址非法: {listen}"))?;
    let app = potato_api::app_router(app_state);
    tracing::info!(%addr, "服务启动");
    let listener = tokio::net::TcpListener::bind(addr).await?;

    // 关闭信号先通知 HTTP 层收尾；后台任务在收到信号时立即取消。
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let serve = axum::serve(listener, app).with_graceful_shutdown(async move {
        let _ = shutdown_rx.await;
    });
    let mut server_task = tokio::spawn(async move { serve.await });

    let served = tokio::select! {
        result = &mut server_task => {
            scheduler.abort();
            worker.abort();
            match result {
                Ok(inner) => inner,
                Err(err) => Err(std::io::Error::other(err.to_string())),
            }
        }
        _ = shutdown_signal() => {
            tracing::info!("收到关闭信号，正在关闭");
            scheduler.abort();
            worker.abort();
            let _ = shutdown_tx.send(());
            match (&mut server_task).await {
                Ok(inner) => inner,
                Err(err) => Err(std::io::Error::other(err.to_string())),
            }
        }
    };

    served?;
    tracing::info!("HTTP 服务已完成收尾，进程退出");
    Ok(())
}

/// 关闭信号：Ctrl+C 或（Unix）SIGTERM。
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %err, "监听 Ctrl+C 失败");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "监听 SIGTERM 失败");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

/// 以监督循环启动调度器：内层任务 panic 或退出后退避重启，绝不让进程静默结束。
fn spawn_scheduler_supervised<C>(ctx: Arc<C>) -> JoinHandle<()>
where
    C: JobContext,
{
    tokio::spawn(async move {
        let mut restarts: u32 = 0;
        loop {
            let mut inner = AbortOnDrop::new(JobScheduler::new(ctx.clone()).spawn());
            match inner.join().await {
                Ok(()) => tracing::error!(
                    restarts,
                    "后台调度器意外正常退出，退避后重启（进程继续提供服务）"
                ),
                Err(err) if err.is_panic() => tracing::error!(
                    restarts,
                    panic = ?err,
                    "后台调度器 panic，退避后重启（进程继续提供服务）"
                ),
                Err(err) => {
                    // 被取消（进程关闭）或运行时关闭：不再重启。
                    tracing::error!(restarts, error = %err, "后台调度器被取消，停止监督");
                    break;
                }
            }
            restarts += 1;
            let backoff = restart_backoff(restarts);
            tracing::warn!(restarts, ?backoff, "后台调度器重启倒计时");
            tokio::time::sleep(backoff).await;
        }
    })
}

/// 以监督循环启动判分 worker；单条失败不会中断循环，panic 由外层重建。
fn spawn_score_worker(state: AppState) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut restarts: u32 = 0;
        loop {
            let mut inner = AbortOnDrop::new(tokio::spawn(run_score_worker(state.clone())));
            match inner.join().await {
                Ok(()) => {
                    // 队列关闭后重建没有意义。
                    tracing::error!(restarts, "判分 worker 已退出，不再重启");
                    break;
                }
                Err(err) if err.is_panic() => {
                    restarts += 1;
                    let backoff = restart_backoff(restarts);
                    tracing::error!(restarts, ?backoff, "判分 worker 异常退出，准备重建");
                    tokio::time::sleep(backoff).await;
                }
                Err(err) => {
                    tracing::error!(restarts, error = %err, "判分 worker 被取消");
                    break;
                }
            }
        }
    })
}

/// worker 主体：逐条判分，成功 / 跳过 / 失败统一清理去重键。
async fn run_score_worker(state: AppState) {
    let Some(mut receiver) = state.queue.drain().await else {
        tracing::error!("判分队列已关闭，worker 退出");
        return;
    };
    while let Some(sheet_id) = receiver.recv().await {
        let outcome = score_one_queued(&state, sheet_id).await;
        // 无论结果如何都要清掉去重键，否则该答卷 10 分钟内不会再被判分。
        if let Err(err) = state.clear_score_pending(sheet_id as i32).await {
            tracing::warn!(sheet_id, error = %err, "清理判分去重键失败");
        }
        match outcome {
            Ok(ScoreOutcome::Graded) => tracing::debug!(sheet_id, "判分完成"),
            Ok(ScoreOutcome::Skipped) => tracing::debug!(sheet_id, "答卷无需判分，跳过"),
            Ok(ScoreOutcome::Failed) => tracing::warn!(sheet_id, "判分失败，等待调度器重试"),
            Err(err) => tracing::warn!(sheet_id, error = %err, "判分失败，等待调度器重试"),
        }
    }
    tracing::error!("判分队列已关闭，worker 退出");
}

/// 队列中的单条判分：按 id 精确取卷，不再全表扫描。
async fn score_one_queued(state: &AppState, sheet_id: i64) -> AppResult<ScoreOutcome> {
    let Some(sheet) = repos::sheet::find_submitted_by_id(&state.db, sheet_id as i32).await? else {
        return Ok(ScoreOutcome::Skipped);
    };
    score_sheet_once(&state.db, &sheet).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn restart_backoff_grows_then_caps() {
        let secs: Vec<u64> = (0..7).map(|n| restart_backoff(n).as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 3, 4, 5, 5, 5]);
    }

    #[tokio::test]
    async fn abort_on_drop_cancels_task() {
        let flag = Arc::new(AtomicBool::new(false));
        let task_flag = flag.clone();
        let handle = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(30)).await;
            task_flag.store(true, Ordering::SeqCst);
        });
        drop(AbortOnDrop::new(handle));
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!flag.load(Ordering::SeqCst), "被丢弃的句柄应取消后台任务");
    }
}
