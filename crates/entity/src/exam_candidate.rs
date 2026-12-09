//! 考试名单实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "exam_candidate")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    /// exam_id 字段。
    pub exam_id: i32,
    /// 名称。
    pub name: String,
    /// 考生账号。
    pub account: String,
    /// 企业或部门。
    pub dept: Option<String>,
    /// 状态。
    pub status: i32,
    /// 允许作答次数上限。
    pub attempt_limit: i32,
    /// 已使用作答次数。
    pub attempts_used: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
