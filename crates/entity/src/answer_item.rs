//! 逐题答案实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "answer_item")]
pub struct Model {
    /// 自增主键。
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 对外标识，26 位 ULID。
    #[sea_orm(unique)]
    pub public_id: String,
    /// 所属答卷自增 ID。
    pub sheet_id: i32,
    /// 题库题目自增 ID，自建题为空。
    pub question_id: Option<i32>,
    /// 题目快照 JSON 字符串。
    pub question_snapshot: String,
    /// 考生作答，开放文本或 JSON 字符串。
    pub answer: Option<String>,
    /// 得分，单位百分之一分。
    pub score_x100: Option<i64>,
    /// 是否正确。
    pub is_correct: Option<i32>,
    /// 阅卷管理员自增 ID。
    pub graded_by: Option<i32>,
    /// 阅卷时间，RFC3339 字符串。
    pub graded_at: Option<String>,
    /// 阅卷评语，开放文本。
    pub comment: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
