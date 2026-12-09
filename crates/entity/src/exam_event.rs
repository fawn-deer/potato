//! 行为记录实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "exam_event")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    /// 答卷自增 ID。
    pub sheet_id: i32,
    /// enter / switch_screen / exit_fullscreen / submit / resume
    pub event_type: String,
    pub occurred_at: String,
    pub detail: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
