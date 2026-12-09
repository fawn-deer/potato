//! 试卷组卷条目实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::enums::{Difficulty, PartKind, QuestionType};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "paper_part")]
pub struct Model {
    /// 自增主键。
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 所属试卷自增 ID。
    pub paper_id: i32,
    /// 条目类型。
    pub kind: PartKind,
    /// 固定题自增 ID。
    pub question_id: Option<i32>,
    /// 自建题快照 JSON 字符串。
    pub adhoc_snapshot: Option<String>,
    /// 固定题 / 自建题分值，单位百分之一分。
    pub score_x100: Option<i64>,
    /// 随机规则题库 ID。
    pub bank_id: Option<i32>,
    /// 随机规则题型。
    pub question_type: Option<QuestionType>,
    /// 随机规则难度。
    pub difficulty: Option<Difficulty>,
    /// 随机规则抽取数量。
    pub count: Option<i64>,
    /// 随机规则单题分值，单位百分之一分。
    pub per_score_x100: Option<i64>,
    /// 题序。
    pub sort: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
