//! `potato_core::sampling` 抽题 / 组卷校验 / 统计 / 安全视图测试。
//! 契约 §2.3（更新版）：新增 `to_public` / `preview_paper`。
//! 覆盖坏路径 3（随机题量不足）、5/16（预览与下发不得含答案）、13（冻结模板）。

use potato_core::sampling::{
    paper_stat, preview_paper, sample_paper, to_public, validate_paper, FrozenOption, FrozenPaper,
    FrozenPart, FrozenQuestion,
};
use serde_json::json;

fn question(id: &str, qtype: &str, score: i64) -> FrozenQuestion {
    FrozenQuestion {
        public_id: id.into(),
        qtype: qtype.into(),
        stem: format!("stem-{}", id),
        options: vec![
            FrozenOption { label: "A".into(), content: "a".into(), is_correct: true },
            FrozenOption { label: "B".into(), content: "b".into(), is_correct: false },
        ],
        answer: vec!["A".into()],
        analysis: "analysis-secret".into(),
        score_x100: score,
        difficulty: "easy".into(),
    }
}

fn fixed_part(q: FrozenQuestion, score: i64, sort: i64) -> FrozenPart {
    FrozenPart {
        kind: "fixed".into(),
        score_x100: score,
        per_score_x100: 0,
        count: 0,
        bank_id: None,
        question_type: None,
        difficulty: None,
        question: Some(q),
        pool: vec![],
        sort,
    }
}

fn random_part(pool: Vec<FrozenQuestion>, count: i64, per_score: i64, sort: i64) -> FrozenPart {
    FrozenPart {
        kind: "random".into(),
        score_x100: 0,
        per_score_x100: per_score,
        count,
        bank_id: Some(7),
        question_type: Some("radio".into()),
        difficulty: Some("easy".into()),
        question: None,
        pool,
        sort,
    }
}

fn adhoc_part(q: FrozenQuestion, score: i64, sort: i64) -> FrozenPart {
    FrozenPart {
        kind: "adhoc".into(),
        score_x100: score,
        per_score_x100: 0,
        count: 0,
        bank_id: None,
        question_type: None,
        difficulty: None,
        question: Some(q),
        pool: vec![],
        sort,
    }
}

fn paper(parts: Vec<FrozenPart>, total: i64) -> FrozenPaper {
    FrozenPaper {
        paper_id: 1,
        name: "测试卷".into(),
        total_score_x100: total,
        shuffle_questions: false,
        shuffle_options: false,
        parts,
    }
}

// ==================== sample_paper ====================

#[test]
fn sample_fixed_and_adhoc_returns_questions_in_sort_order() {
    let p = paper(
        vec![
            fixed_part(question("q-later", "radio", 1000), 1000, 2),
            adhoc_part(question("q-first", "essay", 2000), 2000, 1),
        ],
        3000,
    );
    let sampled = sample_paper(&p, "acct-1").unwrap();
    assert_eq!(sampled.len(), 2);
    assert_eq!(sampled[0].public_id, "q-first");
    assert_eq!(sampled[1].public_id, "q-later");
}

#[test]
fn sample_random_returns_exactly_count_questions_with_per_score() {
    let pool = vec![
        question("r1", "radio", 9999),
        question("r2", "radio", 9999),
        question("r3", "radio", 9999),
        question("r4", "radio", 9999),
    ];
    let p = paper(vec![random_part(pool, 2, 1000, 1)], 2000);
    let sampled = sample_paper(&p, "acct-1").unwrap();
    assert_eq!(sampled.len(), 2);
    assert!(sampled.iter().all(|q| q.score_x100 == 1000), "随机题分值取 per_score_x100");
}

#[test]
fn sample_is_deterministic_for_same_account() {
    let pool: Vec<_> = (1..=10).map(|i| question(&format!("r{}", i), "radio", 1000)).collect();
    let p = paper(vec![random_part(pool, 4, 1000, 1)], 4000);
    let a = sample_paper(&p, "student-A").unwrap();
    let b = sample_paper(&p, "student-A").unwrap();
    assert_eq!(
        a.iter().map(|q| q.public_id.as_str()).collect::<Vec<_>>(),
        b.iter().map(|q| q.public_id.as_str()).collect::<Vec<_>>(),
    );
}

#[test]
fn different_accounts_can_get_distinguishable_random_subsets() {
    let pool: Vec<_> = (1..=20)
        .map(|i| question(&format!("r{:02}", i), "radio", 1000))
        .collect();
    let p = paper(vec![random_part(pool, 5, 1000, 1)], 5000);
    let ids = |acct: &str| -> Vec<String> {
        sample_paper(&p, acct)
            .unwrap()
            .into_iter()
            .map(|q| q.public_id)
            .collect()
    };
    let a = ids("student-A");
    let b = ids("student-B");
    assert_eq!(a.len(), 5);
    assert_eq!(b.len(), 5);
    assert_ne!(a, b, "不同账号种子应能产生不同随机子集");
}

#[test]
fn sample_preserves_frozen_question_content() {
    // 坏路径 13：发布后改题库，本场仍按冻结模板。
    let mut q = question("fixed-1", "radio", 2000);
    q.stem = "冻结题干".into();
    q.analysis = "冻结解析".into();
    q.options[0].content = "冻结选项".into();
    let p = paper(vec![fixed_part(q, 2000, 1)], 2000);
    let sampled = sample_paper(&p, "acct").unwrap();
    assert_eq!(sampled[0].stem, "冻结题干");
    assert_eq!(sampled[0].analysis, "冻结解析");
    assert_eq!(sampled[0].options[0].content, "冻结选项");
}

#[test]
fn sample_empty_paper_returns_empty() {
    let p = paper(vec![], 0);
    assert!(sample_paper(&p, "acct").unwrap().is_empty());
}

#[test]
fn sample_rejects_insufficient_random_pool() {
    let p = paper(vec![random_part(vec![question("r1", "radio", 1000)], 3, 1000, 1)], 3000);
    assert_eq!(sample_paper(&p, "acct").unwrap_err().code(), 42201);
}

#[test]
fn shuffle_switches_override_custom_sort_and_keep_answer_labels() {
    let mut p = paper(
        vec![
            fixed_part(question("q-sort-2", "radio", 1000), 1000, 2),
            fixed_part(question("q-sort-1", "radio", 1000), 1000, 1),
        ],
        2000,
    );
    let ordered = sample_paper(&p, "acct").unwrap();
    assert_eq!(ordered[0].public_id, "q-sort-1");

    p.shuffle_questions = true;
    p.shuffle_options = true;
    let shuffled = sample_paper(&p, "acct").unwrap();
    assert_eq!(shuffled.len(), 2);
    for q in &shuffled {
        assert!(q.options.iter().any(|o| o.label == "A" && o.is_correct));
        assert_eq!(q.answer, vec!["A".to_string()]);
    }
}

// ==================== validate_paper ====================

#[test]
fn validate_accepts_consistent_paper() {
    let p = paper(
        vec![
            fixed_part(question("q1", "radio", 6000), 6000, 1),
            random_part(vec![question("r1", "radio", 4000), question("r2", "radio", 4000)], 1, 4000, 2),
        ],
        10000,
    );
    assert!(validate_paper(&p).is_ok());
}

#[test]
fn validate_rejects_random_pool_smaller_than_count() {
    let p = paper(vec![random_part(vec![question("r1", "radio", 1000)], 3, 1000, 1)], 3000);
    assert_eq!(validate_paper(&p).unwrap_err().code(), 42201);
}

#[test]
fn validate_rejects_total_score_mismatch() {
    let p = paper(vec![fixed_part(question("q1", "radio", 1000), 1000, 1)], 9999);
    assert_eq!(validate_paper(&p).unwrap_err().code(), 42201);
}

#[test]
fn validate_rejects_non_positive_single_question_score() {
    let p = paper(vec![fixed_part(question("q1", "radio", 0), 0, 1)], 1000);
    assert_eq!(validate_paper(&p).unwrap_err().code(), 42201);
}

#[test]
fn validate_rejects_random_zero_count() {
    let p = paper(vec![random_part(vec![question("r1", "radio", 1000)], 0, 1000, 1)], 1000);
    assert_eq!(validate_paper(&p).unwrap_err().code(), 42201);
}

#[test]
fn validate_rejects_empty_paper() {
    assert_eq!(validate_paper(&paper(vec![], 0)).unwrap_err().code(), 42201);
}

#[test]
fn validate_rejects_duplicate_sort_order_is_not_checked() {
    // 实测：实现按 sort 稳定排序但不拒绝重复 sort。锁定当前行为。
    let p = paper(
        vec![
            fixed_part(question("q1", "radio", 1000), 1000, 1),
            fixed_part(question("q2", "radio", 1000), 1000, 1),
        ],
        2000,
    );
    assert!(validate_paper(&p).is_ok());
}

// ==================== paper_stat ====================

#[test]
fn paper_stat_counts_random_by_count_without_sampling() {
    let mut q_fixed = question("q1", "radio", 2000);
    q_fixed.qtype = "radio".into();
    let mut q_adhoc = question("q2", "essay", 1000);
    q_adhoc.qtype = "essay".into();
    let p = paper(
        vec![
            fixed_part(q_fixed, 2000, 1),
            random_part(vec![question("r1", "multiple", 700), question("r2", "multiple", 700)], 2, 700, 2),
            adhoc_part(q_adhoc, 1000, 3),
        ],
        3400,
    );
    let stat = paper_stat(&p);
    assert_eq!(stat.total_count, 4);
    assert_eq!(stat.counts.get("radio"), Some(&1));
    assert_eq!(stat.counts.get("multiple"), Some(&2));
    assert_eq!(stat.counts.get("essay"), Some(&1));
    assert_eq!(stat.total_score_x100, 2000 + 2 * 700 + 1000);
}

// ==================== to_public：答案字段零泄漏（坏路径 5/16）====================

#[test]
fn to_public_strips_answer_is_correct_and_analysis() {
    let q = question("q1", "radio", 1000);
    let public = to_public(&q);
    let value = serde_json::to_value(&public).unwrap();

    assert_eq!(value["public_id"], json!("q1"));
    assert_eq!(value["qtype"], json!("radio"));
    assert_eq!(value["stem"], json!("stem-q1"));
    assert_eq!(value["score_x100"], json!(1000));
    assert_eq!(value["options"][0]["label"], json!("A"));
    assert_eq!(value["options"][0]["content"], json!("a"));

    // 关键：安全视图 JSON 中不得出现任何答案字段。
    let serialized = value.to_string();
    for secret in ["answer", "is_correct", "analysis", "analysis-secret"] {
        assert!(!serialized.contains(secret), "安全视图泄漏字段：{}", secret);
    }
    assert!(value.get("answer").is_none());
    assert!(value.get("analysis").is_none());
    assert!(value["options"][0].get("is_correct").is_none());
}

#[test]
fn to_public_preserves_all_options_but_no_correctness_flag() {
    let q = question("q1", "multiple", 2000);
    let public = to_public(&q);
    assert_eq!(public.options.len(), 2);
    assert_eq!(public.options[0].label, "A");
    assert_eq!(public.options[1].label, "B");
    let serialized = serde_json::to_string(&public).unwrap();
    assert!(!serialized.contains("is_correct"));
}

// ==================== preview_paper：随机项不展示具体题目（坏路径 16）====================

#[test]
fn preview_paper_random_item_has_no_question_and_reports_pool_size() {
    let pool: Vec<_> = (1..=6).map(|i| question(&format!("r{}", i), "radio", 500)).collect();
    let p = paper(vec![random_part(pool, 2, 1000, 1)], 2000);
    let preview = preview_paper(&p);

    assert_eq!(preview.total_score_x100, 2000);
    assert_eq!(preview.items.len(), 1);
    let item = &preview.items[0];
    assert_eq!(item.kind, "random");
    assert_eq!(item.count, 2);
    assert_eq!(item.per_score_x100, 1000);
    assert_eq!(item.pool_size, 6);
    assert_eq!(item.qtype.as_str(), "radio"); // PreviewItem 字段名为 qtype
    assert_eq!(item.difficulty.as_deref(), Some("easy"));
    assert!(item.question.is_none(), "随机预览项不得含具体题目");

    let serialized = serde_json::to_string(&preview).unwrap();
    for secret in ["analysis-secret", "is_correct", "\"answer\""] {
        assert!(!serialized.contains(secret), "预览泄漏：{}", secret);
    }
    assert!(!serialized.contains("stem-r"), "预览不应出现候选池题干");
}

#[test]
fn preview_paper_fixed_and_adhoc_show_question_without_answers() {
    let p = paper(
        vec![
            fixed_part(question("f1", "radio", 1000), 1000, 1),
            adhoc_part(question("a1", "essay", 2000), 2000, 2),
        ],
        3000,
    );
    let preview = preview_paper(&p);
    assert_eq!(preview.items.len(), 2);
    let fixed = &preview.items[0];
    assert_eq!(fixed.kind, "fixed");
    let public = fixed.question.as_ref().expect("固定题预览应含题干");
    assert_eq!(public.public_id, "f1");
    let serialized = serde_json::to_string(&preview).unwrap();
    assert!(!serialized.contains("is_correct"));
    assert!(!serialized.contains("analysis-secret"));
    assert!(!serialized.contains("\"answer\""));
}

#[test]
fn preview_paper_random_bank_id_none_means_no_bank_label() {
    // 实现：bank_id=None → bank_name=None（由展示层按「全部题库」渲染）。
    let mut p = paper(vec![random_part(vec![question("r1", "radio", 1000)], 1, 1000, 1)], 1000);
    p.parts[0].bank_id = None;
    let preview = preview_paper(&p);
    assert_eq!(preview.items[0].bank_name, None);
    assert_eq!(preview.items[0].pool_size, 1);
}
