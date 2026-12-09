//! 试卷实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "paper")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    /// 名称。
    pub name: String,
    /// 总分，单位百分之一分。
    pub total_score_x100: i64,
    /// 题目是否乱序。
    pub shuffle_questions: i32,
    /// 选项是否乱序。
    pub shuffle_options: i32,
    /// 状态。
    pub status: i32,
    /// 创建时间，RFC3339 字符串。
    pub created_at: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
