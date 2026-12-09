//! 系统配置仓储。

use potato_core::AppResult;
use potato_entity::app_setting;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, DatabaseConnection, EntityTrait, QueryFilter,
};

use super::map_err;

/// 读取单个配置；不存在时返回 None。
pub async fn get(db: &DatabaseConnection, key: &str) -> AppResult<Option<String>> {
    let model = app_setting::Entity::find_by_id(key.to_owned())
        .one(db)
        .await
        .map_err(map_err)?;
    Ok(model.map(|m| m.value))
}

/// 读取配置，不存在时返回默认值。
pub async fn get_or(db: &DatabaseConnection, key: &str, default: &str) -> AppResult<String> {
    Ok(get(db, key).await?.unwrap_or_else(|| default.to_owned()))
}

/// 写入 / 覆盖配置。
pub async fn set(db: &DatabaseConnection, key: &str, value: &str) -> AppResult<()> {
    // 先删再插，避免不同数据库的 upsert 方言差异。
    let _ = app_setting::Entity::delete_by_id(key.to_owned())
        .exec(db)
        .await
        .map_err(map_err)?;
    let active = app_setting::ActiveModel {
        key: Set(key.to_owned()),
        value: Set(value.to_owned()),
    };
    active.insert(db).await.map_err(map_err)?;
    Ok(())
}

/// 读取全部配置（键值映射）。
pub async fn all(db: &DatabaseConnection) -> AppResult<Vec<app_setting::Model>> {
    app_setting::Entity::find()
        .all(db)
        .await
        .map_err(map_err)
}
