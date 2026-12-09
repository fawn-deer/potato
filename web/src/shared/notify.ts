/** 全局提示与确认框的注册点：管理端由 antd 的 message/modal 实例接管，未注册时用轻量 DOM 提示兜底。 */
type ToastImpl = (msg: string) => void;
type ConfirmImpl = (title: string, text: string, onOk: () => void, okLabel: string) => void;

let toastImpl: ToastImpl | null = null;
let confirmImpl: ConfirmImpl | null = null;

/** 由 AntdRoot 内的 Bridge 在挂载时注入实例。 */
export function registerNotify(impl: { toast: ToastImpl; confirm: ConfirmImpl }): void {
  toastImpl = impl.toast;
  confirmImpl = impl.confirm;
}

/** Bridge 卸载时注销，避免持有已销毁的实例。 */
export function unregisterNotify(): void {
  toastImpl = null;
  confirmImpl = null;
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

export function confirmDialog(title: string, text: string, onOk: () => void, okLabel = '确认'): void {
  if (confirmImpl) { confirmImpl(title, text, onOk, okLabel); return; }
  if (typeof window !== 'undefined' && window.confirm(`${title}\n\n${text}`)) onOk();
}
