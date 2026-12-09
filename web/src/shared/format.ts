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
export function dateOnly(s?: string): string { return (s || '').replace('T', ' ').slice(0, 16); }
