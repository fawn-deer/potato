/** 全局提示的注册点：管理端由 antd 的 message 实例接管，未注册时用轻量 DOM 提示兜底。 */
type ToastImpl = (msg: string) => void;

let toastImpl: ToastImpl | null = null;

/** 由 AntdRoot 内的 Bridge 在挂载时注入实例。 */
export function registerNotify(impl: { toast: ToastImpl }): void {
  toastImpl = impl.toast;
}

/** Bridge 卸载时注销，避免持有已销毁的实例。 */
export function unregisterNotify(): void {
  toastImpl = null;
}

let fallbackEl: HTMLDivElement | null = null;
let fallbackTimer: ReturnType<typeof setTimeout> | null = null;

/** 无 antd 上下文时（考生端 H5）复用现有 .toast 样式做轻量提示。 */
function fallbackToast(msg: string): void {
  if (typeof document === 'undefined') return;
  if (!fallbackEl) {
    fallbackEl = document.createElement('div');
    document.body.appendChild(fallbackEl);
  }
  fallbackEl.className = 'toast on';
  fallbackEl.textContent = msg;
  if (fallbackTimer) clearTimeout(fallbackTimer);
  fallbackTimer = setTimeout(() => {
    if (fallbackEl) fallbackEl.className = 'toast';
  }, 2200);
}

export function toast(msg: string): void {
  if (toastImpl) { toastImpl(msg); return; }
  fallbackToast(msg);
}
