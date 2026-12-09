-- 培训考试系统初始表结构
-- 与 crates/migration 中的 sea-query 定义一致，供人工核对与跨库参考。

CREATE TABLE admin_user (
  id            INTEGER PRIMARY KEY,
  username      TEXT NOT NULL UNIQUE,
  password_hash TEXT NOT NULL,
  status        INTEGER NOT NULL DEFAULT 1,
  created_at    TEXT NOT NULL
);

CREATE TABLE question_bank (
  id          INTEGER PRIMARY KEY,
  name        TEXT NOT NULL,
  description TEXT,
  status      INTEGER NOT NULL DEFAULT 1,
  created_at  TEXT NOT NULL
);

CREATE TABLE question (
  id          INTEGER PRIMARY KEY,
  public_id   TEXT NOT NULL DEFAULT '',
  bank_id     INTEGER NOT NULL,
  type        TEXT NOT NULL,
  stem        TEXT NOT NULL,
  score_x100  INTEGER NOT NULL,
  analysis    TEXT,
  difficulty  TEXT NOT NULL,
  status      INTEGER NOT NULL DEFAULT 1,
  created_at  TEXT NOT NULL
);
CREATE INDEX idx_question_bank ON question(bank_id);
CREATE UNIQUE INDEX uq_question_public_id ON question(public_id);
CREATE INDEX idx_question_type ON question(bank_id, type, difficulty);

CREATE TABLE question_option (
  id          INTEGER PRIMARY KEY,
  question_id INTEGER NOT NULL,
  label       TEXT NOT NULL,
  content     TEXT NOT NULL,
  is_correct  INTEGER NOT NULL DEFAULT 0,
  sort        INTEGER NOT NULL
);
CREATE INDEX idx_option_question ON question_option(question_id);

CREATE TABLE paper (
  id                INTEGER PRIMARY KEY,
  name              TEXT NOT NULL,
  total_score_x100  INTEGER NOT NULL,
  shuffle_questions INTEGER NOT NULL DEFAULT 0,
  shuffle_options   INTEGER NOT NULL DEFAULT 0,
  status            INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL
);

CREATE TABLE paper_part (
  id             INTEGER PRIMARY KEY,
  paper_id       INTEGER NOT NULL,
  kind           TEXT NOT NULL,
  question_id    INTEGER,
  adhoc_snapshot TEXT,
  score_x100     INTEGER,
  bank_id        INTEGER,
  question_type  TEXT,
  difficulty     TEXT,
  count          INTEGER,
  per_score_x100 INTEGER,
  sort           INTEGER NOT NULL
);
CREATE INDEX idx_part_paper ON paper_part(paper_id, sort);

CREATE TABLE exam (
  id                    INTEGER PRIMARY KEY,
  public_id             TEXT NOT NULL UNIQUE,
  name                  TEXT NOT NULL,
  session_name          TEXT NOT NULL,
  paper_id              INTEGER NOT NULL,
  earliest_enter_at     TEXT NOT NULL,
  latest_enter_at       TEXT NOT NULL,
  duration_minutes      INTEGER NOT NULL,
  notice                TEXT,
  pass_score_x100       INTEGER NOT NULL,
  unified_password_hash TEXT NOT NULL,
  multi_score_strategy  TEXT,
  paper_template        TEXT,
  status                INTEGER NOT NULL DEFAULT 0,
  created_at            TEXT NOT NULL,
  updated_at            TEXT NOT NULL
);
CREATE INDEX idx_exam_status ON exam(status, earliest_enter_at);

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

CREATE TABLE answer_sheet (
  id                     INTEGER PRIMARY KEY,
  public_id              TEXT NOT NULL UNIQUE,
  exam_id                INTEGER NOT NULL,
  candidate_id           INTEGER NOT NULL,
  paper_snapshot         TEXT NOT NULL,
  started_at             TEXT NOT NULL,
  submit_at              TEXT,
  submit_type            TEXT,
  objective_score_x100   INTEGER NOT NULL DEFAULT 0,
  subjective_score_x100  INTEGER NOT NULL DEFAULT 0,
  total_score_x100       INTEGER NOT NULL DEFAULT 0,
  is_pass                INTEGER,
  status                 TEXT NOT NULL,
  score_attempts         INTEGER NOT NULL DEFAULT 0,
  score_error            TEXT,
  graded_at              TEXT,
  UNIQUE (exam_id, candidate_id)
);
CREATE INDEX idx_sheet_status ON answer_sheet(exam_id, status);

CREATE TABLE answer_item (
  id                INTEGER PRIMARY KEY,
  public_id         TEXT NOT NULL UNIQUE,
  sheet_id          INTEGER NOT NULL,
  question_id       INTEGER,
  question_snapshot TEXT NOT NULL,
  answer            TEXT,
  score_x100        INTEGER,
  is_correct        INTEGER,
  graded_by         INTEGER,
  graded_at         TEXT,
  comment           TEXT,
  UNIQUE (sheet_id, question_id)
);
CREATE INDEX idx_item_sheet ON answer_item(sheet_id);

CREATE TABLE exam_event (
  id          INTEGER PRIMARY KEY,
  sheet_id    INTEGER NOT NULL,
  event_type  TEXT NOT NULL,
  occurred_at TEXT NOT NULL,
  detail      TEXT
);
CREATE INDEX idx_event_sheet ON exam_event(sheet_id, occurred_at);

CREATE TABLE audit_log (
  id         INTEGER PRIMARY KEY,
  operator   TEXT NOT NULL,
  action     TEXT NOT NULL,
  target     TEXT,
  detail     TEXT,
  ip         TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE app_setting (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
