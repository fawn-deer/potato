//! 考试名单实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::enums::RecordStatus;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "exam_candidate")]
pub struct Model {
    /// 自增主键。
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 所属考试自增 ID。
    pub exam_id: i32,
    /// 考生姓名。
    pub name: String,
    /// 考生账号，本场唯一。
    pub account: String,
    /// 企业或部门。
    pub dept: Option<String>,
    /// 启用状态。
    pub status: RecordStatus,
    /// 允许作答次数上限。
    pub attempt_limit: i32,
    /// 已使用作答次数。
    pub attempts_used: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
