import { useEffect, useState } from 'react';
import { adminApi } from '../shared/api';
import type { SettingsDTO, AdminDTO, AuditLogDTO } from '../shared/types';
import { Field, Modal, Pill, confirmDialog, toast } from '../shared/ui';

export function SettingsPage() {
  const [settings, setSettings] = useState<SettingsDTO | null>(null);
  const [admins, setAdmins] = useState<AdminDTO[]>([]);
  const [logs, setLogs] = useState<AuditLogDTO[]>([]);
  const [addOpen, setAddOpen] = useState(false);
  const [resetAdmin, setResetAdmin] = useState<AdminDTO | null>(null);
  const [tempPwd, setTempPwd] = useState('');
  const [reloadKey, setReloadKey] = useState(0);
  const refresh = () => setReloadKey(k => k + 1);
  useEffect(() => {
    adminApi.settings().run().then(setSettings).catch((e: any) => toast(e.message || '加载配置失败'));
    adminApi.admins().run().then(setAdmins).catch(() => {});
    adminApi.auditLogs().run().then(d => setLogs(Array.isArray(d) ? d : [])).catch(() => {});
  }, [reloadKey]);

  const sysName = settings?.sys_name ?? settings?.sysName ?? '';
  const pass = settings?.pass_score_x100 ?? settings?.passScore ?? 6000;
  const multi = settings?.multi_score_strategy ?? settings?.multiScore ?? 'no_partial';
  const allowQuery = settings?.allow_query ?? settings?.allowQuery ?? true;

  return <>
    <div className="page-head"><div><h1>系统设置</h1><p>基础配置、管理员账号与操作日志</p></div></div>
    <div className="panel">
      <div className="panel-head"><b>基础配置</b></div>
      <div className="panel-body">
        <div className="form-grid">
          <Field label="系统名称"><input id="setName" defaultValue={sysName} key={'n' + reloadKey} /></Field>
          <Field label="默认及格线（分）"><input id="setPass" type="number" min={0} defaultValue={pass / 100} key={'p' + reloadKey} /></Field>
          <Field label="多选判分策略"><select id="setMulti" defaultValue={multi} key={'m' + reloadKey}>
            <option value="no_partial">少选不得分</option><option value="partial">少选得半分</option>
          </select></Field>
          <Field label="是否允许考生查分"><select id="setQuery" defaultValue={allowQuery ? '1' : '0'} key={'q' + reloadKey}>
            <option value="1">允许（仅总分，不展示答案）</option><option value="0">不允许</option>
          </select></Field>
          <Field label="数据库"><input value="SQLite · data/exam.db" disabled /></Field>
          <Field label="运行模式"><input value="standalone" disabled /></Field>
        </div>
        <div style={{ marginTop: 16 }}><button className="btn" onClick={() => {
          const getName = (document.getElementById('setName') as HTMLInputElement)?.value;
          const getPass = (document.getElementById('setPass') as HTMLInputElement)?.value;
          const getMulti = (document.getElementById('setMulti') as HTMLSelectElement)?.value;
          const getQuery = (document.getElementById('setQuery') as HTMLSelectElement)?.value;
          adminApi.updateSettings({
            sys_name: getName?.trim() || '培训考试系统',
            pass_score_x100: Math.round(Number(getPass || 60) * 100),
            multi_score_strategy: getMulti || 'no_partial',
            allow_query: getQuery === '1',
          }).run().then(() => { toast('配置已保存'); refresh(); }).catch((e: any) => toast(e.message || '保存失败'));
        }}>保存配置</button></div>
      </div>
    </div>
    <div className="panel">
      <div className="panel-head"><b>管理员账号</b><button className="btn sm sec" onClick={() => setAddOpen(true)}>新增管理员</button></div>
      <table>
        <thead><tr><th>账号</th><th>状态</th><th>创建时间</th><th>操作</th></tr></thead>
        <tbody>
          {admins.map(a => <tr key={a.id}>
            <td><b>{a.username}</b></td>
            <td>{a.status ? <Pill tone="ok">启用</Pill> : <Pill tone="gray">停用</Pill>}</td>
            <td className="mono">{a.created_at ?? a.createdAt}</td>
            <td><div className="row-actions">
              <button className="link" onClick={() => adminApi.updateAdmin(a.id, { status: a.status ? 0 : 1 }).run()
                .then(() => { toast(a.status ? '已停用' : '已启用'); refresh(); }).catch((e: any) => toast(e.message))}>{a.status ? '停用' : '启用'}</button>
              <button className="link" onClick={() => adminApi.updateAdmin(a.id, { action: 'reset' }).run()
                .then((d: any) => { toast('密码已重置'); setResetAdmin(a); setTempPwd(d?.temp_password || 'ExTmp#2026'); refresh(); })
                .catch((e: any) => toast(e.message))}>重置密码</button>
            </div></td>
          </tr>)}
          {!admins.length && <tr><td colSpan={4}><div className="empty">暂无管理员</div></td></tr>}
        </tbody>
      </table>
    </div>
    <div className="panel">
      <div className="panel-head"><b>操作日志</b><span className="muted" style={{ fontSize: 12.5 }}>最近 50 条</span></div>
      <table>
        <thead><tr><th>时间</th><th>操作人</th><th>动作</th><th>对象</th></tr></thead>
        <tbody>
          {logs.slice(0, 50).map((l, i) => <tr key={i}>
            <td className="mono">{l.at}</td><td>{l.operator}</td><td><b>{l.action}</b></td><td>{l.target || '—'}</td>
          </tr>)}
          {!logs.length && <tr><td colSpan={4}><div className="empty">暂无日志</div></td></tr>}
        </tbody>
      </table>
    </div>
    {addOpen && <AddAdminModal onClose={() => setAddOpen(false)} onSaved={() => { setAddOpen(false); refresh(); }} />}
    {resetAdmin && <Modal title={`重置密码 · ${resetAdmin.username}`} subtitle="请将临时密码线下告知该管理员，登录后自行修改" onClose={() => setResetAdmin(null)}
      footer={<button className="btn" onClick={() => setResetAdmin(null)}>知道了</button>}>
      <div style={{ background: '#fafbfd', border: '1px solid var(--line)', borderRadius: 10, padding: 16, textAlign: 'center', fontSize: 22, fontWeight: 700, letterSpacing: 1 }}>{tempPwd}</div>
    </Modal>}
  </>;
}

function AddAdminModal({ onClose, onSaved }: { onClose: () => void; onSaved: () => void }) {
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [err, setErr] = useState('');
  return <Modal title="新增管理员" onClose={onClose}
    footer={<><button className="btn sec" onClick={onClose}>取消</button>
      <button className="btn" onClick={() => {
        if (!username.trim()) { setErr('账号必填'); return; }
        adminApi.createAdmin({ username, password }).run().then(() => { toast('已新增管理员'); onSaved(); }).catch((e: any) => setErr(e.message || '新增失败'));
      }}>添加</button></>}>
    <div className="form-grid">
      <Field label="管理员账号"><input value={username} onChange={e => setUsername(e.target.value)} placeholder="如 operator" /></Field>
      <Field label="初始密码"><input value={password} onChange={e => setPassword(e.target.value)} placeholder="可留空由系统生成" /></Field>
    </div>
    {err && <div className="err-line show">{err}</div>}
  </Modal>;
}
