# potato

培训考试系统（本地/私有化部署，单组织单租户，仅中文）。

- 技术栈：Rust（axum + sea-orm）+ React 18（Vite + antd，管理端）
- 详细设计见 `docs/考试系统自研Spec-Rust.md`

## 文档

| 文件 | 说明 |
| --- | --- |
| `docs/考试系统需求文档.md` | 需求与实现文档（FR 编号、数据模型、风险） |
| `docs/考试系统自研Spec-Rust.md` | Rust 实现规格（DDL / API / 流程 / 验收） |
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
