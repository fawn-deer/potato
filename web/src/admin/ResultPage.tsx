import { useEffect, useState } from 'react';
import { Alert, Button, Input, Select, Space, Table } from 'antd';
import type { TableColumnsType } from 'antd';
import { DownloadOutlined } from '@ant-design/icons';
import { adminApi, downloadCsv } from '../shared/api';
import type { ExamDTO, ResultsDTO, QuestionStatDTO, SheetDTO, ResultDTO } from '../shared/types';
import { fmtScore, safeName } from '../shared/format';
import { Card, Empty, Modal, Pager, Pill, toast } from '../shared/ui';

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

  const columns: TableColumnsType<ResultDTO> = [
    { title: '姓名', width: 110, render: (_: unknown, s: ResultDTO) => <b>{s.name}</b> },
    { title: '账号', width: 120, render: (_: unknown, s: ResultDTO) => <span className="mono">{s.account}</span> },
    { title: '客观题', width: 85, render: (_: unknown, s: ResultDTO) => <span className="mono">{fmtScore(s.objective_score)}</span> },
    { title: '主观题', width: 85, render: (_: unknown, s: ResultDTO) => <span className="mono">{s.subjective_score == null ? '—' : fmtScore(s.subjective_score)}</span> },
    { title: '总分', width: 85, render: (_: unknown, s: ResultDTO) => <b className="mono">{s.total_score == null ? '—' : fmtScore(s.total_score)}</b> },
    {
      title: '是否及格', width: 100,
      render: (_: unknown, s: ResultDTO) => {
        const isPass = s.is_pass ?? (s.total_score == null ? null : s.total_score >= passLine);
        return s.score_error
          ? <Pill tone="bad">判分异常</Pill>
          : isPass == null ? <Pill tone="warn">待阅卷</Pill> : isPass ? <Pill tone="ok">及格</Pill> : <Pill tone="bad">未及格</Pill>;
      },
    },
    {
      title: '切屏', width: 85,
      render: (_: unknown, s: ResultDTO) => s.switches ? <Pill tone="warn">{s.switches} 次</Pill> : <Pill tone="gray">—</Pill>,
    },
    {
      title: '操作', width: 160,
      render: (_: unknown, s: ResultDTO) => (
        <Space size={0} wrap>
          <Button type="link" size="small" onClick={() => setSheetAcc(s.account)}>详情</Button>
          {s.score_error && s.public_id && (
            <Button type="link" size="small" danger onClick={() => confirmRescore(s.public_id!, refresh)}>手动重判</Button>
          )}
        </Space>
      ),
    },
  ];

  const statColumns: TableColumnsType<QuestionStatDTO> = [
    { title: '题目', render: (_: unknown, x: QuestionStatDTO) => x.stem },
    {
      title: '题型', width: 110,
      render: (_: unknown, x: QuestionStatDTO) => ({ radio: '单选题', multiple: '多选题', judge: '判断题', essay: '主观题' } as Record<string, string>)[x.type] ?? x.type,
    },
    { title: '作答', width: 85, render: (_: unknown, x: QuestionStatDTO) => <span className="mono">{x.attempts}</span> },
    { title: '正确', width: 85, render: (_: unknown, x: QuestionStatDTO) => <span className="mono">{x.type === 'essay' ? '—' : x.correct}</span> },
    { title: '正确率', width: 95, render: (_: unknown, x: QuestionStatDTO) => <span className="mono">{x.rate || '—'}</span> },
  ];

  return <>
    <div className="crumb"><Button type="link" size="small" style={{ padding: 0 }} onClick={onBack}>‹ 返回考试列表</Button></div>
    <div className="page-head">
      <div><h1>成绩 · {exam.name}</h1><p>{exam.session_name || exam.session} · 按交卷时间倒序</p></div>
      <Space>
        <Button icon={<DownloadOutlined />} onClick={exportCsv}>导出本场成绩(CSV)</Button>
      </Space>
    </div>
    <div className="cards">
      <Card k="平均分" v={stats ? fmtScore(stats.avg) : '—'} />
      <Card k="最高 / 最低" v={stats && stats.graded ? <>{fmtScore(stats.max)}<small>/ {fmtScore(stats.min)}</small></> : '—'} />
      <Card k="及格人数" v={<>{stats?.passed ?? 0}<small>人</small></>} />
      <Card k="待阅卷" v={<>{stats?.pending ?? 0}<small>份</small></>} />
    </div>
    <div className="panel">
      <div className="toolbar">
        <Input allowClear placeholder="搜索姓名 / 账号" value={kw} style={{ width: 200 }}
          onChange={e => { setKw(e.target.value); setPage(1); }} />
        <Select
          style={{ width: 130 }}
          value={pass === '' ? 'all' : pass}
          onChange={v => { setPass(v === 'all' ? '' : v); setPage(1); }}
          options={[
            { value: 'all', label: '全部' },
            { value: 'pass', label: '及格' },
            { value: 'fail', label: '未及格' },
            { value: 'pending', label: '待阅卷' },
          ]}
        />
        <span className="muted" style={{ fontSize: 12.5 }}>筛选后 {data?.total ?? 0} 份</span>
      </div>
      <Table<ResultDTO>
        rowKey={r => String(r.account)}
        size="middle"
        dataSource={data?.items || []}
        columns={columns}
        pagination={false}
        locale={{ emptyText: <Empty>本场暂无成绩</Empty> }}
      />
      <Pager total={data?.total ?? 0} page={page} size={size} onPage={setPage} onSize={s => { setSize(s); setPage(1); }} />
    </div>
    <div className="panel">
      <div className="panel-head"><b>题目正确率</b><span className="muted" style={{ fontSize: 12.5 }}>仅统计本场，按作答次数排序，主观题不计正确率</span></div>
      <Table<QuestionStatDTO>
        rowKey={(r: QuestionStatDTO) => `${r.type}-${r.stem}`}
        size="middle"
        dataSource={qstats}
        columns={statColumns}
        pagination={false}
        locale={{ emptyText: <Empty>暂无作答数据</Empty> }}
      />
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
    footer={<Button onClick={onClose}>关闭</Button>}>
    {!sheet ? <Empty>加载中…</Empty> : <>
      {sheet.score_error && <Alert style={{ marginBottom: 12 }} type="error" showIcon title={`判分异常：${sheet.score_error}`} />}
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
