import { useEffect, useState } from 'react';
import { adminApi } from '../shared/api';
import type { AdminDTO, AuditLogDTO, MultiScoreStrategy, SettingsDTO } from '../shared/types';
import { Field, Modal, Pill, toast } from '../shared/ui';

/** 后端未返回字段时使用的默认设置。 */
const DEFAULT_SETTINGS: SettingsDTO = {
  system_name: '培训考试系统',
  default_pass_score_x100: 6000,
  multi_score_strategy: 'no_partial',
  allow_query: true,
  switch_warn_threshold: 3,
};

export function SettingsPage() {
  const [editing, setEditing] = useState<SettingsDTO>(DEFAULT_SETTINGS);
  const [passText, setPassText] = useState(String(DEFAULT_SETTINGS.default_pass_score_x100 / 100));
  const [admins, setAdmins] = useState<AdminDTO[]>([]);
  const [logs, setLogs] = useState<AuditLogDTO[]>([]);
  const [addOpen, setAddOpen] = useState(false);
  const [resetAdmin, setResetAdmin] = useState<AdminDTO | null>(null);
  const [tempPwd, setTempPwd] = useState('');
  const [reloadKey, setReloadKey] = useState(0);
  const [saving, setSaving] = useState(false);
  const refresh = () => setReloadKey(k => k + 1);
  useEffect(() => {
    adminApi.settings().run()
      .then(s => {
        const passX100 = Number(s.default_pass_score_x100 ?? DEFAULT_SETTINGS.default_pass_score_x100);
        setEditing({
          system_name: s.system_name || DEFAULT_SETTINGS.system_name,
          default_pass_score_x100: passX100,
          multi_score_strategy: s.multi_score_strategy || DEFAULT_SETTINGS.multi_score_strategy,
          allow_query: s.allow_query ?? DEFAULT_SETTINGS.allow_query,
          switch_warn_threshold: Number(s.switch_warn_threshold ?? DEFAULT_SETTINGS.switch_warn_threshold),
        });
        setPassText(String(passX100 / 100));
      })
      .catch((e: any) => toast(e.message || '加载配置失败'));
    adminApi.admins().run().then(setAdmins).catch(() => {});
    adminApi.auditLogs().run().then(d => setLogs(Array.isArray(d) ? d : [])).catch(() => {});
  }, [reloadKey]);

  const patch = (p: Partial<SettingsDTO>) => setEditing(cur => ({ ...cur, ...p }));

  const save = () => {
    setSaving(true);
    adminApi.updateSettings({
      system_name: editing.system_name.trim() || DEFAULT_SETTINGS.system_name,
      default_pass_score_x100: Math.round(Number(passText || 0) * 100),
      multi_score_strategy: editing.multi_score_strategy,
      allow_query: editing.allow_query,
      switch_warn_threshold: Math.max(1, Math.round(Number(editing.switch_warn_threshold))),
    }).run()
      .then(() => { toast('配置已保存'); refresh(); })
      .catch((e: any) => toast(e.message || '保存失败'))
      .finally(() => setSaving(false));
  };

  return <>
    <div className="page-head"><div><h1>系统设置</h1><p>基础配置、管理员账号与操作日志</p></div></div>
    <div className="panel">
      <div className="panel-head"><b>基础配置</b></div>
      <div className="panel-body">
        <div className="form-grid">
          <Field label="系统名称">
            <input id="setName" value={editing.system_name} onChange={e => patch({ system_name: e.target.value })} />
          </Field>
          <Field label="默认及格线（分）">
            <input id="setPass" type="number" min={0} step={1} value={passText}
              onChange={e => setPassText(e.target.value)} />
          </Field>
          <Field label="多选判分策略">
            <select id="setMulti" value={editing.multi_score_strategy}
              onChange={e => patch({ multi_score_strategy: e.target.value as MultiScoreStrategy })}>
              <option value="no_partial">少选不得分</option><option value="partial">少选得半分</option>
            </select>
          </Field>
          <Field label="是否允许考生查分">
            <select id="setQuery" value={editing.allow_query ? '1' : '0'}
              onChange={e => patch({ allow_query: e.target.value === '1' })}>
              <option value="1">允许（仅总分，不展示答案）</option><option value="0">不允许</option>
            </select>
          </Field>
          <Field label="切屏提醒阈值（次）">
            <input id="setWarn" type="number" min={1} step={1} value={editing.switch_warn_threshold}
              onChange={e => patch({ switch_warn_threshold: Number(e.target.value || 1) })} />
          </Field>
        </div>
        <div className="hint" style={{ marginTop: 12 }}>数据库与运行模式由配置文件决定。</div>
        <div style={{ marginTop: 16 }}><button className="btn" id="setSave" disabled={saving} onClick={save}>
          {saving ? '保存中…' : '保存配置'}
        </button></div>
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
