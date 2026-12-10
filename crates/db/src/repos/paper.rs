//! 试卷与组卷条目仓储，含冻结 / 复制辅助。

use potato_core::sampling::{
    Difficulty, FrozenOption, FrozenPaper, FrozenPart, FrozenQuestion, PartKind, QuestionType,
};
use potato_core::{AppError, AppResult};
use potato_entity::{
    enums::{Difficulty as EntityDifficulty, PartKind as EntityPartKind, QuestionType as EntityQuestionType, RecordStatus},
    paper, paper_part, question, question_option,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, TransactionTrait,
};

use super::{map_err, now_rfc3339, pagination};

#[derive(Debug, Clone, serde::Serialize)]
pub struct PaperWithParts {
    #[serde(flatten)]
    /// 试卷数据。
    pub paper: paper::Model,
    /// 组卷条目列表。
    pub parts: Vec<paper_part::Model>,
}

pub async fn list(
    db: &DatabaseConnection,
    page: u64,
    page_size: u64,
) -> AppResult<(Vec<paper::Model>, u64)> {
    let (page, page_size, _offset) = pagination(page, page_size, 10, &[10, 20, 50]);
    let total = paper::Entity::find().count(db).await.map_err(map_err)?;
    let page = super::clamp_page(page, total, page_size);
    let offset = (page - 1) * page_size;
    let items = paper::Entity::find()
        .order_by_desc(paper::Column::Id)
        .limit(page_size)
        .offset(offset)
        .all(db)
        .await
        .map_err(map_err)?;
    Ok((items, total))
}

pub async fn find_by_id(db: &DatabaseConnection, id: i32) -> AppResult<Option<paper::Model>> {
    paper::Entity::find_by_id(id).one(db).await.map_err(map_err)
}

pub async fn find_with_parts(
    db: &DatabaseConnection,
    id: i32,
) -> AppResult<Option<PaperWithParts>> {
    let Some(p) = find_by_id(db, id).await? else {
        return Ok(None);
    };
    let parts = parts_of(db, id).await?;
    Ok(Some(PaperWithParts {
        paper: p,
        parts,
    }))
}

pub async fn parts_of(db: &DatabaseConnection, paper_id: i32) -> AppResult<Vec<paper_part::Model>> {
    paper_part::Entity::find()
        .filter(paper_part::Column::PaperId.eq(paper_id))
        .order_by_asc(paper_part::Column::Sort)
        .all(db)
        .await
        .map_err(map_err)
}

/// 新建试卷。
pub async fn create(db: &DatabaseConnection, name: &str, total_score_x100: i64) -> AppResult<paper::Model> {
    if name.trim().is_empty() {
        return Err(AppError::BadRequest("试卷名称不能为空".into()));
    }
    if total_score_x100 <= 0 {
        return Err(AppError::BadRequest("总分必须大于 0".into()));
    }
    let active = paper::ActiveModel {
        name: Set(name.trim().to_owned()),
        total_score_x100: Set(total_score_x100),
        shuffle_questions: Set(0),
        shuffle_options: Set(0),
        status: Set(RecordStatus::Enabled),
        created_at: Set(now_rfc3339()),
        ..Default::default()
    };
    active.insert(db).await.map_err(map_err)
}

/// 题型转换为实体枚举。
fn to_entity_question_type(q: QuestionType) -> EntityQuestionType {
    match q {
        QuestionType::Radio => EntityQuestionType::Radio,
        QuestionType::Multiple => EntityQuestionType::Multiple,
        QuestionType::Judge => EntityQuestionType::Judge,
        QuestionType::Essay => EntityQuestionType::Essay,
    }
}

/// 难度转换为实体枚举。
fn to_entity_difficulty(d: Difficulty) -> EntityDifficulty {
    match d {
        Difficulty::Easy => EntityDifficulty::Easy,
        Difficulty::Medium => EntityDifficulty::Medium,
        Difficulty::Hard => EntityDifficulty::Hard,
    }
}

/// 条目类型转换为实体枚举。
fn to_entity_part_kind(k: PartKind) -> EntityPartKind {
    match k {
        PartKind::Fixed => EntityPartKind::Fixed,
        PartKind::Random => EntityPartKind::Random,
        PartKind::Adhoc => EntityPartKind::Adhoc,
    }
}

/// 条目类型从实体枚举转换。
fn from_entity_part_kind(k: EntityPartKind) -> PartKind {
    match k {
        EntityPartKind::Fixed => PartKind::Fixed,
        EntityPartKind::Random => PartKind::Random,
        EntityPartKind::Adhoc => PartKind::Adhoc,
    }
}

/// 题型从实体枚举转换。
fn from_entity_question_type(q: EntityQuestionType) -> QuestionType {
    match q {
        EntityQuestionType::Radio => QuestionType::Radio,
        EntityQuestionType::Multiple => QuestionType::Multiple,
        EntityQuestionType::Judge => QuestionType::Judge,
        EntityQuestionType::Essay => QuestionType::Essay,
    }
}

/// 难度从实体枚举转换。
fn from_entity_difficulty(d: EntityDifficulty) -> Difficulty {
    match d {
        EntityDifficulty::Easy => Difficulty::Easy,
        EntityDifficulty::Medium => Difficulty::Medium,
        EntityDifficulty::Hard => Difficulty::Hard,
    }
}

/// 组卷条目写入 DTO。
#[derive(Debug, Clone)]
pub struct PartInput {
    pub kind: PartKind,
    /// 题目自增 ID。
    pub question_id: Option<i32>,
    /// 自建题快照 JSON 字符串。
    pub adhoc_snapshot: Option<String>,
    /// 分值，单位百分之一分。
    pub score_x100: Option<i64>,
    /// 所属题库自增 ID。
    pub bank_id: Option<i32>,
    /// 题目类型字符串。
    pub question_type: Option<QuestionType>,
    /// 难度字符串。
    pub difficulty: Option<Difficulty>,
    /// 抽取数量。
    pub count: Option<i64>,
    /// 单题分值，单位百分之一分。
    pub per_score_x100: Option<i64>,
    /// 排序序号。
    pub sort: i32,
}

/// 保存试卷（替换全部条目）。`force=false` 时若被非草稿考试引用 → 40902。
// 参数即试卷列本身，拆成结构体会让 api 层多包一层而无可读性收益，故保留扁平签名。
#[allow(clippy::too_many_arguments)]
pub async fn save(
    db: &DatabaseConnection,
    id: i32,
    name: &str,
    total_score_x100: i64,
    shuffle_questions: bool,
    shuffle_options: bool,
    parts: Vec<PartInput>,
    force: bool,
) -> AppResult<PaperWithParts> {
    let model = find_by_id(db, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("试卷 {id} 不存在")))?;
    // 事务外先快速失败，事务内再复核一次，避免检查与写入之间的竞态。
    if !force && super::exam::is_paper_referenced(db, id).await? {
        return Err(AppError::Referenced);
    }
    if name.trim().is_empty() {
        return Err(AppError::BadRequest("试卷名称不能为空".into()));
    }
    if total_score_x100 <= 0 {
        return Err(AppError::BadRequest("总分必须大于 0".into()));
    }
    let txn = db.begin().await.map_err(map_err)?;
    if !force && super::exam::is_paper_referenced(&txn, id).await? {
        return Err(AppError::Referenced);
    }
    let mut active: paper::ActiveModel = model.into();
    active.name = Set(name.trim().to_owned());
    active.total_score_x100 = Set(total_score_x100);
    active.shuffle_questions = Set(if shuffle_questions { 1 } else { 0 });
    active.shuffle_options = Set(if shuffle_options { 1 } else { 0 });
    let p = active.update(&txn).await.map_err(map_err)?;
    paper_part::Entity::delete_many()
        .filter(paper_part::Column::PaperId.eq(id))
        .exec(&txn)
        .await
        .map_err(map_err)?;
    for part in parts {
        let adhoc_snapshot = match part.adhoc_snapshot {
            Some(snapshot) => Some(ensure_adhoc_public_id(&snapshot)?),
            None => None,
        };
        let active = paper_part::ActiveModel {
            paper_id: Set(id),
            kind: Set(to_entity_part_kind(part.kind)),
            question_id: Set(part.question_id),
            adhoc_snapshot: Set(adhoc_snapshot),
            score_x100: Set(part.score_x100),
            bank_id: Set(part.bank_id),
            question_type: Set(part.question_type.map(to_entity_question_type)),
            difficulty: Set(part.difficulty.map(to_entity_difficulty)),
            count: Set(part.count),
            per_score_x100: Set(part.per_score_x100),
            sort: Set(part.sort),
            ..Default::default()
        };
        active.insert(&txn).await.map_err(map_err)?;
    }
    txn.commit().await.map_err(map_err)?;
    let parts = parts_of(db, id).await?;
    Ok(PaperWithParts {
        paper: p,
        parts,
    })
}

/// 删除试卷；被任何考试引用 → 40902。
pub async fn delete(db: &DatabaseConnection, id: i32) -> AppResult<()> {
    if find_by_id(db, id).await?.is_none() {
        return Err(AppError::NotFound(format!("试卷 {id} 不存在")));
    }
    if super::exam::is_paper_referenced(db, id).await? {
        return Err(AppError::Referenced);
    }
    let txn = db.begin().await.map_err(map_err)?;
    paper_part::Entity::delete_many()
        .filter(paper_part::Column::PaperId.eq(id))
        .exec(&txn)
        .await
        .map_err(map_err)?;
    paper::Entity::delete_by_id(id)
        .exec(&txn)
        .await
        .map_err(map_err)?;
    txn.commit().await.map_err(map_err)?;
    Ok(())
}

/// 复制试卷为新试卷（新 id、新条目 id，深拷贝，不带考试引用）。
pub async fn copy(db: &DatabaseConnection, id: i32) -> AppResult<PaperWithParts> {
    let src = find_with_parts(db, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("试卷 {id} 不存在")))?;
    let txn = db.begin().await.map_err(map_err)?;
    let new_paper = paper::ActiveModel {
        name: Set(format!("{}（副本）", src.paper.name)),
        total_score_x100: Set(src.paper.total_score_x100),
        shuffle_questions: Set(src.paper.shuffle_questions),
        shuffle_options: Set(src.paper.shuffle_options),
        status: Set(RecordStatus::Enabled),
        created_at: Set(now_rfc3339()),
        ..Default::default()
    };
    let new_paper = new_paper.insert(&txn).await.map_err(map_err)?;
    for part in src.parts {
        let active = paper_part::ActiveModel {
            paper_id: Set(new_paper.id),
            kind: Set(part.kind),
            question_id: Set(part.question_id),
            adhoc_snapshot: Set(part.adhoc_snapshot),
            score_x100: Set(part.score_x100),
            bank_id: Set(part.bank_id),
            question_type: Set(part.question_type),
            difficulty: Set(part.difficulty),
            count: Set(part.count),
            per_score_x100: Set(part.per_score_x100),
            sort: Set(part.sort),
            ..Default::default()
        };
        active.insert(&txn).await.map_err(map_err)?;
    }
    txn.commit().await.map_err(map_err)?;
    let parts = parts_of(db, new_paper.id).await?;
    Ok(PaperWithParts {
        paper: new_paper,
        parts,
    })
}

// ---- 冻结：paper + parts → FrozenPaper ----

/// 把当前试卷与题库快照冻结为 `FrozenPaper`（发布时调用）。
///
/// 固定题：冻结题目内容、选项、正确答案、解析；分值取 part.score_x100。
/// 自建题：解析 adhoc_snapshot JSON 为 FrozenQuestion。
/// 随机规则：冻结当时的候选池（按 bank_id/type/difficulty 过滤 status=1 的题目）。
pub async fn freeze(db: &DatabaseConnection, paper_id: i32) -> AppResult<FrozenPaper> {
    let p = find_by_id(db, paper_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("试卷 {paper_id} 不存在")))?;
    let parts = parts_of(db, paper_id).await?;
    let mut frozen_parts = Vec::with_capacity(parts.len());
    for part in parts {
        let score = part.score_x100.unwrap_or(0);
        let per_score = part.per_score_x100.unwrap_or(0);
        let count = part.count.unwrap_or(0);
        let mut fp = FrozenPart {
            kind: from_entity_part_kind(part.kind),
            score_x100: score,
            per_score_x100: per_score,
            count,
            bank_id: part.bank_id.map(i64::from),
            question_type: part.question_type.map(from_entity_question_type),
            difficulty: part.difficulty.map(from_entity_difficulty),
            question: None,
            pool: Vec::new(),
            sort: i64::from(part.sort),
        };
        match part.kind.as_str() {
            "fixed" => {
                let qid = part
                    .question_id
                    .ok_or_else(|| AppError::PaperInvalid("固定题缺少 question_id".into()))?;
                fp.question = Some(freeze_question(db, qid, score).await?);
            }
            "adhoc" => {
                let snapshot = part.adhoc_snapshot.as_deref().ok_or_else(|| {
                    AppError::PaperInvalid("自建题缺少 adhoc_snapshot".into())
                })?;
                fp.question = Some(parse_adhoc(snapshot, score)?);
            }
            "random" => {
                let mut q = question::Entity::find().filter(question::Column::Status.eq(1));
                if let Some(bid) = part.bank_id {
                    q = q.filter(question::Column::BankId.eq(bid));
                }
                if let Some(t) = part.question_type {
                    q = q.filter(question::Column::Type.eq(t));
                }
                if let Some(d) = part.difficulty {
                    q = q.filter(question::Column::Difficulty.eq(d));
                }
                let candidates = q
                    .order_by_asc(question::Column::Id)
                    .all(db)
                    .await
                    .map_err(map_err)?;
                for c in candidates {
                    fp.pool.push(freeze_question(db, c.id, per_score).await?);
                }
            }
            other => return Err(AppError::PaperInvalid(format!("非法组卷类型: {other}"))),
        }
        frozen_parts.push(fp);
    }
    Ok(FrozenPaper {
        paper_id: i64::from(p.id),
        name: p.name,
        total_score_x100: p.total_score_x100,
        shuffle_questions: p.shuffle_questions != 0,
        shuffle_options: p.shuffle_options != 0,
        parts: frozen_parts,
    })
}

/// 自建题快照缺少对外标识时补入一个 ULID，保证建卷后标识稳定。
///
/// 快照必须是 JSON 对象；数组 / 标量 / null 等虽然能被 `serde_json` 解析，
/// 但不是合法快照，直接按参数错误拒绝（否则后续取对象会 panic）。
fn ensure_adhoc_public_id(snapshot: &str) -> AppResult<String> {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(snapshot) else {
        return Ok(snapshot.to_owned());
    };
    let empty = value
        .get("public_id")
        .and_then(|v| v.as_str())
        .map(|s| s.is_empty())
        .unwrap_or(true);
    if empty {
        let Some(object) = value.as_object_mut() else {
            return Err(AppError::BadRequest("自建题快照必须是 JSON 对象".into()));
        };
        object.insert("public_id".to_owned(), serde_json::Value::String(super::new_ulid()));
        return Ok(value.to_string());
    }
    Ok(snapshot.to_owned())
}

/// 从题库题目 + 选项生成冻结题快照；题库题目的对外标识来自题目的 public_id 列。
async fn freeze_question(
    db: &DatabaseConnection,
    qid: i32,
    score_x100: i64,
) -> AppResult<FrozenQuestion> {
    let q = question::Entity::find_by_id(qid)
        .one(db)
        .await
        .map_err(map_err)?
        .ok_or_else(|| AppError::PaperInvalid(format!("题目 {qid} 不存在")))?;
    let opts = question_option::Entity::find()
        .filter(question_option::Column::QuestionId.eq(qid))
        .order_by_asc(question_option::Column::Sort)
        .all(db)
        .await
        .map_err(map_err)?;
    let mut answer = Vec::new();
    let mut options = Vec::with_capacity(opts.len());
    for opt in opts {
        if opt.is_correct != 0 {
            answer.push(opt.label.clone());
        }
        options.push(FrozenOption {
            label: opt.label,
            content: opt.content,
            is_correct: opt.is_correct != 0,
        });
    }
    Ok(FrozenQuestion {
        public_id: q.public_id,
        question_id: Some(qid),
        qtype: from_entity_question_type(q.r#type),
        stem: q.stem,
        options,
        answer,
        analysis: q.analysis.unwrap_or_default(),
        score_x100,
        difficulty: from_entity_difficulty(q.difficulty),
    })
}

/// 解析自建题快照 JSON。
fn parse_adhoc(snapshot: &str, score: i64) -> AppResult<FrozenQuestion> {
    #[derive(serde::Deserialize)]
    struct Adhoc {
        #[serde(default)]
        public_id: String,
        #[serde(default)]
        question_id: Option<i32>,
        #[serde(rename = "type", default)]
        qtype: String,
        #[serde(default)]
        stem: String,
        #[serde(default)]
        options: Vec<serde_json::Value>,
        #[serde(default)]
        answer: Vec<String>,
        #[serde(default)]
        analysis: String,
        #[serde(default)]
        difficulty: String,
    }
    let adhoc: Adhoc = serde_json::from_str(snapshot)
        .map_err(|_| AppError::PaperInvalid("自建题快照 JSON 非法".into()))?;
    let mut options = Vec::new();
    for opt in adhoc.options {
        let label = opt.get("label").and_then(|v| v.as_str()).unwrap_or("").to_owned();
        let content = opt.get("content").and_then(|v| v.as_str()).unwrap_or("").to_owned();
        let is_correct = opt
            .get("is_correct")
            .and_then(|v| v.as_bool().or_else(|| v.as_i64().map(|n| n != 0)))
            .unwrap_or(false);
        options.push(FrozenOption {
            label,
            content,
            is_correct,
        });
    }
    let question_id = adhoc.question_id;
    Ok(FrozenQuestion {
        public_id: if adhoc.public_id.is_empty() {
            super::new_ulid()
        } else {
            adhoc.public_id
        },
        question_id,
        qtype: QuestionType::from(adhoc.qtype.as_str()),
        stem: adhoc.stem,
        options,
        answer: adhoc.answer,
        analysis: adhoc.analysis,
        score_x100: score,
        difficulty: Difficulty::from(adhoc.difficulty.as_str()),
    })
}

/// 统计试卷总分（含随机规则，不触发抽样）。
pub async fn stat(db: &DatabaseConnection, id: i32) -> AppResult<potato_core::sampling::PaperStat> {
    let frozen = freeze(db, id).await?;
    Ok(potato_core::sampling::paper_stat(&frozen))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm_migration::MigratorTrait;

    /// 建库并执行迁移。
    async fn test_db() -> DatabaseConnection {
        let conn = sea_orm::Database::connect("sqlite::memory:")
            .await
            .expect("连接内存库");
        potato_migration::Migrator::up(&conn, None)
            .await
            .expect("执行迁移");
        conn
    }

    /// 自建题组卷条目。
    fn adhoc_part(snapshot: &str) -> PartInput {
        PartInput {
            kind: PartKind::Adhoc,
            question_id: None,
            adhoc_snapshot: Some(snapshot.to_owned()),
            score_x100: Some(1000),
            bank_id: None,
            question_type: None,
            difficulty: None,
            count: None,
            per_score_x100: None,
            sort: 1,
        }
    }

    #[test]
    fn ensure_adhoc_public_id_rejects_non_object_snapshots() {
        for snapshot in ["[1,2]", "null", "3", "\"文本\""] {
            let err = ensure_adhoc_public_id(snapshot)
                .expect_err("非对象快照必须返回错误而不是 panic");
            assert_eq!(
                err,
                AppError::BadRequest("自建题快照必须是 JSON 对象".into()),
                "快照 {snapshot} 应报参数错误"
            );
        }
    }

    #[test]
    fn ensure_adhoc_public_id_fills_missing_id_for_object() {
        let out = ensure_adhoc_public_id(r#"{"stem":"自建题题干"}"#).expect("合法对象应通过");
        let value: serde_json::Value = serde_json::from_str(&out).expect("补全后仍是合法 JSON");
        let public_id = value
            .get("public_id")
            .and_then(|v| v.as_str())
            .expect("应补出 public_id");
        assert!(!public_id.is_empty(), "补出的 public_id 不应为空");
        assert_eq!(value["stem"], "自建题题干", "原有字段应保留");
    }

    #[test]
    fn ensure_adhoc_public_id_keeps_existing_id() {
        let snapshot = r#"{"public_id":"01ABC","stem":"题干"}"#;
        let out = ensure_adhoc_public_id(snapshot).expect("合法对象应通过");
        assert_eq!(out, snapshot, "已有序号不应被改写");
    }

    #[tokio::test]
    async fn save_rejects_non_object_adhoc_snapshot() {
        let db = test_db().await;
        let p = create(&db, "快照校验卷", 10000).await.expect("建试卷");

        for snapshot in ["[1,2]", "null", "3"] {
            let err = save(
                &db,
                p.id,
                "快照校验卷",
                10000,
                false,
                false,
                vec![adhoc_part(snapshot)],
                false,
            )
            .await
            .expect_err("非对象自建题快照必须拒绝");
            assert!(
                matches!(err, AppError::BadRequest(_)),
                "快照 {snapshot} 应返回参数错误，实际 {err:?}"
            );
        }
    }

    #[tokio::test]
    async fn save_fills_public_id_for_object_adhoc_snapshot() {
        let db = test_db().await;
        let p = create(&db, "快照补全卷", 10000).await.expect("建试卷");

        let saved = save(
            &db,
            p.id,
            "快照补全卷",
            10000,
            false,
            false,
            vec![adhoc_part(r#"{"stem":"自建题","type":"radio"}"#)],
            false,
        )
        .await
        .expect("合法自建题快照应保存成功");

        let snapshot = saved.parts[0]
            .adhoc_snapshot
            .as_deref()
            .expect("应写入快照");
        let value: serde_json::Value = serde_json::from_str(snapshot).expect("快照是合法 JSON");
        let public_id = value
            .get("public_id")
            .and_then(|v| v.as_str())
            .expect("保存后应补出 public_id");
        assert!(!public_id.is_empty(), "补出的 public_id 不应为空");
    }
}
