//! 管理端：认证、题库、题目、管理员、设置、审计。

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use potato_core::{AppError, AppResult};
use potato_db::repos;
use potato_entity::enums::{AuditAction, Difficulty, QuestionType};
use potato_entity::question_bank;

use crate::dto::{
    AdminLoginRequest, AdminRequest, BankRequest, IdDto, InitStatusDto, PageQuery, QuestionImportDto,
    QuestionImportRowDto, SessionDto, SettingsDto, SettingsRequest,
};
use crate::error::{into_json, ApiResult};
use crate::middleware::Admin;
use crate::state::AppState;

fn first_page() -> u64 {
    1
}

/// 题目筛选查询参数。
#[derive(Debug, Deserialize)]
pub struct QuestionQuery {
    /// 题库 ID。
    #[serde(default)]
    pub bank_id: Option<i32>,
    /// 题型。
    #[serde(default)]
    pub qtype: Option<QuestionType>,
    /// 难度。
    #[serde(default)]
    pub difficulty: Option<Difficulty>,
    /// 关键词。
    #[serde(default)]
    pub kw: Option<String>,
    /// 页码。
    #[serde(default = "first_page")]
    pub page: u64,
    /// 每页条数。
    #[serde(default)]
    pub page_size: u64,
}

fn ulid() -> String {
    potato_db::repos::new_ulid()
}

/// 查询系统是否已完成初始化。
pub async fn init_status(State(state): State<AppState>) -> ApiResult<InitStatusDto> {
    let admins = repos::admin::list_admins(&state.db).await?;
    into_json(InitStatusDto {
        initialized: !admins.is_empty(),
    })
}

/// 首次初始化：创建管理员并建立会话。
pub async fn init(
    State(state): State<AppState>,
    Json(body): Json<AdminRequest>,
) -> ApiResult<SessionDto> {
    if !repos::admin::list_admins(&state.db).await?.is_empty() {
        return Err(AppError::Conflict("系统已完成初始化".into()).into());
    }
    let username = body.username.trim();
    if username.is_empty() {
        return Err(AppError::BadRequest("用户名不能为空".into()).into());
    }
    let password = body
        .password
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("密码不能为空".into()))?;
    let hash = hash_password(&password)?;
    let admin = repos::admin::create_admin(&state.db, username, &hash).await?;
    let sid = ulid();
    let session = crate::state::AdminSession {
        id: admin.id,
        username: admin.username.clone(),
    };
    let ttl = std::time::Duration::from_secs(state.config.security.session_admin_ttl_hours * 3600);
    state.put_admin_session(&sid, &session, ttl).await?;
    let _ = repos::admin::insert_audit(
        &state.db,
        username,
        AuditAction::Other,
        Some("system_init"),
        Some("系统初始化创建首个管理员"),
        None,
    )
    .await;
    into_json(SessionDto {
        sid,
        username: admin.username,
    })
}

/// 管理员登录。
pub async fn login(
    State(state): State<AppState>,
    Json(body): Json<AdminLoginRequest>,
) -> ApiResult<SessionDto> {
    let admin = repos::admin::get_admin_by_username(&state.db, &body.username)
        .await?
        .ok_or_else(|| AppError::Unauthorized)?;
    if admin.status != potato_entity::enums::RecordStatus::Enabled {
        return Err(AppError::Forbidden.into());
    }
    verify_password(&body.password, &admin.password_hash)?;
    let sid = ulid();
    let session = crate::state::AdminSession {
        id: admin.id,
        username: admin.username.clone(),
    };
    let ttl = std::time::Duration::from_secs(state.config.security.session_admin_ttl_hours * 3600);
    state.put_admin_session(&sid, &session, ttl).await?;
    into_json(SessionDto {
        sid,
        username: admin.username,
    })
}

/// 校验 argon2 口令哈希。
pub fn verify_password(password: &str, hash: &str) -> AppResult<()> {
    use argon2::password_hash::{PasswordVerifier, phc::PasswordHash};
    let parsed = PasswordHash::new(hash)
        .map_err(|_| AppError::Internal("口令哈希格式非法".into()))?;
    argon2::Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .map_err(|_| AppError::Unauthorized)
}

/// 生成 argon2 口令哈希。
pub fn hash_password(password: &str) -> AppResult<String> {
    use argon2::password_hash::PasswordHasher;
    argon2::Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("口令哈希失败: {e}")))
}

/// 管理员登出。
pub async fn logout(
    State(state): State<AppState>,
    _admin: Admin,
    headers: axum::http::HeaderMap,
) -> ApiResult<()> {
    if let Some(sid) = headers.get("x-session-id").and_then(|v| v.to_str().ok()) {
        state.del_admin_session(sid).await?;
    }
    Ok(Json(potato_types::ApiEnvelope::ok_empty()))
}

/// 当前管理员信息。
pub async fn me(admin: Admin) -> ApiResult<SessionDto> {
    into_json(SessionDto {
        sid: String::new(),
        username: admin.0.username,
    })
}

/// 题库列表。
pub async fn list_banks(
    State(state): State<AppState>,
    _admin: Admin,
    Query(query): Query<PageQuery>,
) -> ApiResult<potato_types::Page<BankDto>> {
    let (page, page_size, _) = repos::pagination(query.page, query.page_size, 8, &[8]);
    let (items, total) = repos::bank::list(&state.db, query.page, query.page_size).await?;
    let page = repos::clamp_page(page, total, page_size);
    let mut dtos = Vec::with_capacity(items.len());
    for b in items {
        dtos.push(BankDto {
            id: b.id,
            name: b.name,
            description: b.description,
            status: crate::dto::AdminStatusDto::from(b.status.code()),
            question_count: repos::bank::question_count(&state.db, b.id).await?,
        });
    }
    Ok(Json(potato_types::ok(potato_types::Page::new(
        dtos,
        total,
        page,
        page_size,
    ))))
}

/// 题库响应。
#[derive(Debug, serde::Serialize)]
pub struct BankDto {
    /// 自增 ID。
    pub id: i32,
    /// 题库名称。
    pub name: String,
    /// 题库说明。
    pub description: Option<String>,
    /// 启用状态。
    pub status: crate::dto::AdminStatusDto,
    /// 题目数量。
    pub question_count: u64,
}

/// 建题库。
pub async fn create_bank(
    State(state): State<AppState>,
    _admin: Admin,
    Json(body): Json<BankRequest>,
) -> ApiResult<IdDto> {
    let bank = repos::bank::create(&state.db, &body.name, body.description.as_deref()).await?;
    into_json(IdDto { id: bank.id })
}

/// 改题库。
pub async fn update_bank(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
    Json(body): Json<BankRequest>,
) -> ApiResult<IdDto> {
    let bank = repos::bank::update(&state.db, id, &body.name, body.description.as_deref()).await?;
    into_json(IdDto { id: bank.id })
}

/// 删题库。
pub async fn delete_bank(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<()> {
    repos::bank::delete(&state.db, id).await?;
    Ok(Json(potato_types::ApiEnvelope::ok_empty()))
}

/// 题目列表。
pub async fn list_questions(
    State(state): State<AppState>,
    _admin: Admin,
    Query(query): Query<QuestionQuery>,
) -> ApiResult<potato_types::Page<repos::question::QuestionWithOptions>> {
    let filter = repos::question::QuestionFilter {
        bank_id: query.bank_id,
        qtype: query.qtype,
        difficulty: query.difficulty,
        kw: query.kw,
    };
    let (page, page_size, _) = repos::pagination(query.page, query.page_size, 10, &[10, 20, 50]);
    let (items, total) = repos::question::list(&state.db, filter, query.page, query.page_size).await?;
    let page = repos::clamp_page(page, total, page_size);
    Ok(Json(potato_types::ok(potato_types::Page::new(
        items,
        total,
        page,
        page_size,
    ))))
}

/// 新建题目请求。
#[derive(Debug, Deserialize)]
pub struct QuestionRequest {
    /// 题库 ID。
    pub bank_id: i32,
    /// 题型。
    pub qtype: QuestionType,
    /// 题干。
    pub stem: String,
    /// 分值，单位百分之一分。
    pub score_x100: i64,
    /// 解析。
    #[serde(default)]
    pub analysis: Option<String>,
    /// 难度。
    pub difficulty: Difficulty,
    /// 选项列表。
    #[serde(default)]
    pub options: Vec<OptionRequest>,
}

/// 题目选项请求。
#[derive(Debug, Deserialize)]
pub struct OptionRequest {
    /// 选项标签。
    pub label: String,
    /// 选项内容。
    pub content: String,
    /// 是否正确答案。
    pub is_correct: bool,
    /// 排序序号。
    pub sort: i32,
}

fn to_new_question(body: QuestionRequest) -> repos::question::NewQuestion {
    repos::question::NewQuestion {
        bank_id: body.bank_id,
        qtype: body.qtype,
        stem: body.stem,
        score_x100: body.score_x100,
        analysis: body.analysis,
        difficulty: body.difficulty,
        options: body
            .options
            .into_iter()
            .map(|o| repos::question::NewOption {
                label: o.label,
                content: o.content,
                is_correct: o.is_correct,
                sort: o.sort,
            })
            .collect(),
    }
}

/// 新建题目。
pub async fn create_question(
    State(state): State<AppState>,
    _admin: Admin,
    Json(body): Json<QuestionRequest>,
) -> ApiResult<IdDto> {
    let q = repos::question::create(&state.db, to_new_question(body)).await?;
    into_json(IdDto { id: q.question.id })
}

/// 更新题目。
pub async fn update_question(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
    Json(body): Json<QuestionRequest>,
) -> ApiResult<IdDto> {
    let q = repos::question::update(&state.db, id, to_new_question(body)).await?;
    into_json(IdDto { id: q.question.id })
}

/// 删除题目。
pub async fn delete_question(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
) -> ApiResult<()> {
    repos::question::delete(&state.db, id).await?;
    Ok(Json(potato_types::ApiEnvelope::ok_empty()))
}

/// 题库 Excel 导入：请求体为 Excel 原始字节，题库 ID 通过查询参数传入。
pub async fn import_questions(
    State(state): State<AppState>,
    _admin: Admin,
    Query(query): Query<QuestionBankQuery>,
    request: axum::extract::Request,
) -> ApiResult<QuestionImportDto> {
    let bytes = axum::body::to_bytes(request.into_body(), 10 * 1024 * 1024)
        .await
        .map_err(|_| AppError::BadRequest("请求体读取失败".into()))?;
    if repos::bank::find_by_id(&state.db, query.bank_id).await?.is_none() {
        return Err(AppError::BadRequest(format!("题库 {} 不存在", query.bank_id)).into());
    }
    let rows = crate::excel::parse_questions(&bytes, query.bank_id)?;
    let mut imported = 0;
    let mut skipped = Vec::new();
    for row in rows {
        match row.question {
            Some(new) => match repos::question::create(&state.db, new).await {
                Ok(_) => imported += 1,
                Err(e) => skipped.push(QuestionImportRowDto { line: row.line, reason: Some(e.message()) }),
            },
            None => skipped.push(QuestionImportRowDto { line: row.line, reason: Some(row.reason) }),
        }
    }
    into_json(QuestionImportDto { imported, skipped })
}

/// 题库查询参数：导入 / 导出时指定的题库 ID。
#[derive(Debug, Deserialize)]
pub struct QuestionBankQuery {
    /// 题库自增 ID。
    pub bank_id: i32,
}

/// 题库导出：返回带 BOM 的 CSV，列顺序与导入模板一致。
pub async fn export_questions(
    State(state): State<AppState>,
    _admin: Admin,
    Query(query): Query<QuestionBankExportQuery>,
) -> Result<impl axum::response::IntoResponse, crate::error::ApiError> {
    let rows = repos::question::list_by_ids(&state.db, query.bank_id).await?;
    let mut csv = crate::excel::csv_with_bom(
        "题型,题干,选项A,选项B,选项C,选项D,正确答案,分值,难度,解析",
        &[],
    );
    for row in rows {
        let answer = row
            .options
            .iter()
            .filter(|o| o.is_correct != 0)
            .map(|o| o.label.clone())
            .collect::<Vec<_>>()
            .join(",");
        let mut cells = vec![
            row.question.r#type.as_str().to_owned(),
            escape_csv(&row.question.stem),
        ];
        let content = |i: usize| -> String {
            row.options.get(i).map(|o| escape_csv(&o.content)).unwrap_or_default()
        };
        for i in 0..4 {
            cells.push(content(i));
        }
        cells.push(answer);
        cells.push(format!("{:.1}", row.question.score_x100 as f64 / 100.0));
        cells.push(row.question.difficulty.as_str().to_owned());
        cells.push(row.question.analysis.clone().unwrap_or_default());
        csv.push_str(&cells.join(","));
        csv.push('\n');
    }
    let filename = format!("题目导出-{}.csv", query.bank_id.map(|id| id.to_string()).unwrap_or_else(|| "全部".to_owned()));
    let disposition = format!("attachment; filename*=UTF-8''{filename}");
    Ok((
        [
            ("content-type", "text/csv; charset=utf-8".to_owned()),
            ("content-disposition", disposition),
        ],
        csv,
    ))
}

/// 题库导出查询参数；bank_id 为空表示导出全部题库。
#[derive(Debug, Deserialize)]
pub struct QuestionBankExportQuery {
    /// 题库自增 ID。
    #[serde(default)]
    pub bank_id: Option<i32>,
}

fn escape_csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// 下载题目导入 Excel 模板：表头为题型 / 题干 / 选项A / 选项B / 选项C / 选项D / 正确答案 / 分值 / 难度 / 解析，
/// 含单选与判断两行示例。判断题选项填「正确」「错误」，正确答案填 A 或「正确」；多选题正确答案用逗号分隔多个字母；分值单位为分。
pub async fn question_template(
    _admin: Admin,
) -> Result<impl axum::response::IntoResponse, crate::error::ApiError> {
    let bytes = crate::excel::question_template()?;
    let filename = "题目导入模板.xlsx";
    let disposition = format!("attachment; filename*=UTF-8''{filename}");
    Ok((
        [
            ("content-type", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned()),
            ("content-disposition", disposition),
        ],
        bytes,
    ))
}

/// 管理员列表。
pub async fn list_admins(
    State(state): State<AppState>,
    _admin: Admin,
) -> ApiResult<Vec<AdminDto>> {
    let admins = repos::admin::list_admins(&state.db).await?;
    into_json(
        admins
            .into_iter()
            .map(|a| AdminDto {
                id: a.id,
                username: a.username,
                status: crate::dto::AdminStatusDto::from(a.status.code()),
            })
            .collect(),
    )
}

/// 管理员响应。
#[derive(Debug, serde::Serialize)]
pub struct AdminDto {
    /// 自增 ID。
    pub id: i32,
    /// 登录账号。
    pub username: String,
    /// 启用状态。
    pub status: crate::dto::AdminStatusDto,
}

/// 新建管理员。
pub async fn create_admin(
    State(state): State<AppState>,
    _admin: Admin,
    Json(body): Json<AdminRequest>,
) -> ApiResult<IdDto> {
    let hash = hash_password(body.password.as_deref().unwrap_or("admin123"))?;
    let a = repos::admin::create_admin(&state.db, &body.username, &hash).await?;
    into_json(IdDto { id: a.id })
}

/// 更新管理员（启用 / 停用 / 重置密码）。
pub async fn update_admin(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i32>,
    Json(body): Json<AdminRequest>,
) -> ApiResult<IdDto> {
    let hash = match body.password.as_deref().filter(|s| !s.is_empty()) {
        Some(pw) => Some(hash_password(pw)?),
        None => None,
    };
    let a = repos::admin::update_admin(&state.db, id, Some(potato_entity::enums::RecordStatus::from_code(body.status.code())), hash.as_deref()).await?;
    into_json(IdDto { id: a.id })
}

/// 读取系统设置。
pub async fn get_settings(
    State(state): State<AppState>,
    _admin: Admin,
) -> ApiResult<SettingsDto> {
    let system_name = repos::setting::get_or(&state.db, "system_name", "培训考试系统").await?;
    let pass = repos::setting::get_or(&state.db, "default_pass_score_x100", "6000")
        .await?
        .parse::<i64>()
        .unwrap_or(6000);
    let strategy = repos::setting::get_or(&state.db, "multi_score_strategy", "no_partial").await?;
    let allow = repos::setting::get_or(&state.db, "allow_query", "true").await?;
    let threshold = repos::setting::get_or(&state.db, "switch_warn_threshold", "3")
        .await?
        .parse::<i64>()
        .unwrap_or(3);
    into_json(SettingsDto {
        system_name,
        default_pass_score_x100: pass,
        multi_score_strategy: strategy.into(),
        allow_query: allow == "true" || allow == "1",
        switch_warn_threshold: threshold,
    })
}

/// 写入系统设置。
pub async fn put_settings(
    State(state): State<AppState>,
    _admin: Admin,
    Json(body): Json<SettingsRequest>,
) -> ApiResult<SettingsDto> {
    if let Some(v) = body.system_name {
        repos::setting::set(&state.db, "system_name", &v).await?;
    }
    if let Some(v) = body.default_pass_score_x100 {
        repos::setting::set(&state.db, "default_pass_score_x100", &v.to_string()).await?;
    }
    if let Some(v) = body.multi_score_strategy {
        repos::setting::set(&state.db, "multi_score_strategy", v.as_str()).await?;
    }
    if let Some(v) = body.allow_query {
        repos::setting::set(&state.db, "allow_query", if v { "true" } else { "false" }).await?;
    }
    if let Some(v) = body.switch_warn_threshold {
        repos::setting::set(&state.db, "switch_warn_threshold", &v.to_string()).await?;
    }
    get_settings(State(state), _admin).await
}

/// 操作日志查询参数。
#[derive(Debug, Deserialize)]
pub struct AuditQuery {
    /// 页码。
    #[serde(default = "first_page")]
    pub page: u64,
    /// 每页条数。
    #[serde(default)]
    pub page_size: u64,
}

/// 操作日志列表。
pub async fn audit_logs(
    State(state): State<AppState>,
    _admin: Admin,
    Query(query): Query<AuditQuery>,
) -> ApiResult<potato_types::Page<potato_entity::audit_log::Model>> {
    let (page, page_size, _) = repos::pagination(query.page, query.page_size, 10, &[10, 20, 50]);
    let (items, total) = repos::admin::list_audit(&state.db, query.page, query.page_size).await?;
    let page = repos::clamp_page(page, total, page_size);
    Ok(Json(potato_types::ok(potato_types::Page::new(
        items,
        total,
        page,
        page_size,
    ))))
}

/// 题库列表中的单行占位；保留以备扩展。
#[allow(dead_code)]
fn _touch(_b: Option<question_bank::Model>) {}
