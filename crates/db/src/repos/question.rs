//! 题目与选项仓储。

use potato_core::{AppError, AppResult};
use potato_entity::{enums::{Difficulty, QuestionType, RecordStatus}, question, question_option};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, TransactionTrait,
};

use super::{map_err, new_ulid, now_rfc3339, pagination};

/// 题目 + 选项组合视图。
#[derive(Debug, Clone, serde::Serialize)]
pub struct QuestionWithOptions {
    #[serde(flatten)]
    /// question 字段。
    pub question: question::Model,
    /// 选项列表。
    pub options: Vec<question_option::Model>,
}

#[derive(Debug, Clone, Default)]
pub struct QuestionFilter {
    /// 所属题库自增 ID。
    pub bank_id: Option<i32>,
    /// 题目类型。
    pub qtype: Option<QuestionType>,
    /// 难度。
    pub difficulty: Option<Difficulty>,
    /// 搜索关键词。
    pub kw: Option<String>,
}

pub async fn list(
    db: &DatabaseConnection,
    filter: QuestionFilter,
    page: u64,
    page_size: u64,
) -> AppResult<(Vec<QuestionWithOptions>, u64)> {
    let (page, page_size, _offset) = pagination(page, page_size, 10, &[10, 20, 50]);
    let mut q = question::Entity::find();
    if let Some(bank_id) = filter.bank_id {
        q = q.filter(question::Column::BankId.eq(bank_id));
    }
    if let Some(t) = filter.qtype {
        q = q.filter(question::Column::Type.eq(t));
    }
    if let Some(d) = filter.difficulty {
        q = q.filter(question::Column::Difficulty.eq(d));
    }
    if let Some(kw) = filter.kw.as_deref().filter(|s| !s.is_empty()) {
        q = q.filter(question::Column::Stem.contains(kw));
    }

    let total = q.clone().count(db).await.map_err(map_err)?;
    // 页码越界钳制到最后一页
    let page = super::clamp_page(page, total, page_size);
    let offset = (page - 1) * page_size;

    let models = q
        .order_by_asc(question::Column::Id)
        .limit(page_size)
        .offset(offset)
        .all(db)
        .await
        .map_err(map_err)?;

    let mut result = Vec::with_capacity(models.len());
    for m in models {
        let options = options_of(db, m.id).await?;
        result.push(QuestionWithOptions {
            question: m,
            options,
        });
    }
    Ok((result, total))
}

pub async fn find_by_id(
    db: &DatabaseConnection,
    id: i32,
) -> AppResult<Option<QuestionWithOptions>> {
    let Some(q) = question::Entity::find_by_id(id).one(db).await.map_err(map_err)? else {
        return Ok(None);
    };
    let options = options_of(db, id).await?;
    Ok(Some(QuestionWithOptions {
        question: q,
        options,
    }))
}

/// 仅供内部：裸题目模型。
pub async fn find_model_by_id(
    db: &DatabaseConnection,
    id: i32,
) -> AppResult<Option<question::Model>> {
    question::Entity::find_by_id(id).one(db).await.map_err(map_err)
}

pub async fn options_of(
    db: &DatabaseConnection,
    question_id: i32,
) -> AppResult<Vec<question_option::Model>> {
    question_option::Entity::find()
        .filter(question_option::Column::QuestionId.eq(question_id))
        .order_by_asc(question_option::Column::Sort)
        .all(db)
        .await
        .map_err(map_err)
}

/// 新建题目（事务内同时写选项）。
#[derive(Debug, Clone)]
pub struct NewQuestion {
    pub bank_id: i32,
    /// 题目类型字符串。
    pub qtype: QuestionType,
    /// 题干文本。
    pub stem: String,
    /// 分值，单位百分之一分。
    pub score_x100: i64,
    /// 解析文本。
    pub analysis: Option<String>,
    /// 难度字符串。
    pub difficulty: Difficulty,
    /// 选项列表。
    pub options: Vec<NewOption>,
}

#[derive(Debug, Clone)]
pub struct NewOption {
    /// 选项标签。
    pub label: String,
    /// 选项文本内容。
    pub content: String,
    /// 是否为正确答案。
    pub is_correct: bool,
    /// 排序序号。
    pub sort: i32,
}

fn validate_question(new: &NewQuestion) -> AppResult<()> {
    if new.stem.trim().is_empty() {
        return Err(AppError::BadRequest("题干不能为空".into()));
    }
    if new.score_x100 <= 0 {
        return Err(AppError::BadRequest("分值必须大于 0".into()));
    }
    if new.qtype != potato_entity::enums::QuestionType::Essay && new.options.is_empty() {
        return Err(AppError::BadRequest("客观题必须提供选项".into()));
    }
    Ok(())
}

pub async fn create(db: &DatabaseConnection, new: NewQuestion) -> AppResult<QuestionWithOptions> {
    validate_question(&new)?;
    if super::bank::find_by_id(db, new.bank_id).await?.is_none() {
        return Err(AppError::BadRequest(format!("题库 {} 不存在", new.bank_id)));
    }
    let txn = db.begin().await.map_err(map_err)?;
    let q = question::ActiveModel {
        public_id: Set(new_ulid()),
        bank_id: Set(new.bank_id),
        r#type: Set(new.qtype),
        stem: Set(new.stem),
        score_x100: Set(new.score_x100),
        analysis: Set(new.analysis),
        difficulty: Set(new.difficulty),
        status: Set(RecordStatus::Enabled),
        created_at: Set(now_rfc3339()),
        ..Default::default()
    };
    let q = q.insert(&txn).await.map_err(map_err)?;
    for opt in &new.options {
        let active = question_option::ActiveModel {
            question_id: Set(q.id),
            label: Set(opt.label.clone()),
            content: Set(opt.content.clone()),
            is_correct: Set(if opt.is_correct { 1 } else { 0 }),
            sort: Set(opt.sort),
            ..Default::default()
        };
        active.insert(&txn).await.map_err(map_err)?;
    }
    txn.commit().await.map_err(map_err)?;
    let options = options_of(db, q.id).await?;
    Ok(QuestionWithOptions {
        question: q,
        options,
    })
}

/// 更新题目（替换选项）。
pub async fn update(
    db: &DatabaseConnection,
    id: i32,
    new: NewQuestion,
) -> AppResult<QuestionWithOptions> {
    validate_question(&new)?;
    let model = find_model_by_id(db, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("题目 {id} 不存在")))?;
    let txn = db.begin().await.map_err(map_err)?;
    let mut active: question::ActiveModel = model.into();
    active.bank_id = Set(new.bank_id);
    active.r#type = Set(new.qtype);
    active.stem = Set(new.stem);
    active.score_x100 = Set(new.score_x100);
    active.analysis = Set(new.analysis);
    active.difficulty = Set(new.difficulty);
    let q = active.update(&txn).await.map_err(map_err)?;
    question_option::Entity::delete_many()
        .filter(question_option::Column::QuestionId.eq(id))
        .exec(&txn)
        .await
        .map_err(map_err)?;
    for opt in &new.options {
        let active = question_option::ActiveModel {
            question_id: Set(id),
            label: Set(opt.label.clone()),
            content: Set(opt.content.clone()),
            is_correct: Set(if opt.is_correct { 1 } else { 0 }),
            sort: Set(opt.sort),
            ..Default::default()
        };
        active.insert(&txn).await.map_err(map_err)?;
    }
    txn.commit().await.map_err(map_err)?;
    let options = options_of(db, q.id).await?;
    Ok(QuestionWithOptions {
        question: q,
        options,
    })
}

/// 删除题目；检查是否被试卷固定题引用。
pub async fn delete(db: &DatabaseConnection, id: i32) -> AppResult<()> {
    if find_model_by_id(db, id).await?.is_none() {
        return Err(AppError::NotFound(format!("题目 {id} 不存在")));
    }
    let used = paper_part::count_by_question(db, id).await?;
    if used > 0 {
        return Err(AppError::Referenced);
    }
    let txn = db.begin().await.map_err(map_err)?;
    question_option::Entity::delete_many()
        .filter(question_option::Column::QuestionId.eq(id))
        .exec(&txn)
        .await
        .map_err(map_err)?;
    question::Entity::delete_by_id(id)
        .exec(&txn)
        .await
        .map_err(map_err)?;
    txn.commit().await.map_err(map_err)?;
    Ok(())
}

/// 按 ID 列表读取题目及选项，用于导出。
pub async fn list_by_ids(
    db: &DatabaseConnection,
    bank_id: Option<i32>,
) -> AppResult<Vec<QuestionWithOptions>> {
    let mut q = question::Entity::find();
    if let Some(bid) = bank_id {
        q = q.filter(question::Column::BankId.eq(bid));
    }
    let models = q.order_by_asc(question::Column::Id).all(db).await.map_err(map_err)?;
    let mut result = Vec::with_capacity(models.len());
    for m in models {
        let options = options_of(db, m.id).await?;
        result.push(QuestionWithOptions { question: m, options });
    }
    Ok(result)
}

mod paper_part {
    use super::*;
    pub async fn count_by_question(db: &DatabaseConnection, qid: i32) -> AppResult<u64> {
        potato_entity::paper_part::Entity::find()
            .filter(potato_entity::paper_part::Column::QuestionId.eq(qid))
            .count(db)
            .await
            .map_err(map_err)
    }
}
