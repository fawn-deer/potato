import { useEffect, useState } from 'react';
import { Alert, Button, InputNumber, Input, Segmented, Space, Table } from 'antd';
import type { TableColumnsType } from 'antd';
import { adminApi } from '../shared/api';
import type { ExamDTO, GradingDTO, GradingQuestionDTO, SheetDTO } from '../shared/types';
import { fmtScore } from '../shared/format';
import { Card, Empty, Modal, Pager, Pill, toast } from '../shared/ui';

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

  const personColumns: TableColumnsType<any> = [
    { title: '考生', width: 110, render: (_: unknown, s: any) => <b>{s.name}</b> },
    { title: '账号', width: 120, render: (_: unknown, s: any) => <span className="mono">{s.account}</span> },
    { title: '客观题', width: 85, render: (_: unknown, s: any) => <span className="mono">{fmtScore(s.objective_score)}</span> },
    { title: '主观题', width: 85, render: (_: unknown, s: any) => <span className="mono">{s.subjective_score == null ? '—' : fmtScore(s.subjective_score)}</span> },
    { title: '总分', width: 85, render: (_: unknown, s: any) => <b className="mono">{s.total_score == null ? '—' : fmtScore(s.total_score)}</b> },
    {
      title: '状态', width: 100,
      render: (_: unknown, s: any) => {
        const done = s.status === 'graded' && s.total_score != null;
        const pass = done ? s.total_score >= (exam.pass ?? exam.pass_score_x100 ?? 60) : null;
        return pass == null ? <Pill tone="warn">待阅卷</Pill> : pass ? <Pill tone="ok">及格</Pill> : <Pill tone="bad">未及格</Pill>;
      },
    },
    { title: '交卷时间', width: 165, render: (_: unknown, s: any) => <span className="mono">{s.submit_at}</span> },
    {
      title: '异常', width: 110,
      render: (_: unknown, s: any) => s.switches ? <Pill tone="warn">切屏 {s.switches} 次</Pill> : <Pill tone="gray">无异常</Pill>,
    },
    {
      title: '操作', width: 150,
      render: (_: unknown, s: any) => (
        <Space size={0} wrap>
          {!(s.status === 'graded' && s.total_score != null) && (
            <Button type="link" size="small" onClick={() => setGradeAcc(s.account)}>批阅</Button>
          )}
          <Button type="link" size="small" onClick={() => setSheetAcc(s.account)}>查看答卷</Button>
        </Space>
      ),
    },
  ];

  const questionColumns: TableColumnsType<any> = [
    { title: '题目', render: (_: unknown, g: any) => <b>{g.stem}</b> },
    { title: '待阅', width: 90, render: (_: unknown, g: any) => <span className="mono">{g.pending_count} 份</span> },
    { title: '分值', width: 110, render: (_: unknown, g: any) => <span className="mono">满分 {fmtScore(g.full_score)}</span> },
    {
      title: '操作', width: 120,
      render: (_: unknown, g: any) => <Button type="link" size="small" onClick={() => setGradeQ(g)}>批量批阅</Button>,
    },
  ];

  const questionRows: any[] = questionData?.questions || questionData?.items || [];

  return <>
    <div className="crumb"><Button type="link" size="small" style={{ padding: 0 }} onClick={onBack}>‹ 返回考试列表</Button></div>
    <div className="page-head">
      <div><h1>阅卷 · {exam.name}</h1><p>{session} · 题目取自答卷快照，不回查题库</p></div>
      <Segmented
        value={mode}
        onChange={v => setMode(v as 'person' | 'question')}
        options={[{ label: '按人批阅', value: 'person' }, { label: '按题批阅', value: 'question' }]}
      />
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
        <Table<any>
          rowKey={r => String(r.account)}
          size="middle"
          dataSource={personData?.items || []}
          columns={personColumns}
          pagination={false}
          locale={{ emptyText: <Empty>本场还没有人交卷</Empty> }}
        />
        <Pager total={personData?.total ?? 0} page={personPage} size={personSize} onPage={setPersonPage} onSize={s => { setPersonSize(s); setPersonPage(1); }} />
      </> : <>
        <Table<any>
          rowKey={r => String(r.question_id)}
          size="middle"
          dataSource={questionRows}
          columns={questionColumns}
          pagination={false}
          locale={{ emptyText: <Empty>本场主观题已全部批阅</Empty> }}
        />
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
  const [scores, setScores] = useState<Record<string, number | null>>({});
  const [comments, setComments] = useState<Record<string, string>>({});
  const [err, setErr] = useState('');
  useEffect(() => {
    adminApi.sheet(exam.id, account).run().then(s => {
      setSheet(s);
      const init: Record<string, number | null> = {};
      (s.items || []).filter(i => i.type === 'essay' || i.qtype === 'essay').forEach(i => { init[i.item_public_id] = i.subjective_score ?? null; });
      setScores(init);
    }).catch((e: any) => setErr(e.message || '加载答卷失败'));
  }, [exam.id, account]);
  const essays = (sheet?.items || []).filter(i => (i.type || i.qtype) === 'essay');
  function save() {
    const scoresPayload = essays.map(i => ({
      item_public_id: i.item_public_id,
      score: Number(scores[i.item_public_id]),
      comment: comments[i.item_public_id] || '',
    }));
    if (scoresPayload.some(s => isNaN(s.score) || s.score < 0 || s.score > (essays.find(i => i.item_public_id === s.item_public_id)?.score || 0))) {
      setErr('分数需在 0 ~ 题目满分之间'); return;
    }
    adminApi.submitGradingSheet(exam.id, { account, scores: scoresPayload }).run()
      .then(() => { toast('评分已提交，成绩已更新'); onSaved(); }).catch((e: any) => setErr(e.message || '提交失败'));
  }
  return <Modal wide title={`批阅 · ${sheet?.name || account}`} subtitle={`${exam.session_name || exam.session} · 客观题 ${fmtScore(sheet?.objective_score)} 分`} onClose={onClose}
    footer={<Space><Button onClick={onClose}>取消</Button><Button type="primary" onClick={save}>提交评分</Button></Space>}>
    {!sheet ? <Empty>{err || '加载中…'}</Empty> : <>
      {essays.map((i, idx) => <div key={i.item_public_id} style={{ marginBottom: 16 }}>
        <div style={{ fontSize: 12.5, color: '#8b93a3', marginBottom: 6 }}>第 {idx + 1} 题 · {i.stem}（满分 {i.score} 分）</div>
        <div style={{ background: '#fafbfd', border: '1px solid var(--line)', borderRadius: 10, padding: 12, fontSize: 13.5, lineHeight: 1.75, minHeight: 60 }}>
          {String(i.answer || '') || <span className="muted">未作答</span>}
        </div>
        <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start', marginTop: 8 }}>
          <div style={{ width: 160 }}>
            <div style={{ fontSize: 12.5, color: '#5b6577', marginBottom: 4 }}>本题得分</div>
            <InputNumber min={0} max={i.score ?? undefined} value={scores[i.item_public_id] ?? null}
              style={{ width: '100%' }} placeholder={`0~${i.score ?? 0}`}
              onChange={v => setScores(prev => ({ ...prev, [i.item_public_id]: v }))} />
          </div>
          <div style={{ flex: 1 }}>
            <div style={{ fontSize: 12.5, color: '#5b6577', marginBottom: 4 }}>评语（可选）</div>
            <Input.TextArea rows={2} value={comments[i.item_public_id] ?? ''} placeholder="填写阅卷说明"
              onChange={e => setComments(prev => ({ ...prev, [i.item_public_id]: e.target.value }))} />
          </div>
        </div>
      </div>)}
      {!essays.length && <Empty>该答卷没有主观题，可直接出分</Empty>}
      {err && <Alert type="error" showIcon title={err} />}
    </>}
  </Modal>;
}

/** 按题批量打分 */
function GradeQuestionModal({ exam, group, onClose, onSaved }: { exam: ExamDTO; group: GradingQuestionDTO; onClose: () => void; onSaved: () => void }) {
  const [scores, setScores] = useState<Record<string, number | null>>({});
  const [comments, setComments] = useState<Record<string, string>>({});
  const [err, setErr] = useState('');
  function save() {
    const list = Object.entries(scores)
      .filter(([, v]) => v != null && !isNaN(Number(v)))
      .map(([account, v]) => ({ account, score: Number(v), comment: comments[account] || '' }));
    if (list.some(x => isNaN(x.score) || x.score < 0 || x.score > group.full_score)) { setErr(`分数需在 0 ~ ${group.full_score} 之间`); return; }
    if (!list.length) { setErr('请至少填写一份得分'); return; }
    adminApi.submitGradingQuestion(exam.id, { question_id: group.question_id, scores: list }).run()
      .then(() => { toast(`已提交 ${list.length} 份评分`); onSaved(); }).catch((e: any) => setErr(e.message || '提交失败'));
  }
  return <Modal wide title={`按题批阅 · ${exam.session_name || exam.session}`} subtitle={`${group.stem}（满分 ${group.full_score} 分）· 待阅 ${group.pending_count} 份`} onClose={onClose}
    footer={<Space><Button onClick={onClose}>取消</Button><Button type="primary" onClick={save}>批量提交</Button></Space>}>
    {group.items.map(x => <div key={x.account} style={{ marginBottom: 14, paddingBottom: 14, borderBottom: '1px solid #f0f3f8' }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', gap: 12, alignItems: 'center', marginBottom: 8 }}>
        <b style={{ fontSize: 13.5 }}>{x.name} · {x.account}</b>
        <InputNumber min={0} max={group.full_score} placeholder={`0~${group.full_score}`} value={scores[x.account] ?? null}
          style={{ width: 110 }} onChange={v => setScores(prev => ({ ...prev, [x.account]: v }))} />
      </div>
      <div style={{ background: '#fafbfd', border: '1px solid var(--line)', borderRadius: 9, padding: 10, fontSize: 13, lineHeight: 1.7 }}>{x.answer || <span className="muted">未作答</span>}</div>
      <Input.TextArea rows={2} style={{ marginTop: 8 }} value={comments[x.account] ?? ''} placeholder="评语（可选）"
        onChange={e => setComments(prev => ({ ...prev, [x.account]: e.target.value }))} />
    </div>)}
    {err && <Alert type="error" showIcon title={err} />}
  </Modal>;
}

function SheetDetailModal({ exam, account, onClose }: { exam: ExamDTO; account: string; onClose: () => void }) {
  const [sheet, setSheet] = useState<SheetDTO | null>(null);
  useEffect(() => { adminApi.sheet(exam.id, account).run().then(setSheet).catch((e: any) => toast(e.message || '加载答卷失败')); }, [exam.id, account]);
  return <Modal wide title={`答卷详情 · ${sheet?.name || account}`} subtitle={sheet ? `${exam.session_name || exam.session} · ${sheet.submit_at} · ${sheet.submit_type}` : ''} onClose={onClose}
    footer={<Button onClick={onClose}>关闭</Button>}>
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
