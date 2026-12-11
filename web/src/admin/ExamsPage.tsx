import { lazy, Suspense, useEffect, useState } from 'react';
import {
  Alert, Button, Col, DatePicker, Form, Image, Input, InputNumber, Popconfirm, Row,
  Select, Space, Switch, Table, Upload,
} from 'antd';
import type { TableColumnsType, UploadFile } from 'antd';
import { CopyOutlined, DownloadOutlined, PlusOutlined, UploadOutlined } from '@ant-design/icons';
import dayjs from 'dayjs';
import { adminApi, downloadBlob } from '../shared/api';
import type { ExamDTO, PaperDTO, Page as PageType, CandidateDTO, CopyableExamDTO } from '../shared/types';
import { DIFF_LABEL, statusLabel, statusTone, TYPE_LABEL } from '../shared/types';
import { fmtScore, fmtDateTime, fmtTimeRange } from '../shared/format';
import { Card, Empty, Modal, Pager, Pill, toast } from '../shared/ui';

/** 答卷详情弹窗按需加载：复用阅卷页组件，同时避免把阅卷页打进管理端首屏包。 */
const SheetDetailModal = lazy(() => import('./GradingPage').then(m => ({ default: m.SheetDetailModal })));

/** 提交给后端的时间格式：带时区偏移的 RFC3339，保留本地墙上时间。 */
const TIME_FMT = 'YYYY-MM-DDTHH:mm:ssZ';

function parseTime(v?: string) {
  const d = dayjs(v || '');
  return d.isValid() ? d : null;
}

/** 列表行：后端 ExamDto 增加 candidate_count / notice / has_password / multi_score_strategy。 */
type ExamRow = ExamDTO & {
  roster_count?: number;
  has_password?: boolean;
  multi_score_strategy?: string;
};

/** 多选判分策略选项；空字符串表示跟随全局设置。 */
const MULTI_OPTIONS = [
  { value: '', label: '跟随全局设置' },
  { value: 'no_partial', label: '少选、错选均不得分' },
  { value: 'partial', label: '少选得半分，错选不得分' },
];

export function ExamsPage({ page, size, kw, onStateChange, onGrading, onResult }: {
  page: number; size: number; kw: string;
  onStateChange: (v: { page: number; size: number; kw: string }) => void;
  onGrading: (e: ExamDTO) => void; onResult: (e: ExamDTO) => void;
}) {
  const [data, setData] = useState<PageType<ExamDTO> | null>(null);
  const [stats, setStats] = useState<{ people: number; submitted: number; pending: number; pass_rate: number | null } | null>(null);
  const [loading, setLoading] = useState(true);
  const [modal, setModal] = useState<{ kind: 'form' | 'preview' | 'qr' | 'roster'; exam?: ExamRow } | null>(null);
  const [papers, setPapers] = useState<PaperDTO[]>([]);
  const [settings, setSettings] = useState<{ multi: string; allowQuery: boolean; pass: number }>({ multi: 'no_partial', allowQuery: true, pass: 60 });

  const reload = () => {
    setLoading(true);
    Promise.all([
      adminApi.exams({ page, page_size: size, kw }).run(),
      adminApi.examStats().run().catch(() => null),
      adminApi.allPapers().run().catch(() => null),
      adminApi.settings().run().catch(() => null),
    ]).then(([d, s, ps, st]) => {
      setData(d); setStats(s);
      if (ps) setPapers(ps);
      if (st) setSettings({ multi: st.multi_score_strategy ?? 'no_partial', allowQuery: st.allow_query ?? true, pass: (st.default_pass_score_x100 ?? 6000) / 100 });
    }).catch((e: any) => toast(e.message || '加载考试列表失败')).finally(() => setLoading(false));
  };
  useEffect(() => { reload(); }, [page, size, kw]);

  const act = (fn: Promise<any>, msg: string) => fn.then(() => { toast(msg); reload(); }).catch((e: any) => toast(e.message || '操作失败'));

  const columns: TableColumnsType<ExamRow> = [
    {
      title: '考试名称', dataIndex: 'name', width: 220,
      render: (v: string) => <b>{v}</b>,
    },
    { title: '场次', width: 130, render: (_: unknown, e: ExamRow) => sessionOf(e) },
    {
      title: '进入时间', width: 285,
      render: (_: unknown, e: ExamRow) => (
        <span className="mono" style={{ whiteSpace: 'nowrap' }}>
          {fmtTimeRange(e.earliest || e.earliest_enter_at, e.latest || e.latest_enter_at)}
        </span>
      ),
    },
    { title: '时长', width: 90, render: (_: unknown, e: ExamRow) => `${e.duration ?? e.duration_minutes} 分钟` },
    { title: '名单', width: 70, render: (_: unknown, e: ExamRow) => <span className="mono">{e.candidate_count ?? e.roster_count ?? '—'}</span> },
    { title: '已交卷', width: 80, render: (_: unknown, e: ExamRow) => <span className="mono">{e.submitted_count ?? '—'}</span> },
    {
      title: '状态', width: 95,
      render: (_: unknown, e: ExamRow) => <Pill tone={statusTone(e.status)}>{statusLabel(e.status)}</Pill>,
    },
    {
      title: '操作', width: 340, fixed: 'right',
      render: (_: unknown, e: ExamRow) => {
        const st = statusCodeOf(e.status);
        return (
          <Space size={0} wrap>
            <Button type="link" size="small" onClick={() => setModal({ kind: 'preview', exam: e })}>预览</Button>
            <Button type="link" size="small" onClick={() => onGrading(e)}>
              阅卷{(e.pending_count ?? 0) > 0 && <Pill tone="warn">{e.pending_count}</Pill>}
            </Button>
            <Button type="link" size="small" onClick={() => onResult(e)}>成绩</Button>
            {st === 0 && (
              <Button type="link" size="small" onClick={() => act(adminApi.publishExam(e.id).run(), '考试已发布，卷面已冻结')}>发布</Button>
            )}
            {st === 2 && (
              <Popconfirm title="结束考试" okText="结束考试" cancelText="取消" okButtonProps={{ danger: true }}
                description="结束后考生不能再进入本场；未进入的考生记为缺考。确认结束？"
                onConfirm={() => act(adminApi.closeExam(e.id).run(), '考试已结束')}>
                <Button type="link" size="small" danger>结束</Button>
              </Popconfirm>
            )}
            {st === 0 && (
              <Popconfirm title="删除考试" okText="删除" cancelText="取消" okButtonProps={{ danger: true }}
                description={`仅草稿可删除。确认删除「${e.name} · ${sessionOf(e)}」？`}
                onConfirm={() => act(adminApi.deleteExam(e.id).run(), '考试已删除')}>
                <Button type="link" size="small" danger>删除</Button>
              </Popconfirm>
            )}
            <Button type="link" size="small" onClick={() => setModal({ kind: 'qr', exam: e })}>二维码</Button>
            <Button type="link" size="small" onClick={() => setModal({ kind: 'roster', exam: e })}>名单</Button>
            <Button type="link" size="small" onClick={() => setModal({ kind: 'form', exam: e })}>编辑</Button>
          </Space>
        );
      },
    },
  ];

  return (
    <>
      <div className="page-head">
        <div><h1>考试管理</h1><p>共 {data?.total ?? 0} 场考试 · 名单按场次独立管理</p></div>
        <div className="actions">
          <Input allowClear placeholder="搜索考试名称 / 场次" value={kw} style={{ width: 240 }}
            onChange={e => onStateChange({ page: 1, size, kw: e.target.value })} />
          <Button type="primary" icon={<PlusOutlined />} onClick={() => setModal({ kind: 'form' })}>新建考试</Button>
        </div>
      </div>
      <div className="cards">
        <Card k="参试人数" v={<>{stats?.people ?? 0}<small>人</small></>} />
        <Card k="已交卷" v={<>{stats?.submitted ?? 0}<small>份</small></>} />
        <Card k="待阅卷" v={<><span style={{ color: 'var(--warn)' }}>{stats?.pending ?? 0}</span><small>份</small></>} />
        <Card k="及格率" v={stats?.pass_rate == null ? '—' : <>{fmtScore(stats.pass_rate)}<small>%</small></>} />
      </div>
      <div className="muted" style={{ fontSize: 12.5, marginTop: -10, marginBottom: 14 }}>
        统计范围：全部考试（不受下方筛选与搜索影响）
      </div>
      <div className="panel">
        <div className="panel-head"><b>考试列表</b><span className="muted" style={{ fontSize: 12.5 }}>按开始时间倒序</span></div>
        <Table<ExamRow>
          rowKey={r => String(r.id)}
          size="middle"
          loading={loading && !data}
          dataSource={data?.items || []}
          columns={columns}
          pagination={false}
          locale={{ emptyText: <Empty>暂无考试</Empty> }}
        />
        <Pager total={data?.total ?? 0} page={page} size={size}
          onPage={p => onStateChange({ page: p, size, kw })}
          onSize={s => onStateChange({ page: 1, size: s, kw })} />
      </div>

      {modal?.kind === 'form' && <ExamForm exam={modal.exam} papers={papers} settings={settings}
        onClose={() => setModal(null)} onSaved={() => { setModal(null); reload(); }} />}
      {modal?.kind === 'preview' && modal.exam && <ExamPreview exam={modal.exam} onClose={() => setModal(null)} />}
      {modal?.kind === 'qr' && modal.exam && <QRModal exam={modal.exam} onClose={() => setModal(null)} />}
      {modal?.kind === 'roster' && modal.exam && <RosterModal exam={modal.exam} onClose={() => setModal(null)}
        onGotoGrading={() => { setModal(null); onGrading(modal.exam!); }} />}
    </>
  );
}

function statusCodeOf(s: any): number {
  const map: Record<string, number> = { draft: 0, published: 1, ongoing: 2, ended: 3, finished: 3, pending_grading: 4, grading: 4, graded: 5, archived: 5 };
  return typeof s === 'number' ? s : (map[s] ?? 0);
}
function sessionOf(e: ExamDTO): string { return e.session_name || e.session || ''; }

/** 考试表单：补充须知 + 自动须知只读预览（随时长/及格线/关联试卷实时重算） */
function ExamForm({ exam, papers, settings, onClose, onSaved }: {
  exam?: ExamRow; papers: PaperDTO[]; settings: { multi: string; allowQuery: boolean; pass: number };
  onClose: () => void; onSaved: () => void;
}) {
  const locked = !!exam && statusCodeOf(exam.status) !== 0;
  const [name, setName] = useState(exam?.name || '');
  const [session, setSession] = useState(sessionOf(exam || { session: '' } as ExamDTO));
  const [paperId, setPaperId] = useState(String(exam?.paper_id ?? exam?.paperId ?? papers[0]?.id ?? ''));
  const [earliest, setEarliest] = useState(exam?.earliest || exam?.earliest_enter_at || '');
  const [latest, setLatest] = useState(exam?.latest || exam?.latest_enter_at || '');
  const [duration, setDuration] = useState(exam?.duration ?? exam?.duration_minutes ?? 30);
  const [pass, setPass] = useState(exam?.pass ?? ((exam?.pass_score_x100 ?? settings.pass * 100) / 100));
  const hasPassword = !!exam?.has_password;
  const [password, setPassword] = useState(exam ? (hasPassword ? '' : 'exam2026') : 'exam2026');
  const [notice, setNotice] = useState(exam?.notice ?? '');
  const [multiStrategy, setMultiStrategy] = useState(exam?.multi_score_strategy ?? '');
  const [err, setErr] = useState('');
  const [noticeItems, setNoticeItems] = useState<string[]>([]);

  useEffect(() => {
    const paper = papers.find(p => String(p.id) === paperId);
    const parts = paper?.parts || [];
    const counts: Record<string, number> = { radio: 0, multiple: 0, judge: 0, essay: 0 };
    let total = 0;
    parts.forEach(pt => {
      if (pt.kind === 'random') {
        const n = Number(pt.count) || 0;
        const t = pt.type || 'radio';
        counts[t] = (counts[t] || 0) + n;
        total += n * Number(pt.per_score ?? pt.perScore ?? 0);
      } else {
        const q = pt.question;
        if (q) {
          counts[q.type] = (counts[q.type] || 0) + 1;
          total += Number(pt.kind === 'fixed' ? (pt.score ?? q.score) : q.score);
        }
      }
    });
    const qn = counts.radio + counts.multiple + counts.judge + counts.essay;
    const items: string[] = [
      `本场考试时长 ${duration || 0} 分钟，进入后立即计时，中途退出不暂停。`,
      `共 ${qn} 题，总分 ${fmtScore(total)} 分，及格线 ${fmtScore(pass)} 分。`,
    ];
    const types: string[] = [];
    if (counts.radio) types.push(`单选 ${counts.radio} 题`);
    if (counts.multiple) types.push(`多选 ${counts.multiple} 题`);
    if (counts.judge) types.push(`判断 ${counts.judge} 题`);
    if (counts.essay) types.push(`主观 ${counts.essay} 题`);
    if (types.length) items.push('题型构成：' + types.join('、') + '。');
    if (counts.multiple) items.push('多选题判分：' + (settings.multi === 'partial' ? '少选得半分，错选不得分' : '少选、错选均不得分') + '。');
    if (counts.essay) items.push('主观题由管理员人工阅卷，阅完才能看到最终总分。');
    items.push('系统会记录切屏行为，请勿切换页面。');
    items.push('交卷后不可再次作答，本场仅一次机会。');
    items.push(settings.allowQuery ? '交卷后可立即查看本场成绩单。' : '本场不开放考生查分，成绩由管理员统一发布。');
    setNoticeItems(items);
  }, [duration, pass, paperId, papers, settings]);

  function save() {
    if (!name.trim() || !session.trim()) { setErr('考试名称与场次名称必填'); return; }
    const start = parseTime(earliest), end = parseTime(latest);
    if (!start || !end || !start.isBefore(end)) { setErr('最晚进入时间必须晚于最早进入时间'); return; }
    const body = {
      name, session_name: session,
      paper_id: Number(locked ? (exam?.paper_id ?? exam?.paperId) : paperId),
      earliest_enter_at: start.format(TIME_FMT), latest_enter_at: end.format(TIME_FMT), duration_minutes: Number(duration),
      pass_score_x100: Math.round(Number(pass) * 100), unified_password: password.trim() || undefined, notice,
      multi_score_strategy: multiStrategy,
    };
    const req = exam ? adminApi.updateExam(exam.id, body) : adminApi.createExam(body);
    req.run().then(() => { toast(exam ? '考试已更新' : '考试已创建，请导入名单后发布'); onSaved(); })
      .catch((e: any) => setErr(e.message || '保存失败'));
  }

  return (
    <Modal wide title={exam ? '编辑考试' : '新建考试'} subtitle="名单需单独导入，名单只在本次考试内有效" onClose={onClose}
      footer={<Space><Button onClick={onClose}>取消</Button><Button type="primary" onClick={save}>保存</Button></Space>}>
      <Form layout="vertical" requiredMark={false}>
        <Row gutter={16}>
          <Col span={24}>
            <Form.Item label="考试名称" required>
              <Input value={name} onChange={e => setName(e.target.value)} placeholder="如 2026 年度安全生产培训考试" />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item label="场次名称" required>
              <Input value={session} onChange={e => setSession(e.target.value)} placeholder="如 第 3 场" />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item label="关联试卷" required extra={locked ? '考试已开始，卷面已冻结，不能更换试卷' : undefined}>
              <Select value={paperId} disabled={locked} onChange={setPaperId} placeholder="选择试卷"
                options={papers.map(p => ({ value: String(p.id), label: `${p.name}（${fmtScore(p.total_score ?? 0)} 分）` }))} />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item label="最早进入时间" required>
              <DatePicker showTime style={{ width: '100%' }} value={parseTime(earliest)}
                onChange={d => setEarliest(d ? d.format(TIME_FMT) : '')} placeholder="选择开始进入时间" />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item label="最晚进入时间" required>
              <DatePicker showTime style={{ width: '100%' }} value={parseTime(latest)}
                onChange={d => setLatest(d ? d.format(TIME_FMT) : '')} placeholder="选择截止进入时间" />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item label="考试时长（分钟）" required>
              <InputNumber min={1} value={duration} style={{ width: '100%' }}
                onChange={v => setDuration(Number(v ?? 0))} />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item label="及格线（分）" required>
              <InputNumber min={0} value={pass} style={{ width: '100%' }}
                onChange={v => setPass(Number(v ?? 0))} />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item label="本场统一密码" required={!exam || !hasPassword}
              extra={hasPassword ? '已设置口令，留空表示不重置' : undefined}>
              <Input value={password} onChange={e => setPassword(e.target.value)}
                placeholder={hasPassword ? '留空不重置' : '默认 exam2026'} />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item label="本场多选策略" extra="空表示跟随全局设置；全站默认在「系统设置」中调整">
              <Select value={multiStrategy} onChange={setMultiStrategy} options={MULTI_OPTIONS} />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item label="允许考生查分" extra="全站开关，在「系统设置」中统一调整，此处仅展示当前值">
              <Switch checked={settings.allowQuery} disabled />
            </Form.Item>
          </Col>
          <Col span={24}>
            <Form.Item label="补充须知（可选，每行一条）">
              <Input.TextArea rows={3} value={notice} onChange={e => setNotice(e.target.value)}
                placeholder="请独立完成，考试过程中请勿切换页面。" />
            </Form.Item>
          </Col>
          <Col span={24}>
            <Form.Item label="系统自动生成的须知（只读，随配置实时重算）">
              <div className="notice-preview"><ol>{noticeItems.map((t, i) => <li key={i}>{t}</li>)}</ol></div>
            </Form.Item>
          </Col>
        </Row>
      </Form>
      {err && <Alert type="error" showIcon title={err} />}
    </Modal>
  );
}

/** 考试预览：按考生视角，随机规则标注「随机」不展示题目与答案 */
function ExamPreview({ exam, onClose }: { exam: ExamDTO; onClose: () => void }) {
  const [data, setData] = useState<any>(null);
  const [err, setErr] = useState('');
  useEffect(() => {
    adminApi.previewExam(exam.id).run().then(setData).catch((e: any) => setErr(e.message || '预览失败'));
  }, [exam.id]);
  return (
    <Modal wide title={`预览考试 · ${exam.name}`} onClose={onClose}
      subtitle={`${sessionOf(exam)} · ${exam.duration ?? exam.duration_minutes} 分钟 · 及格线 ${exam.pass ?? exam.pass_score_x100} 分 · 考生视角（不含答案）`}
      footer={<Button onClick={onClose}>关闭</Button>}>
      {err && <Empty>{err}</Empty>}
      {!data && !err && <Empty>加载中…</Empty>}
      {data && <>
        <div className="muted" style={{ fontSize: 13, marginBottom: 12 }}>
          总分 {fmtScore(data.total)} 分 · 单选 {data.counts?.radio ?? 0} · 多选 {data.counts?.multiple ?? 0} · 判断 {data.counts?.judge ?? 0} · 主观 {data.counts?.essay ?? 0}
        </div>
        <div className="pv-wrap">
          {(data.parts || []).map((pt: any, i: number) => pt.kind === 'random' ? (
            <div className="pv-item pv-random" key={i}>
              <div className="pv-meta"><span className="pv-badge">随机</span>第 {pt.display} 题 · {TYPE_LABEL[pt.type]} · 每题 {fmtScore(pt.per_score)} 分</div>
              <div className="pv-title">从「{pt.bank_name}」随机抽取 {pt.count} 题（{pt.difficulty ? DIFF_LABEL[pt.difficulty] || pt.difficulty : '不限难度'}）</div>
              <div className="pv-note">考生进入时按账号随机抽题{pt.pool_size ? ` · 当前候选池 ${pt.pool_size} 题` : ''}，此处不展示具体题目</div>
            </div>
          ) : (
            <div className="pv-item" key={i}>
              <div className="pv-meta">第 {pt.display} 题 · {TYPE_LABEL[pt.type]} · {fmtScore(pt.score)} 分</div>
              <div className="pv-stem">{pt.stem}</div>
              {pt.options?.length
                ? <div className="pv-opts">{pt.options.map((o: any, j: number) => <div key={j}><b>{o.k || o.label}</b> {o.content}</div>)}</div>
                : <div className="pv-note">主观题，考生在此输入文字作答</div>}
            </div>
          ))}
          {!data.parts?.length && <Empty>试卷没有题目</Empty>}
        </div>
      </>}
    </Modal>
  );
}

/**
 * 复制文本到剪贴板。Clipboard API 返回 Promise，必须 await，否则 rejection
 * 不会被外层 try/catch 捕获而误报成功；不可用（非安全上下文 / 无权限 / 旧浏览器）时
 * 降级到 document.execCommand('copy')。
 */
async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch { /* 权限被拒或非安全上下文：走降级 */ }
  try {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.position = 'fixed';
    ta.style.top = '-1000px';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand('copy');
    ta.remove();
    return ok;
  } catch { return false; }
}

function QRModal({ exam, onClose }: { exam: ExamRow; onClose: () => void }) {
  const [info, setInfo] = useState<any>(null);
  useEffect(() => { adminApi.qrcode(exam.id).run().then(setInfo).catch(() => {}); }, [exam.id]);
  const draft = statusCodeOf(exam.status) === 0;
  const ulid = info?.public_id || exam.public_id || exam.ulid || '';
  /** 二维码内容为后端生成的完整链接；后端未配置 public_base_url 时回退到当前站点。 */
  const fullUrl = exam.qr_url || (ulid ? `${location.origin}/e/${ulid}` : '');
  const copyLink = () => {
    if (!fullUrl) { toast('暂无可用链接'); return; }
    copyText(fullUrl).then(ok => {
      if (!ok) { toast('复制失败，请手动选择链接'); return; }
      toast(draft ? `已复制考试链接（发布后生效）：${fullUrl}` : `已复制考试链接：${fullUrl}`);
    });
  };
  const hasPassword = exam.has_password ?? Boolean(exam.password ?? exam.unified_password);
  const cells = Array.from({ length: 289 }, (_, i) => {
    const r = ((i * 7919 + ulid.length * 104729) % 100) / 100;
    return <i key={i} className={r > 0.48 ? '' : 'off'} />;
  });
  return (
    <Modal title={`考试二维码 · ${sessionOf(exam)}`}
      subtitle={draft ? '考试尚未发布，发布后二维码才会生效' : '扫码进入本场登录页，二维码与场次绑定'} onClose={onClose}
      footer={<Space>
        <Button onClick={onClose}>关闭</Button>
        <Button type="primary" onClick={copyLink}>复制完整链接</Button>
      </Space>}>
      {draft && <Alert type="warning" showIcon title="考试尚未发布，考生暂时无法进入；发布后二维码自动生效" />}
      <div className="qr-box" style={draft ? { marginTop: 12 } : undefined}>
        <div className="qr">{info?.url?.startsWith('blob:')
          ? <Image src={info.url} alt="考试二维码" width="100%" height="100%" style={{ objectFit: 'contain' }} preview={false} />
          : <div className="qr-grid">{cells}</div>}</div>
        <div style={{ flex: 1, minWidth: 200, fontSize: 13, color: '#5b6577', lineHeight: 1.9 }}>
          <div><b style={{ color: 'var(--ink)' }}>{exam.name}</b></div>
          <div>{sessionOf(exam)} · {exam.duration ?? exam.duration_minutes} 分钟</div>
          <div>
            链接：<span className="mono">{fullUrl || '—'}</span>
            <Button type="link" size="small" icon={<CopyOutlined />} onClick={copyLink}>复制</Button>
          </div>
          <div>统一密码：{hasPassword ? '已设置' : '未设置'}</div>
          {draft
            ? <div className="muted" style={{ fontSize: 12, marginTop: 6 }}>发布后可扫码或通过链接进入</div>
            : info?.url?.startsWith('blob:')
              ? <div className="muted" style={{ fontSize: 12, marginTop: 6 }}>二维码由后端生成，内容即上述完整链接</div>
              : <div className="muted" style={{ fontSize: 12, marginTop: 6 }}>完整链接：<code>{fullUrl || '—'}</code></div>}
        </div>
      </div>
    </Modal>
  );
}

/** 名单导入/复制结果文案：后端返回 { inserted, skipped: [{line,reason}] }。 */
function rosterResultText(d: any): string | null {
  if (!d || typeof d !== 'object' || d.inserted == null) return null;
  const skipped = Array.isArray(d.skipped) ? d.skipped.length : Number(d.skipped || 0);
  return `新增 ${d.inserted} 人，跳过 ${skipped} 人`;
}

/** 名单行状态：区分未参加 / 未交卷（in_progress）/ 待阅卷 / 已出分。 */
type RosterState = 'absent' | 'in_progress' | 'pending' | 'graded';
function rosterStateOf(c: CandidateDTO): RosterState {
  const st = c.sheet_status;
  if (!st) return c.has_sheet ? 'pending' : 'absent';
  if (st === 'in_progress') return 'in_progress';
  if (st === 'graded' || st === 'archived') return 'graded';
  /** submitted / pending_grading / score_failed 等：已交卷但未出分。 */
  return 'pending';
}

/** 名单弹窗：手动添加 / Excel 导入 / 复制历史名单 / 移除 / 补考 / 就地查看答卷 */
function RosterModal({ exam, onClose, onGotoGrading }: { exam: ExamDTO; onClose: () => void; onGotoGrading: () => void }) {
  const [list, setList] = useState<CandidateDTO[]>([]);
  const [reloadKey, setReloadKey] = useState(0);
  const [modal, setModal] = useState<{ kind: 'add' | 'import' | 'copy' } | null>(null);
  const [sheetAcc, setSheetAcc] = useState<string | null>(null);
  useEffect(() => {
    adminApi.candidates(exam.id).run().then(setList).catch((e: any) => toast(e.message || '加载名单失败'));
  }, [exam.id, reloadKey]);
  const refresh = () => setReloadKey(k => k + 1);
  const act = (p: Promise<any>, msg: string, closeModal = true) => p.then((d: any) => {
    toast(rosterResultText(d) ?? msg);
    if (closeModal) setModal(null);
    refresh();
  }).catch((e: any) => toast(e.message || '操作失败'));

  function downloadTemplate() {
    adminApi.downloadRosterTemplate(exam.id).run()
      .then(blob => { downloadBlob(blob, '名单导入模板.xlsx'); toast('模板已下载'); })
      .catch((e: any) => toast(e.message || '下载模板失败'));
  }

  const columns: TableColumnsType<CandidateDTO> = [
    { title: '姓名', width: 110, render: (_: unknown, c: CandidateDTO) => <b>{c.name}</b> },
    { title: '账号', width: 120, render: (_: unknown, c: CandidateDTO) => <span className="mono">{c.account}</span> },
    { title: '部门', width: 140, render: (_: unknown, c: CandidateDTO) => c.dept || '—' },
    {
      title: '状态', width: 100,
      render: (_: unknown, c: CandidateDTO) => {
        const st = rosterStateOf(c);
        if (st === 'absent') return <Pill tone="gray">未参加</Pill>;
        if (st === 'in_progress') return <Pill tone="gray">未交卷</Pill>;
        if (st === 'graded') return <Pill tone="ok">已出分</Pill>;
        return <Pill tone="warn">待阅卷</Pill>;
      },
    },
    {
      title: '操作', width: 200,
      render: (_: unknown, c: CandidateDTO) => {
        const st = rosterStateOf(c);
        /** 只有已交卷的答卷才有可查看/可批阅的内容，未交卷一律不给入口。 */
        const submitted = st === 'pending' || st === 'graded';
        return (
          <Space size={0} wrap>
            {st === 'graded' && (
              <Button type="link" size="small" onClick={() => setSheetAcc(c.account)}>查看答卷</Button>
            )}
            {st === 'pending' && (
              <Button type="link" size="small" onClick={onGotoGrading}>阅卷</Button>
            )}
            {submitted && (
              <Popconfirm title="开放补考" okText="确认" cancelText="取消"
                description={`确认作废 ${c.name} 的旧答卷并开放补考？`}
                onConfirm={() => act(adminApi.retakeCandidate(exam.id, c.id).run(), '已开放补考，该考生可重新进入')}>
                <Button type="link" size="small">开放补考</Button>
              </Popconfirm>
            )}
            <Popconfirm title="移除考生" okText="移除" cancelText="取消" okButtonProps={{ danger: true }}
              description={c.has_sheet
                ? '该考生已有答卷，移除后将同时删除其答卷与成绩，且不可恢复。确定移除？'
                : '确定移除该考生？'}
              onConfirm={() => act(adminApi.deleteCandidate(exam.id, c.id).run(), '已移除')}>
              <Button type="link" size="small" danger>移除</Button>
            </Popconfirm>
          </Space>
        );
      },
    },
  ];

  return (
    <>
      <Modal wide title={`本场名单 · ${sessionOf(exam)}`} subtitle="名单属于单场考试：账号只在本场有效" onClose={onClose}
        footer={<Button type="primary" onClick={onClose}>完成</Button>}>
        <Space style={{ marginBottom: 12 }} wrap>
          <Button size="small" onClick={() => setModal({ kind: 'add' })}>手动添加</Button>
          <Button size="small" icon={<UploadOutlined />} onClick={() => setModal({ kind: 'import' })}>导入 Excel</Button>
          <Button size="small" icon={<DownloadOutlined />} onClick={downloadTemplate}>下载模板</Button>
          <Button size="small" onClick={() => setModal({ kind: 'copy' })}>复制历史名单</Button>
          <span className="muted" style={{ fontSize: 12 }}>名单共 {list.length} 人 · 仅在本场有效</span>
        </Space>
        <Table<CandidateDTO>
          rowKey={r => String(r.id)}
          size="small"
          dataSource={list}
          columns={columns}
          pagination={false}
          scroll={{ y: 360 }}
          locale={{ emptyText: <Empty>名单为空，请导入</Empty> }}
        />
      </Modal>
      {modal?.kind === 'add' && <AddCandidate exam={exam} onClose={() => setModal(null)} onSaved={(msg) => act(Promise.resolve(null), msg)} />}
      {modal?.kind === 'import' && <ImportRoster exam={exam} onClose={() => setModal(null)}
        onDone={(d) => act(Promise.resolve(d), '导入完成')} />}
      {modal?.kind === 'copy' && <CopyPicker exam={exam} onClose={() => setModal(null)} onCopied={(msg) => act(Promise.resolve(null), msg, false)} />}
      {sheetAcc && (
        <Suspense fallback={null}>
          <SheetDetailModal exam={exam} account={sheetAcc} onClose={() => setSheetAcc(null)} />
        </Suspense>
      )}
    </>
  );
}

/** 名单导入：选择 Excel 后调用现有上传接口（账号去重由后端处理） */
function ImportRoster({ exam, onClose, onDone }: {
  exam: ExamDTO; onClose: () => void; onDone: (result: any) => void;
}) {
  const [file, setFile] = useState<File | null>(null);
  const [fileList, setFileList] = useState<UploadFile[]>([]);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  function downloadTemplate() {
    adminApi.downloadRosterTemplate(exam.id).run()
      .then(blob => { downloadBlob(blob, '名单导入模板.xlsx'); toast('模板已下载'); })
      .catch((e: any) => toast(e.message || '下载模板失败'));
  }
  function submit() {
    if (!file) { setErr('请选择 Excel 文件'); return; }
    setBusy(true);
    adminApi.importCandidates(exam.id, file).run()
      .then((d: any) => onDone(d))
      .catch((e: any) => setErr(e.message || '导入失败'))
      .finally(() => setBusy(false));
  }
  return (
    <Modal title="导入名单" subtitle="按账号去重，已存在的账号自动跳过" onClose={onClose}
      footer={<Space><Button onClick={onClose}>取消</Button>
        <Button type="primary" loading={busy} onClick={submit}>导入</Button></Space>}>
      <Upload.Dragger
        accept=".xlsx,.xls"
        maxCount={1}
        fileList={fileList}
        beforeUpload={(f) => { setFile(f); setFileList([{ uid: f.name, name: f.name, status: 'done' } as UploadFile]); return false; }}
        onRemove={() => { setFile(null); setFileList([]); }}
      >
        <p className="ant-upload-drag-icon"><UploadOutlined /></p>
        <p className="ant-upload-text">点击或拖拽 Excel 文件到此处</p>
        <p className="ant-upload-hint">表头包含姓名、账号；部门选填，可留空；已存在的账号自动跳过</p>
      </Upload.Dragger>
      <div style={{ marginTop: 8 }}>
        <Button type="link" size="small" icon={<DownloadOutlined />} onClick={downloadTemplate} style={{ paddingInline: 0 }}>下载模板</Button>
      </div>
      {err && <Alert style={{ marginTop: 12 }} type="error" showIcon title={err} />}
    </Modal>
  );
}

function AddCandidate({ exam, onClose, onSaved }: { exam: ExamDTO; onClose: () => void; onSaved: (msg: string) => void }) {
  const [name, setName] = useState('');
  const [account, setAccount] = useState('');
  const [dept, setDept] = useState('');
  const [err, setErr] = useState('');
  return <Modal title="手动添加考生" onClose={onClose}
    footer={<Space><Button onClick={onClose}>取消</Button>
      <Button type="primary" onClick={() => {
        if (!name.trim() || !account.trim()) { setErr('姓名与账号必填'); return; }
        adminApi.addCandidate(exam.id, { name, account, dept }).run().then(() => { onClose(); onSaved('已添加 ' + name); })
          .catch((e: any) => setErr(e.message || '添加失败'));
      }}>添加</Button></Space>}>
    <Form layout="vertical" requiredMark={false}>
      <Row gutter={16}>
        <Col span={12}>
          <Form.Item label="姓名" required>
            <Input value={name} onChange={e => setName(e.target.value)} />
          </Form.Item>
        </Col>
        <Col span={12}>
          <Form.Item label="账号（本场唯一）" required>
            <Input value={account} onChange={e => setAccount(e.target.value)} />
          </Form.Item>
        </Col>
        <Col span={24}>
          <Form.Item label="部门（选填）">
            <Input value={dept} onChange={e => setDept(e.target.value)} placeholder="可留空" />
          </Form.Item>
        </Col>
      </Row>
    </Form>
    {err && <Alert type="error" showIcon title={err} />}
  </Modal>;
}

function CopyPicker({ exam, onClose, onCopied }: { exam: ExamDTO; onClose: () => void; onCopied: (msg: string) => void }) {
  const [list, setList] = useState<CopyableExamDTO[]>([]);
  useEffect(() => { adminApi.copyableExams(exam.id).run().then(setList).catch(() => {}); }, [exam.id]);
  const columns: TableColumnsType<CopyableExamDTO> = [
    { title: '场次', width: 140, render: (_: unknown, x: CopyableExamDTO) => <b>{x.session_name}</b> },
    { title: '开始时间', width: 160, render: (_: unknown, x: CopyableExamDTO) => <span className="mono">{fmtDateTime(x.earliest_enter_at)}</span> },
    { title: '名单', width: 90, render: (_: unknown, x: CopyableExamDTO) => <span className="mono">{x.candidate_count} 人</span> },
    { title: '状态', width: 100, render: (_: unknown, x: CopyableExamDTO) => <Pill tone={statusTone(x.status)}>{statusLabel(x.status)}</Pill> },
    {
      title: '操作', width: 120,
      render: (_: unknown, x: CopyableExamDTO) => (
        <Button type="link" size="small" onClick={() => adminApi.copyCandidates(exam.id, { source_exam_id: x.id, from_exam_id: x.id }).run()
          .then((d: any) => { onClose(); onCopied(`已从 ${x.session_name} 复制：${rosterResultText(d) ?? '完成'}`); })
          .catch((e: any) => toast(e.message || '复制失败'))}>复制这批人</Button>
      ),
    },
  ];
  return <Modal title="复制历史名单" subtitle="只列出同名且开始时间早于本场的场次，最近的在前" onClose={onClose}
    footer={<Button onClick={onClose}>取消</Button>}>
    <Table<CopyableExamDTO>
      rowKey={r => String(r.id)}
      size="small"
      dataSource={list}
      columns={columns}
      pagination={false}
      locale={{ emptyText: <Empty>没有同一考试的历史场次可复制</Empty> }}
    />
  </Modal>;
}
