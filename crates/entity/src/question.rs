//! 题目实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::enums::{Difficulty, QuestionType, RecordStatus};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "question")]
pub struct Model {
    /// 自增主键。
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 对外标识，26 位 ULID；题目创建时生成，用于卷面快照与考生展示。
    pub public_id: String,
    /// 所属题库自增 ID。
    pub bank_id: i32,
    /// 题目类型。
    pub r#type: QuestionType,
    /// 题干文本。
    pub stem: String,
    /// 分值，单位百分之一分。
    pub score_x100: i64,
    /// 解析文本。
    pub analysis: Option<String>,
    /// 题目难度。
    pub difficulty: Difficulty,
    /// 启用状态。
    pub status: RecordStatus,
    /// 创建时间，RFC3339 字符串。
    pub created_at: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
