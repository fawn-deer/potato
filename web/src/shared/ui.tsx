import { useEffect, useState } from 'react';

let toastTimer: ReturnType<typeof setTimeout> | null = null;
let toastFn: ((msg: string) => void) | null = null;

export function toast(msg: string): void { toastFn?.(msg); }

export function ToastHost() {
  const [msg, setMsg] = useState('');
  useEffect(() => {
    toastFn = (m: string) => {
      setMsg(m);
      if (toastTimer) clearTimeout(toastTimer);
      toastTimer = setTimeout(() => setMsg(''), 2200);
    };
    return () => { toastFn = null; if (toastTimer) clearTimeout(toastTimer); };
  }, []);
  return <div className={'toast' + (msg ? ' on' : '')}>{msg}</div>;
}

export function Modal({ title, subtitle, children, footer, onClose, wide }: {
  title: string; subtitle?: string; children: React.ReactNode; footer?: React.ReactNode;
  onClose: () => void; wide?: boolean;
}) {
  return (
    <div className="modal" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className={'modal-card' + (wide ? ' wide' : '')}>
        <div className="modal-head">
          <div><h3>{title}</h3>{subtitle && <p>{subtitle}</p>}</div>
          <button className="x-close" onClick={onClose} aria-label="关闭">×</button>
        </div>
        <div className="modal-body">{children}</div>
        {footer && <div className="modal-foot">{footer}</div>}
      </div>
    </div>
  );
}

export function confirmDialog(title: string, text: string, onOk: () => void, okLabel = '确认'): void {
  // 使用轻量事件与 Modal 组合，避免全局状态污染
  const host = document.createElement('div');
  document.body.appendChild(host);
  const cleanup = () => { host.remove(); };
  import('react-dom/client').then(({ createRoot }) => {
    const r = createRoot(host);
    const C = () => {
      const [open, setOpen] = useState(true);
      if (!open) return null;
      return (
        <Modal title={title} footer={<><button className="btn sec" onClick={() => { setOpen(false); cleanup(); }}>取消</button>
          <button className="btn" onClick={() => { setOpen(false); cleanup(); onOk(); }}>{okLabel}</button></>} onClose={() => { setOpen(false); cleanup(); }}>
          <p style={{ margin: 0, color: '#5b6577', fontSize: 13.5, lineHeight: 1.75 }}>{text}</p>
        </Modal>
      );
    };
    r.render(<C />);
  });
}

export function Field({ label, children, full }: { label: string; children: React.ReactNode; full?: boolean }) {
  return <div className={'field' + (full ? ' full' : '')}><label>{label}</label>{children}</div>;
}

export function Pill({ tone, children }: { tone: 'gray' | 'ok' | 'warn' | 'bad' | 'info'; children: React.ReactNode }) {
  return <span className={'pill ' + tone}>{children}</span>;
}

export function Card({ k, v }: { k: string; v: React.ReactNode }) {
  return <div className="card"><div className="k">{k}</div><div className="v">{v}</div></div>;
}

export function Pager({ total, page, size, onPage, onSize, kinds = [10, 20, 50] }: {
  total: number; page: number; size: number; onPage: (p: number) => void;
  onSize: (s: number) => void; kinds?: number[];
}) {
  const pages = Math.max(1, Math.ceil(total / size));
  const p = Math.min(Math.max(1, page), pages);
  const btns: React.ReactNode[] = [];
  let from = Math.max(1, p - 2), to = Math.min(pages, from + 4);
  from = Math.max(1, to - 4);
  if (from > 1) btns.push(<button key="f" className="page-btn" onClick={() => onPage(1)}>1</button>, <span key="fd">…</span>);
  for (let i = from; i <= to; i++) btns.push(<button key={i} className={'page-btn' + (i === p ? ' on' : '')} onClick={() => onPage(i)}>{i}</button>);
  if (to < pages) btns.push(<span key="td">…</span>, <button key="l" className="page-btn" onClick={() => onPage(pages)}>{pages}</button>);
  return (
    <div className="pager">
      <span>共 {total} 条 · 第 {p} / {pages} 页</span>
      <div className="pages">
        <button className="page-btn" disabled={p <= 1} onClick={() => onPage(p - 1)}>上一页</button>
        {btns}
        <button className="page-btn" disabled={p >= pages} onClick={() => onPage(p + 1)}>下一页</button>
        <select value={size} onChange={(e) => onSize(Number(e.target.value))}>
          {kinds.map(n => <option key={n} value={n}>{n} 条/页</option>)}
        </select>
      </div>
    </div>
  );
}

export function Empty({ children }: { children: React.ReactNode }) {
  return <div className="empty">{children}</div>;
}
