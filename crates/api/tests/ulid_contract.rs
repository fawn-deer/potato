//! 对外标识符的格式、唯一性与解析测试。

use ulid::Ulid;

#[test]
fn ulid_is_26_uppercase_crockford_chars() {
    let id = Ulid::generate().to_string();
    assert_eq!(id.len(), 26, "{}", id);
    assert!(id.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()), "{}", id);
    assert!(!id.contains('I') && !id.contains('L') && !id.contains('O') && !id.contains('U'));
}

#[test]
fn ulid_roundtrips_through_string() {
    let original = Ulid::generate();
    let s = original.to_string();
    let parsed = Ulid::from_string(&s).expect("合法 ULID 应能解析");
    assert_eq!(parsed, original);
    assert_eq!(parsed.to_string(), s);
}

#[test]
fn ulid_generation_is_unique_in_batch() {
    let ids: Vec<String> = (0..1000).map(|_| Ulid::generate().to_string()).collect();
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len());
}

#[test]
fn ulid_strings_sort_lexicographically_by_creation_time() {
    let t0 = 1_700_000_000_000u64;
    let a = Ulid::from_parts(t0, 0).to_string();
    let b = Ulid::from_parts(t0 + 1, 0).to_string();
    assert!(a < b, "{} < {}", a, b);
    assert_eq!(Ulid::from_string(&b).unwrap().timestamp_ms(), t0 + 1);
}

#[test]
fn numeric_id_is_not_a_valid_ulid() {
    for bad in ["1", "42", "1234567890123456789012345", ""] {
        assert!(Ulid::from_string(bad).is_err(), "{}", bad);
    }
}

#[test]
fn forged_26_char_non_crockford_is_rejected() {
    let forged = "ILOU0000000000000000000000";
    assert_eq!(forged.len(), 26);
    assert!(Ulid::from_string(forged).is_err());
}
