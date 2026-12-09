//! `potato_store::MemoryStore` trait 行为测试（§2.6 / Spec §7）。
//! 按契约签名编写；infra agent 实现 MemoryStore 后即可运行。
//! 覆盖会话存储、租约锁（set_nx / renew_if_equal / del_if_equal）与前缀清理语义。
//! 注意：MemoryStore 为单元结构体，通常内部用全局共享状态；为避免并行测试互相干扰，
//! 每个用例使用唯一 key 前缀。

use potato_store::MemoryStore;
use potato_store::Store;
use std::time::Duration;

fn store() -> MemoryStore {
    MemoryStore
}

const TTL: Duration = Duration::from_secs(60);

#[tokio::test]
async fn get_missing_key_returns_none() {
    let s = store();
    assert!(s.get("t01:missing").await.unwrap().is_none());
}

#[tokio::test]
async fn set_then_get_returns_value() {
    let s = store();
    s.set("t02:k1", b"v1", TTL).await.unwrap();
    assert_eq!(s.get("t02:k1").await.unwrap(), Some(b"v1".to_vec()));
}

#[tokio::test]
async fn set_overwrites_existing_value() {
    let s = store();
    s.set("t03:k", b"old", TTL).await.unwrap();
    s.set("t03:k", b"new", TTL).await.unwrap();
    assert_eq!(s.get("t03:k").await.unwrap(), Some(b"new".to_vec()));
}

#[tokio::test]
async fn del_removes_key() {
    let s = store();
    s.set("t04:k", b"v", TTL).await.unwrap();
    s.del("t04:k").await.unwrap();
    assert!(s.get("t04:k").await.unwrap().is_none());
}

#[tokio::test]
async fn del_missing_key_is_noop() {
    let s = store();
    s.del("t05:never-existed").await.unwrap();
}

#[tokio::test]
async fn set_nx_succeeds_only_once() {
    // 租约锁：只有一个竞争者能拿到锁。
    let s = store();
    assert!(s.set_nx("t06:lock", b"owner-1", TTL).await.unwrap());
    assert!(!s.set_nx("t06:lock", b"owner-2", TTL).await.unwrap());
    assert_eq!(s.get("t06:lock").await.unwrap(), Some(b"owner-1".to_vec()));
}

#[tokio::test]
async fn set_nx_can_acquire_after_del() {
    let s = store();
    assert!(s.set_nx("t07:lock", b"owner-1", TTL).await.unwrap());
    s.del("t07:lock").await.unwrap();
    assert!(s.set_nx("t07:lock", b"owner-2", TTL).await.unwrap());
}

#[tokio::test]
async fn renew_if_equal_renews_matching_value_only() {
    let s = store();
    s.set_nx("t08:lock", b"owner-1", TTL).await.unwrap();
    assert!(s.renew_if_equal("t08:lock", b"owner-1", TTL).await.unwrap());
    assert!(!s.renew_if_equal("t08:lock", b"owner-2", TTL).await.unwrap());
}

#[tokio::test]
async fn renew_if_equal_on_missing_key_returns_false() {
    let s = store();
    assert!(!s.renew_if_equal("t09:missing", b"owner", TTL).await.unwrap());
}

#[tokio::test]
async fn del_if_equal_deletes_only_matching_value() {
    let s = store();
    s.set_nx("t10:lock", b"owner-1", TTL).await.unwrap();
    s.del_if_equal("t10:lock", b"owner-2").await.unwrap();
    assert_eq!(s.get("t10:lock").await.unwrap(), Some(b"owner-1".to_vec()));
    s.del_if_equal("t10:lock", b"owner-1").await.unwrap();
    assert!(s.get("t10:lock").await.unwrap().is_none());
}

#[tokio::test]
async fn del_if_equal_on_missing_key_is_noop() {
    let s = store();
    s.del_if_equal("t11:missing", b"owner").await.unwrap();
}

#[tokio::test]
async fn del_by_prefix_removes_only_matching_keys() {
    let s = store();
    s.set("t12:sess:u1", b"1", TTL).await.unwrap();
    s.set("t12:sess:u2", b"2", TTL).await.unwrap();
    s.set("t12:lock:e1", b"3", TTL).await.unwrap();
    s.del_by_prefix("t12:sess:").await.unwrap();
    assert!(s.get("t12:sess:u1").await.unwrap().is_none());
    assert!(s.get("t12:sess:u2").await.unwrap().is_none());
    assert_eq!(s.get("t12:lock:e1").await.unwrap(), Some(b"3".to_vec()));
}

#[tokio::test]
async fn ttl_expiry_makes_key_unavailable() {
    // 短 TTL 验证过期语义；若 MemoryStore 未实现惰性过期，此测试会失败。
    let s = store();
    s.set("t13:short", b"v", Duration::from_millis(80)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(s.get("t13:short").await.unwrap().is_none(), "过期 key 应不可读");
}

#[tokio::test]
async fn concurrent_set_nx_has_exactly_one_winner() {
    // 单账号单设备 / 租约锁并发语义。
    let mut handles = Vec::new();
    for i in 0..8 {
        let s = store();
        handles.push(tokio::spawn(async move {
            s.set_nx("t14:race-lock", format!("owner-{}", i).as_bytes(), TTL)
                .await
                .unwrap()
        }));
    }
    let mut winners = 0;
    for h in handles {
        if h.await.unwrap() {
            winners += 1;
        }
    }
    assert_eq!(winners, 1, "并发抢锁应只有一个赢家");
}
