.PHONY: build schema test

# 统一构建入口：先生成配置 schema，再构建 workspace。
build: schema
	cargo build --workspace

schema:
	cargo run --quiet -p potato-api --bin gen_schema

test: schema
	cargo test --workspace
