//! 仓储查询层（Spec §5.2 / §6）。
//!
//! 全部函数均为自由函数，接收 `&DatabaseConnection`（或事务），
//! 领域错误统一转成 `AppError`。api 层只调用本模块，不直接写 SQL。

use sea_orm::DatabaseConnection;

pub mod admin;
pub mod bank;
pub mod exam;
pub mod paper;
pub mod question;
pub mod setting;
pub mod sheet;

/// 通用工具：把sea-orm错误转为 AppError。
pub(crate) fn map_err(e: sea_orm::DbErr) -> potato_core::AppError {
    potato_core::AppError::Internal(format!("数据库错误: {e}"))
}

/// 当前 UTC 时间的 RFC3339 字符串。
pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// 解析 RFC3339 字符串；解析失败按参数错误处理。
pub fn parse_rfc3339(s: &str) -> potato_core::AppResult<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .map_err(|_| potato_core::AppError::Internal(format!("时间格式错误: {s}")))
}

/// 生成 26 位 ULID。
pub fn new_ulid() -> String {
    ulid::Ulid::new().to_string()
}

/// 校验字符串是否为 26 位 ULID（考生端入口参数防伪造）。
pub fn is_valid_ulid(s: &str) -> bool {
    ulid::Ulid::from_string(s).is_ok()
}

/// 校验并解析整数 ID（管理端路径参数）。
pub fn parse_id(s: &str) -> potato_core::AppResult<i32> {
    s.parse::<i32>()
        .map_err(|_| potato_core::AppError::BadRequest(format!("非法 ID: {s}")))
}

/// 将 `page`/`page_size` 规整化并计算 OFFSET。
/// `allowed_sizes` 为空表示不限制。越界页码由调用方钳制。
pub fn pagination(
    page: u64,
    page_size: u64,
    default_size: u64,
    allowed_sizes: &[u64],
) -> (u64, u64, u64) {
    let page = page.max(1);
    let mut page_size = if page_size == 0 { default_size } else { page_size };
    if !allowed_sizes.is_empty() && !allowed_sizes.contains(&page_size) {
        page_size = default_size;
    }
    let offset = (page - 1) * page_size;
    (page, page_size, offset)
}

/// 钳制页码到最后一页（总数变化后保证当前页有数据或回退）。
pub fn clamp_page(page: u64, total: u64, page_size: u64) -> u64 {
    if page_size == 0 {
        return 1;
    }
    let last = total.div_ceil(page_size).max(1);
    page.min(last)
}

/// 校验连接可用性（供 healthz / readyz）。
pub async fn check_connection(db: &DatabaseConnection) -> potato_core::AppResult<()> {
    use sea_orm::{ConnectionTrait, Statement};
    let backend = db.get_database_backend();
    db.execute(Statement::from_string(backend, "SELECT 1".to_owned()))
        .await
        .map_err(map_err)?;
    Ok(())
}
