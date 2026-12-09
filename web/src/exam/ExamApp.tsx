import { useEffect, useRef, useState } from 'react';
import { examApi, getApiMode, setApiMode } from '../shared/api';
import { clearExamLocal, getExamLocal, setCandSid, setExamLocal } from '../shared/session';
import type { ExamEntryDTO, ExamSessionDTO, ExamPaperQuestion, ExamResultDTO } from '../shared/types';
import { TYPE_LABEL } from '../shared/types';
import { fmtClock, fmtDuration, fmtScore } from '../shared/format';
import { toast } from '../shared/ui';

/** 考生端当前所处步骤。 */
type Step = 'entry' | 'login' | 'notice' | 'answering' | 'sheet' | 'submitting' | 'saved' | 'result' | 'noexam';

export function ExamApp({ publicId }: { publicId?: string }) {
  const [step, setStep] = useState<Step>('entry');
  const ulid = publicId || '';
  const [entry, setEntry] = useState<ExamEntryDTO | null>(null);
  const [session, setSession] = useState<ExamSessionDTO | null>(null);
  const [noticeItems, setNoticeItems] = useState<string[]>([]);
  const [account, setAccount] = useState('');
  const [password, setPassword] = useState('');
  const [err, setErr] = useState('');
  const [questions, setQuestions] = useState<ExamPaperQuestion[]>([]);
  const [answers, setAnswers] = useState<Record<string, string[] | string>>({});
  const [marked, setMarked] = useState<Record<string, boolean>>({});
  const [idx, setIdx] = useState(0);
  const [remain, setRemain] = useState(0);
  const [switches, setSwitches] = useState(0);
  const [agreed, setAgreed] = useState(false);

  const [result, setResult] = useState<ExamResultDTO | null>(null);
  const [submitType, setSubmitType] = useState<'manual' | 'timeout'>('manual');
  const [mode, setMode] = useState(getApiMode());
  const [showMode, setShowMode] = useState(false);
  const timerRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const submittingRef = useRef(false);
  const remainRef = useRef(0);
  remainRef.current = remain;

  // 扫码进入：按 ULID 定位场次；本地开发无 ULID 时提示
  useEffect(() => {
    if (!ulid) { setStep('noexam'); return; }
    examApi.entry(ulid).run().then(d => {
      setEntry(d);
      setNoticeItems(d.notices || d.notice_items || []);
      setStep('login');
    }).catch((e: any) => setErr(e.message || '考试链接无效'));
  }, [ulid]);

  // 切屏记录（visibilitychange + fullscreenchange）
  useEffect(() => {
    const onVis = () => {
      if (document.hidden && step === 'answering') {
        setSwitches(s => s + 1);
        examApi.event('switch_screen', 'visibilitychange').run().catch(() => {});
        toast('检测到离开考试页面，已记录（请勿切换页面）');
      }
    };
    const onFs = () => {
      if (!document.fullscreenElement && step === 'answering') {
        setSwitches(s => s + 1);
        examApi.event('exit_fullscreen', 'fullscreenchange').run().catch(() => {});
        toast('检测到退出全屏，已记录');
      }
    };
    document.addEventListener('visibilitychange', onVis);
    document.addEventListener('fullscreenchange', onFs);
    return () => { document.removeEventListener('visibilitychange', onVis); document.removeEventListener('fullscreenchange', onFs); };
  }, [step]);

  // 倒计时：每秒更新，服务端对时每 30 秒
  useEffect(() => {
    if (step !== 'answering' || submittingRef.current) return;
    if (timerRef.current) clearInterval(timerRef.current);
    let tick = 0;
    timerRef.current = setInterval(() => {
      const next = Math.max(0, remainRef.current - 1);
      setRemain(next); remainRef.current = next;
      if (tick++ % 30 === 0 && session) {
        examApi.session().run().then(s => { setRemain(s.remaining_seconds ?? 0); remainRef.current = s.remaining_seconds ?? 0; }).catch(() => {});
      }
      if (next <= 0) {
        if (timerRef.current) clearInterval(timerRef.current);
        toast('考试时间到，已自动交卷');
        doSubmit('timeout');
      }
    }, 1000);
    return () => { if (timerRef.current) clearInterval(timerRef.current); };
  }, [step, session?.attempt_id ?? session?.answer_sheet_public_id]);

  function stopTimer() { if (timerRef.current) { clearInterval(timerRef.current); timerRef.current = null; } }

  function doLogin() {
    setErr('');
    if (!account.trim() || !password) { setErr('请输入账号与密码'); return; }
    const local = getExamLocal();
    examApi.login({ public_id: ulid, account: account.trim(), password, attempt_id: local?.attemptId }).run()
      .then(s => {
        if (s.sid) setCandSid(s.sid);
        setSession(s); setSwitches(s.switches || 0);
        if (s.finished) {
          examApi.result().run().then(r => { setResult(r); setStep('result'); }).catch(() => setStep('result'));
          return;
        }
        const attemptId = s.attempt_id ?? s.answer_sheet_public_id ?? '';
        // 续答：本地 attemptId 匹配则恢复
        if (local && local.examUlid === ulid && attemptId === local.attemptId) {
          setMarked(local.marked || {}); setIdx(local.idx || 0);
          loadPaper(true);
        } else {
          setAnswers({}); setMarked({}); setIdx(0); setAgreed(false);
          setStep('notice');
        }
      }).catch((e: any) => setErr(e.message || '登录失败'));
  }

  function loadPaper(restore: boolean) {
    examApi.paper().run().then(d => {
      const qs = (d.items || []).map(q => ({ ...q, score: q.score_x100 != null ? q.score_x100 / 100 : (q.score ?? 0) }));
      setQuestions(qs);
      examApi.session().run().then(s => {
        setSession(s);
        setRemain(s.remaining_seconds ?? 0); remainRef.current = s.remaining_seconds ?? 0;
        if (s.answers) setAnswers(s.answers);
        if (restore) {
          const local = getExamLocal();
          if (local) { setAnswers((local as any).answers || s.answers || {}); setMarked(local.marked || {}); setIdx(local.idx || 0); }
        }
      }).catch(() => {});
      setStep('answering');
    }).catch((e: any) => setErr(e.message || '加载试卷失败'));
  }

  function startExam() {
    const attemptId = session?.attempt_id || session?.answer_sheet_public_id || getExamLocal()?.attemptId || '';
    setExamLocal({ examUlid: ulid, attemptId, account });
    loadPaper(false);
  }

  function saveProgress() {
    setExamLocal({ examUlid: ulid, attemptId: session?.attempt_id || session?.answer_sheet_public_id || '', account, marked, idx, answers });
  }

  function answer(q: ExamPaperQuestion, value: string[] | string) {
    const next = { ...answers, [q.item_public_id]: value };
    setAnswers(next);
    saveProgress();
    examApi.answer(q.item_public_id, value).run().catch((e: any) => {
      if (e.code === 40102) toast('该账号已在其他设备登录，请重新扫码');
    });
  }

  function doSubmit(type: 'manual' | 'timeout') {
    if (submittingRef.current) return;
    submittingRef.current = true;
    stopTimer(); setSubmitType(type); setStep('submitting');
    examApi.submit().run().then(() => {
      const local = getExamLocal();
      const attemptId = session?.attempt_id || session?.answer_sheet_public_id || local?.attemptId || '';
      setExamLocal({ examUlid: ulid, attemptId, account, ...(local || {}) });
      let tries = 0;
      const poll = () => {
        examApi.result().run().then(r => {
          setResult(r); setStep('result');
        }).catch(() => {
          if (tries++ < 10) setTimeout(poll, 1000);
          else { toast('成绩稍后可查'); setStep('result'); }
        });
      };
      setTimeout(poll, 300);
    }).catch((e: any) => {
      if (e.code === 40901) {
        examApi.result().run().then(r => { setResult(r); setStep('result'); }).catch(() => setStep('result'));
      } else { toast(e.message || '交卷失败'); setStep('answering'); }
    }).finally(() => { submittingRef.current = false; });
  }

  function setModeAndReload(next: 'mock' | 'live') {
    setApiMode(next); setMode(next); location.reload();
  }

  const answeredCount = questions.filter(q => isAnswered(q, answers[q.item_public_id])).length;
  const cur = questions[idx];

  return (
    <div className="exam-wrap">
      <div className="phone">
        <div className="ph-status"><span>9:41</span><span>考试模式</span></div>
        <div className="ph-body" id="phBody">
          {step === 'noexam' && <div className="pending">
            <div style={{ fontSize: 28, opacity: .4, marginBottom: 10 }}>▤</div>
            <div>{err || '当前没有进行中的考试'}</div>
            <div className="muted" style={{ fontSize: 12.5, marginTop: 8 }}>请通过二维码或 <code>#/e/{'{ULID}'}</code> 进入本场</div>
          </div>}
          {step === 'entry' && <div className="pending"><div className="spinner" /><div>正在定位考试…</div></div>}
          {step === 'login' && <div className="login-wrap">
            <div className="login-logo">考</div>
            <h2>考生登录</h2>
            <p className="sub">{entry?.session_name} · {entry?.exam_name || entry?.name}</p>
            <div className="field-lg"><label>账号</label><input value={account} onChange={e => setAccount(e.target.value)} placeholder="请输入账号" /></div>
            <div className="field-lg"><label>本场统一密码</label><input type="password" value={password} onChange={e => setPassword(e.target.value)} placeholder="请输入密码" /></div>
            <button className="btn btn-block" onClick={doLogin}>登录并进入考试</button>
            {err && <div className="err-line show">{err}</div>}
            <p className="muted" style={{ fontSize: 12, marginTop: 14, lineHeight: 1.7 }}>
              须知：{noticeItems[0] || '进入后请先阅读考试须知'}。账号只在本场有效，请勿与他人共用账号。
            </p>
          </div>}
          {step === 'notice' && <div>
            <div className="h5-head"><div className="t">{entry?.exam_name || entry?.name}</div><div className="s">{entry?.session_name} · {entry?.duration_minutes} 分钟 · 及格线 {entry?.pass_score} 分</div></div>
            <div className="notice">
              <h3>考试须知</h3>
              <ol>{noticeItems.map((t, i) => <li key={i}>{t}</li>)}</ol>
              <label className="checkline"><input type="checkbox" id="agree" checked={agreed} onChange={e => setAgreed(e.target.checked)} /><span>我已阅读并同意上述考试规则</span></label>
              <button className="btn btn-block" id="btnStart" disabled={!agreed} style={{ marginTop: 18 }} onClick={startExam}>开始答题</button>
            </div>
          </div>}
          {step === 'answering' && cur && <div>
            <div className="h5-head">
              <div className="t">{entry?.exam_name || entry?.name || session?.exam_name}</div><div className="s">{entry?.session_name || session?.session_name}{switches > 0 ? ` · 切屏 ${switches} 次` : ''}</div>
              <div className="timer-row">
                <span className={'timer' + (remain <= 300 ? ' low' : '')}>{fmtClock(remain)}</span>
                <span className="prog">已答 {answeredCount} / {questions.length} · 第 {idx + 1} 题</span>
              </div>
            </div>
            <div className="h5-pad">
              <span className={'q-type ' + (cur.type || cur.qtype)}>{TYPE_LABEL[(cur.type || cur.qtype) as keyof typeof TYPE_LABEL]} · {fmtScore(cur.score)} 分</span>
              <p className="q-stem">{cur.stem}</p>
              {(cur.type || cur.qtype) === 'essay'
                ? <>
                  <textarea placeholder="请在此作答，不超过 500 字" value={String(answers[cur.item_public_id] || '')} onChange={e => answer(cur, e.target.value)} />
                  <div className="muted" style={{ fontSize: 12, marginTop: 8 }}>主观题由阅卷人评分，交卷后先显示客观题得分。</div>
                </>
                : (cur.options || []).map(o => {
                  const val = answers[cur.item_public_id];
                  const on = Array.isArray(val) && val.includes(o.label || o.k || '');
                  return <div key={o.label || o.k} className={'opt' + ((cur.type || cur.qtype) === 'multiple' ? ' multi' : '') + (on ? ' on' : '')}
                    onClick={() => {
                      if ((cur.type || cur.qtype) === 'multiple') {
                        const curArr = Array.isArray(val) ? val.slice() : [];
                        const i = curArr.indexOf(o.label || o.k || '');
                        if (i >= 0) curArr.splice(i, 1); else curArr.push(o.label || o.k || '');
                        answer(cur, curArr);
                      } else answer(cur, [o.label || o.k || '']);
                    }}>
                    <span className="bx">✓</span><span><b style={{ marginRight: 6 }}>{o.label || o.k}</b>{o.content}</span>
                  </div>;
                })}
            </div>
          </div>}
          {step === 'submitting' && <div className="pending"><div className="spinner" />
            <div style={{ fontWeight: 600, fontSize: 15 }}>{submitType === 'timeout' ? '考试时间到，正在交卷…' : '正在提交答卷…'}</div>
            <div className="muted" style={{ fontSize: 13, marginTop: 8 }}>交卷成功后立即显示成绩单</div></div>}
          {step === 'saved' && <div className="pending">
            <div style={{ fontSize: 30, marginBottom: 12 }}>💾</div>
            <div style={{ fontWeight: 600, fontSize: 16 }}>进度已保存</div>
            <div className="muted" style={{ fontSize: 13, marginTop: 8, lineHeight: 1.8 }}>已答内容已保存到服务端。<br />关闭页面后可用同一账号重新进入继续作答，倒计时不会暂停。</div>
            <div style={{ padding: '22px 26px 0' }}>
              <button className="btn btn-block" onClick={() => { setStep('answering'); loadPaper(true); }}>继续答题</button>
              <button className="btn sec btn-block" style={{ marginTop: 10 }} onClick={() => { clearExamLocal(); setStep('login'); setAnswerReset(); }}>退出登录</button>
            </div>
          </div>}
          {step === 'result' && result && <ResultView result={result} passLine={entry?.pass_score || 60} onSwitch={() => { clearExamLocal(); setResult(null); setStep('login'); setAnswerReset(); }} />}
        </div>
        {step === 'answering' && <div className="ph-foot" id="phFoot">
          <button className="btn sec" style={{ flex: '0 0 auto' }} onClick={() => {
            setMarked(prev => ({ ...prev, [cur.item_public_id]: !prev[cur.item_public_id] }));
            saveProgress();
          }}>{marked[cur.item_public_id] ? '取消标记' : '标记'}</button>
          <button className="btn sec" style={{ flex: '0 0 auto' }} onClick={() => setStep('sheet')}>答题卡</button>
          <button className="btn" style={{ flex: 1 }} onClick={() => {
            if (idx === questions.length - 1) openSubmitModal(questions, answers, () => doSubmit('manual'), () => {});
            else { const next = idx + 1; setIdx(next); saveProgress(); }
          }}>{idx === questions.length - 1 ? '交卷' : '下一题'}</button>
        </div>}
        <div className="dev-corner">
          <button className="link" onClick={() => setShowMode(!showMode)}>{mode === 'mock' ? '演示' : '真实'}</button>
          {showMode && <div className="dev-menu">
            数据模式：{mode === 'mock' ? '演示数据' : '真实后端'}
            <button className="link" onClick={() => setModeAndReload(mode === 'mock' ? 'live' : 'mock')}>切换到{mode === 'mock' ? '真实后端' : '演示模式'}</button>
          </div>}
        </div>
      </div>
      <aside className="aside-note">
        <h4>考生端流程</h4>
        <ul>
          <li>扫码 / <code>#/e/{'{ULID}'}</code> 进入登录页</li>
          <li>账号 + 本场统一密码，登录页不展示名单</li>
          <li>阅读须知并勾选后开始计时</li>
          <li>答题卡支持未答 / 已答 / 标记与跳题</li>
          <li>交卷前二次确认未答数量</li>
          <li>二次进入直接看成绩单，不再出现答题界面</li>
        </ul>
      </aside>
      {step === 'sheet' && <SheetModal questions={questions} answers={answers} marked={marked} idx={idx} onClose={() => setStep('answering')}
        onJump={i => { setIdx(i); setStep('answering'); }}
        onSubmit={() => openSubmitModal(questions, answers, () => { setStep('answering'); doSubmit('manual'); }, () => setStep('answering'))}
        onSave={() => { saveProgress(); setStep('saved'); }} />}
    </div>
  );

  function setAnswerReset() { setAnswers({}); setMarked({}); setIdx(0); setQuestions([]); }
}

function isAnswered(_q: ExamPaperQuestion, a: string[] | string | undefined): boolean {
  if (a == null) return false;
  return Array.isArray(a) ? a.length > 0 : String(a).trim().length > 0;
}

function openSubmitModal(questions: ExamPaperQuestion[], answers: Record<string, string[] | string>, onConfirm: () => void, onCancel: () => void) {
  const layer = document.createElement('div');
  layer.className = 'overlay';
  const unanswered = questions.filter(q => !isAnswered(q, answers[q.item_public_id])).length;
  layer.innerHTML = `<div class="dialog"><h3>确认交卷？</h3>
    <p>${unanswered ? `还有 <b style="color:#d93a3a">${unanswered}</b> 题未作答。` : '所有题目均已作答。'}交卷后不可修改，也不能再次进入本场考试。</p>
    <div class="dialog-actions"><button class="btn sec" id="cancelSubmit" style="flex:1">继续答题</button>
    <button class="btn" id="confirmSubmit" style="flex:1">确认交卷</button></div></div>`;
  document.body.appendChild(layer);
  layer.querySelector('#cancelSubmit')!.addEventListener('click', () => { layer.remove(); onCancel(); });
  layer.querySelector('#confirmSubmit')!.addEventListener('click', () => { layer.remove(); onConfirm(); });
}

function SheetModal({ questions, answers, marked, idx, onClose, onJump, onSubmit, onSave }: {
  questions: ExamPaperQuestion[]; answers: Record<string, string[] | string>; marked: Record<string, boolean>; idx: number;
  onClose: () => void; onJump: (i: number) => void; onSubmit: () => void; onSave: () => void;
}) {
  return <div className="overlay" onMouseDown={e => { if (e.target === e.currentTarget) onClose(); }}>
    <div className="sheet-panel">
      <div className="sheet-head"><b>答题卡</b><button className="x-close" onClick={onClose}>×</button></div>
      <div className="muted" style={{ fontSize: 12, marginBottom: 12 }}>已答 {questions.filter(q => isAnswered(q, answers[q.item_public_id])).length} / {questions.length} · 橙色描边为标记题</div>
      <div className="sheet-grid">
        {questions.map((q, i) => {
          const cls = (isAnswered(q, answers[q.item_public_id]) ? 'done ' : '') + (marked[q.item_public_id] ? 'mark ' : '') + (i === idx ? 'cur' : '');
          return <button key={q.item_public_id} className={cls} onClick={() => onJump(i)}>{i + 1}</button>;
        })}
      </div>
      <button className="btn btn-block" style={{ marginTop: 16 }} onClick={onSubmit}>交卷</button>
      <button className="btn sec btn-block" style={{ marginTop: 8 }} onClick={onSave}>保存进度并退出</button>
    </div>
  </div>;
}

function ResultView({ result, passLine, onSwitch }: { result: ExamResultDTO; passLine: number; onSwitch: () => void }) {
  const pending = result.status === 'pending_grading';
  const failed = result.status === 'score_failed';
  const allowQuery = result.allow_query !== false;
  const total = result.total_score;
  const isPass = total != null && total >= passLine;
  let scoreBlock: React.ReactNode;
  if (!allowQuery) {
    scoreBlock = <div className="score-box"><div className="num" style={{ fontSize: 26 }}>已隐藏</div><div className="pass" style={{ color: 'var(--warn)' }}>管理员未开放成绩查询</div></div>;
  } else if (failed) {
    scoreBlock = <div className="score-box"><div className="num" style={{ fontSize: 24 }}>成绩处理中</div><div className="pass" style={{ color: 'var(--warn)' }}>请联系管理员</div></div>;
  } else if (pending || result.status === 'submitted') {
    scoreBlock = <div className="score-box"><div className="num" style={{ fontSize: 32 }}>{fmtScore(result.objective_score)}<small>分</small></div>
      <div className="pass" style={{ color: 'var(--warn)' }}>{result.status === 'submitted' ? '判分中，请稍候…' : '主观题待阅卷，暂不出总分'}</div></div>;
  } else {
    scoreBlock = <div className="score-box"><div className="num">{fmtScore(total)}<small>分</small></div>
      <div className={'pass ' + (isPass ? 'y' : 'n')}>{isPass ? '已达到及格线' : '未达到及格线'}（及格线 {fmtScore(result.pass_score ?? passLine)} 分）</div></div>;
  }
  return <div className="result">
    <div className={'ok-badge' + (pending || failed ? ' pending-badge' : '')}>{pending || failed ? '⏳' : '✓'}</div>
    <h2>{pending ? '已交卷，等待阅卷' : failed ? '成绩处理中' : '交卷成功'}</h2>
    <p className="who">{result.name} · {result.session_name}</p>
    {scoreBlock}
    <div className="reenter">本场考试已完成：以下为成绩单，再次进入不再显示答题界面。</div>
    <div className="kv">
      <div className="row"><span>姓名</span><b>{result.name}</b></div>
      <div className="row"><span>场次</span><b>{result.session_name}</b></div>
      <div className="row"><span>考试名称</span><b>{result.exam_name}</b></div>
      <div className="row"><span>分数</span><b>{!allowQuery ? '未开放查询' : total == null ? '待阅卷' : fmtScore(total) + ' 分'}</b></div>
      <div className="row"><span>考试时间</span><b>{result.submit_at}</b></div>
      <div className="row"><span>用时</span><b>{fmtDuration(result.duration_seconds || 0)}</b></div>
      <div className="row"><span>客观题 / 主观题</span><b>{!allowQuery ? '未开放查询' : `${fmtScore(result.objective_score)} / ${result.subjective_score == null ? '待阅卷' : fmtScore(result.subjective_score)}`}</b></div>
      <div className="row"><span>交卷方式</span><b>{result.submit_type}</b></div>
      <div className="row"><span>异常记录</span><b>{result.switches ? `切屏 ${result.switches} 次` : '无'}</b></div>
    </div>
    <p className="muted" style={{ fontSize: 12, textAlign: 'left', margin: '14px 0 0' }}>成绩已记录，如需成绩证明请联系培训管理员。</p>
    <div style={{ padding: '16px 0 0' }}><button className="btn sec btn-block" onClick={onSwitch}>换一个账号演示本场</button></div>
  </div>;
}
