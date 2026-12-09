//! Excel 名单解析与成绩 / 题库导出。

use std::io::Cursor;

use calamine::{open_workbook_from_rs, DataType, Reader, Xlsx};
use potato_core::AppError;
use potato_db::repos::sheet::RosterRow;

/// 从 Excel 字节流解析名单。第一行为表头，列依次为姓名 / 账号 / 部门。
pub fn parse_roster(bytes: &[u8]) -> Result<Vec<RosterRow>, AppError> {
    let cursor = Cursor::new(bytes.to_vec());
    let mut workbook: Xlsx<_> = open_workbook_from_rs(cursor)
        .map_err(|e| AppError::BadRequest(format!("Excel 解析失败: {e}")))?;
    let sheet = workbook
        .worksheet_range_at(0)
        .ok_or_else(|| AppError::BadRequest("Excel 无工作表".into()))?
        .map_err(|e| AppError::BadRequest(format!("Excel 读取失败: {e}")))?;
    let mut rows = Vec::new();
    for (idx, row) in sheet.rows().enumerate() {
        if idx == 0 {
            continue;
        }
        let cell = |i: usize| -> String {
            row.get(i)
                .and_then(|v| v.as_string())
                .unwrap_or_default()
        };
        let name = cell(0);
        let account = cell(1);
        let dept = {
            let d = cell(2);
            if d.is_empty() { None } else { Some(d) }
        };
        if name.is_empty() && account.is_empty() {
            continue;
        }
        rows.push(RosterRow {
            name,
            account,
            dept,
        });
    }
    Ok(rows)
}

/// 生成带 BOM 的 CSV 内容。
pub fn csv_with_bom(header: &str, lines: &[String]) -> String {
    let mut out = String::from("\u{feff}");
    out.push_str(header);
    out.push('\n');
    for line in lines {
        out.push_str(line);
        out.push('\n');
    }
    out
}
