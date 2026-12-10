# potato 构建入口：schema 在 build / test 前自动生成。

# 默认配方：不带参数执行 `just` 即生成 schema 并构建 workspace。
default: build

[doc("仅重新生成 deploy/config.schema.json")]
schema:
    cargo run --quiet -p potato-api --bin gen_schema

[doc("生成 schema 后构建整个 workspace（需已存在 web/dist，先执行 just web-build）")]
build: schema
    cargo build --workspace

[doc("构建后使用 deploy/config.dev.toml 启动开发服务")]
run: build
    ./target/debug/server ./deploy/config.dev.toml

[doc("生成 schema 后运行 workspace 全部测试")]
test: schema
    cargo test --workspace

[doc("格式化 workspace 全部代码")]
fmt:
    cargo fmt --all

[doc("对 workspace 全部 target 跑 clippy，警告视为错误")]
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

[doc("构建前端产物（web/dist，需要 bun）")]
web-build:
    cd web && bun run build

[doc("构建前端产物后编译后端（发布/首次构建用）")]
release: web-build build

[doc("构建多平台 release 包（linux/darwin/windows × amd64/arm64，输出到 dist/）")]
dist:
    ./scripts/package.sh

[doc("删除 Rust 构建产物（target/）")]
clean:
    cargo clean
