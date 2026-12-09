import { useEffect, useState } from 'react';
import { adminApi } from '../shared/api';
import type { PaperDTO, PaperPartDTO, QuestionDTO, OptionDTO, Page as PageType, BankDTO, QuestionType, Difficulty } from '../shared/types';
import { TYPE_LABEL, DIFF_LABEL } from '../shared/types';
import { fmtScore } from '../shared/format';
import { Field, Modal, Pager, Pill, Empty, confirmDialog, toast } from '../shared/ui';

const TYPES: QuestionType[] = ['radio', 'multiple', 'judge', 'essay'];
const DIFFS: Difficulty[] = ['easy', 'medium', 'hard'];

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

  return <>
    <div className="page-head">
      <div><h1>试卷</h1><p>固定题、随机规则、自建题可自由组合并排序</p></div>
      <div className="actions"><button className="btn" onClick={() => setModal({ kind: 'form' })}>新建试卷</button></div>
    </div>
    <div className="panel">
      <div className="panel-head"><b>试卷列表</b></div>
      <table>
        <thead><tr><th>试卷名称</th><th>类型</th><th>组成</th><th>总分</th><th>校验</th><th>操作</th></tr></thead>
        <tbody>
          {(data?.items || []).map(p => {
            const n: Record<string, number> = { fixed: 0, random: 0, adhoc: 0 };
            p.parts?.forEach(pt => { n[pt.kind] = (n[pt.kind] || 0) + 1; });
            const label = n.random ? (n.fixed + n.adhoc ? '混合卷' : '随机卷') : '固定卷';
            return <tr key={p.id}>
              <td><b>{p.name}</b></td>
              <td><Pill tone={label === '混合卷' ? 'warn' : 'gray'}>{label}</Pill></td>
              <td>固定 {n.fixed} · 随机 {n.random} · 自定义 {n.adhoc}</td>
              <td className="mono">{fmtScore(p.total_score ?? partsTotal(p.parts))}</td>
              <td>{p.validation_ok !== false ? <Pill tone="ok">校验通过</Pill> : <Pill tone="bad">{p.validation_issue || '校验未通过'}</Pill>}</td>
              <td><div className="row-actions">
                <button className="link" onClick={() => adminApi.checkPaper(p.id).run().then(r => setModal({ kind: 'check', paper: p, check: r })).catch((e: any) => toast(e.message))}>校验</button>
                <button className="link" onClick={() => adminApi.previewPaper(p.id).run().then((qs: any) => setModal({ kind: 'preview', paper: p, check: qs })).catch((e: any) => toast(e.message))}>预览</button>
                <button className="link" onClick={() => act(adminApi.copyPaper(p.id).run(), '已复制为新试卷，可编辑副本')}>复制</button>
                <button className="link" onClick={() => {
                  if (p.referenced) { toast('试卷已被非草稿考试引用，禁止编辑；请使用「复制」生成新试卷'); return; }
                  setModal({ kind: 'form', paper: p });
                }}>编辑</button>
                <button className="link danger" onClick={() => confirmDialog('删除试卷', `确认删除「${p.name}」？`, () => act(adminApi.deletePaper(p.id).run(), '试卷已删除'))}>删除</button>
              </div></td>
            </tr>;
          })}
          {!data?.items?.length && <tr><td colSpan={6}><Empty>还没有试卷</Empty></td></tr>}
        </tbody>
      </table>
      <Pager total={data?.total ?? 0} page={page} size={size} onPage={setPage} onSize={s => { setSize(s); setPage(1); }} />
    </div>

    {modal?.kind === 'form' && <PaperEditor paper={modal.paper} onClose={() => setModal(null)} onSaved={() => { setModal(null); refresh(); }} />}
    {modal?.kind === 'check' && <Modal title={`组卷校验 · ${modal.paper?.name}`} onClose={() => setModal(null)}
      footer={<button className="btn" onClick={() => setModal(null)}>知道了</button>}>
      {(modal.check?.valid ?? modal.check?.ok)
        ? <><p style={{ color: 'var(--ok)', fontWeight: 600 }}>校验通过</p><p className="muted" style={{ fontSize: 13 }}>题型数量与分值均满足，总分 {fmtScore(modal.check.total_score_x100 != null ? modal.check.total_score_x100 / 100 : (modal.check.total ?? 0))} 分。</p></>
        : <><p style={{ color: 'var(--bad)', fontWeight: 600 }}>校验未通过</p><ul style={{ fontSize: 13, color: '#5b6577', lineHeight: 1.9 }}>{(modal.check?.issues || (modal.check?.reason ? [modal.check.reason] : [])).map((x: string, i: number) => <li key={i}>{x}</li>)}</ul></>}
    </Modal>}
    {modal?.kind === 'preview' && <Modal wide title={`试卷预览 · ${modal.paper?.name}`} subtitle="考生视角，不含正确答案与解析" onClose={() => setModal(null)}
      footer={<button className="btn" onClick={() => setModal(null)}>关闭</button>}>
      <div className="pv-wrap">
        {(modal.check || []).map((q: any, i: number) => <div style={{ padding: '12px 0', borderBottom: '1px solid #f0f3f8' }} key={i}>
          <div style={{ fontSize: 12, color: '#8b93a3', marginBottom: 6 }}>第 {q.index} 题 · {TYPE_LABEL[q.type]} · {fmtScore(q.score)} 分</div>
          <div style={{ fontSize: 13.5, lineHeight: 1.6 }}>{q.stem}</div>
          {q.options?.length
            ? <div style={{ marginTop: 8, fontSize: 13, color: '#5b6577', lineHeight: 1.9 }}>{q.options.map((o: any, j: number) => <div key={j}>{o.k}. {o.content}</div>)}</div>
            : <div className="muted" style={{ marginTop: 6, fontSize: 12.5 }}>主观题</div>}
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

  useEffect(() => {
    adminApi.banks({ page: 1, page_size: 100 }).run().then(d => setBanks(d.items)).catch(() => {});
    adminApi.questions({ page: 1, page_size: 200 }).run().then(d => setQuestions(d.items)).catch(() => {});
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
    const req = paper ? adminApi.updatePaper(paper.id, body) : adminApi.createPaper(body);
    req.run().then(() => { toast(paper ? '试卷已更新' : '试卷已创建'); onSaved(); }).catch((e: any) => setErr(e.message || '校验未通过，无法保存'));
  }

  return <Modal wide title={paper ? '编辑试卷' : '新建试卷'}
    subtitle="按考生看到的样式编辑；按住左侧 ≡ 拖动调整题序" onClose={onClose}
    footer={<><button className="btn sec" onClick={onClose}>取消</button><button className="btn" onClick={save}>保存</button></>}>
    <div className="field"><label>试卷名称</label><input value={name} onChange={e => setName(e.target.value)} placeholder="如 安全生产综合卷" /></div>
    <div style={{ display: 'flex', gap: 20, marginTop: 12, fontSize: 13, color: 'var(--ink-2)', flexWrap: 'wrap' }}>
      <label style={{ display: 'flex', gap: 7, alignItems: 'center' }}><input type="checkbox" checked={shuffleQ} onChange={e => setShuffleQ(e.target.checked)} /> 题目乱序（覆盖下方顺序）</label>
      <label style={{ display: 'flex', gap: 7, alignItems: 'center' }}><input type="checkbox" checked={shuffleO} onChange={e => setShuffleO(e.target.checked)} /> 选项乱序</label>
      <span style={{ marginLeft: 'auto' }}>总分 <b>{fmtScore(total)}</b></span>
    </div>
    <div className="pv-list" style={{ marginTop: 14 }}>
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
        return <div className={'pv-item' + (pt.kind === 'random' ? ' random' : '')} key={pt.id || i} {...dragProps}>
          <div className="pv-head">
            <span className="pv-no">{i + 1}</span>
            <Pill tone={pt.kind === 'random' ? 'info' : pt.kind === 'fixed' ? 'gray' : 'warn'}>
              {pt.kind === 'random' ? '随机规则' : pt.kind === 'fixed' ? '固定题' : '自建题'}
            </Pill>
            {pt.kind === 'random'
              ? <span>从题库抽取 {pt.count} 道 · 共 {fmtScore(Number(pt.count || 0) * Number((pt.per_score ?? pt.perScore) || 0))} 分</span>
              : <><span>{q?.type ? TYPE_LABEL[q.type] : '题目'}</span>
                <span className="spacer" />
                <span className="pv-score">分值 <input type="number" min={0} value={score} onChange={e => {
                  const v = Number(e.target.value);
                  if (pt.kind === 'fixed') update(i, { score: v });
                  else update(i, { question: { ...pt.question!, score: v } });
                }} /></span></>}
            <span className="spacer" />
            <span className="drag-handle" title="按住拖动调整顺序">≡</span>
            <button className="link danger" onClick={() => remove(i)}>删除</button>
          </div>
          <div className="pv-body">
            {pt.kind === 'random' ? <div className="pv-rule">
              题库 <select value={String(pt.bank_id || '')} onChange={e => update(i, { bank_id: e.target.value || null })}>
                <option value="">全部题库</option>{banks.map(b => <option key={b.id} value={b.id}>{b.name}</option>)}
              </select>
              题型 <select value={pt.type || 'radio'} onChange={e => update(i, { type: e.target.value as QuestionType })}>
                {TYPES.map(t => <option key={t} value={t}>{TYPE_LABEL[t]}</option>)}
              </select>
              数量 <input className="w70" type="number" min={0} value={pt.count ?? 1} onChange={e => update(i, { count: Number(e.target.value) })} />
              每题 <input className="w80" type="number" min={0} value={pt.per_score ?? pt.perScore ?? 0} onChange={e => update(i, { per_score: Number(e.target.value) })} /> 分
              <span className={pool < (pt.count || 0) ? 'pill bad' : 'muted'}>当前题库可选 {pool} 道</span>
            </div> : <>
              <p className="pv-stem">{q?.stem || <span className="pv-empty">{pt.kind === 'fixed' ? '未选择题目' : '未填写题干，点下方「编辑自建题」'}</span>}</p>
              {q?.options?.length
                ? <div className="pv-opts">{q.options.map((o, j) => <div key={j}><b>{o.k}</b>{o.content}{o.correct && <span className="right"> ✓ 正确</span>}</div>)}</div>
                : q?.type === 'essay' ? <div className="pv-empty">主观题，无选项</div> : null}
              {pt.kind === 'fixed'
                ? <div style={{ marginTop: 8 }}><button className="link" onClick={() => setPicker({ mode: 'swap', index: i })}>换一道题</button></div>
                : <div style={{ marginTop: 8 }}><button className="link" onClick={() => setAdhoc({ index: i })}>编辑自建题</button></div>}
            </>}
          </div>
        </div>;
      })}
      {!parts.length && <Empty>还没有内容，点下方按钮添加</Empty>}
    </div>
    <div className="part-add">
      <button className="btn sm sec" onClick={() => setPicker({ mode: 'add' })}>＋ 固定题</button>
      <button className="btn sm sec" onClick={() => setParts(prev => reindex([...prev, { id: `pt_${Date.now()}`, kind: 'random', sort: prev.length + 1, type: 'radio', bank_id: null, difficulty: '', count: 1, per_score: 20 }]))}>＋ 随机规则</button>
      <button className="btn sm sec" onClick={() => setParts(prev => reindex([...prev, { id: `pt_${Date.now()}`, kind: 'adhoc', sort: prev.length + 1, question: { id: 'a_' + Date.now(), type: 'radio', stem: '', score: 10, difficulty: 'easy', options: [{ k: 'A', content: '', correct: true }, { k: 'B', content: '', correct: false }] } }]))}>＋ 自建题</button>
    </div>
    {err && <div className="err-line show">{err}</div>}

    {picker && <QuestionPicker
      mode={picker.mode} currentId={picker.index != null ? parts[picker.index]?.qid : undefined} questions={questions} banks={banks}
      onClose={() => setPicker(null)} onConfirm={(ids) => {
        if (picker.mode === 'swap' && picker.index != null) {
          const q = getQ(ids[0]);
          update(picker.index, { qid: ids[0], score: q?.score || 10 });
          const extra = ids.slice(1).map(qid => ({ id: `pt_${qid}_${Date.now()}`, kind: 'fixed' as const, qid, score: getQ(qid)?.score || 10, sort: 0 }));
          if (extra.length) setParts(prev => reindex([...prev.slice(0, picker.index! + 1), ...extra, ...prev.slice(picker.index! + 1)]));
          toast(extra.length ? `已替换并追加 ${extra.length} 道` : '已替换题目');
        } else {
          setParts(prev => reindex([...prev, ...ids.map(qid => ({ id: `pt_${qid}_${Date.now()}`, kind: 'fixed' as const, qid, score: getQ(qid)?.score || 10, sort: 0 }))]));
          toast('已添加 ' + ids.length + ' 道固定题');
        }
        setPicker(null);
      }} />}
    {adhoc && parts[adhoc.index] && <AdhocEditor question={parts[adhoc.index].question || { id: 'a_' + Date.now(), type: 'radio', stem: '', score: 10, difficulty: 'easy', options: [] }}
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
  const list = questions.filter(q => {
    if (bankId && String(q.bank_id ?? q.bankId) !== bankId) return false;
    if (type && q.type !== type) return false;
    if (diff && q.difficulty !== diff) return false;
    if (kw && !q.stem.toLowerCase().includes(kw.toLowerCase())) return false;
    return true;
  });
  const toggle = (id: string) => setPicked(prev => {
    const next = new Set(prev); if (next.has(id)) next.delete(id); else next.add(id); return next;
  });
  const pickedIds = Array.from(picked).map(id => questions.find(q => String(q.id) === id)?.id).filter(Boolean) as (string | number)[];
  return <Modal wide title={mode === 'swap' ? '替换题目' : '批量添加固定题'}
    subtitle="可按题库/题型/难度筛选，勾选进入暂存区，切换筛选不会丢失" onClose={onClose}
    footer={<><button className="btn sec" onClick={onClose}>取消</button>
      <button className="btn" disabled={!picked.size} onClick={() => onConfirm(pickedIds)}>{mode === 'swap' ? `确认替换（${picked.size} 道）` : `确认添加（${picked.size} 道）`}</button></>}>
    <div className="picker-toolbar">
      <input placeholder="搜索题干关键词" value={kw} onChange={e => setKw(e.target.value)} />
      <select value={bankId} onChange={e => setBankId(e.target.value)}><option value="">全部题库</option>{banks.map(b => <option key={b.id} value={b.id}>{b.name}</option>)}</select>
      <select value={type} onChange={e => setType(e.target.value as QuestionType | '')}><option value="">全部题型</option>{TYPES.map(t => <option key={t} value={t}>{TYPE_LABEL[t]}</option>)}</select>
      <select value={diff} onChange={e => setDiff(e.target.value as Difficulty | '')}><option value="">全部难度</option>{DIFFS.map(d => <option key={d} value={d}>{DIFF_LABEL[d]}</option>)}</select>
    </div>
    <div className="pick-stage">
      {picked.size ? <>
        <span>已选 {picked.size} 道：</span>
        {Array.from(picked).map(id => {
          const q = questions.find(x => String(x.id) === id);
          return <span className="pick-chip" key={id}>{(q?.stem || '已删除').slice(0, 14)}{q && q.stem.length > 14 ? '…' : ''}
            <button onClick={() => toggle(id)}>×</button></span>;
        })}
        <button className="link" style={{ marginLeft: 4 }} onClick={() => setPicked(new Set())}>清空</button>
      </> : '尚未选择题目，可跨筛选条件继续勾选'}
    </div>
    <div className="pick-table">
      <table><thead><tr><th style={{ width: 36 }}></th><th>题库</th><th>题型</th><th>题干</th><th>分值</th><th></th></tr></thead>
        <tbody>{list.map(q => <tr key={q.id} className={'pick-row' + (picked.has(String(q.id)) ? ' sel' : '')} onClick={() => toggle(String(q.id))}>
          <td><input type="checkbox" checked={picked.has(String(q.id))} onChange={() => toggle(String(q.id))} onClick={e => e.stopPropagation()} /></td>
          <td>{banks.find(b => String(b.id) === String(q.bank_id ?? q.bankId))?.name || '未分类'}</td>
          <td>{TYPE_LABEL[q.type]}</td><td>{q.stem}</td><td className="mono">{fmtScore(q.score)}</td>
          <td>{String(currentId || '') === String(q.id) && <Pill tone="info">当前</Pill>}</td>
        </tr>)}
        {!list.length && <tr><td colSpan={6}><Empty>没有符合条件的题目</Empty></td></tr>}
        </tbody>
      </table>
    </div>
  </Modal>;
}

function AdhocEditor({ question, onClose, onSave }: { question: QuestionDTO; onClose: () => void; onSave: (q: QuestionDTO) => void }) {
  const [type, setType] = useState<QuestionType>(question.type || 'radio');
  const [score, setScore] = useState(question.score || 10);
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
    footer={<><button className="btn sec" onClick={onClose}>取消</button>
      <button className="btn" onClick={() => {
        if (!stem.trim()) { setErr('题干不能为空'); return; }
        if (!(score > 0)) { setErr('分值必须大于 0'); return; }
        if (type !== 'essay') {
          if (options.some(o => !o.content.trim())) { setErr('选项内容不能为空'); return; }
          if (!options.some(o => o.correct)) { setErr('请设置正确答案'); return; }
        }
        onSave({ ...question, type, score, stem, options: type === 'essay' ? [] : options });
      }}>确定</button></>}>
    <div className="form-grid">
      <Field label="题型"><select value={type} onChange={e => changeType(e.target.value as QuestionType)}>{TYPES.map(t => <option key={t} value={t}>{TYPE_LABEL[t]}</option>)}</select></Field>
      <Field label="分值"><input type="number" min={1} value={score} onChange={e => setScore(Number(e.target.value))} /></Field>
      <Field label="题干" full><textarea value={stem} onChange={e => setStem(e.target.value)} /></Field>
    </div>
    <div style={{ marginTop: 14 }}>
      {type === 'essay' ? <div className="muted" style={{ fontSize: 12.5 }}>主观题不设选项</div> : <>
        <div className="opt-editor">{options.map((o, i) => <div className="opt-row" key={i}>
          <span className="k">{o.k}</span>
          <input type="text" value={o.content} placeholder="选项内容" onChange={e => setOptions(prev => prev.map((x, j) => j === i ? { ...x, content: e.target.value } : x))} />
          <input type={type === 'multiple' ? 'checkbox' : 'radio'} name="ahCorrect" checked={o.correct} onChange={() => setOptions(prev => prev.map((x, j) => ({ ...x, correct: type === 'multiple' ? (j === i ? !x.correct : x.correct) : j === i })))} />
          {type !== 'judge' && <button className="btn sm sec" onClick={() => setOptions(prev => prev.filter((_, j) => j !== i).map((x, j) => ({ ...x, k: String.fromCharCode(65 + j) })))}>删</button>}
        </div>)}</div>
        {type !== 'judge' && <button className="btn sm sec" style={{ marginTop: 8 }} onClick={() => setOptions(prev => [...prev, { k: String.fromCharCode(65 + prev.length), content: '', correct: false }])}>+ 添加选项</button>}
      </>}
    </div>
    {err && <div className="err-line show">{err}</div>}
  </Modal>;
}
