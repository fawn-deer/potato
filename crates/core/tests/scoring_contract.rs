//! 客观题判分纯函数测试。分值单位为 ×100 整数。

use potato_core::scoring::score_objective;

fn s(v: &str) -> String {
    v.to_string()
}

#[test]
fn single_choice_exact_match_full_score() {
    assert_eq!(
        score_objective("radio", &[s("A")], &[s("A")], 10000, "no_partial").unwrap(),
        Some(10000)
    );
}

#[test]
fn single_choice_wrong_option_zero() {
    assert_eq!(
        score_objective("radio", &[s("A")], &[s("B")], 10000, "no_partial").unwrap(),
        Some(0)
    );
}

#[test]
fn single_choice_extra_selected_option_zero() {
    assert_eq!(
        score_objective("radio", &[s("A")], &[s("A"), s("B")], 10000, "no_partial").unwrap(),
        Some(0)
    );
}

#[test]
fn single_choice_empty_answer_zero() {
    assert_eq!(
        score_objective("radio", &[s("A")], &[], 10000, "no_partial").unwrap(),
        Some(0)
    );
}

#[test]
fn judge_exact_match_full_score() {
    assert_eq!(
        score_objective("judge", &[s("T")], &[s("T")], 5000, "no_partial").unwrap(),
        Some(5000)
    );
}

#[test]
fn judge_wrong_zero() {
    assert_eq!(
        score_objective("judge", &[s("T")], &[s("F")], 5000, "no_partial").unwrap(),
        Some(0)
    );
}

#[test]
fn multi_select_no_partial_all_correct_full_score() {
    assert_eq!(
        score_objective(
            "multiple",
            &[s("A"), s("C")],
            &[s("A"), s("C")],
            10000,
            "no_partial"
        )
        .unwrap(),
        Some(10000)
    );
}

#[test]
fn multi_select_no_partial_subset_zero() {
    assert_eq!(
        score_objective("multiple", &[s("A"), s("C")], &[s("A")], 10000, "no_partial").unwrap(),
        Some(0)
    );
}

#[test]
fn multi_select_no_partial_wrong_option_zero() {
    assert_eq!(
        score_objective(
            "multiple",
            &[s("A"), s("C")],
            &[s("A"), s("B")],
            10000,
            "no_partial"
        )
        .unwrap(),
        Some(0)
    );
}

#[test]
fn multi_select_no_partial_superset_zero() {
    assert_eq!(
        score_objective("multiple", &[s("A")], &[s("A"), s("B")], 10000, "no_partial").unwrap(),
        Some(0)
    );
}

#[test]
fn multi_select_partial_all_correct_full_score_ignores_order() {
    assert_eq!(
        score_objective(
            "multiple",
            &[s("A"), s("C")],
            &[s("C"), s("A")],
            10000,
            "partial"
        )
        .unwrap(),
        Some(10000)
    );
}

#[test]
fn multi_select_partial_subset_half_score() {
    assert_eq!(
        score_objective("multiple", &[s("A"), s("C")], &[s("A")], 10000, "partial").unwrap(),
        Some(5000)
    );
}

#[test]
fn multi_select_partial_two_of_three_half_score() {
    assert_eq!(
        score_objective(
            "multiple",
            &[s("A"), s("B"), s("C")],
            &[s("B"), s("C")],
            9000,
            "partial"
        )
        .unwrap(),
        Some(4500)
    );
}

#[test]
fn multi_select_partial_wrong_option_zero() {
    assert_eq!(
        score_objective(
            "multiple",
            &[s("A"), s("C")],
            &[s("A"), s("B")],
            10000,
            "partial"
        )
        .unwrap(),
        Some(0)
    );
}

#[test]
fn multi_select_partial_empty_answer_zero() {
    assert_eq!(
        score_objective("multiple", &[s("A"), s("C")], &[], 10000, "partial").unwrap(),
        Some(0)
    );
}

#[test]
fn essay_is_not_auto_scored() {
    assert_eq!(
        score_objective("essay", &[], &[s("我的论述")], 10000, "no_partial").unwrap(),
        None
    );
}

#[test]
fn subjective_alias_is_not_auto_scored() {
    assert_eq!(
        score_objective("subjective", &[], &[s("论述")], 10000, "partial").unwrap(),
        None
    );
}

#[test]
fn zero_full_score_returns_zero() {
    assert_eq!(
        score_objective("radio", &[s("A")], &[s("A")], 0, "no_partial").unwrap(),
        Some(0)
    );
}

#[test]
fn unknown_multi_strategy_falls_back_to_no_partial() {
    assert_eq!(
        score_objective("multiple", &[s("A"), s("C")], &[s("A")], 10000, "bogus").unwrap(),
        Some(0)
    );
}

#[test]
fn unknown_question_type_returns_error() {
    assert!(score_objective("unknown", &[s("A")], &[s("A")], 10000, "no_partial").is_err());
}

#[test]
fn odd_full_score_half_floors_to_integer() {
    assert_eq!(
        score_objective("multiple", &[s("A"), s("B")], &[s("A")], 10001, "partial").unwrap(),
        Some(5000)
    );
}
