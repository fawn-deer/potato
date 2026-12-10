import type {
  ApiEnvelope, OptionDTO, Page, PaperDTO, PaperPartDTO, PartKind, QuestionDTO, QuestionType, Difficulty,
} from './types';
import { clearAdminSid, clearCandSid, getAdminSid, getCandSid } from './session';

export class ApiError extends Error {
  code: number;
  constructor(code: number, message: string) {
    super(message);
    this.code = code;
    this.name = 'ApiError';
  }
}

/** 请求可选项。 */
export interface RequestOptions {
  /** 显式指定会话标识；留空时按请求路径自动取管理端或考生端会话标识。 */
  sid?: string;
  /** 返回原始响应信封而不在业务码非零时抛出错误。 */
  raw?: boolean;
}

/**
 * 管理端会话失效时的跳转：已有登录页或初始化向导在场时不打断，
 * 其余情况把 URL 切到 #/login，由路由渲染独立登录页。
 */
export function redirectAdminToLogin(): void {
  const hash = location.hash || '';
  if (hash.startsWith('#/login') || hash.startsWith('#/init')) return;
  location.hash = '#/login';
}

/** 后端反序列化失败的英文原文特征（axum 的 422 纯文本响应）。 */
const DESERIALIZE_HINT = /Failed to deserialize the JSON body|Failed to parse the JSON body|invalid type:|missing field/i;

async function parseEnvelope<T>(res: Response): Promise<ApiEnvelope<T>> {
  const ct = res.headers.get('content-type') || '';
  let body: unknown;
  if (ct.includes('json')) {
    try {
      body = await res.json();
    } catch {
      body = null;
    }
  } else {
    body = await res.text();
  }
  if (body && typeof body === 'object' && 'code' in body) return body as ApiEnvelope<T>;
  const raw = typeof body === 'string' ? body : '';
  // 请求体与后端结构不匹配时 axum 返回 422 + 英文原文，转成中文兜底文案，避免英文直出。
  if (res.status === 422 || DESERIALIZE_HINT.test(raw)) {
    throw new ApiError(42201, '提交的数据格式不正确，请刷新后重试');
  }
  // 非标准响应（如网关错误页）按内部错误处理
  throw new ApiError(50001, raw ? raw.slice(0, 120) : `HTTP ${res.status}`);
}

function assertOk<T>(env: ApiEnvelope<T>, scope: 'admin' | 'exam'): T {
  if (env.code !== 0) {
    const msg = env.message || '请求失败';
    if (env.code === 40101) {
      clearAdminSid(); clearCandSid();
      // 仅管理端请求把界面带回登录页；考生端与初始化流程各自处理。
      if (scope === 'admin') redirectAdminToLogin();
    }
    throw new ApiError(env.code, msg);
  }
  return env.data;
}

async function request<T>(
  method: 'GET' | 'POST' | 'PUT' | 'DELETE',
  path: string,
  body?: unknown,
  opts?: RequestOptions & { scope?: 'admin' | 'exam' },
): Promise<T> {
  const scope = opts?.scope ?? (path.startsWith('/api/exam') ? 'exam' : 'admin');
  const sid = opts?.sid ?? (scope === 'exam' ? getCandSid() : getAdminSid());
  const headers: Record<string, string> = { Accept: 'application/json' };
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  if (sid) headers['X-Session-Id'] = sid;
  let res: Response;
  try {
    res = await fetch(path, {
      method,
      headers,
      credentials: 'omit',
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw new ApiError(50001, '无法连接后端服务，请检查网络');
  }
  const env = await parseEnvelope<T>(res);
  if (opts?.raw) return env as T;
  return assertOk(env, scope);
}

export function qs(params?: Record<string, string | number | boolean | undefined | null>): string {
  if (!params) return '';
  const p = new URLSearchParams();
  Object.entries(params).forEach(([k, v]) => {
    if (v !== undefined && v !== null && v !== '') p.set(k, String(v));
  });
  const s = p.toString();
  return s ? '?' + s : '';
}

/**
 * 请求二进制资源（Excel / PNG），返回 Blob。
 *
 * 后端业务错误（含未登录 40101）通常以 HTTP 200 + JSON 信封返回，
 * 若直接当文件下载，用户只会拿到一个损坏的 xlsx/csv。因此这里先看
 * content-type：JSON 响应一律按信封解析并交给 assertOk 抛错，
 * 错误文案直接取自后端 message，绝不把错误内容包装成 Blob。
 */
async function requestBinary(
  path: string,
  opts?: { method?: 'GET' | 'POST'; body?: BodyInit; headers?: Record<string, string> },
): Promise<Blob> {
  const sid = getAdminSid();
  const headers: Record<string, string> = { ...(opts?.headers || {}) };
  if (sid) headers['X-Session-Id'] = sid;
  let res: Response;
  try {
    res = await fetch(path, {
      method: opts?.method ?? 'GET',
      headers,
      body: opts?.body,
      credentials: 'omit',
    });
  } catch {
    throw new ApiError(50001, '无法连接后端服务，请检查网络');
  }
  const contentType = res.headers.get('content-type') || '';
  if (contentType.includes('application/json')) {
    let env: ApiEnvelope<unknown>;
    try {
      env = await res.json() as ApiEnvelope<unknown>;
    } catch {
      throw new ApiError(50001, '下载失败：服务端返回了非文件内容');
    }
    if (!env || typeof env !== 'object' || typeof env.code !== 'number') {
      throw new ApiError(50001, '下载失败：服务端返回了非文件内容');
    }
    // 业务码非零时抛出后端 message；40101 会清会话并跳登录。
    assertOk(env, 'admin');
    // 业务码为 0 却仍是 JSON，说明服务端并未返回文件，不能当文件保存。
    throw new ApiError(50001, '下载失败：服务端返回了非文件内容');
  }
  if (!res.ok) throw new ApiError(50001, `下载失败（HTTP ${res.status}）`);
  return res.blob();
}

/** 触发浏览器下载一个 Blob。 */
export function downloadBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function wrap<T>(fn: () => Promise<T>): { run: () => Promise<T> } { return { run: fn }; }

/**
 * 逐页拉取全量：按第一页响应下发的 page_size 计算页数，
 * 避免请求的页大小被后端裁剪（如题库固定 8/页）时漏取后面的页。
 */
async function fetchAllPages<T>(fetchPage: (page: number, size: number) => Promise<Page<T>>, size = 50): Promise<T[]> {
  const first = await fetchPage(1, size);
  const pageSize = Number(first.page_size) || size;
  const items = [...(first.items ?? [])];
  const pages = Math.max(1, Math.ceil(Number(first.total ?? 0) / pageSize));
  for (let p = 2; p <= pages; p++) {
    const d = await fetchPage(p, size);
    if (!d.items?.length) break;
    items.push(...d.items);
  }
  return items;
}

/** 后端题目选项字段：label + is_correct，不是前端 OptionDTO 的 k/correct。 */
interface RawQuestionOption {
  label?: string;
  k?: string;
  content: string;
  is_correct?: number | boolean;
  correct?: number | boolean;
  sort?: number;
}

/** 后端题目字段：分值为 score_x100，题型为 qtype。 */
interface RawQuestion {
  id: number | string;
  bank_id?: number | string | null;
  qtype?: QuestionType;
  type?: QuestionType;
  stem: string;
  score_x100?: number | null;
  score?: number | null;
  difficulty?: Difficulty;
  analysis?: string | null;
  options?: RawQuestionOption[] | null;
}

/** 新建/更新题目时页面传入的字段。 */
interface QuestionBodyInput {
  type: QuestionType;
  stem: string;
  score: number | string;
  bank_id: number | string;
  difficulty: Difficulty;
  analysis?: string;
  options?: OptionDTO[];
}

/** 后端新建/更新题目请求体。 */
interface QuestionBody {
  bank_id: number;
  qtype: QuestionType;
  stem: string;
  score_x100: number;
  difficulty: Difficulty;
  analysis?: string;
  options: Array<{ label: string; content: string; is_correct: boolean; sort: number }>;
}

/** 后端题目 JSON 转前端 QuestionDTO：score_x100 → score，is_correct → correct。 */
function mapQuestion(raw: RawQuestion): QuestionDTO {
  const scoreX100 = raw.score_x100 ?? Number(raw.score ?? 0) * 100;
  return {
    id: raw.id,
    bank_id: raw.bank_id ?? undefined,
    type: (raw.qtype ?? raw.type ?? 'radio') as QuestionType,
    stem: raw.stem,
    score: Number(scoreX100) / 100,
    difficulty: (raw.difficulty ?? 'easy') as Difficulty,
    analysis: raw.analysis ?? undefined,
    options: (raw.options ?? []).map((o, i) => ({
      label: o.label ?? o.k ?? String.fromCharCode(65 + i),
      k: o.label ?? o.k ?? String.fromCharCode(65 + i),
      content: o.content,
      correct: Boolean(o.is_correct ?? o.correct),
    })),
  };
}

/** 前端题目字段转后端请求体：score → score_x100，type → qtype。 */
function toQuestionBody(body: QuestionBodyInput): QuestionBody {
  return {
    bank_id: Number(body.bank_id),
    qtype: body.type,
    stem: body.stem,
    score_x100: Math.round(Number(body.score) * 100),
    difficulty: body.difficulty,
    analysis: body.analysis || undefined,
    options: (body.options ?? []).map((o, i) => ({
      label: o.label || o.k || String.fromCharCode(65 + i),
      content: o.content,
      is_correct: Boolean(o.correct),
      sort: i + 1,
    })),
  };
}

/** 后端试卷字段：总分与条目分值均为 *_x100，乱序字段为 0/1。 */
interface RawPaper {
  id: number | string;
  name: string;
  total_score_x100?: number | null;
  shuffle_questions?: number | boolean | null;
  shuffle_options?: number | boolean | null;
  parts?: RawPaperPart[] | null;
}

/** 后端组卷条目字段：固定题为 question_id，随机规则为 question_type/per_score_x100，自建题为 adhoc_snapshot。 */
interface RawPaperPart {
  id?: number | string | null;
  paper_id?: number | null;
  kind: PartKind;
  question_id?: number | string | null;
  adhoc_snapshot?: string | null;
  score_x100?: number | null;
  bank_id?: number | string | null;
  question_type?: QuestionType | null;
  difficulty?: Difficulty | null;
  count?: number | null;
  per_score_x100?: number | null;
  sort?: number | null;
}

/** 后端新建/更新试卷请求体的组卷条目。 */
interface PaperPartBody {
  kind: PartKind;
  question_id?: number | null;
  adhoc_snapshot?: string | null;
  score_x100?: number | null;
  bank_id?: number | null;
  question_type?: QuestionType | null;
  difficulty?: Difficulty | null;
  count?: number | null;
  per_score_x100?: number | null;
  sort: number;
}

/** 新建/更新试卷时页面传入的字段。 */
interface PaperBodyInput {
  name: string;
  parts: PaperPartDTO[];
  shuffle_questions?: boolean;
  shuffle_options?: boolean;
}

/** 后端新建/更新试卷请求体。 */
interface PaperBody {
  name: string;
  total_score_x100: number;
  shuffle_questions: boolean;
  shuffle_options: boolean;
  parts: PaperPartBody[];
}

/** 自建题快照 JSON（后端 parse_adhoc 解析的结构）。 */
interface AdhocSnapshot {
  public_id: string;
  question_id: number | null;
  type: QuestionType;
  stem: string;
  options: Array<{ label: string; content: string; is_correct: boolean }>;
  answer: string[];
  analysis: string;
  difficulty: Difficulty;
}

/** 后端自建题快照转前端 QuestionDTO；快照非法时返回空题，避免整页报错。 */
function mapAdhoc(snapshot: string | null | undefined, id: string | number | undefined, scoreX100: number): QuestionDTO {
  let snap: Partial<AdhocSnapshot> = {};
  if (snapshot) {
    try {
      const parsed = JSON.parse(snapshot);
      if (parsed && typeof parsed === 'object') snap = parsed as Partial<AdhocSnapshot>;
    } catch {
      snap = {};
    }
  }
  return {
    id: 'adhoc-' + String(id ?? ''),
    type: (snap.type ?? 'radio') as QuestionType,
    stem: snap.stem ?? '',
    score: Number(scoreX100) / 100,
    difficulty: (snap.difficulty ?? 'easy') as Difficulty,
    analysis: snap.analysis ?? '',
    options: (snap.options ?? []).map((o, i) => ({
      label: o.label ?? String.fromCharCode(65 + i),
      k: o.label ?? String.fromCharCode(65 + i),
      content: o.content ?? '',
      correct: Boolean(o.is_correct),
    })),
  };
}

/** 后端组卷条目转前端 PaperPartDTO。 */
function mapPart(raw: RawPaperPart): PaperPartDTO {
  const scoreX100 = Number(raw.score_x100 ?? 0);
  if (raw.kind === 'random') {
    return {
      id: raw.id ?? undefined,
      kind: 'random',
      bank_id: raw.bank_id ?? null,
      bankId: raw.bank_id ?? null,
      type: raw.question_type ?? undefined,
      difficulty: raw.difficulty ?? '',
      count: raw.count ?? 0,
      per_score: Number(raw.per_score_x100 ?? 0) / 100,
      sort: raw.sort ?? 0,
    };
  }
  if (raw.kind === 'adhoc') {
    return {
      id: raw.id ?? undefined,
      kind: 'adhoc',
      question: mapAdhoc(raw.adhoc_snapshot, raw.id ?? undefined, scoreX100),
      score: scoreX100 / 100,
      sort: raw.sort ?? 0,
    };
  }
  return {
    id: raw.id ?? undefined,
    kind: 'fixed',
    qid: raw.question_id ?? undefined,
    score: scoreX100 / 100,
    sort: raw.sort ?? 0,
  };
}

/** 后端试卷 JSON 转前端 PaperDTO：total_score_x100 → total_score，0/1 → boolean。 */
function mapPaper(raw: RawPaper): PaperDTO {
  return {
    id: raw.id,
    name: raw.name,
    total_score: Number(raw.total_score_x100 ?? 0) / 100,
    shuffle_questions: Number(raw.shuffle_questions ?? 0) !== 0,
    shuffle_options: Number(raw.shuffle_options ?? 0) !== 0,
    parts: (raw.parts ?? []).map(mapPart),
  };
}

/** 页面组卷条目转后端请求条目；自建题把题目折进 adhoc_snapshot JSON。 */
function toPaperPartBody(pt: PaperPartDTO): PaperPartBody {
  if (pt.kind === 'fixed') {
    return {
      kind: 'fixed',
      question_id: pt.qid == null ? null : Number(pt.qid),
      score_x100: Math.round(Number(pt.score || 0) * 100),
      sort: pt.sort,
    };
  }
  if (pt.kind === 'random') {
    return {
      kind: 'random',
      bank_id: pt.bank_id ? Number(pt.bank_id) : null,
      question_type: pt.type,
      difficulty: pt.difficulty || null,
      count: pt.count || 0,
      per_score_x100: Math.round(Number(pt.per_score ?? pt.perScore ?? 0) * 100),
      sort: pt.sort,
    };
  }
  const q = pt.question;
  const options = q?.options ?? [];
  const label = (o: OptionDTO, i: number) => o.label || o.k || String.fromCharCode(65 + i);
  const snapshot: AdhocSnapshot = {
    public_id: '',
    question_id: null,
    type: (q?.type ?? 'radio') as QuestionType,
    stem: q?.stem ?? '',
    options: options.map((o, i) => ({ label: label(o, i), content: o.content, is_correct: Boolean(o.correct) })),
    answer: options.filter(o => o.correct).map(label),
    analysis: q?.analysis || '',
    difficulty: (q?.difficulty ?? 'easy') as Difficulty,
  };
  return {
    kind: 'adhoc',
    adhoc_snapshot: JSON.stringify(snapshot),
    score_x100: Math.round(Number(q?.score || 0) * 100),
    sort: pt.sort,
  };
}

/** 页面试卷字段转后端请求体：分值折成 *_x100，并据条目重算总分。 */
function toPaperBody(body: PaperBodyInput): PaperBody {
  const parts = body.parts ?? [];
  const total = parts.reduce((sum, pt) => {
    if (pt.kind === 'fixed') return sum + Number(pt.score || 0);
    if (pt.kind === 'adhoc') return sum + Number(pt.question?.score || 0);
    return sum + Number(pt.count || 0) * Number(pt.per_score ?? pt.perScore ?? 0);
  }, 0);
  return {
    name: body.name,
    total_score_x100: Math.round(total * 100),
    shuffle_questions: Boolean(body.shuffle_questions),
    shuffle_options: Boolean(body.shuffle_options),
    parts: parts.map(toPaperPartBody),
  };
}

/** 考试保存时页面传入的字段；`session` 为页面状态名，提交时映射为 `session_name`。 */
interface ExamBodyInput {
  name: string;
  session?: string;
  session_name?: string;
  paper_id: number | string;
  earliest_enter_at: string;
  latest_enter_at: string;
  duration_minutes: number | string;
  pass_score_x100: number | string;
  notice?: string;
  unified_password?: string;
  multi_score_strategy?: string;
}

/** 后端考试保存请求体。 */
interface ExamBody {
  name: string;
  session_name: string;
  paper_id: number;
  earliest_enter_at: string;
  latest_enter_at: string;
  duration_minutes: number;
  pass_score_x100: number;
  notice?: string;
  unified_password?: string;
  multi_score_strategy?: string;
}

/**
 * 页面考试字段转后端请求体：`session` → `session_name`，`paper_id` 转数字。
 * 口令为空表示不重置，省略该字段；多选策略空字符串合法（跟随全局），原样发送。
 */
function toExamBody(body: ExamBodyInput): ExamBody {
  const out: ExamBody = {
    name: body.name,
    session_name: body.session_name ?? body.session ?? '',
    paper_id: Number(body.paper_id),
    earliest_enter_at: body.earliest_enter_at,
    latest_enter_at: body.latest_enter_at,
    duration_minutes: Number(body.duration_minutes),
    pass_score_x100: Number(body.pass_score_x100),
    notice: body.notice,
  };
  if (body.unified_password) out.unified_password = body.unified_password;
  if (body.multi_score_strategy !== undefined) out.multi_score_strategy = body.multi_score_strategy;
  return out;
}

/** 后端卷面预览条目：固定题带 question 安全视图，随机规则只带抽取参数。 */
interface RawPreviewItem {
  kind: PartKind;
  index_from: number;
  index_to: number;
  qtype: QuestionType;
  score_x100?: number | null;
  question?: { stem?: string; options?: RawQuestionOption[] | null } | null;
  bank_name?: string | null;
  difficulty?: Difficulty | null;
  count?: number | null;
  per_score_x100?: number | null;
  pool_size?: number | null;
}

/** 后端卷面预览响应。 */
interface RawPaperPreview {
  items?: RawPreviewItem[] | null;
  total_score_x100?: number | null;
}

/** 预览选项转前端 OptionDTO。 */
function mapPreviewOptions(options?: RawQuestionOption[] | null) {
  return (options ?? []).map(o => ({ k: o.label || o.k, label: o.label, content: o.content }));
}

/** 成绩统计行：后端字段为 qtype / answered / rate(f64)。 */
interface RawQuestionStat {
  public_id?: string;
  stem: string;
  qtype: QuestionType;
  answered: number;
  correct: number;
  rate: number;
}

/** 操作日志行：后端字段为 created_at，前端 DTO 用 at。 */
interface RawAuditLog {
  at?: string;
  created_at?: string;
  operator: string;
  action: string;
  target?: string | null;
  detail?: string | null;
  ip?: string | null;
}

/** 阅卷请求体：页面按「分」填写，后端 `score` 单位为百分之一分。 */
function scaleGradingScores(body: unknown): unknown {
  if (!body || typeof body !== 'object') return body;
  const b = body as { scores?: Array<Record<string, unknown>> };
  if (!Array.isArray(b.scores)) return body;
  return {
    ...b,
    scores: b.scores.map(s => {
      const raw = s?.score;
      const n = Number(raw);
      return { ...s, score: raw == null || !Number.isFinite(n) ? raw : Math.round(n * 100) };
    }),
  };
}

/** 后端阅卷汇总：`submitted` 为新增字段，旧版本可能缺失。 */
interface RawGradingSummary {
  pending?: number | null;
  graded?: number | null;
  submitted?: number | null;
  total?: number | null;
}

/** 后端阅卷响应：按人为答卷行，按题为题目分组。 */
interface RawGrading<T> extends Page<T> {
  summary?: RawGradingSummary | null;
  /** 兼容旧后端：按题视图曾把分组放在 questions 字段。 */
  questions?: T[] | null;
}

/**
 * 阅卷汇总归一化：`total` 含未交卷（in_progress），不能当「已交卷」用。
 * 旧后端没有 `submitted` 时用 `graded + pending` 兜底，而不是退回 `total`。
 */
function mapGradingSummary(raw?: RawGradingSummary | null): import('./types').GradingSummaryDTO | undefined {
  if (!raw) return undefined;
  const graded = Number(raw.graded ?? 0);
  const pending = Number(raw.pending ?? 0);
  return {
    graded,
    pending,
    submitted: raw.submitted == null ? graded + pending : Number(raw.submitted),
    total: Number(raw.total ?? 0),
  };
}

/** 把后端阅卷响应映射成按人 / 按题两种 DTO。 */
function mapGrading<T>(d: RawGrading<T>, preferQuestions = false) {
  return {
    items: (preferQuestions ? d.questions ?? d.items : d.items) ?? [],
    total: Number(d.total ?? 0),
    page: Number(d.page ?? 1),
    page_size: Number(d.page_size ?? 10),
    summary: mapGradingSummary(d.summary),
  };
}

/** 管理端接口集合。 */
export const adminApi = {
  initStatus: () => wrap(() => request<{ initialized: boolean }>('GET', '/api/admin/init/status')),
  initAdmin: (body: { username: string; password: string }) => wrap(() =>
    request<{ sid: string; username: string }>('POST', '/api/admin/init', body)),
  login: (username: string, password: string) => wrap(() =>
    request<{ sid: string; username: string }>('POST', '/api/admin/auth/login', { username, password })),
  logout: () => wrap(() => request<null>('POST', '/api/admin/auth/logout')),
  me: () => wrap(() => request<{ username: string }>('GET', '/api/admin/me')),

  banks: (params: { page?: number; page_size?: number }) => wrap(() =>
    request<Page<import('./types').BankDTO>>('GET', '/api/admin/banks' + qs(params))),
  allBanks: () => wrap(() => fetchAllPages((page, page_size) =>
    request<Page<import('./types').BankDTO>>('GET', '/api/admin/banks' + qs({ page, page_size })), 8)),
  createBank: (body: { name: string; description?: string; desc?: string }) => wrap(() =>
    request('POST', '/api/admin/banks', { name: body.name, description: body.description ?? body.desc ?? '' })),
  updateBank: (id: string | number, body: { name: string; description?: string; desc?: string }) => wrap(() =>
    request('PUT', `/api/admin/banks/${id}`, { name: body.name, description: body.description ?? body.desc ?? '' })),
  deleteBank: (id: string | number) => wrap(() => request('DELETE', `/api/admin/banks/${id}`)),

  questions: (params: { bank_id?: string | number; type?: string; kw?: string; page?: number; page_size?: number }) => wrap(() => {
    // 后端题目筛选参数名为 qtype，发 type 会被忽略并返回全量。
    const { type, ...rest } = params;
    return request<Page<RawQuestion>>('GET', '/api/admin/questions' + qs({ ...rest, qtype: type }))
      .then(p => ({ ...p, items: (p.items ?? []).map(mapQuestion) }));
  }),
  allQuestions: (params?: { bank_id?: string | number; type?: string; kw?: string }) => wrap(() =>
    fetchAllPages((page, page_size) => adminApi.questions({ ...params, page, page_size }).run())),
  createQuestion: (body: QuestionBodyInput) => wrap(() =>
    request('POST', '/api/admin/questions', toQuestionBody(body))),
  updateQuestion: (id: string | number, body: QuestionBodyInput) => wrap(() =>
    request('PUT', `/api/admin/questions/${id}`, toQuestionBody(body))),
  deleteQuestion: (id: string | number) => wrap(() => request('DELETE', `/api/admin/questions/${id}`)),
  importQuestions: (bankId: string | number, file: File) => wrap(async () => {
    const sid = getAdminSid();
    const headers: Record<string, string> = {
      'Content-Type': file.type || 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    };
    if (sid) headers['X-Session-Id'] = sid;
    const res = await fetch(`/api/admin/questions/import?bank_id=${encodeURIComponent(String(bankId))}`, {
      method: 'POST', headers, body: file, credentials: 'omit',
    });
    const env = await res.json() as ApiEnvelope<import('./types').QuestionImportDTO>;
    return assertOk(env, 'admin');
  }),
  exportQuestions: (bankId: string | number) => wrap(() =>
    requestBinary(`/api/admin/questions/export?bank_id=${encodeURIComponent(String(bankId))}`)),
  downloadQuestionTemplate: () => wrap(() =>
    requestBinary('/api/admin/questions/template')),

  papers: (params: { page?: number; page_size?: number }) => wrap(() =>
    request<Page<RawPaper>>('GET', '/api/admin/papers' + qs(params))
      .then(p => ({ ...p, items: (p.items ?? []).map(mapPaper) }))),
  allPapers: () => wrap(() => fetchAllPages((page, page_size) =>
    request<Page<RawPaper>>('GET', '/api/admin/papers' + qs({ page, page_size }))
      .then(p => ({ ...p, items: (p.items ?? []).map(mapPaper) })))),
  getPaper: (id: string | number) => wrap(() =>
    request<RawPaper>('GET', `/api/admin/papers/${id}`).then(mapPaper)),
  // 新建接口只取 name + total_score_x100 并忽略 parts，条目需再调用更新接口写入。
  createPaper: (body: PaperBodyInput) => wrap(() =>
    request<{ id: number | string }>('POST', '/api/admin/papers', toPaperBody(body))),
  updatePaper: (id: string | number, body: PaperBodyInput) => wrap(() =>
    request<RawPaper>('PUT', `/api/admin/papers/${id}`, toPaperBody(body)).then(mapPaper)),
  deletePaper: (id: string | number) => wrap(() => request('DELETE', `/api/admin/papers/${id}`)),
  copyPaper: (id: string | number) => wrap(() =>
    request<RawPaper>('POST', `/api/admin/papers/${id}/copy`).then(mapPaper)),
  checkPaper: (id: string | number) => wrap(() =>
    request<import('./types').CheckPaperDTO>('POST', `/api/admin/papers/${id}/check`)),
  previewPaper: (id: string | number) => wrap(() =>
    request<RawPaperPreview>('POST', `/api/admin/papers/${id}/preview`).then(d => (d?.items ?? []).map(it => ({
      index: it.index_from,
      type: it.qtype,
      score: Number(it.score_x100 ?? 0) / 100,
      stem: it.question?.stem ?? (it.kind === 'random' ? `随机抽取 ${Number(it.count ?? 0)} 题` : ''),
      options: mapPreviewOptions(it.question?.options),
    })))),

  exams: (params: { page?: number; page_size?: number; kw?: string }) => wrap(() =>
    request<Page<import('./types').ExamDTO>>('GET', '/api/admin/exams' + qs(params))),
  examStats: () => wrap(() => request<{ people: number; submitted: number; pending: number; pass_rate: number | null }>('GET', '/api/admin/exams/stats')),
  getExam: (id: string | number) => wrap(() => request<import('./types').ExamDTO>('GET', `/api/admin/exams/${id}`)),
  createExam: (body: ExamBodyInput) => wrap(() => request('POST', '/api/admin/exams', toExamBody(body))),
  updateExam: (id: string | number, body: ExamBodyInput) => wrap(() => request('PUT', `/api/admin/exams/${id}`, toExamBody(body))),
  deleteExam: (id: string | number) => wrap(() => request('DELETE', `/api/admin/exams/${id}`)),
  publishExam: (id: string | number) => wrap(() => request('POST', `/api/admin/exams/${id}/publish`)),
  closeExam: (id: string | number) => wrap(() => request('POST', `/api/admin/exams/${id}/close`)),
  qrcode: (id: string | number) => wrap(async () => {
    const blob = await requestBinary(`/api/admin/exams/${id}/qrcode`);
    return { url: URL.createObjectURL(blob), public_id: '' };
  }),
  previewExam: (id: string | number) => wrap(() =>
    request<RawPaperPreview>('GET', `/api/admin/exams/${id}/preview`).then(d => {
      const counts: Record<string, number> = { radio: 0, multiple: 0, judge: 0, essay: 0 };
      const parts = (d?.items ?? []).map(it => {
        const count = Number(it.count ?? 0);
        counts[it.qtype] = (counts[it.qtype] ?? 0) + (it.kind === 'random' ? count : 1);
        return {
          kind: it.kind,
          display: it.index_from === it.index_to ? String(it.index_from) : `${it.index_from}-${it.index_to}`,
          type: it.qtype,
          score: Number(it.score_x100 ?? 0) / 100,
          stem: it.question?.stem ?? '',
          options: mapPreviewOptions(it.question?.options),
          bank_name: it.bank_name ?? '',
          difficulty: it.difficulty ?? '',
          count,
          per_score: Number(it.per_score_x100 ?? 0) / 100,
          pool_size: Number(it.pool_size ?? 0),
        };
      });
      return { parts, total: Number(d?.total_score_x100 ?? 0) / 100, counts };
    })),

  candidates: (examId: string | number) => wrap(() =>
    request<import('./types').CandidateDTO[]>('GET', `/api/admin/exams/${examId}/candidates`)),
  addCandidate: (examId: string | number, body: { name: string; account: string; dept?: string }) => wrap(() =>
    request('POST', `/api/admin/exams/${examId}/candidates`, body)),
  importCandidates: (examId: string | number, file?: File) => wrap(async () => {
    if (!file) throw new ApiError(40001, '请选择 Excel 文件');
    const sid = getAdminSid();
    const headers: Record<string, string> = {
      'Content-Type': file.type || 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    };
    if (sid) headers['X-Session-Id'] = sid;
    const res = await fetch(`/api/admin/exams/${examId}/candidates/import`, {
      method: 'POST', headers, body: file, credentials: 'omit',
    });
    return assertOk(await res.json() as ApiEnvelope<import('./types').RosterResultDTO>, 'admin');
  }),
  downloadRosterTemplate: (examId: string | number) => wrap(() =>
    requestBinary(`/api/admin/exams/${examId}/candidates/template`)),
  deleteCandidate: (examId: string | number, cid: string | number) => wrap(() =>
    request('DELETE', `/api/admin/exams/${examId}/candidates/${cid}`)),
  retakeCandidate: (examId: string | number, cid: string | number) => wrap(() =>
    request('POST', `/api/admin/exams/${examId}/candidates/${cid}/retake`)),
  copyableExams: (examId: string | number) => wrap(() =>
    request<import('./types').CopyableExamDTO[]>('GET', `/api/admin/exams/${examId}/candidates/copyable`)),
  copyCandidates: (examId: string | number, body: { source_exam_id: string | number; from_exam_id?: string | number }) => wrap(() =>
    request<import('./types').RosterResultDTO>('POST', `/api/admin/exams/${examId}/candidates/copy`, {
      source_exam_id: body.source_exam_id ?? body.from_exam_id,
      from_exam_id: body.from_exam_id ?? body.source_exam_id,
    })),

  grading: (examId: string | number, params: { mode: string; page: number; page_size: number; kw?: string }) => wrap(() =>
    request<RawGrading<import('./types').GradingPersonDTO>>('GET', `/api/admin/exams/${examId}/grading` + qs(params))
      .then(d => mapGrading(d))),
  gradingQuestions: (examId: string | number, params: { page: number; page_size: number }) => wrap(() =>
    request<RawGrading<import('./types').GradingQuestionDTO>>(
      'GET', `/api/admin/exams/${examId}/grading` + qs({ ...params, mode: 'question' }),
    ).then(d => mapGrading(d, true))),
  submitGradingSheet: (examId: string | number, body: import('./types').PersonGradingPayload) => wrap(() =>
    request('POST', `/api/admin/exams/${examId}/grading/sheet`, scaleGradingScores(body))),
  submitGradingQuestion: (examId: string | number, body: import('./types').QuestionGradingPayload) => wrap(() =>
    request('POST', `/api/admin/exams/${examId}/grading/question`, scaleGradingScores(body))),
  sheet: (examId: string | number, account: string) => wrap(() =>
    request<import('./types').SheetDTO>('GET', `/api/admin/exams/${examId}/sheets/${encodeURIComponent(account)}`)),

  results: (examId: string | number, params: { kw?: string; pass?: string; page: number; page_size: number }) => wrap(() =>
    request<import('./types').ResultsDTO>('GET', `/api/admin/exams/${examId}/results` + qs(params))),
  resultStats: (examId: string | number) => wrap(() =>
    request<NonNullable<import('./types').ResultsDTO['stats']>>('GET', `/api/admin/exams/${examId}/results/stats`)),
  questionStats: (examId: string | number) => wrap(() =>
    request<RawQuestionStat[]>('GET', `/api/admin/exams/${examId}/results/question-stats`).then(rows => (rows ?? []).map(x => ({
      ...x,
      type: x.qtype,
      attempts: x.answered,
      rate: x.answered ? Math.round(Number(x.rate) * 100) + '%' : '—',
    })))),
  exportResults: (examId: string | number) => wrap(() =>
    requestBinary(`/api/admin/exams/${examId}/results/export`)),
  rescore: (publicId: string) => wrap(() => request('POST', `/api/admin/sheets/${publicId}/rescore`)),

  settings: () => wrap(() => request<import('./types').SettingsDTO>('GET', '/api/admin/settings')),
  updateSettings: (body: unknown) => wrap(() => request('PUT', '/api/admin/settings', body)),
  admins: () => wrap(() => request<import('./types').AdminDTO[]>('GET', '/api/admin/admins')),
  createAdmin: (body: { username: string; password?: string }) => wrap(() => request('POST', '/api/admin/admins', body)),
  updateAdmin: (id: string | number, body: unknown) => wrap(() => request('PUT', `/api/admin/admins/${id}`, body)),
  resetAdminPassword: (id: string | number) => wrap(() =>
    request<{ temp_password: string }>('POST', `/api/admin/admins/${id}/reset-password`)),
  auditLogs: () => wrap(() =>
    request<RawAuditLog[] | { items?: RawAuditLog[] }>('GET', '/api/admin/audit-logs').then(d => {
      const rows = Array.isArray(d) ? d : (d?.items ?? []);
      return rows.map(l => ({ ...l, at: l.created_at ?? l.at ?? '' }));
    })),
};

/** 考生端合法事件类型。 */
export type ExamEventType = 'enter' | 'switch_screen' | 'exit_fullscreen' | 'submit' | 'resume';

/** 考生端接口集合。 */
export const examApi = {
  entry: (publicId: string) => wrap(() =>
    request<import('./types').ExamEntryDTO>('GET', `/api/exam/entry/${publicId}`, undefined, { scope: 'exam' })),
  login: (body: { public_id: string; account: string; password: string; attempt_id?: string }) => wrap(() =>
    request<import('./types').ExamSessionDTO>('POST', '/api/exam/login', body, { scope: 'exam' })),
  session: () => wrap(() => request<import('./types').ExamSessionDTO>('GET', '/api/exam/session', undefined, { scope: 'exam' })),
  paper: () => wrap(() => request<import('./types').ExamPaperDTO>('GET', '/api/exam/paper', undefined, { scope: 'exam' })),
  answer: (itemPublicId: string, answer: string[] | string) => wrap(() =>
    request<{ remaining_seconds: number }>('PUT', `/api/exam/answers/${itemPublicId}`, { answer }, { scope: 'exam' })),
  event: (type: ExamEventType, detail?: string) => wrap(() =>
    request('POST', '/api/exam/events', { type, detail }, { scope: 'exam' })),
  submit: () => wrap(() => request<{ submitted: boolean }>('POST', '/api/exam/submit', { type: 'manual' }, { scope: 'exam' })),
  result: () => wrap(() => request<import('./types').ExamResultDTO>('GET', '/api/exam/result', undefined, { scope: 'exam' })),
};

/** 下载带 UTF-8 BOM 的 CSV 文件。 */
export function downloadCsv(filename: string, lines: string[]): void {
  const blob = new Blob(['\ufeff' + lines.join('\r\n')], { type: 'text/csv;charset=utf-8' });
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}
