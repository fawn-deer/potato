//! 系统配置仓储。
//!
//! 配置项以键值对存于 `app_setting` 表，缺失或取值非法时回落默认值；
//! 数据库查询本身失败时向上返回错误。

use potato_core::AppResult;
use potato_entity::app_setting;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, DatabaseConnection, EntityTrait,
};

use super::map_err;

/// 系统名称默认值。
pub const DEFAULT_SYSTEM_NAME: &str = "培训考试系统";
/// 默认及格线（单位百分之一分）默认值。
pub const DEFAULT_PASS_SCORE_X100: i64 = 6000;
/// 多选判分策略默认值。
pub const DEFAULT_MULTI_SCORE_STRATEGY: &str = "no_partial";
/// 是否允许考生查分的默认值。
pub const DEFAULT_ALLOW_QUERY: bool = true;
/// 切屏提醒阈值默认值。
pub const DEFAULT_SWITCH_WARN_THRESHOLD: i64 = 3;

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

/// 读取字符串配置；缺失时返回默认值。
async fn get_str(db: &DatabaseConnection, key: &str, default: &str) -> AppResult<String> {
    Ok(get(db, key).await?.unwrap_or_else(|| default.to_owned()))
}

/// 读取整数配置；缺失或解析失败时返回默认值。
async fn get_i64(db: &DatabaseConnection, key: &str, default: i64) -> AppResult<i64> {
    Ok(get(db, key)
        .await?
        .and_then(|v| v.trim().parse::<i64>().ok())
        .unwrap_or(default))
}

/// 读取布尔配置；缺失或取值非法时返回默认值。
async fn get_bool(db: &DatabaseConnection, key: &str, default: bool) -> AppResult<bool> {
    let parsed = get(db, key).await?.and_then(|v| match v.trim() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    });
    Ok(parsed.unwrap_or(default))
}

/// 系统名称。
pub async fn get_system_name(db: &DatabaseConnection) -> AppResult<String> {
    get_str(db, "system_name", DEFAULT_SYSTEM_NAME).await
}

/// 默认及格线（单位百分之一分）。
pub async fn get_default_pass_score_x100(db: &DatabaseConnection) -> AppResult<i64> {
    get_i64(db, "default_pass_score_x100", DEFAULT_PASS_SCORE_X100).await
}

/// 多选题判分策略：no_partial / partial；缺失或非法时回落 no_partial。
pub async fn get_multi_score_strategy(db: &DatabaseConnection) -> AppResult<String> {
    let raw = get_str(db, "multi_score_strategy", DEFAULT_MULTI_SCORE_STRATEGY).await?;
    Ok(match raw.trim() {
        "partial" => "partial".to_owned(),
        "no_partial" => "no_partial".to_owned(),
        _ => DEFAULT_MULTI_SCORE_STRATEGY.to_owned(),
    })
}

/// 是否允许考生查询成绩。
pub async fn get_allow_query(db: &DatabaseConnection) -> AppResult<bool> {
    get_bool(db, "allow_query", DEFAULT_ALLOW_QUERY).await
}

/// 切屏提醒的触发次数阈值。
pub async fn get_switch_warn_threshold(db: &DatabaseConnection) -> AppResult<i64> {
    get_i64(db, "switch_warn_threshold", DEFAULT_SWITCH_WARN_THRESHOLD).await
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
