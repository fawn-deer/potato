//! 会话、锁与缓存的存储抽象以及进程内实现。

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use potato_core::error::AppResult;
use tokio::sync::RwLock;

/// 管理端会话的有效期，8 小时。
pub const ADMIN_SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);
/// 判分任务去重标记的有效期，10 分钟。
pub const SCORE_PENDING_TTL: Duration = Duration::from_secs(10 * 60);
/// 后台任务租约锁的有效期，60 秒。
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
mod redis_stub {
    use async_trait::async_trait;
    use potato_core::error::{AppError, AppResult};
    use std::time::Duration;

    /// 未连接Redis的占位存储。接口可供上层编译与集成。
    pub struct RedisStore;

    impl Default for RedisStore {
        fn default() -> Self {
            Self
        }
    }

    #[async_trait]
    impl super::Store for RedisStore {
        async fn get(&self, _key: &str) -> AppResult<Option<Vec<u8>>> {
            Err(AppError::Internal("not configured".into()))
        }
        async fn set(&self, _key: &str, _val: &[u8], _ttl: Duration) -> AppResult<()> {
            Err(AppError::Internal("not configured".into()))
        }
        async fn del(&self, _key: &str) -> AppResult<()> {
            Err(AppError::Internal("not configured".into()))
        }
        async fn set_nx(&self, _key: &str, _val: &[u8], _ttl: Duration) -> AppResult<bool> {
            Err(AppError::Internal("not configured".into()))
        }
        async fn renew_if_equal(&self, _key: &str, _val: &[u8], _ttl: Duration) -> AppResult<bool> {
            Err(AppError::Internal("not configured".into()))
        }
        async fn del_if_equal(&self, _key: &str, _val: &[u8]) -> AppResult<()> {
            Err(AppError::Internal("not configured".into()))
        }
        async fn del_by_prefix(&self, _prefix: &str) -> AppResult<()> {
            Err(AppError::Internal("not configured".into()))
        }
    }
}

#[cfg(feature = "redis")]
pub use redis_stub::RedisStore;
