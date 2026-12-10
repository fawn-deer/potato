# potato

培训考试系统：单组织单租户，管理端维护题库、试卷、考试、名单、阅卷与成绩，考生扫码或点链接在手机 H5 上答题。可本地运行，也可私有化单机或集群部署。

技术栈：Rust（axum + sea-orm）+ React 18 / TypeScript（Vite；管理端用 antd，考生端轻量 H5）。前端产物在编译期嵌入二进制，运行时只有一个进程加一份 TOML 配置。

## 功能概览

- **题库 / 试卷**：题库与题目增删改查，Excel 导入导出与模板；试卷支持固定题、随机抽题规则、自建题混排，题目与选项乱序，卷面校验与预览
- **考试 / 名单**：场次、进入时间窗、时长、及格线、统一密码、多选判分策略；发布时冻结卷面，二维码 / 链接下发；名单支持手工添加、Excel 导入、跨场复制、补考
- **阅卷 / 成绩**：客观题自动判分，主观题按人 / 按题批阅，支持重判；成绩单、统计、逐题正确率与导出
- **设置**：系统名称、默认及格线、多选策略、查分开关、切屏阈值、管理员与操作日志
- **考生端**：扫码或打开 `/e/{ULID}`，账号 + 统一密码登录；须知、倒计时、答题、答题卡、标记待查、断线续答；切屏行为记录、单设备在线；交卷后按开关查分

## 快速开始（本地开发）

```bash
cd web && bun install && cd ..   # 安装前端依赖（需要 bun）
just web-build                   # 构建前端产物 web/dist
just build                       # 生成配置 schema 并编译后端
just run                         # 用 deploy/config.dev.toml 启动
```

浏览器打开 <http://localhost:8080>。首次启动自动建表并进入 `#/init` 初始化管理员，之后该路由自动跳到后台首页。也可直接跑二进制：`./target/debug/server deploy/config.dev.toml`；不传参数则用内置默认值（`0.0.0.0:8080` + standalone，SQLite 库文件为 **server 同目录**的 `exam.db`）。standalone 启动时自动执行数据库迁移，cluster 模式必须先跑 `just job-migrate`。

## 构建

前端产物不入库（`.gitignore` 忽略 `web/dist/`），后端通过 `rust-embed` 在**编译期**把 `web/dist` 嵌入二进制——所以全新 clone 直接 `cargo build` 会构建出没有前端资源的二进制，页面只提示「前端资源未构建」。

- `just web-build`：只构建前端（`web/dist`），需要 bun
- `just build`：生成 schema + 编译 workspace，要求 `web/dist` 已存在
- `just release`：`just web-build` 后 `just build`，首次构建 / 发布用

日常改后端只需 `just build`；改了前端要先 `just web-build`。Docker 镜像由 `Dockerfile` 多阶段构建，阶段 1 用 bun 构建前端，阶段 2 与 Rust 一起编译，无需本地预生成 `web/dist`。

## 配置

配置只来自 TOML 文件（启动时的第一个命令行参数）与内置默认值，不读环境变量；唯一例外是日志级别 `RUST_LOG`（未设置时为 `info`，其中 sqlx 为 `warn`）。文件或字段缺失都回落默认值。`deploy/config.example.toml` 是全注释模板（入库），`deploy/config.schema.json` 是 JSON Schema；两者都由 `just schema` 从 `AppConfig` 生成（已最新则跳过），`just build` / `just test` 会自动触发。改配置结构后跑一次 `just build`，直接 `cargo build` 不会同步 schema。

| 配置项 | 默认值 | 说明 |
| --- | --- | --- |
| `server.listen` | `0.0.0.0:8080` | 监听地址，`host:port` |
| `server.public_base_url` | 空 | 对外基础地址，用于二维码里的考试链接；非空时须为 http(s) 绝对地址 |
| `mode.mode` | `standalone` | `standalone` / `cluster` |
| `database.dsn` | 留空 | 留空 = 在 **server 可执行文件同目录**创建 `exam.db`；显式配置的相对路径（如 `sqlite://data/exam.db`）仍相对当前工作目录解析。协议只允许 sqlite / postgres / postgresql / mysql |
| `redis.url` | 空 | 留空用内存 Store；cluster 模式必填 |
| `redis.database` | 未设置 | 0–15，优先于 URL 路径库号；Redis Cluster 只能为 0 |
| `security.session_admin_ttl_hours` | `8` | 管理端会话有效期（小时） |
| `log.format` | `text` | `text` / `json` |

Redis 支持三种拓扑：`redis://`（单机 / 主从直连）、`redis-sentinel://`（Sentinel 高可用）、`redis-cluster://`（分片）。配置后管理端会话、考生会话与后台任务锁都进 Redis。

## 部署

| 模式 | 数据库 | Redis | 迁移 |
| --- | --- | --- | --- |
| `standalone` | SQLite / PostgreSQL / MySQL | 可选 | `server` 启动时自动迁移 |
| `cluster` | 只能 PostgreSQL / MySQL | **必填** | 启动前必须先 `job migrate`，`server` 不会自动迁移 |

cluster 下用 SQLite 或没配 Redis 会直接拒绝启动，不降级。standalone 使用文件型 SQLite 时会对数据目录取 `exam.db.lock` 排他锁，防止同机起两个实例。`database.dsn` 留空时库文件落在 **server 可执行文件同目录**的 `exam.db`（不是启动时的工作目录），因此 `./server` 可以在任意目录启动；显式配置的相对路径仍相对当前工作目录。生产上先 `./job check-config config.toml` 静态校验配置（不连库不连 Redis），再按模式执行迁移与启动。

### Docker Compose

镜像 `potato:latest` 由根目录 `Dockerfile` 多阶段构建（bun 构建前端 → rust musl 静态编译 → alpine 运行），内含 `server` 与 `job`。默认使用镜像内置配置：standalone + SQLite，库文件在 `/app/data/exam.db`。

运行基础镜像固定使用 Alpine：后端是 musl 全静态二进制，不依赖发行版 libc；Alpine 自带 busybox，`docker exec` 排障与基于 `/readyz` 的健康检查都能直接工作。曾评估 distroless（`static-debian12`）：基础层只小约 7 MB，而 `:debug` 变体也没有 `/bin/sh`（`RUN` 与 shell 形式健康检查不可用）、默认用户为 root，运维成本大于收益，因此不采用。

默认形态只有 `app` 一个容器，不依赖数据库/Redis：

```bash
cd deploy
docker compose up -d --build
curl -s http://127.0.0.1:8080/readyz
```

- 访问 <http://localhost:8080>；数据落在宿主的 `deploy/data/`，可整体备份。
- 内置配置的 `public_base_url` 为空，二维码会生成相对链接。生产环境把 `deploy/config.docker.sqlite.toml` 中的地址改成实际访问地址，再挂到 `/app/config.toml`。

需要 PostgreSQL + Redis 时叠加 `docker-compose.pg.yml`（仍是 standalone，迁移由 server 启动时自动执行）：

```bash
cd deploy
docker compose -f docker-compose.yml -f docker-compose.pg.yml up -d --build
```

- `db`（postgres:19.0-alpine）与 `redis`（redis:8.12.2-alpine）**只在叠加时启动**；数据在命名卷 `pgdata` / `redisdata`，该形态下不再挂载宿主 `./data`。
- `app` 改用挂载的 `deploy/config.docker.toml`：`postgres://potato:potato@db:5432/potato` + `redis://redis:6379/0`。**上线前必须修改数据库密码，并把 `public_base_url` 改成实际访问地址**（改密码时同步修改 DSN）。
- 两种形态的 compose 都带 `restart: unless-stopped` 与 `/readyz` 健康检查。

容器内执行运维命令（`job` 与 `server` 读同一份 `/app/config.toml`）：

```bash
docker compose exec app ./job check-config /app/config.toml
docker compose exec app ./job score /app/config.toml
docker compose exec app wget -q -O- http://127.0.0.1:8080/readyz
```

叠加 PG 形态时，`exec` 要带同样的 `-f`：

```bash
docker compose -f docker-compose.yml -f docker-compose.pg.yml exec app ./job check-config /app/config.toml
```

停止用 `docker compose down`（保留数据）；`docker compose down -v` 会连同命名卷一起删除，默认 SQLite 形态还需手动删除 `deploy/data`。

## 多平台发布

```bash
just dist                      # 默认：完整包，编译并打入 server（6 平台）
just dist-config               # 只打配置包，不编译 Rust，秒级
./scripts/package.sh aarch64-unknown-linux-musl   # 只打某个目标（默认配置包，加 WITH_BINARIES=1 打完整包）
```

| 平台标识 | Rust target | 归档 |
| --- | --- | --- |
| linux-amd64 | `x86_64-unknown-linux-musl` | `dist/potato-<version>-linux-amd64.tar.gz` |
| linux-arm64 | `aarch64-unknown-linux-musl` | `dist/potato-<version>-linux-arm64.tar.gz` |
| darwin-amd64 | `x86_64-apple-darwin` | `dist/potato-<version>-darwin-amd64.tar.gz` |
| darwin-arm64 | `aarch64-apple-darwin` | `dist/potato-<version>-darwin-arm64.tar.gz` |
| windows-amd64 | `x86_64-pc-windows-gnullvm` | `dist/potato-<version>-windows-amd64.zip` |
| windows-arm64 | `aarch64-pc-windows-gnullvm` | `dist/potato-<version>-windows-arm64.zip` |

| 模式 | 命令 | 包内容 |
| --- | --- | --- |
| 完整包（默认） | `just dist` | `server`（Windows 为 `server.exe`）+ `config.toml` + `config.schema.json` + `README.txt` |
| 配置包 | `just dist-config` | `config.toml` + `config.schema.json` + `README.txt` |

两种模式都产出上面 6 个平台归档。包内 `config.toml` 由 `deploy/config.example.toml` 改名（全注释，取消注释即覆盖内置默认值）。**`job` 不打进发布包**（也从不参与编译），需要时用源码构建（`just build` 后用 `./target/debug/job`）。

工具链：`just dist` 需要 zig / cargo-zigbuild / rustup targets，`just dist-config` 不需要（不编译 Rust、不检查工具链）。
```bash
brew install zig
cargo install cargo-zigbuild
rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl \
  aarch64-apple-darwin x86_64-pc-windows-gnullvm aarch64-pc-windows-gnullvm
```

脚本固定三阶段：先生成配置产物（`just schema`，已最新则跳过），再逐目标交叉编译 `server`（仅 `just dist`），最后统一打包并打印汇总表。`just dist` 下缺工具链的目标仍产出配置包，但整体退出码非 0。版本号优先取 `git describe --tags --always --dirty`（去掉前导 `v`），无 tag 时用 workspace 版本；`dist/` 已 gitignore。

## 运维

`server` 在线时进程内调度器每 60 秒自动完成「状态推进 → 超时结算 → 判分兜底」，正常不需要手工介入。启动检查、`job` 子命令何时用、健康检查字段、`score_failed` 等故障处理、多副本与 cron 兜底，见 [`docs/运维手册.md`](docs/运维手册.md)。

## 文档

| 文件 | 说明 |
| --- | --- |
| [`docs/设计说明.md`](docs/设计说明.md) | 当前实现的设计说明：模块划分、运行模式、数据模型、状态机、抽题、判分、后台任务、接口分区 |
| [`docs/运维手册.md`](docs/运维手册.md) | 部署与运维：启动检查、job 子命令、健康检查、故障处理 |
| `deploy/config.schema.json` | 配置 JSON Schema（字段含义、默认值、取值范围），由 `just schema` 生成 |

## 目录结构

```
potato/
├── crates/           # Rust workspace，bin 为 crates/api/src/bin 下的 server / job / gen_schema
│   ├── api/          # axum 应用：router / state / middleware / handler
│   ├── core/         # 纯业务逻辑：sampling（抽题）/ scoring（判分）/ rules / notice / error
│   ├── entity/       # sea-orm 实体与数据列枚举
│   ├── db/           # 连接、RunMode 校验、各表仓储
│   ├── migration/    # sea-query 建表与索引
│   ├── jobs/ queue/  # 周期调度器与租约锁；进程内判分队列
│   ├── store/        # Store trait + MemoryStore / RedisStore
│   └── types/        # 公共 DTO 与响应信封
├── web/              # src/admin（管理端）、src/exam（考生端 H5）、src/shared（API/类型/会话）；dist/ 不入库
├── deploy/           # config.example.toml / config.schema.json / docker-compose*.yml / config.docker*.toml；本地 config*.toml 不入库
├── scripts/          # package.sh（多平台打包）
└── docs/             # 设计说明、运维手册
```
