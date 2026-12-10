import { useEffect, useState } from 'react';
import {
  Alert, Button, Card, Checkbox, Input, InputNumber, Popconfirm, Radio, Select, Space, Table, Tag,
  Typography, type TableColumnsType,
} from 'antd';
import { DeleteOutlined, PlusOutlined, SearchOutlined } from '@ant-design/icons';
import { adminApi } from '../shared/api';
import type { PaperDTO, PaperPartDTO, QuestionDTO, OptionDTO, Page as PageType, BankDTO, QuestionType, Difficulty } from '../shared/types';
import { TYPE_LABEL, DIFF_LABEL } from '../shared/types';
import { fmtScore } from '../shared/format';
import { Modal, Pager, Pill, Empty, toast } from '../shared/ui';

const TYPES: QuestionType[] = ['radio', 'multiple', 'judge', 'essay'];
const DIFFS: Difficulty[] = ['easy', 'medium', 'hard'];

const { Text, Title } = Typography;
const MONO = { fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace' } as const;
const LABEL = { fontSize: 12.5, color: '#5b6577', marginBottom: 6 } as const;

export function PaperPage() {
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(10);
  const [data, setData] = useState<PageType<PaperDTO> | null>(null);
  const [modal, setModal] = useState<{ kind: 'form' | 'check' | 'preview'; paper?: PaperDTO; check?: any } | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const refresh = () => setReloadKey(k => k + 1);
  useEffect(() => {
    adminApi.papers({ page, page_size: size }).run().then(setData).catch((e: any) => toast(e.message || '加载试卷失败'));
  }, [page, size, reloadKey]);

  const act = (p: Promise<any>, msg: string) => p.then((d: any) => { toast(msg); refresh(); return d; }).catch((e: any) => toast(e.message || '操作失败'));

  const columns: TableColumnsType<PaperDTO> = [
    {
      title: '试卷名称', dataIndex: 'name', render: (name: string, p) => (
        <Space size={6} wrap>
          <Text strong>{name}</Text>
          {p.referenced && <Tag color="warning">已引用·锁定</Tag>}
        </Space>
      ),
    },
    {
      title: '类型', width: 90, render: (_: unknown, p: PaperDTO) => {
        const n: Record<string, number> = { fixed: 0, random: 0, adhoc: 0 };
        p.parts?.forEach(pt => { n[pt.kind] = (n[pt.kind] || 0) + 1; });
        const label = n.random ? (n.fixed + n.adhoc ? '混合卷' : '随机卷') : '固定卷';
        return <Pill tone={label === '混合卷' ? 'warn' : 'gray'}>{label}</Pill>;
      },
    },
    {
      title: '组成', width: 210, render: (_: unknown, p: PaperDTO) => {
        const n: Record<string, number> = { fixed: 0, random: 0, adhoc: 0 };
        p.parts?.forEach(pt => { n[pt.kind] = (n[pt.kind] || 0) + 1; });
        return <Text type="secondary">固定 {n.fixed} · 随机 {n.random} · 自定义 {n.adhoc}</Text>;
      },
    },
    { title: '总分', width: 80, render: (_: unknown, p: PaperDTO) => <span style={MONO}>{fmtScore(p.total_score ?? partsTotal(p.parts))}</span> },
    {
      title: '校验', width: 120, render: (_: unknown, p: PaperDTO) => (
        p.validation_ok !== false
          ? <Pill tone="ok">校验通过</Pill>
          : <Pill tone="bad">{p.validation_issue || '校验未通过'}</Pill>
      ),
    },
    {
      title: '操作', width: 250, render: (_: unknown, p: PaperDTO) => (
        <Space size={0} wrap>
          <Button type="link" size="small"
            onClick={() => adminApi.checkPaper(p.id).run().then(r => setModal({ kind: 'check', paper: p, check: r })).catch((e: any) => toast(e.message))}>
            校验
          </Button>
          <Button type="link" size="small"
            onClick={() => adminApi.previewPaper(p.id).run().then((qs: any) => setModal({ kind: 'preview', paper: p, check: qs })).catch((e: any) => toast(e.message))}>
            预览
          </Button>
          <Button type="link" size="small" onClick={() => act(adminApi.copyPaper(p.id).run(), '已复制为新试卷，可编辑副本')}>复制</Button>
          <Button type="link" size="small" onClick={() => {
            if (p.referenced) { toast('试卷已被非草稿考试引用，禁止编辑；请使用「复制」生成新试卷'); return; }
            setModal({ kind: 'form', paper: p });
          }}>编辑</Button>
          <Popconfirm
            title="删除试卷"
            description={`确认删除「${p.name}」？`}
            okText="删除" okButtonProps={{ danger: true }} cancelText="取消"
            onConfirm={() => act(adminApi.deletePaper(p.id).run(), '试卷已删除')}
          >
            <Button type="link" size="small" danger>删除</Button>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  return <>
    <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 16, flexWrap: 'wrap', marginBottom: 16 }}>
      <div>
        <Title level={4} style={{ margin: 0 }}>试卷</Title>
        <Text type="secondary">固定题、随机规则、自建题可自由组合并排序</Text>
      </div>
      <Button type="primary" icon={<PlusOutlined />} onClick={() => setModal({ kind: 'form' })}>新建试卷</Button>
    </div>
    <Card size="small" title="试卷列表">
      <Table<PaperDTO>
        size="small"
        rowKey={p => String(p.id)}
        dataSource={data?.items || []}
        columns={columns}
        pagination={false}
        locale={{ emptyText: <Empty>还没有试卷</Empty> }}
      />
      <Pager total={data?.total ?? 0} page={page} size={size} onPage={setPage} onSize={s => { setSize(s); setPage(1); }} />
    </Card>

    {modal?.kind === 'form' && <PaperEditor paper={modal.paper} onClose={() => setModal(null)} onSaved={() => { setModal(null); refresh(); }} />}
    {modal?.kind === 'check' && <Modal title={`组卷校验 · ${modal.paper?.name}`} onClose={() => setModal(null)}
      footer={<Button onClick={() => setModal(null)}>知道了</Button>}>
      {(modal.check?.valid ?? modal.check?.ok)
        ? <Alert type="success" showIcon message="校验通过"
          description={`题型数量与分值均满足，总分 ${fmtScore(modal.check.total_score_x100 != null ? modal.check.total_score_x100 / 100 : (modal.check.total ?? 0))} 分。`} />
        : <Alert type="error" showIcon message="校验未通过"
          description={
            <ul style={{ margin: 0, paddingLeft: 18, lineHeight: 1.9 }}>
              {(modal.check?.issues || (modal.check?.reason ? [modal.check.reason] : [])).map((x: string, i: number) => <li key={i}>{x}</li>)}
            </ul>
          } />}
    </Modal>}
    {modal?.kind === 'preview' && <Modal wide title={`试卷预览 · ${modal.paper?.name}`} subtitle="考生视角，不含正确答案与解析" onClose={() => setModal(null)}
      footer={<Button onClick={() => setModal(null)}>关闭</Button>}>
      <div>
        {(modal.check || []).map((q: any, i: number) => <div style={{ padding: '12px 0', borderBottom: '1px solid #f0f3f8' }} key={i}>
          <Space size={6} wrap style={{ marginBottom: 6 }}>
            <Text type="secondary" style={{ fontSize: 12 }}>第 {q.index} 题</Text>
            <Tag>{TYPE_LABEL[q.type]}</Tag>
            <Text type="secondary" style={{ fontSize: 12 }}>{fmtScore(q.score)} 分</Text>
          </Space>
          <div style={{ fontSize: 13.5, lineHeight: 1.6 }}>{q.stem}</div>
          {q.options?.length
            ? <div style={{ marginTop: 8, fontSize: 13, color: '#5b6577', lineHeight: 1.9 }}>{q.options.map((o: any, j: number) => <div key={j}>{o.k}. {o.content}</div>)}</div>
            : <Text type="secondary" style={{ display: 'inline-block', marginTop: 6, fontSize: 12.5 }}>主观题</Text>}
        </div>)}
        {!modal.check?.length && <Empty>试卷没有题目</Empty>}
      </div>
    </Modal>}
  </>;
}

function partsTotal(parts?: PaperPartDTO[]): number {
  return (parts || []).reduce((sum, pt) => {
    if (pt.kind === 'fixed') return sum + Number(pt.score || 0);
    if (pt.kind === 'adhoc') return sum + Number(pt.question?.score || 0);
    return sum + Number(pt.count || 0) * Number(pt.per_score ?? pt.perScore ?? 0);
  }, 0);
}

/** 组卷编辑器：三种条目混排，按考生视角呈现题干选项，改分值/换题/拖动排序/删除 */
function PaperEditor({ paper, onClose, onSaved }: { paper?: PaperDTO; onClose: () => void; onSaved: () => void }) {
  const [name, setName] = useState(paper?.name || '');
  const [shuffleQ, setShuffleQ] = useState(!!(paper?.shuffle_questions ?? paper?.shuffleQuestions));
  const [shuffleO, setShuffleO] = useState(!!(paper?.shuffle_options ?? paper?.shuffleOptions));
  const [parts, setParts] = useState<PaperPartDTO[]>(() => (paper?.parts || []).map((p, i) => ({ ...p, sort: i + 1, id: p.id || `pt_${i}_${Date.now()}` })));
  const [banks, setBanks] = useState<BankDTO[]>([]);
  const [questions, setQuestions] = useState<QuestionDTO[]>([]);
  const [picker, setPicker] = useState<{ mode: 'add' | 'swap'; index?: number } | null>(null);
  const [adhoc, setAdhoc] = useState<{ index: number } | null>(null);
  const [err, setErr] = useState('');
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    adminApi.allBanks().run().then(setBanks).catch(() => {});
    adminApi.allQuestions().run().then(setQuestions).catch(() => {});
  }, []);

  const total = partsTotal(parts);
  const getQ = (id?: string | number) => questions.find(q => String(q.id) === String(id || ''));
  const reindex = (ps: PaperPartDTO[]) => ps.map((p, i) => ({ ...p, sort: i + 1 }));
  const update = (i: number, patch: Partial<PaperPartDTO>) => setParts(prev => prev.map((p, j) => j === i ? { ...p, ...patch } : p));
  const remove = (i: number) => setParts(prev => reindex(prev.filter((_, j) => j !== i)));
  const move = (from: number, to: number) => setParts(prev => {
    const copy = prev.slice(); const [x] = copy.splice(from, 1); copy.splice(to, 0, x); return reindex(copy);
  });

  function save() {
    if (!name.trim()) { setErr('试卷名称必填'); return; }
    const body = { name, parts, shuffle_questions: shuffleQ, shuffle_options: shuffleO };
    setSaving(true);
    // 新建接口只接收名称与总分并忽略 parts，因此新建后需再调用一次更新接口写入条目。
    const req: Promise<unknown> = paper
      ? adminApi.updatePaper(paper.id, body).run()
      : adminApi.createPaper(body).run()
        .then((d: any) => adminApi.updatePaper(d.id, body).run());
    req
      .then(() => { toast(paper ? '试卷已更新' : '试卷已创建'); onSaved(); })
      .catch((e: any) => setErr(e.message || '校验未通过，无法保存'))
      .finally(() => setSaving(false));
  }

  return <Modal wide title={paper ? '编辑试卷' : '新建试卷'}
    subtitle="按考生看到的样式编辑；按住 ≡ 拖动调整题序" onClose={onClose}
    footer={<Space><Button onClick={onClose}>取消</Button><Button type="primary" loading={saving} onClick={save}>保存</Button></Space>}>
    <div style={{ marginBottom: 12 }}>
      <div style={LABEL}>试卷名称</div>
      <Input value={name} onChange={e => setName(e.target.value)} placeholder="如 安全生产综合卷" />
    </div>
    <Space wrap size={20} style={{ marginBottom: 14 }}>
      <Checkbox checked={shuffleQ} onChange={e => setShuffleQ(e.target.checked)}>题目乱序（覆盖下方顺序）</Checkbox>
      <Checkbox checked={shuffleO} onChange={e => setShuffleO(e.target.checked)}>选项乱序</Checkbox>
      <Text>总分 <Text strong>{fmtScore(total)}</Text></Text>
    </Space>

    <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
      {parts.map((pt, i) => {
        const q = pt.kind === 'fixed' ? getQ(pt.qid) : pt.question;
        const score = pt.kind === 'fixed' ? Number(pt.score || 0) : Number(pt.question?.score || 0);
        const pool = pt.kind === 'random' ? questions.filter(qq => {
          if (pt.bank_id && String(qq.bank_id ?? qq.bankId) !== String(pt.bank_id)) return false;
          return qq.type === pt.type && (!pt.difficulty || qq.difficulty === pt.difficulty);
        }).length : 0;
        const dragProps = {
          draggable: true,
          onDragStart: (e: React.DragEvent) => { e.dataTransfer.setData('text/plain', String(i)); },
          onDragOver: (e: React.DragEvent) => e.preventDefault(),
          onDrop: (e: React.DragEvent) => { e.preventDefault(); const from = Number(e.dataTransfer.getData('text/plain')); if (!isNaN(from) && from !== i) move(from, i); },
        };
        return <div
          key={pt.id || i}
          {...dragProps}
          style={{
            border: '1px solid ' + (pt.kind === 'random' ? '#cfe6ff' : '#e8ecf3'),
            background: pt.kind === 'random' ? '#f7fbff' : '#fff',
            borderRadius: 8, padding: '10px 12px',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <span style={{
              width: 22, height: 22, borderRadius: '50%', background: '#eef2f8', color: '#5b6577',
              display: 'inline-flex', alignItems: 'center', justifyContent: 'center', fontSize: 12, flex: 'none',
            }}>{i + 1}</span>
            <Pill tone={pt.kind === 'random' ? 'info' : pt.kind === 'fixed' ? 'gray' : 'warn'}>
              {pt.kind === 'random' ? '随机规则' : pt.kind === 'fixed' ? '固定题' : '自建题'}
            </Pill>
            {pt.kind === 'random'
              ? <Text>从题库抽取 {pt.count} 道 · 共 {fmtScore(Number(pt.count || 0) * Number((pt.per_score ?? pt.perScore) || 0))} 分</Text>
              : <>
                <Text>{q?.type ? TYPE_LABEL[q.type] : '题目'}</Text>
                <span style={{ flex: 1 }} />
                <Text type="secondary" style={{ fontSize: 12.5 }}>分值</Text>
                <InputNumber size="small" min={0} value={score} style={{ width: 80 }} onChange={v => {
                  const n = Number(v ?? 0);
                  if (pt.kind === 'fixed') update(i, { score: n });
                  else update(i, { question: { ...pt.question!, score: n } });
                }} />
              </>}
            {pt.kind === 'random' && <span style={{ flex: 1 }} />}
            <span title="按住拖动调整顺序" style={{ cursor: 'grab', color: '#8b93a3' }}>≡</span>
            <Popconfirm title="删除该条目" okText="删除" okButtonProps={{ danger: true }} cancelText="取消" onConfirm={() => remove(i)}>
              <Button type="link" size="small" danger>删除</Button>
            </Popconfirm>
          </div>

          <div style={{ marginTop: 8 }}>
            {pt.kind === 'random' ? <Space wrap size={8}>
              <Text type="secondary" style={{ fontSize: 12.5 }}>题库</Text>
              <Select
                size="small" style={{ width: 160 }} value={String(pt.bank_id || '')}
                onChange={v => update(i, { bank_id: v || null })}
                options={[{ value: '', label: '全部题库' }, ...banks.map(b => ({ value: String(b.id), label: b.name }))]}
              />
              <Text type="secondary" style={{ fontSize: 12.5 }}>题型</Text>
              <Select
                size="small" style={{ width: 110 }} value={pt.type || 'radio'}
                onChange={v => update(i, { type: v as QuestionType })}
                options={TYPES.map(t => ({ value: t, label: TYPE_LABEL[t] }))}
              />
              <Text type="secondary" style={{ fontSize: 12.5 }}>数量</Text>
              <InputNumber size="small" min={0} value={pt.count ?? 1} style={{ width: 80 }} onChange={v => update(i, { count: Number(v ?? 0) })} />
              <Text type="secondary" style={{ fontSize: 12.5 }}>每题</Text>
              <InputNumber size="small" min={0} value={pt.per_score ?? pt.perScore ?? 0} style={{ width: 80 }} onChange={v => update(i, { per_score: Number(v ?? 0) })} />
              <Text type="secondary" style={{ fontSize: 12.5 }}>分</Text>
              <Tag color={pool < (pt.count || 0) ? 'error' : 'default'}>当前题库可选 {pool} 道</Tag>
            </Space> : <>
              <div style={{ fontSize: 13.5, lineHeight: 1.6 }}>
                {q?.stem || <Text type="secondary">{pt.kind === 'fixed' ? '未选择题目' : '未填写题干，点下方「编辑自建题」'}</Text>}
              </div>
              {q?.options?.length
                ? <div style={{ marginTop: 6, color: '#5b6577', fontSize: 13, lineHeight: 1.9 }}>
                  {q.options.map((o, j) => <div key={j}><b>{o.k}</b>. {o.content}{o.correct && <Text type="success"> ✓ 正确</Text>}</div>)}
                </div>
                : q?.type === 'essay' ? <Text type="secondary" style={{ fontSize: 12.5 }}>主观题，无选项</Text> : null}
              <div style={{ marginTop: 6 }}>
                {pt.kind === 'fixed'
                  ? <Button type="link" size="small" onClick={() => setPicker({ mode: 'swap', index: i })}>换一道题</Button>
                  : <Button type="link" size="small" onClick={() => setAdhoc({ index: i })}>编辑自建题</Button>}
              </div>
            </>}
          </div>
        </div>;
      })}
      {!parts.length && <Empty>还没有内容，点下方按钮添加</Empty>}
    </div>

    <Space wrap style={{ marginTop: 12 }}>
      <Button icon={<PlusOutlined />} onClick={() => setPicker({ mode: 'add' })}>固定题</Button>
      <Button icon={<PlusOutlined />} onClick={() => setParts(prev => reindex([...prev, { id: `pt_${Date.now()}`, kind: 'random', sort: prev.length + 1, type: 'radio', bank_id: null, difficulty: '', count: 1, per_score: 1 }]))}>随机规则</Button>
      <Button icon={<PlusOutlined />} onClick={() => setParts(prev => reindex([...prev, { id: `pt_${Date.now()}`, kind: 'adhoc', sort: prev.length + 1, question: { id: 'a_' + Date.now(), type: 'radio', stem: '', score: 1, difficulty: 'easy', options: [{ k: 'A', content: '', correct: true }, { k: 'B', content: '', correct: false }] } }]))}>自建题</Button>
    </Space>
    {err && <Alert type="error" showIcon message={err} style={{ marginTop: 12 }} />}

    {picker && <QuestionPicker
      mode={picker.mode} currentId={picker.index != null ? parts[picker.index]?.qid : undefined} questions={questions} banks={banks}
      onClose={() => setPicker(null)} onConfirm={(ids) => {
        if (picker.mode === 'swap' && picker.index != null) {
          const q = getQ(ids[0]);
          update(picker.index, { qid: ids[0], score: q?.score || 1 });
          const extra = ids.slice(1).map(qid => ({ id: `pt_${qid}_${Date.now()}`, kind: 'fixed' as const, qid, score: getQ(qid)?.score || 1, sort: 0 }));
          if (extra.length) setParts(prev => reindex([...prev.slice(0, picker.index! + 1), ...extra, ...prev.slice(picker.index! + 1)]));
          toast(extra.length ? `已替换并追加 ${extra.length} 道` : '已替换题目');
        } else {
          setParts(prev => reindex([...prev, ...ids.map(qid => ({ id: `pt_${qid}_${Date.now()}`, kind: 'fixed' as const, qid, score: getQ(qid)?.score || 1, sort: 0 }))]));
          toast('已添加 ' + ids.length + ' 道固定题');
        }
        setPicker(null);
      }} />}
    {adhoc && parts[adhoc.index] && <AdhocEditor question={parts[adhoc.index].question || { id: 'a_' + Date.now(), type: 'radio', stem: '', score: 1, difficulty: 'easy', options: [] }}
      onClose={() => setAdhoc(null)} onSave={(q) => { update(adhoc.index, { question: q }); setAdhoc(null); }} />}
  </Modal>;
}

function QuestionPicker({ mode, currentId, questions, banks, onClose, onConfirm }: {
  mode: 'add' | 'swap'; currentId?: string | number; questions: QuestionDTO[]; banks: BankDTO[];
  onClose: () => void; onConfirm: (ids: (string | number)[]) => void;
}) {
  const [kw, setKw] = useState('');
  const [bankId, setBankId] = useState('');
  const [type, setType] = useState<QuestionType | ''>('');
  const [diff, setDiff] = useState<Difficulty | ''>('');
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [page, setPage] = useState(1);
  const size = 8;
  const list = questions.filter(q => {
    if (bankId && String(q.bank_id ?? q.bankId) !== bankId) return false;
    if (type && q.type !== type) return false;
    if (diff && q.difficulty !== diff) return false;
    if (kw && !q.stem.toLowerCase().includes(kw.toLowerCase())) return false;
    return true;
  });
  const paged = list.slice((page - 1) * size, page * size);
  const toggle = (id: string) => setPicked(prev => {
    const next = new Set(prev); if (next.has(id)) next.delete(id); else next.add(id); return next;
  });
  const pickedIds = Array.from(picked).map(id => questions.find(q => String(q.id) === id)?.id).filter(Boolean) as (string | number)[];

  const columns: TableColumnsType<QuestionDTO> = [
    {
      title: '题库', width: 130, ellipsis: true,
      render: (_: unknown, q: QuestionDTO) => banks.find(b => String(b.id) === String(q.bank_id ?? q.bankId))?.name || '未分类',
    },
    { title: '题型', dataIndex: 'type', width: 80, render: (t: QuestionType) => <Tag>{TYPE_LABEL[t]}</Tag> },
    { title: '题干', dataIndex: 'stem' },
    { title: '分值', dataIndex: 'score', width: 70, render: (s: number) => <span style={MONO}>{fmtScore(s)}</span> },
    { title: '', width: 70, render: (_: unknown, q: QuestionDTO) => String(currentId || '') === String(q.id) ? <Pill tone="info">当前</Pill> : null },
  ];

  return <Modal wide title={mode === 'swap' ? '替换题目' : '批量添加固定题'}
    subtitle="可按题库/题型/难度筛选，勾选进入暂存区，切换筛选不会丢失" onClose={onClose}
    footer={<Space><Button onClick={onClose}>取消</Button>
      <Button type="primary" disabled={!picked.size} onClick={() => onConfirm(pickedIds)}>
        {mode === 'swap' ? `确认替换（${picked.size} 道）` : `确认添加（${picked.size} 道）`}
      </Button></Space>}>
    <Space wrap style={{ marginBottom: 12 }}>
      <Input allowClear prefix={<SearchOutlined />} placeholder="搜索题干关键词" value={kw}
        onChange={e => { setKw(e.target.value); setPage(1); }} style={{ width: 220 }} />
      <Select value={bankId} style={{ width: 150 }} onChange={v => { setBankId(v || ''); setPage(1); }}
        options={[{ value: '', label: '全部题库' }, ...banks.map(b => ({ value: String(b.id), label: b.name }))]} />
      <Select value={type} style={{ width: 120 }} onChange={v => { setType((v || '') as QuestionType | ''); setPage(1); }}
        options={[{ value: '', label: '全部题型' }, ...TYPES.map(t => ({ value: t, label: TYPE_LABEL[t] }))]} />
      <Select value={diff} style={{ width: 120 }} onChange={v => { setDiff((v || '') as Difficulty | ''); setPage(1); }}
        options={[{ value: '', label: '全部难度' }, ...DIFFS.map(d => ({ value: d, label: DIFF_LABEL[d] }))]} />
    </Space>

    <div style={{
      minHeight: 44, padding: '8px 10px', background: '#fafbfd', border: '1px solid #eef1f6',
      borderRadius: 8, marginBottom: 10, display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center',
    }}>
      {picked.size ? <>
        <Text type="secondary" style={{ fontSize: 12.5 }}>已选 {picked.size} 道：</Text>
        {Array.from(picked).map(id => {
          const q = questions.find(x => String(x.id) === id);
          return <Tag key={id} closable onClose={() => toggle(id)}>
            {(q?.stem || '已删除').slice(0, 14)}{q && q.stem.length > 14 ? '…' : ''}
          </Tag>;
        })}
        <Button type="link" size="small" onClick={() => setPicked(new Set())}>清空</Button>
      </> : <Text type="secondary" style={{ fontSize: 12.5 }}>尚未选择题目，可跨筛选条件继续勾选</Text>}
    </div>

    <Table<QuestionDTO>
      size="small"
      rowKey={q => String(q.id)}
      dataSource={paged}
      columns={columns}
      rowSelection={{
        selectedRowKeys: Array.from(picked),
        preserveSelectedRowKeys: true,
        onSelect: (record, selected) => {
          setPicked(prev => {
            const next = new Set(prev);
            if (selected) next.add(String(record.id)); else next.delete(String(record.id));
            return next;
          });
        },
        onSelectAll: (selected, _rows, changeRows) => {
          setPicked(prev => {
            const next = new Set(prev);
            changeRows.forEach(r => { if (selected) next.add(String(r.id)); else next.delete(String(r.id)); });
            return next;
          });
        },
      }}
      onRow={q => ({
        style: { cursor: 'pointer' },
        onClick: e => {
          if ((e.target as HTMLElement).closest('.ant-table-selection-column')) return;
          toggle(String(q.id));
        },
      })}
      pagination={{
        current: page, pageSize: size, total: list.length, showSizeChanger: false,
        showTotal: t => `共 ${t} 道`, onChange: p => setPage(p),
      }}
      locale={{ emptyText: <Empty>没有符合条件的题目</Empty> }}
    />
  </Modal>;
}

function AdhocEditor({ question, onClose, onSave }: { question: QuestionDTO; onClose: () => void; onSave: (q: QuestionDTO) => void }) {
  const [type, setType] = useState<QuestionType>(question.type || 'radio');
  const [score, setScore] = useState(question.score || 1);
  const [stem, setStem] = useState(question.stem || '');
  const [options, setOptions] = useState<OptionDTO[]>((question.options || []).length ? question.options.map(o => ({ ...o })) : [{ k: 'A', content: '', correct: true }, { k: 'B', content: '', correct: false }]);
  const [err, setErr] = useState('');
  function changeType(t: QuestionType) {
    setType(t);
    if (t === 'judge') setOptions([{ k: 'T', content: '正确', correct: true }, { k: 'F', content: '错误', correct: false }]);
    else if (t === 'essay') setOptions([]);
    else if (!options.length) setOptions([{ k: 'A', content: '', correct: true }, { k: 'B', content: '', correct: false }]);
  }
  return <Modal title="自建题（不进入题库）" subtitle="只用于本张试卷" onClose={onClose}
    footer={<Space><Button onClick={onClose}>取消</Button>
      <Button type="primary" onClick={() => {
        if (!stem.trim()) { setErr('题干不能为空'); return; }
        if (!(score > 0)) { setErr('分值必须大于 0'); return; }
        if (type !== 'essay') {
          if (options.some(o => !o.content.trim())) { setErr('选项内容不能为空'); return; }
          if (!options.some(o => o.correct)) { setErr('请设置正确答案'); return; }
        }
        onSave({ ...question, type, score, stem, options: type === 'essay' ? [] : options });
      }}>确定</Button></Space>}>
    <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12, marginBottom: 12 }}>
      <div>
        <div style={LABEL}>题型</div>
        <Select style={{ width: '100%' }} value={type} onChange={v => changeType(v as QuestionType)}
          options={TYPES.map(t => ({ value: t, label: TYPE_LABEL[t] }))} />
      </div>
      <div>
        <div style={LABEL}>分值</div>
        <InputNumber min={1} style={{ width: '100%' }} value={score} onChange={v => setScore(Number(v ?? 0))} />
      </div>
    </div>
    <div style={{ marginBottom: 12 }}>
      <div style={LABEL}>题干</div>
      <Input.TextArea autoSize={{ minRows: 2, maxRows: 5 }} value={stem} onChange={e => setStem(e.target.value)} />
    </div>
    {type === 'essay' ? <Text type="secondary" style={{ fontSize: 12.5 }}>主观题不设选项</Text> : (
      <>
        {options.map((o, i) => (
          <div key={i} style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
            <span style={{ ...MONO, minWidth: 24, textAlign: 'center' }}>{o.k}</span>
            <Input value={o.content} placeholder="选项内容"
              onChange={e => setOptions(prev => prev.map((x, j) => j === i ? { ...x, content: e.target.value } : x))} />
            {type === 'multiple'
              ? <Checkbox checked={o.correct}
                onChange={() => setOptions(prev => prev.map((x, j) => ({ ...x, correct: j === i ? !x.correct : x.correct })))} />
              : <Radio checked={o.correct}
                onChange={() => setOptions(prev => prev.map((x, j) => ({ ...x, correct: j === i })))} />}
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
    {err && <Alert type="error" showIcon message={err} style={{ marginTop: 12 }} />}
  </Modal>;
}
