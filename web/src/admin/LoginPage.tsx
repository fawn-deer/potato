import { useEffect, useState, type CSSProperties } from 'react';
import { Alert, Button, Card, Form, Input, Spin, Typography } from 'antd';
import { adminApi } from '../shared/api';
import { clearAdminSid, getAdminSid, setAdminSid } from '../shared/session';
import { toast } from '../shared/ui';

type LoginValues = { username: string; password: string };

/* 页面外壳：整屏居中，保留原有浅色渐变背景。 */
const SHELL: CSSProperties = {
  minHeight: '100vh',
  boxSizing: 'border-box',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  padding: 16,
  background: 'linear-gradient(135deg,#f4f6fa,#e8eeff)',
};

const CARD: CSSProperties = {
  width: 'min(400px, 92vw)',
  borderRadius: 18,
  boxShadow: '0 24px 60px rgba(16,23,36,.14)',
};

/** 管理端独立登录页，路由 #/login。 */
export function LoginPage() {
  const [err, setErr] = useState('');
  const [checking, setChecking] = useState(true);
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    let alive = true;
    // 未初始化优先于登录：先看初始化状态，再看已有会话是否有效。
    adminApi.initStatus().run().then(d => {
      if (!alive) return;
      if (!d.initialized) { location.hash = '#/init'; return; }
      if (!getAdminSid()) { setChecking(false); return; }
      adminApi.me().run().then(() => {
        if (!alive) return;
        location.hash = '';
      }).catch(() => {
        if (!alive) return;
        clearAdminSid();
        setChecking(false);
      });
    }).catch(() => {
      if (!alive) return;
      setChecking(false);
    });
    return () => { alive = false; };
  }, []);

  function onFinish(values: LoginValues) {
    setErr('');
    setSubmitting(true);
    adminApi.login(values.username, values.password).run().then(d => {
      setAdminSid(d.sid);
      toast('登录成功');
      location.hash = '';
    }).catch((e: any) => {
      setErr(e.message || '登录失败');
      setSubmitting(false);
    });
  }

  if (checking) {
    return (
      <div style={SHELL}>
        <Card variant="borderless" style={CARD} styles={{ body: { padding: 40 } }}>
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 14 }}>
            <Spin size="large" />
            <Typography.Text type="secondary">正在检查登录状态…</Typography.Text>
          </div>
        </Card>
      </div>
    );
  }

  return (
    <div style={SHELL}>
      <Card variant="borderless" style={CARD} styles={{ body: { padding: '32px 30px' } }}>
        <div style={{
          width: 52, height: 52, borderRadius: 15, background: 'var(--brand)', color: '#fff',
          display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 22, fontWeight: 700,
          marginBottom: 20,
        }}>考</div>
        <Typography.Title level={4} style={{ margin: '0 0 6px' }}>培训考试系统</Typography.Title>
        <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 24 }}>
          管理端登录 · 请用管理员账号进入
        </Typography.Text>
        <Form<LoginValues>
          layout="vertical"
          requiredMark={false}
          disabled={submitting}
          onFinish={onFinish}
        >
          <Form.Item name="username" label="账号" rules={[{ required: true, message: '账号与密码必填' }]}>
            <Input placeholder="请输入账号" autoComplete="username" />
          </Form.Item>
          <Form.Item name="password" label="密码" rules={[{ required: true, message: '账号与密码必填' }]}>
            <Input.Password placeholder="请输入密码" autoComplete="current-password" />
          </Form.Item>
          {err && <Alert type="error" showIcon title={err} style={{ marginBottom: 16 }} />}
          <Form.Item style={{ marginBottom: 0 }}>
            <Button type="primary" block htmlType="submit" loading={submitting}>登录</Button>
          </Form.Item>
        </Form>
      </Card>
    </div>
  );
}
