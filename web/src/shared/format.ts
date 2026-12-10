export function fmtScore(n: number | null | undefined): string {
  if (n == null) return '—';
  return (Math.round(Number(n) * 10) / 10).toFixed(1);
}
export function fmtClock(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  return pad(Math.floor(s / 60)) + ':' + pad(s % 60);
}
export function fmtDuration(sec: number): string {
  const s = Math.max(0, Math.round(sec));
  if (s < 60) return s + ' 秒';
  const m = Math.floor(s / 60), r = s % 60;
  if (m < 60) return m + ' 分钟' + (r ? ' ' + r + ' 秒' : '');
  return Math.floor(m / 60) + ' 小时 ' + (m % 60) + ' 分' + (r ? ' ' + r + ' 秒' : '');
}
export function pad(n: number): string { return n < 10 ? '0' + n : '' + n; }
export function localInput(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}
export function nowStr(d = new Date()): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}
export function esc(s: unknown): string {
  return String(s == null ? '' : s);
}
export function safeName(s: string): string { return s.replace(/[\\/:*?"<>|]/g, ''); }
/** 解析后端 RFC3339 时间字符串；空值或非法时间返回 null。 */
function parseDate(s?: string | null): Date | null {
  if (!s) return null;
  const d = new Date(s);
  return Number.isNaN(d.getTime()) ? null : d;
}
function ymd(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}
function hm(d: Date): string {
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}
function hms(d: Date): string {
  return `${hm(d)}:${pad(d.getSeconds())}`;
}
/** 按浏览器本地时区格式化为 `YYYY-MM-DD HH:mm`（withSeconds 时带秒）；空值/非法值返回 `—`。 */
export function fmtDateTime(s?: string, opts?: { withSeconds?: boolean }): string {
  const d = parseDate(s);
  if (!d) return '—';
  return `${ymd(d)} ${opts?.withSeconds ? hms(d) : hm(d)}`;
}
/** 按浏览器本地时区格式化为 `YYYY-MM-DD`；空值/非法值返回 `—`。 */
export function fmtDate(s?: string): string {
  const d = parseDate(s);
  return d ? ymd(d) : '—';
}
/** 时间区间：同一天时右侧省略日期，跨天时两端都带日期；任一端缺失返回 `—`。 */
export function fmtTimeRange(start?: string, end?: string): string {
  const a = parseDate(start), b = parseDate(end);
  if (!a || !b) return '—';
  const left = `${ymd(a)} ${hm(a)}`;
  const sameDay = a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
  return sameDay ? `${left} ~ ${hm(b)}` : `${left} ~ ${ymd(b)} ${hm(b)}`;
}
/** 兼容旧名：`日期 + 时间` 语义，等价于 fmtDateTime（本地时区）。空值返回 `—`。 */
export function dateOnly(s?: string): string { return fmtDateTime(s); }
