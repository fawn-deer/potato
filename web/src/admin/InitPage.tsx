import { useEffect, useState } from 'react';
import { adminApi } from '../shared/api';
import { setAdminSid } from '../shared/session';
import { Field, toast } from '../shared/ui';

/** 首次启动创建管理员并建立管理端会话。 */
export function InitPage() {
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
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

  function submit() {
    if (busy) return;
    setErr('');
    if (!username.trim() || !password) { setErr('账号与密码必填'); return; }
    if (password !== confirm) { setErr('两次输入的密码不一致'); return; }
    setBusy(true);
    adminApi.initAdmin({ username: username.trim(), password }).run().then(d => {
      setAdminSid(d.sid);
      toast('初始化成功');
      goAdmin();
    }).catch((e: any) => {
      setErr(e.message || '初始化失败');
      setBusy(false);
    });
  }

  if (checking) {
    return <div className="login-page"><div className="login-card">
      <div className="pending"><div className="spinner" /><div>正在检查初始化状态…</div></div>
    </div></div>;
  }

  return (
    <div className="login-page">
      <div className="login-card">
        <div className="login-logo">考</div>
        <h2>系统初始化</h2>
        <p className="sub">首次使用，请创建管理员账号</p>
        <form className="login-form" onSubmit={e => { e.preventDefault(); submit(); }}>
          <Field label="账号"><input value={username} onChange={e => setUsername(e.target.value)} placeholder="请输入管理员账号" /></Field>
          <Field label="密码"><input type="password" value={password} onChange={e => setPassword(e.target.value)} placeholder="请输入密码" /></Field>
          <Field label="确认密码"><input type="password" value={confirm} onChange={e => setConfirm(e.target.value)} placeholder="请再次输入密码" /></Field>
          {err && <div className="err-line show">{err}</div>}
          <button type="submit" className="btn btn-block" disabled={busy}>{busy ? '创建中…' : '创建管理员并进入'}</button>
        </form>
      </div>
    </div>
  );
}
