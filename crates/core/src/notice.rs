//! 动态考试须知生成（Spec §8.11）。
//!
//! 条目顺序固定、按条件出现；`exam.notice` 作为补充条目按行追加。
//! 分数按整数 ×100 存储，展示时除以 100 保留 1 位小数。

use crate::sampling::PaperStat;

pub struct NoticeInput<'a> {
    pub duration_minutes: i64,
    pub pass_score_x100: i64,
    pub stat: &'a PaperStat,
    pub multi_score_strategy: &'a str,
    pub allow_query: bool,
    pub extra_notice: &'a str,
}

/// 整数 ×100 转「保留 1 位小数」的字符串（四舍五入到十分位）。
fn fmt_score(x100: i64) -> String {
    let tenths = (x100 + 5) / 10;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// 按 Spec §8.11 顺序统计题型计数（仅列非 0 项）。
fn type_counts(stat: &PaperStat) -> Vec<(&'static str, i64)> {
    let get = |keys: &[&str]| -> i64 {
        keys.iter()
            .map(|k| stat.counts.get(*k).copied().unwrap_or(0))
            .sum()
    };
    let radio = get(&["radio", "single", "single_choice"]);
    let multiple = get(&["multiple", "multi", "checkbox", "multiple_choice"]);
    let judge = get(&["judge", "true_false", "boolean"]);
    let subjective = get(&["essay", "subjective", "text"]);
    vec![
        ("单选", radio),
        ("多选", multiple),
        ("判断", judge),
        ("主观", subjective),
    ]
    .into_iter()
    .filter(|(_, n)| *n > 0)
    .collect()
}

/// 按 Spec §8.11 生成须知条目。
pub fn build_notice_items(input: &NoticeInput) -> Vec<String> {
    let mut items = Vec::new();

    // 1. 时长
    items.push(format!(
        "本场考试时长 {} 分钟，进入后立即计时，中途退出不暂停。",
        input.duration_minutes
    ));

    // 2. 题量 / 总分 / 及格线
    items.push(format!(
        "共 {} 题，总分 {} 分，及格线 {} 分。",
        input.stat.total_count,
        fmt_score(input.stat.total_score_x100),
        fmt_score(input.pass_score_x100)
    ));

    // 3. 题型构成（仅列非 0 项）
    let counts = type_counts(input.stat);
    if !counts.is_empty() {
        let parts: Vec<String> = counts
            .iter()
            .map(|(name, n)| format!("{} {} 题", name, n))
            .collect();
        items.push(format!("题型构成：{}。", parts.join("、")));
    }

    let has_multiple = counts.iter().any(|(name, _)| *name == "多选");
    let has_subjective = counts.iter().any(|(name, _)| *name == "主观");

    // 4. 多选判分（仅当有多选题）
    if has_multiple {
        let rule = if input
            .multi_score_strategy
            .trim()
            .eq_ignore_ascii_case("partial")
        {
            "少选得半分，错选不得分"
        } else {
            "少选、错选均不得分"
        };
        items.push(format!("多选题判分：{}。", rule));
    }

    // 5. 主观题人工阅卷（仅当有主观题）
    if has_subjective {
        items.push("主观题由管理员人工阅卷，阅完才能看到最终总分。".into());
    }

    // 6. 切屏记录
    items.push("系统会记录切屏行为，请勿切换页面。".into());

    // 7. 交卷不可重答
    items.push("交卷后不可再次作答，本场仅一次机会。".into());

    // 8. 查分分支
    if input.allow_query {
        items.push("交卷后可立即查看本场成绩单。".into());
    } else {
        items.push("本场不开放考生查分，成绩由管理员统一发布。".into());
    }

    // 补充条目：按行拆分，去空行、去首尾空格
    for line in input.extra_notice.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            items.push(trimmed.to_string());
        }
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn stat(entries: &[(&str, i64)], total_score: i64, total_count: i64) -> PaperStat {
        let mut counts = HashMap::new();
        for (k, v) in entries {
            counts.insert((*k).to_string(), *v);
        }
        PaperStat {
            counts,
            total_score_x100: total_score,
            total_count,
        }
    }

    fn input<'a>(
        s: &'a PaperStat,
        strategy: &'a str,
        allow_query: bool,
        extra: &'a str,
    ) -> NoticeInput<'a> {
        NoticeInput {
            duration_minutes: 60,
            pass_score_x100: 6000,
            stat: s,
            multi_score_strategy: strategy,
            allow_query,
            extra_notice: extra,
        }
    }

    #[test]
    fn notice_fixed_items_order_and_base_branches() {
        // Spec §14 坏路径 17：须知条目顺序与基础分支
        let s = stat(&[("radio", 2), ("judge", 1)], 10000, 3);
        let items = build_notice_items(&input(&s, "no_partial", true, ""));
        assert_eq!(items.len(), 6, "无多选/主观时 8 条中有 2 条条件项不出现");
        assert_eq!(
            items[0],
            "本场考试时长 60 分钟，进入后立即计时，中途退出不暂停。"
        );
        assert_eq!(items[1], "共 3 题，总分 100.0 分，及格线 60.0 分。");
        assert_eq!(items[2], "题型构成：单选 2 题、判断 1 题。");
        assert_eq!(items[3], "系统会记录切屏行为，请勿切换页面。");
        assert_eq!(items[4], "交卷后不可再次作答，本场仅一次机会。");
        assert_eq!(items[5], "交卷后可立即查看本场成绩单。");
    }

    #[test]
    fn notice_multi_strategy_and_subjective_branches() {
        // Spec §14 坏路径 17：多选策略 / 主观题分支
        let s = stat(&[("multiple", 3), ("essay", 2)], 10000, 5);
        let no_partial = build_notice_items(&input(&s, "no_partial", false, ""));
        assert_eq!(no_partial[2], "题型构成：多选 3 题、主观 2 题。");
        assert_eq!(no_partial[3], "多选题判分：少选、错选均不得分。");
        assert_eq!(
            no_partial[4],
            "主观题由管理员人工阅卷，阅完才能看到最终总分。"
        );
        assert_eq!(no_partial[7], "本场不开放考生查分，成绩由管理员统一发布。");

        let partial = build_notice_items(&input(&s, "partial", true, ""));
        assert_eq!(partial[3], "多选题判分：少选得半分，错选不得分。");
        assert_eq!(partial[7], "交卷后可立即查看本场成绩单。");
    }

    #[test]
    fn notice_extra_lines_trimmed_and_empty_dropped() {
        // Spec §8.11 / §14：补充须知按行拆分、去空行、去首尾空格
        let s = stat(&[("radio", 1)], 10000, 1);
        let extra = "  第一条  \n\n  第二条\n   \n";
        let items = build_notice_items(&input(&s, "no_partial", true, extra));
        assert_eq!(items[6], "第一条");
        assert_eq!(items[7], "第二条");
        assert!(items.iter().all(|x| !x.is_empty()));
    }

    #[test]
    fn notice_score_format_one_decimal() {
        // Spec §0：分数展示除以 100 保留 1 位小数
        let s = stat(&[("radio", 1)], 8650, 1);
        let items = build_notice_items(&input(&s, "no_partial", true, ""));
        assert!(items[1].contains("总分 86.5 分"));
    }
}
