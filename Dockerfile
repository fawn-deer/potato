# syntax=docker/dockerfile:1

# 培训考试系统：多阶段构建，最终镜像为单二进制 + 配置文件。

# ---------- 阶段 1：前端（bun + Vite）----------
FROM oven/bun:1.3 AS web-builder
WORKDIR /web
COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile
COPY web/ .
RUN bun run build

# ---------- 阶段 2：后端（Rust 静态链接 musl）----------
FROM rust:1.100-alpine AS rust-builder
WORKDIR /build

# Alpine 原生 musl 工具链 + OpenSSL（argon2/sqlx 所需）
RUN apk add --no-cache musl-dev build-base openssl-dev openssl pkgconfig \
    && rustup target add x86_64-unknown-linux-musl

# 先拷贝清单，利用 Docker 层缓存预编译依赖
COPY Cargo.toml Cargo.lock ./
COPY crates/types/Cargo.toml crates/types/
COPY crates/core/Cargo.toml crates/core/
COPY crates/entity/Cargo.toml crates/entity/
COPY crates/db/Cargo.toml crates/db/
COPY crates/migration/Cargo.toml crates/migration/
COPY crates/store/Cargo.toml crates/store/
COPY crates/jobs/Cargo.toml crates/jobs/
COPY crates/queue/Cargo.toml crates/queue/
COPY crates/api/Cargo.toml crates/api/
RUN mkdir -p crates/types/src crates/core/src crates/entity/src crates/db/src \
             crates/migration/src crates/store/src crates/jobs/src crates/queue/src \
             crates/api/src/bin \
    && for c in types core entity db migration store jobs queue api; do echo "" > crates/$c/src/lib.rs; done \
    && echo "fn main(){}" > crates/api/src/bin/server.rs \
    && echo "fn main(){}" > crates/api/src/bin/job.rs \
    && cargo build --release --target x86_64-unknown-linux-musl --workspace || true

# 拷贝真实源码与阶段 1 的前端产物
COPY crates/ crates/
COPY migrations/ migrations/
COPY --from=web-builder /web/dist ./web/dist

# 强制重新编译（源码变化后增量构建会识别，这里 touch 保证）
RUN touch crates/*/src/lib.rs crates/api/src/bin/*.rs \
    && cargo build --release --target x86_64-unknown-linux-musl --workspace

# ---------- 阶段 3：运行镜像 ----------
FROM alpine:3.20
RUN apk add --no-cache ca-certificates tzdata \
    && addgroup -S potato && adduser -S potato -G potato \
    && mkdir -p /app/data && chown -R potato:potato /app/data
WORKDIR /app
COPY --from=rust-builder /build/target/x86_64-unknown-linux-musl/release/server ./server
COPY --from=rust-builder /build/target/x86_64-unknown-linux-musl/release/job ./job
# 容器内生成运行配置：SQLite 落在挂载卷 /app/data 下。
RUN printf '[database]\ndsn = "sqlite://data/exam.db"\ncreate_if_missing = true\n\n[log]\nformat = "text"\n' > /app/config.toml
USER potato
VOLUME ["/app/data"]
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
    CMD wget -q -O- http://127.0.0.1:8080/healthz >/dev/null || exit 1
ENTRYPOINT ["./server", "/app/config.toml"]
