import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { Breadcrumb, Button, Layout, Menu, Space, Typography } from 'antd';
import {
  DatabaseOutlined, FileTextOutlined, LogoutOutlined, ProfileOutlined,
  SettingOutlined, UserOutlined,
} from '@ant-design/icons';
import { adminApi, ApiError } from '../shared/api';
import { getAdminSid, clearAdminSid } from '../shared/session';
import type { ExamDTO } from '../shared/types';
import { ExamsPage } from './ExamsPage';
import { BankPage } from './BankPage';
import { PaperPage } from './PaperPage';
import { SettingsPage } from './SettingsPage';
import { BrandMark } from './BrandMark';

/** 管理端一级导航页面。 */
export type AdminPage = 'exam' | 'question' | 'paper' | 'settings';

/** 系统名称缺省值：设置未加载或为空时展示。 */
const DEFAULT_SYSTEM_NAME = '培训考试系统';

const NAV: Array<{ key: AdminPage; icon: ReactNode; label: string }> = [
  { key: 'exam', icon: <FileTextOutlined />, label: '考试管理' },
  { key: 'question', icon: <DatabaseOutlined />, label: '题库' },
  { key: 'paper', icon: <ProfileOutlined />, label: '试卷' },
  { key: 'settings', icon: <SettingOutlined />, label: '系统设置' },
];

export function AdminApp() {
  const [sid, setSid] = useState<string | null>(() => getAdminSid());
  const [username, setUser] = useState('');
  const [systemName, setSystemName] = useState(DEFAULT_SYSTEM_NAME);
  const [page, setPage] = useState<AdminPage>('exam');
  // 子视图状态：从考试列表进入阅卷/成绩，需要保持列表页码
  const [subView, setSubView] = useState<{ kind: 'grading' | 'result'; exam: ExamDTO } | null>(null);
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

  // 侧栏品牌区展示系统设置里的 system_name：会话就绪后拉取，设置保存事件与切页时同步刷新。
  const loadSystemName = useCallback(() => {
    adminApi.settings().run()
      .then(s => setSystemName(s.system_name?.trim() || DEFAULT_SYSTEM_NAME))
      // 读取失败保留已有名称；首屏失败时 state 仍是缺省值。
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!sid) return;
    loadSystemName();
  }, [sid, page, loadSystemName]);

  useEffect(() => {
    if (!sid) return;
    const onSettingsUpdated = () => loadSystemName();
    window.addEventListener('potato:settings-updated', onSettingsUpdated);
    return () => window.removeEventListener('potato:settings-updated', onSettingsUpdated);
  }, [sid, loadSystemName]);

  // 浏览器标签标题跟随系统名称，与侧栏品牌区保持一致。
  useEffect(() => {
    document.title = systemName;
  }, [systemName]);

  function doLogout() {
    adminApi.logout().run().catch(() => {}).finally(() => {
      clearAdminSid(); setSid(null); setSubView(null);
      location.hash = '#/login';
    });
  }

  if (!sid) return null;

  const pageTitle = NAV.find(n => n.key === page)?.label ?? '';
  const subTitle = subView ? (subView.kind === 'grading' ? '阅卷' : '成绩') : null;

  return (
    <Layout style={{ minHeight: '100vh', background: 'var(--bg)' }}>
      <Layout.Sider
        theme="light"
        width={216}
        breakpoint="md"
        collapsedWidth={0}
        style={{
          position: 'sticky', top: 0, alignSelf: 'flex-start', height: '100vh',
          background: '#fff', borderRight: '1px solid var(--line)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '18px 16px 16px', minWidth: 0 }}>
          <BrandMark />
          <b
            title={systemName}
            style={{
              fontSize: 15, fontWeight: 600, lineHeight: 1.25, color: 'var(--ink)',
              minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap',
            }}
          >{systemName}</b>
        </div>
        <Menu
          mode="inline"
          selectedKeys={[page]}
          items={NAV.map(n => ({ key: n.key, icon: n.icon, label: n.label }))}
          onClick={({ key }) => { setPage(key as AdminPage); setSubView(null); }}
          style={{ borderInlineEnd: 0 }}
        />
      </Layout.Sider>

      <Layout style={{ minWidth: 0, background: 'var(--bg)' }}>
        <Layout.Header style={{
          height: 56, lineHeight: 'normal', padding: '0 24px', background: '#fff',
          borderBottom: '1px solid var(--line)', display: 'flex', alignItems: 'center',
          justifyContent: 'space-between', gap: 16, position: 'sticky', top: 0, zIndex: 10,
        }}>
          <Breadcrumb items={[
            { title: '管理后台' },
            { title: pageTitle },
            ...(subTitle ? [{ title: subTitle }] : []),
          ]} />
          <Space size={4} align="center">
            <Typography.Text type="secondary" style={{ fontSize: 13 }}>
              <UserOutlined style={{ marginRight: 5 }} />{username || '未命名账号'}
            </Typography.Text>
            <Button type="text" size="small" icon={<LogoutOutlined />} onClick={doLogout}>退出登录</Button>
          </Space>
        </Layout.Header>

        <Layout.Content style={{ padding: '22px 26px 40px', minWidth: 0 }}>
          {page === 'exam' && (
            subView ? (
              subView.kind === 'grading'
                ? <GradingRouter exam={subView.exam} onBack={() => setSubView(null)} />
                : <ResultRouter exam={subView.exam} onBack={() => setSubView(null)} />
            ) : (
              <ExamsPage
                page={listState.page} size={listState.size} kw={listState.kw}
                onStateChange={setListState}
                onGrading={(exam) => setSubView({ kind: 'grading', exam })}
                onResult={(exam) => setSubView({ kind: 'result', exam })}
              />
            )
          )}
          {page === 'question' && <BankPage />}
          {page === 'paper' && <PaperPage />}
          {page === 'settings' && <SettingsPage />}
        </Layout.Content>
      </Layout>
    </Layout>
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
