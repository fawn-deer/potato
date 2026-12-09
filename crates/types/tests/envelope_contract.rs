//! `potato-types` 响应信封契约测试（§2.7）。
//! 不依赖任何实现 agent，当前即可运行。

use potato_types::{err, ApiEnvelope, Page};
use serde_json::json;

#[test]
fn api_envelope_ok_serializes_code_message_data() {
    let env = ApiEnvelope::ok(42);
    assert_eq!(env.code, 0);
    assert_eq!(env.message, "ok");
    assert_eq!(env.data, Some(42));
    assert_eq!(
        serde_json::to_value(&env).unwrap(),
        json!({ "code": 0, "message": "ok", "data": 42 })
    );
}

#[test]
fn api_envelope_ok_free_function_is_missing_contract_deviation() {
    // 契约 §2.7 声明 `pub fn ok<T>(data: T) -> ApiEnvelope<T>` 自由函数，
    // 当前 controller 实现仅提供关联函数 `ApiEnvelope::ok`。此处用关联函数锁定等价语义，
    // 并在报告中记录契约偏差（测试 agent 不修改 src/）。
    let env = ApiEnvelope::ok(json!({ "submitted": true }));
    assert_eq!(env.code, 0);
    assert_eq!(env.message, "ok");
    assert_eq!(
        serde_json::to_value(&env).unwrap(),
        json!({ "code": 0, "message": "ok", "data": { "submitted": true } })
    );
}

#[test]
fn api_envelope_ok_uses_associated_function_as_alternative() {
    let env = ApiEnvelope::ok("hello");
    assert_eq!(env.data, Some("hello"));
    assert_eq!(env.code, 0);
    assert_eq!(env.message, "ok");
}

#[test]
fn api_envelope_ok_empty_has_null_data() {
    let env = ApiEnvelope::<()>::ok_empty();
    assert_eq!(env.code, 0);
    assert_eq!(
        serde_json::to_value(&env).unwrap(),
        json!({ "code": 0, "message": "ok", "data": null })
    );
}

#[test]
fn err_envelope_has_null_data_and_nonzero_code() {
    let env = err(40001, "参数错误");
    assert_eq!(env.code, 40001);
    assert_eq!(env.message, "参数错误");
    assert_eq!(env.data, None);
    assert_eq!(
        serde_json::to_value(&env).unwrap(),
        json!({ "code": 40001, "message": "参数错误", "data": null })
    );
}

#[test]
fn err_envelope_covers_all_spec_error_codes() {
    // Spec §6.4
    for code in [40001, 40101, 40102, 40301, 40401, 40901, 40902, 42201, 42202, 50001] {
        let env = err(code, "x");
        assert_eq!(env.code, code);
        assert_eq!(serde_json::to_value(&env).unwrap()["code"], json!(code));
    }
}

#[test]
fn page_serializes_items_total_page_page_size() {
    let page = Page::new(vec![1u64, 2, 3], 9, 1, 3);
    assert_eq!(page.items, vec![1, 2, 3]);
    assert_eq!(page.total, 9);
    assert_eq!(page.page, 1);
    assert_eq!(page.page_size, 3);
    assert_eq!(
        serde_json::to_value(&page).unwrap(),
        json!({ "items": [1, 2, 3], "total": 9, "page": 1, "page_size": 3 })
    );
}

#[test]
fn page_empty_still_reports_zero_total() {
    let page = Page::<u64>::new(vec![], 0, 1, 10);
    assert_eq!(
        serde_json::to_value(&page).unwrap(),
        json!({ "items": [], "total": 0, "page": 1, "page_size": 10 })
    );
}

#[test]
fn page_total_pages_ceil_divides_and_never_below_one() {
    // Spec §6.3：页码越界钳制到最后一页；空列表仍视为第 1 页。
    assert_eq!(Page::<u64>::new(vec![], 0, 1, 10).total_pages(), 1);
    assert_eq!(Page::<u64>::new(vec![], 0, 3, 10).total_pages(), 1);
    assert_eq!(Page::<u64>::new(vec![], 10, 1, 10).total_pages(), 1);
    assert_eq!(Page::<u64>::new(vec![], 11, 1, 10).total_pages(), 2);
    assert_eq!(Page::<u64>::new(vec![], 21, 1, 10).total_pages(), 3);
    assert_eq!(Page::<u64>::new(vec![], 100, 1, 0).total_pages(), 1);
}
