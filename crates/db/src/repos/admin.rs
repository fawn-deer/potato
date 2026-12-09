//! 管理员与操作日志仓储。

use potato_core::{AppError, AppResult};
use potato_entity::{admin_user, audit_log};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
};

use super::{map_err, now_rfc3339, pagination};

// ---- 管理员 ----

pub async fn get_admin_by_username(
    db: &DatabaseConnection,
    username: &str,
) -> AppResult<Option<admin_user::Model>> {
    admin_user::Entity::find()
        .filter(admin_user::Column::Username.eq(username))
        .one(db)
        .await
        .map_err(map_err)
}

pub async fn get_admin_by_id(
    db: &DatabaseConnection,
    id: i32,
) -> AppResult<Option<admin_user::Model>> {
    admin_user::Entity::find_by_id(id).one(db).await.map_err(map_err)
}

pub async fn list_admins(db: &DatabaseConnection) -> AppResult<Vec<admin_user::Model>> {
    admin_user::Entity::find()
        .order_by_asc(admin_user::Column::Id)
        .all(db)
        .await
        .map_err(map_err)
}

pub async fn create_admin(
    db: &DatabaseConnection,
    username: &str,
    password_hash: &str,
) -> AppResult<admin_user::Model> {
    if username.trim().is_empty() {
        return Err(AppError::BadRequest("用户名不能为空".into()));
    }
    if get_admin_by_username(db, username).await?.is_some() {
        return Err(AppError::Conflict(format!("用户名已存在: {username}")));
    }
    let active = admin_user::ActiveModel {
        username: Set(username.to_owned()),
        password_hash: Set(password_hash.to_owned()),
        status: Set(1),
        created_at: Set(now_rfc3339()),
        ..Default::default()
    };
    active.insert(db).await.map_err(map_err)
}

/// 更新管理员状态 / 可选重置密码。
pub async fn update_admin(
    db: &DatabaseConnection,
    id: i32,
    status: Option<i32>,
    password_hash: Option<&str>,
) -> AppResult<admin_user::Model> {
    let model = get_admin_by_id(db, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("管理员 {id} 不存在")))?;
    let mut active: admin_user::ActiveModel = model.into();
    if let Some(s) = status {
        if s != 0 && s != 1 {
            return Err(AppError::BadRequest("status 只能是 0 或 1".into()));
        }
        active.status = Set(s);
    }
    if let Some(h) = password_hash {
        active.password_hash = Set(h.to_owned());
    }
    active.update(db).await.map_err(map_err)
}

// ---- 操作日志 ----

pub async fn insert_audit(
    db: &DatabaseConnection,
    operator: &str,
    action: &str,
    target: Option<&str>,
    detail: Option<&str>,
    ip: Option<&str>,
) -> AppResult<()> {
    let active = audit_log::ActiveModel {
        operator: Set(operator.to_owned()),
        action: Set(action.to_owned()),
        target: Set(target.map(str::to_owned)),
        detail: Set(detail.map(str::to_owned)),
        ip: Set(ip.map(str::to_owned)),
        created_at: Set(now_rfc3339()),
        ..Default::default()
    };
    active.insert(db).await.map_err(map_err)?;
    Ok(())
}

pub async fn list_audit(
    db: &DatabaseConnection,
    page: u64,
    page_size: u64,
) -> AppResult<(Vec<audit_log::Model>, u64)> {
    let (page, page_size, offset) = pagination(page, page_size, 10, &[10, 20, 50]);
    let total = audit_log::Entity::find().count(db).await.map_err(map_err)?;
    let items = audit_log::Entity::find()
        .order_by_desc(audit_log::Column::Id)
        .limit(page_size)
        .offset(offset)
        .all(db)
        .await
        .map_err(map_err)?;
    let _ = page;
    Ok((items, total))
}
