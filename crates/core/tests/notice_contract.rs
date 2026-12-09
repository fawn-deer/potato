//! 须知条目生成测试。分数入参单位为 ×100 整数。

use potato_core::notice::NoticeInput;
use potato_core::sampling::{PaperStat, QuestionType};
use std::collections::HashMap;

fn stat(counts: &[(QuestionType, i64)], total_score_x100: i64, total_count: i64) -> PaperStat {
    PaperStat {
        counts: counts.iter().copied().collect::<HashMap<_, _>>(),
        total_score_x100,
        total_count,
    }
}

fn input<'a>(
    duration: i64,
    pass: i64,
    s: &'a PaperStat,
    multi: &'a str,
    allow_query: bool,
    extra: &'a str,
) -> NoticeInput<'a> {
    NoticeInput {
        duration_minutes: duration,
        pass_score_x100: pass,
        stat: s,
        multi_score_strategy: multi,
        allow_query,
        extra_notice: extra,
    }
}

fn build_notice_items_for(
    duration: i64,
    pass: i64,
    s: &PaperStat,
    multi: &str,
    allow_query: bool,
    extra: &str,
) -> Vec<String> {
    potato_core::notice::build_notice_items(&input(duration, pass, s, multi, allow_query, extra))
}

#[test]
fn notice_contains_duration_pass_score_and_total() {
    let s = stat(&[(QuestionType::Radio, 5)], 10000, 5);
    let items = build_notice_items_for(120, 6000, &s, "no_partial", true, "");
    let text = items.join("\n");
    assert!(text.contains("120"), "{}", text);
    assert!(text.contains("100.0"), "{}", text);
    assert!(text.contains("60.0"), "{}", text);
    assert!(text.contains("共 5 题"), "{}", text);
}

#[test]
fn notice_question_type_breakdown_lists_only_nonzero() {
    let s = stat(&[(QuestionType::Radio, 2), (QuestionType::Multiple, 1), (QuestionType::Judge, 0), (QuestionType::Essay, 0)], 3000, 3);
    let items = build_notice_items_for(90, 1800, &s, "no_partial", true, "");
    assert!(items.iter().any(|l| l.contains("单选") && l.contains("2 题")));
    assert!(items.iter().any(|l| l.contains("多选") && l.contains("1 题")));
    assert!(items.iter().all(|l| !l.contains("判断")));
}

#[test]
fn notice_multi_strategy_changes_wording() {
    let s = stat(&[(QuestionType::Multiple, 2)], 2000, 2);
    let strict = build_notice_items_for(60, 1200, &s, "no_partial", true, "").join("\n");
    let half = build_notice_items_for(60, 1200, &s, "partial", true, "").join("\n");
    assert_ne!(strict, half);
    assert!(strict.contains("少选、错选均不得分"));
    assert!(half.contains("少选得半分"));
}

#[test]
fn notice_subjective_item_appears_with_essay_only() {
    let with = stat(&[(QuestionType::Essay, 1)], 1000, 1);
    let without = stat(&[(QuestionType::Radio, 1)], 1000, 1);
    let a = build_notice_items_for(60, 600, &with, "no_partial", true, "").join("\n");
    let b = build_notice_items_for(60, 600, &without, "no_partial", true, "").join("\n");
    assert!(a.contains("主观题由管理员人工阅卷"));
    assert!(!b.contains("主观题由管理员人工阅卷"));
}

#[test]
fn notice_allow_query_toggles_result_wording() {
    let s = stat(&[(QuestionType::Radio, 1)], 1000, 1);
    let yes = build_notice_items_for(60, 600, &s, "no_partial", true, "").join("\n");
    let no = build_notice_items_for(60, 600, &s, "no_partial", false, "").join("\n");
    assert_ne!(yes, no);
    assert!(yes.contains("交卷后可立即查看本场成绩单"));
    assert!(no.contains("本场不开放考生查分"));
}

#[test]
fn notice_extra_appended_line_by_line_trimmed_and_blanks_skipped() {
    let s = stat(&[(QuestionType::Radio, 1)], 1000, 1);
    let items = build_notice_items_for(60, 600, &s, "no_partial", true, "  第一条  \n\n  第二条\t\n");
    assert_eq!(items[items.len() - 2], "第一条");
    assert_eq!(items[items.len() - 1], "第二条");
}

#[test]
fn notice_empty_extra_adds_nothing() {
    let s = stat(&[(QuestionType::Radio, 1)], 1000, 1);
    let a = build_notice_items_for(60, 600, &s, "no_partial", true, "");
    let b = build_notice_items_for(60, 600, &s, "no_partial", true, "   \n\n  \t ");
    assert_eq!(a, b);
}

#[test]
fn notice_fixed_items_order_is_stable() {
    let s = stat(&[(QuestionType::Radio, 1), (QuestionType::Multiple, 1)], 2000, 2);
    let items = build_notice_items_for(60, 1200, &s, "partial", true, "补充");
    assert_eq!(items.last().unwrap(), "补充");
    let again = build_notice_items_for(60, 1200, &s, "partial", true, "补充");
    assert_eq!(items, again);
}

#[test]
fn notice_score_format_one_decimal() {
    let s = stat(&[(QuestionType::Radio, 1)], 8650, 1);
    let items = build_notice_items_for(60, 6000, &s, "no_partial", true, "");
    assert!(items[1].contains("总分 86.5 分"), "{}", items[1]);
}
