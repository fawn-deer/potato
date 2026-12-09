//! 题目实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "question")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    /// 所属题库自增 ID。
    pub bank_id: i32,
    /// radio / multiple / judge / essay
    pub r#type: String,
    pub stem: String,
    /// 分数 ×100
    pub score_x100: i64,
    pub analysis: Option<String>,
    /// easy / medium / hard
    pub difficulty: String,
    pub status: i32,
    pub created_at: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
