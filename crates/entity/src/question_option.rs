//! 题目选项实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "question_option")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    /// 题目自增 ID。
    pub question_id: i32,
    /// A / B / C / D；判断题固定 T / F
    pub label: String,
    pub content: String,
    pub is_correct: i32,
    /// 排序序号。
    pub sort: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
