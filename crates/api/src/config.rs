//! 运行配置：从文件与环境变量加载，提供默认值。

use figment::providers::{Env, Format, Toml};

use figment::Figment;
use potato_core::sampling::MultiScoreStrategy;
use potato_db::RunMode;
use serde::{Deserialize, Serialize};

/// 服务监听与对外地址配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    /// 监听地址，格式为 `host:port`。
    #[serde(default = "default_listen")]
    pub listen: String,
    /// 对外可访问的基础地址，用于生成二维码链接。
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

/// 运行模式配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModeConfig {
    /// 运行模式。
    #[serde(default = "default_mode")]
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

/// 数据库连接配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseConfig {
    /// 数据库连接串。
    #[serde(default = "default_dsn")]
    pub dsn: String,
    /// SQLite 文件不存在时是否自动创建。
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

/// Redis 连接配置。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RedisConfig {
    /// Redis 地址，集群模式下必填。
    #[serde(default)]
    pub url: String,
}

/// 安全相关配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityConfig {
    /// 管理端会话有效期，单位小时。
    #[serde(default = "default_admin_ttl")]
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

/// 考试默认配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamConfig {
    /// 是否允许考生查询成绩的默认开关。
    #[serde(default = "default_allow_query")]
    pub allow_query_default: bool,
    /// 多选题默认判分策略。
    #[serde(default = "default_multi_strategy")]
    pub multi_score_strategy_default: MultiScoreStrategy,
    /// 触发切屏提醒的次数阈值。
    #[serde(default = "default_switch_threshold")]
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
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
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
}

impl AppConfig {
    /// 从指定路径加载 TOML 配置，并使用环境变量覆盖。
    pub fn load(path: Option<&str>) -> anyhow::Result<Self> {
        let mut figment = Figment::from(figment::providers::Serialized::defaults(
            AppConfig::default(),
        ));
        if let Some(p) = path {
            figment = figment.merge(Toml::file(p));
        }
        figment = figment.merge(
            Env::raw()
                .only(&[
                    "MODE",
                    "DB_DSN",
                    "CREATE_IF_MISSING",
                    "REDIS_URL",
                    "PUBLIC_BASE_URL",
                ])
                .map(|k| match k.as_str() {
                    "MODE" => "mode.mode".into(),
                    "DB_DSN" => "database.dsn".into(),
                    "CREATE_IF_MISSING" => "database.create_if_missing".into(),
                    "REDIS_URL" => "redis.url".into(),
                    "PUBLIC_BASE_URL" => "server.public_base_url".into(),
                    other => other.into(),
                }),
        );
        Ok(figment.extract()?)
    }
}

