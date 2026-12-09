//! 运行配置：从内置默认值与可选 TOML 文件加载。

use figment::providers::{Format, Toml};

use figment::Figment;
use potato_core::sampling::MultiScoreStrategy;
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

/// 多选题判分策略的 schema 镜像，仅用于生成 schema；枚举取值与 `MultiScoreStrategy` 一致。
#[allow(dead_code)]
#[derive(JsonSchema)]
#[serde(rename_all = "snake_case")]
enum MultiScoreStrategySchema {
    NoPartial,
    Partial,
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
    /// standalone 为单进程 SQLite 部署；cluster 为多副本，必须 PostgreSQL/MySQL 且配置 Redis。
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

fn default_dsn() -> String {
    "sqlite://exam.db".to_owned()
}

fn default_create_if_missing() -> bool {
    true
}

/// Redis 连接。
#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct RedisConfig {
    /// Redis 地址，cluster 模式必填；standalone 可留空以使用内存 Store。
    #[serde(default)]
    pub url: String,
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

/// 考试相关默认值。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ExamConfig {
    /// 新建考试默认是否允许考生查询成绩。
    #[serde(default = "default_allow_query")]
    pub allow_query_default: bool,
    /// 多选题默认判分策略：全对得满分；no_partial 少选不得分，partial 少选得半分。
    #[serde(default = "default_multi_strategy")]
    #[schemars(with = "MultiScoreStrategySchema")]
    pub multi_score_strategy_default: MultiScoreStrategy,
    /// 触发切屏提醒的次数阈值。
    #[serde(default = "default_switch_threshold")]
    #[schemars(range(min = 1))]
    pub switch_warn_threshold: i64,
}

impl Default for ExamConfig {
    fn default() -> Self {
        Self {
            allow_query_default: default_allow_query(),
            multi_score_strategy_default: default_multi_strategy(),
            switch_warn_threshold: default_switch_threshold(),
        }
    }
}

fn default_allow_query() -> bool {
    true
}

fn default_multi_strategy() -> MultiScoreStrategy {
    MultiScoreStrategy::NoPartial
}

fn default_switch_threshold() -> i64 {
    3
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
    /// 考试默认配置。
    #[serde(default)]
    pub exam: ExamConfig,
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
            figment = figment.merge(Toml::file(p));
        }
        Ok(figment.extract()?)
    }
}
