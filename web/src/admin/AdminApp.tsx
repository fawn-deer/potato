import { useEffect, useState } from 'react';
import { adminApi, getApiMode, setApiMode } from '../shared/api';
import { getAdminSid, setAdminSid, clearAdminSid } from '../shared/session';
import { Field, Modal, toast } from '../shared/ui';
import type { Page as PageType, ExamDTO } from '../shared/types';
import { ExamsPage } from './ExamsPage';
import { BankPage } from './BankPage';
import { PaperPage } from './PaperPage';
import { SettingsPage } from './SettingsPage';

export type AdminPage = 'exam' | 'question' | 'paper' | 'settings';

const NAV: Array<{ key: AdminPage; icon: string; label: string }> = [
  { key: 'exam', icon: '▤', label: '考试管理' },
  { key: 'question', icon: '✎', label: '题库' },
  { key: 'paper', icon: '▦', label: '试卷' },
  { key: 'settings', icon: '⚙', label: '系统设置' },
];

export function AdminApp() {
  const [loggedIn, setLoggedIn] = useState(!!getAdminSid());
  const [username, setUser] = useState('');
  const [page, setPage] = useState<AdminPage>('exam');
  const [mode, setMode] = useState(getApiMode());
  // 子视图状态：从考试列表进入阅卷/成绩，需要保持列表页码
  const [subView, setSubView] = useState<{ kind: 'grading' | 'result'; exam: ExamDTO; backPage: number } | null>(null);
  const [listState, setListState] = useState<{ page: number; size: number; kw: string }>({ page: 1, size: 10, kw: '' });

  useEffect(() => {
    if (getAdminSid()) {
      adminApi.me().run().then(d => setUser(d.username)).catch(() => { /* 会话可能失效，进入后接口会提示 */ });
    }
  }, []);

  function doLogin(u: string, p: string) {
    adminApi.login(u, p).run().then(d => {
      setAdminSid(d.sid || 'mock_' + Date.now());
      setUser(d.username || u);
      setLoggedIn(true);
      toast('登录成功');
    }).catch((e: any) => toast(e.message || '登录失败'));
  }
  function doLogout() {
    adminApi.logout().run().catch(() => {}).finally(() => {
      clearAdminSid(); setLoggedIn(false); setSubView(null);
    });
  }
  function switchMode(next: 'mock' | 'live') {
    setApiMode(next); setMode(next);
    toast(next === 'mock' ? '已切换到演示数据模式' : '已切换到真实后端模式');
    location.reload();
  }

  if (!loggedIn) return <Login onLogin={doLogin} mode={mode} onSwitchMode={switchMode} />;

  return (
    <div className="app-shell">
      <aside className="side">
        <div className="logo"><span className="dot">考</span><b>{username || '培训考试系统'}</b></div>
        <nav>
          {NAV.map(n => (
            <button key={n.key} className={'nav' + (page === n.key && !subView ? ' active' : '')}
              onClick={() => { setPage(n.key); setSubView(null); }}>
              <span className="ico">{n.icon}</span>{n.label}
            </button>
          ))}
        </nav>
        <div className="side-foot">
          <div className="mode-tag">数据：{mode === 'mock' ? '演示模式' : '真实后端'}</div>
          <button className="link" onClick={() => switchMode(mode === 'mock' ? 'live' : 'mock')}>
            切换到{mode === 'mock' ? '真实后端' : '演示模式'}
          </button>
          <button className="link" onClick={doLogout}>退出登录</button>
        </div>
      </aside>
      <main className="content">
        {page === 'exam' && (
          subView ? (
            subView.kind === 'grading'
              ? <GradingRouter exam={subView.exam} onBack={() => setSubView(null)} />
              : <ResultRouter exam={subView.exam} onBack={() => setSubView(null)} />
          ) : (
            <ExamsPage
              page={listState.page} size={listState.size} kw={listState.kw}
              onStateChange={setListState}
              onGrading={(exam) => setSubView({ kind: 'grading', exam, backPage: listState.page })}
              onResult={(exam) => setSubView({ kind: 'result', exam, backPage: listState.page })}
            />
          )
        )}
        {page === 'question' && <BankPage />}
        {page === 'paper' && <PaperPage />}
        {page === 'settings' && <SettingsPage />}
      </main>
    </div>
  );
}

function Login({ onLogin, mode, onSwitchMode }: {
  onLogin: (u: string, p: string) => void; mode: 'mock' | 'live'; onSwitchMode: (m: 'mock' | 'live') => void;
}) {
  const [u, setU] = useState('admin');
  const [p, setP] = useState('admin123');
  const [err, setErr] = useState('');
  return (
    <div className="login-page">
      <div className="login-card">
        <div className="login-logo">考</div>
        <h2>培训考试系统</h2>
        <p className="sub">管理端登录 · 请用管理员账号进入</p>
        <Field label="账号"><input value={u} onChange={e => setU(e.target.value)} placeholder="请输入账号" /></Field>
        <Field label="密码"><input type="password" value={p} onChange={e => setP(e.target.value)} placeholder="请输入密码" /></Field>
        {err && <div className="err-line show">{err}</div>}
        <button className="btn btn-block" onClick={() => { if (!u || !p) setErr('账号与密码必填'); else onLogin(u, p); }}>登录</button>
        <div className="login-tip">
          演示模式可用任意账号密码登录。当前：{mode === 'mock' ? '演示数据' : '真实后端'}
          {' · '}<button className="link" onClick={() => onSwitchMode(mode === 'mock' ? 'live' : 'mock')}>切换</button>
        </div>
      </div>
    </div>
  );
}

// 阅卷/成绩子视图懒加载，避免首屏包过大且保持独立分页状态
function GradingRouter({ exam, onBack }: { exam: ExamDTO; onBack: () => void }) {
  const [C, setC] = useState<React.ComponentType<any> | null>(null);
  useEffect(() => { import('./GradingPage').then(m => setC(() => m.GradingPage)); }, []);
  if (!C) return <div className="empty">加载中…</div>;
  return <C exam={exam} onBack={onBack} />;
}
function ResultRouter({ exam, onBack }: { exam: ExamDTO; onBack: () => void }) {
  const [C, setC] = useState<React.ComponentType<any> | null>(null);
  useEffect(() => { import('./ResultPage').then(m => setC(() => m.ResultPage)); }, []);
  if (!C) return <div className="empty">加载中…</div>;
  return <C exam={exam} onBack={onBack} />;
}
