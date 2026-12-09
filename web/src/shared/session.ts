// 会话工具：管理端 sid → localStorage；考生端 sid → sessionStorage。
// 考生端本地只存 examUlid + attemptId（ULID），绝不落内部自增 id。
const ADMIN_KEY = 'potato_admin_sid';
const CAND_KEY = 'potato_exam_sid';
const CAND_LOCAL_KEY = 'potato_exam_local';

export function getAdminSid(): string | null {
  try { return localStorage.getItem(ADMIN_KEY); } catch { return null; }
}
export function setAdminSid(sid: string): void {
  try { localStorage.setItem(ADMIN_KEY, sid); } catch { /* ignore */ }
}
export function clearAdminSid(): void {
  try { localStorage.removeItem(ADMIN_KEY); } catch { /* ignore */ }
}

export function getCandSid(): string | null {
  try { return sessionStorage.getItem(CAND_KEY); } catch { return null; }
}
export function setCandSid(sid: string): void {
  try { sessionStorage.setItem(CAND_KEY, sid); } catch { /* ignore */ }
}
export function clearCandSid(): void {
  try { sessionStorage.removeItem(CAND_KEY); } catch { /* ignore */ }
}

/** 考生端本地保存的续答信息；仅包含对外 ULID，不含内部自增标识。 */
export interface ExamLocal {
  /** 考试对外 ULID。 */
  examUlid: string;
  /** 答卷对外 ULID。 */
  attemptId: string;
  /** 考生账号。 */
  account?: string;
  /** 各题标记状态，键为作答项对外 ULID。 */
  marked?: Record<string, boolean>;
  /** 当前题号，从 0 开始。 */
  idx?: number;
  /** 各题作答，键为作答项对外 ULID。 */
  answers?: Record<string, string[] | string>;
}
export function getExamLocal(): ExamLocal | null {
  try {
    const raw = sessionStorage.getItem(CAND_LOCAL_KEY);
    return raw ? (JSON.parse(raw) as ExamLocal) : null;
  } catch { return null; }
}
export function setExamLocal(v: ExamLocal): void {
  try { sessionStorage.setItem(CAND_LOCAL_KEY, JSON.stringify(v)); } catch { /* ignore */ }
}
export function clearExamLocal(): void {
  try { sessionStorage.removeItem(CAND_LOCAL_KEY); } catch { /* ignore */ }
}

export const ULID_RE = /^[0-9A-HJKMNP-TV-Z]{26}$/i;
