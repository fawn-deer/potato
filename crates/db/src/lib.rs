//! 数据库连接与启动校验（Spec §4）。
//!
//! - `standalone`：SQLite，内存 Store；文件锁由 api 启动入口持有。
//! - `standalone + redis`：SQLite，Redis Store。
//! - `cluster`：PostgreSQL / MySQL + Redis；SQLite 或未配 Redis 直接拒绝启动。

use sea_orm::{Database, DatabaseConnection, DbErr};
use serde::{Deserialize, Serialize};

/// 运行模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunMode {
    Standalone,
    Cluster,
}

impl RunMode {
    pub fn parse(s: &str) -> anyhow::Result<Self> {
        match s.trim().to_lowercase().as_str() {
            "standalone" => Ok(RunMode::Standalone),
            "cluster" => Ok(RunMode::Cluster),
            other => Err(anyhow::anyhow!("未知运行模式: {other}（应为 standalone / cluster）")),
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            RunMode::Standalone => "standalone",
            RunMode::Cluster => "cluster",
        }
    }
}

/// 连接封装。
#[derive(Clone, Debug)]
pub struct DbConn {
    pub conn: DatabaseConnection,
    pub mode: RunMode,
    /// DSN 是否 SQLite（用于启动校验）
    pub is_sqlite: bool,
}

impl DbConn {
    /// 建立连接并执行启动校验。
    ///
    /// `redis_configured`：cluster 模式下是否配置了 Redis（由 api 层传入）。
    /// 返回 `Err` 时调用方应直接退出进程，不降级。
    pub async fn connect_with_mode(
        mode: RunMode,
        dsn: &str,
        redis_configured: bool,
    ) -> anyhow::Result<Self> {
        let is_sqlite = dsn.trim_start().to_lowercase().starts_with("sqlite:");

        // 校验 1/2/3：cluster 必须 PG/MySQL 且配置 Redis
        if mode == RunMode::Cluster {
            if is_sqlite {
                anyhow::bail!("cluster 模式禁止使用 SQLite，请切换 PostgreSQL / MySQL");
            }
            if !redis_configured {
                anyhow::bail!("cluster 模式必须配置 Redis 地址");
            }
        }

        let normalized = normalize_sqlite_url(dsn);
        let conn = Database::connect(&normalized).await?;
        Ok(Self {
            conn,
            mode,
            is_sqlite,
        })
    }

    /// 执行迁移（standalone 启动调用；cluster 由 Job 调用）。
    pub async fn migrate(&self) -> anyhow::Result<()> {
        use potato_migration::Migrator;
        use sea_orm_migration::MigratorTrait;
        Migrator::up(&self.conn, None).await?;
        Ok(())
    }

    /// 存活 / 就绪探针：执行一次 `SELECT 1`。
    pub async fn ping(&self) -> anyhow::Result<()> {
        use sea_orm::{ConnectionTrait, Statement};
        let backend = self.conn.get_database_backend();
        let stmt = Statement::from_string(backend, "SELECT 1".to_owned());
        self.conn.execute(stmt).await?;
        Ok(())
    }
}

/// 从 DSN 中提取 SQLite 文件路径（仅 `sqlite:` 前缀。内存库返回 None）。
pub fn sqlite_file_path(dsn: &str) -> Option<std::path::PathBuf> {
    let s = dsn.trim();
    let rest = s.strip_prefix("sqlite:")?;
    let rest = rest.trim_start_matches('/');
    if rest.is_empty() || rest == ":memory:" {
        return None;
    }
    Some(std::path::PathBuf::from(rest))
}

/// sqlx 接受 `sqlite://<path>`；统一规范化用户配置。
fn normalize_sqlite_url(dsn: &str) -> String {
    let s = dsn.trim();
    if !s.to_lowercase().starts_with("sqlite:") {
        return s.to_owned();
    }
    if s.contains('?') {
        return s.to_owned();
    }
    if s == "sqlite::memory:" || s == "sqlite://:memory:" {
        return "sqlite::memory:".to_owned();
    }
    let raw = s.strip_prefix("sqlite:").unwrap_or(s);
    let raw = raw.trim_start_matches('/');
    format!("sqlite://{raw}")
}

/// 把 sea-orm 的 DbErr 转成 AppError（供仓储层统一使用）。
pub fn db_err(e: DbErr) -> potato_core::AppError {
    potato_core::AppError::Internal(format!("数据库错误: {e}"))
}

pub mod repos;
