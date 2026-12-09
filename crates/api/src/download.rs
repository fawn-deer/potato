//! 下载响应头构造：中文文件名按 RFC 5987 百分号编码，ASCII 回退名供旧客户端使用。

/// 构造 `Content-Disposition` 头值：ASCII 回退名 + RFC 5987 百分号编码的 UTF-8 文件名。
///
/// 输出形如 `attachment; filename="question-template.xlsx"; filename*=UTF-8''%E9%A2%98...`。
/// HTTP 头只能包含可见 ASCII，非 ASCII 文件名必须放在 `filename*` 中。
pub fn attachment(filename: &str, ascii_fallback: &str) -> String {
    format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_fallback,
        encode_rfc5987(filename)
    )
}

/// 对 UTF-8 字节做 RFC 5987 百分号编码：保留 `A-Z a-z 0-9 - . _ ~`，其余输出大写 `%XX`。
fn encode_rfc5987(value: &str) -> String {
    const UNRESERVED: &[u8] = b"-._~";
    let mut out = String::with_capacity(value.len() * 3);
    for &byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || UNRESERVED.contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_filename_is_encoded() {
        let value = attachment("题目导入模板.xlsx", "question-template.xlsx");
        assert_eq!(
            value,
            "attachment; filename=\"question-template.xlsx\"; filename*=UTF-8''%E9%A2%98%E7%9B%AE%E5%AF%BC%E5%85%A5%E6%A8%A1%E6%9D%BF.xlsx"
        );
        assert!(value.is_ascii());
        assert!(value.contains("filename=\"question-template.xlsx\""));
        assert!(value.contains("filename*=UTF-8''%E9%A2%98"));
    }

    #[test]
    fn quote_in_filename_is_percent_encoded() {
        let value = attachment("成绩导出-期末\".csv", "results.csv");
        assert_eq!(
            value,
            "attachment; filename=\"results.csv\"; filename*=UTF-8''%E6%88%90%E7%BB%A9%E5%AF%BC%E5%87%BA-%E6%9C%9F%E6%9C%AB%22.csv"
        );
        assert!(value.is_ascii());
        // 引号被编码成 %22，不会提前闭合 filename* 值。
        assert!(!value.ends_with('"'));
    }

    #[test]
    fn unreserved_bytes_are_kept() {
        assert_eq!(encode_rfc5987("aZ09-._~"), "aZ09-._~");
        assert_eq!(encode_rfc5987(" "), "%20");
        assert_eq!(encode_rfc5987("/"), "%2F");
    }
}
