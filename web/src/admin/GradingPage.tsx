import { useEffect, useState } from 'react';
import { adminApi } from '../shared/api';
import type { ExamDTO, GradingDTO, GradingQuestionDTO, SheetDTO } from '../shared/types';
import { fmtScore } from '../shared/format';
import { Card, Empty, Field, Modal, Pager, Pill, toast } from '../shared/ui';

export function GradingPage({ exam, onBack }: { exam: ExamDTO; onBack: () => void }) {
  const [mode, setMode] = useState<'person' | 'question'>('person');
  const [personPage, setPersonPage] = useState(1), [personSize, setPersonSize] = useState(10);
  const [qPage, setQPage] = useState(1), [qSize, setQSize] = useState(10);
  const [personData, setPersonData] = useState<GradingDTO | null>(null);
  const [questionData, setQuestionData] = useState<GradingDTO | null>(null);
  const [gradeAcc, setGradeAcc] = useState<string | null>(null);
  const [gradeQ, setGradeQ] = useState<GradingQuestionDTO | null>(null);
  const [sheetAcc, setSheetAcc] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const refresh = () => setReloadKey(k => k + 1);

  useEffect(() => {
    adminApi.grading(exam.id, { mode: 'person', page: personPage, page_size: personSize }).run().then(setPersonData).catch((e: any) => toast(e.message || '加载阅卷列表失败'));
  }, [exam.id, personPage, personSize, reloadKey]);
  useEffect(() => {
    adminApi.grading(exam.id, { mode: 'question', page: qPage, page_size: qSize }).run().then(setQuestionData).catch((e: any) => toast(e.message || '加载按题列表失败'));
  }, [exam.id, qPage, qSize, reloadKey]);

  const summary = personData?.summary;
  const session = exam.session_name || exam.session;
  return <>
    <div className="crumb"><button className="link" onClick={onBack}>‹ 返回考试列表</button></div>
    <div className="page-head">
      <div><h1>阅卷 · {exam.name}</h1><p>{session} · 题目取自答卷快照，不回查题库</p></div>
      <div className="switcher page-switcher">
        <button className={mode === 'person' ? 'active' : ''} onClick={() => setMode('person')}>按人批阅</button>
        <button className={mode === 'question' ? 'active' : ''} onClick={() => setMode('question')}>按题批阅</button>
      </div>
    </div>
    <div className="cards">
      <Card k="已交卷" v={<>{summary?.total ?? 0}<small>份</small></>} />
      <Card k="待阅卷" v={<><span style={{ color: 'var(--warn)' }}>{summary?.pending ?? 0}</span><small>份</small></>} />
      <Card k="已出分" v={<>{summary?.graded ?? 0}<small>份</small></>} />
      <Card k="平均分" v={summary && summary.graded ? fmtScore((personData?.items || []).filter(s => s.total_score != null).reduce((a, s) => a + (s.total_score || 0), 0) / summary.graded) : '—'} />
    </div>
    <div className="panel">
      <div className="panel-head">
        <b>{mode === 'person' ? '答卷列表' : '按题批阅 · 待阅题目'}</b>
        <span className="muted" style={{ fontSize: 12.5 }}>{mode === 'person' ? '按交卷时间倒序，本场全部答卷' : '仅显示本场尚未评分的主观题'}</span>
      </div>
      {mode === 'person' ? <>
        <table>
          <thead><tr><th>考生</th><th>账号</th><th>客观题</th><th>主观题</th><th>总分</th><th>状态</th><th>交卷时间</th><th>异常</th><th>操作</th></tr></thead>
          <tbody>
            {(personData?.items || []).map(s => {
              const done = s.status === 'graded' && s.total_score != null;
              const pass = done ? s.total_score! >= (exam.pass ?? exam.pass_score_x100 ?? 60) : null;
              return <tr key={s.account}>
                <td><b>{s.name}</b></td><td className="mono">{s.account}</td>
                <td className="mono">{fmtScore(s.objective_score)}</td>
                <td className="mono">{s.subjective_score == null ? '—' : fmtScore(s.subjective_score)}</td>
                <td className="mono"><b>{s.total_score == null ? '—' : fmtScore(s.total_score)}</b></td>
                <td>{pass == null ? <Pill tone="warn">待阅卷</Pill> : pass ? <Pill tone="ok">及格</Pill> : <Pill tone="bad">未及格</Pill>}</td>
                <td className="mono">{s.submit_at}</td>
                <td>{s.switches ? <Pill tone="warn">切屏 {s.switches} 次</Pill> : <Pill tone="gray">无异常</Pill>}</td>
                <td><div className="row-actions">
                  {!done && <button className="link" onClick={() => setGradeAcc(s.account)}>批阅</button>}
                  <button className="link" onClick={() => setSheetAcc(s.account)}>查看答卷</button>
                </div></td>
              </tr>;
            })}
            {!personData?.items?.length && <tr><td colSpan={9}><Empty>本场还没有人交卷</Empty></td></tr>}
          </tbody>
        </table>
        <Pager total={personData?.total ?? 0} page={personPage} size={personSize} onPage={setPersonPage} onSize={s => { setPersonSize(s); setPersonPage(1); }} />
      </> : <>
        <table>
          <thead><tr><th>题目</th><th>待阅</th><th>分值</th><th>操作</th></tr></thead>
          <tbody>
            {(questionData?.questions || questionData?.items || []).map((g: any) => <tr key={g.question_id}>
              <td><b>{g.stem}</b></td><td className="mono">{g.pending_count} 份</td>
              <td className="mono">满分 {fmtScore(g.full_score)}</td>
              <td><button className="link" onClick={() => setGradeQ(g)}>批量批阅</button></td>
            </tr>)}
            {!(questionData?.questions || questionData?.items || []).length && <tr><td colSpan={4}><Empty>本场主观题已全部批阅</Empty></td></tr>}
          </tbody>
        </table>
        <Pager total={questionData?.total ?? 0} page={qPage} size={qSize} onPage={setQPage} onSize={s => { setQSize(s); setQPage(1); }} />
      </>}
    </div>

    {gradeAcc && <GradeSheetModal exam={exam} account={gradeAcc} onClose={() => setGradeAcc(null)} onSaved={() => { setGradeAcc(null); refresh(); }} />}
    {gradeQ && <GradeQuestionModal exam={exam} group={gradeQ} onClose={() => setGradeQ(null)} onSaved={() => { setGradeQ(null); refresh(); }} />}
    {sheetAcc && <SheetDetailModal exam={exam} account={sheetAcc} onClose={() => setSheetAcc(null)} />}
  </>;
}

/** 批阅弹窗：题干/作答/满分/得分，题目来自答卷快照 */
function GradeSheetModal({ exam, account, onClose, onSaved }: { exam: ExamDTO; account: string; onClose: () => void; onSaved: () => void }) {
  const [sheet, setSheet] = useState<SheetDTO | null>(null);
  const [scores, setScores] = useState<Record<string, string>>({});
  const [err, setErr] = useState('');
  useEffect(() => {
    adminApi.sheet(exam.id, account).run().then(s => {
      setSheet(s);
      const init: Record<string, string> = {};
      (s.items || []).filter(i => i.type === 'essay' || i.qtype === 'essay').forEach(i => { init[i.item_public_id] = i.subjective_score != null ? String(i.subjective_score) : ''; });
      setScores(init);
    }).catch((e: any) => setErr(e.message || '加载答卷失败'));
  }, [exam.id, account]);
  const essays = (sheet?.items || []).filter(i => (i.type || i.qtype) === 'essay');
  function save() {
    const scoresPayload = essays.map(i => ({ item_public_id: i.item_public_id, score: Number(scores[i.item_public_id]), comment: '' }));
    if (scoresPayload.some(s => isNaN(s.score) || s.score < 0 || s.score > (essays.find(i => i.item_public_id === s.item_public_id)?.score || 0))) {
      setErr('分数需在 0 ~ 题目满分之间'); return;
    }
    adminApi.submitGradingSheet(exam.id, { account, scores: scoresPayload }).run()
      .then(() => { toast('评分已提交，成绩已更新'); onSaved(); }).catch((e: any) => setErr(e.message || '提交失败'));
  }
  return <Modal wide title={`批阅 · ${sheet?.name || account}`} subtitle={`${exam.session_name || exam.session} · 客观题 ${fmtScore(sheet?.objective_score)} 分`} onClose={onClose}
    footer={<><button className="btn sec" onClick={onClose}>取消</button><button className="btn" onClick={save}>提交评分</button></>}>
    {!sheet ? <Empty>{err || '加载中…'}</Empty> : <>
      {essays.map((i, idx) => <div key={i.item_public_id} style={{ marginBottom: 16 }}>
        <div style={{ fontSize: 12.5, color: '#8b93a3', marginBottom: 6 }}>第 {idx + 1} 题 · {i.stem}（满分 {i.score} 分）</div>
        <div style={{ background: '#fafbfd', border: '1px solid var(--line)', borderRadius: 10, padding: 12, fontSize: 13.5, lineHeight: 1.75, minHeight: 60 }}>
          {String(i.answer || '') || <span className="muted">未作答</span>}
        </div>
        <Field label="本题得分"><input type="number" min={0} max={i.score ?? undefined} value={scores[i.item_public_id] ?? ''} onChange={e => setScores(prev => ({ ...prev, [i.item_public_id]: e.target.value }))} style={{ maxWidth: 200 }} /></Field>
      </div>)}
      {!essays.length && <Empty>该答卷没有主观题，可直接出分</Empty>}
      {err && <div className="err-line show">{err}</div>}
    </>}
  </Modal>;
}

/** 按题批量打分 */
function GradeQuestionModal({ exam, group, onClose, onSaved }: { exam: ExamDTO; group: GradingQuestionDTO; onClose: () => void; onSaved: () => void }) {
  const [scores, setScores] = useState<Record<string, string>>({});
  const [err, setErr] = useState('');
  function save() {
    const list = Object.entries(scores).filter(([, v]) => v !== '').map(([account, v]) => ({ account, score: Number(v), comment: '' }));
    if (list.some(x => isNaN(x.score) || x.score < 0 || x.score > group.full_score)) { setErr(`分数需在 0 ~ ${group.full_score} 之间`); return; }
    if (!list.length) { setErr('请至少填写一份得分'); return; }
    adminApi.submitGradingQuestion(exam.id, { question_id: group.question_id, scores: list }).run()
      .then(() => { toast(`已提交 ${list.length} 份评分`); onSaved(); }).catch((e: any) => setErr(e.message || '提交失败'));
  }
  return <Modal wide title={`按题批阅 · ${exam.session_name || exam.session}`} subtitle={`${group.stem}（满分 ${group.full_score} 分）· 待阅 ${group.pending_count} 份`} onClose={onClose}
    footer={<><button className="btn sec" onClick={onClose}>取消</button><button className="btn" onClick={save}>批量提交</button></>}>
    {group.items.map(x => <div key={x.account} style={{ marginBottom: 14, paddingBottom: 14, borderBottom: '1px solid #f0f3f8' }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', gap: 12, alignItems: 'center', marginBottom: 8 }}>
        <b style={{ fontSize: 13.5 }}>{x.name} · {x.account}</b>
        <input type="number" min={0} max={group.full_score} placeholder={`0~${group.full_score}`} value={scores[x.account] ?? ''}
          onChange={e => setScores(prev => ({ ...prev, [x.account]: e.target.value }))} style={{ width: 100, padding: '7px 9px', border: '1px solid var(--line)', borderRadius: 8 }} />
      </div>
      <div style={{ background: '#fafbfd', border: '1px solid var(--line)', borderRadius: 9, padding: 10, fontSize: 13, lineHeight: 1.7 }}>{x.answer || <span className="muted">未作答</span>}</div>
    </div>)}
    {err && <div className="err-line show">{err}</div>}
  </Modal>;
}

function SheetDetailModal({ exam, account, onClose }: { exam: ExamDTO; account: string; onClose: () => void }) {
  const [sheet, setSheet] = useState<SheetDTO | null>(null);
  useEffect(() => { adminApi.sheet(exam.id, account).run().then(setSheet).catch((e: any) => toast(e.message || '加载答卷失败')); }, [exam.id, account]);
  return <Modal wide title={`答卷详情 · ${sheet?.name || account}`} subtitle={sheet ? `${exam.session_name || exam.session} · ${sheet.submit_at} · ${sheet.submit_type}` : ''} onClose={onClose}
    footer={<button className="btn" onClick={onClose}>关闭</button>}>
    {!sheet ? <Empty>加载中…</Empty> : <>
      {(sheet.items || []).map((q, i) => {
        const ans = Array.isArray(q.answer) ? q.answer.join('、') : String(q.answer || '—');
        return <div key={q.item_public_id || i} style={{ padding: '10px 0', borderBottom: '1px solid #f0f3f8', fontSize: 13.5 }}>
          <div className="muted" style={{ fontSize: 12, marginBottom: 4 }}>第 {i + 1} 题 · {q.type || q.qtype} · {q.score} 分</div>
          <div>{q.stem}</div>
          <div style={{ marginTop: 6, color: '#5b6577' }}>作答：{ans}</div>
        </div>;
      })}
      <div style={{ marginTop: 14, fontSize: 13.5 }}>
        客观题 <b>{fmtScore(sheet.objective_score)}</b> 分 · 主观题 <b>{sheet.subjective_score == null ? '—' : fmtScore(sheet.subjective_score)}</b> 分 · 总分 <b>{sheet.total_score == null ? '—' : fmtScore(sheet.total_score)}</b> 分
      </div>
    </>}
  </Modal>;
}
