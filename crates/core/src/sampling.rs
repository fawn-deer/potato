//! 卷面冻结、抽题、统计与安全视图。
//!
//! 抽题以调用方给定的种子做确定性洗牌：同一种子重复抽题结果相同，不同种子顺序不同，
//! 题量与结构只由卷面决定。固定题和自建题的题目内容对所有种子相同。
//! 安全视图剥离答案字段，供下发与预览使用。

use std::collections::HashMap;
use std::fmt;
use std::ops::Deref;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

macro_rules! string_enum {
    ($name:ident, $default:expr) => {
        impl FromStr for $name {
            type Err = AppError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::parse(s).ok_or_else(|| AppError::BadRequest(format!("未知取值: {}", s)))
            }
        }

        impl Default for $name {
            fn default() -> Self {
                $default
            }
        }

        impl From<&str> for $name {
            fn from(s: &str) -> Self {
                Self::parse(s).unwrap_or_default()
            }
        }

        impl From<String> for $name {
            fn from(s: String) -> Self {
                Self::from(s.as_str())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl Deref for $name {
            type Target = str;

            fn deref(&self) -> &str {
                self.as_str()
            }
        }

        impl PartialEq<&str> for $name {
            fn eq(&self, other: &&str) -> bool {
                self.as_str() == *other
            }
        }

        impl PartialEq<String> for $name {
            fn eq(&self, other: &String) -> bool {
                self.as_str() == other.as_str()
            }
        }

        impl PartialEq<$name> for &str {
            fn eq(&self, other: &$name) -> bool {
                *self == other.as_str()
            }
        }
    };
}

/// 题目类型。序列化为 snake_case 字符串。
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum QuestionType {
    /// 单选题。
    #[serde(alias = "single", alias = "single_choice")]
    Radio,
    /// 多选题。
    #[serde(alias = "multi", alias = "checkbox", alias = "multiple_choice")]
    Multiple,
    /// 判断题。
    #[serde(alias = "true_false", alias = "boolean")]
    Judge,
    /// 主观题，不参与自动判分。
    #[serde(alias = "subjective", alias = "text")]
    Essay,
}

impl QuestionType {
    /// 字符串取值，与序列化结果一致。
    pub fn as_str(&self) -> &'static str {
        match self {
            QuestionType::Radio => "radio",
            QuestionType::Multiple => "multiple",
            QuestionType::Judge => "judge",
            QuestionType::Essay => "essay",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "radio" | "single" | "single_choice" => Some(QuestionType::Radio),
            "multiple" | "multi" | "checkbox" | "multiple_choice" => Some(QuestionType::Multiple),
            "judge" | "true_false" | "boolean" => Some(QuestionType::Judge),
            "essay" | "subjective" | "text" => Some(QuestionType::Essay),
            _ => None,
        }
    }
}

string_enum!(QuestionType, QuestionType::Essay);

/// 题目难度。序列化为 snake_case 字符串。
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    /// 简单。
    Easy,
    /// 中等。
    Medium,
    /// 困难。
    Hard,
}

impl Difficulty {
    /// 字符串取值，与序列化结果一致。
    pub fn as_str(&self) -> &'static str {
        match self {
            Difficulty::Easy => "easy",
            Difficulty::Medium => "medium",
            Difficulty::Hard => "hard",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "easy" => Some(Difficulty::Easy),
            "medium" => Some(Difficulty::Medium),
            "hard" => Some(Difficulty::Hard),
            _ => None,
        }
    }
}

string_enum!(Difficulty, Difficulty::Medium);

/// 卷面条目类型。序列化为 snake_case 字符串。
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    /// 固定题，题目内容冻结在条目中。
    Fixed,
    /// 随机规则，从冻结候选池抽取。
    Random,
    /// 自建题，不写入题库。
    Adhoc,
}

impl PartKind {
    /// 字符串取值，与序列化结果一致。
    pub fn as_str(&self) -> &'static str {
        match self {
            PartKind::Fixed => "fixed",
            PartKind::Random => "random",
            PartKind::Adhoc => "adhoc",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fixed" => Some(PartKind::Fixed),
            "random" => Some(PartKind::Random),
            "adhoc" => Some(PartKind::Adhoc),
            _ => None,
        }
    }
}

string_enum!(PartKind, PartKind::Fixed);

/// 多选题判分策略。序列化为 snake_case 字符串。
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum MultiScoreStrategy {
    /// 少选和错选均不得分。
    NoPartial,
    /// 少选且无错选得一半分值，错选不得分。
    Partial,
}

impl MultiScoreStrategy {
    /// 字符串取值，与序列化结果一致。
    pub fn as_str(&self) -> &'static str {
        match self {
            MultiScoreStrategy::NoPartial => "no_partial",
            MultiScoreStrategy::Partial => "partial",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "no_partial" => Some(MultiScoreStrategy::NoPartial),
            "partial" => Some(MultiScoreStrategy::Partial),
            _ => None,
        }
    }
}

string_enum!(MultiScoreStrategy, MultiScoreStrategy::NoPartial);

/// 冻结题目快照，含正确答案与解析，仅用于服务端判分和阅卷。
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenQuestion {
    /// 对外标识，26 位 ULID。
    pub public_id: String,
    /// 题库题目的自增 ID；自建题为空。
    #[serde(default)]
    pub question_id: Option<i32>,
    /// 题目类型。
    pub qtype: QuestionType,
    /// 题干文本。
    pub stem: String,
    /// 选项列表，判断题使用 T / F 标签。
    pub options: Vec<FrozenOption>,
    /// 正确答案的选项标签集合，主观题为空。
    pub answer: Vec<String>,
    /// 答案解析，主观题可为空。
    pub analysis: String,
    /// 题目分值，单位百分之一分。
    pub score_x100: i64,
    /// 题目难度。
    pub difficulty: Difficulty,
}

/// 冻结选项快照。
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenOption {
    /// 选项标签，如 A / B / C / D，判断题为 T / F。
    pub label: String,
    /// 选项文本内容。
    pub content: String,
    /// 是否为正确选项，安全视图中不输出。
    pub is_correct: bool,
}

/// 下发给考生端的题目安全视图，不含答案与解析。
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct PublicQuestion {
    /// 对外标识，26 位 ULID。
    pub public_id: String,
    /// 题目类型。
    pub qtype: QuestionType,
    /// 题干文本。
    pub stem: String,
    /// 选项安全视图列表。
    pub options: Vec<PublicOption>,
    /// 题目分值，单位百分之一分。
    pub score_x100: i64,
}

/// 下发给考生端的选项安全视图，不含正确性标记。
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct PublicOption {
    /// 选项标签。
    pub label: String,
    /// 选项文本内容。
    pub content: String,
}

/// 冻结题转为安全视图，丢弃 answer、is_correct 和 analysis。
pub fn to_public(q: &FrozenQuestion) -> PublicQuestion {
    PublicQuestion {
        public_id: q.public_id.clone(),
        qtype: q.qtype,
        stem: q.stem.clone(),
        options: q
            .options
            .iter()
            .map(|o| PublicOption {
                label: o.label.clone(),
                content: o.content.clone(),
            })
            .collect(),
        score_x100: q.score_x100,
    }
}

/// 卷面预览视图，随机规则以占位描述呈现。
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct PaperPreview {
    /// 按题序排列的预览条目。
    pub items: Vec<PreviewItem>,
    /// 卷面总分，单位百分之一分。
    pub total_score_x100: i64,
}

/// 卷面预览条目。固定题和自建题展示题目安全视图，随机规则只展示抽取参数。
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct PreviewItem {
    /// 条目类型。
    pub kind: PartKind,
    /// 条目起始题号，从 1 开始。
    pub index_from: i64,
    /// 条目结束题号，包含该序号。
    pub index_to: i64,
    /// 题目类型。
    pub qtype: QuestionType,
    /// 单题分值，单位百分之一分。
    pub score_x100: i64,
    /// 固定题和自建题的题目安全视图，随机规则为空。
    pub question: Option<PublicQuestion>,
    /// 随机规则的题库名称，全部题库时为空。
    pub bank_name: Option<String>,
    /// 题目难度限制。
    pub difficulty: Option<Difficulty>,
    /// 随机规则的抽取数量，其余条目为 1。
    pub count: i64,
    /// 随机规则的单题分值，单位百分之一分。
    pub per_score_x100: i64,
    /// 随机规则冻结候选池的题量，其余条目为 0。
    pub pool_size: i64,
}

/// 组卷条目快照。
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenPart {
    /// 条目类型。
    pub kind: PartKind,
    /// 固定题和自建题的单题分值，单位百分之一分。
    pub score_x100: i64,
    /// 随机规则的单题分值，单位百分之一分。
    pub per_score_x100: i64,
    /// 随机规则的抽取数量。
    pub count: i64,
    /// 随机规则限定的题库标识，为空表示全部题库。
    pub bank_id: Option<i64>,
    /// 随机规则限定的题型。
    pub question_type: Option<QuestionType>,
    /// 随机规则限定的难度。
    pub difficulty: Option<Difficulty>,
    /// 固定题和自建题的题目快照。
    pub question: Option<FrozenQuestion>,
    /// 随机规则冻结的候选池。
    pub pool: Vec<FrozenQuestion>,
    /// 条目在卷面中的顺序。
    pub sort: i64,
}

/// 冻结试卷快照。
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenPaper {
    /// 试卷内部标识。
    pub paper_id: i64,
    /// 试卷名称。
    pub name: String,
    /// 卷面总分，单位百分之一分。
    pub total_score_x100: i64,
    /// 是否打乱题目顺序。
    pub shuffle_questions: bool,
    /// 是否打乱每题选项顺序。
    pub shuffle_options: bool,
    /// 按题序排列的组卷条目。
    pub parts: Vec<FrozenPart>,
}

/// 卷面统计结果。
#[derive(Debug, Default)]
pub struct PaperStat {
    /// 各题型的题量，键为题型枚举。
    pub counts: HashMap<QuestionType, i64>,
    /// 卷面总分，单位百分之一分。
    pub total_score_x100: i64,
    /// 卷面总题量。
    pub total_count: i64,
}

/// 确定性伪随机源，使用 FNV-1a 64 位种子和 xorshift64*。
struct DeterministicRng {
    /// 当前内部状态，始终非零。
    state: u64,
}

impl DeterministicRng {
    fn from_seed(seed: &str) -> Self {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in seed.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
        let state = if hash == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            hash
        };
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
    match part.kind {
        PartKind::Random => part.count.max(0) * part.per_score_x100,
        PartKind::Fixed | PartKind::Adhoc => part.score_x100,
    }
}

fn part_count(part: &FrozenPart) -> i64 {
    match part.kind {
        PartKind::Random => part.count.max(0),
        PartKind::Fixed | PartKind::Adhoc => 1,
    }
}

fn part_qtype(part: &FrozenPart) -> QuestionType {
    match part.kind {
        PartKind::Random => part.pool.first().map(|q| q.qtype).unwrap_or_default(),
        PartKind::Fixed | PartKind::Adhoc => {
            part.question.as_ref().map(|q| q.qtype).unwrap_or_default()
        }
    }
}

/// 生成卷面预览，随机规则只返回抽取参数与候选池大小，不触发抽题。
pub fn preview_paper(paper: &FrozenPaper) -> PaperPreview {
    let mut parts: Vec<&FrozenPart> = paper.parts.iter().collect();
    parts.sort_by_key(|p| p.sort);

    let mut items: Vec<PreviewItem> = Vec::new();
    let mut index = 1i64;
    for part in parts {
        match part.kind {
            PartKind::Fixed | PartKind::Adhoc => {
                let qtype = part.question.as_ref().map(|q| q.qtype).unwrap_or_default();
                let question = part.question.as_ref().map(to_public);
                let difficulty = part.difficulty.or_else(|| {
                    part.question
                        .as_ref()
                        .map(|q| q.difficulty)
                        .filter(|d| *d != Difficulty::Medium)
                });
                items.push(PreviewItem {
                    kind: part.kind,
                    index_from: index,
                    index_to: index,
                    qtype,
                    score_x100: part.score_x100,
                    question,
                    bank_name: None,
                    difficulty,
                    count: 1,
                    per_score_x100: part.score_x100,
                    pool_size: 0,
                });
                index += 1;
            }
            PartKind::Random => {
                let qtype = part
                    .question_type
                    .or_else(|| part.pool.first().map(|q| q.qtype))
                    .unwrap_or_default();
                let count = part.count.max(0);
                items.push(PreviewItem {
                    kind: part.kind,
                    index_from: index,
                    index_to: index + count - 1,
                    qtype,
                    score_x100: part.per_score_x100,
                    question: None,
                    bank_name: part.bank_id.map(|id| format!("题库 {}", id)),
                    difficulty: part.difficulty,
                    count,
                    per_score_x100: part.per_score_x100,
                    pool_size: part.pool.len() as i64,
                });
                index += count;
            }
        }
    }

    PaperPreview {
        items,
        total_score_x100: paper.total_score_x100,
    }
}

/// 从冻结卷面抽题，返回按题目顺序排列的快照；种子决定随机部分的洗牌结果。
///
/// 固定题和自建题的分值取条目中的 `score_x100`，随机题的分值取 `per_score_x100`。
/// 题目乱序与选项乱序开关分别作用于最终题目顺序和每题选项顺序。
pub fn sample_paper_with_seed(paper: &FrozenPaper, seed: &str) -> AppResult<Vec<FrozenQuestion>> {
    let mut rng = DeterministicRng::from_seed(seed);
    let mut parts: Vec<&FrozenPart> = paper.parts.iter().collect();
    parts.sort_by_key(|p| p.sort);

    let mut questions: Vec<FrozenQuestion> = Vec::new();
    for part in parts {
        match part.kind {
            PartKind::Random => {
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
            PartKind::Fixed | PartKind::Adhoc => {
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

/// 以考生账号为种子的抽题入口，同一账号重复抽题顺序一致。
///
/// 答卷场景使用 [`sample_paper_with_seed`]，种子由账号与答卷标识组成，
/// 使同一考生的不同答卷顺序不同。
pub fn sample_paper(paper: &FrozenPaper, account: &str) -> AppResult<Vec<FrozenQuestion>> {
    sample_paper_with_seed(paper, account)
}

/// 校验卷面条目、随机池题量和总分；及格线由考试配置持有，不在本结构中。
pub fn validate_paper(paper: &FrozenPaper) -> AppResult<()> {
    if paper.parts.is_empty() {
        return Err(AppError::PaperInvalid("试卷没有任何组卷条目".into()));
    }
    if paper.total_score_x100 <= 0 {
        return Err(AppError::PaperInvalid("试卷总分必须大于 0".into()));
    }

    let mut sum = 0i64;
    for part in &paper.parts {
        match part.kind {
            PartKind::Random => {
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
            PartKind::Fixed | PartKind::Adhoc => {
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

/// 统计各题型题量、总题量和总分；随机规则按抽取数量计入，不执行抽题。
pub fn paper_stat(paper: &FrozenPaper) -> PaperStat {
    let mut stat = PaperStat::default();
    for part in &paper.parts {
        let count = part_count(part);
        stat.counts
            .entry(part_qtype(part))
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

    fn q(qtype: QuestionType, label: &str) -> FrozenQuestion {
        FrozenQuestion {
            public_id: format!("q-{}", label),
            question_id: None,
            qtype,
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
            difficulty: Difficulty::Easy,
        }
    }

    fn fixed(sort: i64, qtype: QuestionType, label: &str, score: i64) -> FrozenPart {
        FrozenPart {
            kind: PartKind::Fixed,
            score_x100: score,
            per_score_x100: 0,
            count: 0,
            bank_id: None,
            question_type: None,
            difficulty: None,
            question: Some(q(qtype, label)),
            pool: vec![],
            sort,
        }
    }

    fn random_part(sort: i64, pool_size: usize, count: i64, per_score: i64) -> FrozenPart {
        FrozenPart {
            kind: PartKind::Random,
            score_x100: 0,
            per_score_x100: per_score,
            count,
            bank_id: None,
            question_type: None,
            difficulty: None,
            question: None,
            pool: (0..pool_size)
                .map(|i| q(QuestionType::Radio, &format!("r{}", i)))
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
    fn same_account_produces_identical_sample() {
        let p = paper(
            vec![
                fixed(1, QuestionType::Radio, "f1", 2000),
                random_part(2, 10, 3, 1000),
                fixed(3, QuestionType::Essay, "a1", 2000),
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
    fn different_accounts_have_same_structure_and_fixed_questions() {
        let p = paper(
            vec![
                fixed(1, QuestionType::Radio, "f1", 2000),
                random_part(2, 10, 3, 1000),
                fixed(3, QuestionType::Essay, "a1", 2000),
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

    /// 四个选项的单选快照，种子差异同时影响题目顺序和选项顺序。
    fn q4(label: &str) -> FrozenQuestion {
        FrozenQuestion {
            public_id: format!("q-{}", label),
            question_id: None,
            qtype: QuestionType::Radio,
            stem: format!("题干 {}", label),
            options: ["A", "B", "C", "D"]
                .iter()
                .map(|l| FrozenOption {
                    label: (*l).to_owned(),
                    content: format!("选项{}{}", l, label),
                    is_correct: *l == "A",
                })
                .collect(),
            answer: vec!["A".into()],
            analysis: "解析".into(),
            score_x100: 1000,
            difficulty: Difficulty::Easy,
        }
    }

    fn shuffle_paper() -> FrozenPaper {
        let mut p = paper(
            (1..=6)
                .map(|i| FrozenPart {
                    kind: PartKind::Fixed,
                    score_x100: 1000,
                    per_score_x100: 0,
                    count: 0,
                    bank_id: None,
                    question_type: None,
                    difficulty: None,
                    question: Some(q4(&format!("f{}", i))),
                    pool: vec![],
                    sort: i,
                })
                .collect(),
            6000,
        );
        p.shuffle_questions = true;
        p.shuffle_options = true;
        p
    }

    fn shape(questions: &[FrozenQuestion]) -> String {
        questions
            .iter()
            .map(|q| {
                let labels: Vec<&str> = q.options.iter().map(|o| o.label.as_str()).collect();
                format!("{}[{}]", q.public_id, labels.join(","))
            })
            .collect::<Vec<_>>()
            .join("|")
    }

    #[test]
    fn different_seeds_change_question_and_option_order() {
        let p = shuffle_paper();
        let a = sample_paper_with_seed(&p, "A001:seed1").unwrap();
        let b = sample_paper_with_seed(&p, "A001:seed2").unwrap();
        assert_eq!(a.len(), 6);
        assert_eq!(b.len(), 6);
        assert_ne!(shape(&a), shape(&b), "不同种子应产生不同顺序");
    }

    #[test]
    fn same_seed_produces_identical_sample() {
        let p = shuffle_paper();
        let a = sample_paper_with_seed(&p, "A001:seed1").unwrap();
        let b = sample_paper_with_seed(&p, "A001:seed1").unwrap();
        assert_eq!(shape(&a), shape(&b));
    }

    #[test]
    fn sample_honors_sort_and_shuffle_switches() {
        let mut p = paper(
            vec![
                fixed(2, QuestionType::Radio, "f2", 1000),
                fixed(1, QuestionType::Radio, "f1", 1000),
            ],
            2000,
        );
        let ordered = sample_paper(&p, "A001").unwrap();
        assert_eq!(ordered[0].stem, "题干 f1");

        p.shuffle_questions = true;
        p.shuffle_options = true;
        let shuffled = sample_paper(&p, "A001").unwrap();
        assert_eq!(shuffled.len(), 2);
        for question in &shuffled {
            assert!(question
                .options
                .iter()
                .any(|o| o.label == "A" && o.is_correct));
            assert_eq!(question.answer, vec!["A".to_string()]);
        }
    }

    #[test]
    fn validate_accepts_consistent_paper_and_rejects_total_mismatch() {
        let p = paper(
            vec![
                fixed(1, QuestionType::Radio, "f1", 2000),
                random_part(2, 5, 2, 1000),
            ],
            4000,
        );
        assert!(validate_paper(&p).is_ok());
        let bad = paper(vec![fixed(1, QuestionType::Radio, "f1", 2000)], 9999);
        assert_eq!(validate_paper(&bad).unwrap_err().code(), 42201);
    }

    #[test]
    fn validate_rejects_short_pool_and_zero_score() {
        let p = paper(vec![random_part(1, 2, 3, 1000)], 3000);
        assert!(validate_paper(&p).is_err());
        let p = paper(vec![fixed(1, QuestionType::Radio, "f1", 0)], 0);
        assert!(validate_paper(&p).is_err());
    }

    #[test]
    fn paper_stat_counts_by_count_without_sampling() {
        let p = paper(
            vec![
                fixed(1, QuestionType::Radio, "f1", 2000),
                random_part(2, 10, 3, 1000),
                fixed(3, QuestionType::Essay, "a1", 2000),
            ],
            7000,
        );
        let stat = paper_stat(&p);
        assert_eq!(stat.total_count, 5);
        assert_eq!(stat.total_score_x100, 7000);
        assert_eq!(stat.counts.get(&QuestionType::Radio), Some(&4));
        assert_eq!(stat.counts.get(&QuestionType::Essay), Some(&1));
    }

    #[test]
    fn to_public_strips_all_answer_fields() {
        let mut original = q(QuestionType::Multiple, "q1");
        original.answer = vec!["A".into(), "C".into()];
        original.analysis = "机密解析".into();
        original.options[0].is_correct = true;
        let public = to_public(&original);
        assert_eq!(public.public_id, original.public_id);
        assert_eq!(public.qtype, QuestionType::Multiple);
        assert_eq!(public.stem, original.stem);
        assert_eq!(public.score_x100, original.score_x100);
        assert_eq!(public.options.len(), original.options.len());
        let json = serde_json::to_string(&public).unwrap();
        assert!(!json.contains("is_correct"));
        assert!(!json.contains("answer"));
        assert!(!json.contains("analysis"));
        assert!(!json.contains("机密解析"));
    }

    #[test]
    fn preview_random_items_have_no_question_or_answers() {
        let mut fixed_q = q(QuestionType::Radio, "f1");
        fixed_q.answer = vec!["A".into()];
        fixed_q.analysis = "解析".into();
        let fixed_part = FrozenPart {
            kind: PartKind::Fixed,
            score_x100: 2000,
            per_score_x100: 0,
            count: 0,
            bank_id: None,
            question_type: None,
            difficulty: None,
            question: Some(fixed_q),
            pool: vec![],
            sort: 1,
        };
        let random_part = FrozenPart {
            kind: PartKind::Random,
            score_x100: 0,
            per_score_x100: 1000,
            count: 3,
            bank_id: Some(7),
            question_type: Some(QuestionType::Radio),
            difficulty: Some(Difficulty::Medium),
            question: None,
            pool: vec![
                q(QuestionType::Radio, "r1"),
                q(QuestionType::Radio, "r2"),
                q(QuestionType::Radio, "r3"),
            ],
            sort: 2,
        };
        let p = paper(vec![fixed_part, random_part], 5000);
        let preview = preview_paper(&p);
        assert_eq!(preview.total_score_x100, 5000);
        assert_eq!(preview.items.len(), 2);

        assert_eq!(preview.items[0].kind, "fixed");
        assert_eq!(preview.items[0].index_from, 1);
        assert_eq!(preview.items[0].index_to, 1);
        assert!(preview.items[0].question.is_some());

        let item = &preview.items[1];
        assert_eq!(item.kind, "random");
        assert_eq!(item.question, None);
        assert_eq!(item.index_from, 2);
        assert_eq!(item.index_to, 4);
        assert_eq!(item.count, 3);
        assert_eq!(item.per_score_x100, 1000);
        assert_eq!(item.pool_size, 3);
        assert_eq!(item.bank_name.as_deref(), Some("题库 7"));
        assert_eq!(item.difficulty.as_deref(), Some("medium"));
        let json = serde_json::to_string(&preview).unwrap();
        assert!(!json.contains("analysis"));
        assert!(!json.contains("is_correct"));
    }

    #[test]
    fn string_enums_serialize_as_snake_case_and_round_trip() {
        assert_eq!(
            serde_json::to_string(&QuestionType::Multiple).unwrap(),
            "\"multiple\""
        );
        assert_eq!(
            serde_json::to_string(&Difficulty::Medium).unwrap(),
            "\"medium\""
        );
        assert_eq!(
            serde_json::to_string(&PartKind::Random).unwrap(),
            "\"random\""
        );
        assert_eq!(
            serde_json::to_string(&MultiScoreStrategy::NoPartial).unwrap(),
            "\"no_partial\""
        );
        let parsed: QuestionType = "single_choice".parse().unwrap();
        assert_eq!(parsed, QuestionType::Radio);
        assert!("unknown".parse::<QuestionType>().is_err());
    }
}
