import { useEffect, useRef, useState } from 'react';
import { adminApi, downloadBlob, downloadCsv } from '../shared/api';
import type { BankDTO, QuestionDTO, Page as PageType, OptionDTO, QuestionType, Difficulty } from '../shared/types';
import { TYPE_LABEL, DIFF_LABEL } from '../shared/types';
import { fmtScore } from '../shared/format';
import { Field, Modal, Pager, Pill, Empty, confirmDialog, toast } from '../shared/ui';

const TYPES: QuestionType[] = ['radio', 'multiple', 'judge', 'essay'];
const DIFFS: Difficulty[] = ['easy', 'medium', 'hard'];

export function BankPage() {
  const [banks, setBanks] = useState<PageType<BankDTO>>({ items: [], total: 0, page: 1, page_size: 8 });
  const [bankId, setBankId] = useState<string>('');
  const [bPage, setBPage] = useState(1);
  const [qPage, setQPage] = useState(1);
  const [qSize, setQSize] = useState(10);
  const [kw, setKw] = useState('');
  const [type, setType] = useState<QuestionType | ''>('');
  const [questions, setQuestions] = useState<PageType<QuestionDTO>>({ items: [], total: 0, page: 1, page_size: 10 });
  const [modal, setModal] = useState<{ kind: 'bank' | 'question'; id?: string } | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const importRef = useRef<HTMLInputElement>(null);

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

  return (
    <>
      <div className="page-head">
        <div><h1>题库</h1><p>共 {banks.total} 个题库 · {questions.total} 道当前题目</p></div>
      </div>
      <div className="bank-layout">
        <div className="bank-side">
          <div className="bank-side-head">
            <span>题库（{banks.total}）</span>
            <div className="bank-ops">
              <button className="icon-btn primary" title="新建题库" onClick={() => setModal({ kind: 'bank' })}>
                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><path d="M8 3v10M3 8h10" /></svg>
              </button>
              <button className="icon-btn" title="重命名题库" disabled={!currentBank} onClick={() => setModal({ kind: 'bank', id: String(bankId) })}>
                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round"><path d="M10.5 2.5l3 3L6 13H3v-3l7.5-7.5z" /></svg>
              </button>
              <button className="icon-btn danger" title="删除题库" disabled={!currentBank} onClick={() => {
                if (!currentBank) return;
                if ((currentBank.question_count ?? 0) > 0) { toast(`题库下还有 ${currentBank.question_count} 道题，不能删除`); return; }
                confirmDialog('删除题库', `确认删除空题库「${currentBank.name}」？`, () => act(adminApi.deleteBank(currentBank.id).run(), '题库已删除'));
              }}>
                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round"><path d="M2.8 4.5h10.4M6.3 4.5V3.2c0-.5.4-.9.9-.9h1.6c.5 0 .9.4.9.9v1.3M4.3 4.5l.7 8.3c.05.6.55 1.1 1.15 1.1h3.7c.6 0 1.1-.5 1.15-1.1l.7-8.3" /></svg>
              </button>
            </div>
          </div>
          <div className="bank-list">
            {banks.items.map(b => (
              <button key={b.id} className={'bank-item' + (String(b.id) === bankId ? ' active' : '')}
                onClick={() => { setBankId(String(b.id)); setQPage(1); }}>
                <span className="bname">{b.name}</span><span className="cnt">{b.question_count ?? 0}</span>
              </button>
            ))}
            {!banks.items.length && <Empty>还没有题库</Empty>}
          </div>
          <div className="bank-pager">
            <button disabled={bPage <= 1} onClick={() => setBPage(bPage - 1)}>‹</button>
            <span>{bPage} / {Math.max(1, Math.ceil(banks.total / 8))} 页 · 共 {banks.total}</span>
            <button disabled={bPage >= Math.ceil(banks.total / 8)} onClick={() => setBPage(bPage + 1)}>›</button>
          </div>
        </div>
        <div className="panel" style={{ margin: 0 }}>
          <div className="panel-head">
            <div><b>{currentBank?.name || '请选择题库'}</b> <span className="muted" style={{ fontSize: 12.5 }}>{currentBank?.description || currentBank?.desc || ''}</span></div>
            <div className="actions">
              <input ref={importRef} type="file" accept=".xlsx" style={{ display: 'none' }}
                onChange={e => { const f = e.target.files?.[0]; if (f) importQuestions(f); e.target.value = ''; }} />
              <button className="btn sm sec" disabled={!bankId} onClick={() => importRef.current?.click()}>导入 Excel</button>
              <button className="btn sm sec" onClick={downloadTemplate}>下载模板</button>
              <button className="btn sm sec" onClick={exportCsv}>导出题库</button>
              <button className="btn sm" onClick={() => setModal({ kind: 'question' })}>新增题目</button>
            </div>
          </div>
          <div className="toolbar">
            <input placeholder="搜索本库题干" value={kw} onChange={e => { setKw(e.target.value); setQPage(1); }} style={{ width: 220 }} />
            <select value={type} onChange={e => { setType(e.target.value as QuestionType | ''); setQPage(1); }}>
              <option value="">全部题型</option>
              {TYPES.map(t => <option key={t} value={t}>{TYPE_LABEL[t]}</option>)}
            </select>
            <span className="muted" style={{ fontSize: 12.5 }}>筛选后 {questions.total} 道</span>
          </div>
          <table>
            <thead><tr><th>ID</th><th>题型</th><th>题干</th><th>分值</th><th>难度</th><th>操作</th></tr></thead>
            <tbody>
              {questions.items.map(q => <tr key={q.id}>
                <td className="mono">{q.id}</td>
                <td><Pill tone="info">{TYPE_LABEL[q.type]}</Pill></td>
                <td>{q.stem}</td>
                <td className="mono">{fmtScore(q.score)}</td>
                <td>{DIFF_LABEL[q.difficulty] || q.difficulty}</td>
                <td><div className="row-actions">
                  <button className="link" onClick={() => setModal({ kind: 'question', id: String(q.id) })}>编辑</button>
                  <button className="link danger" onClick={() => confirmDialog('删除题目', '删除后已组卷的试卷会提示题目缺失，确认删除？', () => act(adminApi.deleteQuestion(q.id).run(), '题目已删除'))}>删除</button>
                </div></td>
              </tr>)}
              {!questions.items.length && <tr><td colSpan={6}><Empty>该题库还没有题目</Empty></td></tr>}
            </tbody>
          </table>
          <Pager total={questions.total} page={qPage} size={qSize}
            onPage={setQPage} onSize={s => { setQSize(s); setQPage(1); }} />
        </div>
      </div>

      {modal?.kind === 'bank' && <BankForm id={modal.id} onClose={() => setModal(null)} onSaved={() => { setModal(null); refresh(); }} />}
      {modal?.kind === 'question' && <QuestionForm id={modal.id} bankId={String(bankId)} onClose={() => setModal(null)} onSaved={() => { setModal(null); refresh(); }} />}
    </>
  );
}

function BankForm({ id, onClose, onSaved }: { id?: string; onClose: () => void; onSaved: () => void }) {
  const [name, setName] = useState('');
  const [desc, setDesc] = useState('');
  const [err, setErr] = useState('');
  useEffect(() => {
    if (!id) return;
    adminApi.banks({ page: 1, page_size: 100 }).run().then(d => {
      const b = d.items.find(x => String(x.id) === id);
      if (b) { setName(b.name); setDesc(b.description || b.desc || ''); }
    }).catch(() => {});
  }, [id]);
  return <Modal title={id ? '重命名题库' : '新建题库'} onClose={onClose}
    footer={<><button className="btn sec" onClick={onClose}>取消</button>
      <button className="btn" onClick={() => {
        if (!name.trim()) { setErr('题库名称必填'); return; }
        const req = id ? adminApi.updateBank(id, { name, desc, description: desc }) : adminApi.createBank({ name, desc, description: desc });
        req.run().then(() => { toast(id ? '题库已更新' : '题库已创建'); onSaved(); }).catch((e: any) => setErr(e.message || '保存失败'));
      }}>保存</button></>}>
    <div className="form-grid">
      <Field label="题库名称" full><input value={name} onChange={e => setName(e.target.value)} /></Field>
      <Field label="题库说明" full><input value={desc} onChange={e => setDesc(e.target.value)} placeholder="可留空" /></Field>
    </div>
    {err && <div className="err-line show">{err}</div>}
  </Modal>;
}

function QuestionForm({ id, bankId, onClose, onSaved }: { id?: string; bankId: string; onClose: () => void; onSaved: () => void }) {
  const [type, setType] = useState<QuestionType>('radio');
  const [score, setScore] = useState(20);
  const [difficulty, setDifficulty] = useState<Difficulty>('easy');
  const [bank, setBank] = useState(bankId);
  const [stem, setStem] = useState('');
  const [analysis, setAnalysis] = useState('');
  const [options, setOptions] = useState<OptionDTO[]>([
    { k: 'A', content: '', correct: true }, { k: 'B', content: '', correct: false },
    { k: 'C', content: '', correct: false }, { k: 'D', content: '', correct: false },
  ]);
  const [banks, setBanks] = useState<BankDTO[]>([]);
  const [err, setErr] = useState('');
  useEffect(() => {
    adminApi.banks({ page: 1, page_size: 100 }).run().then(d => setBanks(d.items)).catch(() => {});
    if (!id) return;
    adminApi.questions({ bank_id: bankId, page: 1, page_size: 100 }).run().then(d => {
      const q = d.items.find(x => String(x.id) === id);
      if (q) {
        setType(q.type); setScore(q.score); setDifficulty(q.difficulty); setBank(String(q.bank_id ?? q.bankId ?? bankId));
        setStem(q.stem); setAnalysis(q.analysis || '');
        if (q.options?.length) setOptions(q.options.map(o => ({ ...o })));
      }
    }).catch(() => {});
  }, [id, bankId]);

  function changeType(t: QuestionType) {
    setType(t);
    if (t === 'judge') setOptions([
      { k: 'T', content: '正确', correct: true }, { k: 'F', content: '错误', correct: false },
    ]);
    else if (t === 'essay') setOptions([]);
    else if (!options.length) setOptions([{ k: 'A', content: '', correct: true }, { k: 'B', content: '', correct: false }]);
  }
  function setCorrect(i: number) {
    setOptions(prev => prev.map((o, j) => ({ ...o, correct: type === 'multiple' ? (j === i ? !o.correct : o.correct) : j === i })));
  }
  function save() {
    if (!stem.trim()) { setErr('题干不能为空'); return; }
    if (!(Number(score) > 0)) { setErr('分值必须大于 0'); return; }
    if (type !== 'essay') {
      if (options.some(o => !o.content.trim())) { setErr('选项内容不能为空'); return; }
      if (!options.some(o => o.correct)) { setErr('请设置正确答案'); return; }
      if (type !== 'multiple' && options.filter(o => o.correct).length > 1) { setErr('单选题只能有一个正确答案'); return; }
    }
    const body = { type, stem, score: Number(score), bank_id: bank, difficulty, analysis, options: type === 'essay' ? [] : options };
    const req = id ? adminApi.updateQuestion(id, body) : adminApi.createQuestion(body);
    req.run().then(() => { toast(id ? '题目已更新' : '题目已新增'); onSaved(); }).catch((e: any) => setErr(e.message || '保存失败'));
  }
  return <Modal wide title={id ? '编辑题目' : '新增题目'} subtitle="单选题与判断题只有一个正确答案" onClose={onClose}
    footer={<><button className="btn sec" onClick={onClose}>取消</button><button className="btn" onClick={save}>保存</button></>}>
    <div className="form-grid">
      <Field label="题型"><select value={type} onChange={e => changeType(e.target.value as QuestionType)}>{TYPES.map(t => <option key={t} value={t}>{TYPE_LABEL[t]}</option>)}</select></Field>
      <Field label="分值"><input type="number" min={1} value={score} onChange={e => setScore(Number(e.target.value))} /></Field>
      <Field label="难度"><select value={difficulty} onChange={e => setDifficulty(e.target.value as Difficulty)}>{DIFFS.map(d => <option key={d} value={d}>{DIFF_LABEL[d]}</option>)}</select></Field>
      <Field label="归属题库"><select value={bank} onChange={e => setBank(e.target.value)}>{banks.map(b => <option key={b.id} value={b.id}>{b.name}</option>)}</select></Field>
      <Field label="题干" full><textarea style={{ minHeight: 70 }} value={stem} onChange={e => setStem(e.target.value)} /></Field>
    </div>
    <div style={{ marginTop: 14 }}>
      {type === 'essay' ? <div className="muted" style={{ fontSize: 12.5 }}>主观题不设选项，由阅卷人评分</div> : <>
        <label style={{ display: 'block', fontSize: 12.5, color: 'var(--ink-2)', marginBottom: 8 }}>选项与正确答案</label>
        <div className="opt-editor">
          {options.map((o, i) => <div className="opt-row" key={i}>
            <span className="k">{o.k}</span>
            <input type="text" value={o.content} placeholder="选项内容" onChange={e => setOptions(prev => prev.map((x, j) => j === i ? { ...x, content: e.target.value } : x))} />
            <input type={type === 'multiple' ? 'checkbox' : 'radio'} name="correct" checked={o.correct} onChange={() => setCorrect(i)} />
            {type !== 'judge' && <button className="btn sm sec" onClick={() => setOptions(prev => prev.filter((_, j) => j !== i).map((x, j) => ({ ...x, k: String.fromCharCode(65 + j) })))}>删</button>}
          </div>)}
        </div>
        {type !== 'judge' && <button className="btn sm sec" style={{ marginTop: 10 }} onClick={() => setOptions(prev => [...prev, { k: String.fromCharCode(65 + prev.length), content: '', correct: false }])}>+ 添加选项</button>}
      </>}
    </div>
    <Field label="解析（可选）"><textarea style={{ minHeight: 60 }} value={analysis} onChange={e => setAnalysis(e.target.value)} /></Field>
    {err && <div className="err-line show">{err}</div>}
  </Modal>;
}
