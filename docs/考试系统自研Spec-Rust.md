# 培训考试系统 自研 Spec（Rust）

版本：v2.5（新增数据库自动建库配置 create_if_missing；含依赖最新版、卷面冻结、考试预览与动态须知）
日期：2026-12-09
配套：《考试系统需求文档.md》《考试系统原型.html》

范围：后台管理端 + 考生端 H5；本地/私有化部署，单组织单租户，仅中文；不对外销售、不做第三方托管。

---

## 1. 范围与硬约束

### 1.1 做什么

- 管理员：题库、组卷、建考试、导名单、发二维码、按场次阅卷、按场次看成绩、系统设置。
- 考生：扫码进入本场 → 账号 + 本场统一密码登录 → 看须知 → 答题 → 交卷 → 看成绩单；再次进入直接看成绩单。
- 部署：单二进制 + 一个配置文件 + 一个数据库文件；可上外网（部署方式不限，反代/隧道均可）。

### 1.2 硬约束

| 约束 | 说明 |
| --- | --- |
| 单文件分发 | 前端资源 `rust-embed` 打进二进制；`musl` 静态链接产出单文件 |
| 低资源 | 目标普通 1C2G 服务器，常驻内存几十 MB |
| 数据库可切换 | 默认 SQLite；可切 PostgreSQL / MySQL；只用公共 SQL 子集 |
| 默认单实例 | 允许 k8s 多副本，但必须 PG/MySQL + Redis，启动即校验 |
| 认证 | Session 走请求头 `X-Session-Id`；不用 Cookie、不用 JWT；Redis 或内存存储 |
| 对外标识 | 考生可见标识统一 ULID，不暴露内部自增 id |
| 语言 | Rust（本 Spec 只描述 Rust 实现） |

---

## 2. 技术栈

| 层 | 选型（crates.io 最新版本，2026-12-09） | 说明 |
| --- | --- | --- |
| 运行时 | tokio 1.54 | 全功能 |
| Web | axum 0.8.9 | 路由、提取器、中间件 |
| 中间件 | tower 0.5 | axum 底层中间件栈 |
| ORM | sea-orm 2.0.4 | sqlx-sqlite / sqlx-postgres / sqlx-mysql |
| 迁移 | sea-orm-migration 2.0.4 | Rust 写迁移，自动适配方言 |
| 序列化 | serde 1.0 / serde_json 1.0 | |
| 错误 | thiserror 2.0 + anyhow 1.0 | 领域错误与基础设施错误分离 |
| 日志 | tracing 0.1 / tracing-subscriber 0.3 | stdout：文本（默认）或 JSON，由 `log.format` 配置 |
| 配置 | figment 0.10 | 内置默认值 + TOML 文件（不使用环境变量） |
| 时间 | chrono 0.4 | 统一 UTC |
| 密码 | argon2 0.6 | 管理员口令、本场统一口令 |
| Excel | calamine 0.40（读）/ rust_xlsxwriter 0.105（写） | 名单导入；题库导出；成绩导出 CSV |
| 二维码 | qrcode 0.15 + image 0.25 | 内容为考试链接 `/e/{public_id}` |
| ULID | ulid 3.0 | 26 位对外标识：考试、答卷、逐题答案 |
| 静态资源 | rust-embed 8.14 | 打包 `web/dist` |
| 存储 | 自实现 `Store` trait | 内存 / Redis 两套实现 |
| Redis | fred 10.1 | 仅 `cluster` 模式启用 |
| 文件锁 | fs2 0.4 | `standalone` 防止同机重复启动 |
| 测试 | sea-orm MockDatabase | 单测不连库，集成测双库；testcontainers 未纳入依赖，集成测试用真实 DSN 手动跑 |

---

## 3. 目录结构

```
exam/
├── Cargo.toml                     # workspace
├── crates/
│   ├── api/                       # axum 应用
│   │   ├── src/bin/server.rs      # 服务入口
│   │   ├── src/bin/job.rs         # CLI：migrate / advance / settle-expired / score / check-config
│   │   ├── src/router.rs
│   │   ├── src/state.rs
│   │   ├── src/middleware/        # 会话、审计、错误映射
│   │   └── src/handler/
│   │       ├── admin/             # 管理端
│   │       └── exam/              # 考生端
│   ├── core/                      # 纯业务逻辑，不依赖 DB
│   │   ├── scoring/               # 判分策略
│   │   ├── sampling/              # 抽题与一致性校验
│   │   ├── rules/                 # 时间窗、状态机
│   │   └── error.rs
│   ├── entity/                    # sea-orm 数据模型
│   ├── db/                        # 连接、仓储实现、方言分支
│   ├── migration/                 # sea-orm-migration
│   ├── jobs/                      # ticker、租约锁、两阶段结算
│   ├── queue/                     # 进程内异步判分队列
│   ├── store/                     # Store trait + memory / redis
│   └── types/                     # DTO / 信封结构
├── migrations/                   # 已废弃（已合并到 crates/migration）
├── web/                           # Vite + React
│   ├── admin/                     # 管理端（4 个一级导航）
│   ├── exam/                      # 考生端 H5
│   └── shared/
├── deploy/
└── docs/
```

依赖方向：`api → core → db`；`jobs`、`queue` 复用 `core`；`core` 不引入 ORM，判分与抽题可脱离数据库单测。

---

## 4. 运行模式

| 模式 | 数据库 | 存储 | 说明 |
| --- | --- | --- | --- |
| `standalone`（默认） | SQLite / PostgreSQL / MySQL | 内存（配置 Redis 时用 Redis） | 单实例，数据库任选 |
| `cluster` | PostgreSQL / MySQL | 仅 Redis | 多副本，SQLite 拒绝启动 |

启动校验（任一不满足即退出，不提供降级）：

1. `mode=cluster` 且驱动为 SQLite → 失败
2. `mode=cluster` 且存储实现不是 Redis → 失败
3. `mode=cluster` 且未配置 Redis 地址 → 失败
4. `standalone` 使用文件型 SQLite 时，对数据目录下 `exam.db.lock` 取排他锁，拿不到即退出；PostgreSQL / MySQL 不取文件锁

Redis 库号可通过 URL 路径（`redis://host:6379/3`）或 `redis.database` 指定；两者同时存在时以 `redis.database` 为准。配置了 `redis.url` 即使用 Redis Store，连接失败启动即退出。

Redis 拓扑由 URL scheme 决定：`redis://` 为单机或主从直连（连主节点），`redis-sentinel://` 为主从高可用（Sentinel，需 `sentinelServiceName`），`redis-cluster://` 为分片（Redis Cluster，仅支持 database 0）。

`cluster` 下迁移由独立 Job / InitContainer 执行 `job migrate`（server 不自动迁移，首次启动/升级必须先跑）；`standalone` 启动时自动迁移。
- 文件型 SQLite：连接串指向的文件不存在时，按 `database.create_if_missing`（默认 `true`）自动创建文件及父目录；设为 `false` 时连接失败并退出，避免 DSN 拼写错误被静默建空库。内存库与 PG/MySQL 不受此开关影响。

---

## 5. 数据模型

### 5.1 ID 与 ULID 约定

- 主键统一 `INTEGER PRIMARY KEY`（SQLite rowid 别名 / PostgreSQL IDENTITY / MySQL AUTO_INCREMENT），只用于内部关联和管理端接口。
- 对外标识统一 ULID（26 位 Crockford Base32，时间有序）：

| 字段 | 对外用途 |
| --- | --- |
| `exam.public_id` | 考试链接 `/e/{public_id}`、考生登录参数 |
| `answer_sheet.public_id` | 考生端续答、交卷、查成绩 |
| `answer_item.public_id` | 考生端逐题保存 `PUT /answers/{public_id}` |

- ULID 列建唯一索引；内部外键仍用自增 id。
- 管理端接口、后台页面全部用自增 id，不接受 ULID 冒充。
- 考生端接口只接受 ULID，任何自增 id 都不出现在响应中。
- 补考：作废旧答卷（`answer_sheet` 与 `answer_item` 逻辑删除或物理删除），重新生成新的 `public_id`；旧链接仍指向同一 `exam`，不指向答卷。
- **卷面冻结**：考试发布（状态离开草稿）时把试卷冻结为 `exam.paper_template`；此后开考、判分、阅卷、成绩一律只读该模板，不再读 `paper` / `paper_part` / `question`。

分数统一存整数（×100）。JSON 字段存 `TEXT`。时间存 RFC3339 UTC。

### 5.2 DDL

```sql
-- 管理员
CREATE TABLE admin_user (
  id            INTEGER PRIMARY KEY,
  username      TEXT NOT NULL UNIQUE,
  password_hash TEXT NOT NULL,          -- argon2
  status        INTEGER NOT NULL DEFAULT 1,
  created_at    TEXT NOT NULL
);

-- 题库（支持多个，题库页左右分栏）
CREATE TABLE question_bank (
  id          INTEGER PRIMARY KEY,
  name        TEXT NOT NULL,
  description TEXT,
  status      INTEGER NOT NULL DEFAULT 1,
  created_at  TEXT NOT NULL
);

-- 题目与选项（题目必须归属某个题库）
CREATE TABLE question (
  id          INTEGER PRIMARY KEY,
  bank_id     INTEGER NOT NULL,
  type        TEXT NOT NULL,            -- radio / multiple / judge / essay
  stem        TEXT NOT NULL,
  score_x100  INTEGER NOT NULL,
  analysis    TEXT,
  difficulty  TEXT NOT NULL,            -- easy / medium / hard
  status      INTEGER NOT NULL DEFAULT 1,
  created_at  TEXT NOT NULL
);
CREATE INDEX idx_question_bank ON question(bank_id);
CREATE INDEX idx_question_type ON question(bank_id, type, difficulty);

CREATE TABLE question_option (
  id          INTEGER PRIMARY KEY,
  question_id INTEGER NOT NULL,
  label       TEXT NOT NULL,            -- A / B / C / D；判断题固定 T / F
  content     TEXT NOT NULL,
  is_correct  INTEGER NOT NULL DEFAULT 0,
  sort        INTEGER NOT NULL
);
CREATE INDEX idx_option_question ON question_option(question_id);

-- 试卷（固定题 / 随机规则 / 自建题混排，不再区分固定卷/随机卷）
CREATE TABLE paper (
  id               INTEGER PRIMARY KEY,
  name             TEXT NOT NULL,
  total_score_x100 INTEGER NOT NULL,
  shuffle_questions INTEGER NOT NULL DEFAULT 0,
  shuffle_options   INTEGER NOT NULL DEFAULT 0,
  status           INTEGER NOT NULL DEFAULT 1,
  created_at       TEXT NOT NULL
);

-- 组卷条目：sort 即考生题序
CREATE TABLE paper_part (
  id             INTEGER PRIMARY KEY,
  paper_id       INTEGER NOT NULL,
  kind           TEXT NOT NULL,          -- fixed / random / adhoc
  question_id    INTEGER,                -- kind=fixed
  adhoc_snapshot TEXT,                   -- kind=adhoc：题干/选项/答案/分值/解析 JSON
  score_x100     INTEGER,                -- fixed / adhoc 的本题分值
  bank_id        INTEGER,                -- kind=random，空表示全部题库
  question_type  TEXT,                   -- kind=random
  difficulty     TEXT,                   -- kind=random，空表示不限
  count          INTEGER,                -- kind=random 抽取数量
  per_score_x100 INTEGER,                -- kind=random 每题分值
  sort           INTEGER NOT NULL
);
CREATE INDEX idx_part_paper ON paper_part(paper_id, sort);

-- 考试场次
CREATE TABLE exam (
  id                    INTEGER PRIMARY KEY,
  public_id             TEXT NOT NULL UNIQUE,   -- ULID：链接 /e/{public_id}
  name                  TEXT NOT NULL,
  session_name          TEXT NOT NULL,          -- 如「第 3 场」
  paper_id              INTEGER NOT NULL,
  earliest_enter_at     TEXT NOT NULL,
  latest_enter_at       TEXT NOT NULL,
  duration_minutes      INTEGER NOT NULL,
  notice                TEXT,
  pass_score_x100       INTEGER NOT NULL,
  unified_password_hash TEXT NOT NULL,          -- argon2，本场统一口令
  multi_score_strategy  TEXT,                   -- NULL 跟随全局；no_partial / partial
  paper_template        TEXT,                   -- 卷面模板快照（发布时冻结，之后不再读 paper/question）
  status                INTEGER NOT NULL DEFAULT 0,
  -- 0 草稿 1 已发布 2 进行中 3 已结束 4 待阅卷 5 已阅卷
  created_at            TEXT NOT NULL,
  updated_at            TEXT NOT NULL
);
CREATE INDEX idx_exam_status ON exam(status, earliest_enter_at);

-- 名单属于单场考试：一场一份，不建全局考生表
CREATE TABLE exam_candidate (
  id            INTEGER PRIMARY KEY,
  exam_id       INTEGER NOT NULL,
  name          TEXT NOT NULL,
  account       TEXT NOT NULL,
  dept          TEXT,
  status        INTEGER NOT NULL DEFAULT 1,
  attempt_limit INTEGER NOT NULL DEFAULT 1,
  attempts_used INTEGER NOT NULL DEFAULT 0,
  UNIQUE (exam_id, account)
);
CREATE INDEX idx_candidate_exam ON exam_candidate(exam_id);

-- 答卷
CREATE TABLE answer_sheet (
  id                   INTEGER PRIMARY KEY,
  public_id            TEXT NOT NULL UNIQUE,   -- ULID：续答/交卷/查分
  exam_id              INTEGER NOT NULL,
  candidate_id         INTEGER NOT NULL,
  paper_snapshot       TEXT NOT NULL,          -- 抽题结果与分值快照
  started_at           TEXT NOT NULL,          -- 进入即计时
  submit_at            TEXT,
  submit_type          TEXT,                   -- manual / timeout
  objective_score_x100 INTEGER NOT NULL DEFAULT 0,
  subjective_score_x100 INTEGER NOT NULL DEFAULT 0,
  total_score_x100     INTEGER NOT NULL DEFAULT 0,
  is_pass              INTEGER,                -- NULL 未判完
  status               TEXT NOT NULL,          -- in_progress / submitted / pending_grading / graded / score_failed
  score_attempts       INTEGER NOT NULL DEFAULT 0,
  score_error          TEXT,
  graded_at            TEXT,
  UNIQUE (exam_id, candidate_id)
);
CREATE INDEX idx_sheet_status ON answer_sheet(exam_id, status);

-- 逐题答案
CREATE TABLE answer_item (
  id                INTEGER PRIMARY KEY,
  public_id         TEXT NOT NULL UNIQUE,      -- ULID：PUT /answers/{public_id}
  sheet_id          INTEGER NOT NULL,
  question_id       INTEGER,                   -- 自建题可为空
  question_snapshot TEXT NOT NULL,             -- 题干/选项/分值的当次快照
  answer            TEXT,                      -- JSON：选项集合或文本
  score_x100        INTEGER,
  is_correct        INTEGER,
  graded_by         INTEGER,
  graded_at         TEXT,
  comment           TEXT,
  UNIQUE (sheet_id, question_id)              -- question_id 为空（自建题）时由应用层保证一题一条
);
CREATE INDEX idx_item_sheet ON answer_item(sheet_id);

-- 行为记录
CREATE TABLE exam_event (
  id          INTEGER PRIMARY KEY,
  sheet_id    INTEGER NOT NULL,
  event_type  TEXT NOT NULL,                   -- enter / switch_screen / exit_fullscreen / submit / resume
  occurred_at TEXT NOT NULL,
  detail      TEXT
);
CREATE INDEX idx_event_sheet ON exam_event(sheet_id, occurred_at);

-- 后台操作日志
CREATE TABLE audit_log (
  id         INTEGER PRIMARY KEY,
  operator   TEXT NOT NULL,
  action     TEXT NOT NULL,
  target     TEXT,
  detail     TEXT,
  ip         TEXT,
  created_at TEXT NOT NULL
);

-- 系统配置（键值）：system_name / default_pass_score_x100 / multi_score_strategy / allow_query / switch_warn_threshold
CREATE TABLE app_setting (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
```

### 5.3 名单模型

| 规则 | 说明 |
| --- | --- |
| 归属 | 每条 `exam_candidate` 必属某一场 `exam`，没有全局考生库 |
| 账号唯一性 | 只在**本场范围内**唯一（`UNIQUE(exam_id, account)`） |
| 同一人多场 | 产生多条记录，各自一份答卷、各自一份成绩，不跨场合并 |
| 导入语义 | 只影响本场：账号为空、文件内重复、本场已存在 → 跳过并返回行号；不删除文件中未出现的旧人员 |
| 复制名单 | 只能选「同一考试名称 + 开始时间早于本场」的场次，按开始时间倒序；复制时按账号去重 |
| 补考 | 针对单个账号：作废旧答卷、`attempts_used += 1`、允许再次登录作答 |

### 5.4 状态机

```
考试：草稿(0) → 已发布(1) → 进行中(2) → 已结束(3) → 待阅卷(4) → 已阅卷(5)
答卷：作答中 → 已交卷 → 待阅卷 → 已出分
                       ↘ 判分异常（人工重判）
```

- 发布：到最早进入时间则直接置「进行中」，否则「已发布」；ticker 每分钟把到点的「已发布」推进为「进行中」。
- 结束：管理员结束 → 「已结束」；若本场存在待阅答卷，同时置「待阅卷」。
- 已阅卷：本场全部答卷 `status=graded` 时自动转换；之后若因补考又出现待阅答卷，回到「待阅卷」。
- 「已交卷」是过渡态，正常瞬间跳过。
- 判分异常停止自动重试，由管理员在成绩详情手动重判。

### 5.5 卷面模板（`exam.paper_template`）

发布时写入，JSON 结构：

```json
{
  "paper_id": 2,
  "name": "安全生产随机卷",
  "total_score_x100": 10000,
  "shuffle_questions": false,
  "shuffle_options": false,
  "parts": [
    {
      "id": 11, "kind": "fixed", "score_x100": 2000, "sort": 1,
      "question": {
        "id": 1, "type": "radio", "stem": "……", "score_x100": 2000,
        "options": [
          {"label": "A", "content": "1 人以上 2 人以下", "is_correct": 1},
          {"label": "B", "content": "3 人以上 10 人以下", "is_correct": 0}
        ],
        "analysis": "……"
      }
    },
    {
      "id": 12, "kind": "random", "bank_id": 1, "question_type": "radio",
      "difficulty": null, "count": 2, "per_score_x100": 1000, "sort": 2,
      "pool": [
        {
          "id": 7, "type": "radio", "stem": "……",
          "options": [{"label": "A", "content": "……", "is_correct": 1}],
          "analysis": "……"
        }
      ]
    },
    {
      "id": 13, "kind": "adhoc", "score_x100": 1000, "sort": 3,
      "question": {"type": "essay", "stem": "……", "options": []}
    }
  ]
}
```

规则：

| 项 | 说明 |
| --- | --- |
| 固定题 | 冻结题目内容、选项、正确答案、解析；行内 `score_x100` 为准 |
| 自建题 | 直接存完整题目 JSON |
| 随机规则 | 冻结规则参数 + 当时的候选池 `pool`；开考只从 `pool` 抽样 |
| 乱序开关 | 一并冻结 |
| 只读 | 发布后本场只读模板；改 `paper` / `question` 不影响本场 |
| 复制试卷 | 复制生成新试卷（新 id、新条目 id、深拷贝内容），不带任何考试引用，可编辑 |

---

## 6. API 设计

统一前缀：管理端 `/api/admin`，考生端 `/api/exam`。

响应信封：

```json
{ "code": 0, "message": "ok", "data": {} }
```

列表统一返回：

```json
{ "items": [], "total": 0, "page": 1, "page_size": 10 }
```

### 6.1 管理端

```
GET    /init/status                   是否已初始化（{ initialized: boolean }）
POST   /init                          首次初始化：账号 + 密码，创建首个管理员并直接建立会话；已初始化返回 40901

POST   /auth/login                    账号 + 密码
POST   /auth/logout
GET    /me

GET    /banks                         题库列表（含题目数，分页）
POST   /banks
PUT    /banks/{id}
DELETE /banks/{id}                    库内仍有题目 → 拒绝

GET    /questions?bank_id=&type=&difficulty=&kw=&page=&page_size=
POST   /questions
PUT    /questions/{id}
DELETE /questions/{id}
POST   /questions/import              上传 Excel，返回成功/跳过明细（含行号）
GET    /questions/export?bank_id=     导出 CSV/Excel

GET    /papers?page=&page_size=
POST   /papers
GET    /papers/{id}                   含条目
PUT    /papers/{id}                   被非草稿考试引用 → 409（需复制为新试卷）
DELETE /papers/{id}                   被考试引用 → 拒绝
POST   /papers/{id}/copy              复制为新试卷（可编辑，不带考试引用）
POST   /papers/{id}/check             组卷校验
POST   /papers/{id}/preview           考生视角预览（不含答案）

GET    /exams?page=&page_size=&kw=
POST   /exams
GET    /exams/{id}
PUT    /exams/{id}
DELETE /exams/{id}                    仅草稿可删
POST   /exams/{id}/publish            校验名单与试卷
POST   /exams/{id}/close
GET    /exams/{id}/qrcode             返回 PNG，内容 /e/{public_id}
GET    /exams/{id}/preview            考生视角卷面（随机规则以占位返回，不含答案）

GET    /exams/{id}/candidates
POST   /exams/{id}/candidates         手工添加
POST   /exams/{id}/candidates/import  上传 Excel
DELETE /exams/{id}/candidates/{cid}
POST   /exams/{id}/candidates/{cid}/retake
GET    /exams/{id}/candidates/copyable  可复制的历史场次
POST   /exams/{id}/candidates/copy      从指定场次复制

GET    /exams/{id}/grading?mode=person|question&page=&page_size=&kw=
                                      返回：{items,total,page,page_size,summary:{pending,graded,total}}
POST   /exams/{id}/grading/sheet       按人提交：{account, scores:[{item_public_id, score, comment}]}
POST   /exams/{id}/grading/question    按题批量：{question_id, scores:[{account, score, comment}]}
GET    /exams/{id}/sheets/{account}    答卷详情（逐题作答与得分）

GET    /exams/{id}/results?kw=&pass=&page=&page_size=
                                      返回：{items,total,page,page_size,stats:{graded,passed,avg,max,min,pending}}
GET    /exams/{id}/results/export      本场 CSV（BOM）
GET    /exams/{id}/results/stats       统计卡片（同 results.stats）
GET    /exams/{id}/results/question-stats  题目正确率（限本场）
POST   /sheets/{public_id}/rescore     判分异常重判

GET    /settings
PUT    /settings
GET    /admins
POST   /admins
PUT    /admins/{id}                    启用/停用、重置密码
GET    /audit-logs?page=&page_size=
```

### 6.2 考生端

```
GET  /entry/{public_id}               考试名称、场次、须知（不含名单、不含题目）
POST /login                           {public_id, account, password}
GET  /session                         考试信息、剩余秒数、是否已交卷、答卷 public_id
GET  /paper                           试卷快照（不含正确答案/解析）
PUT  /answers/{item_public_id}        {answer}
POST /events                          {type, detail}
POST /submit                          {type: manual}
GET  /result                          成绩单
```

### 6.3 分页、筛选与导出契约

| 接口 | 默认 | 允许 | 说明 |
| --- | --- | --- | --- |
| 考试列表 | 10 | 10 / 20 / 50 | `page_size` |
| 题库列表 | 8 | 固定 8 | 左栏固定分页（原型无每页切换） |
| 题目列表 | 10 | 10 / 20 / 50 | 切库/改筛选回第 1 页 |
| 试卷列表 | 10 | 10 / 20 / 50 | |
| 阅卷·按人 | 10 | 10 / 20 / 50 | 与按题页码独立 |
| 阅卷·按题 | 10 | 10 / 20 / 50 | 与按人页码独立 |
| 成绩列表 | 10 | 10 / 20 / 50 | 改筛选回第 1 页 |

- 页码越界自动钳制到最后一页；总数变化后仍保证当前页有数据或回退。
- 排序：考试按创建/开始时间倒序；答卷按交卷时间倒序；题目按创建时间；成绩按交卷时间倒序。
- 导出（CSV）：UTF-8 带 BOM，文件名含场次，例如 `成绩导出-第 1 场.csv`；只导出本场已出分答卷。

### 6.4 错误码

| code | 含义 |
| --- | --- |
| 0 | 成功 |
| 40001 | 参数错误 |
| 40101 | 未登录 / 会话失效 |
| 40102 | 已在其他设备登录（`E_OTHER_DEVICE`） |
| 40301 | 无权限 |
| 40401 | 资源不存在（含 ULID 不存在） |
| 40901 | 状态冲突（重复交卷、已结束等） |
| 40902 | 资源被引用（试卷被非草稿考试引用，禁止编辑/删除） |
| 42201 | 组卷校验失败（`E_PAPER_INVALID`） |
| 42202 | 名单校验失败 |
| 50001 | 内部错误 |

---

## 7. 认证与会话

- 会话 ID 走请求头 `X-Session-Id`；不使用 Cookie、不使用 JWT。
- 存储抽象 `Store`：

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
```

- 键规范：

| 用途 | 键 | TTL |
| --- | --- | --- |
| 管理端会话 | `sess:admin:{sid}` | 8h |
| 考生会话 | `sess:cand:{sid}` | 考试时长 + 10min |
| 考生当前会话 | `sess:cur:{candidate_id}` | 同上 |
| 判分队列去重 | `cache:score_pending:{sheet_id}` | 10min |
| 任务锁 | `job:lock:exam-ticker`（调度器与 `job advance/settle-expired/score` 共用） | 60s，执行中续期 |

- 单设备互踢：考生登录写 `sess:cand:{sid}` 并覆盖 `sess:cur:{candidate_id}`；请求校验 sid 与 current 一致，不一致返回 `40102`。
- 管理端没有单设备限制；所有管理端接口都要求管理员会话。
- 考生端前端把 sid 存 `sessionStorage`；管理端存 `localStorage`。
- 考生端本地缓存只保存：`examUlid`、`attemptId`（答卷 ULID）、账号、答案、标记、题号、开始时间；不保存内部自增 id。

---

## 8. 关键流程

### 8.1 组卷与抽题

组卷条目按 `sort` 顺序即考生题序：

1. `fixed`：取模板中冻结的题目快照，分值取本行 `score_x100`。
2. `adhoc`：取 `adhoc_snapshot`，不查题库。
3. `random`：从模板中冻结的候选池洗牌取 `count` 道，分值 `per_score_x100`；候选池在发布时生成，之后题库变动不影响本场。

校验规则（保存与发布前都跑）：

- 随机规则过滤后题量 ≥ `count`；
- 固定题仍存在；
- 自建题题干、选项、正确答案、分值完整；
- 卷面总分 = `paper.total_score_x100`；
- 单题分值 > 0，及格线 ≤ 总分。

失败返回 `42201 E_PAPER_INVALID` 与具体原因，不落残卷。

一人一卷：随机部分以 `candidate.account` 作为种子洗牌，同一考生重进题目不变，各卷总分与题型结构一致；固定题与自建题对所有考生相同。题目乱序/选项乱序开关开启时覆盖自定义顺序。

### 8.2 发布考试

前置条件：本场名单 ≥ 1 人；组卷校验通过；时间窗合法（`earliest < latest`）。

- 发布时把试卷冻结为 `exam.paper_template`：固定题与自建题存题目内容快照，随机规则存当时的候选池快照；冻结后本场不再读取原试卷与题库。
- 到最早进入时间 → `status=ongoing`；否则 `status=published`。
- 发布后二维码可用，链接为 `/e/{exam.public_id}`。
- 发布即锁定：`PUT /papers/{id}` 对被本场引用的试卷返回 409；`PUT /exams/{id}` 不允许改 `paper_id`。

### 8.3 开考

```
POST /exam/login {public_id, account, password}
  ├─ 按 public_id（ULID）查 exam；不存在 → 40401
  ├─ 校验 now ∈ [earliest_enter_at, latest_enter_at]
  ├─ 校验 exam_candidate(exam_id, account) 存在且 status=1
  ├─ 校验 unified_password（argon2）
  ├─ 查 answer_sheet(exam_id, candidate_id)
  │    ├─ 存在且 status != in_progress → 返回 finished=true（看成绩单）
  │    └─ 不存在 → 抽题、写 paper_snapshot、建 answer_sheet(in_progress, public_id=ULID)
  │         └─ 为每条答案生成 answer_item(public_id=ULID, question_snapshot)
  └─ 写会话，返回 sid + answer_sheet.public_id
```

- 抽题结果写入 `answer_sheet.paper_snapshot`（含自建题内容）；重进、判分、阅卷、成绩均以该快照为准。
- 试卷本身只在发布冻结时读一次：`exam.paper_template` 固化固定题/自建题内容与随机规则候选池，开考后不再读 `paper` / `question`。
- 登录接口不返回本场名单，避免泄露他人信息（原型为演示需要在登录页展示了名单，实现时去掉）。
- 单账号单设备：新登录踢掉旧会话。

### 8.4 答题与保存

- 每题作答即 `PUT /answers/{item_public_id}`，写 `answer_item.answer`。
- 服务端返回 `remaining_seconds`；前端每 30 秒对时一次。
- 刷新/重进：`GET /session` 返回剩余秒数、已答明细、题序，前端还原；本地按 `examUlid` + `attemptId` 匹配。
- 答案存 JSON：单选/判断 `["A"]`，多选 `["A","C"]`，主观题字符串。

### 8.5 倒计时与超时

- 剩余时间 = `duration_minutes * 60 - (now - started_at)`，服务端计算，不信任前端。
- 进入即计时，中途退出不暂停；晚进入仍享完整时长。
- 剩余 5 分钟前端提示；到 0 自动交卷（`submit_type=timeout`）。
- 服务端 ticker 兜底结算（见第 10 节）。

### 8.6 交卷与判分

```
POST /exam/submit
  ├─ 条件更新 answer_sheet: status='submitted', submit_at=now, submit_type='manual'
  │    WHERE status='in_progress'；影响 0 行 → 已交卷，直接返回成功（幂等）
  ├─ 投递判分任务到进程内队列（非阻塞，满了丢弃，由 ticker 兜底）
  └─ 立即返回 200 {"submitted": true}
```

判分是纯函数：输入 `question_snapshot` + `answer` + 策略，输出得分。

| 题型 | 规则 |
| --- | --- |
| 单选 / 判断 | 选中项与正确答案完全一致 → 满分，否则 0 |
| 多选 | 全对 → 满分；少选且无错选 → `partial` 得半分 / `no_partial` 得 0；含错选 → 0 |
| 主观 | 不自动判分，`score_x100 = NULL` |

判分完成：

- 无主观题 → `total = objective`，`is_pass = total >= pass_score`，`status = graded`
- 有主观题 → `status = pending_grading`

失败处理：`score_attempts += 1`，写 `score_error`；连续 3 次失败 → `status = score_failed`，管理员在成绩详情手动重判（重置计数后重跑判分）。

### 8.7 阅卷（按场次）

- 入口：考试列表某一场的「阅卷」，不设全局阅卷队列；接口 `GET /exams/{id}/grading`。
- 只列本场答卷与本场主观题；列表行显示本场待阅份数角标。
- 题目一律来自 `answer_sheet.paper_snapshot`，不回查当前试卷；改卷/改题不影响已开始场次的阅卷视图。
- 两种视图，页码与每页条数互相独立：

| 视图 | 内容 | 操作 |
| --- | --- | --- |
| 按人 | 本场全部答卷（含已出分），按交卷时间倒序 | 待阅 → 打开批阅弹窗；已出分 → 查答卷 |
| 按题 | 本场未评分的主观题分组（同题多人） | 批量打分 |

- 批阅弹窗：题干、考生作答、满分、得分输入；0 ≤ 得分 ≤ 题目分值，否则拒绝。
- 批量打分：一次提交同题多人的分数；空值跳过，至少一份有效。
- 打分写 `answer_item.score_x100 / graded_by / graded_at / comment`。
- 最后一道主观题打完后：汇总主观分 → 总分 → 及格判定 → `status=graded`；写 `graded_at`。
- 本场全部答卷 `graded` → 考试状态「待阅卷 → 已阅卷」。
- 改分留痕：同一题可重复打分，记录最后一次修改人与时间；审计日志写「提交阅卷 / 批量阅卷」。
- 名单弹窗内可直接对某考生「阅卷 / 查看答卷」，跳转到本场阅卷视图。

### 8.8 成绩与统计（按场次）

- 入口：考试列表某一场的「成绩」，不设全局成绩页。
- 列表列：姓名、账号、客观题、主观题、总分、是否及格、切屏次数、操作（详情）。
- 只统计本场：平均分、最高/最低、及格人数、待阅卷数。
- 筛选：姓名/账号关键词、及格状态（全部/及格/未及格/待阅卷）；改动筛选回到第 1 页。
- 排序：按交卷时间倒序；分页 10/20/50。
- 题目正确率：只统计本场，题目与答案取自 `answer_sheet.paper_snapshot`（不回查当前试卷/题库）；主观题不计正确率；按作答次数排序，最多展示前 12 题。
- 导出：本场已出分答卷，CSV 带 BOM，文件名含场次。
- 答卷详情：逐题题干、题型、分值、考生作答、客观/主观/总分。
- 判分异常答卷显示原因，可手动重判。

### 8.9 名单导入 / 复制 / 补考

- 导入：字段姓名、账号、企业/部门；按账号去重（仅本场）；空账号、文件内重复、本场已存在 → 跳过并返回行号与原因，不阻断其余行；不删除未出现在文件中的旧人员。
- 复制：候选场次 = 同一 `exam.name` 且 `earliest_enter_at` 早于本场，按开始时间倒序；选择一个场次后按账号去重复制。
- 补考：`POST /exams/{id}/candidates/{cid}/retake` → 作废旧答卷、`attempts_used += 1`；考生可重新进入，重新抽题（随机部分按账号种子不变）。
- 移除人员：只移除名单记录，已有答卷保留归档（或按配置一并作废）。

### 8.10 考试预览

- 入口：考试列表每行的「预览」，按考生视角渲染本场卷面。
- 数据源：`exam.paper_template`（草稿考试取当前试卷）。
- 固定题 / 自建题：展示题号、题型、分值、题干、选项（不标正确项）。
- 随机规则：**不展示具体题目**，直接标注「随机」，并展示题库（或全部题库）、题型、难度、抽取数量、每题分值、候选池大小。
- 顶部汇总：总分、各题型数量；副标题展示场次、时长、及格线。
- 预览不返回 `is_correct`、`analysis`，也不触发抽题，不写入任何答卷数据。

### 8.11 考试须知生成

须知不是自由文本，而是由配置动态生成；考试表单里的 `notice` 只是**补充条目**。

生成输入：

| 来源 | 字段 |
| --- | --- |
| 考试配置 | `duration_minutes`、`pass_score_x100`、`notice` |
| 试卷结构 | 题型与题量、总分（按 `paper_template` 统计，随机规则按抽取数量，不触发抽样） |
| 系统配置 | `multi_score_strategy`、`allow_query` |

固定条目（顺序固定，按条件出现）：

1. 本场考试时长 X 分钟，进入后立即计时，中途退出不暂停。
2. 共 N 题，总分 X 分，及格线 Y 分。
3. 题型构成：单选 a 题、多选 b 题、判断 c 题、主观 d 题。（仅列非 0 项）
4. 多选题判分：少选、错选均不得分 / 少选得半分，错选不得分。（仅当有多选题）
5. 主观题由管理员人工阅卷，阅完才能看到最终总分。（仅当有主观题）
6. 系统会记录切屏行为，请勿切换页面。
7. 交卷后不可再次作答，本场仅一次机会。
8. 交卷后可立即查看本场成绩单。／本场不开放考生查分，成绩由管理员统一发布。（按 `allow_query`）

补充条目：

- `exam.notice` 按换行拆分为多条，去空行、去首尾空格，追加在上述条目之后。
- 允许为空；为空时只展示自动生成部分。
- 考试表单提供只读预览，随时长、及格线、关联试卷变化实时重算；正式渲染以保存后的配置为准。

---

## 9. 成绩单

### 9.1 必须展示

| 字段 | 来源 |
| --- | --- |
| 姓名 | `exam_candidate.name` |
| 场次 | `exam.session_name` |
| 考试名称 | `exam.name` |
| 分数 | `answer_sheet.total_score_x100 / 100`（1 位小数） |
| 考试时间 | `submit_at` 与用时（`submit_at - started_at`） |

补充：是否及格、客观题分 / 主观题分、交卷方式、切屏次数。

### 9.2 二次进入

```
登录（或再次扫码）→ answer_sheet.status != in_progress
  → 返回 finished=true + 成绩单数据
  → 前端直接渲染成绩单，不出现答题界面
```

细则：

1. `submitted`：显示"判分中"，前端每 1 秒轮询最多 10 次；仍无结果提示"成绩稍后可查"。
2. `graded`：显示分数、是否及格、时间、用时。
3. `pending_grading`：显示客观分 + "主观题待阅卷"，不显示总分。
4. `score_failed`：显示"成绩处理中，请联系管理员"，不暴露内部错误。
5. 已交卷后不允许重新答题，补考需管理员开放。
6. 后台关闭「允许考生查分」后，成绩单只显示"未开放查询"，不展示分数与分项。

### 9.3 接口

```http
GET /api/exam/result
X-Session-Id: {sid}

200 {
  "code": 0,
  "data": {
    "name": "张伟",
    "session_name": "第 3 场",
    "exam_name": "2026 年度安全生产培训考试",
    "status": "graded",
    "total_score": 86.0,
    "objective_score": 76.0,
    "subjective_score": 10.0,
    "pass_score": 60.0,
    "is_pass": true,
    "started_at": "2026-12-09T09:00:12Z",
    "submit_at": "2026-12-09T09:41:35Z",
    "duration_seconds": 2483,
    "submit_type": "manual",
    "switches": 1,
    "allow_query": true
  }
}
```

---

## 10. 后台任务

进程内 ticker，两种模式都启动；每 60 秒一轮；执行前抢租约锁（内存或 Redis），TTL 60s、每 20s 续期，续期失败立即中止本轮。

同一套阶段也可由 CLI 手动触发，用法 `job <子命令> [config.toml]`：

| 子命令 | 作用 |
| --- | --- |
| `migrate` | 执行数据库迁移；幂等，只连数据库、不连 Redis。`cluster` 首次启动/升级必须由它完成 |
| `advance` | 阶段 A：已到进入时间的 `published` 考试置 `ongoing` |
| `settle-expired` | 阶段 B：结算超时答卷；只改状态，不判分 |
| `score` | 阶段 C：批量判分待判分答卷，按每份答卷所属考试的多选策略（考试级优先，回退全局） |
| `check-config` | 静态校验配置，有问题逐条打印并非 0 退出 |

| 阶段 | 条件 | 动作 |
| --- | --- | --- |
| A 状态推进 | `status=published` 且 `now >= earliest_enter_at` | 置 `ongoing` |
| B 超时结算 | `status=in_progress` 且 `started_at + duration < now` | 置 `submitted`，`submit_type=timeout` |
| C 判分兜底 | `status=submitted` | 同 8.6 判分（跳过已入队的） |

- 所有更新用条件更新（仅当状态为预期值才写），重复执行无副作用。
- 三个写操作子命令（`advance` / `settle-expired` / `score`）与调度器抢同一把锁 `job:lock:exam-ticker`；抢不到时打印「另一个 job 正在运行」并以 0 退出。未配置 Redis（内存 Store）时无法跨进程加锁，子命令跳过锁并打印说明。
- `settle-expired` 只把超时答卷置为 `submitted`，不触发判分：server 在线时由调度器下一轮兜底，server 停机时运维需再跑一次 `job score`。
- 单条坏数据逐条隔离：解析或处理失败只计一次失败并记 `tracing::error!`，继续处理后续答卷，不阻塞整轮。
- 同一答卷连续判分失败 3 次（`score_attempts` 累加）转 `score_failed`，之后不再自动重试，需人工排查并重判。
- `score_failed` 不参与自动重试，只在管理员手动重判后回到判分流程。
- 队列满时不静默丢弃：回滚去重键并打 `warn` 日志，由阶段 C 下一轮兜底；判分接口不对外暴露。

---

## 11. 前端页面

### 11.1 管理端（4 个一级导航）

```
登录
考试管理        列表 / 新建编辑 / 发布 / 结束 / 二维码 / 名单 / 阅卷 / 成绩
题库            左右分栏：题库列表 + 题目列表 / 新建重命名删除 / 导入导出
试卷            列表 / 组卷编辑器 / 校验 / 预览
系统设置        基础配置 / 管理员 / 操作日志
```

**考试管理**

- 列表列：考试名称、场次、进入时间、时长、名单人数、已交卷、状态、操作。
- 卡片：本场参试人数、已交卷、待阅卷、及格率。
- 行操作：预览、阅卷（带待阅角标）、成绩、发布/结束、二维码、名单、编辑、删除（仅草稿）。
- 分页：10/20/50。
- 预览：按考生视角展示卷面，随机规则标注「随机」并展示规则与候选池，不展示具体题目与答案。
- 子视图：阅卷、成绩，均有 `‹ 返回考试列表`，返回保持列表页码。
- 编辑已开始的考试：关联试卷置灰，提示「考试已开始，卷面已冻结，不能更换试卷」。
- 考试表单的「补充须知（可选）」只填额外条目（每行一条）；下方只读预览展示按当前配置自动生成的须知。

**本场名单（弹窗）**

- 手动添加、模拟导入、复制历史名单、移除、开放补考。
- 有答卷的考生显示「阅卷 / 查看答卷」，直接跳到本场阅卷视图。

**题库**

- 左栏：题库列表（名称 + 题量），自身分页（每页 8 个），顶部图标按钮：新建 / 重命名 / 删除；库内有题拒绝删除。
- 右栏：所选题库名称与说明、导入、导出、新增题目、搜索、题型筛选、题目表格、分页（10/20/50）。
- 左右两栏等高；窗口 < 900px 时上下堆叠。

**试卷**

- 列表分页（10/20/50）；列：名称、类型、组成、总分、校验、操作（校验/复制/预览/编辑/删除）。编辑被锁定试卷时提示复制为新试卷。
- 组卷编辑器按考生视角呈现题干与选项，可在该视图内改分值、换题、拖动排序、删除。
- 试卷被非草稿考试引用时禁止编辑（返回 409 / 前端拒绝并提示复制为新试卷）。
- 三种条目混排；选题弹窗支持关键词 + 题库/题型/难度筛选 + 批量暂存区。
- 自建题内嵌编辑且不写入题库；题目/选项乱序开关；实时总分；校验；预览。

**系统设置**

- 基础配置：系统名称、默认及格线、多选判分策略、是否允许考生查分、切屏提醒阈值。
- 基础配置存储于 `app_setting` 表，页面保存后立即生效；不写入 TOML 配置文件。
- 管理员：新增、启用/停用、重置密码。
- 操作日志：最近 50 条，关键操作自动写入。

### 11.2 考生端（H5）

```
扫码进入        按 ULID 定位场次
登录            账号 + 本场统一密码（登录页只显示场次/名称/须知）
考试须知        勾选后开始计时
答题            题号、题型、题干、选项、倒计时、进度
答题卡          未答/已答/标记，可跳题；保存进度并退出；交卷
交卷确认        提示未答数量，二次确认
成绩单          姓名/场次/考试名称/分数/考试时间/用时/客观主观分/是否及格
```

- 须知页展示动态生成的条目 + 补充条目，勾选后开始计时。
- 二次进入只渲染成绩单。
- 切屏/退出全屏记录并提示；成绩单与阅卷列表显示切屏次数。
- 本地缓存使用 `examUlid` + `attemptId`（ULID），不落内部 id。
- 有主观题时先显示"已交卷，等待阅卷"与客观分；阅完后再次进入显示总分。

### 11.3 与原型对照

`考试系统原型.html` 为单文件交互原型（`localStorage`，键 `exam_demo_db_v3`），实现层按本表对齐：

| 原型行为 | 实现要点 |
| --- | --- |
| 左侧 4 个导航（考试管理/题库/试卷/系统设置） | 不设独立阅卷、成绩、工作台页面 |
| 考试列表「阅卷」「成绩」行操作 | `GET /exams/{id}/grading`、`GET /exams/{id}/results` |
| 阅卷按人/按题各自分页 | 两个接口参数独立，页码互不影响 |
| 成绩筛选后回第 1 页 | 后端 `kw/pass/page`，前端重置 page |
| 二维码链接 `/e/{ULID}` | `exam.public_id`；本机演示用 `#/e/{ULID}` |
| H5 存 ULID 续答 | `examUlid` + `attemptId`；后端按 `answer_sheet.public_id` 恢复 |
| 交卷后立即看成绩单 | 交卷立即返回，前端轮询 `/result` |
| 主观题未阅完不出总分 | `pending_grading` 时 `total_score=null` |
| 关查分开关后不显示分数 | `allow_query=false` 时成绩单只显示"未开放查询" |
| 名单内直接阅卷 | 前端跳本场阅卷并打开批阅弹窗 |

原型演示数据：账号 `A001 张伟 / A002 李娜 / A003 王强`，统一密码 `exam2026`；右上角「重置演示数据」复位。原型中二维码为占位图、Excel 导入为内置样本模拟，成绩导出为真实 CSV 下载。

---

## 12. 配置

```toml
[server]
listen = "0.0.0.0:8080"
public_base_url = "https://exam.example.com"

[mode]
mode = "standalone"          # standalone（可用 SQLite / PostgreSQL / MySQL）| cluster（必须 PG/MySQL + Redis）

[database]
dsn = "sqlite://exam.db"
create_if_missing = true     # 文件型 SQLite 库不存在时自动创建（含父目录）；false 则报错退出

[redis]
# 按 URL scheme 选择拓扑：
#   redis://host:6379/3                                            单机 / 主从直连（连主节点）
#   redis-sentinel://host:26379/0?sentinelServiceName=mymaster&node=host2:26379   主从高可用（Sentinel）
#   redis-cluster://host:7000?node=host2:7001&node=host3:7002      分片（Redis Cluster）
url = ""                     # cluster 必填；standalone 配置后使用 Redis Store
# database = 3               # 可选，0-15；显式设置时优先于 URL 路径；Cluster 仅支持 0

[security]
session_admin_ttl_hours = 8

[log]
format = "text"              # text | json，默认 text
```

配置来源仅两层：内置默认值 < TOML 文件（启动时第一个命令行参数传入）。不再从环境变量读取配置。

系统名称、默认及格线、多选判分策略、查分开关、切屏提醒阈值属于业务配置，存储在数据库 `app_setting` 表，由后台「系统设置」页维护，不写入 TOML。

配置文件 JSON Schema 产物为 `deploy/config.schema.json`，由 `just build` 自动生成。

---

## 13. 部署

```yaml
services:
  app:
    image: potato:latest
    ports: ["8080:8080"]
    volumes:
      - "./data:/app/data"
      - "./config.toml:/app/config.toml:ro"   # 可选；镜像内已生成默认配置
```

- 镜像内默认配置使用 `sqlite://data/exam.db`，数据目录挂载到 `/app/data`。
- 迁移：`standalone` 启动执行；`cluster` 由 `job migrate` 执行（server 在 cluster 下不自动迁移，升级前先跑）。
- 备份：SQLite 复制 `exam.db`（先 WAL checkpoint）；PostgreSQL / MySQL 用 `pg_dump` / `mysqldump`。
- 健康检查：`/healthz`（存活）、`/readyz`（数据库 + 判分队列统计）。
- 日志：stdout 文本（默认）或 JSON，由配置 `log.format` 决定。
- 外网访问：反向代理 / 隧道均可；二维码链接基于配置文件中的 `server.public_base_url` 生成。

---

## 14. 测试与验收

| 层 | 内容 |
| --- | --- |
| 单元 | 判分（单选/判断/多选两种策略）、抽题一致性、倒计时、导入去重、分数换算、ULID 生成与格式 |
| 集成 | SQLite 与 PostgreSQL 同一套仓储用例；迁移可执行 |
| 接口 | 登录、名单校验、答题保存、交卷幂等、续答、阅卷（两种视图 + 分页）、成绩（筛选 + 分页 + 导出）、二次进入 |
| 端到端 | 扫码 → 登录 → 须知 → 答题 → 交卷 → 成绩单 → 再次进入看成绩单 |

必须覆盖的坏路径：

1. 用 A 场会话访问 B 场答卷
2. 交卷后重复提交
3. 随机规则题量不足时开考
4. 主观题未阅完查询总分
5. 试卷响应中是否含正确答案/解析
6. 同账号两台设备同时在线
7. 判分连续失败进入 `score_failed` 并人工重判
8. 用自增 id 或伪造 ULID 访问考生端接口
9. 页码越界 / 筛选后页码残留
10. 已结束场次再次登录
11. 补考后旧答卷是否作废
12. 关闭查分后成绩单是否泄漏分数
13. 发布后修改试卷/题库题目，检查已开始场次的开考、阅卷、成绩是否仍按冻结模板
14. 编辑被非草稿考试引用的试卷是否返回 409
15. 已开始考试尝试更换 paper_id 是否被拒绝
16. 考试预览是否把随机规则标为「随机」且不展示具体题目、不含答案
17. 修改时长/及格线/题型/多选策略/查分开关后，须知条目是否同步变化；补充须知是否按行追加

验收要点：

- 交卷后成绩单完整展示姓名、场次、考试名称、分数、考试时间；二次进入不得出现答题界面。
- 阅卷、成绩都只能按场次进入，不存在跨场次列表。
- 所有考生可见链接均为 ULID，响应中不出现内部自增 id。

---

## 15. 需求映射

| 需求 | 覆盖位置 |
| --- | --- |
| FR-Q-01 ~ Q-09 题库 | §5.2、§6.1 `banks/questions`、§11.1 题库 |
| FR-P-01 ~ P-10 试卷 | §5.2 `paper/paper_part`、§8.1、§6.1 `papers`、§11.1 试卷 |
| FR-P-11 ~ P-12 试卷锁定与复制 | §5.5、§6.1 `PUT /papers`、`POST /papers/{id}/copy`、§11.1 试卷 |
| FR-E-01 ~ E-07 建考/时间/名单/二维码 | §5.2 `exam/exam_candidate`、§8.2、§8.9、§6.1 |
| FR-E-08 ~ E-14 状态/补考/分页/阅卷入口/ULID/卷面冻结/预览 | §5.4、§5.5、§8.2、§8.7、§8.9、§8.10、§6.3、§5.1 |
| FR-C-01 ~ C-07 过程控制 | §7、§8.4、§8.5、§8.6、§9.2 |
| FR-M-01 ~ M-09 阅卷 | §8.6、§8.7、§6.1 grading、§6.3 |
| FR-S-01 ~ S-08 成绩 | §8.8、§6.1 results、§6.3 |
| FR-A-01 ~ A-03 系统管理 | §5.2 `admin_user/audit_log/app_setting`、§6.1 |
| FR-U-01 ~ U-10 考生端 | §6.2、§8.3 ~ §8.6、§8.11、§9、§11.2 |

---

## 16. 风险与未实现

| 事项 | 现状 / 应对 |
| --- | --- |
| SQLite 并发写 | WAL + busy_timeout + 写连接串行化；交卷峰值需压测 |
| 多副本误用 SQLite/内存 | 启动即拒绝，不降级 |
| 跨库可切换落空 | CI 双库测试作为合并门槛 |
| 手机端防作弊能力有限 | 只做提醒与记录，产品预期提前对齐 |
| 统一密码被共享 | 水印 + 单设备 + 行为记录兜底 |
| 人员同步接口 | 仅预留，不实现对接 |
| 知识点 | 明确不做 |
| 独立 ID 服务 | 仅预留，不实现；对外标识统一 ULID 已满足 |
| 工作台 | 原型无此页；如需要，后续按「今日考试 / 待阅卷 / 异常答卷」补充 |
| 原型演示差异 | 二维码为占位图、Excel 导入为样本模拟、多选半分策略未演示 |
| 卷面变更 | 发布即冻结 `exam.paper_template`，之后改试卷/改题库不影响本场；仅草稿考试可换卷 |
| 统一口令回显 | 原型在二维码弹窗明文展示统一口令；实现只存 argon2 哈希，不支持回显，只能重置 |
