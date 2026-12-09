import { useEffect, useState } from 'react';
import { adminApi, ApiError } from '../shared/api';
import { getAdminSid, clearAdminSid } from '../shared/session';
import type { ExamDTO } from '../shared/types';
import { ExamsPage } from './ExamsPage';
import { BankPage } from './BankPage';
import { PaperPage } from './PaperPage';
import { SettingsPage } from './SettingsPage';

/** 管理端一级导航页面。 */
export type AdminPage = 'exam' | 'question' | 'paper' | 'settings';

const NAV: Array<{ key: AdminPage; icon: string; label: string }> = [
  { key: 'exam', icon: '▤', label: '考试管理' },
  { key: 'question', icon: '✎', label: '题库' },
  { key: 'paper', icon: '▦', label: '试卷' },
  { key: 'settings', icon: '⚙', label: '系统设置' },
];

export function AdminApp() {
  const [sid, setSid] = useState<string | null>(() => getAdminSid());
  const [username, setUser] = useState('');
  const [page, setPage] = useState<AdminPage>('exam');
  // 子视图状态：从考试列表进入阅卷/成绩，需要保持列表页码
  const [subView, setSubView] = useState<{ kind: 'grading' | 'result'; exam: ExamDTO; backPage: number } | null>(null);
  const [listState, setListState] = useState<{ page: number; size: number; kw: string }>({ page: 1, size: 10, kw: '' });

  useEffect(() => {
    adminApi.initStatus().run().then(d => {
      if (!d.initialized) location.hash = '#/init';
    }).catch(() => { /* 状态查询失败时不重定向，由接口层提示错误 */ });
  }, []);

  // 无会话时交给独立登录页，后台壳不渲染任何内容。
  useEffect(() => {
    if (!sid) location.hash = '#/login';
  }, [sid]);

  useEffect(() => {
    if (!sid) return;
    adminApi.me().run().then(d => setUser(d.username)).catch((e: any) => {
      // 会话失效：清本地会话并回到登录页，其他错误由各页面自行提示。
      if (e instanceof ApiError && e.code === 40101) {
        clearAdminSid();
        setSid(null);
      }
    });
  }, [sid]);

  function doLogout() {
    adminApi.logout().run().catch(() => {}).finally(() => {
      clearAdminSid(); setSid(null); setSubView(null);
      location.hash = '#/login';
    });
  }

  if (!sid) return null;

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
