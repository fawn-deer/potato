//! 会话、锁与缓存的存储抽象以及进程内实现。

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use potato_core::error::AppResult;
use tokio::sync::RwLock;

/// 管理端会话的有效期，8 小时。
pub const ADMIN_SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);
/// 判分去重键（[`score_pending_key`]）的有效期，10 分钟。
///
/// 写入该键后应在判分完成时清理；入队失败时应回滚，否则答卷会被跳过。
pub const SCORE_PENDING_TTL: Duration = Duration::from_secs(10 * 60);
/// 后台任务租约锁的有效期，60 秒。
///
/// 锁持有者需在到期前续期，否则其他实例可以抢占该任务。
pub const JOB_LOCK_TTL: Duration = Duration::from_secs(60);

/// 管理端会话键前缀。
pub const SESS_ADMIN_PREFIX: &str = "sess:admin:";
/// 考生会话键前缀。
pub const SESS_CAND_PREFIX: &str = "sess:cand:";
/// 考生当前会话键前缀。
pub const SESS_CUR_PREFIX: &str = "sess:cur:";
/// 判分任务去重键前缀。
pub const SCORE_PENDING_PREFIX: &str = "cache:score_pending:";
/// 后台任务锁键前缀。
pub const JOB_LOCK_PREFIX: &str = "job:lock:";

/// 生成管理端会话键。
pub fn sess_admin_key(sid: &str) -> String {
    format!("{SESS_ADMIN_PREFIX}{sid}")
}

/// 生成考生会话键。
pub fn sess_cand_key(sid: &str) -> String {
    format!("{SESS_CAND_PREFIX}{sid}")
}

/// 生成考生当前会话键。
pub fn sess_cur_key(candidate_id: i64) -> String {
    format!("{SESS_CUR_PREFIX}{candidate_id}")
}

/// 生成判分任务去重键。
pub fn score_pending_key(sheet_id: i64) -> String {
    format!("{SCORE_PENDING_PREFIX}{sheet_id}")
}

/// 生成后台任务锁键。
pub fn job_lock_key(name: &str) -> String {
    format!("{JOB_LOCK_PREFIX}{name}")
}

/// 键值存储接口。所有方法在键缺失时返回业务错误以外的正常值。
#[async_trait]
pub trait Store: Send + Sync {
    /// 读取键对应的值。键不存在或已过期时返回 `None`。
    async fn get(&self, key: &str) -> AppResult<Option<Vec<u8>>>;
    /// 写入键值并设置有效期。有效期从写入时刻开始计算。
    async fn set(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<()>;
    /// 删除键。键不存在时不报错。
    async fn del(&self, key: &str) -> AppResult<()>;
    /// 仅当键不存在或已过期时写入，返回是否写入成功。
    async fn set_nx(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<bool>;
    /// 仅当键存在、未过期且值相等时重置有效期，返回是否续期成功。
    async fn renew_if_equal(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<bool>;
    /// 仅当键存在、未过期且值相等时删除；其它情况不报错。
    async fn del_if_equal(&self, key: &str, val: &[u8]) -> AppResult<()>;
    /// 删除所有以 `prefix` 开头的键。
    async fn del_by_prefix(&self, prefix: &str) -> AppResult<()>;
}

/// 可跨任务共享的存储句柄。
pub type DynStore = Arc<dyn Store>;

type Entry = (Vec<u8>, Instant, Duration);

static GLOBAL_MAP: std::sync::OnceLock<RwLock<HashMap<String, Entry>>> = std::sync::OnceLock::new();

fn global_map() -> &'static RwLock<HashMap<String, Entry>> {
    GLOBAL_MAP.get_or_init(|| RwLock::new(HashMap::new()))
}

fn purge(map: &mut HashMap<String, Entry>) {
    let now = Instant::now();
    map.retain(|_, (_, expires_at, _)| *expires_at > now);
}

fn is_live(map: &HashMap<String, Entry>, key: &str) -> bool {
    match map.get(key) {
        Some((_, expires_at, _)) => *expires_at > Instant::now(),
        None => false,
    }
}

/// 进程内存储。所有实例共享同一份键值表；过期条目在读取时惰性清理。
pub struct MemoryStore;

impl Default for MemoryStore {
    fn default() -> Self {
        Self
    }
}

impl MemoryStore {
    /// 构造存储句柄。所有句柄共享同一份键值表。
    pub fn new() -> Self {
        Self
    }

    /// 返回当前未过期条目数。
    pub async fn len(&self) -> usize {
        let mut map = global_map().write().await;
        purge(&mut map);
        map.len()
    }

    /// 当前是否没有未过期条目。
    pub async fn is_empty(&self) -> bool {
        self.len().await == 0
    }

    /// 清空键值表。
    pub async fn clear(&self) {
        global_map().write().await.clear();
    }
}

#[async_trait]
impl Store for MemoryStore {
    async fn get(&self, key: &str) -> AppResult<Option<Vec<u8>>> {
        let mut map = global_map().write().await;
        purge(&mut map);
        Ok(map.get(key).map(|(val, _, _)| val.clone()))
    }

    async fn set(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<()> {
        let mut map = global_map().write().await;
        map.insert(key.to_owned(), (val.to_vec(), Instant::now() + ttl, ttl));
        Ok(())
    }

    async fn del(&self, key: &str) -> AppResult<()> {
        let mut map = global_map().write().await;
        map.remove(key);
        Ok(())
    }

    async fn set_nx(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<bool> {
        let mut map = global_map().write().await;
        if is_live(&map, key) {
            return Ok(false);
        }
        map.insert(key.to_owned(), (val.to_vec(), Instant::now() + ttl, ttl));
        Ok(true)
    }

    async fn renew_if_equal(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<bool> {
        let mut map = global_map().write().await;
        let now = Instant::now();
        match map.get_mut(key) {
            Some((current, expires_at, stored_ttl))
                if *expires_at > now && current.as_slice() == val =>
            {
                *expires_at = now + ttl;
                *stored_ttl = ttl;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    async fn del_if_equal(&self, key: &str, val: &[u8]) -> AppResult<()> {
        let mut map = global_map().write().await;
        let remove = match map.get(key) {
            Some((current, expires_at, _)) => {
                *expires_at > Instant::now() && current.as_slice() == val
            }
            None => false,
        };
        if remove {
            map.remove(key);
        }
        Ok(())
    }

    async fn del_by_prefix(&self, prefix: &str) -> AppResult<()> {
        let mut map = global_map().write().await;
        map.retain(|k, _| !k.starts_with(prefix));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::sleep;

    const P: &str = "infra-ut:";

    #[test]
    fn key_helpers_follow_spec() {
        assert_eq!(sess_admin_key("abc"), "sess:admin:abc");
        assert_eq!(sess_cand_key("abc"), "sess:cand:abc");
        assert_eq!(sess_cur_key(42), "sess:cur:42");
        assert_eq!(score_pending_key(7), "cache:score_pending:7");
        assert_eq!(job_lock_key("settle-expired"), "job:lock:settle-expired");
    }

    #[test]
    fn ttl_constants_keep_documented_values() {
        assert_eq!(SCORE_PENDING_TTL, Duration::from_secs(600));
        assert_eq!(JOB_LOCK_TTL, Duration::from_secs(60));
    }

    #[tokio::test]
    async fn get_missing_and_set_then_get() {
        let store = MemoryStore::new();
        let key = format!("{P}get-set");
        assert_eq!(store.get(&key).await.unwrap(), None);
        store.set(&key, b"v", Duration::from_secs(60)).await.unwrap();
        assert_eq!(store.get(&key).await.unwrap(), Some(b"v".to_vec()));
        store.del(&key).await.unwrap();
    }

    #[tokio::test]
    async fn ttl_expires_entry() {
        let store = MemoryStore::new();
        let key = format!("{P}ttl");
        store.set(&key, b"v", Duration::from_millis(40)).await.unwrap();
        assert_eq!(store.get(&key).await.unwrap(), Some(b"v".to_vec()));
        sleep(Duration::from_millis(70)).await;
        assert_eq!(store.get(&key).await.unwrap(), None);
    }

    #[tokio::test]
    async fn set_nx_is_atomic_under_competition() {
        let store = Arc::new(MemoryStore::new());
        let key = format!("{P}nx-race");
        let (a, b) = tokio::join!(
            store.set_nx(&key, b"a", Duration::from_secs(60)),
            store.set_nx(&key, b"b", Duration::from_secs(60)),
        );
        let wins = u8::from(a.unwrap()) + u8::from(b.unwrap());
        assert_eq!(wins, 1);
        let val = store.get(&key).await.unwrap().unwrap();
        assert!(val == b"a" || val == b"b");
        store.del(&key).await.unwrap();
    }

    #[tokio::test]
    async fn set_nx_succeeds_after_expiry() {
        let store = MemoryStore::new();
        let key = format!("{P}nx-expiry");
        store
            .set_nx(&key, b"old", Duration::from_millis(30))
            .await
            .unwrap();
        sleep(Duration::from_millis(60)).await;
        assert!(store
            .set_nx(&key, b"new", Duration::from_secs(60))
            .await
            .unwrap());
        assert_eq!(store.get(&key).await.unwrap(), Some(b"new".to_vec()));
        store.del(&key).await.unwrap();
    }

    #[tokio::test]
    async fn renew_if_equal_only_when_value_matches() {
        let store = MemoryStore::new();
        let key = format!("{P}renew");
        store
            .set(&key, b"owner", Duration::from_millis(60))
            .await
            .unwrap();
        assert!(!store
            .renew_if_equal(&key, b"other", Duration::from_secs(60))
            .await
            .unwrap());
        assert!(!store
            .renew_if_equal(&format!("{P}renew-missing"), b"owner", Duration::from_secs(60))
            .await
            .unwrap());
        sleep(Duration::from_millis(30)).await;
        assert!(store
            .renew_if_equal(&key, b"owner", Duration::from_secs(2))
            .await
            .unwrap());
        sleep(Duration::from_millis(60)).await;
        assert_eq!(store.get(&key).await.unwrap(), Some(b"owner".to_vec()));
        store.del(&key).await.unwrap();
    }

    #[tokio::test]
    async fn del_and_del_if_equal() {
        let store = MemoryStore::new();
        let key = format!("{P}del");
        store.set(&key, b"v", Duration::from_secs(60)).await.unwrap();
        store.del_if_equal(&key, b"wrong").await.unwrap();
        assert_eq!(store.get(&key).await.unwrap(), Some(b"v".to_vec()));
        store.del_if_equal(&key, b"v").await.unwrap();
        assert_eq!(store.get(&key).await.unwrap(), None);
        store.del_if_equal(&key, b"v").await.unwrap();
        store.del(&key).await.unwrap();

        let expired = format!("{P}del-expired");
        store
            .set(&expired, b"v", Duration::from_millis(20))
            .await
            .unwrap();
        sleep(Duration::from_millis(40)).await;
        store.del_if_equal(&expired, b"v").await.unwrap();
        assert_eq!(store.get(&expired).await.unwrap(), None);
    }

    #[tokio::test]
    async fn del_by_prefix_removes_only_matching_keys() {
        let store = MemoryStore::new();
        let prefix = format!("{P}prefix:");
        for key in [
            format!("{prefix}admin1"),
            format!("{prefix}admin2"),
            format!("{prefix}cand3"),
        ] {
            store.set(&key, b"v", Duration::from_secs(60)).await.unwrap();
        }
        let other = format!("{P}prefix-other");
        store.set(&other, b"v", Duration::from_secs(60)).await.unwrap();
        store.del_by_prefix(&prefix).await.unwrap();
        assert_eq!(store.get(&format!("{prefix}admin1")).await.unwrap(), None);
        assert_eq!(store.get(&format!("{prefix}admin2")).await.unwrap(), None);
        assert_eq!(store.get(&format!("{prefix}cand3")).await.unwrap(), None);
        assert_eq!(store.get(&other).await.unwrap(), Some(b"v".to_vec()));
        store.del(&other).await.unwrap();
    }
}

#[cfg(feature = "redis")]
mod redis_impl {
    use std::time::Duration;

    use async_trait::async_trait;
    use fred::prelude::{
        Builder, ClientLike, Config, Expiration, KeysInterface, LuaInterface, SetOptions, Value,
    };
    use fred::types::scan::Scanner;
    use futures_util::StreamExt;
    use potato_core::error::{AppError, AppResult};

    /// 比较后重置有效期的 Lua 脚本，值按字节比较。
    const RENEW_SCRIPT: &str = r"
local current = redis.call('GET', KEYS[1])
if not current then return 0 end
if current ~= ARGV[1] then return 0 end
redis.call('PEXPIRE', KEYS[1], ARGV[2])
return 1
";

    /// 比较后删除的 Lua 脚本，键缺失或值不等时返回 0。
    const DEL_IF_EQUAL_SCRIPT: &str = r"
local current = redis.call('GET', KEYS[1])
if not current then return 0 end
if current ~= ARGV[1] then return 0 end
redis.call('DEL', KEYS[1])
return 1
";

    fn map_err(err: fred::error::Error) -> AppError {
        AppError::Internal(format!("redis: {err}"))
    }

    /// 取值转成 redis 参数值，按原始字节传递。
    fn bytes_value(val: &[u8]) -> Value {
        Value::from(val.to_vec().into_boxed_slice())
    }

    /// 有效期转成毫秒，最小 1 毫秒。
    fn ttl_ms(ttl: Duration) -> i64 {
        let ms = ttl.as_millis().min(i64::MAX as u128) as i64;
        ms.max(1)
    }

    /// 取出一页扫描结果中的键名。
    fn page_keys(page: &fred::types::scan::ScanResult) -> Vec<String> {
        page.results()
            .iter()
            .flatten()
            .map(|key| key.as_str_lossy().into_owned())
            .collect()
    }

    /// URL 的 scheme 是否为分片（以 `-cluster` 结尾）。
    fn is_cluster_url(url: &str) -> bool {
        match url.split_once("://") {
            Some((scheme, _)) => scheme.ends_with("-cluster"),
            None => false,
        }
    }

    /// 从 URL 路径中读取库号，路径为空时返回 `None`。
    fn url_path_database(url: &str) -> Option<&str> {
        let rest = url.split_once("://")?.1;
        let rest = rest.split(['?', '#']).next().unwrap_or(rest);
        let path = rest.split_once('/').map(|(_, path)| path).unwrap_or("");
        let path = path.trim_matches('/');
        (!path.is_empty()).then_some(path)
    }

    /// 由 URL 与可选库号构造 fred 客户端配置。
    ///
    /// URL 的 scheme 决定拓扑：`redis://` 为单机或主从直连，
    /// `redis-sentinel://` 为 Sentinel 主从高可用，`redis-cluster://` 为分片。
    /// 显式 `database` 优先于 URL 路径中的库号；分片模式不支持 SELECT，只接受库号 0。
    pub fn build_config(url: &str, database: Option<u8>) -> anyhow::Result<Config> {
        let mut config = Config::from_url(url)?;
        if is_cluster_url(url) {
            if let Some(db) = database {
                if db != 0 {
                    anyhow::bail!("Redis Cluster 仅支持 database 0（当前配置为 {db}）");
                }
            } else if let Some(db) = url_path_database(url).filter(|db| *db != "0") {
                anyhow::bail!("Redis Cluster 仅支持 database 0（当前 URL 为 {db}）");
            }
            return Ok(config);
        }
        if let Some(db) = database {
            config.database = Some(db);
        }
        Ok(config)
    }

    /// 基于 fred 客户端的 Redis 存储。
    pub struct RedisStore {
        client: fred::clients::Client,
    }

    impl RedisStore {
        /// 连接 Redis。连接失败时返回错误，由调用方决定是否退出。
        pub async fn connect(url: &str, database: Option<u8>) -> anyhow::Result<Self> {
            let config = build_config(url, database)?;
            let client = Builder::from_config(config).build()?;
            client.init().await?;
            Ok(Self { client })
        }
    }

    #[async_trait]
    impl super::Store for RedisStore {
        async fn get(&self, key: &str) -> AppResult<Option<Vec<u8>>> {
            let value: Value = self.client.get(key).await.map_err(map_err)?;
            Ok(value.into_owned_bytes())
        }

        async fn set(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<()> {
            let _: Value = self
                .client
                .set(
                    key,
                    bytes_value(val),
                    Some(Expiration::PX(ttl_ms(ttl))),
                    None,
                    false,
                )
                .await
                .map_err(map_err)?;
            Ok(())
        }

        async fn del(&self, key: &str) -> AppResult<()> {
            let _: i64 = self.client.del(key).await.map_err(map_err)?;
            Ok(())
        }

        async fn set_nx(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<bool> {
            let result: Value = self
                .client
                .set(
                    key,
                    bytes_value(val),
                    Some(Expiration::PX(ttl_ms(ttl))),
                    Some(SetOptions::NX),
                    false,
                )
                .await
                .map_err(map_err)?;
            Ok(!result.is_null())
        }

        async fn renew_if_equal(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<bool> {
            let renewed: i64 = self
                .client
                .eval(
                    RENEW_SCRIPT,
                    key,
                    Value::Array(vec![bytes_value(val), Value::from(ttl_ms(ttl))]),
                )
                .await
                .map_err(map_err)?;
            Ok(renewed == 1)
        }

        async fn del_if_equal(&self, key: &str, val: &[u8]) -> AppResult<()> {
            let _: i64 = self
                .client
                .eval(DEL_IF_EQUAL_SCRIPT, key, bytes_value(val))
                .await
                .map_err(map_err)?;
            Ok(())
        }

        async fn del_by_prefix(&self, prefix: &str) -> AppResult<()> {
            let pattern = format!("{prefix}*");
            if self.client.is_clustered() {
                // 分片模式需要遍历所有节点，且跨节点键不能批量删除。
                let stream = self.client.scan_cluster(pattern, Some(100), None);
                let mut stream = std::pin::pin!(stream);
                while let Some(page) = stream.next().await {
                    for key in page_keys(&page.map_err(map_err)?) {
                        let _: i64 = self.client.del(key).await.map_err(map_err)?;
                    }
                }
            } else {
                let stream = self.client.scan(pattern, Some(100), None);
                let mut stream = std::pin::pin!(stream);
                while let Some(page) = stream.next().await {
                    let keys = page_keys(&page.map_err(map_err)?);
                    if keys.is_empty() {
                        continue;
                    }
                    let _: i64 = self.client.del(keys).await.map_err(map_err)?;
                }
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn url_path_database_parsing() {
            assert_eq!(url_path_database("redis://127.0.0.1:6379/3"), Some("3"));
            assert_eq!(url_path_database("redis://127.0.0.1:6379"), None);
            assert_eq!(url_path_database("redis://127.0.0.1:6379/"), None);
            assert_eq!(
                url_path_database("redis-cluster://127.0.0.1:7000/3?node=127.0.0.1:7001"),
                Some("3")
            );
        }

        #[test]
        fn standalone_url_path_database_is_used() {
            let config = build_config("redis://127.0.0.1:6379/3", None).unwrap();
            assert_eq!(config.database, Some(3));
        }

        #[test]
        fn explicit_database_used_without_url_path() {
            let config = build_config("redis://127.0.0.1:6379", Some(4)).unwrap();
            assert_eq!(config.database, Some(4));
        }

        #[test]
        fn explicit_database_overrides_url_path() {
            let config = build_config("redis://127.0.0.1:6379/3", Some(4)).unwrap();
            assert_eq!(config.database, Some(4));
        }

        #[test]
        fn sentinel_url_is_parsed() {
            let config = build_config(
                "redis-sentinel://127.0.0.1:26379/2?sentinelServiceName=mymaster&node=127.0.0.1:26380",
                None,
            )
            .unwrap();
            assert!(config.server.is_sentinel());
            assert_eq!(config.database, Some(2));
        }

        #[test]
        fn cluster_url_is_parsed() {
            let config =
                build_config("redis-cluster://127.0.0.1:7000?node=127.0.0.1:7001", None).unwrap();
            assert!(config.server.is_clustered());
        }

        #[test]
        fn cluster_rejects_nonzero_explicit_database() {
            let err = build_config(
                "redis-cluster://127.0.0.1:7000?node=127.0.0.1:7001",
                Some(3),
            )
            .unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains("database 0"), "{msg}");
            assert!(msg.contains('3'), "{msg}");
        }

        #[test]
        fn cluster_rejects_nonzero_url_database() {
            let err = build_config("redis-cluster://127.0.0.1:7000/3?node=127.0.0.1:7001", None)
                .unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains("database 0"), "{msg}");
        }

        /// 真实 Redis 的读写契约测试；未设置 `POTATO_TEST_REDIS_URL` 时跳过。
        #[tokio::test]
        async fn live_store_contract() {
            use crate::Store;

            let Ok(url) = std::env::var("POTATO_TEST_REDIS_URL") else {
                return;
            };
            let ttl = Duration::from_secs(30);
            let prefix = "potato-it:store:";
            let store = RedisStore::connect(&url, None).await.unwrap();
            store.del_by_prefix(prefix).await.unwrap();

            let key = format!("{prefix}key");
            let raw = [0xff_u8, 0x00, 0x80, b'\n'];
            assert_eq!(store.get(&key).await.unwrap(), None);
            store.set(&key, &raw, ttl).await.unwrap();
            assert_eq!(store.get(&key).await.unwrap(), Some(raw.to_vec()));

            assert!(store.renew_if_equal(&key, &raw, ttl).await.unwrap());
            assert!(!store.renew_if_equal(&key, b"other", ttl).await.unwrap());
            assert!(!store.set_nx(&key, b"other", ttl).await.unwrap());

            store.del_if_equal(&key, b"other").await.unwrap();
            assert_eq!(store.get(&key).await.unwrap(), Some(raw.to_vec()));
            store.del_if_equal(&key, &raw).await.unwrap();
            assert_eq!(store.get(&key).await.unwrap(), None);
            store.del_if_equal(&key, &raw).await.unwrap();

            assert!(store.set_nx(&key, b"owner", ttl).await.unwrap());
            store.set(&format!("{prefix}other"), b"v", ttl).await.unwrap();
            store.del_by_prefix(prefix).await.unwrap();
            assert_eq!(store.get(&key).await.unwrap(), None);
            assert_eq!(store.get(&format!("{prefix}other")).await.unwrap(), None);
        }
    }
}

#[cfg(feature = "redis")]
pub use redis_impl::{build_config, RedisStore};
