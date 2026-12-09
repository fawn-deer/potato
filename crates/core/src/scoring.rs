//! 客观题判分纯函数（Spec §8.6）。
//!
//! 分值统一为整数 ×100；单选 / 判断完全一致得满分，多选按策略判定，
//! 主观题（essay / subjective）不自动判分，返回 `Ok(None)`。

use crate::error::{AppError, AppResult};

/// 主观题（需人工阅卷）题型标识。
fn is_subjective_type(question_type: &str) -> bool {
    matches!(
        question_type.trim().to_ascii_lowercase().as_str(),
        "essay" | "subjective" | "text"
    )
}

/// 客观题型识别；返回 `None` 表示未知题型。
fn objective_kind(question_type: &str) -> Option<ObjectiveKind> {
    match question_type.trim().to_ascii_lowercase().as_str() {
        "radio" | "single" | "single_choice" | "judge" | "true_false" | "boolean" => {
            Some(ObjectiveKind::Exact)
        }
        "multiple" | "multi" | "checkbox" | "multiple_choice" => Some(ObjectiveKind::Multiple),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObjectiveKind {
    /// 单选 / 判断：选中项与正确答案完全一致才满分。
    Exact,
    /// 多选：全对满分；少选无错选按策略；含错选 0 分。
    Multiple,
}

/// 规范化为排序后的值序列，用于「集合一致」比较（忽略选项书写顺序）。
fn normalized(values: &[String]) -> Vec<String> {
    let mut v = values.to_vec();
    v.sort();
    v
}

fn same_set(a: &[String], b: &[String]) -> bool {
    normalized(a) == normalized(b)
}

/// answer 非空、是 correct 的真子集，且不含任何错选项。
fn is_missing_only(answer: &[String], correct: &[String]) -> bool {
    !answer.is_empty() && answer.len() < correct.len() && answer.iter().all(|x| correct.contains(x))
}

/// 判分纯函数；`score_x100` 传入题目满分；`multi_strategy` 为 `no_partial` / `partial`。
///
/// 返回 `Some(得分)` 表示客观题自动判分结果；`None` 表示主观题不自动判分。
pub fn score_objective(
    question_type: &str,
    correct: &[String],
    answer: &[String],
    full_score_x100: i64,
    multi_strategy: &str,
) -> AppResult<Option<i64>> {
    if is_subjective_type(question_type) {
        return Ok(None);
    }

    let kind = objective_kind(question_type)
        .ok_or_else(|| AppError::BadRequest(format!("未知题型: {}", question_type)))?;

    let score = match kind {
        ObjectiveKind::Exact => {
            if same_set(correct, answer) {
                full_score_x100
            } else {
                0
            }
        }
        ObjectiveKind::Multiple => {
            // 全对（忽略顺序）→ 满分。
            if same_set(correct, answer) {
                full_score_x100
            // 含错选：答案中出现任何不在正确答案里的项 → 0 分。
            } else if answer.iter().any(|x| !correct.contains(x)) {
                0
            // 少选且无错选：partial 得半分（整数除法，×100 精度），no_partial 得 0。
            } else if is_missing_only(answer, correct) {
                if multi_strategy.trim().eq_ignore_ascii_case("partial") {
                    full_score_x100 / 2
                } else {
                    0
                }
            } else {
                // 空答案、重复作答等异常组合一律 0 分。
                0
            }
        }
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
        // Spec §14 判分：单选完全一致满分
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
        // Spec §14 判分：判断完全一致满分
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
        // Spec §14 判分：no_partial 策略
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
        // 少选无错选 → 0
        assert_eq!(
            score_objective("multiple", &s(&["A", "C"]), &s(&["A"]), 3000, "no_partial").unwrap(),
            Some(0)
        );
        // 含错选 → 0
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
        // Spec §14 判分：partial 策略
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
        // Spec §14 判分：主观题返回 None
        assert_eq!(
            score_objective("essay", &[], &s(&["我的答案"]), 1000, "no_partial").unwrap(),
            None
        );
    }

    #[test]
    fn unknown_type_and_empty_answer_bad_paths() {
        // Spec §14 坏路径：未知题型应报错；空选不得分
        assert!(score_objective("unknown", &s(&["A"]), &s(&["A"]), 1000, "no_partial").is_err());
        assert_eq!(
            score_objective("multiple", &s(&["A", "C"]), &[], 3000, "partial").unwrap(),
            Some(0)
        );
    }
}
