//! 卷面冻结、抽题与统计（Spec §5.5 / §8.1 / §8.10）。
//!
//! 抽题以 `account` 为确定性种子：同一考生重进结果不变，不同考生结构一致；
//! 固定题 / 自建题对所有考生相同。本模块不依赖 DB，也不依赖随机数 crate。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenQuestion {
    pub public_id: String,
    pub qtype: String,
    pub stem: String,
    pub options: Vec<FrozenOption>,
    pub answer: Vec<String>,
    pub analysis: String,
    pub score_x100: i64,
    pub difficulty: String,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenOption {
    pub label: String,
    pub content: String,
    pub is_correct: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenPart {
    /// fixed / random / adhoc
    pub kind: String,
    /// fixed / adhoc 本题分值；random 用 per_score_x100
    pub score_x100: i64,
    /// random 每题分值
    pub per_score_x100: i64,
    /// random 抽取数量
    pub count: i64,
    /// fixed / adhoc
    pub question: Option<FrozenQuestion>,
    /// random 候选池
    pub pool: Vec<FrozenQuestion>,
    pub sort: i64,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenPaper {
    pub paper_id: i64,
    pub name: String,
    pub total_score_x100: i64,
    pub shuffle_questions: bool,
    pub shuffle_options: bool,
    pub parts: Vec<FrozenPart>,
}

#[derive(Debug, Default)]
pub struct PaperStat {
    pub counts: HashMap<String, i64>,
    pub total_score_x100: i64,
    pub total_count: i64,
}

/// 确定性伪随机源：FNV-1a 64 位种子 + xorshift64*，避免引入额外依赖。
struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    fn from_account(account: &str) -> Self {
        // FNV-1a 64
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in account.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
        // xorshift 要求非零状态
        let state = if hash == 0 { 0x9e37_79b9_7f4a_7c15 } else { hash };
        Self { state }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        if n <= 1 {
            return 0;
        }
        (self.next_u64() % n as u64) as usize
    }
}

/// Fisher-Yates 洗牌，原地修改切片。
fn shuffle<T>(items: &mut [T], rng: &mut DeterministicRng) {
    if items.len() <= 1 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = rng.below(i + 1);
        items.swap(i, j);
    }
}

fn part_score(part: &FrozenPart) -> i64 {
    match part.kind.trim().to_ascii_lowercase().as_str() {
        "random" => part.count.max(0) * part.per_score_x100,
        // fixed / adhoc 以行内 score_x100 为准
        _ => part.score_x100,
    }
}

fn part_count(part: &FrozenPart) -> i64 {
    match part.kind.trim().to_ascii_lowercase().as_str() {
        "random" => part.count.max(0),
        _ => 1,
    }
}

/// 该条目被计入统计的题型（随机规则按池内题型；池构造时题型一致）。
fn part_qtype(part: &FrozenPart) -> &str {
    match part.kind.trim().to_ascii_lowercase().as_str() {
        "random" => part
            .pool
            .first()
            .map(|q| q.qtype.as_str())
            .unwrap_or("unknown"),
        _ => part
            .question
            .as_ref()
            .map(|q| q.qtype.as_str())
            .unwrap_or("unknown"),
    }
}

/// 从冻结卷面抽题；`account` 作为随机种子；返回按 sort 排好序的逐题快照。
///
/// - fixed / adhoc：全员相同，分值以行内 `score_x100` 为准。
/// - random：从冻结候选池洗牌取 `count` 道，分值取 `per_score_x100`。
/// - `shuffle_questions`：开启时打乱最终题序；关闭时按 sort 顺序。
/// - `shuffle_options`：开启时打乱每题选项（正确答案随选项携带，`answer` 为标签不受影响）。
pub fn sample_paper(paper: &FrozenPaper, account: &str) -> AppResult<Vec<FrozenQuestion>> {
    let mut rng = DeterministicRng::from_account(account);
    let mut parts: Vec<&FrozenPart> = paper.parts.iter().collect();
    parts.sort_by_key(|p| p.sort);

    let mut questions: Vec<FrozenQuestion> = Vec::new();
    for part in parts {
        match part.kind.trim().to_ascii_lowercase().as_str() {
            "random" => {
                if part.count < 0 || part.per_score_x100 <= 0 {
                    return Err(AppError::PaperInvalid(format!(
                        "随机规则参数非法: count={}, per_score_x100={}",
                        part.count, part.per_score_x100
                    )));
                }
                if part.pool.len() < part.count as usize {
                    return Err(AppError::PaperInvalid(format!(
                        "随机规则候选池不足: 池={}, 需抽={}",
                        part.pool.len(),
                        part.count
                    )));
                }
                let mut pool = part.pool.clone();
                shuffle(&mut pool, &mut rng);
                for mut q in pool.into_iter().take(part.count as usize) {
                    q.score_x100 = part.per_score_x100;
                    questions.push(q);
                }
            }
            "fixed" | "adhoc" => {
                let mut q = part.question.clone().ok_or_else(|| {
                    AppError::PaperInvalid(format!("条目缺少题目快照: sort={}", part.sort))
                })?;
                if part.score_x100 <= 0 {
                    return Err(AppError::PaperInvalid(format!(
                        "单题分值必须大于 0: sort={}",
                        part.sort
                    )));
                }
                q.score_x100 = part.score_x100;
                questions.push(q);
            }
            other => {
                return Err(AppError::PaperInvalid(format!("未知条目类型: {}", other)));
            }
        }
    }

    if paper.shuffle_questions {
        shuffle(&mut questions, &mut rng);
    }
    if paper.shuffle_options {
        for q in &mut questions {
            shuffle(&mut q.options, &mut rng);
        }
    }
    Ok(questions)
}

/// 组卷校验（保存 / 发布前）；失败返回 `PaperInvalid`（42201）。
///
/// 注意：及格线不在 `FrozenPaper` 结构中（由考试配置持有），因此该项由调用方在
/// 发布时校验；本函数校验单题分值、随机池题量与总分一致性。
pub fn validate_paper(paper: &FrozenPaper) -> AppResult<()> {
    if paper.parts.is_empty() {
        return Err(AppError::PaperInvalid("试卷没有任何组卷条目".into()));
    }
    if paper.total_score_x100 <= 0 {
        return Err(AppError::PaperInvalid("试卷总分必须大于 0".into()));
    }

    let mut sum = 0i64;
    for part in &paper.parts {
        match part.kind.trim().to_ascii_lowercase().as_str() {
            "random" => {
                if part.count <= 0 {
                    return Err(AppError::PaperInvalid(format!(
                        "随机抽取数量必须大于 0: sort={}",
                        part.sort
                    )));
                }
                if part.per_score_x100 <= 0 {
                    return Err(AppError::PaperInvalid(format!(
                        "随机题单题分值必须大于 0: sort={}",
                        part.sort
                    )));
                }
                if part.pool.len() < part.count as usize {
                    return Err(AppError::PaperInvalid(format!(
                        "随机规则候选池不足: sort={}, 池={}, 需抽={}",
                        part.sort,
                        part.pool.len(),
                        part.count
                    )));
                }
            }
            "fixed" | "adhoc" => {
                if part.question.is_none() {
                    return Err(AppError::PaperInvalid(format!(
                        "条目缺少题目快照: sort={}",
                        part.sort
                    )));
                }
                if part.score_x100 <= 0 {
                    return Err(AppError::PaperInvalid(format!(
                        "单题分值必须大于 0: sort={}",
                        part.sort
                    )));
                }
            }
            other => {
                return Err(AppError::PaperInvalid(format!("未知条目类型: {}", other)));
            }
        }
        sum += part_score(part);
    }

    if sum != paper.total_score_x100 {
        return Err(AppError::PaperInvalid(format!(
            "卷面总分不一致: 条目合计={}, 声明总分={}",
            sum, paper.total_score_x100
        )));
    }
    Ok(())
}

/// 统计题量 / 题型 / 总分（随机规则按 `count` 计，不触发抽样）。
pub fn paper_stat(paper: &FrozenPaper) -> PaperStat {
    let mut stat = PaperStat::default();
    for part in &paper.parts {
        let count = part_count(part);
        stat.counts
            .entry(part_qtype(part).to_string())
            .and_modify(|c| *c += count)
            .or_insert(count);
        stat.total_count += count;
        stat.total_score_x100 += part_score(part);
    }
    stat
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(qtype: &str, label: &str) -> FrozenQuestion {
        FrozenQuestion {
            public_id: format!("q-{}", label),
            qtype: qtype.into(),
            stem: format!("题干 {}", label),
            options: vec![
                FrozenOption {
                    label: "A".into(),
                    content: "选项A".into(),
                    is_correct: true,
                },
                FrozenOption {
                    label: "B".into(),
                    content: "选项B".into(),
                    is_correct: false,
                },
            ],
            answer: vec!["A".into()],
            analysis: "解析".into(),
            score_x100: 1000,
            difficulty: "easy".into(),
        }
    }

    fn fixed(sort: i64, qtype: &str, label: &str, score: i64) -> FrozenPart {
        FrozenPart {
            kind: "fixed".into(),
            score_x100: score,
            per_score_x100: 0,
            count: 0,
            question: Some(q(qtype, label)),
            pool: vec![],
            sort,
        }
    }

    fn random_part(sort: i64, pool_size: usize, count: i64, per_score: i64) -> FrozenPart {
        FrozenPart {
            kind: "random".into(),
            score_x100: 0,
            per_score_x100: per_score,
            count,
            question: None,
            pool: (0..pool_size)
                .map(|i| q("radio", &format!("r{}", i)))
                .collect(),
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
    fn sample_same_account_twice_is_identical() {
        // Spec §14 抽题一致性：同账号两次结果相同
        let p = paper(
            vec![
                fixed(1, "radio", "f1", 2000),
                random_part(2, 10, 3, 1000),
                fixed(3, "essay", "a1", 2000),
            ],
            7000,
        );
        let a = sample_paper(&p, "A001").unwrap();
        let b = sample_paper(&p, "A001").unwrap();
        let ids = |v: &[FrozenQuestion]| -> Vec<String> {
            v.iter().map(|x| x.public_id.clone()).collect()
        };
        assert_eq!(ids(&a), ids(&b));
    }

    #[test]
    fn sample_different_accounts_same_structure_and_fixed_questions() {
        // Spec §14 抽题一致性：不同账号题目集合结构一致，固定题相同
        let p = paper(
            vec![
                fixed(1, "radio", "f1", 2000),
                random_part(2, 10, 3, 1000),
                fixed(3, "essay", "a1", 2000),
            ],
            7000,
        );
        let a = sample_paper(&p, "A001").unwrap();
        let b = sample_paper(&p, "A002").unwrap();
        assert_eq!(a.len(), b.len());
        assert_eq!(a[0].stem, b[0].stem);
        assert_eq!(a[0].score_x100, 2000);
        assert_eq!(a.last().unwrap().stem, b.last().unwrap().stem);
        assert!(a.iter().all(|q| q.score_x100 > 0));
    }

    #[test]
    fn sample_respects_sort_and_shuffle_switches() {
        // Spec §8.1 乱序开关：题目乱序覆盖自定义顺序，选项乱序不影响答案标签
        let mut p = paper(vec![fixed(2, "radio", "f2", 1000), fixed(1, "radio", "f1", 1000)], 2000);
        let ordered = sample_paper(&p, "A001").unwrap();
        assert_eq!(ordered[0].stem, "题干 f1");

        p.shuffle_questions = true;
        p.shuffle_options = true;
        let shuffled = sample_paper(&p, "A001").unwrap();
        assert_eq!(shuffled.len(), 2);
        // 选项乱序后 is_correct 与 label 仍绑定，answer 仍为 A
        for q in &shuffled {
            assert!(q.options.iter().any(|o| o.label == "A" && o.is_correct));
            assert_eq!(q.answer, vec!["A".to_string()]);
        }
    }

    #[test]
    fn validate_paper_ok_and_total_mismatch() {
        // Spec §8.1 组卷校验
        let p = paper(vec![fixed(1, "radio", "f1", 2000), random_part(2, 5, 2, 1000)], 4000);
        assert!(validate_paper(&p).is_ok());
        let bad = paper(vec![fixed(1, "radio", "f1", 2000)], 9999);
        assert_eq!(
            validate_paper(&bad).unwrap_err().code(),
            42201,
            "组卷校验失败错误码"
        );
    }

    #[test]
    fn validate_paper_pool_short_and_zero_score_bad_paths() {
        // Spec §14 坏路径 3：随机池题量不足
        let p = paper(vec![random_part(1, 2, 3, 1000)], 3000);
        assert!(validate_paper(&p).is_err());
        let p = paper(vec![fixed(1, "radio", "f1", 0)], 0);
        assert!(validate_paper(&p).is_err());
    }

    #[test]
    fn paper_stat_counts_by_count_not_sampling() {
        // Spec §8.11 统计按 count，不抽样
        let p = paper(
            vec![
                fixed(1, "radio", "f1", 2000),
                random_part(2, 10, 3, 1000),
                fixed(3, "essay", "a1", 2000),
            ],
            7000,
        );
        let stat = paper_stat(&p);
        assert_eq!(stat.total_count, 5);
        assert_eq!(stat.total_score_x100, 7000);
        assert_eq!(stat.counts.get("radio"), Some(&4));
        assert_eq!(stat.counts.get("essay"), Some(&1));
    }
}
