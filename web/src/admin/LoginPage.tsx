import { useEffect, useState } from 'react';
import { adminApi } from '../shared/api';
import { clearAdminSid, getAdminSid, setAdminSid } from '../shared/session';
import { Field, toast } from '../shared/ui';

/** 管理端独立登录页，路由 #/login。 */
export function LoginPage() {
  const [u, setU] = useState('');
  const [p, setP] = useState('');
  const [err, setErr] = useState('');
  const [checking, setChecking] = useState(true);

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

  function submit() {
    if (!u || !p) { setErr('账号与密码必填'); return; }
    setErr('');
    adminApi.login(u, p).run().then(d => {
      setAdminSid(d.sid);
      toast('登录成功');
      location.hash = '';
    }).catch((e: any) => setErr(e.message || '登录失败'));
  }

  if (checking) {
    return <div className="login-page"><div className="login-card">
      <div className="pending"><div className="spinner" /><div>正在检查登录状态…</div></div>
    </div></div>;
  }

  return (
    <div className="login-page">
      <div className="login-card">
        <div className="login-logo">考</div>
        <h2>培训考试系统</h2>
        <p className="sub">管理端登录 · 请用管理员账号进入</p>
        <form className="login-form" onSubmit={e => { e.preventDefault(); submit(); }}>
          <Field label="账号"><input value={u} onChange={e => setU(e.target.value)} placeholder="请输入账号" /></Field>
          <Field label="密码"><input type="password" value={p} onChange={e => setP(e.target.value)} placeholder="请输入密码" /></Field>
          {err && <div className="err-line show">{err}</div>}
          <button type="submit" className="btn btn-block">登录</button>
        </form>
      </div>
    </div>
  );
}
