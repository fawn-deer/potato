//! 答卷实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::enums::{SheetStatus, SubmitType};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "answer_sheet")]
pub struct Model {
    /// 自增主键。
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 对外标识，26 位 ULID。
    #[sea_orm(unique)]
    pub public_id: String,
    /// 所属考试自增 ID。
    pub exam_id: i32,
    /// 考生自增 ID。
    pub candidate_id: i32,
    /// 卷面抽题快照 JSON 字符串。
    pub paper_snapshot: String,
    /// 开始时间，RFC3339 字符串。
    pub started_at: String,
    /// 交卷时间，RFC3339 字符串。
    pub submit_at: Option<String>,
    /// 交卷方式。
    pub submit_type: Option<SubmitType>,
    /// 客观题得分，单位百分之一分。
    pub objective_score_x100: i64,
    /// 主观题得分，单位百分之一分。
    pub subjective_score_x100: i64,
    /// 总分，单位百分之一分。
    pub total_score_x100: i64,
    /// 是否及格。
    pub is_pass: Option<i32>,
    /// 答卷状态。
    pub status: SheetStatus,
    /// 判分尝试次数。
    pub score_attempts: i32,
    /// 判分错误说明。
    pub score_error: Option<String>,
    /// 阅卷完成时间，RFC3339 字符串。
    pub graded_at: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
