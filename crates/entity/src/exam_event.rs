//! 行为记录实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::enums::EventType;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "exam_event")]
pub struct Model {
    /// 自增主键。
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 所属答卷自增 ID。
    pub sheet_id: i32,
    /// 事件类型。
    pub event_type: EventType,
    /// 发生时间，RFC3339 字符串。
    pub occurred_at: String,
    /// 事件补充说明，开放文本。
    pub detail: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
