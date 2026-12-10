/** 前端数据模型：与后端对外 JSON 结构对齐的 DTO 与枚举。 */

/** 管理端内部标识，后端为整数。 */
export type EntityId = string | number;
/** 题目题型。 */
export type QuestionType = 'radio' | 'multiple' | 'judge' | 'essay';
/** 题目难度。 */
export type Difficulty = 'easy' | 'medium' | 'hard';
/** 卷面条目类型。 */
export type PartKind = 'fixed' | 'random' | 'adhoc';
/** 多选判分策略；no_partial 表示少选不得分，partial 表示少选得半分。 */
export type MultiScoreStrategy = 'no_partial' | 'partial';
/** 答卷状态。 */
export type SheetStatus = 'in_progress' | 'submitted' | 'pending_grading' | 'graded' | 'archived' | 'score_failed';
/** 交卷方式。 */
export type SubmitType = 'manual' | 'timeout';

export const TYPE_LABEL: Record<string, string> = {
  radio: '单选题', multiple: '多选题', judge: '判断题', essay: '主观题',
};
export const DIFF_LABEL: Record<string, string> = {
  easy: '简单', medium: '中等', hard: '困难',
};
/** 答卷状态中文标签；未出分（pending_grading / score_failed）不得显示为「未及格」。 */
export const SHEET_STATUS_LABEL: Record<string, string> = {
  in_progress: '作答中',
  submitted: '已交卷',
  pending_grading: '待阅卷',
  graded: '已出分',
  score_failed: '判分异常',
  archived: '已归档',
};
/** 交卷方式中文标签。 */
export const SUBMIT_TYPE_LABEL: Record<string, string> = {
  manual: '手动交卷',
  timeout: '超时交卷',
};

/** 题型选项（后端 PublicOption / FrozenOption 的安全视图）。 */
export interface OptionDTO {
  /** 选项标识，如 A/B/C/D 或判断题 T/F。 */
  label?: string;
  /** 选项标识；等价于 label。 */
  k?: string;
  /** 选项正文。 */
  content: string;
  /** 是否为正确答案；考生端与预览不下发此字段。 */
  correct?: boolean;
}

/** 题目。 */
export interface QuestionDTO {
  /** 题目标识。 */
  id: EntityId;
  /** 所属题库标识。 */
  bank_id?: EntityId;
  /** 所属题库标识。 */
  bankId?: EntityId;
  /** 题型。 */
  type: QuestionType;
  /** 题干文本。 */
  stem: string;
  /** 题目满分，单位：分。 */
  score: number;
  /** 难度。 */
  difficulty: Difficulty;
  /** 答案解析，考生端不下发。 */
  analysis?: string;
  /** 选项列表；主观题为空数组。 */
  options: OptionDTO[];
}

/** 题库。 */
export interface BankDTO {
  /** 题库标识。 */
  id: EntityId;
  /** 题库名称。 */
  name: string;
  /** 题库说明（后端字段名）。 */
  description?: string;
  /** 题库说明。 */
  desc?: string;
  /** 题库内题目数量。 */
  question_count?: number;
}

/** 卷面条目。 */
export interface PaperPartDTO {
  /** 条目标识。 */
  id?: EntityId;
  /** 条目类型。 */
  kind: PartKind;
  /** 条目顺序，从 1 开始。 */
  sort: number;
  /** 固定题引用的题目标识。 */
  qid?: EntityId;
  /** 固定题或自建题的题目快照。 */
  question?: QuestionDTO;
  /** 固定题分值，单位：分。 */
  score?: number;
  /** 随机规则抽取的题库标识，空表示全部题库。 */
  bank_id?: EntityId | null;
  /** 随机规则抽取的题库标识。 */
  bankId?: EntityId | null;
  /** 随机规则限定的题型。 */
  type?: QuestionType;
  /** 随机规则限定的难度，空表示不限。 */
  difficulty?: Difficulty | '';
  /** 随机规则抽取数量。 */
  count?: number;
  /** 随机规则每题分值，单位：分。 */
  per_score?: number;
  /** 随机规则每题分值。 */
  perScore?: number;
  /** 随机规则当前候选池大小。 */
  pool_size?: number;
  /** 冻结卷面的候选题目快照。 */
  pool?: QuestionDTO[];
}

/** 试卷。 */
export interface PaperDTO {
  /** 试卷标识。 */
  id: EntityId;
  /** 试卷名称。 */
  name: string;
  /** 卷面条目列表。 */
  parts: PaperPartDTO[];
  /** 是否开启题目乱序。 */
  shuffle_questions?: boolean;
  /** 是否开启题目乱序。 */
  shuffleQuestions?: boolean;
  /** 是否开启选项乱序。 */
  shuffle_options?: boolean;
  /** 是否开启选项乱序。 */
  shuffleOptions?: boolean;
  /** 试卷总分，单位：分。 */
  total_score?: number;
  /** 组卷校验是否通过。 */
  validation_ok?: boolean;
  /** 组卷校验未通过的首条原因。 */
  validation_issue?: string;
  /** 是否被非草稿考试引用。 */
  referenced?: boolean;
}

/** 分页结果。 */
export interface Page<T> {
  /** 当前页数据。 */
  items: T[];
  /** 总条数。 */
  total: number;
  /** 当前页码，从 1 开始。 */
  page: number;
  /** 每页条数。 */
  page_size: number;
}

/** 考试对外状态码；0=草稿、1=已发布、2=进行中、3=已结束、4=待阅卷、5=已阅卷。 */
export type ExamStatusCode = 0 | 1 | 2 | 3 | 4 | 5;
/** 考试状态，兼容数字码与字符串枚举。 */
export type ExamStatus = ExamStatusCode
  | 'draft' | 'published' | 'ongoing' | 'ended' | 'grading' | 'finished'
  | 'pending_grading' | 'graded' | 'archived';

/** 状态码转数字。 */
export function statusCode(s: ExamStatus): number {
  const map: Record<string, number> = {
    draft: 0, published: 1, ongoing: 2, ended: 3, finished: 3,
    pending_grading: 4, grading: 4, graded: 5, archived: 5,
  };
  return typeof s === 'number' ? s : (map[s] ?? 0);
}
/** 状态码转中文标签。 */
export function statusLabel(s: ExamStatus): string {
  const map: Record<number, string> = {
    0: '草稿', 1: '已发布', 2: '进行中', 3: '已结束', 4: '待阅卷', 5: '已阅卷',
  };
  return map[statusCode(s)] ?? String(s);
}
/** 状态码对应的显示色调。 */
export function statusTone(s: ExamStatus): 'gray' | 'ok' | 'warn' | 'info' {
  const map: Record<number, 'gray' | 'ok' | 'warn' | 'info'> = {
    0: 'gray', 1: 'info', 2: 'ok', 3: 'info', 4: 'warn', 5: 'info',
  };
  return map[statusCode(s)] ?? 'gray';
}

/** 考试。 */
export interface ExamDTO {
  /** 考试标识。 */
  id: EntityId;
  /** 考试对外 ULID。 */
  public_id?: string;
  /** 考试对外 ULID。 */
  ulid?: string;
  /** 考试名称。 */
  name: string;
  /** 场次名称。 */
  session_name?: string;
  /** 场次名称。 */
  session?: string;
  /** 关联试卷标识。 */
  paper_id?: EntityId;
  /** 关联试卷标识。 */
  paperId?: EntityId;
  /** 最早进入时间，RFC3339 字符串。 */
  earliest_enter_at?: string;
  /** 最早进入时间。 */
  earliest?: string;
  /** 最晚进入时间，RFC3339 字符串。 */
  latest_enter_at?: string;
  /** 最晚进入时间。 */
  latest?: string;
  /** 考试时长，单位：分钟。 */
  duration_minutes?: number;
  /** 考试时长，单位：分钟。 */
  duration?: number;
  /** 及格线，百分制整数乘以 100。 */
  pass_score_x100?: number;
  /** 及格线，单位：分。 */
  pass?: number;
  /** 本场统一密码。 */
  unified_password?: string;
  /** 本场统一密码。 */
  password?: string;
  /** 补充须知，每行一条。 */
  notice?: string;
  /** 考试状态。 */
  status: ExamStatus;
  /** 名单人数。 */
  candidate_count?: number;
  /** 已交卷份数。 */
  submitted_count?: number;
  /** 待阅卷份数。 */
  pending_count?: number;
  /** 考生入口完整链接（后端按 public_base_url 生成）。 */
  qr_url?: string;
}

/** 本场考生。 */
export interface CandidateDTO {
  /** 名单记录标识。 */
  id: EntityId;
  /** 考生姓名。 */
  name: string;
  /** 考生账号，本场唯一。 */
  account: string;
  /** 部门名称。 */
  dept?: string;
  /** 是否已有答卷。 */
  has_sheet?: boolean;
  /** 答卷状态。 */
  sheet_status?: SheetStatus;
  /** 已用考试次数。 */
  attempts_used?: number;
}

/** 可复制名单的历史场次。 */
export interface CopyableExamDTO {
  /** 考试标识。 */
  id: EntityId;
  /** 场次名称。 */
  session_name: string;
  /** 最早进入时间。 */
  earliest_enter_at: string;
  /** 名单人数。 */
  candidate_count: number;
  /** 考试状态。 */
  status: ExamStatus;
}

/** 答卷中的逐题作答项。 */
export interface AnswerItemDTO {
  /** 作答项对外 ULID。 */
  item_public_id: string;
  /** 题目标识。 */
  qid?: string;
  /** 题型。 */
  type?: QuestionType;
  /** 题型。 */
  qtype?: QuestionType;
  /** 题干。 */
  stem?: string;
  /** 本题满分，单位：分。 */
  score?: number;
  /** 考生作答；选择题为选项标识数组，主观题为字符串。 */
  answer?: string[] | string;
  /** 客观题得分，单位：分。 */
  objective_score?: number | null;
  /** 主观题得分，单位：分。 */
  subjective_score?: number | null;
  /** 阅卷评语。 */
  comment?: string;
  /** 客观题是否正确。 */
  is_correct?: boolean;
  /** 答案解析。 */
  analysis?: string;
  /** 题目选项（答卷快照）。 */
  options?: OptionDTO[];
}

/** 答卷。 */
export interface SheetDTO {
  /** 考生账号。 */
  account: string;
  /** 考生姓名。 */
  name: string;
  /** 客观题得分，单位：分；未出分（待阅卷 / 判分异常）时为空。 */
  objective_score: number | null;
  /** 主观题得分，单位：分。 */
  subjective_score?: number | null;
  /** 总分，单位：分；待阅卷时为空。 */
  total_score?: number | null;
  /** 是否及格；未出分时为空。 */
  is_pass?: boolean | null;
  /** 答卷状态。 */
  status: SheetStatus;
  /** 交卷时间，RFC3339 字符串；未交卷时为空。 */
  submit_at?: string | null;
  /** 答题用时，单位：秒。 */
  duration_seconds?: number;
  /** 交卷方式；未交卷时为空。 */
  submit_type?: SubmitType | null;
  /** 切屏次数。 */
  switches?: number;
  /** 切屏次数（后端别名字段）。 */
  switch_count?: number;
  /** 判分异常原因。 */
  score_error?: string | null;
  /** 答卷对外 ULID。 */
  public_id?: string;
  /** 逐题作答项。 */
  items?: AnswerItemDTO[];
}

/** 按人阅卷列表行。 */
export interface GradingPersonDTO extends SheetDTO {}
/** 按题阅卷分组行；`public_id` 是快照题目标识，也是按题提交时的 `question_id`。 */
export interface GradingQuestionDTO {
  /** 题目快照标识（字符串 ULID）；按题提交阅卷时作为 `question_id` 发送。 */
  public_id: string;
  /** 题库题标识；自建题为空、历史题库题为数字，**不可用于提交**。 */
  question_id?: string | number | null;
  /** 题干。 */
  stem: string;
  /** 题目满分，单位：分。 */
  full_score: number;
  /** 题目满分，单位：百分之一分（后端原始字段）。 */
  score_x100?: number;
  /** 题型。 */
  qtype?: QuestionType;
  /** 待阅份数。 */
  pending_count: number;
  /** 未评分份数（后端原始字段，等价于 pending_count）。 */
  ungraded_count?: number;
  /** 待阅答卷条目。 */
  items: Array<GradingQuestionItemDTO>;
}
/** 按题阅卷的单份作答。 */
export interface GradingQuestionItemDTO {
  /** 考生账号。 */
  account: string;
  /** 考生姓名。 */
  name: string;
  /** 作答文本。 */
  answer: string;
  /** 作答项对外 ULID。 */
  item_public_id: string;
  /** 该份作答所属答卷状态。 */
  status?: SheetStatus;
}

/** 阅卷汇总。 */
export interface GradingSummaryDTO {
  /** 待阅卷份数（status=pending_grading）。 */
  pending: number;
  /** 已出分份数（status=graded）。 */
  graded: number;
  /** 已交卷份数（不含 in_progress）。 */
  submitted: number;
  /** 本场全部答卷数（含 in_progress）。 */
  total: number;
}

/** 阅卷列表响应（按人）。 */
export interface GradingDTO extends Page<GradingPersonDTO> {
  /** 待阅、已阅、已交卷、总份数汇总。 */
  summary?: GradingSummaryDTO;
}

/** 阅卷列表响应（按题）。 */
export interface GradingQuestionsDTO extends Page<GradingQuestionDTO> {
  /** 待阅、已阅、已交卷、总份数汇总。 */
  summary?: GradingSummaryDTO;
}

/** 按人提交阅卷的请求体；`score` 由 api 层换算成百分之一分。 */
export interface PersonGradingPayload {
  /** 考生账号。 */
  account: string;
  /** 打分条目。 */
  scores: Array<{ item_public_id: string; score: number; comment?: string }>;
}

/** 按题提交阅卷的请求体；`question_id` 必须是分组 `public_id`。 */
export interface QuestionGradingPayload {
  /** 题目快照标识（`GradingQuestionDTO.public_id`），不是 `question_id`。 */
  question_id: string;
  /** 打分条目。 */
  scores: Array<{ account: string; score: number; comment?: string }>;
}

/** 成绩列表行。 */
export interface ResultDTO {
  /** 考生账号。 */
  account: string;
  /** 考生姓名。 */
  name: string;
  /** 客观题得分，单位：分；未出分（待阅卷 / 判分异常）时为空。 */
  objective_score: number | null;
  /** 主观题得分，单位：分。 */
  subjective_score?: number | null;
  /** 总分，单位：分；未出分时为空。 */
  total_score?: number | null;
  /** 是否及格；未出分时为空（`?pass=fail` 不会包含这类行）。 */
  is_pass?: boolean | null;
  /** 及格线，单位：分。 */
  pass_score?: number;
  /** 切屏次数。 */
  switches?: number;
  /** 交卷时间。 */
  submit_at?: string | null;
  /** 答卷状态。 */
  status: SheetStatus;
  /** 判分异常原因。 */
  score_error?: string | null;
  /** 答卷对外 ULID。 */
  public_id?: string;
}

/** 成绩列表响应。 */
export interface ResultsDTO extends Page<ResultDTO> {
  /** 本场成绩统计。 */
  stats?: ResultStatsDTO;
}
/** 本场成绩统计。 */
export interface ResultStatsDTO {
  /** 已出分数。 */
  graded: number;
  /** 及格人数。 */
  passed: number;
  /** 平均分，单位：分。 */
  avg: number;
  /** 最高分，单位：分。 */
  max: number;
  /** 最低分，单位：分。 */
  min: number;
  /** 待阅份数。 */
  pending: number;
}

/** 题目正确率统计行。 */
export interface QuestionStatDTO {
  /** 题目快照标识，用作列表稳定 key。 */
  public_id?: string;
  /** 题干。 */
  stem: string;
  /** 题型。 */
  type: QuestionType;
  /** 作答次数。 */
  attempts: number;
  /** 正确次数。 */
  correct: number;
  /** 正确率文本。 */
  rate?: string;
}

/** 系统设置。 */
export interface SettingsDTO {
  /** 系统名称。 */
  system_name: string;
  /** 默认及格线，单位百分之一分。 */
  default_pass_score_x100: number;
  /** 多选判分策略。 */
  multi_score_strategy: MultiScoreStrategy;
  /** 是否允许考生查分。 */
  allow_query: boolean;
  /** 切屏提醒阈值。 */
  switch_warn_threshold: number;
}

/** 管理员账号。 */
export interface AdminDTO {
  /** 管理员标识。 */
  id: EntityId;
  /** 登录账号。 */
  username: string;
  /** 启用状态；1 为启用，0 为停用。 */
  status: number;
  /** 创建时间。 */
  created_at?: string;
  /** 创建时间。 */
  createdAt?: string;
}

/** 操作日志。 */
export interface AuditLogDTO {
  /** 操作时间。 */
  at: string;
  /** 操作人账号。 */
  operator: string;
  /** 操作动作。 */
  action: string;
  /** 操作对象描述。 */
  target?: string;
}

/** 考生端场次入口信息。 */
export interface ExamEntryDTO {
  /** 考试对外 ULID。 */
  public_id?: string;
  /** 考试名称（后端字段名）。 */
  exam_name?: string;
  /** 考试名称。 */
  name?: string;
  /** 场次名称。 */
  session_name: string;
  /** 考试时长，单位：分钟。 */
  duration_minutes: number;
  /** 及格线，单位：分。 */
  pass_score?: number;
  /** 考试须知条目（后端字段名）。 */
  notices?: string[];
  /** 考试须知条目。 */
  notice_items?: string[];
  /** 考试状态。 */
  status?: ExamStatus;
}

/** 考生会话：登录响应与 GET /session 响应的并集。 */
export interface ExamSessionDTO {
  /** 登录返回的会话标识，写入 X-Session-Id 请求头。 */
  sid?: string;
  /** 答卷对外 ULID（后端字段名）。 */
  attempt_id?: string;
  /** 答卷对外 ULID。 */
  answer_sheet_public_id?: string;
  /** 是否已完成（已交卷或已出分），登录响应字段。 */
  finished?: boolean;
  /** 考试对外 ULID。 */
  public_id?: string;
  /** 考生账号。 */
  account?: string;
  /** 考生姓名。 */
  name?: string;
  /** 考试名称。 */
  exam_name?: string;
  /** 场次名称。 */
  session_name?: string;
  /** 考试时长，单位：分钟。 */
  duration_minutes?: number;
  /** 剩余秒数。 */
  remaining_seconds?: number;
  /** 答卷状态。 */
  status?: SheetStatus;
  /** 切屏次数。 */
  switches?: number;
  /** 是否允许查分。 */
  allow_query?: boolean;
  /** 已保存的逐题作答，键为作答项对外 ULID。 */
  answers?: Record<string, string[] | string>;
}

/** 考生端卷面题目：同时携带题目标识与作答项标识。 */
export interface ExamPaperQuestion {
  /** 作答项对外 ULID；保存答案时使用。 */
  item_public_id: string;
  /** 题目标识，26 位 ULID，用于展示。 */
  public_id: string;
  /** 题目标识。 */
  id?: string;
  /** 题型。 */
  qtype: QuestionType;
  /** 题型。 */
  type?: QuestionType;
  /** 题干。 */
  stem: string;
  /** 选项列表。 */
  options: OptionDTO[];
  /** 本题分值，单位：百分之一分。 */
  score_x100: number;
  /** 本题分值，单位：分。 */
  score?: number;
  /** 本题满分，单位：分。 */
  full_score?: number;
  /** 已有作答。 */
  answer?: string[] | string;
  /** 是否标记。 */
  marked?: boolean;
}

/** 考生端试卷响应。 */
export interface ExamPaperDTO {
  /** 逐题快照。 */
  items: ExamPaperQuestion[];
  /** 是否题目乱序。 */
  shuffle_questions: boolean;
}

/** 考生端成绩单。 */
export interface ExamResultDTO {
  /** 考生姓名。 */
  name: string;
  /** 场次名称。 */
  session_name: string;
  /** 考试名称。 */
  exam_name: string;
  /** 成绩状态。 */
  status: SheetStatus;
  /** 面向考生的提示语。 */
  message?: string;
  /** 总分，单位：分；待阅卷时为空。 */
  total_score?: number | null;
  /** 客观题得分，单位：分。 */
  objective_score?: number;
  /** 主观题得分，单位：分。 */
  subjective_score?: number | null;
  /** 及格线，单位：分。 */
  pass_score?: number;
  /** 是否及格。 */
  is_pass?: boolean;
  /** 开考时间。 */
  started_at?: string;
  /** 交卷时间。 */
  submit_at?: string;
  /** 答题用时，单位：秒。 */
  duration_seconds?: number;
  /** 交卷方式。 */
  submit_type?: SubmitType;
  /** 切屏次数。 */
  switches?: number;
  /** 是否允许查分。 */
  allow_query?: boolean;
}

/** 组卷校验结果。 */
export interface CheckPaperDTO {
  /** 是否通过校验。 */
  valid: boolean;
  /** 失败原因。 */
  reason?: string | null;
  /** 各题型题量，键为题型。 */
  counts?: Record<string, number>;
  /** 卷面总分，单位百分之一分。 */
  total_score_x100: number;
  /** 题目总数。 */
  total_count: number;
  /** 等价于 valid。 */
  ok?: boolean;
  /** 校验问题列表。 */
  issues?: string[];
  /** 卷面总分，单位：分。 */
  total?: number;
}

/** 题目导入结果。 */
export interface QuestionImportDTO {
  /** 成功导入条数。 */
  imported: number;
  /** 跳过明细。 */
  skipped?: Array<{ line: number; reason?: string | null }>;
}

/** 名单操作结果。 */
export interface RosterResultDTO {
  /** 成功导入条数。 */
  inserted: number;
  /** 跳过明细。 */
  skipped?: Array<{ line: number; reason: string }>;
  /** 等价于 inserted。 */
  imported?: number;
}

/** 接口响应信封。 */
export interface ApiEnvelope<T> {
  /** 业务码；0 表示成功。 */
  code: number;
  /** 响应消息。 */
  message: string;
  /** 响应数据。 */
  data: T;
}
