//! 卷面冻结、抽题、卷面校验、统计与安全视图测试。分值单位为 ×100 整数。

use potato_core::sampling::{
    paper_stat, preview_paper, sample_paper, to_public, validate_paper, Difficulty, FrozenOption,
    FrozenPaper, FrozenPart, FrozenQuestion, MultiScoreStrategy, PartKind, QuestionType,
};
use serde_json::json;
use std::str::FromStr;

fn question(id: &str, qtype: QuestionType, score: i64) -> FrozenQuestion {
    FrozenQuestion {
        public_id: id.into(),
        question_id: None,
        qtype,
        stem: format!("stem-{}", id),
        options: vec![
            FrozenOption { label: "A".into(), content: "a".into(), is_correct: true },
            FrozenOption { label: "B".into(), content: "b".into(), is_correct: false },
        ],
        answer: vec!["A".into()],
        analysis: "analysis-secret".into(),
        score_x100: score,
        difficulty: Difficulty::Easy,
    }
}

fn fixed_part(q: FrozenQuestion, score: i64, sort: i64) -> FrozenPart {
    FrozenPart {
        kind: PartKind::Fixed,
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
        kind: PartKind::Random,
        score_x100: 0,
        per_score_x100: per_score,
        count,
        bank_id: Some(7),
        question_type: Some(QuestionType::Radio),
        difficulty: Some(Difficulty::Easy),
        question: None,
        pool,
        sort,
    }
}

fn adhoc_part(q: FrozenQuestion, score: i64, sort: i64) -> FrozenPart {
    FrozenPart {
        kind: PartKind::Adhoc,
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

#[test]
fn sample_fixed_and_adhoc_returns_questions_in_sort_order() {
    let p = paper(
        vec![
            fixed_part(question("q-later", QuestionType::Radio, 1000), 1000, 2),
            adhoc_part(question("q-first", QuestionType::Essay, 2000), 2000, 1),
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
        question("r1", QuestionType::Radio, 9999),
        question("r2", QuestionType::Radio, 9999),
        question("r3", QuestionType::Radio, 9999),
        question("r4", QuestionType::Radio, 9999),
    ];
    let p = paper(vec![random_part(pool, 2, 1000, 1)], 2000);
    let sampled = sample_paper(&p, "acct-1").unwrap();
    assert_eq!(sampled.len(), 2);
    assert!(sampled.iter().all(|q| q.score_x100 == 1000));
}

#[test]
fn sample_is_deterministic_for_same_account() {
    let pool: Vec<_> = (1..=10)
        .map(|i| question(&format!("r{}", i), QuestionType::Radio, 1000))
        .collect();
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
        .map(|i| question(&format!("r{:02}", i), QuestionType::Radio, 1000))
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
    assert_ne!(a, b);
}

#[test]
fn sample_uses_frozen_question_content() {
    let mut q = question("fixed-1", QuestionType::Radio, 2000);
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
    let p = paper(
        vec![random_part(vec![question("r1", QuestionType::Radio, 1000)], 3, 1000, 1)],
        3000,
    );
    assert_eq!(sample_paper(&p, "acct").unwrap_err().code(), 42201);
}

#[test]
fn shuffle_switches_override_custom_sort_and_keep_answer_labels() {
    let mut p = paper(
        vec![
            fixed_part(question("q-sort-2", QuestionType::Radio, 1000), 1000, 2),
            fixed_part(question("q-sort-1", QuestionType::Radio, 1000), 1000, 1),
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

#[test]
fn validate_accepts_consistent_paper() {
    let p = paper(
        vec![
            fixed_part(question("q1", QuestionType::Radio, 6000), 6000, 1),
            random_part(
                vec![
                    question("r1", QuestionType::Radio, 4000),
                    question("r2", QuestionType::Radio, 4000),
                ],
                1,
                4000,
                2,
            ),
        ],
        10000,
    );
    assert!(validate_paper(&p).is_ok());
}

#[test]
fn validate_rejects_random_pool_smaller_than_count() {
    let p = paper(
        vec![random_part(vec![question("r1", QuestionType::Radio, 1000)], 3, 1000, 1)],
        3000,
    );
    assert_eq!(validate_paper(&p).unwrap_err().code(), 42201);
}

#[test]
fn validate_rejects_total_score_mismatch() {
    let p = paper(
        vec![fixed_part(question("q1", QuestionType::Radio, 1000), 1000, 1)],
        9999,
    );
    assert_eq!(validate_paper(&p).unwrap_err().code(), 42201);
}

#[test]
fn validate_rejects_non_positive_single_question_score() {
    let p = paper(
        vec![fixed_part(question("q1", QuestionType::Radio, 0), 0, 1)],
        1000,
    );
    assert_eq!(validate_paper(&p).unwrap_err().code(), 42201);
}

#[test]
fn validate_rejects_random_zero_count() {
    let p = paper(
        vec![random_part(vec![question("r1", QuestionType::Radio, 1000)], 0, 1000, 1)],
        1000,
    );
    assert_eq!(validate_paper(&p).unwrap_err().code(), 42201);
}

#[test]
fn validate_rejects_empty_paper() {
    assert_eq!(validate_paper(&paper(vec![], 0)).unwrap_err().code(), 42201);
}

#[test]
fn validate_allows_duplicate_sort_order() {
    let p = paper(
        vec![
            fixed_part(question("q1", QuestionType::Radio, 1000), 1000, 1),
            fixed_part(question("q2", QuestionType::Radio, 1000), 1000, 1),
        ],
        2000,
    );
    assert!(validate_paper(&p).is_ok());
}

#[test]
fn paper_stat_counts_random_by_count_without_sampling() {
    let mut q_fixed = question("q1", QuestionType::Radio, 2000);
    q_fixed.qtype = QuestionType::Radio;
    let mut q_adhoc = question("q2", QuestionType::Essay, 1000);
    q_adhoc.qtype = QuestionType::Essay;
    let p = paper(
        vec![
            fixed_part(q_fixed, 2000, 1),
            random_part(
                vec![
                    question("r1", QuestionType::Multiple, 700),
                    question("r2", QuestionType::Multiple, 700),
                ],
                2,
                700,
                2,
            ),
            adhoc_part(q_adhoc, 1000, 3),
        ],
        3400,
    );
    let stat = paper_stat(&p);
    assert_eq!(stat.total_count, 4);
    assert_eq!(stat.counts.get(&QuestionType::Radio), Some(&1));
    assert_eq!(stat.counts.get(&QuestionType::Multiple), Some(&2));
    assert_eq!(stat.counts.get(&QuestionType::Essay), Some(&1));
    assert_eq!(stat.total_score_x100, 2000 + 2 * 700 + 1000);
}

#[test]
fn to_public_strips_answer_is_correct_and_analysis() {
    let q = question("q1", QuestionType::Radio, 1000);
    let public = to_public(&q);
    let value = serde_json::to_value(&public).unwrap();
    assert_eq!(value["public_id"], json!("q1"));
    assert_eq!(value["qtype"], json!("radio"));
    assert_eq!(value["stem"], json!("stem-q1"));
    assert_eq!(value["score_x100"], json!(1000));
    assert_eq!(value["options"][0]["label"], json!("A"));
    assert_eq!(value["options"][0]["content"], json!("a"));
    let serialized = value.to_string();
    for secret in ["answer", "is_correct", "analysis", "analysis-secret"] {
        assert!(!serialized.contains(secret), "{}", secret);
    }
    assert!(value.get("answer").is_none());
    assert!(value.get("analysis").is_none());
    assert!(value["options"][0].get("is_correct").is_none());
}

#[test]
fn to_public_preserves_all_options_but_no_correctness_flag() {
    let q = question("q1", QuestionType::Multiple, 2000);
    let public = to_public(&q);
    assert_eq!(public.options.len(), 2);
    assert_eq!(public.options[0].label, "A");
    assert_eq!(public.options[1].label, "B");
    assert!(!serde_json::to_string(&public).unwrap().contains("is_correct"));
}

#[test]
fn preview_paper_random_item_has_no_question_and_reports_pool_size() {
    let pool: Vec<_> = (1..=6)
        .map(|i| question(&format!("r{}", i), QuestionType::Radio, 500))
        .collect();
    let p = paper(vec![random_part(pool, 2, 1000, 1)], 2000);
    let preview = preview_paper(&p);
    assert_eq!(preview.total_score_x100, 2000);
    assert_eq!(preview.items.len(), 1);
    let item = &preview.items[0];
    assert_eq!(item.kind, PartKind::Random);
    assert_eq!(item.count, 2);
    assert_eq!(item.per_score_x100, 1000);
    assert_eq!(item.pool_size, 6);
    assert_eq!(item.qtype, QuestionType::Radio);
    assert!(item.question.is_none());
    let serialized = serde_json::to_string(&preview).unwrap();
    for secret in ["analysis-secret", "is_correct", "\"answer\"", "stem-r"] {
        assert!(!serialized.contains(secret), "{}", secret);
    }
}

#[test]
fn preview_paper_fixed_and_adhoc_show_question_without_answers() {
    let p = paper(
        vec![
            fixed_part(question("f1", QuestionType::Radio, 1000), 1000, 1),
            adhoc_part(question("a1", QuestionType::Essay, 2000), 2000, 2),
        ],
        3000,
    );
    let preview = preview_paper(&p);
    assert_eq!(preview.items.len(), 2);
    assert_eq!(preview.items[0].kind, PartKind::Fixed);
    let public = preview.items[0].question.as_ref().unwrap();
    assert_eq!(public.public_id, "f1");
    let serialized = serde_json::to_string(&preview).unwrap();
    assert!(!serialized.contains("is_correct"));
    assert!(!serialized.contains("analysis-secret"));
    assert!(!serialized.contains("\"answer\""));
}

#[test]
fn preview_paper_random_bank_id_none_has_no_bank_label() {
    let mut p = paper(
        vec![random_part(vec![question("r1", QuestionType::Radio, 1000)], 1, 1000, 1)],
        1000,
    );
    p.parts[0].bank_id = None;
    let preview = preview_paper(&p);
    assert_eq!(preview.items[0].bank_name, None);
    assert_eq!(preview.items[0].pool_size, 1);
}

#[test]
fn enums_serialize_as_snake_case_strings() {
    assert_eq!(serde_json::to_value(QuestionType::Radio).unwrap(), json!("radio"));
    assert_eq!(serde_json::to_value(QuestionType::Multiple).unwrap(), json!("multiple"));
    assert_eq!(serde_json::to_value(Difficulty::Easy).unwrap(), json!("easy"));
    assert_eq!(serde_json::to_value(PartKind::Fixed).unwrap(), json!("fixed"));
    assert_eq!(serde_json::to_value(MultiScoreStrategy::NoPartial).unwrap(), json!("no_partial"));
    assert_eq!(serde_json::to_value(MultiScoreStrategy::Partial).unwrap(), json!("partial"));
}

#[test]
fn enums_parse_aliases_and_reject_unknown() {
    assert_eq!(QuestionType::from_str("single").unwrap(), QuestionType::Radio);
    assert_eq!(QuestionType::from_str("multiple_choice").unwrap(), QuestionType::Multiple);
    assert_eq!(Difficulty::from_str("hard").unwrap(), Difficulty::Hard);
    assert_eq!(PartKind::from_str("adhoc").unwrap(), PartKind::Adhoc);
    assert_eq!(MultiScoreStrategy::from_str("partial").unwrap(), MultiScoreStrategy::Partial);
    assert!(QuestionType::from_str("bogus").is_err());
    assert!(PartKind::from_str("bogus").is_err());
}

#[test]
fn enums_have_stable_defaults_and_as_str() {
    assert_eq!(QuestionType::default(), QuestionType::Essay);
    assert_eq!(Difficulty::default(), Difficulty::Medium);
    assert_eq!(PartKind::default(), PartKind::Fixed);
    assert_eq!(MultiScoreStrategy::default(), MultiScoreStrategy::NoPartial);
    assert_eq!(QuestionType::Radio.as_str(), "radio");
    assert_eq!(Difficulty::Hard.as_str(), "hard");
    assert_eq!(PartKind::Random.as_str(), "random");
    assert_eq!(MultiScoreStrategy::Partial.as_str(), "partial");
}
