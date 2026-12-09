import type { ApiEnvelope, Page } from './types';
import { clearAdminSid, clearCandSid, getAdminSid, getCandSid } from './session';
import { mockRequest } from './mock';

export class ApiError extends Error {
  code: number;
  constructor(code: number, message: string) {
    super(message);
    this.code = code;
    this.name = 'ApiError';
  }
}

/** 数据来源模式：mock 使用内置演示数据，live 调用真实后端。 */
type ApiMode = 'mock' | 'live';
const MODE_KEY = 'potato_api_mode';
function readMode(): ApiMode {
  try {
    const saved = localStorage.getItem(MODE_KEY);
    if (saved === 'mock' || saved === 'live') return saved;
  } catch { /* ignore */ }
  return (import.meta as any).env?.VITE_API_MODE || 'mock';
}
let apiMode: ApiMode = readMode();
export function getApiMode(): ApiMode { return apiMode; }
export function setApiMode(mode: ApiMode): void {
  apiMode = mode;
  try { localStorage.setItem(MODE_KEY, mode); } catch { /* ignore */ }
}

/** 请求可选项。 */
export interface RequestOptions {
  /** 显式指定会话标识；留空时按请求路径自动取管理端或考生端会话标识。 */
  sid?: string;
  /** 返回原始响应信封而不在业务码非零时抛出错误。 */
  raw?: boolean;
}

async function parseEnvelope<T>(res: Response): Promise<ApiEnvelope<T>> {
  const ct = res.headers.get('content-type') || '';
  const body = ct.includes('json') ? await res.json() : await res.text();
  if (body && typeof body === 'object' && 'code' in body) return body as ApiEnvelope<T>;
  // 非标准响应（如网关错误页）按内部错误处理
  throw new ApiError(50001, typeof body === 'string' ? body.slice(0, 120) : `HTTP ${res.status}`);
}

function assertOk<T>(env: ApiEnvelope<T>): T {
  if (env.code !== 0) {
    const msg = env.message || '请求失败';
    if (env.code === 40101) {
      clearAdminSid(); clearCandSid();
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
  if (apiMode === 'mock') {
    return mockRequest<T>(method, path, body);
  }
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
    throw new ApiError(50001, '无法连接后端服务，请检查网络或切换到演示数据模式');
  }
  const env = await parseEnvelope<T>(res);
  if (opts?.raw) return env as T;
  return assertOk(env);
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

/** 请求二进制资源（Excel / PNG），返回 Blob。 */
async function requestBinary(
  path: string,
  opts?: { method?: 'GET' | 'POST'; body?: BodyInit; headers?: Record<string, string> },
): Promise<Blob> {
  const sid = getAdminSid();
  const headers: Record<string, string> = { ...(opts?.headers || {}) };
  if (sid) headers['X-Session-Id'] = sid;
  const res = await fetch(path, {
    method: opts?.method ?? 'GET',
    headers,
    body: opts?.body,
    credentials: 'omit',
  });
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
    return assertOk(env);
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
    if (apiMode === 'mock') {
      return mockRequest<{ url: string; public_id: string }>('GET', `/api/admin/exams/${id}/qrcode`, undefined);
    }
    const blob = await requestBinary(`/api/admin/exams/${id}/qrcode`);
    return { url: URL.createObjectURL(blob), public_id: '' };
  }),
  previewExam: (id: string | number) => wrap(() => request<unknown>('GET', `/api/admin/exams/${id}/preview`)),

  candidates: (examId: string | number) => wrap(() =>
    request<import('./types').CandidateDTO[]>('GET', `/api/admin/exams/${examId}/candidates`)),
  addCandidate: (examId: string | number, body: { name: string; account: string; dept?: string }) => wrap(() =>
    request('POST', `/api/admin/exams/${examId}/candidates`, body)),
  importCandidates: (examId: string | number, file?: File) => wrap(async () => {
    if (apiMode === 'mock') return mockRequest<import('./types').RosterResultDTO>('POST', `/api/admin/exams/${examId}/candidates/import`, {});
    if (!file) throw new ApiError(40001, '请选择 Excel 文件');
    const sid = getAdminSid();
    const headers: Record<string, string> = {
      'Content-Type': file.type || 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    };
    if (sid) headers['X-Session-Id'] = sid;
    const res = await fetch(`/api/admin/exams/${examId}/candidates/import`, {
      method: 'POST', headers, body: file, credentials: 'omit',
    });
    return assertOk(await res.json() as ApiEnvelope<import('./types').RosterResultDTO>);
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
