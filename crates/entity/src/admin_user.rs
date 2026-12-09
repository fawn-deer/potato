//! 管理员表实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "admin_user")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    #[sea_orm(unique)]
    /// 登录账号。
    pub username: String,
    /// argon2 口令哈希。
    pub password_hash: String,
    /// 状态。
    pub status: i32,
    /// 创建时间，RFC3339 字符串。
    pub created_at: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
