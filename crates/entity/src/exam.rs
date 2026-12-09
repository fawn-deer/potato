//! 考试场次实体。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "exam")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    #[sea_orm(unique)]
    pub public_id: String,
    pub name: String,
    pub session_name: String,
    pub paper_id: i32,
    pub earliest_enter_at: String,
    pub latest_enter_at: String,
    pub duration_minutes: i64,
    pub notice: Option<String>,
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
