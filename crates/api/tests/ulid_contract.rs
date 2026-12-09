//! ULID 对外 ID 契约测试（§0 / Spec §5.1 / 坏路径 8）。
//! 所有考生可见链接与响应中的 public_id 必须是 26 位 ULID；
//! 自增 id 或伪造 ULID 访问考生端接口应失败（接口层由 api agent 实现，
//! 本文件先锁定 ULID 生成与解析的底层不变量）。
//!
//! ulid 是 `potato-api` 的常规依赖，因此测试放在 api crate。

use chrono::DateTime;
use ulid::Ulid;

#[test]
fn ulid_is_26_uppercase_crockford_chars() {
    let id = Ulid::new().to_string();
    assert_eq!(id.len(), 26, "ULID 必须为 26 位：{}", id);
    assert!(id.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()), "{}", id);
    // Crockford base32 排除 I / L / O / U
    assert!(!id.contains('I') && !id.contains('L') && !id.contains('O') && !id.contains('U'));
}

#[test]
fn ulid_roundtrips_through_string() {
    let original = Ulid::new();
    let s = original.to_string();
    let parsed = Ulid::from_string(&s).expect("合法 ULID 应能解析");
    assert_eq!(parsed, original);
    assert_eq!(parsed.to_string(), s);
}

#[test]
fn ulid_generation_is_unique_in_batch() {
    let ids: Vec<String> = (0..1000).map(|_| Ulid::new().to_string()).collect();
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "批量生成不应出现重复 ULID");
}

#[test]
fn ulid_strings_sort_lexicographically_by_creation_time() {
    // 用不同毫秒的显式时间戳，确保字典序即时间序（避免同毫秒随机部分的干扰）。
    let t0 = DateTime::from_timestamp(1_700_000_000, 0).unwrap().timestamp_millis() as u64;
    let a = Ulid::from_timestamp(t0, 0).to_string();
    let b = Ulid::from_timestamp(t0 + 1, 0).to_string();
    assert!(a < b, "ULID 字典序应随时间递增：{} < {}", a, b);
    // 回读时间戳应与写入一致。
    assert_eq!(Ulid::from_string(&b).unwrap().timestamp_ms(), t0 + 1);
}

#[test]
fn numeric_id_is_not_a_valid_ulid() {
    // 坏路径 8：自增 id（如 "1"、"42"）不是合法 ULID。
    for bad in ["1", "42", "1234567890123456789012345", ""] {
        assert!(
            Ulid::from_string(bad).is_err(),
            "自增/伪造短 id 不应被解析为 ULID：{}",
            bad
        );
    }
}

#[test]
fn forged_26_char_non_crockford_is_rejected() {
    // 26 位但含非法字符同样应被拒绝。
    let forged = "ILOU0000000000000000000000";
    assert_eq!(forged.len(), 26);
    assert!(Ulid::from_string(forged).is_err(), "含 I/L/O/U 的字符串不是合法 ULID");
}
