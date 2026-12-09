import React, { Suspense, useState } from 'react';
import { ExamApp } from './exam/ExamApp';
import './shared/styles.css';

// 管理端按路由懒加载：antd 只随管理端 chunk 下载，考生端 H5 首包保持轻量。
const AntdRoot = React.lazy(() => import('./shared/antd').then(m => ({ default: m.AntdRoot })));
const AdminApp = React.lazy(() => import('./admin/AdminApp').then(m => ({ default: m.AdminApp })));
const LoginPage = React.lazy(() => import('./admin/LoginPage').then(m => ({ default: m.LoginPage })));
const InitPage = React.lazy(() => import('./admin/InitPage').then(m => ({ default: m.InitPage })));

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

function BootFallback() {
  return (
    <div style={{ minHeight: '60vh', display: 'flex', alignItems: 'center', justifyContent: 'center', color: 'var(--ink-3)', fontSize: 13.5 }}>
      页面加载中…
    </div>
  );
}

export default function App() {
  const [r, setR] = useState(route);
  React.useEffect(() => {
    const onHash = () => setR(route());
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  }, []);
  if (r.mode === 'exam') return <ExamApp publicId={r.publicId} />;
  return (
    <Suspense fallback={<BootFallback />}>
      <AntdRoot>
        {r.mode === 'login' && <LoginPage />}
        {r.mode === 'init' && <InitPage />}
        {r.mode === 'admin' && <AdminApp />}
      </AntdRoot>
    </Suspense>
  );
}
