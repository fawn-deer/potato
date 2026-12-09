//! `potato_core::notice::build_notice_items` 须知生成测试（§2.5 / Spec §8.11）。
//! 覆盖坏路径 17：修改时长/及格线/题型/多选策略/查分开关后须知同步变化；补充须知按行追加。

use potato_core::notice::NoticeInput;
use potato_core::sampling::PaperStat;
use std::collections::HashMap;

fn stat(counts: &[(&str, i64)], total_score_x100: i64, total_count: i64) -> PaperStat {
    PaperStat {
        counts: counts.iter().map(|(k, v)| (k.to_string(), *v)).collect::<HashMap<_, _>>(),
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

fn joined(items: &[String]) -> String {
    items.join("\n")
}

#[test]
fn notice_contains_duration_pass_score_and_total() {
    let s = stat(&[("radio", 5)], 10000, 5);
    let items = build_notice_items_for(120, 6000, &s, "no_partial", true, "");
    let text = joined(&items);
    assert!(text.contains("120"), "应含时长：{}", text);
    assert!(text.contains("100") || text.contains("10000"), "应含总分：{}", text);
    assert!(text.contains("60") || text.contains("6000"), "应含及格线：{}", text);
    assert!(text.contains("5") , "应含题量：{}", text);
}

#[test]
fn notice_question_type_breakdown_lists_only_nonzero() {
    let s = stat(&[("radio", 2), ("multiple", 1), ("judge", 0), ("essay", 0)], 3000, 3);
    let items = build_notice_items_for(90, 1800, &s, "no_partial", true, "");
    let text = joined(&items);
    assert!(text.contains("单选"), "{}", text);
    assert!(text.contains("多选"), "{}", text);
    // 数量为 0 的题型不列出
    let judge_lines: Vec<_> = items.iter().filter(|l| l.contains("判断")).collect();
    assert!(judge_lines.is_empty(), "判断题为 0 时不应列出：{:?}", items);
}

#[test]
fn notice_multi_strategy_changes_wording() {
    let s = stat(&[("multiple", 2)], 2000, 2);
    let strict = joined(&build_notice_items_for(60, 1200, &s, "no_partial", true, ""));
    let half = joined(&build_notice_items_for(60, 1200, &s, "partial", true, ""));
    assert_ne!(strict, half, "两种多选策略须知应不同");
    assert!(strict.contains("不得分"), "{}", strict);
    assert!(half.contains("半分"), "{}", half);
}

#[test]
fn notice_subjective_item_appears_only_when_essay_present() {
    let with = stat(&[("essay", 1)], 1000, 1);
    let without = stat(&[("radio", 1)], 1000, 1);
    let a = joined(&build_notice_items_for(60, 600, &with, "no_partial", true, ""));
    let b = joined(&build_notice_items_for(60, 600, &without, "no_partial", true, ""));
    assert!(a.contains("阅卷") || a.contains("主观"), "{}", a);
    assert!(!b.contains("主观题由管理员人工阅卷"), "{}", b);
}

#[test]
fn notice_allow_query_toggles_result_wording() {
    let s = stat(&[("radio", 1)], 1000, 1);
    let yes = joined(&build_notice_items_for(60, 600, &s, "no_partial", true, ""));
    let no = joined(&build_notice_items_for(60, 600, &s, "no_partial", false, ""));
    assert_ne!(yes, no, "查分开关应改变须知");
    assert!(yes.contains("成绩单") || yes.contains("查看"), "{}", yes);
    assert!(no.contains("不开放") || no.contains("统一发布"), "{}", no);
}

#[test]
fn notice_extra_appended_line_by_line_trimmed_and_blanks_skipped() {
    // 坏路径 17：补充须知按行追加，去空行、去首尾空格。
    let s = stat(&[("radio", 1)], 1000, 1);
    let items = build_notice_items_for(60, 600, &s, "no_partial", true, "  第一条  \n\n  第二条\t\n");
    let n = items.len();
    assert!(n >= 2);
    assert_eq!(items[n - 2], "第一条");
    assert_eq!(items[n - 1], "第二条");
}

#[test]
fn notice_empty_extra_adds_nothing() {
    let s = stat(&[("radio", 1)], 1000, 1);
    let a = build_notice_items_for(60, 600, &s, "no_partial", true, "");
    let b = build_notice_items_for(60, 600, &s, "no_partial", true, "   \n\n  \t ");
    assert_eq!(a, b, "空白补充须知不应产生任何条目");
}

#[test]
fn notice_fixed_items_order_is_stable() {
    let s = stat(&[("radio", 1), ("multiple", 1)], 2000, 2);
    let items = build_notice_items_for(60, 1200, &s, "partial", true, "补充");
    // 末尾必须是补充条目；固定条目在其之前且顺序稳定。
    assert_eq!(items.last().unwrap(), "补充");
    let again = build_notice_items_for(60, 1200, &s, "partial", true, "补充");
    assert_eq!(items, again);
}

// helper：集中调用 build_notice_items，便于上方断言聚焦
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
