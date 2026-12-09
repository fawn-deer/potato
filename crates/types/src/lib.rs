//! 公共 DTO 与响应信封。

use serde::Serialize;

/// 统一响应信封：{ code, message, data }
#[derive(Debug, Clone, Serialize)]
pub struct ApiEnvelope<T> {
    pub code: i32,
    pub message: String,
    pub data: Option<T>,
}

impl<T> ApiEnvelope<T> {
    pub fn ok(data: T) -> Self {
        Self { code: 0, message: "ok".into(), data: Some(data) }
    }
    /// 成功但无数据
    pub fn ok_empty() -> Self {
        Self { code: 0, message: "ok".into(), data: None }
    }
}

/// 自由函数入口（契约 §2.7 指定形态，api agent 按此调用）
pub fn ok<T>(data: T) -> ApiEnvelope<T> {
    ApiEnvelope::ok(data)
}

/// 错误信封（data 为空）
pub fn err(code: i32, message: &str) -> ApiEnvelope<()> {
    ApiEnvelope { code, message: message.into(), data: None }
}

/// 统一分页结果
#[derive(Debug, Clone, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: u64,
    pub page: u64,
    pub page_size: u64,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, total: u64, page: u64, page_size: u64) -> Self {
        Self { items, total, page, page_size }
    }
    /// 总页数（向上取整），至少 1
    pub fn total_pages(&self) -> u64 {
        if self.page_size == 0 { return 1; }
        self.total.div_ceil(self.page_size).max(1)
    }
}
