import React, { useState } from 'react';
import { AdminApp } from './admin/AdminApp';
import { ExamApp } from './exam/ExamApp';
import { ToastHost } from './shared/ui';
import './shared/styles.css';

/** 路由：管理端 / 考生端 H5。考生链接 /e/{ULID}，本机开发用 #/e/{ULID}。 */
function route(): { mode: 'admin' | 'exam'; publicId?: string } {
  const hash = location.hash || '';
  const m = hash.match(/#\/e\/([0-9A-HJKMNP-TV-Z]{26})/i);
  if (m) return { mode: 'exam', publicId: m[1].toUpperCase() };
  const path = location.pathname.match(/\/e\/([0-9A-HJKMNP-TV-Z]{26})/i);
  if (path) return { mode: 'exam', publicId: path[1].toUpperCase() };
  return { mode: 'admin' };
}

export default function App() {
  const [r, setR] = useState(route);
  React.useEffect(() => {
    const onHash = () => setR(route());
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  }, []);
  return (
    <>
      {r.mode === 'admin' ? <AdminApp /> : <ExamApp publicId={r.publicId} />}
      <ToastHost />
    </>
  );
}
