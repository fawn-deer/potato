//! 会话 / 锁 / 缓存存储抽象与实现（Spec §7）。
//!
//! - [`Store`] 是共享契约 §2.6 规定的固定接口，签名不可更改。
//! - [`MemoryStore`] 是进程内实现，支持惰性 TTL 过期清理与所有条件操作。
//!   它是单元结构体：所有实例共享同一底层 `HashMap`（由全局 `OnceLock` 持有），
//!   因此 `MemoryStore::new()` 与 `MemoryStore` 字面量等价，便于 axum state 与测试使用。
//! - `RedisStore`（`redis` feature）目前是占位骨架：接口完整，但未连接 Redis，
//!   所有方法返回 [`AppError::Internal`]("not configured")。

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use potato_core::error::AppResult;
#[cfg(feature = "redis")]
use potato_core::error::AppError;
use tokio::sync::RwLock;

/// Spec §7 键规范：管理端会话 8h。
pub const ADMIN_SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);
/// Spec §7 键规范：判分队列去重 10min。
pub const SCORE_PENDING_TTL: Duration = Duration::from_secs(10 * 60);
/// Spec §10 键规范：任务锁 TTL 60s，执行中续期。
pub const JOB_LOCK_TTL: Duration = Duration::from_secs(60);

pub const SESS_ADMIN_PREFIX: &str = "sess:admin:";
pub const SESS_CAND_PREFIX: &str = "sess:cand:";
pub const SESS_CUR_PREFIX: &str = "sess:cur:";
pub const SCORE_PENDING_PREFIX: &str = "cache:score_pending:";
pub const JOB_LOCK_PREFIX: &str = "job:lock:";

pub fn sess_admin_key(sid: &str) -> String {
    format!("{SESS_ADMIN_PREFIX}{sid}")
}

pub fn sess_cand_key(sid: &str) -> String {
    format!("{SESS_CAND_PREFIX}{sid}")
}

pub fn sess_cur_key(candidate_id: i64) -> String {
    format!("{SESS_CUR_PREFIX}{candidate_id}")
}

pub fn score_pending_key(sheet_id: i64) -> String {
    format!("{SCORE_PENDING_PREFIX}{sheet_id}")
}

pub fn job_lock_key(name: &str) -> String {
    format!("{JOB_LOCK_PREFIX}{name}")
}

/// 共享契约 §2.6。所有方法必须返回 `AppResult`，不得引入第二套错误类型。
#[async_trait]
pub trait Store: Send + Sync {
    async fn get(&self, key: &str) -> AppResult<Option<Vec<u8>>>;
    async fn set(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<()>;
    async fn del(&self, key: &str) -> AppResult<()>;
    /// 仅当 key 不存在（或已过期）时写入，返回是否写入成功。用于租约锁抢占。
    async fn set_nx(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<bool>;
    /// 仅当 key 存在、未过期且值完全相等时续期，返回是否续期成功。
    /// 租约续期依赖该语义：锁持有者身份改变后旧持有者无法续期。
    async fn renew_if_equal(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<bool>;
    /// 仅当值相等时删除；不存在或值不等均视为成功（幂等）。
    async fn del_if_equal(&self, key: &str, val: &[u8]) -> AppResult<()>;
    async fn del_by_prefix(&self, prefix: &str) -> AppResult<()>;
}

/// 便于在 axum state / 后台任务中共享的存储句柄。
pub type DynStore = Arc<dyn Store>;

type Entry = (Vec<u8>, Instant, Duration); // value, expires_at, ttl

static GLOBAL_MAP: OnceLock<RwLock<HashMap<String, Entry>>> = OnceLock::new();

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

/// 进程内存储（单元结构体，所有实例共享底层状态）。
/// 所有操作在写锁下完成，保证 `set_nx` / `renew_if_equal` 的原子性。
/// 过期条目在访问时惰性清理（`get` 会顺带清理所有已过期条目）。
pub struct MemoryStore;

impl Default for MemoryStore {
    fn default() -> Self {
        Self
    }
}

impl MemoryStore {
    pub fn new() -> Self {
        Self
    }

    /// 当前未过期条目数（用于测试 / 诊断，包含其它实例写入的条目）。
    pub async fn len(&self) -> usize {
        let mut map = global_map().write().await;
        purge(&mut map);
        map.len()
    }

    pub async fn is_empty(&self) -> bool {
        self.len().await == 0
    }

    /// 清空全部条目（仅供测试隔离使用）。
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

/// Redis 占位实现（需要 `--features redis`）。接口完整以便上层编译，
/// 但尚未配置连接；接入时按 `fred` 的 SET NX PX / GETDEL 语义替换即可。
#[cfg(feature = "redis")]
pub struct RedisStore;

#[cfg(feature = "redis")]
impl Default for RedisStore {
    fn default() -> Self {
        Self
    }
}

#[cfg(feature = "redis")]
#[async_trait]
impl Store for RedisStore {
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::sleep;

    // 每个测试用唯一前缀，避免与并行测试 / 集成测试互相干扰。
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
        assert_eq!(wins, 1, "exactly one contender must win");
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

        // 值不等：不续期，原 TTL 仍然到期。
        assert!(!store
            .renew_if_equal(&key, b"other", Duration::from_secs(60))
            .await
            .unwrap());
        // 缺失的 key：不续期。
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
        assert_eq!(
            store.get(&key).await.unwrap(),
            Some(b"owner".to_vec()),
            "renewed lease must outlive original TTL"
        );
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
        // 幂等：删除不存在的 key 不报错。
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
