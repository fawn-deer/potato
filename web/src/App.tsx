import React, { useState } from 'react';
import { AdminApp } from './admin/AdminApp';
import { InitPage } from './admin/InitPage';
import { LoginPage } from './admin/LoginPage';
import { ExamApp } from './exam/ExamApp';
import { ToastHost } from './shared/ui';
import './shared/styles.css';

/** 路由：初始化向导 / 管理端登录 / 管理端 / 考生端 H5。考生链接 /e/{ULID}，本机开发用 #/e/{ULID}。 */
function route(): { mode: 'admin' | 'init' | 'login' | 'exam'; publicId?: string } {
  const hash = location.hash || '';
  if (hash === '#/login' || hash.startsWith('#/login?')) return { mode: 'login' };
  if (hash === '#/init' || hash.startsWith('#/init?')) return { mode: 'init' };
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
      {r.mode === 'login' && <LoginPage />}
      {r.mode === 'init' && <InitPage />}
      {r.mode === 'admin' && <AdminApp />}
      {r.mode === 'exam' && <ExamApp publicId={r.publicId} />}
      <ToastHost />
    </>
  );
}
