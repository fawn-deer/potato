//! 命令行任务入口。

use std::sync::Arc;

use potato_api::{config::AppConfig, init_logging};
use potato_db::{DbConn, RunMode};
use potato_store::{MemoryStore, RedisStore, Store};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let command = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("用法: job <settle-expired|score|check-config> [config.toml]"))?;
    let config_path = args.next();
    let config = AppConfig::load(config_path.as_deref())?;
    init_logging(config.log.format);

    match command.as_str() {
        "check-config" => {
            // 仅 cluster 校验数据库类型与 Redis；standalone 不限制数据库类型。
            let mode = config.mode.mode;
            let redis = !config.redis.url.trim().is_empty();
            if mode == RunMode::Cluster {
                if config.database.dsn.trim_start().to_lowercase().starts_with("sqlite:") {
                    anyhow::bail!("cluster 模式禁止使用 SQLite");
                }
                if !redis {
                    anyhow::bail!("cluster 模式必须配置 Redis 地址");
                }
            }
            println!("配置检查通过");
        }
        "settle-expired" | "score" => {
            let mode = config.mode.mode;
            let redis = !config.redis.url.trim().is_empty();
            let db = DbConn::connect_with_mode(
                mode,
                &config.database.dsn,
                redis,
                config.database.create_if_missing,
            )
            .await?;
            let store: Arc<dyn Store> = if redis {
                Arc::new(RedisStore::connect(&config.redis.url, config.redis.database).await?)
            } else {
                Arc::new(MemoryStore::new())
            };
            match command.as_str() {
                "settle-expired" => {
                    let sheets = potato_db::repos::sheet::list_in_progress(&db.conn).await?;
                    let mut count = 0;
                    for sheet in &sheets {
                        if potato_db::repos::sheet::settle_expired(&db.conn, sheet).await? {
                            count += 1;
                        }
                    }
                    println!("超时结算 {count} 份答卷");
                }
                _ => {
                    let strategy = potato_db::repos::setting::get_multi_score_strategy(&db.conn).await?;
                    let sheets = potato_db::repos::sheet::list_submitted(&db.conn).await?;
                    let len = sheets.len();
                    for sheet in &sheets {
                        potato_db::repos::sheet::score_sheet(&db.conn, sheet.id, &strategy).await?;
                    }
                    println!("判分处理 {len} 份答卷");
                }
            }
            let _ = store;
        }
        other => anyhow::bail!("未知子命令: {other}"),
    }
    Ok(())
}
