//! 命令行任务入口。
//!
//! 与进程内调度器共用同一把租约锁（`potato_jobs::DEFAULT_LOCK_NAME`），
//! 三个执行类子命令在开始前抢锁，结束后（含失败路径）释放，避免与运行中的服务重复处理。

use std::sync::Arc;

use potato_api::state::{validate_config, JobContextImpl};
use potato_api::{config::AppConfig, init_logging, AppState};
use potato_db::DbConn;
use potato_jobs::{JobContext, DEFAULT_LOCK_NAME};
use potato_queue::ScoreQueue;
use potato_store::{job_lock_key, MemoryStore, RedisStore, Store, JOB_LOCK_TTL};

const USAGE: &str = "用法: job <migrate|advance|settle-expired|score|check-config> [config.toml]";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or_else(|| anyhow::anyhow!(USAGE))?;
    let config_path = args.next();
    let config = AppConfig::load(config_path.as_deref())?;
    init_logging(config.log.format);

    match command.as_str() {
        "check-config" => check_config(&config),
        "migrate" => migrate(&config).await?,
        "advance" | "settle-expired" | "score" => run_phase(&config, &command).await?,
        other => anyhow::bail!("未知子命令: {other}\n{USAGE}"),
    }
    Ok(())
}

/// 静态校验配置；有错时逐条打印并以非 0 退出。不建立任何网络连接。
fn check_config(config: &AppConfig) {
    let errors = validate_config(config);
    if errors.is_empty() {
        println!("配置检查通过");
        return;
    }
    for err in &errors {
        eprintln!("配置错误: {err}");
    }
    println!("配置检查未通过：{} 项错误", errors.len());
    std::process::exit(1);
}

/// 只连数据库（迁移不需要 Redis 连接）。
async fn connect_db(config: &AppConfig) -> anyhow::Result<DbConn> {
    let redis_configured = !config.redis.url.trim().is_empty();
    DbConn::connect_with_mode(
        config.mode.mode,
        &config.database.dsn,
        redis_configured,
        config.database.create_if_missing,
    )
    .await
}

/// 建库并返回（数据库连接, 会话存储）。
async fn connect(config: &AppConfig) -> anyhow::Result<(DbConn, Arc<dyn Store>)> {
    let redis_configured = !config.redis.url.trim().is_empty();
    let db = connect_db(config).await?;
    let store: Arc<dyn Store> = if redis_configured {
        Arc::new(RedisStore::connect(&config.redis.url, config.redis.database).await?)
    } else {
        Arc::new(MemoryStore::new())
    };
    Ok((db, store))
}

/// cluster 模式没有启动期迁移，由本子命令负责；重复执行幂等。
async fn migrate(config: &AppConfig) -> anyhow::Result<()> {
    let db = connect_db(config).await?;
    db.migrate().await?;
    println!("迁移完成");
    Ok(())
}

/// 执行类子命令：抢锁 → 执行阶段 → 释放锁（失败路径也释放）→ 打印统计。
async fn run_phase(config: &AppConfig, command: &str) -> anyhow::Result<()> {
    let redis_configured = !config.redis.url.trim().is_empty();
    let (db, store) = connect(config).await?;
    let key = job_lock_key(DEFAULT_LOCK_NAME);
    let token = new_token();

    let locked = if redis_configured {
        if !store.set_nx(&key, &token, JOB_LOCK_TTL).await? {
            println!("另一个 job 正在运行，已退出");
            return Ok(());
        }
        true
    } else {
        println!("未配置 Redis：内存存储无法跨进程加锁，本次跳过锁保护");
        false
    };

    let state = AppState::new(
        db.conn.clone(),
        store.clone(),
        ScoreQueue::new(32),
        config.clone(),
    );
    let ctx = JobContextImpl::new(state);

    let outcome = match command {
        "advance" => ctx.advance_published().await.map(|r| {
            format!(
                "考试状态推进成功 {} 场 / 跳过 {} / 失败 {}",
                r.ok, r.skipped, r.failed
            )
        }),
        "settle-expired" => ctx.settle_expired().await.map(|r| {
            format!(
                "超时结算成功 {} / 跳过 {} / 失败 {}",
                r.ok, r.skipped, r.failed
            )
        }),
        _ => ctx
            .score_pending()
            .await
            .map(|r| format!("判分成功 {} / 跳过 {} / 失败 {}", r.ok, r.skipped, r.failed)),
    };

    if locked {
        if let Err(err) = store.del_if_equal(&key, &token).await {
            eprintln!("释放 job 锁失败: {err}");
        }
    }

    println!("{}", outcome?);
    Ok(())
}

/// 本次进程的锁令牌。
fn new_token() -> Vec<u8> {
    let now = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
    format!("cli:{now}:{}", std::process::id()).into_bytes()
}
