# potato

培训考试系统（本地/私有化部署，单组织单租户，仅中文）。

- 技术栈：Rust（axum + sea-orm）+ React（Vite）
- 详细设计见 `docs/考试系统自研Spec-Rust.md`

## 文档

| 文件 | 说明 |
| --- | --- |
| `docs/考试系统需求文档.md` | 需求与实现文档（FR 编号、数据模型、风险） |
| `docs/考试系统自研Spec-Rust.md` | Rust 实现规格（DDL / API / 流程 / 验收） |
| `docs/考试系统原型.html` | 单文件可交互原型（后台 + 考生端 H5） |
| `docs/config.schema.json` | 配置文件 JSON Schema（结构校验、字段含义与默认值） |
| `deploy/config.example.toml` | 带注释的配置文件样本 |

## 运行配置

```bash
# 复制样本并按需修改
cp deploy/config.example.toml config.toml
# 启动（可传入配置路径；不传则用内置默认值）
./target/debug/server config.toml
```

配置优先级：内置默认值 < TOML 文件（启动时的第一个命令行参数）。不再从环境变量读取配置。

日志默认以文本行输出到 stdout；设置 `[log] format = "json"` 可切换为单行 JSON。日志级别由 `RUST_LOG` 控制（sqlx 固定为 debug），未设置时总级别为 `info`。

首次部署默认没有管理员账号：打开页面会进入 `#/init` 初始化向导，设置账号与密码后直接进入后台；此后该路由自动跳转到后台首页。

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
├── migrations/
├── web/
│   ├── src/admin/     # 管理端（考试管理、题库、试卷、系统设置）
│   ├── src/exam/      # 考生端 H5
│   └── src/shared/    # API client、类型、会话、样式
├── deploy/
└── docs/
```

依赖方向：`api → core → db`；`jobs`、`queue` 复用 `core`；`core` 不引入 ORM，判分与抽题可脱离数据库单测。

前端用 Vite + React + TypeScript，源码在 `web/src/`，构建产物 `web/dist/` 由后端 `rust-embed` 打包进二进制。
