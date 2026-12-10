//! 数据库连接与启动校验。
//!
//! - `standalone`：单实例部署，可使用 SQLite / PostgreSQL / MySQL；SQLite 时文件锁由 api 启动入口持有。
//! - `cluster`：多副本部署，必须 PostgreSQL / MySQL 且必须 Redis；SQLite 或未配 Redis 直接拒绝启动。

use sea_orm::{ConnectOptions, Database, DatabaseConnection};
use serde::{Deserialize, Serialize};

pub mod dsn;
pub use dsn::{resolve_dsn, DEFAULT_DB_FILE};

/// 当前可执行文件所在目录；取不到时回退到当前工作目录并告警。
pub fn exe_dir() -> std::path::PathBuf {
    let fallback = |reason: &str| -> std::path::PathBuf {
        tracing::warn!(reason, "无法定位可执行文件所在目录，回退到当前工作目录");
        std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
    };
    match std::env::current_exe() {
        Ok(exe) => match exe.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
            _ => fallback("可执行文件路径没有父目录"),
        },
        Err(err) => fallback(&format!("获取可执行文件路径失败: {err}")),
    }
}

/// 按可执行文件所在目录解析 DSN（留空 = 可执行文件同目录的 exam.db）。
pub fn resolve_dsn_for_current_exe(dsn: &str) -> String {
    resolve_dsn(dsn, &exe_dir())
}

/// 打印最终数据库位置：只对 SQLite 打印文件路径，其它协议只打印协议名（不泄露凭据）。
fn log_database_target(dsn: &str) {
    if !dsn.trim_start().to_ascii_lowercase().starts_with("sqlite:") {
        let scheme = dsn
            .split_once(':')
            .map(|(scheme, _)| scheme.to_ascii_lowercase())
            .unwrap_or_default();
        tracing::info!(%scheme, "数据库协议");
        return;
    }
    match sqlite_file_path(dsn) {
        Some(path) => tracing::info!(database = %path.display(), "SQLite 数据库文件"),
        None => tracing::info!("SQLite 使用内存数据库"),
    }
}

/// 运行模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunMode {
    /// 单实例模式，可使用 SQLite / PostgreSQL / MySQL。
    Standalone,
    /// 集群模式，必须使用 PostgreSQL / MySQL 并配置 Redis。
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
    /// 运行模式字符串。
    pub mode: RunMode,
    /// DSN 是否 SQLite（用于启动校验）
    pub is_sqlite: bool,
}

impl DbConn {
    /// 建立连接并执行启动校验。
    ///
    /// `redis_configured`：cluster 模式下是否配置了 Redis（由 api 层传入）。
    /// `create_if_missing`：SQLite 文件不存在时是否创建；其他数据库忽略。
    /// standalone 不限制数据库类型；返回 `Err` 时调用方应直接退出进程，不降级。
    ///
    /// DSN 留空时按可执行文件所在目录解析为 `sqlite://<exe_dir>/exam.db`；
    /// 显式配置的连接串原样使用（相对路径仍相对当前工作目录）。
    pub async fn connect_with_mode(
        mode: RunMode,
        dsn: &str,
        redis_configured: bool,
        create_if_missing: bool,
    ) -> anyhow::Result<Self> {
        let dsn = resolve_dsn_for_current_exe(dsn);
        log_database_target(&dsn);
        let dsn = dsn.as_str();
        let is_sqlite = dsn.trim_start().to_lowercase().starts_with("sqlite:");

        // 校验：cluster 必须 PG/MySQL 且配置 Redis；standalone 不限制数据库类型。
        if mode == RunMode::Cluster {
            if is_sqlite {
                anyhow::bail!("cluster 模式禁止使用 SQLite，请切换 PostgreSQL / MySQL");
            }
            if !redis_configured {
                anyhow::bail!("cluster 模式必须配置 Redis 地址");
            }
        }

        let sqlite_file = if is_sqlite {
            sqlite_file_path(dsn)
        } else {
            None
        };
        let conn = if let Some(path) = sqlite_file {
            if create_if_missing {
                if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                    std::fs::create_dir_all(parent)?;
                }
            }
            let mut options = ConnectOptions::new(dsn);
            options.map_sqlx_sqlite_opts(move |o| o.create_if_missing(create_if_missing));
            Database::connect(options).await?
        } else {
            Database::connect(dsn).await?
        };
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
        use sea_orm::ConnectionTrait;
        self.conn.execute_unprepared("SELECT 1").await?;
        Ok(())
    }
}

/// 从 DSN 中提取 SQLite 文件路径（仅 `sqlite:` 前缀。内存库返回 None）。
pub fn sqlite_file_path(dsn: &str) -> Option<std::path::PathBuf> {
    let s = dsn.trim();
    let rest = s.strip_prefix("sqlite:")?;
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    let rest = rest.split('?').next().unwrap_or(rest);
    if rest.is_empty() || rest == ":memory:" {
        return None;
    }
    Some(std::path::PathBuf::from(rest))
}

pub mod repos;
