# potato

培训考试系统（本地/私有化部署，单组织单租户，仅中文）。

- 技术栈：Rust（axum + sea-orm）+ React 18（Vite + antd，管理端）
- 详细设计见 `docs/考试系统自研Spec-Rust.md`

## 文档

| 文件 | 说明 |
| --- | --- |
| `docs/考试系统需求文档.md` | 需求与实现文档（FR 编号、数据模型、风险） |
| `docs/考试系统自研Spec-Rust.md` | Rust 实现规格（DDL / API / 流程 / 验收） |
| `docs/运维手册.md` | 部署运维（启动检查、job 子命令、cron 兜底、健康检查、故障处理） |
| `docs/考试系统原型.html` | 单文件可交互原型（后台 + 考生端 H5） |
| `deploy/config.schema.json` | 配置文件 JSON Schema（结构校验、字段含义与默认值），由构建自动生成 |

## 构建

前端产物不入库，后端通过 `rust-embed` 在编译期嵌入 `web/dist`——所以全新 clone 后直接 `cargo build` 会因目录不存在而编译失败，发布前也必须先构建前端。

```bash
# 1. 构建前端产物（需要 bun），生成 web/dist
just web-build
# 2. 生成 config schema 并编译后端
just build
```

一步完成（发布 / 首次构建推荐）：`just release`，等价于 `just web-build` 后再 `just build`。本地已构建过 `web/dist` 时，日常迭代只需 `just build`。

Docker 镜像构建不受影响：`Dockerfile` 阶段 1（bun + Vite）先构建前端，再拷入阶段 2 与 Rust 一起编译。

## 多平台发布

发布包由 `scripts/package.sh` 生成（`just dist` 是其封装）。有两种模式：

| 命令 | 产物 |
| --- | --- |
| `just dist` | 配置包：全注释 `config.toml` + `config.schema.json` + `README.txt`，不含可执行文件 |
| `WITH_BINARIES=1 just dist` | 完整包：配置包内容 + `server` 二进制，需要 zig 交叉编译工具链 |

默认 `just dist` 只打配置包：不编译 Rust、不检查 zig / cargo-zigbuild / rustup target、也不构建 `web/dist`，秒级完成。两种模式都产出下面 6 个按平台命名的归档（配置包内容与平台无关，命名保持一致，便于将来直接切回带二进制的完整包）：

| 平台标识 | Rust target | 归档 |
| --- | --- | --- |
| linux-amd64 | `x86_64-unknown-linux-musl` | `dist/potato-<version>-linux-amd64.tar.gz` |
| linux-arm64 | `aarch64-unknown-linux-musl` | `dist/potato-<version>-linux-arm64.tar.gz` |
| darwin-amd64 | `x86_64-apple-darwin` | `dist/potato-<version>-darwin-amd64.tar.gz` |
| darwin-arm64 | `aarch64-apple-darwin` | `dist/potato-<version>-darwin-arm64.tar.gz` |
| windows-amd64 | `x86_64-pc-windows-gnullvm` | `dist/potato-<version>-windows-amd64.zip` |
| windows-arm64 | `aarch64-pc-windows-gnullvm` | `dist/potato-<version>-windows-arm64.zip` |

包内文件（同一层）：

- 两种模式共有：`config.toml`（全注释配置模板，解压即可用，取消注释即覆盖内置默认值）、`config.schema.json`（配置的 JSON Schema，字段含义 / 默认值 / 取值范围）、`README.txt`（使用说明）；
- 仅 `WITH_BINARIES=1` 额外包含：`server`（Windows 为 `server.exe`）。`job` 命令行工具不打进发布包，需要时用源码构建（`just build` 后用 `./target/debug/job`）。
- 启动方式有两种：`./server`（不带参数，使用内置默认值：`0.0.0.0:8080` + `sqlite://exam.db` + standalone），或 `./server config.toml`（加载指定配置文件；包内 `config.toml` 全注释，取消注释即生效）。

完整包的前置工具链（macOS 上交叉编译用 zig 作链接器，仅 `WITH_BINARIES=1` 需要）：

```bash
brew install zig
cargo install cargo-zigbuild
rustup target add \
  x86_64-unknown-linux-musl \
  aarch64-unknown-linux-musl \
  aarch64-apple-darwin \
  x86_64-pc-windows-gnullvm \
  aarch64-pc-windows-gnullvm
```

Homebrew 不可用或下载失败时，也可直接从 <https://ziglang.org/download/> 取对应平台的官方压缩包，解压后把 `zig` 放入 `PATH`；`rustup target add` 下载慢时可加 `RUSTUP_DIST_SERVER=https://mirrors.ustc.edu.cn/rust-static` 使用镜像。

用法：

```bash
just dist                                        # 默认：配置包
WITH_BINARIES=1 just dist                        # 完整包（编译 server）
./scripts/package.sh aarch64-unknown-linux-musl  # 只打某个目标（也可传平台标识，如 linux-arm64）
```

脚本固定三阶段执行：先生成配置产物（`just schema`，已是最新则跳过），再逐目标编译 `server`（仅 `WITH_BINARIES=1`），最后统一打包并打印汇总表；`WITH_BINARIES=1` 时缺 zig / cargo-zigbuild / 对应 rust target 的目标仍会产出配置包，但整体退出码非 0。完整包编译前会确保 `web/dist` 存在（缺失时才在 `web/` 下执行 `bun run build`）。版本号优先取 `git describe --tags --always --dirty`（去掉前导 `v`），仓库无 tag 时用 workspace 版本。

配置模板与 schema：仓库内 `deploy/config.example.toml` 为全注释模板（入库，避免与本地 `deploy/config.dev.toml` 混淆），与 `deploy/config.schema.json` 一起由 `just schema` 从 `AppConfig` 的 schema 生成（已是最新则跳过）；打包时改名为包内的 `config.toml`（解压即可用）。模板所有配置项默认被注释、取消注释即覆盖内置默认值，首行 `#:schema config.schema.json` 供编辑器关联 schema 做补全与校验。

完整包中二进制的平台差异：

- Linux 为 musl 静态链接，单文件拷过去即可运行，不依赖系统 glibc；
- Windows 为 gnullvm（LLVM/MinGW 工具链），UCRT 由 Windows 10 及以上系统自带，目标机无需安装 VC++ 运行库；
- macOS 为原生动态链接，需在对应架构的 macOS 上运行（arm64 包不能在 Intel 机器上跑）。

`dist/` 已在 `.gitignore` 中，不纳入版本库。Docker 镜像构建不受打包模式影响，仍只产出单架构镜像（构建机架构），多架构发布暂只覆盖上表产物。

## 运行配置

```bash
# 开发：构建后使用 deploy/config.dev.toml 启动
just run
# 不传配置时使用内置默认值（standalone + SQLite，库文件为当前目录 exam.db）
./target/debug/server
# 也可传入自定义 TOML 配置路径
./target/debug/server config.toml
```

配置优先级：内置默认值 < TOML 文件（启动时的第一个命令行参数）。不再从环境变量读取配置。

`deploy/` 下的 `config*.toml` 为本地环境配置，不纳入版本库。

配置 `[redis] url` 后，管理端会话与后台任务锁会存入 Redis；Redis 库号可用 URL 路径（`redis://host:6379/3`）或 `[redis] database` 指定，显式字段优先。拓扑按 scheme 区分：`redis://`（单机/主从直连）、`redis-sentinel://`（Sentinel 主从高可用）、`redis-cluster://`（分片，仅支持 database 0）。未配置时使用进程内内存 Store。

日志默认以文本行输出到 stdout；设置 `[log] format = "json"` 可切换为单行 JSON。日志级别由 `RUST_LOG` 控制，未设置时为 `info`（其中 sqlx 为 `warn`）。

首次部署默认没有管理员账号：打开页面会进入 `#/init` 初始化向导，设置账号与密码后直接进入后台；此后该路由自动跳转到后台首页。

系统名称、默认及格线、多选判分策略、查分开关与切屏提醒阈值由后台「系统设置」页维护，存储在数据库中。

改动配置结构后使用 `just build`，会先生成 `deploy/config.schema.json` 再构建；直接 `cargo build` 不会同步 schema。

## 目录结构

```
potato/
├── crates/
│   ├── api/           # axum 应用（server / job 入口、router、state、middleware、handler）
│   ├── core/          # 纯业务逻辑：scoring / sampling / rules / notice / error
│   ├── entity/        # sea-orm 数据模型
│   ├── db/            # 连接、仓储实现、方言分支
│   ├── migration/     # sea-orm-migration
│   ├── jobs/          # ticker、租约锁、两阶段结算
│   ├── queue/         # 进程内异步判分队列
│   ├── store/         # Store trait + memory / redis
│   └── types/         # DTO + 响应信封
├── web/
│   ├── src/admin/     # 管理端（考试管理、题库、试卷、系统设置）
│   ├── src/exam/      # 考生端 H5
│   └── src/shared/    # API client、类型、会话、样式
├── deploy/
└── docs/
```

依赖方向：`api → core → db`；`jobs`、`queue` 复用 `core`；`core` 不引入 ORM，判分与抽题可脱离数据库单测。

数据库迁移统一由 `crates/migration` 的 sea-query 定义执行（`Migrator::up` 启动时自动建表），仓库内不再维护手写 SQL 副本。

前端用 Vite + React + TypeScript，管理端组件基于 antd；源码在 `web/src/`，构建产物 `web/dist/`（不入库，用 `just web-build` 生成）由后端 `rust-embed` 打包进二进制。管理端按路由懒加载，antd 不进入考生端 H5 首包。
