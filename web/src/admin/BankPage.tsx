import { useEffect, useState } from 'react';
import {
  Alert, Button, Card, Checkbox, Col, Form, Input, InputNumber, Pagination, Popconfirm, Radio, Row,
  Select, Space, Table, Tag, Typography, Upload, type TableColumnsType,
} from 'antd';
import {
  DeleteOutlined, DownloadOutlined, DownOutlined, EditOutlined, PlusOutlined, SearchOutlined,
  UploadOutlined, UpOutlined,
} from '@ant-design/icons';
import { adminApi, downloadBlob, downloadCsv } from '../shared/api';
import type { BankDTO, QuestionDTO, Page as PageType, OptionDTO, QuestionType, Difficulty } from '../shared/types';
import { TYPE_LABEL, DIFF_LABEL } from '../shared/types';
import { fmtScore } from '../shared/format';
import { Modal, Pager, Pill, Empty, toast } from '../shared/ui';

const TYPES: QuestionType[] = ['radio', 'multiple', 'judge', 'essay'];
const DIFFS: Difficulty[] = ['easy', 'medium', 'hard'];

const { Text, Title } = Typography;
const MONO = { fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace' } as const;

const diffTone = (d: Difficulty): 'ok' | 'warn' | 'bad' => d === 'easy' ? 'ok' : d === 'medium' ? 'warn' : 'bad';

export function BankPage() {
  const [banks, setBanks] = useState<PageType<BankDTO>>({ items: [], total: 0, page: 1, page_size: 8 });
  const [bankId, setBankId] = useState<string>('');
  const [bPage, setBPage] = useState(1);
  const [qPage, setQPage] = useState(1);
  const [qSize, setQSize] = useState(10);
  const [kw, setKw] = useState('');
  const [type, setType] = useState<QuestionType | ''>('');
  const [questions, setQuestions] = useState<PageType<QuestionDTO>>({ items: [], total: 0, page: 1, page_size: 10 });
  const [modal, setModal] = useState<{ kind: 'bank' | 'question'; id?: string; question?: QuestionDTO } | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  // 题目多选暂存区：key 为 String(q.id)，value 保留题目用于跨页展示题干
  const [selected, setSelected] = useState<Map<string, QuestionDTO>>(new Map());
  // 暂存区默认展开；清空后整体隐藏，再次选择时沿用当前展开/收起状态
  const [stagingOpen, setStagingOpen] = useState(true);
  const [bulkDeleting, setBulkDeleting] = useState(false);

  const refresh = () => setReloadKey(k => k + 1);
  useEffect(() => {
    adminApi.banks({ page: bPage, page_size: 8 }).run().then(d => {
      setBanks(d);
      if (!d.items.some(b => String(b.id) === bankId)) setBankId(String(d.items[0]?.id || ''));
    }).catch((e: any) => toast(e.message || '加载题库失败'));
  }, [bPage, reloadKey]);
  useEffect(() => {
    if (!bankId) return;
    adminApi.questions({ bank_id: bankId, type: type || undefined, kw: kw || undefined, page: qPage, page_size: qSize })
      .run().then(setQuestions).catch((e: any) => toast(e.message || '加载题目失败'));
  }, [bankId, type, kw, qPage, qSize, reloadKey]);

  const currentBank = banks.items.find(b => String(b.id) === bankId);
  const act = (p: Promise<any>, msg: string) => p.then(() => { toast(msg); refresh(); }).catch((e: any) => toast(e.message || '操作失败'));

  function selectBank(id: string) {
    setBankId(id);
    setQPage(1);
    // 题目归属不同题库，切库时清空暂存区
    setSelected(new Map());
  }

  const selectedIds = Array.from(selected.keys());

  function changeSelection(keys: (string | number | bigint)[]) {
    setSelected(prev => {
      const next = new Map<string, QuestionDTO>();
      keys.forEach(k => {
        const id = String(k);
        const q = prev.get(id) || questions.items.find(x => String(x.id) === id);
        // 跨页 key 在当前页数据里找不到时用 #id 占位，题干保留已缓存内容
        next.set(id, q || { id, type: 'radio', stem: `#${id}`, score: 0, difficulty: 'easy', options: [] });
      });
      return next;
    });
  }

  function removeSelected(id: string) {
    setSelected(prev => {
      if (!prev.has(id)) return prev;
      const next = new Map(prev);
      next.delete(id);
      return next;
    });
  }

  async function deleteSelected() {
    const ids = Array.from(selected.keys());
    if (!ids.length) return;
    setBulkDeleting(true);
    try {
      const results = await Promise.allSettled(ids.map(id => adminApi.deleteQuestion(id).run()));
      const failed = results.filter(r => r.status === 'rejected').length;
      const ok = ids.length - failed;
      toast(failed ? `已删除 ${ok} 道，失败 ${failed} 道` : `已删除 ${ok} 道`);
      setSelected(new Map());
      refresh();
    } finally {
      setBulkDeleting(false);
    }
  }

  function importQuestions(file: File) {
    adminApi.importQuestions(bankId, file).run()
      .then(r => { toast(`已导入 ${r.imported} 道，跳过 ${r.skipped?.length || 0} 行`); refresh(); })
      .catch((e: any) => toast(e.message || '导入失败'));
  }

  function downloadTemplate() {
    adminApi.downloadQuestionTemplate().run()
      .then(blob => { downloadBlob(blob, '题目导入模板.xlsx'); toast('模板已下载'); })
      .catch((e: any) => toast(e.message || '下载模板失败'));
  }

  function exportCsv() {
    if (!questions.items.length) { toast('当前筛选结果没有题目'); return; }
    const lines = ['题库,题型,题干,分值,难度,正确答案'];
    questions.items.forEach(q => {
      const ans = (q.options || []).filter(o => o.correct).map(o => o.label || o.k).join('/') || '主观题';
      lines.push([currentBank?.name || '', TYPE_LABEL[q.type], `"${(q.stem || '').replace(/"/g, '""')}"`, fmtScore(q.score), DIFF_LABEL[q.difficulty], ans].join(','));
    });
    downloadCsv('题库导出.csv', lines);
    toast('已导出 ' + questions.items.length + ' 道题');
  }

  const bankColumns: TableColumnsType<BankDTO> = [
    { title: '题库', dataIndex: 'name', ellipsis: true },
    { title: '题数', dataIndex: 'question_count', width: 64, align: 'right', render: (n?: number) => <Text type="secondary">{n ?? 0}</Text> },
  ];

  const questionColumns: TableColumnsType<QuestionDTO> = [
    { title: 'ID', dataIndex: 'id', width: 120, ellipsis: true, render: (id: QuestionDTO['id']) => <span style={MONO}>{String(id)}</span> },
    { title: '题型', dataIndex: 'type', width: 90, render: (t: QuestionType) => <Pill tone="info">{TYPE_LABEL[t]}</Pill> },
    { title: '题干', dataIndex: 'stem' },
    { title: '分值', dataIndex: 'score', width: 72, render: (s: number) => <span style={MONO}>{fmtScore(s)}</span> },
    { title: '难度', dataIndex: 'difficulty', width: 84, render: (d: Difficulty) => <Pill tone={diffTone(d)}>{DIFF_LABEL[d] || d}</Pill> },
    {
      title: '操作', width: 120, render: (_: unknown, q: QuestionDTO) => (
        <Space size={0}>
          <Button type="link" size="small" onClick={() => setModal({ kind: 'question', question: q })}>编辑</Button>
          <Popconfirm
            title="删除题目"
            description="删除后已组卷的试卷会提示题目缺失，确认删除？"
            okText="删除" okButtonProps={{ danger: true }} cancelText="取消"
            onConfirm={() => {
              adminApi.deleteQuestion(q.id).run()
                .then(() => { removeSelected(String(q.id)); toast('题目已删除'); refresh(); })
                .catch((e: any) => toast(e.message || '操作失败'));
            }}          >
            <Button type="link" size="small" danger>删除</Button>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  return (
    <>
      <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 16, flexWrap: 'wrap', marginBottom: 16 }}>
        <div>
          <Title level={4} style={{ margin: 0 }}>题库</Title>
          <Text type="secondary">共 {banks.total} 个题库 · {questions.total} 道当前题目</Text>
        </div>
      </div>

      <Row gutter={16} align="stretch">
        <Col xs={24} lg={8} xl={7} style={{ display: 'flex' }}>
          <Card
            size="small"
            style={{ width: '100%', display: 'flex', flexDirection: 'column' }}
            styles={{ body: { display: 'flex', flexDirection: 'column', flex: 1, minHeight: 0 } }}
            title={`题库（${banks.total}）`}
            extra={
              <Space size={4}>
                <Button type="text" size="small" icon={<PlusOutlined />} title="新建题库" onClick={() => setModal({ kind: 'bank' })} />
                <Button type="text" size="small" icon={<EditOutlined />} title="重命名题库" disabled={!currentBank}
                  onClick={() => setModal({ kind: 'bank', id: String(bankId) })} />
                <Popconfirm
                  title="删除题库"
                  description={`确认删除空题库「${currentBank?.name || ''}」？`}
                  okText="删除" okButtonProps={{ danger: true }} cancelText="取消" disabled={!currentBank}
                  onConfirm={() => {
                    if (!currentBank) return;
                    if ((currentBank.question_count ?? 0) > 0) { toast(`题库下还有 ${currentBank.question_count} 道题，不能删除`); return; }
                    act(adminApi.deleteBank(currentBank.id).run(), '题库已删除');
                  }}
                >
                  <Button type="text" size="small" danger icon={<DeleteOutlined />} title="删除题库" disabled={!currentBank} />
                </Popconfirm>
              </Space>
            }
          >
            <Table<BankDTO>
              size="small"
              rowKey={b => String(b.id)}
              dataSource={banks.items}
              columns={bankColumns}
              pagination={false}
              rowSelection={{
                type: 'radio',
                columnWidth: 36,
                selectedRowKeys: bankId ? [bankId] : [],
                onChange: keys => selectBank(String(keys[0] ?? '')),
              }}
              onRow={b => ({ onClick: () => selectBank(String(b.id)), style: { cursor: 'pointer' } })}
              locale={{ emptyText: <Empty>还没有题库</Empty> }}
            />
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, marginTop: 'auto', paddingTop: 12 }}>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {bPage} / {Math.max(1, Math.ceil(banks.total / 8))} 页 · 共 {banks.total}
              </Text>
              <Pagination size="small" simple current={bPage} pageSize={8} total={banks.total} onChange={p => setBPage(p)} />
            </div>
          </Card>
        </Col>

        <Col xs={24} lg={16} xl={17} style={{ display: 'flex' }}>
          <Card
            size="small"
            style={{ width: '100%', display: 'flex', flexDirection: 'column' }}
            styles={{ body: { display: 'flex', flexDirection: 'column', flex: 1, minHeight: 0 } }}
            title={
              <Space wrap size={6}>
                <Text strong>{currentBank?.name || '请选择题库'}</Text>
                <Text type="secondary" style={{ fontSize: 12.5 }}>{currentBank?.description || currentBank?.desc || ''}</Text>
              </Space>
            }
          >
            <Space wrap style={{ marginBottom: 12 }}>
              <Upload accept=".xlsx" showUploadList={false} disabled={!bankId} beforeUpload={file => { importQuestions(file as File); return false; }}>
                <Button icon={<UploadOutlined />} disabled={!bankId}>导入 Excel</Button>
              </Upload>
              <Button icon={<DownloadOutlined />} onClick={downloadTemplate}>下载模板</Button>
              <Button icon={<DownloadOutlined />} onClick={exportCsv}>导出题库</Button>
              <Button type="primary" icon={<PlusOutlined />} onClick={() => setModal({ kind: 'question' })}>新增题目</Button>
              <Popconfirm
                title="批量删除题目"
                description={`将删除暂存区 ${selected.size} 道题；已组卷的试卷会提示题目缺失，确认删除？`}
                okText="删除" okButtonProps={{ danger: true }} cancelText="取消" disabled={!selected.size}
                onConfirm={deleteSelected}
              >
                <Button danger icon={<DeleteOutlined />} disabled={!selected.size} loading={bulkDeleting}>
                  批量删除{selected.size ? `（${selected.size}）` : ''}
                </Button>
              </Popconfirm>
            </Space>

            <Space wrap style={{ marginBottom: 12 }}>
              <Input
                allowClear prefix={<SearchOutlined />} placeholder="搜索本库题干" value={kw}
                onChange={e => { setKw(e.target.value); setQPage(1); }} style={{ width: 240 }}
              />
              <Select
                value={type} style={{ width: 140 }}
                onChange={v => { setType((v || '') as QuestionType | ''); setQPage(1); }}
                options={[{ value: '', label: '全部题型' }, ...TYPES.map(t => ({ value: t, label: TYPE_LABEL[t] }))]}
              />
              <Button icon={<SearchOutlined />} onClick={refresh}>搜索</Button>
              <Text type="secondary" style={{ fontSize: 12.5 }}>筛选后 {questions.total} 道</Text>
            </Space>

            {selected.size > 0 && (
              <div style={{
                padding: '8px 10px', background: '#fafbfd', border: '1px solid #eef1f6',
                borderRadius: 8, marginBottom: 10,
              }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                  <Text type="secondary" style={{ fontSize: 12.5 }}>暂存区：已选 {selected.size} 道</Text>
                  <Space size={4}>
                    <Button
                      type="link" size="small"
                      icon={stagingOpen ? <UpOutlined /> : <DownOutlined />}
                      onClick={() => setStagingOpen(v => !v)}
                    >
                      {stagingOpen ? '收起' : '展开'}
                    </Button>
                    <Button type="link" size="small" onClick={() => setSelected(new Map())}>清空</Button>
                  </Space>
                </div>
                {stagingOpen && (
                  <Space wrap size={6} align="center" style={{ marginTop: 6 }}>
                    {Array.from(selected.entries()).map(([id, q]) => (
                      <Tag key={id} closable onClose={() => removeSelected(id)}>
                        {(q.stem || `#${id}`).slice(0, 20)}{(q.stem || '').length > 20 ? '…' : ''}
                      </Tag>
                    ))}
                  </Space>
                )}
              </div>
            )}

            <Table<QuestionDTO>
              size="small"
              rowKey={q => String(q.id)}
              dataSource={questions.items}
              columns={questionColumns}
              pagination={false}
              rowSelection={{
                selectedRowKeys: selectedIds,
                preserveSelectedRowKeys: true,
                onChange: keys => changeSelection(keys),
              }}
              locale={{ emptyText: <Empty>{bankId ? '该题库还没有题目' : '请先选择题库'}</Empty> }}
            />
            <div style={{ marginTop: 'auto' }}>
              <Pager total={questions.total} page={qPage} size={qSize}
                onPage={setQPage} onSize={s => { setQSize(s); setQPage(1); }} />
            </div>
          </Card>
        </Col>
      </Row>

      {modal?.kind === 'bank' && <BankForm id={modal.id} onClose={() => setModal(null)} onSaved={() => { setModal(null); refresh(); }} />}
      {modal?.kind === 'question' && <QuestionForm question={modal.question} bankId={String(bankId)} onClose={() => setModal(null)} onSaved={() => { setModal(null); refresh(); }} />}
    </>
  );
}

function BankForm({ id, onClose, onSaved }: { id?: string; onClose: () => void; onSaved: () => void }) {
  const [form] = Form.useForm<{ name: string; desc: string }>();
  const [err, setErr] = useState('');
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    if (!id) return;
    adminApi.allBanks().run().then(d => {
      const b = d.find(x => String(x.id) === id);
      if (b) form.setFieldsValue({ name: b.name, desc: b.description || b.desc || '' });
    }).catch(() => {});
  }, [id, form]);

  const submit = async () => {
    setErr('');
    let values: { name: string; desc: string };
    try {
      values = await form.validateFields();
    } catch {
      return;
    }
    const { name, desc } = values;
    const req = id ? adminApi.updateBank(id, { name, desc, description: desc }) : adminApi.createBank({ name, desc, description: desc });
    setSaving(true);
    req.run()
      .then(() => { toast(id ? '题库已更新' : '题库已创建'); onSaved(); })
      .catch((e: any) => setErr(e.message || '保存失败'))
      .finally(() => setSaving(false));
  };

  return (
    <Modal title={id ? '重命名题库' : '新建题库'} onClose={onClose}
      footer={<Space><Button onClick={onClose}>取消</Button><Button type="primary" loading={saving} onClick={submit}>保存</Button></Space>}>
      <Form form={form} layout="vertical" initialValues={{ name: '', desc: '' }}>
        <Form.Item name="name" label="题库名称" rules={[{ required: true, whitespace: true, message: '题库名称必填' }]}>
          <Input placeholder="如 安全生产题库" />
        </Form.Item>
        <Form.Item name="desc" label="题库说明">
          <Input placeholder="可留空" />
        </Form.Item>
      </Form>
      {err && <Alert type="error" showIcon message={err} style={{ marginTop: 12 }} />}
    </Modal>
  );
}

type QuestionFormValues = {
  type: QuestionType;
  score: number;
  difficulty: Difficulty;
  bank: string;
  stem: string;
  analysis?: string;
};

function QuestionForm({ question, bankId, onClose, onSaved }: { question?: QuestionDTO; bankId: string; onClose: () => void; onSaved: () => void }) {
  const id = question ? String(question.id) : undefined;
  const [form] = Form.useForm<QuestionFormValues>();
  const [options, setOptions] = useState<OptionDTO[]>(() => question?.options?.length
    ? question.options.map(o => ({ ...o }))
    : [
      { k: 'A', content: '', correct: true }, { k: 'B', content: '', correct: false },
      { k: 'C', content: '', correct: false }, { k: 'D', content: '', correct: false },
    ]);
  const [banks, setBanks] = useState<BankDTO[]>([]);
  const [err, setErr] = useState('');
  const [saving, setSaving] = useState(false);
  const type = (Form.useWatch('type', form) ?? 'radio') as QuestionType;

  useEffect(() => {
    adminApi.allBanks().run().then(setBanks).catch(() => {});
  }, []);

  function changeType(t: QuestionType) {
    if (t === 'judge') setOptions([
      { k: 'T', content: '正确', correct: true }, { k: 'F', content: '错误', correct: false },
    ]);
    else if (t === 'essay') setOptions([]);
    else if (!options.length) setOptions([{ k: 'A', content: '', correct: true }, { k: 'B', content: '', correct: false }]);
  }
  function setCorrect(i: number) {
    setOptions(prev => prev.map((o, j) => ({ ...o, correct: type === 'multiple' ? (j === i ? !o.correct : o.correct) : j === i })));
  }

  const save = async () => {
    setErr('');
    let v: QuestionFormValues;
    try {
      v = await form.validateFields();
    } catch {
      return;
    }
    if (!(Number(v.score) > 0)) { setErr('分值必须大于 0'); return; }
    if (v.type !== 'essay') {
      if (options.some(o => !o.content.trim())) { setErr('选项内容不能为空'); return; }
      if (!options.some(o => o.correct)) { setErr('请设置正确答案'); return; }
      if (v.type !== 'multiple' && options.filter(o => o.correct).length > 1) { setErr('单选题只能有一个正确答案'); return; }
    }
    const body = {
      type: v.type, stem: v.stem, score: Number(v.score), bank_id: v.bank,
      difficulty: v.difficulty, analysis: v.analysis || '', options: v.type === 'essay' ? [] : options,
    };
    const req = id ? adminApi.updateQuestion(id, body) : adminApi.createQuestion(body);
    setSaving(true);
    req.run()
      .then(() => { toast(id ? '题目已更新' : '题目已新增'); onSaved(); })
      .catch((e: any) => setErr(e.message || '保存失败'))
      .finally(() => setSaving(false));
  };

  return (
    <Modal wide title={id ? '编辑题目' : '新增题目'} subtitle="单选题与判断题只有一个正确答案" onClose={onClose}
      footer={<Space><Button onClick={onClose}>取消</Button><Button type="primary" loading={saving} onClick={save}>保存</Button></Space>}>
      <Form
        form={form} layout="vertical"
        initialValues={{
          type: question?.type ?? 'radio',
          score: question?.score ?? 1,
          difficulty: question?.difficulty ?? 'easy',
          bank: (() => {
            const b = question?.bank_id ?? question?.bankId;
            return b != null ? String(b) : bankId;
          })(),
          stem: question?.stem ?? '',
          analysis: question?.analysis ?? '',
        }}
        onValuesChange={changed => { if (changed.type) changeType(changed.type as QuestionType); }}
      >
        <Row gutter={12}>
          <Col xs={24} sm={12} md={6}>
            <Form.Item name="type" label="题型">
              <Select options={TYPES.map(t => ({ value: t, label: TYPE_LABEL[t] }))} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12} md={6}>
            <Form.Item name="score" label="分值" rules={[
              { required: true, message: '分值必须大于 0' },
              { type: 'number', min: 0.01, message: '分值必须大于 0' },
            ]}>
              <InputNumber min={1} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12} md={6}>
            <Form.Item name="difficulty" label="难度">
              <Select options={DIFFS.map(d => ({ value: d, label: DIFF_LABEL[d] }))} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12} md={6}>
            <Form.Item name="bank" label="归属题库">
              <Select options={banks.map(b => ({ value: String(b.id), label: b.name }))} />
            </Form.Item>
          </Col>
        </Row>
        <Form.Item name="stem" label="题干" rules={[{ required: true, whitespace: true, message: '题干不能为空' }]}>
          <Input.TextArea autoSize={{ minRows: 2, maxRows: 5 }} placeholder="输入题干" />
        </Form.Item>

        <Form.Item label="选项与正确答案">
          {type === 'essay' ? <Text type="secondary" style={{ fontSize: 12.5 }}>主观题不设选项，由阅卷人评分</Text> : (
            <>
              {options.map((o, i) => (
                <div key={i} style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
                  <span style={{ ...MONO, minWidth: 24, textAlign: 'center' }}>{o.k}</span>
                  <Input
                    value={o.content} placeholder="选项内容"
                    onChange={e => setOptions(prev => prev.map((x, j) => j === i ? { ...x, content: e.target.value } : x))}
                  />
                  {type === 'multiple'
                    ? <Checkbox checked={o.correct} onChange={() => setCorrect(i)} />
                    : <Radio checked={o.correct} onChange={() => setCorrect(i)} />}
                  <Text type="secondary" style={{ fontSize: 12 }}>正确</Text>
                  {type !== 'judge' && (
                    <Button size="small" danger icon={<DeleteOutlined />} title="删除选项"
                      onClick={() => setOptions(prev => prev.filter((_, j) => j !== i).map((x, j) => ({ ...x, k: String.fromCharCode(65 + j) })))} />
                  )}
                </div>
              ))}
              {type !== 'judge' && (
                <Button size="small" icon={<PlusOutlined />} style={{ marginTop: 4 }}
                  onClick={() => setOptions(prev => [...prev, { k: String.fromCharCode(65 + prev.length), content: '', correct: false }])}>
                  添加选项
                </Button>
              )}
            </>
          )}
        </Form.Item>

        <Form.Item name="analysis" label="解析（可选）">
          <Input.TextArea autoSize={{ minRows: 2, maxRows: 4 }} />
        </Form.Item>
      </Form>
      {err && <Alert type="error" showIcon message={err} />}
    </Modal>
  );
}
