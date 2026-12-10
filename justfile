# potato 构建入口：schema 在 build / test 前自动生成。

# 默认配方：不带参数执行 `just` 即生成 schema 并构建 workspace。
default: build

[doc("重新生成 deploy/config.schema.json 与 deploy/config.example.toml（已是最新则跳过）")]
schema:
    @set -e; \
      schema=deploy/config.schema.json; \
      example=deploy/config.example.toml; \
      if [ -f "$schema" ] && [ -f "$example" ] && \
         [ -z "$(find crates/api/src/config.rs crates/api/src/bin/gen_schema.rs \
              \( -newer "$schema" -o -newer "$example" \) -print -quit 2>/dev/null)" ]; then \
        echo "schema 已是最新，跳过生成"; \
      else \
        cargo run --quiet -p potato-api --bin gen_schema; \
      fi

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

# job 子命令默认使用的配置文件，可直接追加参数覆盖（如 `just job-score deploy/other.toml`）
job-config := "deploy/config.dev.toml"

[doc("执行数据库迁移（cluster 部署首次启动/升级必须先跑），可传配置文件路径")]
job-migrate cfg=job-config: build
    ./target/debug/job migrate {{cfg}}

[doc("把已到进入时间的考试推进为进行中，可传配置文件路径")]
job-advance cfg=job-config: build
    ./target/debug/job advance {{cfg}}

[doc("结算超时答卷（不判分；server 停机时需再执行 just job-score）")]
job-settle cfg=job-config: build
    ./target/debug/job settle-expired {{cfg}}

[doc("批量判分待判分答卷（按考试级多选策略），可传配置文件路径")]
job-score cfg=job-config: build
    ./target/debug/job score {{cfg}}

[doc("校验配置文件（listen/redis/dsn/cluster 约束），可传配置文件路径")]
job-check cfg=job-config: build
    ./target/debug/job check-config {{cfg}}

[doc("构建前端产物（web/dist，需要 bun）")]
web-build:
    cd web && bun run build

[doc("构建前端产物后编译后端（发布/首次构建用）")]
release: web-build build

[doc("打包 release（含 server 二进制，6 平台；job 不打进包）")]
dist:
    WITH_BINARIES=1 ./scripts/package.sh

[doc("只打配置包（config.toml + schema + 说明，不含可执行文件）")]
dist-config:
    WITH_BINARIES=0 ./scripts/package.sh

[doc("删除 Rust 构建产物（target/）")]
clean:
    cargo clean
