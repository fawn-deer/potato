//! 从 Rust 配置结构生成 deploy/config.schema.json 与 deploy/config.example.toml。
//!
//! 两个文件都以 `AppConfig` 经 schemars 生成的 schema 为唯一数据源：
//! - `config.schema.json`：原始 JSON Schema；
//! - `config.example.toml`：全注释配置模板，说明取 `description`、默认值取 `default`、
//!   枚举取 `enum`，输出确定性（字段顺序固定，重复运行内容一致）。

use std::fs;
use std::path::{Path, PathBuf};

use potato_api::config::AppConfig;
use schemars::generate::SchemaSettings;
use serde_json::{json, Map, Value};

const SCHEMA_OUTPUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../deploy/config.schema.json");
const EXAMPLE_OUTPUT: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../deploy/config.example.toml");
const SCHEMA_ID: &str = "https://example.com/potato/config.schema.json";
const TITLE: &str = "potato 考试系统配置";
const DESCRIPTION: &str = "config.toml 经 TOML 解析后对应的 JSON 结构；字段含义与默认值与之一致。";

/// 模板里的节顺序（与 AppConfig 字段一致，便于阅读）。
const SECTION_ORDER: [&str; 6] = ["server", "mode", "database", "redis", "security", "log"];

/// 注释正文宽度（`# ` 前缀占 2 列，总宽 ≤ 100）。
const COMMENT_WIDTH: usize = 94;

/// 这些字符不允许出现在行首（避免中文标点被折到下一行开头）。
const NO_LINE_START: &str = "。，、；：？！）】》」』,.;:?!)]}>%";

fn main() -> anyhow::Result<()> {
    let mut schema = SchemaSettings::draft2020_12()
        .with(|settings| settings.inline_subschemas = true)
        .into_generator()
        .into_root_schema_for::<AppConfig>();

    schema.insert("$id".to_owned(), json!(SCHEMA_ID));
    schema.insert("title".to_owned(), json!(TITLE));
    schema.insert("description".to_owned(), json!(DESCRIPTION));
    schema.insert("required".to_owned(), json!([]));

    let schema_text = format!("{}\n", serde_json::to_string_pretty(&schema)?);
    let value = serde_json::to_value(&schema)?;
    let example_text = render_example(&value);

    // 两个输出一起写：先都落到临时文件，全部成功后再 rename，
    // 避免「只更新了一个」导致 justfile 的时间戳判断失准。
    write_outputs(&[
        (Path::new(SCHEMA_OUTPUT), schema_text),
        (Path::new(EXAMPLE_OUTPUT), example_text),
    ])?;
    Ok(())
}

fn write_outputs(outputs: &[(&Path, String)]) -> anyhow::Result<()> {
    let mut staged: Vec<(&Path, PathBuf)> = Vec::with_capacity(outputs.len());
    for (path, content) in outputs {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp-write");
        if let Err(error) = fs::write(&tmp, content) {
            for (_, stale) in &staged {
                let _ = fs::remove_file(stale);
            }
            let _ = fs::remove_file(&tmp);
            return Err(error.into());
        }
        staged.push((*path, tmp));
    }
    for (path, tmp) in &staged {
        fs::rename(tmp, path)?;
        println!("已写入 {}", path.display());
    }
    Ok(())
}
// ---------- 全注释模板 ----------

fn render_example(schema: &Value) -> String {
    let mut lines: Vec<String> = vec![
        "#:schema config.schema.json".to_owned(),
        "# potato 配置模板（全注释版）".to_owned(),
        "# 由 crates/api/src/bin/gen_schema.rs 从 AppConfig 的 schema 生成，请勿手工编辑；".to_owned(),
        "# 重新生成：just schema".to_owned(),
        "#".to_owned(),
        "# 本文件所有配置项默认都被注释，取消注释即覆盖内置默认值；未出现的字段使用内置默认值。"
            .to_owned(),
        "# 配置只来自 TOML 文件（启动时的第一个命令行参数），不读取环境变量；".to_owned(),
        "# 唯一例外是日志级别 RUST_LOG（未设置时为 info）。".to_owned(),
        "#".to_owned(),
        "# 用法：按需取消注释并修改，然后 ./server config.toml；不传参数则使用内置默认值。"
            .to_owned(),
        "# 首行 #:schema 指向同目录的 config.schema.json，编辑器（TOML 插件 / taplo LSP）".to_owned(),
        "# 可据此提供自动补全、悬浮说明与校验；移动文件时请一并带上 schema。".to_owned(),
    ];

    let properties = schema
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    for section in ordered_sections(&properties) {
        let spec = &properties[&section];
        lines.push(String::new());
        lines.push(format!("# {}", "-".repeat(72)));
        if let Some(description) = spec.get("description").and_then(Value::as_str) {
            comment_lines(description, &mut lines);
        }
        lines.push(format!("[{section}]"));

        let fields = spec
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for (key, field) in &fields {
            lines.push(String::new());
            if let Some(description) = field.get("description").and_then(Value::as_str) {
                comment_lines(description, &mut lines);
            }
            lines.push(default_hint(field));
            lines.extend(extra_hints(field));
            lines.push(assignment_example(field, key));
        }
    }

    lines.push(String::new());
    lines.join("\n")
}

fn ordered_sections(properties: &Map<String, Value>) -> Vec<String> {
    let mut sections: Vec<String> = SECTION_ORDER
        .iter()
        .filter(|name| properties.contains_key(**name))
        .map(|name| (*name).to_owned())
        .collect();
    sections.extend(
        properties
            .keys()
            .filter(|name| !SECTION_ORDER.contains(&name.as_str()))
            .cloned(),
    );
    sections
}

/// 把说明文字渲染成注释行：`description` 里的换行视为段落/列表分隔。
fn comment_lines(text: &str, out: &mut Vec<String>) {
    for raw in text.split('\n') {
        let raw = raw.trim();
        if raw.is_empty() {
            out.push("#".to_owned());
            continue;
        }
        for line in wrap_text(raw, COMMENT_WIDTH) {
            out.push(format!("# {line}").trim_end().to_owned());
        }
    }
}

fn default_hint(spec: &Value) -> String {
    if is_nullable(spec) && has_unset_default(spec) {
        return "# 默认: 不设置".to_owned();
    }
    let rendered_default = spec.get("default");
    if let Some(values) = spec.get("enum").and_then(Value::as_array) {
        let head = match rendered_default {
            Some(value) => toml_string(value.as_str().unwrap_or_default()),
            None => "不设置".to_owned(),
        };
        let options = values
            .iter()
            .map(render_value)
            .collect::<Vec<_>>()
            .join(" / ");
        return format!("# 默认: {head}；可选值: {options}");
    }
    match rendered_default {
        None => "# 默认: 不设置".to_owned(),
        Some(Value::String(text)) if text.is_empty() => "# 默认: \"\"（空，未设置）".to_owned(),
        Some(value) => format!("# 默认: {}", render_value(value)),
    }
}

fn extra_hints(spec: &Value) -> Vec<String> {
    let mut hints = Vec::new();
    if spec.get("enum").is_some() && spec.get("default").is_none() {
        let values = spec
            .get("enum")
            .and_then(Value::as_array)
            .map(|values| values.iter().map(render_value).collect::<Vec<_>>().join(" / "))
            .unwrap_or_default();
        hints.push(format!("# 可选值: {values}"));
    }
    match (
        spec.get("minimum").and_then(Value::as_f64),
        spec.get("maximum").and_then(Value::as_f64),
    ) {
        (Some(min), Some(max)) => hints.push(format!("# 取值范围: {min} - {max}")),
        (Some(min), None) => hints.push(format!("# 取值范围: >= {min}")),
        (None, Some(max)) => hints.push(format!("# 取值范围: <= {max}")),
        (None, None) => {}
    }
    if let Some(examples) = spec.get("examples").and_then(Value::as_array) {
        if !examples.is_empty() {
            let joined = examples
                .iter()
                .map(render_value)
                .collect::<Vec<_>>()
                .join("，");
            hints.push(format!("# 示例: {joined}"));
        }
    }
    hints
}

/// 注释掉的赋值行；可空字段默认不设置时给一个示例值。
fn assignment_example(spec: &Value, key: &str) -> String {
    let value = if is_nullable(spec) && has_unset_default(spec) {
        example_value(spec)
    } else if let Some(first) = spec.get("enum").and_then(|e| e.as_array()).and_then(|e| e.first())
    {
        first.clone()
    } else {
        spec.get("default").cloned().unwrap_or_else(|| example_value(spec))
    };
    format!("# {key} = {}", render_value(&value))
}

fn example_value(spec: &Value) -> Value {
    let kind = match spec.get("type") {
        Some(Value::String(kind)) => kind.as_str(),
        Some(Value::Array(kinds)) => kinds
            .iter()
            .filter_map(Value::as_str)
            .find(|kind| *kind != "null")
            .unwrap_or("string"),
        _ => "string",
    };
    match kind {
        "integer" | "number" => spec
            .get("minimum")
            .cloned()
            .unwrap_or_else(|| json!(0)),
        "boolean" => json!(false),
        "array" => json!([]),
        _ => json!(""),
    }
}

fn has_unset_default(spec: &Value) -> bool {
    matches!(spec.get("default"), None | Some(Value::Null))
}

fn is_nullable(spec: &Value) -> bool {
    match spec.get("type") {
        Some(Value::String(kind)) => kind == "null",
        Some(Value::Array(kinds)) => kinds.iter().any(|kind| kind.as_str() == Some("null")),
        _ => false,
    }
}

fn render_value(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => toml_string(text),
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(render_value).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(_) => "{}".to_owned(),
    }
}

/// TOML basic string：JSON 转义与 TOML 兼容（`\"`、`\\`、`\n`、`\t`、`\uXXXX`）。
fn toml_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| format!("\"{}\"", text.replace('"', "\\\"")))
}

// ---------- 折行 ----------

fn display_width(text: &str) -> usize {
    text.chars()
        .map(|ch| if is_wide(ch) { 2 } else { 1 })
        .sum()
}

fn is_wide(ch: char) -> bool {
    matches!(ch as u32,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x20000..=0x3FFFD)
}

fn is_word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(
            ch,
            '_' | '-'
                | '.'
                | '/'
                | ':'
                | '?'
                | '='
                | '&'
                | '%'
                | '#'
                | '+'
                | '@'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | '"'
                | '\''
                | '`'
                | ','
                | ';'
                | '!'
                | '*'
                | '~'
                | '^'
                | '$'
                | '|'
                | '\\'
        )
}

/// ASCII 连续片段算一个词（不硬断），其余字符（含中文）逐个成 token。
fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    for ch in text.chars() {
        if is_word_char(ch) {
            word.push(ch);
        } else {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
            tokens.push(ch.to_string());
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    tokens
}

fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut current_width = 0usize;
    let mut pending_space = false;

    for token in tokenize(text) {
        if token.trim().is_empty() {
            pending_space = true;
            continue;
        }
        let separator = if pending_space && !current.is_empty() {
            " "
        } else {
            ""
        };
        let segment = display_width(separator) + display_width(&token);
        let no_line_start = token.chars().all(|ch| NO_LINE_START.contains(ch));
        if !current.is_empty() && current_width + segment > width && !no_line_start {
            lines.push(std::mem::take(&mut current));
            current.push_str(&token);
            current_width = display_width(&token);
        } else {
            current.push_str(separator);
            current.push_str(&token);
            current_width += segment;
        }
        pending_space = false;
    }

    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}
