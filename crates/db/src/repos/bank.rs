//! 题库仓储。

use potato_core::{AppError, AppResult};
use potato_entity::{enums::RecordStatus, question, question_bank};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
};

use super::{map_err, now_rfc3339, pagination};

pub async fn list(
    db: &DatabaseConnection,
    page: u64,
    page_size: u64,
) -> AppResult<(Vec<question_bank::Model>, u64)> {
    // 题库列表固定每页 8 条。
    let (_, page_size, offset) = pagination(page, page_size, 8, &[8]);
    let total = question_bank::Entity::find().count(db).await.map_err(map_err)?;
    let items = question_bank::Entity::find()
        .order_by_asc(question_bank::Column::CreatedAt)
        .order_by_asc(question_bank::Column::Id)
        .limit(page_size)
        .offset(offset)
        .all(db)
        .await
        .map_err(map_err)?;
    Ok((items, total))
}

pub async fn find_by_id(
    db: &DatabaseConnection,
    id: i32,
) -> AppResult<Option<question_bank::Model>> {
    question_bank::Entity::find_by_id(id).one(db).await.map_err(map_err)
}

pub async fn create(
    db: &DatabaseConnection,
    name: &str,
    description: Option<&str>,
) -> AppResult<question_bank::Model> {
    if name.trim().is_empty() {
        return Err(AppError::BadRequest("题库名称不能为空".into()));
    }
    let active = question_bank::ActiveModel {
        name: Set(name.trim().to_owned()),
        description: Set(description.map(str::to_owned)),
        status: Set(RecordStatus::Enabled),
        created_at: Set(now_rfc3339()),
        ..Default::default()
    };
    active.insert(db).await.map_err(map_err)
}

pub async fn update(
    db: &DatabaseConnection,
    id: i32,
    name: &str,
    description: Option<&str>,
) -> AppResult<question_bank::Model> {
    let model = find_by_id(db, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("题库 {id} 不存在")))?;
    if name.trim().is_empty() {
        return Err(AppError::BadRequest("题库名称不能为空".into()));
    }
    let mut active: question_bank::ActiveModel = model.into();
    active.name = Set(name.trim().to_owned());
    active.description = Set(description.map(str::to_owned));
    active.update(db).await.map_err(map_err)
}

/// 删除题库；库内仍有题目 → 40902（资源被引用）。
pub async fn delete(db: &DatabaseConnection, id: i32) -> AppResult<()> {
    if find_by_id(db, id).await?.is_none() {
        return Err(AppError::NotFound(format!("题库 {id} 不存在")));
    }
    let count = question::Entity::find()
        .filter(question::Column::BankId.eq(id))
        .count(db)
        .await
        .map_err(map_err)?;
    if count > 0 {
        return Err(AppError::Referenced);
    }
    question_bank::Entity::delete_by_id(id)
        .exec(db)
        .await
        .map_err(map_err)?;
    Ok(())
}

/// 题库题目数（用于列表展示）。
pub async fn question_count(db: &DatabaseConnection, id: i32) -> AppResult<u64> {
    question::Entity::find()
        .filter(question::Column::BankId.eq(id))
        .count(db)
        .await
        .map_err(map_err)
}
