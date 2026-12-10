//! 运行配置：从内置默认值与可选 TOML 文件加载。

use figment::providers::{Data, Toml};
use figment::Figment;
use potato_db::RunMode;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 运行模式的 schema 镜像，仅用于生成 schema；枚举取值与 `RunMode` 一致。
#[allow(dead_code)]
#[derive(JsonSchema)]
#[serde(rename_all = "lowercase")]
enum RunModeSchema {
    Standalone,
    Cluster,
}

/// HTTP 服务与对外地址。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ServerConfig {
    /// 监听地址，格式 host:port。
    #[serde(default = "default_listen")]
    #[schemars(example = "0.0.0.0:8080", example = "127.0.0.1:9000")]
    pub listen: String,
    /// 对外可访问的基础地址，用于生成二维码中的考试链接。
    #[serde(default)]
    pub public_base_url: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            listen: default_listen(),
            public_base_url: String::new(),
        }
    }
}

fn default_listen() -> String {
    "0.0.0.0:8080".to_owned()
}

/// 日志输出格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    Text,
    Json,
}

/// 日志输出。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct LogConfig {
    /// 输出格式：text 为文本行，json 为单行 JSON 对象。
    #[serde(default = "default_log_format")]
    pub format: LogFormat,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            format: default_log_format(),
        }
    }
}

fn default_log_format() -> LogFormat {
    LogFormat::Text
}

/// 运行模式。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ModeConfig {
    /// standalone 为单实例部署，可使用 SQLite / PostgreSQL / MySQL（SQLite 时使用内存 Store）；
    /// cluster 为多副本部署，必须 PostgreSQL / MySQL 且必须配置 Redis。
    #[serde(default = "default_mode")]
    #[schemars(with = "RunModeSchema")]
    pub mode: RunMode,
}

impl Default for ModeConfig {
    fn default() -> Self {
        Self {
            mode: default_mode(),
        }
    }
}

fn default_mode() -> RunMode {
    RunMode::Standalone
}

/// 数据库连接。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct DatabaseConfig {
    /// 数据库连接串。SQLite 形如 sqlite://data/exam.db；PostgreSQL/MySQL 使用各自标准 URL。
    /// 留空表示在可执行文件同目录创建 exam.db；显式配置的路径（相对或绝对）仍按当前工作目录解析。
    #[serde(default = "default_dsn")]
    #[schemars(
        example = "sqlite://data/exam.db",
        example = "sqlite::memory:",
        example = "postgres://user:pass@host:5432/exam"
    )]
    pub dsn: String,
    /// 文件型 SQLite 库不存在时是否自动创建文件及其父目录。
    #[serde(default = "default_create_if_missing")]
    pub create_if_missing: bool,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            dsn: default_dsn(),
            create_if_missing: default_create_if_missing(),
        }
    }
}

/// 默认 DSN 为空：表示在可执行文件同目录创建 exam.db（见 `potato_db::resolve_dsn`）。
fn default_dsn() -> String {
    String::new()
}

fn default_create_if_missing() -> bool {
    true
}

/// Redis 连接。
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct RedisConfig {
    /// Redis 地址，cluster 模式必填；standalone 可留空以使用内存 Store。
    /// 三种形式：单机 / 主从直连 `redis://host:6379/3`；
    /// 主从高可用 `redis-sentinel://host:26379/0?sentinelServiceName=mymaster&node=host2:26379`；
    /// 分片 `redis-cluster://host:7000?node=host2:7001&node=host3:7002`。
    #[serde(default)]
    pub url: String,
    /// Redis 数据库编号（0-15）。显式设置时优先于 URL 路径中的库号；留空则使用 URL 路径（未指定为 0）。
    /// Redis Cluster 不支持 SELECT，库号只能为 0。
    #[serde(default)]
    #[schemars(range(min = 0, max = 15))]
    pub database: Option<u8>,
}

/// 安全与会话。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SecurityConfig {
    /// 管理端会话有效期，单位小时。
    #[serde(default = "default_admin_ttl")]
    #[schemars(range(min = 1))]
    pub session_admin_ttl_hours: u64,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            session_admin_ttl_hours: default_admin_ttl(),
        }
    }
}

fn default_admin_ttl() -> u64 {
    8
}

/// 完整应用配置。
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct AppConfig {
    /// 服务配置。
    #[serde(default)]
    pub server: ServerConfig,
    /// 运行模式配置。
    #[serde(default)]
    pub mode: ModeConfig,
    /// 数据库配置。
    #[serde(default)]
    pub database: DatabaseConfig,
    /// Redis 配置。
    #[serde(default)]
    pub redis: RedisConfig,
    /// 安全配置。
    #[serde(default)]
    pub security: SecurityConfig,
    /// 日志配置。
    #[serde(default)]
    pub log: LogConfig,
}

impl AppConfig {
    /// 从内置默认值与可选 TOML 文件加载配置。
    pub fn load(path: Option<&str>) -> anyhow::Result<Self> {
        let mut figment = Figment::from(figment::providers::Serialized::defaults(
            AppConfig::default(),
        ));
        if let Some(p) = path {
            figment = figment.merge(Data::<Toml>::file(p));
        }
        Ok(figment.extract()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use figment::providers::Serialized;

    fn load_str(toml: &str) -> AppConfig {
        Figment::from(Serialized::defaults(AppConfig::default()))
            .merge(Data::<Toml>::string(toml))
            .extract()
            .unwrap()
    }

    #[test]
    fn redis_database_defaults_to_none() {
        let config = load_str("");
        assert_eq!(config.redis.database, None);
        assert!(config.redis.url.is_empty());
    }

    #[test]
    fn redis_database_parsed_from_toml() {
        let config = load_str("[redis]\nurl = \"redis://127.0.0.1:6379/3\"\ndatabase = 4\n");
        assert_eq!(config.redis.database, Some(4));
        assert_eq!(config.redis.url, "redis://127.0.0.1:6379/3");
    }
}
