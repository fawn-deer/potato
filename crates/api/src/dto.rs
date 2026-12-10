//! 接口层请求与响应结构。
//!
//! 对外结构中的有限取值集合使用枚举，字符串枚举统一序列化为 snake_case。

use potato_core::sampling::MultiScoreStrategy;
use serde::{Deserialize, Serialize};

/// 通用分页查询参数。
#[derive(Debug, Deserialize)]
pub struct PageQuery {
    /// 页码，从 1 开始。
    #[serde(default = "first_page")]
    pub page: u64,
    /// 每页条数。
    #[serde(default)]
    pub page_size: u64,
}

fn first_page() -> u64 {
    1
}

/// 考试状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExamStatusDto {
    /// 草稿。
    Draft,
    /// 已发布。
    Published,
    /// 进行中。
    Ongoing,
    /// 已结束。
    Ended,
    /// 待阅卷。
    PendingGrading,
    /// 已阅卷。
    Graded,
}

impl ExamStatusDto {
    /// 从数据库整数状态转换。
    pub fn from_code(code: i32) -> Self {
        match code {
            1 => ExamStatusDto::Published,
            2 => ExamStatusDto::Ongoing,
            3 => ExamStatusDto::Ended,
            4 => ExamStatusDto::PendingGrading,
            5 => ExamStatusDto::Graded,
            _ => ExamStatusDto::Draft,
        }
    }
    /// 数据库整数状态。
    pub fn code(self) -> i32 {
        match self {
            ExamStatusDto::Draft => 0,
            ExamStatusDto::Published => 1,
            ExamStatusDto::Ongoing => 2,
            ExamStatusDto::Ended => 3,
            ExamStatusDto::PendingGrading => 4,
            ExamStatusDto::Graded => 5,
        }
    }
}

/// 答卷状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetStatusDto {
    /// 作答中。
    InProgress,
    /// 已交卷。
    Submitted,
    /// 待阅卷。
    PendingGrading,
    /// 已出分。
    Graded,
    /// 判分异常。
    ScoreFailed,
}

impl SheetStatusDto {
    /// 从数据库状态字符串转换。
    pub fn parse(s: &str) -> Self {
        match s {
            "submitted" => SheetStatusDto::Submitted,
            "pending_grading" => SheetStatusDto::PendingGrading,
            "graded" => SheetStatusDto::Graded,
            "score_failed" => SheetStatusDto::ScoreFailed,
            _ => SheetStatusDto::InProgress,
        }
    }
    /// 数据库状态字符串。
    pub fn as_str(self) -> &'static str {
        match self {
            SheetStatusDto::InProgress => "in_progress",
            SheetStatusDto::Submitted => "submitted",
            SheetStatusDto::PendingGrading => "pending_grading",
            SheetStatusDto::Graded => "graded",
            SheetStatusDto::ScoreFailed => "score_failed",
        }
    }
}

/// 交卷方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmitTypeDto {
    /// 考生主动交卷。
    Manual,
    /// 超时自动交卷。
    Timeout,
}

impl SubmitTypeDto {
    /// 从数据库字符串转换。
    pub fn parse(s: Option<&str>) -> Option<Self> {
        match s {
            Some("manual") => Some(SubmitTypeDto::Manual),
            Some("timeout") => Some(SubmitTypeDto::Timeout),
            _ => None,
        }
    }
}

/// 管理员启用状态，JSON 中以 0 / 1 表示。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "i32", into = "i32")]
pub enum AdminStatusDto {
    /// 停用。
    Disabled,
    /// 启用。
    Enabled,
}

impl From<i32> for AdminStatusDto {
    fn from(code: i32) -> Self {
        if code == 1 {
            AdminStatusDto::Enabled
        } else {
            AdminStatusDto::Disabled
        }
    }
}

impl AdminStatusDto {
    /// 整数取值。
    pub fn code(self) -> i32 {
        i32::from(self)
    }
}

impl From<AdminStatusDto> for i32 {
    fn from(value: AdminStatusDto) -> Self {
        match value {
            AdminStatusDto::Disabled => 0,
            AdminStatusDto::Enabled => 1,
        }
    }
}

impl Default for AdminStatusDto {
    fn default() -> Self {
        AdminStatusDto::Enabled
    }
}

/// 多选判分策略，空字符串表示跟随全局配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MultiStrategyDto {
    /// 跟随全局配置。
    #[serde(rename = "", alias = "inherit")]
    Inherit,
    /// 少选和错选均不得分。
    NoPartial,
    /// 少选且无错选得一半分值。
    Partial,
}

impl Default for MultiStrategyDto {
    fn default() -> Self {
        MultiStrategyDto::Inherit
    }
}

impl From<MultiStrategyDto> for potato_entity::enums::MultiScoreStrategy {
    fn from(v: MultiStrategyDto) -> Self {
        match v {
            MultiStrategyDto::Inherit => potato_entity::enums::MultiScoreStrategy::NoPartial,
            MultiStrategyDto::NoPartial => potato_entity::enums::MultiScoreStrategy::NoPartial,
            MultiStrategyDto::Partial => potato_entity::enums::MultiScoreStrategy::Partial,
        }
    }
}

impl MultiStrategyDto {
    /// 非空策略的字符串取值；跟随全局时返回空串。
    pub fn as_str(self) -> &'static str {
        match self {
            MultiStrategyDto::Inherit => "",
            MultiStrategyDto::NoPartial => "no_partial",
            MultiStrategyDto::Partial => "partial",
        }
    }
}

/// 阅卷视图模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradingModeDto {
    /// 按考生批阅。
    #[default]
    Person,
    /// 按题目批量批阅。
    Question,
}

impl GradingModeDto {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            GradingModeDto::Person => "person",
            GradingModeDto::Question => "question",
        }
    }
}

/// 成绩及格筛选。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PassFilterDto {
    /// 全部答卷。
    #[default]
    All,
    /// 仅及格。
    Pass,
    /// 仅未及格。
    Fail,
    /// 仅待阅卷。
    Pending,
}

impl PassFilterDto {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            PassFilterDto::All => "all",
            PassFilterDto::Pass => "pass",
            PassFilterDto::Fail => "fail",
            PassFilterDto::Pending => "pending",
        }
    }
}

/// 题目导入结果行。
#[derive(Debug, Serialize)]
pub struct QuestionImportRowDto {
    /// Excel 行号，从 2 开始（第一行为表头）。
    pub line: usize,
    /// 跳过原因；成功导入时为空。
    pub reason: Option<String>,
}

/// 题目导入结果。
#[derive(Debug, Serialize)]
pub struct QuestionImportDto {
    /// 成功导入条数。
    pub imported: usize,
    /// 跳过明细。
    pub skipped: Vec<QuestionImportRowDto>,
}

/// 考试行为事件类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventTypeDto {
    /// 进入考试。
    Enter,
    /// 切换屏幕。
    SwitchScreen,
    /// 退出全屏。
    ExitFullscreen,
    /// 交卷。
    Submit,
    /// 重新进入。
    Resume,
}

impl EventTypeDto {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            EventTypeDto::Enter => "enter",
            EventTypeDto::SwitchScreen => "switch_screen",
            EventTypeDto::ExitFullscreen => "exit_fullscreen",
            EventTypeDto::Submit => "submit",
            EventTypeDto::Resume => "resume",
        }
    }
}

/// 健康检查状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatusDto {
    /// 正常。
    Ok,
    /// 异常。
    Error,
}

impl HealthStatusDto {
    /// 字符串取值。
    pub fn as_str(self) -> &'static str {
        match self {
            HealthStatusDto::Ok => "ok",
            HealthStatusDto::Error => "error",
        }
    }
}

/// 初始化状态。
#[derive(Debug, Serialize)]
pub struct InitStatusDto {
    /// 是否已完成初始化（存在管理员）。
    pub initialized: bool,
}

/// 管理端登录请求。
#[derive(Debug, Deserialize)]
pub struct AdminLoginRequest {
    /// 登录账号。
    pub username: String,
    /// 明文口令。
    pub password: String,
}

/// 创建 / 更新题库请求。
#[derive(Debug, Deserialize)]
pub struct BankRequest {
    /// 题库名称。
    pub name: String,
    /// 题库说明。
    #[serde(default)]
    pub description: Option<String>,
}

/// 管理员请求。
#[derive(Debug, Deserialize)]
pub struct AdminRequest {
    /// 登录账号。
    pub username: String,
    /// 明文口令；更新时可为空表示不重置。
    #[serde(default)]
    pub password: Option<String>,
    /// 启用状态，1 启用 / 0 停用。
    #[serde(default)]
    pub status: AdminStatusDto,
}

/// 系统设置请求。
#[derive(Debug, Deserialize)]
pub struct SettingsRequest {
    /// 系统名称。
    #[serde(default)]
    pub system_name: Option<String>,
    /// 默认及格线，单位百分之一分。
    #[serde(default)]
    pub default_pass_score_x100: Option<i64>,
    /// 多选判分策略。
    #[serde(default)]
    pub multi_score_strategy: Option<MultiScoreStrategy>,
    /// 是否允许考生查分。
    #[serde(default)]
    pub allow_query: Option<bool>,
    /// 切屏提醒阈值。
    #[serde(default)]
    pub switch_warn_threshold: Option<i64>,
}

/// 系统设置响应。
#[derive(Debug, Serialize)]
pub struct SettingsDto {
    /// 系统名称。
    pub system_name: String,
    /// 默认及格线，单位百分之一分。
    pub default_pass_score_x100: i64,
    /// 多选判分策略。
    pub multi_score_strategy: MultiScoreStrategy,
    /// 是否允许考生查分。
    pub allow_query: bool,
    /// 切屏提醒阈值。
    pub switch_warn_threshold: i64,
}

/// 通用 ID 响应。
#[derive(Debug, Serialize)]
pub struct IdDto {
    /// 自增主键。
    pub id: i32,
}

/// 会话响应。
#[derive(Debug, Serialize)]
pub struct SessionDto {
    /// 会话标识。
    pub sid: String,
    /// 管理员显示名。
    pub username: String,
}

/// 名单导入结果。
#[derive(Debug, Serialize)]
pub struct RosterImportDto {
    /// 成功导入条数。
    pub inserted: usize,
    /// 跳过明细，每项为行号与原因。
    pub skipped: Vec<RosterSkipDto>,
}

/// 名单跳过明细。
#[derive(Debug, Serialize)]
pub struct RosterSkipDto {
    /// Excel 行号，从 1 开始。
    pub line: usize,
    /// 跳过原因。
    pub reason: String,
}

/// 手工添加名单请求。
#[derive(Debug, Deserialize)]
pub struct CandidateRequest {
    /// 考生姓名。
    pub name: String,
    /// 考生账号，本场唯一。
    pub account: String,
    /// 企业或部门。
    #[serde(default)]
    pub dept: Option<String>,
}

/// 从历史场次复制名单请求。
#[derive(Debug, Deserialize)]
pub struct CopyCandidatesRequest {
    /// 来源考试自增 ID。
    pub source_exam_id: i32,
}

/// 补考响应。
#[derive(Debug, Serialize)]
pub struct RetakeDto {
    /// 已使用次数。
    pub attempts_used: i32,
}

/// 按人打分条目。
#[derive(Debug, Deserialize)]
pub struct PersonScoreInput {
    /// 逐题答案对外标识。
    pub item_public_id: String,
    /// 得分，单位百分之一分。
    pub score: i64,
    /// 阅卷评语。
    #[serde(default)]
    pub comment: Option<String>,
}

/// 按人提交阅卷请求。
#[derive(Debug, Deserialize)]
pub struct GradeByPersonRequest {
    /// 考生账号。
    pub account: String,
    /// 打分条目列表。
    pub scores: Vec<PersonScoreInput>,
}

/// 按题打分条目。
#[derive(Debug, Deserialize)]
pub struct QuestionScoreInput {
    /// 考生账号。
    pub account: String,
    /// 得分，单位百分之一分。
    pub score: i64,
    /// 阅卷评语。
    #[serde(default)]
    pub comment: Option<String>,
}

/// 按题提交阅卷请求。
#[derive(Debug, Deserialize)]
pub struct GradeByQuestionRequest {
    /// 题目快照的对外标识（`GradingQuestionGroup.public_id`），同一题的多份答卷共用。
    pub question_id: String,
    /// 打分条目列表。
    pub scores: Vec<QuestionScoreInput>,
}

/// 试卷组卷条目请求。
#[derive(Debug, Deserialize)]
pub struct PartRequest {
    /// 条目类型。
    pub kind: potato_core::sampling::PartKind,
    /// 固定题 ID。
    #[serde(default)]
    pub question_id: Option<i32>,
    /// 自建题快照 JSON 字符串。
    #[serde(default)]
    pub adhoc_snapshot: Option<String>,
    /// 固定题 / 自建题分值，单位百分之一分。
    #[serde(default)]
    pub score_x100: Option<i64>,
    /// 随机规则题库 ID。
    #[serde(default)]
    pub bank_id: Option<i32>,
    /// 随机规则题型。
    #[serde(default)]
    pub question_type: Option<potato_core::sampling::QuestionType>,
    /// 随机规则难度。
    #[serde(default)]
    pub difficulty: Option<potato_core::sampling::Difficulty>,
    /// 随机规则抽取数量。
    #[serde(default)]
    pub count: Option<i64>,
    /// 随机规则单题分值，单位百分之一分。
    #[serde(default)]
    pub per_score_x100: Option<i64>,
    /// 题序，从 1 开始。
    pub sort: i32,
}

/// 试卷保存请求。
#[derive(Debug, Deserialize)]
pub struct PaperRequest {
    /// 试卷名称。
    pub name: String,
    /// 卷面总分，单位百分之一分。
    pub total_score_x100: i64,
    /// 是否题目乱序。
    #[serde(default)]
    pub shuffle_questions: bool,
    /// 是否选项乱序。
    #[serde(default)]
    pub shuffle_options: bool,
    /// 组卷条目。
    #[serde(default)]
    pub parts: Vec<PartRequest>,
}

/// 考试保存请求。
#[derive(Debug, Deserialize)]
pub struct ExamRequest {
    /// 考试名称。
    pub name: String,
    /// 场次名称。
    pub session_name: String,
    /// 关联试卷自增 ID。
    pub paper_id: i32,
    /// 最早进入时间，RFC3339。
    pub earliest_enter_at: String,
    /// 最晚进入时间，RFC3339。
    pub latest_enter_at: String,
    /// 考试时长，单位分钟。
    pub duration_minutes: i64,
    /// 补充须知，每行一条。
    #[serde(default)]
    pub notice: Option<String>,
    /// 及格线，单位百分之一分。
    pub pass_score_x100: i64,
    /// 本场统一口令明文；更新时为空表示不重置。
    #[serde(default)]
    pub unified_password: Option<String>,
    /// 多选判分策略，空字符串表示跟随全局。
    #[serde(default)]
    pub multi_score_strategy: MultiStrategyDto,
}

/// 考生端登录请求。
#[derive(Debug, Deserialize)]
pub struct ExamLoginRequest {
    /// 考试对外标识，26 位 ULID。
    pub public_id: String,
    /// 考生账号。
    pub account: String,
    /// 本场统一口令。
    pub password: String,
}

/// 考生端登录响应。
#[derive(Debug, Serialize)]
pub struct ExamLoginDto {
    /// 会话标识。
    pub sid: String,
    /// 答卷对外标识，26 位 ULID；已完成时为 None。
    pub attempt_id: Option<String>,
    /// 是否已完成（已交卷或已出分）。
    pub finished: bool,
}

/// 考生端会话响应。
#[derive(Debug, Serialize)]
pub struct ExamSessionDto {
    /// 考试名称。
    pub exam_name: String,
    /// 场次名称。
    pub session_name: String,
    /// 答卷对外标识。
    pub attempt_id: String,
    /// 剩余秒数。
    pub remaining_seconds: i64,
    /// 答卷状态。
    pub status: SheetStatusDto,
    /// 已保存的逐题作答，键为题目对外标识。
    pub answers: std::collections::HashMap<String, serde_json::Value>,
    /// 切屏次数。
    pub switches: i64,
}

/// 考生端入场响应。
#[derive(Debug, Serialize)]
pub struct EntryDto {
    /// 考试名称。
    pub exam_name: String,
    /// 场次名称。
    pub session_name: String,
    /// 考试时长，单位分钟。
    pub duration_minutes: i64,
    /// 及格线，单位分。
    pub pass_score: f64,
    /// 动态生成的须知条目。
    pub notices: Vec<String>,
    /// 考试当前状态。
    pub status: ExamStatusDto,
}

/// 考生端交卷响应。
#[derive(Debug, Serialize)]
pub struct SubmitDto {
    /// 是否已成功提交。
    pub submitted: bool,
}

/// 考生端答案保存响应。
#[derive(Debug, Serialize)]
pub struct AnswerSavedDto {
    /// 剩余秒数。
    pub remaining_seconds: i64,
}

/// 行为事件请求。
#[derive(Debug, Deserialize)]
pub struct EventRequest {
    /// 事件类型。
    #[serde(rename = "type")]
    pub event_type: EventTypeDto,
    /// 事件补充信息。
    #[serde(default)]
    pub detail: Option<String>,
}

/// 考生端试卷题目：冻结题目安全视图与对应作答项标识。
#[derive(Debug, Serialize)]
pub struct PaperItemDto {
    /// 题目标识，26 位 ULID，用于展示；与作答项标识不同。
    pub public_id: String,
    /// 作答项标识，26 位 ULID；保存答案时 PUT /answers/{item_public_id}。
    pub item_public_id: String,
    /// 题目类型。
    pub qtype: potato_core::sampling::QuestionType,
    /// 题干文本。
    pub stem: String,
    /// 选项安全视图。
    pub options: Vec<potato_core::sampling::PublicOption>,
    /// 题目分值，单位百分之一分。
    pub score_x100: i64,
}

/// 考生端试卷响应。
#[derive(Debug, Serialize)]
pub struct PaperDto {
    /// 逐题快照。
    pub items: Vec<PaperItemDto>,
    /// 是否打乱题目顺序。
    pub shuffle_questions: bool,
}

/// 成绩单响应。
#[derive(Debug, Serialize)]
pub struct ResultDto {
    /// 考生姓名。
    pub name: String,
    /// 场次名称。
    pub session_name: String,
    /// 考试名称。
    pub exam_name: String,
    /// 答卷状态。
    pub status: SheetStatusDto,
    /// 总分，单位分；待阅卷与未开放查询时为 None。
    pub total_score: Option<f64>,
    /// 客观题分，单位分。
    pub objective_score: Option<f64>,
    /// 主观题分，单位分。
    pub subjective_score: Option<f64>,
    /// 及格线，单位分。
    pub pass_score: f64,
    /// 是否及格。
    pub is_pass: Option<bool>,
    /// 开始时间，RFC3339。
    pub started_at: String,
    /// 交卷时间，RFC3339。
    pub submit_at: Option<String>,
    /// 考试用时，单位秒。
    pub duration_seconds: i64,
    /// 交卷方式。
    pub submit_type: Option<SubmitTypeDto>,
    /// 切屏次数。
    pub switches: i64,
    /// 是否开放查分。
    pub allow_query: bool,
    /// 面向考生的提示语。
    pub message: Option<String>,
}

/// 成绩单判分中提示。
pub fn scoring_message() -> String {
    "判分中".to_owned()
}

/// 成绩单待阅卷提示。
pub fn pending_message() -> String {
    "主观题待阅卷".to_owned()
}

/// 成绩单判分异常提示。
pub fn failed_message() -> String {
    "成绩处理中，请联系管理员".to_owned()
}

/// 成绩单未开放查询提示。
pub fn query_closed_message() -> String {
    "未开放查询".to_owned()
}
