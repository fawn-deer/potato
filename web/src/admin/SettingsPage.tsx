import { useEffect, useState } from 'react';
import {
  Button, Card, Col, Form, Input, InputNumber, Modal, Row, Select, Space, Table, Tag, Typography,
} from 'antd';
import type { TableColumnsType } from 'antd';
import { adminApi } from '../shared/api';
import type { AdminDTO, AuditLogDTO, MultiScoreStrategy, SettingsDTO } from '../shared/types';
import { Empty, toast } from '../shared/ui';

/** 后端未返回字段时使用的默认设置。 */
const DEFAULT_SETTINGS: SettingsDTO = {
  system_name: '培训考试系统',
  default_pass_score_x100: 6000,
  multi_score_strategy: 'no_partial',
  allow_query: true,
  switch_warn_threshold: 3,
};

const MULTI_OPTIONS: Array<{ value: MultiScoreStrategy; label: string }> = [
  { value: 'no_partial', label: '少选不得分' },
  { value: 'partial', label: '少选得半分' },
];

const QUERY_OPTIONS: Array<{ value: '1' | '0'; label: string }> = [
  { value: '1', label: '允许（仅总分，不展示答案）' },
  { value: '0', label: '不允许' },
];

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
    adminApi.auditLogs().run()
      .then(rows => setLogs((Array.isArray(rows) ? rows : []).map(l => ({
        at: l.at ?? '',
        operator: l.operator,
        action: l.action,
        target: l.target ?? undefined,
      }))))
      .catch(() => {});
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
      .then(() => {
        toast('配置已保存');
        // 通知后台壳刷新侧栏品牌区的系统名称。
        window.dispatchEvent(new CustomEvent('potato:settings-updated'));
        refresh();
      })
      .catch((e: any) => toast(e.message || '保存失败'))
      .finally(() => setSaving(false));
  };

  /** 统一处理管理员操作：成功提示 + 可选副作用 + 刷新列表。 */
  const runAction = (p: Promise<any>, okText: string, after?: (d: any) => void) => p
    .then(d => { toast(okText); after?.(d); refresh(); })
    .catch((e: any) => toast(e.message));

  const toggleStatus = (a: AdminDTO) => runAction(adminApi.updateAdmin(a.id, { status: a.status ? 0 : 1 }).run(),
    a.status ? '已停用' : '已启用');

  /** 重置密码走专用接口，临时密码由后端生成，仅在该响应中返回一次。 */
  const resetPassword = (a: AdminDTO) => adminApi.resetAdminPassword(a.id).run()
    .then((d: any) => {
      const pwd = d?.temp_password;
      if (!pwd) { toast('重置失败：未返回临时密码'); return; }
      toast('密码已重置');
      setResetAdmin(a);
      setTempPwd(pwd);
      refresh();
    })
    .catch((e: any) => toast(e.message || '重置失败'));

  const adminColumns: TableColumnsType<AdminDTO> = [
    {
      title: '账号',
      key: 'username',
      render: (_, a) => <Typography.Text strong>{a.username}</Typography.Text>,
    },
    {
      title: '状态',
      key: 'status',
      width: 90,
      render: (_, a) => (a.status ? <Tag color="success">启用</Tag> : <Tag>停用</Tag>),
    },
    {
      title: '创建时间',
      key: 'created_at',
      render: (_, a) => <span className="mono">{a.created_at ?? a.createdAt ?? '—'}</span>,
    },
    {
      title: '操作',
      key: 'actions',
      width: 170,
      render: (_, a) => (
        <Space size={4}>
          <Button type="link" size="small" onClick={() => toggleStatus(a)}>{a.status ? '停用' : '启用'}</Button>
          <Button type="link" size="small" onClick={() => resetPassword(a)}>重置密码</Button>
        </Space>
      ),
    },
  ];

  /** 审计日志无稳定主键，按顺序生成行键。 */
  const logRows = logs.slice(0, 50).map((l, i) => ({ ...l, key: `${i}-${l.at}` }));

  const logColumns: TableColumnsType<AuditLogDTO & { key: string }> = [
    { title: '时间', key: 'at', width: 200, render: (_, l) => <span className="mono">{l.at}</span> },
    { title: '操作人', key: 'operator', width: 140, render: (_, l) => l.operator },
    { title: '动作', key: 'action', width: 200, render: (_, l) => <Typography.Text strong>{l.action}</Typography.Text> },
    { title: '对象', key: 'target', render: (_, l) => l.target || '—' },
  ];

  return <>
    <div className="page-head">
      <div>
        <Typography.Title level={4} style={{ margin: 0 }}>系统设置</Typography.Title>
        <Typography.Text type="secondary">基础配置、管理员账号与操作日志</Typography.Text>
      </div>
    </div>

    <Card
      title="基础配置"
      style={{ marginBottom: 16 }}
      styles={{ body: { padding: 16 } }}
    >
      <Form layout="vertical" requiredMark={false}>
        <Row gutter={20}>
          <Col xs={24} md={12}>
            <Form.Item label="系统名称">
              <Input id="setName" value={editing.system_name}
                onChange={e => patch({ system_name: e.target.value })} />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item label="默认及格线（分）">
              <InputNumber<string> id="setPass" stringMode min="0" step="1" style={{ width: '100%' }}
                value={passText}
                onChange={v => setPassText(v == null ? '' : String(v))} />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item label="多选判分策略">
              <Select<MultiScoreStrategy> id="setMulti" style={{ width: '100%' }}
                value={editing.multi_score_strategy} options={MULTI_OPTIONS}
                onChange={v => patch({ multi_score_strategy: v })} />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item label="是否允许考生查分">
              <Select id="setQuery" style={{ width: '100%' }}
                value={editing.allow_query ? '1' : '0'} options={QUERY_OPTIONS}
                onChange={v => patch({ allow_query: v === '1' })} />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item label="切屏提醒阈值（次）" style={{ marginBottom: 8 }}>
              <InputNumber id="setWarn" min={1} step={1} style={{ width: '100%' }}
                value={editing.switch_warn_threshold}
                onChange={v => patch({ switch_warn_threshold: Number(v ?? 1) })} />
            </Form.Item>
          </Col>
        </Row>
        <Typography.Text type="secondary" style={{ fontSize: 12.5 }}>数据库与运行模式由配置文件决定。</Typography.Text>
        <div style={{ marginTop: 16 }}>
          <Button id="setSave" type="primary" loading={saving} onClick={save}>保存配置</Button>
        </div>
      </Form>
    </Card>

    <Card
      title="管理员账号"
      style={{ marginBottom: 16 }}
      styles={{ body: { padding: 0 } }}
      extra={<Button size="small" onClick={() => setAddOpen(true)}>新增管理员</Button>}
    >
      <Table<AdminDTO>
        rowKey="id"
        pagination={false}
        columns={adminColumns}
        dataSource={admins}
        locale={{ emptyText: <Empty>暂无管理员</Empty> }}
      />
    </Card>

    <Card
      title="操作日志"
      style={{ marginBottom: 16 }}
      styles={{ body: { padding: 0 } }}
      extra={<Typography.Text type="secondary" style={{ fontSize: 12.5 }}>最近 50 条</Typography.Text>}
    >
      <Table<AuditLogDTO & { key: string }>
        rowKey="key"
        pagination={false}
        columns={logColumns}
        dataSource={logRows}
        locale={{ emptyText: <Empty>暂无日志</Empty> }}
      />
    </Card>

    {addOpen && <AddAdminModal onClose={() => setAddOpen(false)} onSaved={() => { setAddOpen(false); refresh(); }} />}

    {resetAdmin && (
      <Modal
        open
        centered
        width={520}
        title={`重置密码 · ${resetAdmin.username}`}
        onCancel={() => setResetAdmin(null)}
        footer={<Button onClick={() => setResetAdmin(null)}>知道了</Button>}
      >
        <Typography.Text type="secondary">请将临时密码线下告知该管理员，登录后自行修改</Typography.Text>
        <div style={{
          marginTop: 12, background: 'var(--panel)', border: '1px solid var(--line)',
          borderRadius: 10, padding: 16, textAlign: 'center',
        }}>
          <Typography.Text strong copyable style={{ fontSize: 22, letterSpacing: 1 }}>{tempPwd}</Typography.Text>
        </div>
      </Modal>
    )}
  </>;
}

function AddAdminModal({ onClose, onSaved }: { onClose: () => void; onSaved: () => void }) {
  const [form] = Form.useForm<{ username: string; password?: string }>();
  const [submitting, setSubmitting] = useState(false);
  const [err, setErr] = useState('');
  return <Modal
    open
    centered
    width={520}
    title="新增管理员"
    okText="添加"
    cancelText="取消"
    confirmLoading={submitting}
    onOk={() => form.submit()}
    onCancel={onClose}
  >
    <Form
      form={form}
      layout="vertical"
      requiredMark={false}
      onFinish={values => {
        setErr('');
        setSubmitting(true);
        adminApi.createAdmin({ username: values.username, password: values.password ?? '' }).run()
          .then(() => { toast('已新增管理员'); onSaved(); })
          .catch((e: any) => setErr(e.message || '新增失败'))
          .finally(() => setSubmitting(false));
      }}
    >
      <Form.Item name="username" label="管理员账号"
        rules={[{ required: true, whitespace: true, message: '账号必填' }]}>
        <Input placeholder="如 operator" autoComplete="off" />
      </Form.Item>
      <Form.Item name="password" label="初始密码" style={{ marginBottom: 8 }}>
        <Input.Password placeholder="可留空由系统生成" autoComplete="new-password" />
      </Form.Item>
    </Form>
    {err && <div style={{ marginTop: 8 }}><Typography.Text type="danger">{err}</Typography.Text></div>}
  </Modal>;
}
