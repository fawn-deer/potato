import { useEffect, useState } from 'react';
import { adminApi, getApiMode } from '../shared/api';
import type { ExamDTO, PaperDTO, Page as PageType, CandidateDTO, CopyableExamDTO } from '../shared/types';
import { statusLabel, statusTone } from '../shared/types';
import { fmtScore, dateOnly } from '../shared/format';
import { Card, Empty, Field, Modal, Pager, Pill, confirmDialog, toast } from '../shared/ui';

const TYPE_LABEL: Record<string, string> = { radio: '单选题', multiple: '多选题', judge: '判断题', essay: '主观题' };
const DIFF_LABEL: Record<string, string> = { easy: '简单', medium: '中等', hard: '困难' };

export function ExamsPage({ page, size, kw, onStateChange, onGrading, onResult }: {
  page: number; size: number; kw: string;
  onStateChange: (v: { page: number; size: number; kw: string }) => void;
  onGrading: (e: ExamDTO) => void; onResult: (e: ExamDTO) => void;
}) {
  const [data, setData] = useState<PageType<ExamDTO> | null>(null);
  const [stats, setStats] = useState<{ people: number; submitted: number; pending: number; pass_rate: number | null } | null>(null);
  const [loading, setLoading] = useState(true);
  const [modal, setModal] = useState<{ kind: 'form' | 'preview' | 'qr' | 'roster'; exam?: ExamDTO } | null>(null);
  const [papers, setPapers] = useState<PaperDTO[]>([]);
  const [settings, setSettings] = useState<{ multi: string; allowQuery: boolean; pass: number }>({ multi: 'no_partial', allowQuery: true, pass: 60 });

  const reload = () => {
    setLoading(true);
    Promise.all([
      adminApi.exams({ page, page_size: size, kw }).run(),
      adminApi.examStats().run().catch(() => null),
      adminApi.papers({ page: 1, page_size: 100 }).run().catch(() => null),
      adminApi.settings().run().catch(() => null),
    ]).then(([d, s, ps, st]) => {
      setData(d); setStats(s);
      if (ps) setPapers(ps.items);
      if (st) setSettings({ multi: st.multi_score_strategy ?? st.multiScore ?? 'no_partial', allowQuery: st.allow_query ?? st.allowQuery ?? true, pass: (st.pass_score_x100 ?? st.passScore ?? 6000) / 100 });
    }).catch((e: any) => toast(e.message || '加载考试列表失败')).finally(() => setLoading(false));
  };
  useEffect(() => { reload(); }, [page, size, kw]);

  const act = (fn: Promise<any>, msg: string) => fn.then(() => { toast(msg); reload(); }).catch((e: any) => toast(e.message || '操作失败'));

  return (
    <>
      <div className="page-head">
        <div><h1>考试管理</h1><p>共 {data?.total ?? 0} 场考试 · 名单按场次独立管理</p></div>
        <div className="actions">
          <input className="search-input" placeholder="搜索考试名称 / 场次" value={kw}
            onChange={e => onStateChange({ page: 1, size, kw: e.target.value })} />
          <button className="btn" onClick={() => setModal({ kind: 'form' })}>新建考试</button>
        </div>
      </div>
      <div className="cards">
        <Card k="本场参试人数" v={<>{stats?.people ?? 0}<small>人</small></>} />
        <Card k="已交卷" v={<>{stats?.submitted ?? 0}<small>份</small></>} />
        <Card k="待阅卷" v={<><span style={{ color: 'var(--warn)' }}>{stats?.pending ?? 0}</span><small>份</small></>} />
        <Card k="及格率" v={stats?.pass_rate == null ? '—' : <>{fmtScore(stats.pass_rate)}<small>%</small></>} />
      </div>
      <div className="panel">
        <div className="panel-head"><b>考试列表</b><span className="muted" style={{ fontSize: 12.5 }}>按开始时间倒序</span></div>
        {loading && !data ? <Empty>加载中…</Empty> : (
          <table>
            <thead><tr><th>考试名称</th><th>场次</th><th>进入时间</th><th>时长</th><th>名单</th><th>已交卷</th><th>状态</th><th>操作</th></tr></thead>
            <tbody>
              {(data?.items || []).map(e => {
                const acts: React.ReactNode[] = [
                  <button key="pv" className="link" onClick={() => setModal({ kind: 'preview', exam: e })}>预览</button>,
                  <button key="gr" className="link" onClick={() => onGrading(e)}>阅卷{(e.pending_count ?? 0) > 0 && <span className="tag-warn">{e.pending_count}</span>}</button>,
                  <button key="rs" className="link" onClick={() => onResult(e)}>成绩</button>,
                ];
                const st = statusCodeOf(e.status);
                if (st === 0) acts.push(<button key="pb" className="link" onClick={() => act(adminApi.publishExam(e.id).run(), '考试已发布，卷面已冻结')}>发布</button>);
                if (st === 2) acts.push(<button key="cl" className="link" onClick={() => confirmDialog('结束考试', '结束后考生不能再进入本场；未进入的考生记为缺考。确认结束？', () => act(adminApi.closeExam(e.id).run(), '考试已结束'), '结束考试')}>结束</button>);
                if (st === 0) acts.push(<button key="dl" className="link danger" onClick={() => confirmDialog('删除考试', `仅草稿可删除。确认删除「${e.name} · ${sessionOf(e)}」？`, () => act(adminApi.deleteExam(e.id).run(), '考试已删除'), '删除')}>删除</button>);
                acts.push(<button key="qr" className="link" onClick={() => setModal({ kind: 'qr', exam: e })}>二维码</button>);
                acts.push(<button key="ro" className="link" onClick={() => setModal({ kind: 'roster', exam: e })}>名单</button>);
                acts.push(<button key="ed" className="link" onClick={() => setModal({ kind: 'form', exam: e })}>编辑</button>);
                return (
                  <tr key={e.id}>
                    <td><b>{e.name}</b></td>
                    <td>{sessionOf(e)}</td>
                    <td className="mono">{dateOnly(e.earliest || e.earliest_enter_at)} ~ {(e.latest || e.latest_enter_at || '').slice(11)}</td>
                    <td>{e.duration ?? e.duration_minutes} 分钟</td>
                    <td className="mono">{e.candidate_count ?? '—'}</td>
                    <td className="mono">{e.submitted_count ?? '—'}</td>
                    <td><Pill tone={statusTone(e.status)}>{statusLabel(e.status)}</Pill></td>
                    <td><div className="row-actions">{acts}</div></td>
                  </tr>
                );
              })}
              {!data?.items?.length && <tr><td colSpan={8}><Empty>暂无考试</Empty></td></tr>}
            </tbody>
          </table>
        )}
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
  exam?: ExamDTO; papers: PaperDTO[]; settings: { multi: string; allowQuery: boolean; pass: number };
  onClose: () => void; onSaved: () => void;
}) {
  const locked = !!exam && statusCodeOf(exam.status) !== 0;
  const [name, setName] = useState(exam?.name || '');
  const [session, setSession] = useState(sessionOf(exam || { session: '' } as ExamDTO));
  const [paperId, setPaperId] = useState(String(exam?.paper_id ?? exam?.paperId ?? papers[0]?.id ?? ''));
  const [earliest, setEarliest] = useState((exam?.earliest || exam?.earliest_enter_at || '').slice(0, 16));
  const [latest, setLatest] = useState((exam?.latest || exam?.latest_enter_at || '').slice(0, 16));
  const [duration, setDuration] = useState(exam?.duration ?? exam?.duration_minutes ?? 30);
  const [pass, setPass] = useState(exam?.pass ?? ((exam?.pass_score_x100 ?? settings.pass * 100) / 100));
  const [password, setPassword] = useState(exam?.password ?? exam?.unified_password ?? 'exam2026');
  const [notice, setNotice] = useState(exam?.notice || '');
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
    if (!earliest || !latest || earliest >= latest) { setErr('最晚进入时间必须晚于最早进入时间'); return; }
    const body = {
      name, session, paper_id: locked ? (exam?.paper_id ?? exam?.paperId) : paperId,
      earliest_enter_at: earliest, latest_enter_at: latest, duration_minutes: Number(duration),
      pass_score_x100: Math.round(Number(pass) * 100), unified_password: password, notice,
    };
    const req = exam ? adminApi.updateExam(exam.id, body) : adminApi.createExam(body);
    req.run().then(() => { toast(exam ? '考试已更新' : '考试已创建，请导入名单后发布'); onSaved(); })
      .catch((e: any) => setErr(e.message || '保存失败'));
  }

  return (
    <Modal wide title={exam ? '编辑考试' : '新建考试'} subtitle="名单需单独导入，名单只在本次考试内有效" onClose={onClose}
      footer={<><button className="btn sec" onClick={onClose}>取消</button><button className="btn" onClick={save}>保存</button></>}>
      <div className="form-grid">
        <Field label="考试名称" full><input value={name} onChange={e => setName(e.target.value)} placeholder="如 2026 年度安全生产培训考试" /></Field>
        <Field label="场次名称"><input value={session} onChange={e => setSession(e.target.value)} placeholder="如 第 3 场" /></Field>
        <Field label="关联试卷">
          <select value={paperId} disabled={locked} onChange={e => setPaperId(e.target.value)}>
            {papers.map(p => <option key={p.id} value={p.id}>{p.name}（{fmtScore(p.total_score ?? 0)} 分）</option>)}
          </select>
          {locked && <div className="hint">考试已开始，卷面已冻结，不能更换试卷</div>}
        </Field>
        <Field label="最早进入时间"><input type="datetime-local" value={earliest} onChange={e => setEarliest(e.target.value)} /></Field>
        <Field label="最晚进入时间"><input type="datetime-local" value={latest} onChange={e => setLatest(e.target.value)} /></Field>
        <Field label="考试时长（分钟）"><input type="number" min={1} value={duration} onChange={e => setDuration(Number(e.target.value))} /></Field>
        <Field label="及格线（分）"><input type="number" min={0} value={pass} onChange={e => setPass(Number(e.target.value))} /></Field>
        <Field label="本场统一密码"><input value={password} onChange={e => setPassword(e.target.value)} /></Field>
        <Field label="补充须知（可选，每行一条）" full>
          <textarea value={notice} onChange={e => setNotice(e.target.value)} placeholder="请独立完成，考试过程中请勿切换页面。" />
        </Field>
        <div className="field full"><label>系统自动生成的须知（只读，随配置实时重算）</label>
          <div className="notice-preview"><ol>{noticeItems.map((t, i) => <li key={i}>{t}</li>)}</ol></div>
        </div>
      </div>
      {err && <div className="err-line show">{err}</div>}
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
      footer={<button className="btn" onClick={onClose}>关闭</button>}>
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

function QRModal({ exam, onClose }: { exam: ExamDTO; onClose: () => void }) {
  const [info, setInfo] = useState<any>(null);
  useEffect(() => { adminApi.qrcode(exam.id).run().then(setInfo).catch(() => {}); }, [exam.id]);
  const ulid = info?.public_id || exam.public_id || exam.ulid || '';
  const link = location.protocol === 'file:'
    ? `${location.href.split('#')[0]}#/e/${ulid}`
    : `${location.origin}/e/${ulid}`;
  const cells = Array.from({ length: 289 }, (_, i) => {
    const r = ((i * 7919 + ulid.length * 104729) % 100) / 100;
    return <i key={i} className={r > 0.48 ? '' : 'off'} />;
  });
  return (
    <Modal title={`考试二维码 · ${sessionOf(exam)}`} subtitle="扫码进入本场登录页，二维码与场次绑定" onClose={onClose}
      footer={<><button className="btn sec" onClick={onClose}>关闭</button>
        <button className="btn" onClick={() => {
          try { navigator.clipboard?.writeText(link); } catch { /* ignore */ }
          toast('已复制考试链接：/e/' + ulid);
        }}>复制链接</button></>}>
      <div className="qr-box">
        <div className="qr">{info?.url && (getApiMode() === 'live' || info.url.startsWith('blob:'))
          ? <img src={info.url} alt="考试二维码" style={{ width: '100%', height: '100%', objectFit: 'contain' }} />
          : <div className="qr-grid">{cells}</div>}</div>
        <div style={{ flex: 1, minWidth: 200, fontSize: 13, color: '#5b6577', lineHeight: 1.9 }}>
          <div><b style={{ color: 'var(--ink)' }}>{exam.name}</b></div>
          <div>{sessionOf(exam)} · {exam.duration ?? exam.duration_minutes} 分钟</div>
          <div>链接：<span className="mono">/e/{ulid}</span></div>
          <div>统一密码：<span className="mono">{exam.password ?? exam.unified_password}</span></div>
          <div className="muted" style={{ fontSize: 12, marginTop: 6 }}>{info?.url?.startsWith('blob:') ? '二维码由后端生成，内容指向 /e/{ULID}' : '二维码为演示占位图；本机可用 '}<code>#/e/{ulid}</code> 直接打开本场</div>
        </div>
      </div>
    </Modal>
  );
}

/** 名单弹窗：手动添加 / 模拟导入 / 复制历史名单 / 移除 / 补考 / 跳阅卷 */
function RosterModal({ exam, onClose, onGotoGrading }: { exam: ExamDTO; onClose: () => void; onGotoGrading: () => void }) {
  const [list, setList] = useState<CandidateDTO[]>([]);
  const [reloadKey, setReloadKey] = useState(0);
  const [modal, setModal] = useState<{ kind: 'add' | 'import' | 'copy' } | null>(null);
  useEffect(() => {
    adminApi.candidates(exam.id).run().then(setList).catch((e: any) => toast(e.message || '加载名单失败'));
  }, [exam.id, reloadKey]);
  const refresh = () => setReloadKey(k => k + 1);
  const act = (p: Promise<any>, msg: string, closeModal = true) => p.then((d: any) => {
    toast(typeof d === 'object' && d ? (d.imported != null ? `导入完成：新增 ${d.imported} 人，跳过重复 ${d.skipped} 人` : msg) : msg);
    if (closeModal) setModal(null);
    refresh();
  }).catch((e: any) => toast(e.message || '操作失败'));

  return (
    <>
      <Modal wide title={`本场名单 · ${sessionOf(exam)}`} subtitle="名单属于单场考试：账号只在本场有效" onClose={onClose}
        footer={<button className="btn" onClick={onClose}>完成</button>}>
        <div className="toolbar flush">
          <button className="btn sm" onClick={() => setModal({ kind: 'add' })}>手动添加</button>
          <button className="btn sm sec" onClick={() => setModal({ kind: 'import' })}>导入 Excel</button>
          <button className="btn sm sec" onClick={() => setModal({ kind: 'copy' })}>复制历史名单</button>
          <span className="muted" style={{ fontSize: 12 }}>名单共 {list.length} 人 · 仅在本场有效</span>
        </div>
        <table>
          <thead><tr><th>姓名</th><th>账号</th><th>部门</th><th>状态</th><th>操作</th></tr></thead>
          <tbody>
            {list.map(c => {
              const has = c.has_sheet || c.sheet_status;
              const graded = c.sheet_status === 'graded' || c.sheet_status === 'archived';
              return <tr key={c.id}>
                <td><b>{c.name}</b></td><td className="mono">{c.account}</td><td>{c.dept || '—'}</td>
                <td>{!has ? <Pill tone="gray">未参加</Pill> : graded ? <Pill tone="ok">已出分</Pill> : <Pill tone="warn">待阅卷</Pill>}</td>
                <td><div className="row-actions">
                  {has && <button className="link" onClick={onGotoGrading}>{graded ? '查看答卷' : '阅卷'}</button>}
                  {has && <button className="link" onClick={() => confirmDialog('开放补考', `确认作废 ${c.name} 的旧答卷并开放补考？`, () => act(adminApi.retakeCandidate(exam.id, c.id).run(), '已开放补考，该考生可重新进入'))}>开放补考</button>}
                  <button className="link danger" onClick={() => confirmDialog('移除考生', `确认从本场移除 ${c.name}？`, () => act(adminApi.deleteCandidate(exam.id, c.id).run(), '已移除'))}>移除</button>
                </div></td>
              </tr>;
            })}
            {!list.length && <tr><td colSpan={5}><Empty>名单为空，请导入</Empty></td></tr>}
          </tbody>
        </table>
      </Modal>
      {modal?.kind === 'add' && <AddCandidate exam={exam} onClose={() => setModal(null)} onSaved={(msg) => act(Promise.resolve(null), msg)} />}
      {modal?.kind === 'import' && <Modal title="模拟导入名单" subtitle="按内置样本模拟 Excel 导入，账号去重" onClose={() => setModal(null)}
        footer={<><button className="btn sec" onClick={() => setModal(null)}>取消</button>
          <button className="btn" onClick={() => act(adminApi.importCandidates(exam.id).run(), '导入完成')}>导入样本</button></>}>
        <p style={{ fontSize: 13.5, color: '#5b6577', lineHeight: 1.8 }}>将导入：陈静(A004)、刘洋(A005)、张伟(A001)。已存在的账号自动跳过，不影响原有人员。</p>
      </Modal>}
      {modal?.kind === 'copy' && <CopyPicker exam={exam} onClose={() => setModal(null)} onCopied={(msg) => act(Promise.resolve(null), msg, false)} />}
    </>
  );
}

function AddCandidate({ exam, onClose, onSaved }: { exam: ExamDTO; onClose: () => void; onSaved: (msg: string) => void }) {
  const [name, setName] = useState('');
  const [account, setAccount] = useState('');
  const [dept, setDept] = useState('');
  const [err, setErr] = useState('');
  return <Modal title="手动添加考生" onClose={onClose}
    footer={<><button className="btn sec" onClick={onClose}>取消</button>
      <button className="btn" onClick={() => {
        if (!name.trim() || !account.trim()) { setErr('姓名与账号必填'); return; }
        adminApi.addCandidate(exam.id, { name, account, dept }).run().then(() => { onClose(); onSaved('已添加 ' + name); })
          .catch((e: any) => setErr(e.message || '添加失败'));
      }}>添加</button></>}>
    <div className="form-grid">
      <Field label="姓名"><input value={name} onChange={e => setName(e.target.value)} /></Field>
      <Field label="账号（本场唯一）"><input value={account} onChange={e => setAccount(e.target.value)} /></Field>
      <Field label="部门" full><input value={dept} onChange={e => setDept(e.target.value)} placeholder="可留空" /></Field>
    </div>
    {err && <div className="err-line show">{err}</div>}
  </Modal>;
}

function CopyPicker({ exam, onClose, onCopied }: { exam: ExamDTO; onClose: () => void; onCopied: (msg: string) => void }) {
  const [list, setList] = useState<CopyableExamDTO[]>([]);
  useEffect(() => { adminApi.copyableExams(exam.id).run().then(setList).catch(() => {}); }, [exam.id]);
  return <Modal title="复制历史名单" subtitle="只列出同名且开始时间早于本场的场次，最近的在前" onClose={onClose}
    footer={<button className="btn sec" onClick={onClose}>取消</button>}>
    {list.length ? <table>
      <thead><tr><th>场次</th><th>开始时间</th><th>名单</th><th>状态</th><th>操作</th></tr></thead>
      <tbody>{list.map(x => <tr key={x.id}>
        <td><b>{x.session_name}</b></td><td className="mono">{dateOnly(x.earliest_enter_at)}</td>
        <td className="mono">{x.candidate_count} 人</td><td><Pill tone={statusTone(x.status)}>{statusLabel(x.status)}</Pill></td>
        <td><button className="link" onClick={() => adminApi.copyCandidates(exam.id, { source_exam_id: x.id, from_exam_id: x.id }).run()
          .then((d: any) => { onClose(); onCopied(`已从 ${x.session_name} 复制 ${d.imported} 人${d.skipped ? `，跳过重复 ${d.skipped} 人` : ''}`); })
          .catch((e: any) => toast(e.message || '复制失败'))}>复制这批人</button></td>
      </tr>)}</tbody>
    </table> : <Empty>没有同一考试的历史场次可复制</Empty>}
  </Modal>;
}
