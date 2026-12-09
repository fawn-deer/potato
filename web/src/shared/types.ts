// 与 INTEGRATION_CONTRACT / Spec §6 对齐的前端的 DTO。
// 约定：管理端 id 为整数（mock 下为短字符串），考生端对外标识为 26 位 ULID。
// 分数统一以「分」为单位（x100/100，保留 1 位），由后端对外转换。

export type QType = 'radio' | 'multiple' | 'judge' | 'essay';
export type Difficulty = 'easy' | 'medium' | 'hard';

export const TYPE_LABEL: Record<string, string> = {
  radio: '单选题', multiple: '多选题', judge: '判断题', essay: '主观题',
};
export const DIFF_LABEL: Record<string, string> = {
  easy: '简单', medium: '中等', hard: '困难',
};

export interface OptionDTO {
  k: string;
  content: string;
  correct: boolean;
}

export interface QuestionDTO {
  id: string | number;
  bank_id?: string | number;
  bankId?: string | number;
  type: QType;
  stem: string;
  score: number;
  difficulty: Difficulty;
  analysis?: string;
  options: OptionDTO[];
}

export interface BankDTO {
  id: string | number;
  name: string;
  desc?: string;
  question_count?: number;
}

export type PartKind = 'fixed' | 'random' | 'adhoc';

export interface PaperPartDTO {
  id?: string | number;
  kind: PartKind;
  sort: number;
  // fixed
  qid?: string | number;
  question?: QuestionDTO;
  score?: number;
  // random
  bank_id?: string | number | null;
  bankId?: string | number | null;
  type?: QType;
  difficulty?: Difficulty | '';
  count?: number;
  per_score?: number;
  perScore?: number;
  pool_size?: number;
  // 冻结卷面候选池
  pool?: QuestionDTO[];
}

export interface PaperDTO {
  id: string | number;
  name: string;
  parts: PaperPartDTO[];
  shuffle_questions?: boolean;
  shuffleQuestions?: boolean;
  shuffle_options?: boolean;
  shuffleOptions?: boolean;
  total_score?: number;
  validation_ok?: boolean;
  validation_issue?: string;
  referenced?: boolean;
}

export interface Page<T> {
  items: T[];
  total: number;
  page: number;
  page_size: number;
}

// 考试状态：兼容后端数字码与 mock 的字符串
export type ExamStatus = 0 | 1 | 2 | 3 | 4 | 5 | 'draft' | 'published' | 'ongoing' | 'ended' | 'grading' | 'finished' | 'pending_grading' | 'graded' | 'archived';

export function statusCode(s: ExamStatus): number {
  const map: Record<string, number> = {
    draft: 0, published: 1, ongoing: 2, ended: 3, finished: 3,
    pending_grading: 4, grading: 4, graded: 5, archived: 5,
  };
  return typeof s === 'number' ? s : (map[s] ?? 0);
}
export function statusLabel(s: ExamStatus): string {
  const map: Record<number, string> = {
    0: '草稿', 1: '已发布', 2: '进行中', 3: '已结束', 4: '待阅卷', 5: '已阅卷',
  };
  return map[statusCode(s)] ?? String(s);
}
export function statusTone(s: ExamStatus): 'gray' | 'ok' | 'warn' | 'info' {
  const map: Record<number, 'gray' | 'ok' | 'warn' | 'info'> = {
    0: 'gray', 1: 'info', 2: 'ok', 3: 'info', 4: 'warn', 5: 'info',
  };
  return map[statusCode(s)] ?? 'gray';
}

export interface ExamDTO {
  id: string | number;
  public_id?: string;
  ulid?: string;
  name: string;
  session_name?: string;
  session?: string;
  paper_id?: string | number;
  paperId?: string | number;
  earliest_enter_at?: string;
  earliest?: string;
  latest_enter_at?: string;
  latest?: string;
  duration_minutes?: number;
  duration?: number;
  pass_score_x100?: number;
  pass?: number;
  unified_password?: string;
  password?: string;
  notice?: string;
  status: ExamStatus;
  candidate_count?: number;
  submitted_count?: number;
  pending_count?: number;
}

export interface CandidateDTO {
  id: string | number;
  name: string;
  account: string;
  dept?: string;
  has_sheet?: boolean;
  sheet_status?: string;
  attempts_used?: number;
}

export interface CopyableExamDTO {
  id: string | number;
  session_name: string;
  earliest_enter_at: string;
  candidate_count: number;
  status: ExamStatus;
}

export interface AnswerItemDTO {
  item_public_id: string;
  qid?: string;
  type?: QType;
  stem?: string;
  answer?: string[] | string;
  objective_score?: number | null;
  score?: number | null;
  qtype?: QType;
  comment?: string;
  is_correct?: boolean;
  analysis?: string;
  options?: OptionDTO[];
}

export interface SheetDTO {
  account: string;
  name: string;
  objective_score: number;
  subjective_score?: number | null;
  total_score?: number | null;
  status: string; // pending_grading / graded / submitted / score_failed
  submit_at: string;
  duration_seconds: number;
  submit_type: string;
  switches?: number;
  score_error?: string;
  items?: AnswerItemDTO[];
}

export interface GradingPersonDTO extends SheetDTO {}
export interface GradingQuestionDTO {
  question_id: string;
  stem: string;
  full_score: number;
  pending_count: number;
  items: Array<{ account: string; name: string; answer: string; item_public_id: string }>;
}

export interface GradingDTO extends Page<GradingPersonDTO> {
  summary?: { pending: number; graded: number; total: number };
  questions?: GradingQuestionDTO[];
}

export interface ResultDTO {
  account: string;
  name: string;
  objective_score: number;
  subjective_score?: number | null;
  total_score?: number | null;
  is_pass?: boolean | null;
  pass_score?: number;
  switches?: number;
  submit_at: string;
  status: string;
  score_error?: string;
  public_id?: string;
}

export interface ResultsDTO extends Page<ResultDTO> {
  stats?: {
    graded: number; passed: number; avg: number; max: number; min: number; pending: number;
  };
}

export interface QuestionStatDTO {
  stem: string;
  type: QType;
  attempts: number;
  correct: number;
  rate?: string;
}

export interface SettingsDTO {
  sys_name: string;
  sysName?: string;
  pass_score_x100: number;
  passScore?: number;
  multi_score_strategy: 'no_partial' | 'partial';
  multiScore?: string;
  allow_query: boolean;
  allowQuery?: boolean;
}

export interface AdminDTO {
  id: string | number;
  username: string;
  status: number;
  created_at?: string;
  createdAt?: string;
}

export interface AuditLogDTO {
  at: string;
  operator: string;
  action: string;
  target?: string;
}

// ---- 考生端 ----
export interface ExamEntryDTO {
  public_id: string;
  name: string;
  session_name: string;
  duration_minutes: number;
  pass_score?: number;
  notice_items: string[];
  status?: ExamStatus;
}

export interface ExamSessionDTO {
  public_id: string;
  account: string;
  name: string;
  exam_name: string;
  session_name: string;
  duration_minutes: number;
  remaining_seconds: number;
  finished: boolean;
  answer_sheet_public_id?: string;
  status?: string;
  switches?: number;
  allow_query?: boolean;
}

export interface ExamPaperQuestion {
  item_public_id: string;
  public_id?: string;
  id?: string;
  qtype: QType;
  type?: QType;
  stem: string;
  options: OptionDTO[];
  score: number;
  full_score?: number;
  answer?: string[] | string;
  marked?: boolean;
}

export interface ExamResultDTO {
  name: string;
  session_name: string;
  exam_name: string;
  status: string; // submitted / graded / pending_grading / score_failed
  total_score?: number | null;
  objective_score?: number;
  subjective_score?: number | null;
  pass_score?: number;
  is_pass?: boolean;
  started_at?: string;
  submit_at?: string;
  duration_seconds?: number;
  submit_type?: string;
  switches?: number;
  allow_query?: boolean;
}

export interface ApiEnvelope<T> {
  code: number;
  message: string;
  data: T;
}
