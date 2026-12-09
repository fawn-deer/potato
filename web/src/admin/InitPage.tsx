import { useEffect, useState, type CSSProperties } from 'react';
import { Alert, Button, Card, Form, Input, Spin, Typography } from 'antd';
import { adminApi } from '../shared/api';
import { setAdminSid } from '../shared/session';
import { toast } from '../shared/ui';

type InitValues = { username: string; password: string; confirm: string };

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

/** 首次启动创建管理员并建立管理端会话。 */
export function InitPage() {
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const [checking, setChecking] = useState(true);

  useEffect(() => {
    adminApi.initStatus().run().then(d => {
      if (d.initialized) { goAdmin(); return; }
      setChecking(false);
    }).catch((e: any) => {
      setErr(e.message || '无法连接后端服务');
      setChecking(false);
    });
  }, []);

  function goAdmin() {
    location.hash = '';
  }

  function onFinish(values: InitValues) {
    setErr('');
    setBusy(true);
    adminApi.initAdmin({ username: values.username.trim(), password: values.password }).run().then(d => {
      setAdminSid(d.sid);
      toast('初始化成功');
      goAdmin();
    }).catch((e: any) => {
      setErr(e.message || '初始化失败');
      setBusy(false);
    });
  }

  if (checking) {
    return (
      <div style={SHELL}>
        <Card variant="borderless" style={CARD} styles={{ body: { padding: 40 } }}>
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 14 }}>
            <Spin size="large" />
            <Typography.Text type="secondary">正在检查初始化状态…</Typography.Text>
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
        <Typography.Title level={4} style={{ margin: '0 0 6px' }}>系统初始化</Typography.Title>
        <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 24 }}>
          首次使用，请创建管理员账号
        </Typography.Text>
        <Form<InitValues>
          layout="vertical"
          requiredMark={false}
          disabled={busy}
          onFinish={onFinish}
        >
          <Form.Item
            name="username"
            label="账号"
            rules={[{ required: true, whitespace: true, message: '账号与密码必填' }]}
          >
            <Input placeholder="请输入管理员账号" autoComplete="username" />
          </Form.Item>
          <Form.Item
            name="password"
            label="密码"
            rules={[{ required: true, message: '账号与密码必填' }]}
          >
            <Input.Password placeholder="请输入密码" autoComplete="new-password" />
          </Form.Item>
          <Form.Item
            name="confirm"
            label="确认密码"
            dependencies={['password']}
            rules={[
              { required: true, message: '两次输入的密码不一致' },
              ({ getFieldValue }) => ({
                validator(_, value) {
                  if (!value || getFieldValue('password') === value) return Promise.resolve();
                  return Promise.reject(new Error('两次输入的密码不一致'));
                },
              }),
            ]}
          >
            <Input.Password placeholder="请再次输入密码" autoComplete="new-password" />
          </Form.Item>
          {err && <Alert type="error" showIcon title={err} style={{ marginBottom: 16 }} />}
          <Form.Item style={{ marginBottom: 0 }}>
            <Button type="primary" block htmlType="submit" loading={busy}>
              {busy ? '创建中…' : '创建管理员并进入'}
            </Button>
          </Form.Item>
        </Form>
      </Card>
    </div>
  );
}
