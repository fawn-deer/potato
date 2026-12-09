//! 题目选项实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "question_option")]
pub struct Model {
    /// 自增主键。
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 所属题目自增 ID。
    pub question_id: i32,
    /// 选项标签，开放文本。
    pub label: String,
    /// 选项内容，开放文本。
    pub content: String,
    /// 是否为正确选项。
    pub is_correct: i32,
    /// 排序序号。
    pub sort: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
