//! 答卷实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "answer_sheet")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    #[sea_orm(unique)]
    /// 对外标识，26 位 ULID。
    pub public_id: String,
    /// exam_id 字段。
    pub exam_id: i32,
    /// 考生自增 ID。
    pub candidate_id: i32,
    /// 抽题结果与分值快照 JSON
    pub paper_snapshot: String,
    pub started_at: String,
    pub submit_at: Option<String>,
    /// manual / timeout
    pub submit_type: Option<String>,
    pub objective_score_x100: i64,
    pub subjective_score_x100: i64,
    /// 总分，单位百分之一分。
    pub total_score_x100: i64,
    /// NULL 未判完
    pub is_pass: Option<i32>,
    /// in_progress / submitted / pending_grading / graded / score_failed
    pub status: String,
    pub score_attempts: i32,
    pub score_error: Option<String>,
    /// 阅卷完成时间，RFC3339 字符串。
    pub graded_at: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
