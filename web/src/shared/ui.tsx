import type { ReactNode } from 'react';
import { Card as AntCard, Empty as AntEmpty, Modal as AntModal, Pagination, Statistic, Tag } from 'antd';

export { confirmDialog, toast } from './notify';

/** 兼容旧导出：提示改由 antd message 承担，不再需要宿主节点。 */
export function ToastHost() { return null; }

export function Modal({ title, subtitle, children, footer, onClose, wide }: {
  title: string; subtitle?: string; children: ReactNode; footer?: ReactNode;
  onClose: () => void; wide?: boolean;
}) {
  return (
    <AntModal
      open
      centered
      width={wide ? 920 : 760}
      onCancel={onClose}
      footer={footer ?? null}
      styles={{ body: { maxHeight: 'calc(100vh - 220px)', overflowY: 'auto' } }}
      title={<div className="modal-title"><h3>{title}</h3>{subtitle && <p>{subtitle}</p>}</div>}
    >
      {children}
    </AntModal>
  );
}

export function Field({ label, children, full }: { label: string; children: ReactNode; full?: boolean }) {
  return <div className={'field' + (full ? ' full' : '')}><label>{label}</label>{children}</div>;
}

const PILL_COLOR: Record<'gray' | 'ok' | 'warn' | 'bad' | 'info', string> = {
  gray: 'default', ok: 'success', warn: 'warning', bad: 'error', info: 'processing',
};

export function Pill({ tone, children }: { tone: 'gray' | 'ok' | 'warn' | 'bad' | 'info'; children: ReactNode }) {
  return <Tag color={PILL_COLOR[tone]}>{children}</Tag>;
}

export function Card({ k, v }: { k: string; v: ReactNode }) {
  return (
    <AntCard size="small" className="stat-card">
      <Statistic title={k} formatter={() => v} />
    </AntCard>
  );
}

export function Pager({ total, page, size, onPage, onSize, kinds = [10, 20, 50] }: {
  total: number; page: number; size: number; onPage: (p: number) => void;
  onSize: (s: number) => void; kinds?: number[];
}) {
  return (
    <div className="pager pager-antd">
      <Pagination
        size="small"
        current={page}
        pageSize={size}
        total={total}
        showSizeChanger
        pageSizeOptions={kinds}
        showTotal={(t) => `共 ${t} 条`}
        onChange={(p, s) => { if (s !== size) onSize(s); else onPage(p); }}
      />
    </div>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <AntEmpty image={AntEmpty.PRESENTED_IMAGE_SIMPLE} description={children} />;
}
