//! Excel 名单解析与成绩 / 题库导出。

use std::io::Cursor;

use calamine::{open_workbook_from_rs, DataType, Reader, Xlsx};
use potato_core::AppError;
use potato_db::repos::{question::NewQuestion, sheet::RosterRow};
use potato_entity::enums::{Difficulty, QuestionType};

use rust_xlsxwriter::{Workbook, XlsxError};

/// 从 Excel 字节流解析名单。第一行为表头，列依次为姓名 / 账号 / 部门；部门可留空，留空时 dept 为 None。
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

/// 题库 Excel 表头：题型 / 题干 / 选项A / 选项B / 选项C / 选项D / 正确答案 / 分值 / 难度 / 解析。
/// 判断题的选项A / 选项B 填「正确」/「错误」，正确答案填 A 或 B；多选题正确答案用逗号分隔多个字母。
/// 分值单位为分（百分制），导入时乘以 100 存入。
pub const QUESTION_TEMPLATE_HEADERS: &[&str] = &[
    "题型", "题干", "选项A", "选项B", "选项C", "选项D",
    "正确答案", "分值", "难度", "解析",
];

/// 题库 Excel 的一行解析结果；第一行为表头，列顺序与 QUESTION_TEMPLATE_HEADERS 一致。
#[derive(Debug, Clone)]
pub struct QuestionRow {
    /// Excel 行号，从 2 开始。
    pub line: usize,
    /// 解析出的题目；解析失败时为 None。
    pub question: Option<NewQuestion>,
    /// 跳过原因；解析成功时为空。
    pub reason: String,
}

/// 从 Excel 字节流解析题库题目。
pub fn parse_questions(bytes: &[u8], bank_id: i32) -> Result<Vec<QuestionRow>, AppError> {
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
        let line = idx + 1;
        let cell = |i: usize| -> String {
            row.get(i)
                .and_then(|v| v.as_string())
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let qtype_raw = cell(0);
        let stem = cell(1);
        if qtype_raw.is_empty() && stem.is_empty() {
            continue;
        }
        let qtype = match qtype_raw.as_str() {
            "单选题" | "radio" => Some(QuestionType::Radio),
            "多选题" | "multiple" => Some(QuestionType::Multiple),
            "判断题" | "judge" => Some(QuestionType::Judge),
            "主观题" | "essay" => Some(QuestionType::Essay),
            _ => None,
        };
        let Some(qtype) = qtype else {
            rows.push(QuestionRow { line, question: None, reason: format!("未知题型: {qtype_raw}") });
            continue;
        };
        if stem.is_empty() {
            rows.push(QuestionRow { line, question: None, reason: "题干为空".to_owned() });
            continue;
        }
        let answers: Vec<String> = cell(6)
            .split(|c| c == ',' || c == '，' || c == '、' || c == '/')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let score = match cell(7).parse::<f64>() {
            Ok(v) if v > 0.0 => (v * 100.0).round() as i64,
            _ => {
                rows.push(QuestionRow { line, question: None, reason: format!("分值非法: {}", cell(7)) });
                continue;
            }
        };
        let difficulty = match cell(8).as_str() {
            "简单" | "easy" => Difficulty::Easy,
            "中等" | "medium" | "" => Difficulty::Medium,
            "困难" | "hard" => Difficulty::Hard,
            other => {
                rows.push(QuestionRow { line, question: None, reason: format!("难度非法: {other}") });
                continue;
            }
        };
        let labels: &[&str] = if qtype == QuestionType::Judge { &["T", "F"] } else { &["A", "B", "C", "D"] };
        let contents = [cell(2), cell(3), cell(4), cell(5)];
        let mut options = Vec::new();
        for (i, label) in labels.iter().enumerate() {
            if i >= contents.len() {
                break;
            }
            let content = if qtype == QuestionType::Judge {
                if contents[i].is_empty() {
                    if *label == "T" { "正确".to_owned() } else { "错误".to_owned() }
                } else {
                    contents[i].clone()
                }
            } else {
                contents[i].clone()
            };
            if content.is_empty() {
                continue;
            }
            let normalized = if qtype == QuestionType::Judge && (content == "正确" || content == "A") {
                "T".to_owned()
            } else if qtype == QuestionType::Judge && (content == "错误" || content == "B") {
                "F".to_owned()
            } else {
                (*label).to_owned()
            };
            let normalized_answer = answers.iter().any(|a| {
                a == &normalized || a.eq_ignore_ascii_case(label)
                    || (qtype == QuestionType::Judge && ((a == "正确" && normalized == "T") || (a == "错误" && normalized == "F")))
            });
            options.push(potato_db::repos::question::NewOption {
                label: normalized,
                content,
                is_correct: normalized_answer,
                sort: i as i32 + 1,
            });
        }
        if qtype != QuestionType::Essay && options.is_empty() {
            rows.push(QuestionRow { line, question: None, reason: "客观题缺少选项".to_owned() });
            continue;
        }
        rows.push(QuestionRow {
            line,
            question: Some(NewQuestion {
                bank_id,
                qtype,
                stem,
                score_x100: score,
                analysis: {
                    let a = cell(9);
                    if a.is_empty() { None } else { Some(a) }
                },
                difficulty,
                options,
            }),
            reason: String::new(),
        });
    }
    Ok(rows)
}

/// 生成题目导入模板：表头 + 两行示例（单选、判断）。
pub fn question_template() -> Result<Vec<u8>, AppError> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    for (col, header) in QUESTION_TEMPLATE_HEADERS.iter().enumerate() {
        sheet.write_string(0, col as u16, *header).map_err(template_err)?;
    }
    let sample: &[&[&str]] = &[
        &["单选题", "下列哪一项属于防护用品？", "安全帽", "普通帽子", "布帽", "手套", "A", "1", "简单", "安全帽可防止坠物伤害"],
        &["判断题", "进入施工现场必须佩戴安全帽。", "正确", "错误", "", "", "正确", "1", "中等", ""],
    ];
    for (row_idx, row) in sample.iter().enumerate() {
        for (col, value) in row.iter().enumerate() {
            sheet.write_string(row_idx as u32 + 1, col as u16, *value).map_err(template_err)?;
        }
    }
    workbook.save_to_buffer().map_err(template_err)
}

/// 名单导入模板表头：姓名 / 账号 / 部门（选填）。
pub const ROSTER_TEMPLATE_HEADERS: &[&str] = &["姓名", "账号", "部门（选填）"];

/// 生成名单导入模板：表头 + 一行完整示例。
pub fn roster_template() -> Result<Vec<u8>, AppError> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    for (col, header) in ROSTER_TEMPLATE_HEADERS.iter().enumerate() {
        sheet.write_string(0, col as u16, *header).map_err(roster_template_err)?;
    }
    let sample: &[&str] = &["张三", "A001", "生产部"];
    for (col, value) in sample.iter().enumerate() {
        sheet.write_string(1, col as u16, *value).map_err(roster_template_err)?;
    }
    workbook.save_to_buffer().map_err(roster_template_err)
}

fn template_err(e: XlsxError) -> AppError {
    AppError::Internal(format!("生成题目模板失败: {e}"))
}

fn roster_template_err(e: XlsxError) -> AppError {
    AppError::Internal(format!("生成名单模板失败: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_template_contains_headers_and_samples() {
        let bytes = question_template().expect("生成模板");
        assert!(bytes.starts_with(b"PK"), "模板应为 xlsx 压缩包");
        let rows = parse_questions(&bytes, 1).expect("解析模板");
        assert_eq!(rows.len(), 2, "模板含两行示例");
        assert!(rows.iter().all(|r| r.reason.is_empty() && r.question.is_some()));
        let radio = &rows[0].question.as_ref().unwrap();
        assert_eq!(radio.qtype, QuestionType::Radio);
        assert_eq!(radio.score_x100, 100);
        assert_eq!(radio.options.len(), 4);
        assert_eq!(radio.options[0].label, "A");
        assert!(radio.options[0].is_correct);
        let judge = &rows[1].question.as_ref().unwrap();
        assert_eq!(judge.qtype, QuestionType::Judge);
        assert_eq!(judge.score_x100, 100);
        assert_eq!(judge.options.len(), 2);
        assert_eq!(judge.options[0].label, "T");
        assert!(judge.options[0].is_correct);
    }

    #[test]
    fn roster_template_parses_to_one_sample_row() {
        let bytes = roster_template().expect("生成模板");
        assert!(bytes.starts_with(b"PK"), "模板应为 xlsx 压缩包");
        let rows = parse_roster(&bytes).expect("解析模板");
        assert_eq!(rows.len(), 1, "模板含一行示例");
        assert_eq!(rows[0].name, "张三");
        assert_eq!(rows[0].account, "A001");
        assert_eq!(rows[0].dept.as_deref(), Some("生产部"));
    }

    #[test]
    fn roster_template_headers_mark_dept_optional() {
        assert_eq!(ROSTER_TEMPLATE_HEADERS, &["姓名", "账号", "部门（选填）"]);
        let bytes = roster_template().expect("生成模板");
        let cursor = Cursor::new(bytes);
        let mut workbook: Xlsx<_> = open_workbook_from_rs(cursor).expect("打开模板");
        let sheet = workbook.worksheet_range_at(0).expect("工作表").expect("读取工作表");
        let header: Vec<String> = sheet
            .rows()
            .next()
            .expect("表头行")
            .iter()
            .map(|v| v.as_string().unwrap_or_default())
            .collect();
        assert_eq!(header, vec!["姓名", "账号", "部门（选填）"]);
    }

    #[test]
    fn roster_import_without_dept_column_parses() {
        let data: &[&[&str]] = &[
            &["姓名", "账号", "部门（选填）"],
            &["李四", "B002"],
            &["王五", "C003"],
        ];
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        for (r, row) in data.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                let _ = sheet.write_string(r as u32, c as u16, *value);
            }
        }
        let bytes = workbook.save_to_buffer().expect("保存 xlsx");
        let rows = parse_roster(&bytes).expect("解析");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "李四");
        assert_eq!(rows[0].account, "B002");
        assert!(rows[0].dept.is_none());
        assert_eq!(rows[1].name, "王五");
        assert_eq!(rows[1].account, "C003");
        assert!(rows[1].dept.is_none());
    }

    #[test]
    fn question_import_reports_invalid_rows() {
        let invalid: &[&[&str]] = &[
            &["题型", "题干", "选项A", "选项B", "选项C", "选项D", "正确答案", "分值", "难度", "解析"],
            &["未知", "题干", "A", "B", "", "", "", "2", "简单", ""],
            &["单选题", "", "A", "B", "", "", "A", "2", "简单", ""],
        ];
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        for (r, row) in invalid.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                let _ = sheet.write_string(r as u32, c as u16, *value);
            }
        }
        let bytes = workbook.save_to_buffer().expect("保存 xlsx");
        let rows = parse_questions(&bytes, 1).expect("解析");
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.question.is_none() && !r.reason.is_empty()));
    }
}
