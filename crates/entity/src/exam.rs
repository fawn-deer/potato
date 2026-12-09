//! 考试场次实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::enums::{ExamStatus, MultiScoreStrategy};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "exam")]
pub struct Model {
    /// 自增主键。
    #[sea_orm(primary_key)]
    pub id: i32,
    /// 对外标识，26 位 ULID。
    #[sea_orm(unique)]
    pub public_id: String,
    /// 考试名称。
    pub name: String,
    /// 场次名称。
    pub session_name: String,
    /// 关联试卷自增 ID。
    pub paper_id: i32,
    /// 最早进入时间，RFC3339 字符串。
    pub earliest_enter_at: String,
    /// 最晚进入时间，RFC3339 字符串。
    pub latest_enter_at: String,
    /// 考试时长，单位分钟。
    pub duration_minutes: i64,
    /// 补充说明文本。
    pub notice: Option<String>,
    /// 及格线，单位百分之一分。
    pub pass_score_x100: i64,
    /// 本场统一口令 argon2 哈希。
    pub unified_password_hash: String,
    /// 多选判分策略，空表示跟随全局。
    pub multi_score_strategy: Option<MultiScoreStrategy>,
    /// 冻结卷面模板 JSON 字符串。
    pub paper_template: Option<String>,
    /// 考试状态。
    pub status: ExamStatus,
    /// 创建时间，RFC3339 字符串。
    pub created_at: String,
    /// 更新时间，RFC3339 字符串。
    pub updated_at: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
