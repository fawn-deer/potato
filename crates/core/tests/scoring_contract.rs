//! `potato_core::scoring::score_objective` 判分测试（§2.2 / Spec §8.6）。
//! 按契约签名编写；core agent 实现 scoring 模块后即可运行。
//!
//! 题型字符串来自 Spec §5.2 DDL：`radio` / `judge` / `multiple` / `essay`。
//! 得分统一 x100：满分 10000 = 100.0 分。

use potato_core::scoring::score_objective;

fn s(v: &str) -> String {
    v.to_string()
}

// ---- 单选 / 判断 ----

#[test]
fn radio_exact_match_returns_full_score() {
    let got = score_objective("radio", &[s("A")], &[s("A")], 10000, "no_partial");
    assert_eq!(got.unwrap(), Some(10000));
}

#[test]
fn radio_wrong_option_returns_zero() {
    let got = score_objective("radio", &[s("A")], &[s("B")], 10000, "no_partial");
    assert_eq!(got.unwrap(), Some(0));
}

#[test]
fn radio_extra_selected_option_returns_zero() {
    // 选中项与正确答案完全一致才得分；多选一项即错。
    let got = score_objective("radio", &[s("A")], &[s("A"), s("B")], 10000, "no_partial");
    assert_eq!(got.unwrap(), Some(0));
}

#[test]
fn radio_empty_answer_returns_zero() {
    let got = score_objective("radio", &[s("A")], &[], 10000, "no_partial");
    assert_eq!(got.unwrap(), Some(0));
}

#[test]
fn judge_exact_match_returns_full_score() {
    let got = score_objective("judge", &[s("T")], &[s("T")], 5000, "no_partial");
    assert_eq!(got.unwrap(), Some(5000));
}

#[test]
fn judge_wrong_returns_zero() {
    let got = score_objective("judge", &[s("T")], &[s("F")], 5000, "no_partial");
    assert_eq!(got.unwrap(), Some(0));
}

// ---- 多选：no_partial ----

#[test]
fn multiple_no_partial_all_correct_returns_full() {
    let got = score_objective(
        "multiple",
        &[s("A"), s("C")],
        &[s("A"), s("C")],
        10000,
        "no_partial",
    );
    assert_eq!(got.unwrap(), Some(10000));
}

#[test]
fn multiple_no_partial_subset_returns_zero() {
    // 少选且无错选：no_partial → 0。
    let got = score_objective("multiple", &[s("A"), s("C")], &[s("A")], 10000, "no_partial");
    assert_eq!(got.unwrap(), Some(0));
}

#[test]
fn multiple_no_partial_wrong_option_returns_zero() {
    // 含错选 → 0。
    let got = score_objective(
        "multiple",
        &[s("A"), s("C")],
        &[s("A"), s("B")],
        10000,
        "no_partial",
    );
    assert_eq!(got.unwrap(), Some(0));
}

#[test]
fn multiple_no_partial_superset_returns_zero() {
    let got = score_objective(
        "multiple",
        &[s("A")],
        &[s("A"), s("B")],
        10000,
        "no_partial",
    );
    assert_eq!(got.unwrap(), Some(0));
}

// ---- 多选：partial ----

#[test]
fn multiple_partial_all_correct_returns_full() {
    let got = score_objective(
        "multiple",
        &[s("A"), s("C")],
        &[s("C"), s("A")], // 顺序无关
        10000,
        "partial",
    );
    assert_eq!(got.unwrap(), Some(10000));
}

#[test]
fn multiple_partial_subset_no_wrong_returns_half() {
    // 少选且无错选 → 半分。
    let got = score_objective("multiple", &[s("A"), s("C")], &[s("A")], 10000, "partial");
    assert_eq!(got.unwrap(), Some(5000));
}

#[test]
fn multiple_partial_two_of_three_returns_half() {
    let got = score_objective(
        "multiple",
        &[s("A"), s("B"), s("C")],
        &[s("B"), s("C")],
        9000,
        "partial",
    );
    assert_eq!(got.unwrap(), Some(4500));
}

#[test]
fn multiple_partial_wrong_option_returns_zero() {
    // 含错选 → 0，即便同时有正确选项。
    let got = score_objective(
        "multiple",
        &[s("A"), s("C")],
        &[s("A"), s("B")],
        10000,
        "partial",
    );
    assert_eq!(got.unwrap(), Some(0));
}

#[test]
fn multiple_partial_empty_answer_returns_zero() {
    let got = score_objective("multiple", &[s("A"), s("C")], &[], 10000, "partial");
    assert_eq!(got.unwrap(), Some(0));
}

// ---- 主观题 ----

#[test]
fn essay_returns_none_not_auto_scored() {
    // Spec §8.6：主观题不自动判分，score_x100 = NULL。
    let got = score_objective("essay", &[], &[s("我的论述")], 10000, "no_partial");
    assert_eq!(got.unwrap(), None);
}

#[test]
fn subjective_alias_returns_none() {
    // 兼容别名 subjective。
    let got = score_objective("subjective", &[], &[s("论述")], 10000, "partial");
    assert_eq!(got.unwrap(), None);
}

// ---- 边界与非法输入 ----

#[test]
fn zero_full_score_returns_zero_not_error() {
    let got = score_objective("radio", &[s("A")], &[s("A")], 0, "no_partial");
    assert_eq!(got.unwrap(), Some(0));
}

#[test]
fn unknown_multi_strategy_falls_back_to_no_partial() {
    // 契约只接受 no_partial / partial；实现将非法策略按 no_partial 处理。
    // 全对时两种策略都给满分，因此用「少选」场景锁定 fallback 行为。
    let got = score_objective("multiple", &[s("A"), s("C")], &[s("A")], 10000, "bogus");
    assert_eq!(got.unwrap(), Some(0), "非法策略应按 no_partial → 0 分");
}

#[test]
fn unknown_question_type_is_rejected() {
    let r = score_objective("unknown", &[s("A")], &[s("A")], 10000, "no_partial");
    assert!(r.is_err(), "非法题型应返回 Err（BadRequest）");
}

#[test]
fn odd_full_score_partial_halves_integer_division() {
    // x100 整数除法：奇数半分向下取整（契约不特别规定，锁定当前行为）。
    let got = score_objective("multiple", &[s("A"), s("B")], &[s("A")], 10001, "partial");
    assert_eq!(got.unwrap(), Some(5000));
}
