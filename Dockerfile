# syntax=docker/dockerfile:1

# 培训考试系统：多阶段构建。
# 产物镜像只含 server + job 两个静态二进制与一份默认配置（SQLite，库在 /app/data）。

# ---------- 阶段 1：前端（bun + Vite）----------
FROM oven/bun:1.4.5 AS web-builder
WORKDIR /web
COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile
COPY web/ .
RUN bun run build

# ---------- 阶段 2：后端（Rust 静态链接 musl）----------
FROM rust:1.100.1-alpine AS rust-builder
WORKDIR /build

# Alpine 原生 musl 工具链（build-base 已含 musl-dev，显式保留无副作用）
# 不需要 openssl-dev / openssl / pkgconfig：依赖链中无 OpenSSL（TLS 走 rustls），
# SQLite 通过 libsqlite3-sys 的 bundled 特性用 cc 内部编译，不会走 pkg-config 探测；
# 仅有的 -sys crate 就是 bundled 的 libsqlite3-sys，只需 C 编译器。
# 若将来引入需要系统库的 -sys crate（如切换到 native-tls/system-openssl），再按需补装。
# 注：reqwest 只作为 potato-api 的 dev-dependency 存在且未关闭默认特性，
# 在 Linux 上会间接需要 openssl-dev —— 因此本镜像只构建 --bin server/job（不含
# dev-dependencies）；若要在容器内跑 cargo test/--all-targets，需另行补装 openssl-dev。
# 注：rust:1.100.1-alpine 基于 Alpine 3.24，宿主 target 已是 x86_64-unknown-linux-musl；
# 保留 rustup target add（幂等，已存在则跳过）与 --target 写法，构建命令无需改动。
RUN apk add --no-cache musl-dev build-base \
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
    && cargo build --release --target x86_64-unknown-linux-musl \
         -p potato-api --bin server --bin job || true

# 拷贝真实源码与阶段 1 的前端产物
# web/dist 必须在编译前就位：后端通过 rust-embed 在编译期嵌入前端资源。
COPY crates/ crates/
COPY --from=web-builder /web/dist ./web/dist

# 强制重新编译（源码变化后增量构建会识别，这里 touch 保证）
RUN touch crates/*/src/lib.rs crates/api/src/bin/*.rs \
    && cargo build --release --target x86_64-unknown-linux-musl \
         -p potato-api --bin server --bin job

# ---------- 阶段 3：运行镜像 ----------
# 不装 ca-certificates / tzdata：运行时没有任何出站 HTTPS 请求，日志与业务时间统一使用 UTC
#（仓库内无 Local::now / TZ 依赖）。若将来引入 webhook、邮件、对象存储等出站调用，
# 需要把 ca-certificates 补回来。
FROM alpine:3.25.0
# 一层完成：非 root 用户、可写数据目录、默认运行配置。
# SQLite 落在数据卷 /app/data 下，显式绝对路径避免随工作目录漂移；
# 使用 PostgreSQL + Redis 时由 compose 把 deploy/config.docker.toml 挂到 /app/config.toml。
RUN addgroup -S potato \
    && adduser -S -G potato potato \
    && mkdir -p /app/data \
    && chown potato:potato /app/data \
    && cat > /app/config.toml <<'EOF'
[server]
listen = "0.0.0.0:8080"

[database]
dsn = "sqlite:///app/data/exam.db"
create_if_missing = true

[log]
format = "text"
EOF
WORKDIR /app

COPY --from=rust-builder /build/target/x86_64-unknown-linux-musl/release/server ./server
COPY --from=rust-builder /build/target/x86_64-unknown-linux-musl/release/job ./job

# 数据目录已在上面的 RUN 里创建并授权，VOLUME 指向它，保证默认库可持久化。
VOLUME ["/app/data"]
EXPOSE 8080

USER potato

# 就绪探针：/readyz 同时检查数据库连通性，比只检查进程的 /healthz 更能反映可用性。
HEALTHCHECK --interval=30s --timeout=3s --start-period=20s --retries=3 \
    CMD wget -q -O- http://127.0.0.1:8080/readyz >/dev/null || exit 1

ENTRYPOINT ["./server", "/app/config.toml"]
