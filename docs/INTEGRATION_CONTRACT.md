/**
 * 项目共享契约（所有子 agent 必读，严格遵守）
 *
 * 目标：多个 agent 并行实现时，接口稳定、互不覆盖、可独立编译。
 * 本文件由 controller 维护；implementer 只读取，不修改。
 */

# 共享契约

## 0. 全局约束（来自 Spec）

- 工作目录：`/Users/fawn/Project/potato`
- Rust workspace，成员见根 `Cargo.toml`；统一用 workspace 依赖，不在子 crate 重复声明版本。
- edition 2021；分数统一整数 `x100`（百分制 ×100），对外展示除以 100 保留 1 位小数。
- 时间：chrono `DateTime<Utc>`，存 RFC3339 字符串。
- 对外 ID 一律 ULID（26 位），内部主键自增整数；管理端接口只用整数 id，考生端只用 ULID。
- 响应信封：`{"code":0,"message":"ok","data":...}`；列表：`{"items":[],"total":0,"page":1,"page_size":10}`。
- 错误码见 Spec §6.4；领域错误用 `potato_core::error::AppError`，不在此定义第二套。
- 不提交凭据、不写生产库、不碰 `docs/` 里的文档。

## 1. 分包职责（严格边界，禁止跨界写文件）

| crate | 职责 | 允许写入路径 |
| --- | --- | --- |
| `potato-types` | DTO、请求/响应结构、`ApiEnvelope`、`Page<T>`、枚举字符串常量 | `crates/types/**` |
| `potato-core` | 纯业务逻辑：判分、抽题、时间窗/状态机、卷面冻结与统计、须知生成、错误类型 | `crates/core/**` |
| `potato-store` | `Store` trait + Memory/Redis 实现（简化可在内存实现，Redis 用占位但接口完整） | `crates/store/**` |
| `potato-entity` | sea-orm 实体（对应 Spec §5.2 DDL） | `crates/entity/**` |
| `potato-db` | 连接管理、迁移执行、仓储查询（只读/写库） | `crates/db/**` |
| `potato-migration` | sea-orm-migration 迁移脚本（DDL） | `crates/migration/**` |
| `potato-jobs` | ticker、租约锁调度逻辑（依赖 core/store trait，不直接依赖 axum） | `crates/jobs/**` |
| `potato-queue` | 进程内异步判分队列 | `crates/queue/**` |
| `potato-api` | axum 路由、中间件、handler、启动入口 `server.rs` / 任务 `job.rs` | `crates/api/**` |

依赖方向：`api → core/db/store/queue/jobs → entity/types`；`core` 不依赖 ORM，不依赖 db。

## 2. 固定接口（必须按此实现，签名不可改）

### 2.1 `potato-core::error::AppError`（controller 已提供）

```rust
pub enum AppError {
    BadRequest(String),           // 40001
    Unauthorized,                 // 40101
    OtherDevice,                  // 40102
    Forbidden,                    // 40301
    NotFound(String),             // 40401
    Conflict(String),             // 40901
    Referenced,                   // 40902
    PaperInvalid(String),         // 42201
    RosterInvalid(String),        // 42202
    Internal(String),             // 50001
}
impl AppError { pub fn code(&self) -> i32; }
pub type AppResult<T> = Result<T, AppError>;
```

### 2.2 `potato-core::scoring`

```rust
// 判分纯函数；score_x100 传入题目满分；multi_strategy: "no_partial" | "partial"
pub fn score_objective(
    question_type: &str,
    correct: &[String],
    answer: &[String],
    full_score_x100: i64,
    multi_strategy: &str,
) -> AppResult<Option<i64>>;   // Some(得分) / None(主观题不自动判)
```

### 2.3 `potato-core::sampling`

```rust
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenQuestion {
    /// 对外标识：26 位 ULID（非内部自增 id）；下发考生前必须经 to_public 剥离答案字段
    pub public_id: String, pub qtype: String, pub stem: String,
    pub options: Vec<FrozenOption>, pub answer: Vec<String>,
    pub analysis: String, pub score_x100: i64, pub difficulty: String,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenOption { pub label: String, pub content: String, pub is_correct: bool }

/// 候选安全视图：下发考生端 / 预览用，绝不含 answer / is_correct / analysis
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct PublicQuestion {
    pub public_id: String, pub qtype: String, pub stem: String,
    pub options: Vec<PublicOption>, pub score_x100: i64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct PublicOption { pub label: String, pub content: String }

/// 冻结题 → 候选安全视图（剥离所有答案字段）；api 下发考生/预览前必须调用此方法
pub fn to_public(q: &FrozenQuestion) -> PublicQuestion;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenPart {
    pub kind: String,                 // fixed / random / adhoc
    pub score_x100: i64,              // fixed/adhoc 本题分值；random 用 per_score_x100
    pub per_score_x100: i64,          // random 每题分值
    pub count: i64,                   // random 抽取数量
    /// 随机规则字段（与 Spec §5.5 JSON 对齐）：bank_id=None 表示全部题库
    pub bank_id: Option<i64>, pub question_type: Option<String>, pub difficulty: Option<String>,
    pub question: Option<FrozenQuestion>, // fixed/adhoc
    pub pool: Vec<FrozenQuestion>,    // random 候选池
    pub sort: i64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FrozenPaper {
    pub paper_id: i64, pub name: String, pub total_score_x100: i64,
    pub shuffle_questions: bool, pub shuffle_options: bool,
    pub parts: Vec<FrozenPart>,
}

/// 预览视图（§8.10）：随机规则以占位描述返回，不含具体抽到的题目与答案
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct PaperPreview { pub items: Vec<PreviewItem>, pub total_score_x100: i64 }
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct PreviewItem {
    pub kind: String,             // fixed / adhoc / random
    pub index_from: i64, pub index_to: i64,
    pub qtype: String, pub score_x100: i64,
    pub question: Option<PublicQuestion>,      // fixed/adhoc
    pub bank_name: Option<String>, pub difficulty: Option<String>,
    pub count: i64, pub per_score_x100: i64, pub pool_size: i64,  // random
}
pub fn preview_paper(paper: &FrozenPaper) -> PaperPreview;

// 从冻结卷面抽题；account 作为随机种子；返回按 sort 排好序的逐题快照
pub fn sample_paper(paper: &FrozenPaper, account: &str) -> AppResult<Vec<FrozenQuestion>>;
// 组卷校验（保存/发布前）
pub fn validate_paper(paper: &FrozenPaper) -> AppResult<()>;
// 统计题量/题型/总分（随机规则按 count 计，不触发抽样）
pub fn paper_stat(paper: &FrozenPaper) -> PaperStat;
#[derive(Debug, Default)]
pub struct PaperStat { pub counts: HashMap<String,i64>, pub total_score_x100: i64, pub total_count: i64 }
```

### 2.4 `potato-core::rules`

```rust
pub enum ExamStatus { Draft=0, Published=1, Ongoing=2, Ended=3, PendingGrading=4, Graded=5 }
pub fn code(s: &ExamStatus) -> i32;
pub fn can_enter(now: &DateTime<Utc>, earliest: &DateTime<Utc>, latest: &DateTime<Utc>) -> AppResult<()>;
pub fn remaining_seconds(duration_minutes: i64, started_at: &DateTime<Utc>, now: &DateTime<Utc>) -> i64;
```

### 2.5 `potato-core::notice`

```rust
pub struct NoticeInput<'a> {
    pub duration_minutes: i64, pub pass_score_x100: i64,
    pub stat: &'a PaperStat, pub multi_score_strategy: &'a str,
    pub allow_query: bool, pub extra_notice: &'a str,
}
pub fn build_notice_items(input: &NoticeInput) -> Vec<String>;
```

### 2.6 `potato-store::Store`（Spec §7，签名必须一致）

```rust
#[async_trait]
pub trait Store: Send + Sync {
    async fn get(&self, key: &str) -> AppResult<Option<Vec<u8>>>;
    async fn set(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<()>;
    async fn del(&self, key: &str) -> AppResult<()>;
    async fn set_nx(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<bool>;
    async fn renew_if_equal(&self, key: &str, val: &[u8], ttl: Duration) -> AppResult<bool>;
    async fn del_if_equal(&self, key: &str, val: &[u8]) -> AppResult<()>;
    async fn del_by_prefix(&self, prefix: &str) -> AppResult<()>;
}
pub struct MemoryStore;  // 实现上述 trait
```

### 2.7 `potato-types` 信封

```rust
#[derive(Serialize)]
pub struct ApiEnvelope<T> { pub code: i32, pub message: String, pub data: Option<T> }
pub fn ok<T>(data: T) -> ApiEnvelope<T>;
pub fn err(code: i32, message: &str) -> ApiEnvelope<()>;
#[derive(Serialize)]
pub struct Page<T> { pub items: Vec<T>, pub total: u64, pub page: u64, pub page_size: u64 }
```

## 3. 由 controller 预先落地（agent 不要重写）

- 根 `Cargo.toml`（workspace + 依赖）
- `crates/*/Cargo.toml`（每个 crate 的清单）
- `crates/types/src/lib.rs`（§2.7 信封）
- `crates/core/src/error.rs`（§2.1）
- `crates/core/src/lib.rs`（pub mod error/scoring/sampling/rules/notice）

各 agent 在上述骨架内填充实现，禁止改动骨架的公开签名。

## 4. 编译与测试约定

- 每完成一个 crate 执行 `cargo check -p <crate>`（因为并行期间其他 crate 可能尚未完成，可在全部完成后由 controller 跑 `cargo test --workspace`）。
- 单元测试放到对应 crate 的 `#[cfg(test)]` 模块或 `tests/` 目录；测试名要能映射到 Spec §14 的坏路径。
- 不要 `cargo add` 修改根 Cargo.toml（先向 controller 报告缺依赖）。
- 不修改 `docs/`，不修改共享契约文件，不修改别人的 crate。

## 5. 并行边界说明（重要）

- 多个 agent 同时写不同 crate；`crates/api` 只由 api agent 写。
- db/entity 两个 agent 紧密耦合：由 **一个** agent 同时负责 `entity` + `db`（避免跨 agent 接口漂移）。
- store agent 负责 `store` + `jobs` + `queue`（会话/锁/队列同属基础设施）。
- core agent 负责 `core` 下的 scoring/sampling/rules/notice。
- api agent 负责 `api` 全部路由与 handler，调用 core/db/store 接口（按本契约签名调用，不看对方源码）。
- types 已由 controller 实现，不需 agent 写。
- 考试须知、卷面冻结、预览等逻辑统一放 core，由 api 调用。

## 6. 依赖版本（全部为 crates.io 最新，2026-12-09）

根 `Cargo.toml` 已固定最新版本：tokio 1.54.1 / axum 0.8.9 / sea-orm 2.0.4 /
sea-orm-migration 2.0.4 / serde 1.0.230 / serde_json 1.0.157 / thiserror 2.0.21 /
anyhow 1.0.105 / async-trait 0.1.92 / chrono 0.4.45 / ulid 3.0.0 / tracing 0.1.44 /
tracing-subscriber 0.3.23 / figment 0.10.19 / validator 0.21.0 / mockall 0.15.0 /
tower 0.5.3 / tower-http 0.7.1 / utoipa 6.0.0 / utoipa-swagger-ui 10.0.2 /
rust-embed 8.14.0 / argon2 0.6.0 / fred 10.1.0 / calamine 0.40.0 /
rust_xlsxwriter 0.105.0 / qrcode 0.15.0 / image 0.25.10 / fs2 0.4.3。

注意 API 变更：sea-orm 2.x、utoipa 6.x、ulid 3.x、axum 0.8 与旧版有差异，按实际编译错误适配，
但不得改动根 `Cargo.toml` 的版本号；缺依赖向 controller 报告。

## 7. Agent 所有权（并行互不覆盖）

- Agent-CORE：`crates/core/**`（§2.1~2.5 的实现 + 单测）
- Agent-INFRA：`crates/store/**`、`crates/jobs/**`、`crates/queue/**`（§2.6 + ticker/队列）
- Agent-WEB：`crates/entity/**`、`crates/db/**`、`crates/migration/**`、`crates/api/**`、`migrations/**`、`deploy/**`
- 测试 agent：`crates/*/tests/**` 或根 `tests/**`（独立文件，不覆盖实现）
- 审查 agent：只读，产出报告到 `.agents/review-report.md`

## 8. 代码规范（所有 agent 必须遵守）

### 8.1 模型字段必须有注释
- 每一个模型/结构体（DTO、实体、领域结构、枚举）的**每个字段**都必须有文档注释（`///`），说明该字段的含义、取值范围与单位。
- 枚举的每个变体也要有注释。
- 例外：`struct` 的私有实现细节字段仍建议注释；公开 API 的字段强制要求。

### 8.2 枚举字段必须用枚举类型
- 表示有限取值集合的字段（题型 `radio/multiple/judge/essay`、难度 `easy/medium/hard`、考试状态 0~5、卷面条目 `fixed/random/adhoc`、判分策略 `no_partial/partial`、答卷状态、提交方式 `manual/timeout`、事件类型、管理员状态、切屏/审计动作等）禁止用裸 `String`/`i32` 表示，必须定义 Rust `enum` 并 `#[derive(Serialize, Deserialize)]`（字符串枚举用 `#[serde(rename_all = "snake_case")]` 等）。
- **entity 层也必须枚举化**：sea-orm 2.x 支持 `DeriveActiveEnum` 把枚举直接映射到数据库列，禁止以「受 ORM 映射约束」为由保留裸 `String`/`i32`。允许为此做较大范围改动（含仓储查询条件、迁移列类型）。
- **唯一例外**：字段取值本质开放、数量不固定、会随业务增长扩展的数据，例如「选项内容」「题干」「名称」「标签」「备注」「自由文本答案」「外部 ID」等——这类字段保留 `String`。
  - 选项的**标签**（A/B/C/D、判断题 T/F）若确为有限集合可用枚举；但选项的**内容**是开放文本，保留 `String`。
  - 判断标准：若该字段的取值集合可由代码穷举且不会随业务数据增长，就用枚举；否则保留 `String`。
- 枚举需实现从/到字符串的转换（`FromStr`/`Display`/`as_str()`），供 serde 与 DB 列互转；对外 JSON 格式保持兼容（snake_case 字符串或既有数值）。
- 前端对应字段使用 TypeScript 联合字面量类型（已满足）。

### 8.3 注释只写事实
- 代码注释（含文档注释、行内注释、测试注释）**只描述代码本身的事实**：这个字段/函数是什么、做什么、为什么这样实现、输入输出契约。
- **禁止**在注释里出现：`Spec §x`、`契约 §x`、`审查`、`Ruling`、`修复`、`改为`、`之前`、`现在`、`新增`、`原实现`、`坏路径 N` 等与文档章节或变更历史关联的表述。
- 测试名可以描述被测行为（如 `multi_select_partial_half_score`），但测试内注释同样只写事实。
- 模块级 `//!` 注释只描述模块职责，不引用任何外部文档编号。

> 说明：上述规范自即日起生效；已完成的代码需按此整改，进行中的代码从现在起遵守。
