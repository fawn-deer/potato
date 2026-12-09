//! 从 Rust 配置结构生成 deploy/config.schema.json。

use std::fs;
use std::path::Path;

use potato_api::config::AppConfig;
use schemars::generate::SchemaSettings;
use serde_json::json;

const OUTPUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../deploy/config.schema.json");
const SCHEMA_ID: &str = "https://example.com/potato/config.schema.json";
const TITLE: &str = "potato 考试系统配置";
const DESCRIPTION: &str = "config.toml 经 TOML 解析后对应的 JSON 结构；字段含义与默认值与之一致。";

fn main() -> anyhow::Result<()> {
    let mut schema = SchemaSettings::draft2020_12()
        .with(|settings| settings.inline_subschemas = true)
        .into_generator()
        .into_root_schema_for::<AppConfig>();

    schema.insert("$id".to_owned(), json!(SCHEMA_ID));
    schema.insert("title".to_owned(), json!(TITLE));
    schema.insert("description".to_owned(), json!(DESCRIPTION));
    schema.insert("required".to_owned(), json!([]));

    let path = Path::new(OUTPUT);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(
        path,
        format!("{}\n", serde_json::to_string_pretty(&schema)?),
    )?;
    println!("已写入 {}", path.display());
    Ok(())
}
