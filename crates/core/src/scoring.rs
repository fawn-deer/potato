//! 客观题判分纯函数。
//!
//! 分值统一为整数百分之一分。单选与判断要求选中项与正确答案完全一致，
//! 多选按判分策略处理，主观题不自动判分。

use crate::error::{AppError, AppResult};
use crate::sampling::MultiScoreStrategy;

fn objective_kind(qtype: &str) -> Option<ObjectiveKind> {
    match qtype.trim().to_ascii_lowercase().as_str() {
        "radio" | "single" | "single_choice" | "judge" | "true_false" | "boolean" => {
            Some(ObjectiveKind::Exact)
        }
        "multiple" | "multi" | "checkbox" | "multiple_choice" => Some(ObjectiveKind::Multiple),
        "essay" | "subjective" | "text" => Some(ObjectiveKind::Subjective),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObjectiveKind {
    /// 单选或判断，选中项与正确答案完全一致才得满分。
    Exact,
    /// 多选，按策略处理少选与错选。
    Multiple,
    /// 主观题，不自动判分。
    Subjective,
}

/// 将选中项排序后比较，忽略书写顺序。
fn normalized(values: &[String]) -> Vec<String> {
    let mut v = values.to_vec();
    v.sort();
    v
}

fn same_set(a: &[String], b: &[String]) -> bool {
    normalized(a) == normalized(b)
}

/// 作答为正确答案的非空真子集，且不含错误选项。
fn is_missing_only(answer: &[String], correct: &[String]) -> bool {
    !answer.is_empty() && answer.len() < correct.len() && answer.iter().all(|x| correct.contains(x))
}

/// 计算一道题的得分。`full_score_x100` 是题目满分，`multi_strategy` 为多选判分策略字符串。
/// `Some(得分)` 表示客观题判分结果，`None` 表示主观题不自动判分。
pub fn score_objective(
    question_type: &str,
    correct: &[String],
    answer: &[String],
    full_score_x100: i64,
    multi_strategy: &str,
) -> AppResult<Option<i64>> {
    let kind = objective_kind(question_type)
        .ok_or_else(|| AppError::BadRequest(format!("未知题型: {}", question_type)))?;
    if kind == ObjectiveKind::Subjective {
        return Ok(None);
    }

    let strategy = MultiScoreStrategy::from(multi_strategy);
    let score = match kind {
        ObjectiveKind::Exact => {
            if same_set(correct, answer) {
                full_score_x100
            } else {
                0
            }
        }
        ObjectiveKind::Multiple => {
            if same_set(correct, answer) {
                full_score_x100
            } else if answer.iter().any(|x| !correct.contains(x)) {
                0
            } else if is_missing_only(answer, correct) {
                if strategy == MultiScoreStrategy::Partial {
                    full_score_x100 / 2
                } else {
                    0
                }
            } else {
                0
            }
        }
        ObjectiveKind::Subjective => unreachable!("主观题已在上方返回"),
    };

    Ok(Some(score))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn radio_exact_match_full_or_zero() {
        assert_eq!(
            score_objective("radio", &s(&["A"]), &s(&["A"]), 2000, "no_partial").unwrap(),
            Some(2000)
        );
        assert_eq!(
            score_objective("radio", &s(&["A"]), &s(&["B"]), 2000, "no_partial").unwrap(),
            Some(0)
        );
    }

    #[test]
    fn judge_exact_match_full_or_zero() {
        assert_eq!(
            score_objective("judge", &s(&["T"]), &s(&["T"]), 1000, "no_partial").unwrap(),
            Some(1000)
        );
        assert_eq!(
            score_objective("judge", &s(&["T"]), &s(&["F"]), 1000, "no_partial").unwrap(),
            Some(0)
        );
    }

    #[test]
    fn multiple_no_partial_all_correct_or_zero() {
        assert_eq!(
            score_objective(
                "multiple",
                &s(&["A", "C"]),
                &s(&["C", "A"]),
                3000,
                "no_partial"
            )
            .unwrap(),
            Some(3000),
            "全对忽略顺序满分"
        );
        assert_eq!(
            score_objective("multiple", &s(&["A", "C"]), &s(&["A"]), 3000, "no_partial").unwrap(),
            Some(0)
        );
        assert_eq!(
            score_objective(
                "multiple",
                &s(&["A", "C"]),
                &s(&["A", "B"]),
                3000,
                "no_partial"
            )
            .unwrap(),
            Some(0)
        );
    }

    #[test]
    fn multiple_partial_half_for_missing_only() {
        assert_eq!(
            score_objective("multiple", &s(&["A", "C"]), &s(&["A"]), 3000, "partial").unwrap(),
            Some(1500),
            "少选无错选得半分"
        );
        assert_eq!(
            score_objective("multiple", &s(&["A", "C"]), &s(&["B"]), 3000, "partial").unwrap(),
            Some(0),
            "错选 0 分"
        );
        assert_eq!(
            score_objective(
                "multiple",
                &s(&["A", "C"]),
                &s(&["A", "C"]),
                3000,
                "partial"
            )
            .unwrap(),
            Some(3000),
            "全对满分"
        );
    }

    #[test]
    fn subjective_not_auto_scored() {
        assert_eq!(
            score_objective("essay", &[], &s(&["我的答案"]), 1000, "no_partial").unwrap(),
            None
        );
    }

    #[test]
    fn unknown_type_and_empty_answer_are_rejected_or_zero() {
        assert!(score_objective("unknown", &s(&["A"]), &s(&["A"]), 1000, "no_partial").is_err());
        assert_eq!(
            score_objective("multiple", &s(&["A", "C"]), &[], 3000, "partial").unwrap(),
            Some(0)
        );
    }
}
