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

/** API 模式：mock（内置演示数据，可独立演示） / live（真实后端）。可用 VITE_API_MODE 或界面开关切换。 */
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

export interface RequestOptions {
  /** 覆盖 sid；不传时按 base 自动取管理端/考生端 sid */
  sid?: string;
  /** 不抛错，返回原始 envelope */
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

function wrap<T>(fn: () => Promise<T>): { run: () => Promise<T> } { return { run: fn }; }

/** 管理端 API（所有路径按 Spec §6.1） */
export const adminApi = {
  login: (username: string, password: string) => wrap(() =>
    request<{ sid: string; username: string }>('POST', '/api/admin/auth/login', { username, password })),
  logout: () => wrap(() => request<null>('POST', '/api/admin/auth/logout')),
  me: () => wrap(() => request<{ username: string }>('GET', '/api/admin/me')),

  banks: (params: { page?: number; page_size?: number }) => wrap(() =>
    request<Page<import('./types').BankDTO>>('GET', '/api/admin/banks' + qs(params))),
  createBank: (body: { name: string; desc?: string }) => wrap(() => request('POST', '/api/admin/banks', body)),
  updateBank: (id: string | number, body: { name: string; desc?: string }) => wrap(() =>
    request('PUT', `/api/admin/banks/${id}`, body)),
  deleteBank: (id: string | number) => wrap(() => request('DELETE', `/api/admin/banks/${id}`)),

  questions: (params: { bank_id?: string | number; type?: string; kw?: string; page?: number; page_size?: number }) => wrap(() =>
    request<Page<import('./types').QuestionDTO>>('GET', '/api/admin/questions' + qs(params))),
  createQuestion: (body: unknown) => wrap(() => request('POST', '/api/admin/questions', body)),
  updateQuestion: (id: string | number, body: unknown) => wrap(() => request('PUT', `/api/admin/questions/${id}`, body)),
  deleteQuestion: (id: string | number) => wrap(() => request('DELETE', `/api/admin/questions/${id}`)),
  importQuestions: (body: { bank_id: string | number }) => wrap(() =>
    request<{ imported: number; skipped: number; details?: string[] }>('POST', '/api/admin/questions/import', body)),

  papers: (params: { page?: number; page_size?: number }) => wrap(() =>
    request<Page<import('./types').PaperDTO>>('GET', '/api/admin/papers' + qs(params))),
  getPaper: (id: string | number) => wrap(() => request<import('./types').PaperDTO>('GET', `/api/admin/papers/${id}`)),
  createPaper: (body: unknown) => wrap(() => request('POST', '/api/admin/papers', body)),
  updatePaper: (id: string | number, body: unknown) => wrap(() => request('PUT', `/api/admin/papers/${id}`, body)),
  deletePaper: (id: string | number) => wrap(() => request('DELETE', `/api/admin/papers/${id}`)),
  copyPaper: (id: string | number) => wrap(() => request<import('./types').PaperDTO>('POST', `/api/admin/papers/${id}/copy`)),
  checkPaper: (id: string | number) => wrap(() =>
    request<{ ok: boolean; issues: string[]; total: number }>('POST', `/api/admin/papers/${id}/check`)),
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
  qrcode: (id: string | number) => wrap(() => request<{ url: string; public_id: string }>('GET', `/api/admin/exams/${id}/qrcode`)),
  previewExam: (id: string | number) => wrap(() => request<unknown>('GET', `/api/admin/exams/${id}/preview`)),

  candidates: (examId: string | number) => wrap(() =>
    request<import('./types').CandidateDTO[]>('GET', `/api/admin/exams/${examId}/candidates`)),
  addCandidate: (examId: string | number, body: { name: string; account: string; dept?: string }) => wrap(() =>
    request('POST', `/api/admin/exams/${examId}/candidates`, body)),
  importCandidates: (examId: string | number, body?: unknown) => wrap(() =>
    request<{ imported: number; skipped: number }>('POST', `/api/admin/exams/${examId}/candidates/import`, body ?? {})),
  deleteCandidate: (examId: string | number, cid: string | number) => wrap(() =>
    request('DELETE', `/api/admin/exams/${examId}/candidates/${cid}`)),
  retakeCandidate: (examId: string | number, cid: string | number) => wrap(() =>
    request('POST', `/api/admin/exams/${examId}/candidates/${cid}/retake`)),
  copyableExams: (examId: string | number) => wrap(() =>
    request<import('./types').CopyableExamDTO[]>('GET', `/api/admin/exams/${examId}/candidates/copyable`)),
  copyCandidates: (examId: string | number, body: { from_exam_id: string | number }) => wrap(() =>
    request<{ imported: number; skipped: number }>('POST', `/api/admin/exams/${examId}/candidates/copy`, body)),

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

/** 考生端 API（所有路径按 Spec §6.2） */
export const examApi = {
  entry: (publicId: string) => wrap(() =>
    request<import('./types').ExamEntryDTO>('GET', `/api/exam/entry/${publicId}`, undefined, { scope: 'exam' })),
  login: (body: { public_id: string; account: string; password: string }) => wrap(() =>
    request<import('./types').ExamSessionDTO>('POST', '/api/exam/login', body, { scope: 'exam' })),
  session: () => wrap(() => request<import('./types').ExamSessionDTO>('GET', '/api/exam/session', undefined, { scope: 'exam' })),
  paper: () => wrap(() => request<import('./types').ExamPaperQuestion[]>('GET', '/api/exam/paper', undefined, { scope: 'exam' })),
  answer: (itemPublicId: string, answer: string[] | string) => wrap(() =>
    request<{ remaining_seconds: number }>('PUT', `/api/exam/answers/${itemPublicId}`, { answer }, { scope: 'exam' })),
  event: (type: string, detail?: string) => wrap(() =>
    request('POST', '/api/exam/events', { type, detail }, { scope: 'exam' })),
  submit: () => wrap(() => request<{ submitted: boolean }>('POST', '/api/exam/submit', { type: 'manual' }, { scope: 'exam' })),
  result: () => wrap(() => request<import('./types').ExamResultDTO>('GET', '/api/exam/result', undefined, { scope: 'exam' })),
};

/** 带 BOM 的 CSV 下载（契约 §6.3） */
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
