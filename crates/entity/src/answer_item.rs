//! 逐题答案实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "answer_item")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    #[sea_orm(unique)]
    /// 对外标识，26 位 ULID。
    pub public_id: String,
    /// 答卷自增 ID。
    pub sheet_id: i32,
    /// 自建题可为空
    pub question_id: Option<i32>,
    /// 题干/选项/分值的当次快照 JSON
    pub question_snapshot: String,
    /// JSON：选项集合或文本
    pub answer: Option<String>,
    pub score_x100: Option<i64>,
    pub is_correct: Option<i32>,
    /// 阅卷管理员自增 ID。
    pub graded_by: Option<i32>,
    /// 阅卷完成时间，RFC3339 字符串。
    pub graded_at: Option<String>,
    /// 阅卷评语。
    pub comment: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
