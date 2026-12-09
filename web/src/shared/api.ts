import type { ApiEnvelope, Page } from './types';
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

async function parseEnvelope<T>(res: Response): Promise<ApiEnvelope<T>> {
  const ct = res.headers.get('content-type') || '';
  const body = ct.includes('json') ? await res.json() : await res.text();
  if (body && typeof body === 'object' && 'code' in body) return body as ApiEnvelope<T>;
  // 非标准响应（如网关错误页）按内部错误处理
  throw new ApiError(50001, typeof body === 'string' ? body.slice(0, 120) : `HTTP ${res.status}`);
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
  createBank: (body: { name: string; description?: string; desc?: string }) => wrap(() =>
    request('POST', '/api/admin/banks', { name: body.name, description: body.description ?? body.desc ?? '', desc: body.desc ?? body.description ?? '' })),
  updateBank: (id: string | number, body: { name: string; description?: string; desc?: string }) => wrap(() =>
    request('PUT', `/api/admin/banks/${id}`, { name: body.name, description: body.description ?? body.desc ?? '', desc: body.desc ?? body.description ?? '' })),
  deleteBank: (id: string | number) => wrap(() => request('DELETE', `/api/admin/banks/${id}`)),

  questions: (params: { bank_id?: string | number; type?: string; kw?: string; page?: number; page_size?: number }) => wrap(() =>
    request<Page<import('./types').QuestionDTO>>('GET', '/api/admin/questions' + qs(params))),
  createQuestion: (body: unknown) => wrap(() => request('POST', '/api/admin/questions', body)),
  updateQuestion: (id: string | number, body: unknown) => wrap(() => request('PUT', `/api/admin/questions/${id}`, body)),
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
    request<Page<import('./types').PaperDTO>>('GET', '/api/admin/papers' + qs(params))),
  getPaper: (id: string | number) => wrap(() => request<import('./types').PaperDTO>('GET', `/api/admin/papers/${id}`)),
  createPaper: (body: unknown) => wrap(() => request('POST', '/api/admin/papers', body)),
  updatePaper: (id: string | number, body: unknown) => wrap(() => request('PUT', `/api/admin/papers/${id}`, body)),
  deletePaper: (id: string | number) => wrap(() => request('DELETE', `/api/admin/papers/${id}`)),
  copyPaper: (id: string | number) => wrap(() => request<import('./types').PaperDTO>('POST', `/api/admin/papers/${id}/copy`)),
  checkPaper: (id: string | number) => wrap(() =>
    request<import('./types').CheckPaperDTO>('POST', `/api/admin/papers/${id}/check`)),
  previewPaper: (id: string | number) => wrap(() => request<unknown>('POST', `/api/admin/papers/${id}/preview`)),

  exams: (params: { page?: number; page_size?: number; kw?: string }) => wrap(() =>
    request<Page<import('./types').ExamDTO>>('GET', '/api/admin/exams' + qs(params))),
  examStats: () => wrap(() => request<{ people: number; submitted: number; pending: number; pass_rate: number | null }>('GET', '/api/admin/exams/stats')),
  getExam: (id: string | number) => wrap(() => request<import('./types').ExamDTO>('GET', `/api/admin/exams/${id}`)),
  createExam: (body: unknown) => wrap(() => request('POST', '/api/admin/exams', body)),
  updateExam: (id: string | number, body: unknown) => wrap(() => request('PUT', `/api/admin/exams/${id}`, body)),
  deleteExam: (id: string | number) => wrap(() => request('DELETE', `/api/admin/exams/${id}`)),
  publishExam: (id: string | number) => wrap(() => request('POST', `/api/admin/exams/${id}/publish`)),
  closeExam: (id: string | number) => wrap(() => request('POST', `/api/admin/exams/${id}/close`)),
  qrcode: (id: string | number) => wrap(async () => {
    const blob = await requestBinary(`/api/admin/exams/${id}/qrcode`);
    return { url: URL.createObjectURL(blob), public_id: '' };
  }),
  previewExam: (id: string | number) => wrap(() => request<unknown>('GET', `/api/admin/exams/${id}/preview`)),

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
    request<import('./types').GradingDTO>('GET', `/api/admin/exams/${examId}/grading` + qs(params))),
  submitGradingSheet: (examId: string | number, body: unknown) => wrap(() =>
    request('POST', `/api/admin/exams/${examId}/grading/sheet`, body)),
  submitGradingQuestion: (examId: string | number, body: unknown) => wrap(() =>
    request('POST', `/api/admin/exams/${examId}/grading/question`, body)),
  sheet: (examId: string | number, account: string) => wrap(() =>
    request<import('./types').SheetDTO>('GET', `/api/admin/exams/${examId}/sheets/${encodeURIComponent(account)}`)),

  results: (examId: string | number, params: { kw?: string; pass?: string; page: number; page_size: number }) => wrap(() =>
    request<import('./types').ResultsDTO>('GET', `/api/admin/exams/${examId}/results` + qs(params))),
  resultStats: (examId: string | number) => wrap(() =>
    request<NonNullable<import('./types').ResultsDTO['stats']>>('GET', `/api/admin/exams/${examId}/results/stats`)),
  questionStats: (examId: string | number) => wrap(() =>
    request<import('./types').QuestionStatDTO[]>('GET', `/api/admin/exams/${examId}/results/question-stats`)),
  rescore: (publicId: string) => wrap(() => request('POST', `/api/admin/sheets/${publicId}/rescore`)),

  settings: () => wrap(() => request<import('./types').SettingsDTO>('GET', '/api/admin/settings')),
  updateSettings: (body: unknown) => wrap(() => request('PUT', '/api/admin/settings', body)),
  admins: () => wrap(() => request<import('./types').AdminDTO[]>('GET', '/api/admin/admins')),
  createAdmin: (body: { username: string; password?: string }) => wrap(() => request('POST', '/api/admin/admins', body)),
  updateAdmin: (id: string | number, body: unknown) => wrap(() => request('PUT', `/api/admin/admins/${id}`, body)),
  auditLogs: () => wrap(() => request<import('./types').AuditLogDTO[]>('GET', '/api/admin/audit-logs')),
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
