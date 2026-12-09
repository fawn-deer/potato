import { useEffect, useState } from 'react';
import { adminApi, downloadCsv } from '../shared/api';
import type { ExamDTO, ResultsDTO, ResultDTO, QuestionStatDTO, SheetDTO } from '../shared/types';
import { fmtScore, safeName } from '../shared/format';
import { Card, Empty, Field, Modal, Pager, Pill, toast } from '../shared/ui';

export function ResultPage({ exam, onBack }: { exam: ExamDTO; onBack: () => void }) {
  const [page, setPage] = useState(1), [size, setSize] = useState(10);
  const [kw, setKw] = useState(''), [pass, setPass] = useState('');
  const [data, setData] = useState<ResultsDTO | null>(null);
  const [qstats, setQstats] = useState<QuestionStatDTO[]>([]);
  const [sheetAcc, setSheetAcc] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const refresh = () => setReloadKey(k => k + 1);

  useEffect(() => {
    adminApi.results(exam.id, { kw, pass, page, page_size: size }).run().then(setData).catch((e: any) => toast(e.message || '加载成绩失败'));
  }, [exam.id, kw, pass, page, size, reloadKey]);
  useEffect(() => {
    adminApi.questionStats(exam.id).run().then(setQstats).catch(() => {});
  }, [exam.id, reloadKey]);

  const passLine = exam.pass ?? exam.pass_score_x100 ?? 60;
  const stats = data?.stats;
  function exportCsv() {
    adminApi.results(exam.id, { kw, pass, page: 1, page_size: 1000 }).run().then(d => {
      const rows = d.items.filter(s => s.total_score != null);
      if (!rows.length) { toast('暂无可导出的成绩'); return; }
      const lines = ['姓名,账号,场次,考试名称,客观题,主观题,总分,是否及格,交卷时间'];
      rows.forEach(s => lines.push([
        s.name, s.account, exam.session_name || exam.session, exam.name,
        fmtScore(s.objective_score), fmtScore(s.subjective_score), fmtScore(s.total_score),
        (s.total_score ?? 0) >= passLine ? '及格' : '未及格', s.submit_at,
      ].join(',')));
      downloadCsv(`成绩导出-${safeName(exam.session_name || exam.session || '考试')}.csv`, lines);
      toast('已导出 ' + rows.length + ' 条成绩');
    }).catch((e: any) => toast(e.message || '导出失败'));
  }

  return <>
    <div className="crumb"><button className="link" onClick={onBack}>‹ 返回考试列表</button></div>
    <div className="page-head">
      <div><h1>成绩 · {exam.name}</h1><p>{exam.session_name || exam.session} · 按交卷时间倒序</p></div>
      <div className="actions"><button className="btn sec" onClick={exportCsv}>导出本场成绩(CSV)</button></div>
    </div>
    <div className="cards">
      <Card k="平均分" v={stats ? fmtScore(stats.avg) : '—'} />
      <Card k="最高 / 最低" v={stats && stats.graded ? <>{fmtScore(stats.max)}<small>/ {fmtScore(stats.min)}</small></> : '—'} />
      <Card k="及格人数" v={<>{stats?.passed ?? 0}<small>人</small></>} />
      <Card k="待阅卷" v={<>{stats?.pending ?? 0}<small>份</small></>} />
    </div>
    <div className="panel">
      <div className="toolbar">
        <input placeholder="搜索姓名 / 账号" value={kw} onChange={e => { setKw(e.target.value); setPage(1); }} style={{ width: 200 }} />
        <select value={pass} onChange={e => { setPass(e.target.value); setPage(1); }}>
          <option value="">全部</option><option value="pass">及格</option><option value="fail">未及格</option><option value="pending">待阅卷</option>
        </select>
        <span className="muted" style={{ fontSize: 12.5 }}>筛选后 {data?.total ?? 0} 份</span>
      </div>
      <table>
        <thead><tr><th>姓名</th><th>账号</th><th>客观题</th><th>主观题</th><th>总分</th><th>是否及格</th><th>切屏</th><th>操作</th></tr></thead>
        <tbody>
          {(data?.items || []).map(s => {
            const isPass = s.is_pass ?? (s.total_score == null ? null : s.total_score >= passLine);
            return <tr key={s.account}>
              <td><b>{s.name}</b></td><td className="mono">{s.account}</td>
              <td className="mono">{fmtScore(s.objective_score)}</td>
              <td className="mono">{s.subjective_score == null ? '—' : fmtScore(s.subjective_score)}</td>
              <td className="mono"><b>{s.total_score == null ? '—' : fmtScore(s.total_score)}</b></td>
              <td>{s.score_error ? <Pill tone="bad">判分异常</Pill> : isPass == null ? <Pill tone="warn">待阅卷</Pill> : isPass ? <Pill tone="ok">及格</Pill> : <Pill tone="bad">未及格</Pill>}</td>
              <td>{s.switches ? <Pill tone="warn">{s.switches} 次</Pill> : <Pill tone="gray">—</Pill>}</td>
              <td><div className="row-actions">
                <button className="link" onClick={() => setSheetAcc(s.account)}>详情</button>
                {s.score_error && s.public_id && <button className="link" onClick={() => confirmRescore(s.public_id!, refresh)}>手动重判</button>}
              </div></td>
            </tr>;
          })}
          {!data?.items?.length && <tr><td colSpan={8}><Empty>本场暂无成绩</Empty></td></tr>}
        </tbody>
      </table>
      <Pager total={data?.total ?? 0} page={page} size={size} onPage={setPage} onSize={s => { setSize(s); setPage(1); }} />
    </div>
    <div className="panel">
      <div className="panel-head"><b>题目正确率</b><span className="muted" style={{ fontSize: 12.5 }}>仅统计本场，按作答次数排序，主观题不计正确率</span></div>
      <table>
        <thead><tr><th>题目</th><th>题型</th><th>作答</th><th>正确</th><th>正确率</th></tr></thead>
        <tbody>
          {qstats.map((x, i) => <tr key={i}>
            <td>{x.stem}</td><td>{x.type === 'essay' ? '主观题' : ({ radio: '单选题', multiple: '多选题', judge: '判断题', essay: '主观题' } as any)[x.type]}</td>
            <td className="mono">{x.attempts}</td><td className="mono">{x.type === 'essay' ? '—' : x.correct}</td><td className="mono">{x.rate || '—'}</td>
          </tr>)}
          {!qstats.length && <tr><td colSpan={5}><Empty>暂无作答数据</Empty></td></tr>}
        </tbody>
      </table>
    </div>
    {sheetAcc && <SheetDetailModal exam={exam} account={sheetAcc} onClose={() => setSheetAcc(null)} />}
  </>;
}

function confirmRescore(publicId: string, refresh: () => void) {
  adminApi.rescore(publicId).run().then(() => { toast('已重置判分，等待重新判分'); refresh(); }).catch((e: any) => toast(e.message || '重判失败'));
}

function SheetDetailModal({ exam, account, onClose }: { exam: ExamDTO; account: string; onClose: () => void }) {
  const [sheet, setSheet] = useState<SheetDTO | null>(null);
  useEffect(() => { adminApi.sheet(exam.id, account).run().then(setSheet).catch((e: any) => toast(e.message || '加载答卷失败')); }, [exam.id, account]);
  return <Modal wide title={`答卷详情 · ${sheet?.name || account}`} subtitle={sheet ? `${exam.session_name || exam.session} · ${sheet.submit_at} · ${sheet.submit_type}` : ''} onClose={onClose}
    footer={<button className="btn" onClick={onClose}>关闭</button>}>
    {!sheet ? <Empty>加载中…</Empty> : <>
      {sheet.score_error && <div style={{ background: 'var(--bad-soft)', color: 'var(--bad)', padding: 12, borderRadius: 9, marginBottom: 12, fontSize: 13 }}>
        判分异常：{sheet.score_error}
      </div>}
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
