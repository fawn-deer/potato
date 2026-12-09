//! 数据列枚举：用 sea-orm `DeriveActiveEnum` 映射到数据库列。
//!
//! 各枚举的 JSON 表示与数据库取值一致；字符串枚举使用 snake_case。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

/// 记录启用状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[serde(from = "i32", into = "i32")]
#[sea_orm(rs_type = "i32", db_type = "Integer")]
pub enum RecordStatus {
    /// 停用。
    #[sea_orm(num_value = 0)]
    Disabled = 0,
    /// 启用。
    #[sea_orm(num_value = 1)]
    Enabled = 1,
}

impl From<i32> for RecordStatus {
    fn from(code: i32) -> Self {
        RecordStatus::from_code(code)
    }
}

impl From<RecordStatus> for i32 {
    fn from(value: RecordStatus) -> Self {
        value.code()
    }
}

impl RecordStatus {
    /// 整数取值。
    pub fn code(self) -> i32 {
        self as i32
    }
    /// 由整数转换，其它取值视为停用。
    pub fn from_code(code: i32) -> Self {
        if code == 1 { RecordStatus::Enabled } else { RecordStatus::Disabled }
    }
}

/// 考试状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[serde(from = "i32", into = "i32")]
#[sea_orm(rs_type = "i32", db_type = "Integer")]
pub enum ExamStatus {
    /// 草稿。
    #[sea_orm(num_value = 0)]
    Draft = 0,
    /// 已发布。
    #[sea_orm(num_value = 1)]
    Published = 1,
    /// 进行中。
    #[sea_orm(num_value = 2)]
    Ongoing = 2,
    /// 已结束。
    #[sea_orm(num_value = 3)]
    Ended = 3,
    /// 待阅卷。
    #[sea_orm(num_value = 4)]
    PendingGrading = 4,
    /// 已阅卷。
    #[sea_orm(num_value = 5)]
    Graded = 5,
}

impl From<i32> for ExamStatus {
    fn from(code: i32) -> Self {
        ExamStatus::from_code(code)
    }
}

impl From<ExamStatus> for i32 {
    fn from(value: ExamStatus) -> Self {
        value.code()
    }
}

impl ExamStatus {
    /// 整数取值。
    pub fn code(self) -> i32 {
        self as i32
    }
    /// 由整数转换，未知取值视为草稿。
    pub fn from_code(code: i32) -> Self {
        match code {
            1 => ExamStatus::Published,
            2 => ExamStatus::Ongoing,
            3 => ExamStatus::Ended,
            4 => ExamStatus::PendingGrading,
            5 => ExamStatus::Graded,
            _ => ExamStatus::Draft,
        }
    }
}

/// 题目类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "String(StringLen::None)")]
pub enum QuestionType {
    /// 单选题。
    #[sea_orm(string_value = "radio")]
    Radio,
    /// 多选题。
    #[sea_orm(string_value = "multiple")]
    Multiple,
    /// 判断题。
    #[sea_orm(string_value = "judge")]
    Judge,
    /// 主观题。
    #[sea_orm(string_value = "essay")]
    Essay,
}

impl QuestionType {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            QuestionType::Radio => "radio",
            QuestionType::Multiple => "multiple",
            QuestionType::Judge => "judge",
            QuestionType::Essay => "essay",
        }
    }
    /// 由字符串转换，未知取值视为主观题。
    pub fn parse(s: &str) -> Self {
        match s {
            "radio" => QuestionType::Radio,
            "multiple" => QuestionType::Multiple,
            "judge" => QuestionType::Judge,
            _ => QuestionType::Essay,
        }
    }
}

/// 题目难度。
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "String(StringLen::None)")]
pub enum Difficulty {
    /// 简单。
    #[sea_orm(string_value = "easy")]
    Easy,
    /// 中等。
    #[sea_orm(string_value = "medium")]
    Medium,
    /// 困难。
    #[sea_orm(string_value = "hard")]
    Hard,
}

impl Difficulty {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            Difficulty::Easy => "easy",
            Difficulty::Medium => "medium",
            Difficulty::Hard => "hard",
        }
    }
    /// 由字符串转换，未知取值视为中等。
    pub fn parse(s: &str) -> Self {
        match s {
            "easy" => Difficulty::Easy,
            "hard" => Difficulty::Hard,
            _ => Difficulty::Medium,
        }
    }
}

/// 组卷条目类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "String(StringLen::None)")]
pub enum PartKind {
    /// 固定题。
    #[sea_orm(string_value = "fixed")]
    Fixed,
    /// 随机规则。
    #[sea_orm(string_value = "random")]
    Random,
    /// 自建题。
    #[sea_orm(string_value = "adhoc")]
    Adhoc,
}

impl PartKind {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            PartKind::Fixed => "fixed",
            PartKind::Random => "random",
            PartKind::Adhoc => "adhoc",
        }
    }
    /// 由字符串转换，未知取值视为固定题。
    pub fn parse(s: &str) -> Self {
        match s {
            "random" => PartKind::Random,
            "adhoc" => PartKind::Adhoc,
            _ => PartKind::Fixed,
        }
    }
}

/// 答卷状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "String(StringLen::None)")]
pub enum SheetStatus {
    /// 作答中。
    #[sea_orm(string_value = "in_progress")]
    InProgress,
    /// 已交卷。
    #[sea_orm(string_value = "submitted")]
    Submitted,
    /// 待阅卷。
    #[sea_orm(string_value = "pending_grading")]
    PendingGrading,
    /// 已出分。
    #[sea_orm(string_value = "graded")]
    Graded,
    /// 判分异常。
    #[sea_orm(string_value = "score_failed")]
    ScoreFailed,
}

impl SheetStatus {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            SheetStatus::InProgress => "in_progress",
            SheetStatus::Submitted => "submitted",
            SheetStatus::PendingGrading => "pending_grading",
            SheetStatus::Graded => "graded",
            SheetStatus::ScoreFailed => "score_failed",
        }
    }
    /// 由字符串转换，未知取值视为作答中。
    pub fn parse(s: &str) -> Self {
        match s {
            "submitted" => SheetStatus::Submitted,
            "pending_grading" => SheetStatus::PendingGrading,
            "graded" => SheetStatus::Graded,
            "score_failed" => SheetStatus::ScoreFailed,
            _ => SheetStatus::InProgress,
        }
    }
}

/// 交卷方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "String(StringLen::None)")]
pub enum SubmitType {
    /// 考生主动交卷。
    #[sea_orm(string_value = "manual")]
    Manual,
    /// 超时自动交卷。
    #[sea_orm(string_value = "timeout")]
    Timeout,
}

impl SubmitType {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            SubmitType::Manual => "manual",
            SubmitType::Timeout => "timeout",
        }
    }
    /// 由字符串转换，未知取值视为主动交卷。
    pub fn parse(s: &str) -> Self {
        if s == "timeout" { SubmitType::Timeout } else { SubmitType::Manual }
    }
}

/// 多选判分策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "String(StringLen::None)")]
pub enum MultiScoreStrategy {
    /// 少选和错选均不得分。
    #[sea_orm(string_value = "no_partial")]
    NoPartial,
    /// 少选且无错选得一半分值。
    #[sea_orm(string_value = "partial")]
    Partial,
}

impl MultiScoreStrategy {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            MultiScoreStrategy::NoPartial => "no_partial",
            MultiScoreStrategy::Partial => "partial",
        }
    }
}

/// 考试行为事件类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "String(StringLen::None)")]
pub enum EventType {
    /// 进入考试。
    #[sea_orm(string_value = "enter")]
    Enter,
    /// 切换屏幕。
    #[sea_orm(string_value = "switch_screen")]
    SwitchScreen,
    /// 退出全屏。
    #[sea_orm(string_value = "exit_fullscreen")]
    ExitFullscreen,
    /// 交卷。
    #[sea_orm(string_value = "submit")]
    Submit,
    /// 重新进入。
    #[sea_orm(string_value = "resume")]
    Resume,
}

impl EventType {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            EventType::Enter => "enter",
            EventType::SwitchScreen => "switch_screen",
            EventType::ExitFullscreen => "exit_fullscreen",
            EventType::Submit => "submit",
            EventType::Resume => "resume",
        }
    }
    /// 由字符串转换，未知取值视为进入考试。
    pub fn parse(s: &str) -> Self {
        match s {
            "switch_screen" => EventType::SwitchScreen,
            "exit_fullscreen" => EventType::ExitFullscreen,
            "submit" => EventType::Submit,
            "resume" => EventType::Resume,
            _ => EventType::Enter,
        }
    }
}

/// 后台操作类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "String(StringLen::None)")]
pub enum AuditAction {
    /// 登录。
    #[sea_orm(string_value = "login")]
    Login,
    /// 登出。
    #[sea_orm(string_value = "logout")]
    Logout,
    /// 发布考试。
    #[sea_orm(string_value = "publish_exam")]
    PublishExam,
    /// 结束考试。
    #[sea_orm(string_value = "close_exam")]
    CloseExam,
    /// 提交阅卷。
    #[sea_orm(string_value = "submit_grading")]
    SubmitGrading,
    /// 批量阅卷。
    #[sea_orm(string_value = "batch_grading")]
    BatchGrading,
    /// 其它操作。
    #[sea_orm(string_value = "other")]
    Other,
}

impl AuditAction {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            AuditAction::Login => "login",
            AuditAction::Logout => "logout",
            AuditAction::PublishExam => "publish_exam",
            AuditAction::CloseExam => "close_exam",
            AuditAction::SubmitGrading => "submit_grading",
            AuditAction::BatchGrading => "batch_grading",
            AuditAction::Other => "other",
        }
    }
    /// 由字符串转换，未知取值视为其它操作。
    pub fn parse(s: &str) -> Self {
        match s {
            "login" => AuditAction::Login,
            "logout" => AuditAction::Logout,
            "publish_exam" => AuditAction::PublishExam,
            "close_exam" => AuditAction::CloseExam,
            "submit_grading" => AuditAction::SubmitGrading,
            "batch_grading" => AuditAction::BatchGrading,
            _ => AuditAction::Other,
        }
    }
}
