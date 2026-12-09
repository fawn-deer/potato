//! 试卷组卷条目实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "paper_part")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    /// 试卷自增 ID。
    pub paper_id: i32,
    /// fixed / random / adhoc
    pub kind: String,
    pub question_id: Option<i32>,
    /// kind=adhoc：题干/选项/答案/分值/解析 JSON
    pub adhoc_snapshot: Option<String>,
    /// fixed / adhoc 的本题分值
    pub score_x100: Option<i64>,
    /// kind=random，空表示全部题库
    pub bank_id: Option<i32>,
    pub question_type: Option<String>,
    /// kind=random，空表示不限
    pub difficulty: Option<String>,
    pub count: Option<i64>,
    pub per_score_x100: Option<i64>,
    /// 排序序号。
    pub sort: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
