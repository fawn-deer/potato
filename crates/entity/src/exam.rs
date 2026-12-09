//! 考试场次实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "exam")]
pub struct Model {
    #[sea_orm(primary_key)]
    /// 自增主键。
    pub id: i32,
    #[sea_orm(unique)]
    /// 对外标识，26 位 ULID。
    pub public_id: String,
    /// 名称。
    pub name: String,
    /// 场次名称。
    pub session_name: String,
    /// 试卷自增 ID。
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
    /// argon2，本场统一口令
    pub unified_password_hash: String,
    /// NULL 跟随全局；no_partial / partial
    pub multi_score_strategy: Option<String>,
    /// 发布时冻结的卷面模板 JSON
    pub paper_template: Option<String>,
    /// 0 草稿 1 已发布 2 进行中 3 已结束 4 待阅卷 5 已阅卷
    pub status: i32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
