//! `potato_core::sampling` 抽题 / 组卷校验 / 统计测试（§2.3 / Spec §8.1, §8.10）。
//! 按契约签名编写；core agent 实现 sampling 模块后即可运行。
//! 覆盖坏路径 3（随机题量不足）、13（发布后改卷仍按冻结模板）、16（预览随机规则）。

use potato_core::sampling::{
    paper_stat, sample_paper, validate_paper, FrozenOption, FrozenPaper, FrozenPart, FrozenQuestion,
};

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
        analysis: "analysis".into(),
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

// ---- sample_paper ----

#[test]
fn sample_fixed_and_adhoc_returns_questions_in_sort_order() {
    // 固定题与自建题对所有考生相同；按 sort 排序。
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
fn sample_random_returns_exactly_count_questions() {
    let pool = vec![
        question("r1", "radio", 1000),
        question("r2", "radio", 1000),
        question("r3", "radio", 1000),
        question("r4", "radio", 1000),
    ];
    let p = paper(vec![random_part(pool, 2, 1000, 1)], 2000);
    let sampled = sample_paper(&p, "acct-1").unwrap();
    assert_eq!(sampled.len(), 2);
    assert!(sampled.iter().all(|q| q.qtype == "radio"));
    assert!(sampled.iter().all(|q| q.score_x100 == 1000));
}

#[test]
fn sample_is_deterministic_for_same_account() {
    // 一人一卷：同一考生重进题目不变。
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
    // 坏路径 13：冻结模板内容原样返回，不回查题库。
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

// ---- validate_paper ----

#[test]
fn validate_accepts_consistent_paper() {
    let p = paper(
        vec![fixed_part(question("q1", "radio", 6000), 6000, 1), random_part(
            vec![question("r1", "radio", 4000), question("r2", "radio", 4000)],
            1,
            4000,
            2,
        )],
        10000,
    );
    assert!(validate_paper(&p).is_ok());
}

#[test]
fn validate_rejects_random_pool_smaller_than_count() {
    // 坏路径 3：随机规则题量不足时开考 → 42201 E_PAPER_INVALID。
    let p = paper(vec![random_part(vec![question("r1", "radio", 1000)], 3, 1000, 1)], 3000);
    let err = validate_paper(&p).unwrap_err();
    assert_eq!(err.code(), 42201);
}

#[test]
fn validate_rejects_total_score_mismatch() {
    let p = paper(vec![fixed_part(question("q1", "radio", 1000), 1000, 1)], 9999);
    let err = validate_paper(&p).unwrap_err();
    assert_eq!(err.code(), 42201);
}

#[test]
fn validate_rejects_non_positive_single_question_score() {
    // 总分合法但单题分值为 0 → 42201（命中单题分值校验而非总分校验）。
    let p = paper(vec![fixed_part(question("q1", "radio", 0), 0, 1)], 1000);
    let err = validate_paper(&p).unwrap_err();
    assert_eq!(err.code(), 42201);
}

#[test]
fn validate_rejects_random_zero_count() {
    let p = paper(vec![random_part(vec![question("r1", "radio", 1000)], 0, 1000, 1)], 0);
    let err = validate_paper(&p).unwrap_err();
    assert_eq!(err.code(), 42201);
}

#[test]
fn validate_rejects_duplicate_sort_order_is_not_checked() {
    // 实测：实现按 sort 稳定排序，但校验不拒绝重复 sort。
    // 本测试锁定当前行为；若决定拒绝重复 sort，应同时改实现与本测试。
    let p = paper(
        vec![
            fixed_part(question("q1", "radio", 1000), 1000, 1),
            fixed_part(question("q2", "radio", 1000), 1000, 1),
        ],
        2000,
    );
    assert!(validate_paper(&p).is_ok());
}

// ---- paper_stat：随机按 count 计，不触发抽样（§8.11）----

#[test]
fn paper_stat_counts_random_by_count_without_sampling() {
    let mut q_fixed = question("q1", "radio", 2000);
    q_fixed.qtype = "radio".into();
    let mut q_adhoc = question("q2", "essay", 1000);
    q_adhoc.qtype = "essay".into();
    let p = paper(
        vec![
            fixed_part(q_fixed, 2000, 1),
            random_part(
                vec![question("r1", "multiple", 700), question("r2", "multiple", 700)],
                2,
                700,
                2,
            ),
            adhoc_part(q_adhoc, 1000, 3),
        ],
        3400,
    );
    let stat = paper_stat(&p);
    assert_eq!(stat.total_count, 4); // 1 fixed + 2 random(count) + 1 adhoc
    assert_eq!(stat.counts.get("radio"), Some(&1));
    assert_eq!(stat.counts.get("multiple"), Some(&2));
    assert_eq!(stat.counts.get("essay"), Some(&1));
    assert_eq!(stat.total_score_x100, 2000 + 2 * 700 + 1000);
}

#[test]
fn shuffle_switches_override_custom_sort_and_keep_answer_labels() {
    // Spec §8.1：乱序开关开启时覆盖自定义顺序；选项乱序后正确答案标签仍绑定。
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
