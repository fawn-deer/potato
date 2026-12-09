//! 后台操作日志实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "audit_log")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    /// 操作人账号。
    pub operator: String,
    /// 操作类型。
    pub action: String,
    /// 操作目标。
    pub target: Option<String>,
    /// 补充说明。
    pub detail: Option<String>,
    /// 来源 IP 地址。
    pub ip: Option<String>,
    /// 创建时间，RFC3339 字符串。
    pub created_at: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
