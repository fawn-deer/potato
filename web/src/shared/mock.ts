// 演示数据服务：与原型 localStorage 键 exam_demo_db_v3 兼容，用于后端未连接时独立演示。
// 请求路径与真实接口一致，返回数据由本地状态模拟。
// @ts-nocheck
import type { Page } from './types';
import { setAdminSid, setCandSid } from './session';

const LS_KEY = 'exam_demo_db_v3';
const ALPHABET = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
let mockSidCounter = 0;

function ulid(): string {
  let t = Date.now(), time = '';
  for (let i = 0; i < 10; i++) { time = ALPHABET[t % 32] + time; t = Math.floor(t / 32); }
  let rand = '';
  for (let j = 0; j < 16; j++) rand += ALPHABET[Math.floor(Math.random() * 32)];
  return time + rand;
}
function uid(prefix: string): string { return prefix + '_' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6); }
function pad(n: number): string { return n < 10 ? '0' + n : '' + n; }
function nowStr(d = new Date()): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}
function localInput(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}
function dt(dayOffset: number, h: number, m: number): Date {
  const d = new Date(); d.setDate(d.getDate() + dayOffset); d.setHours(h, m, 0, 0); return d;
}
function fmt(n: number): number { return Math.round((Number(n) || 0) * 10) / 10; }

/** 演示题目选项。 */
interface Opt {
  /** 选项标识。 */
  k: string;
  /** 选项正文。 */
  content: string;
  /** 是否为正确答案。 */
  correct: boolean;
}
/** 演示题目。 */
interface Q {
  /** 题目标识。 */
  id: string;
  /** 所属题库标识。 */
  bankId: string;
  /** 题型。 */
  type: string;
  /** 题干。 */
  stem: string;
  /** 题目满分，单位：分。 */
  score: number;
  /** 难度。 */
  difficulty: string;
  /** 答案解析。 */
  analysis?: string;
  /** 选项列表。 */
  options: Opt[];
}
/** 演示卷面条目。 */
interface Part {
  /** 条目标识。 */
  id: string;
  /** 条目类型：fixed/random/adhoc。 */
  kind: string;
  /** 条目顺序。 */
  sort: number;
  /** 固定题引用的题目标识。 */
  qid?: string;
  /** 固定题分值，单位：分。 */
  score?: number;
  /** 随机规则题库标识。 */
  bankId?: string;
  /** 随机规则题型。 */
  type?: string;
  /** 随机规则难度。 */
  difficulty?: string;
  /** 随机规则抽取数量。 */
  count?: number;
  /** 随机规则每题分值，单位：分。 */
  perScore?: number;
  /** 固定题或自建题快照。 */
  question?: Q;
  /** 随机规则候选池。 */
  pool?: Q[];
}
/** 演示试卷。 */
interface Paper {
  /** 试卷标识。 */
  id: string;
  /** 试卷名称。 */
  name: string;
  /** 卷面条目。 */
  parts: Part[];
  /** 题目是否乱序。 */
  shuffleQuestions?: boolean;
  /** 选项是否乱序。 */
  shuffleOptions?: boolean;
}
/** 演示名单考生。 */
interface Candidate {
  /** 名单标识。 */
  id: string;
  /** 姓名。 */
  name: string;
  /** 账号。 */
  account: string;
  /** 部门。 */
  dept: string;
}
/** 演示答卷。 */
interface Sub {
  /** 考生账号。 */
  account: string;
  /** 考生姓名。 */
  name: string;
  /** 逐题作答，键为题目标识。 */
  answers: Record<string, string[] | string>;
  /** 客观题得分，单位：分。 */
  objective: number;
  /** 主观题得分，单位：分。 */
  subjective: number | null;
  /** 总分，单位：分。 */
  total: number | null;
  /** 答卷状态。 */
  status: string;
  /** 交卷时间。 */
  submitAt: string;
  /** 答题用时，单位：秒。 */
  durationSec: number;
  /** 交卷方式。 */
  submitType: string;
  /** 主观题得分，键为题目标识。 */
  essayScores: Record<string, number>;
  /** 切屏次数。 */
  switches?: number;
  /** 判分异常原因。 */
  scoreError?: string;
  /** 答卷对外 ULID。 */
  publicId?: string;
}
/** 演示考试。 */
interface Exam {
  /** 考试标识。 */
  id: string;
  /** 考试对外 ULID。 */
  ulid: string;
  /** 考试名称。 */
  name: string;
  /** 场次名称。 */
  session: string;
  /** 关联试卷标识。 */
  paperId: string;
  /** 最早进入时间。 */
  earliest: string;
  /** 最晚进入时间。 */
  latest: string;
  /** 时长，单位：分钟。 */
  duration: number;
  /** 及格线，单位：分。 */
  pass: number;
  /** 本场统一密码。 */
  password: string;
  /** 考试状态。 */
  status: string;
  /** 补充须知。 */
  notice: string;
  /** 本场名单。 */
  candidates: Candidate[];
  /** 答卷集合，键为考生账号。 */
  submissions: Record<string, Sub>;
  /** 冻结卷面快照。 */
  paperSnapshot?: Paper;
}
/** 演示数据库结构。 */
interface DBShape {
  /** 题库列表。 */
  banks: Array<{ id: string; name: string; desc: string }>;
  /** 题目列表。 */
  questions: Q[];
  /** 试卷列表。 */
  papers: Paper[];
  /** 考试列表。 */
  exams: Exam[];
  /** 系统设置。 */
  settings: { sysName: string; passScore: number; multiScore: string; allowQuery: boolean };
  /** 管理员列表。 */
  admins: Array<{ id: string; username: string; status: number; createdAt: string }>;
  /** 操作日志。 */
  logs: Array<{ at: string; operator: string; action: string; target: string }>;
}

function seed(): DBShape {
  const q: Q[] = [
    { id: 'q1', type: 'radio', stem: '依据《生产安全事故报告和调查处理条例》，较大事故是指造成多少人死亡的事故？', score: 20, difficulty: 'easy', analysis: '较大事故：3 人以上 10 人以下死亡。', options: [{ k: 'A', content: '1 人以上 2 人以下', correct: false }, { k: 'B', content: '3 人以上 10 人以下', correct: true }, { k: 'C', content: '10 人以上 30 人以下', correct: false }, { k: 'D', content: '30 人以上', correct: false }] },
    { id: 'q2', type: 'multiple', stem: '下列作业中，属于特种作业的有？', score: 30, difficulty: 'medium', analysis: '电工、焊接与热切割、高处作业均属特种作业。', options: [{ k: 'A', content: '电工作业', correct: true }, { k: 'B', content: '焊接与热切割作业', correct: true }, { k: 'C', content: '高处作业', correct: true }, { k: 'D', content: '办公文书处理', correct: false }] },
    { id: 'q3', type: 'judge', stem: '佩戴安全帽后可以不系下颚带，方便随时取下。', score: 10, difficulty: 'easy', analysis: '必须系紧下颚带。', options: [{ k: 'T', content: '正确', correct: false }, { k: 'F', content: '错误', correct: true }] },
    { id: 'q4', type: 'radio', stem: '发现初期火情时，第一优先的正确动作是？', score: 20, difficulty: 'easy', analysis: '先报警并组织疏散。', options: [{ k: 'A', content: '先拍照留证', correct: false }, { k: 'B', content: '报警并组织人员疏散', correct: true }, { k: 'C', content: '独自进入现场灭火', correct: false }, { k: 'D', content: '等待领导指示', correct: false }] },
    { id: 'q5', type: 'essay', stem: '简述进入受限空间作业前应完成的三项安全措施。', score: 20, difficulty: 'hard', analysis: '通风检测、作业许可、专人监护。', options: [] },
    { id: 'q6', type: 'radio', stem: '灭火器压力表指针指向哪个区域表示压力正常？', score: 20, difficulty: 'easy', analysis: '绿色区域为正常。', options: [{ k: 'A', content: '红色', correct: false }, { k: 'B', content: '黄色', correct: false }, { k: 'C', content: '绿色', correct: true }, { k: 'D', content: '黑色', correct: false }] },
    { id: 'q7', type: 'judge', stem: '动火作业前必须办理动火作业许可证。', score: 10, difficulty: 'easy', analysis: '属于动火作业基本要求。', options: [{ k: 'T', content: '正确', correct: true }, { k: 'F', content: '错误', correct: false }] },
    { id: 'q8', type: 'multiple', stem: '以下属于个人防护用品的有？', score: 20, difficulty: 'easy', analysis: '安全帽、防护手套、防护眼镜。', options: [{ k: 'A', content: '安全帽', correct: true }, { k: 'B', content: '防护手套', correct: true }, { k: 'C', content: '防护眼镜', correct: true }, { k: 'D', content: '办公椅', correct: false }] },
    { id: 'q9', type: 'essay', stem: '发生触电事故时，现场急救的首要步骤是什么？请说明理由。', score: 20, difficulty: 'medium', analysis: '先切断电源或用绝缘物脱离电源。', options: [] },
    { id: 'q10', type: 'radio', stem: '安全生产法规定，生产经营单位的主要负责人对本单位安全生产工作负什么责任？', score: 20, difficulty: 'medium', analysis: '全面负责。', options: [{ k: 'A', content: '部分责任', correct: false }, { k: 'B', content: '全面负责', correct: true }, { k: 'C', content: '连带责任', correct: false }, { k: 'D', content: '监督责任', correct: false }] },
  ];
  q.forEach((item, i) => { item.bankId = i < 6 ? 'b1' : (i < 8 ? 'b2' : 'b3'); });
  for (let ci = 1; ci <= 12; ci++) q.push({
    id: 'qb' + ci, bankId: 'b1', type: 'radio', score: 10,
    stem: `安全知识巩固练习（${ci}）：发现违章作业时应当如何处理？`, difficulty: ci % 3 === 0 ? 'medium' : 'easy',
    analysis: '应立即制止并报告。',
    options: [{ k: 'A', content: '立即制止并报告', correct: true }, { k: 'B', content: '视而不见', correct: false }, { k: 'C', content: '拍照后离开', correct: false }, { k: 'D', content: '等下班再说', correct: false }],
  });
  const banks = [
    { id: 'b1', name: '安全生产基础题库', desc: '通用安全知识、事故等级、防护用品' },
    { id: 'b2', name: '消防专项题库', desc: '消防器材、动火作业、应急疏散' },
    { id: 'b3', name: '新员工入职题库', desc: '入职应知应会、现场急救' },
    { id: 'b4', name: '危险化学品题库', desc: '危化品存储、使用与应急处置' },
    { id: 'b5', name: '职业健康题库', desc: '职业危害识别与防护' },
    { id: 'b6', name: '电气安全题库', desc: '用电安全与触电急救' },
    { id: 'b7', name: '有限空间作业题库', desc: '受限空间作业许可与监护' },
    { id: 'b8', name: '高处作业题库', desc: '高处作业防护与坠落预防' },
    { id: 'b9', name: '应急管理题库', desc: '预案演练与应急响应' },
  ];
  const fixedParts = (): Part[] => [
    { id: uid('pp'), kind: 'fixed', qid: 'q1', score: 20, sort: 1 },
    { id: uid('pp'), kind: 'fixed', qid: 'q2', score: 30, sort: 2 },
    { id: uid('pp'), kind: 'fixed', qid: 'q3', score: 10, sort: 3 },
    { id: uid('pp'), kind: 'fixed', qid: 'q4', score: 20, sort: 4 },
    { id: uid('pp'), kind: 'fixed', qid: 'q5', score: 20, sort: 5 },
  ];
  const papers: Paper[] = [
    { id: 'p1', name: '安全生产基础卷（固定）', parts: fixedParts() },
    { id: 'p2', name: '安全生产随机卷', parts: [
      { id: 'pr1', kind: 'random', bankId: '', type: 'radio', difficulty: '', count: 1, perScore: 20, sort: 1 },
      { id: 'pr2', kind: 'random', bankId: '', type: 'multiple', difficulty: '', count: 1, perScore: 30, sort: 2 },
      { id: 'pr3', kind: 'random', bankId: '', type: 'judge', difficulty: '', count: 1, perScore: 10, sort: 3 },
      { id: 'pr4', kind: 'random', bankId: '', type: 'essay', difficulty: '', count: 1, perScore: 20, sort: 4 },
      { id: 'pr5', kind: 'random', bankId: '', type: 'radio', difficulty: '', count: 1, perScore: 20, sort: 5 },
    ] },
  ];
  for (let pi = 3; pi <= 11; pi++) papers.push({ id: 'px' + pi, name: `专项练习卷 ${pi}`, parts: fixedParts() });

  const mkExam = (o: Partial<Exam>): Exam => ({
    id: uid('e'), ulid: ulid(), name: '', session: '', paperId: 'p1',
    earliest: localInput(new Date()), latest: localInput(new Date(Date.now() + 3600e3)),
    duration: 30, pass: 60, password: 'exam2026', status: 'draft', notice: '',
    candidates: [], submissions: {}, ...o,
  });
  const exams: Exam[] = [
    mkExam({ id: 'e1', name: '2026 年度安全生产培训考试', session: '第 3 场', paperId: 'p2', earliest: localInput(dt(0, 0, 0)), latest: localInput(dt(0, 23, 59)), duration: 30, status: 'ongoing', notice: '请独立完成，考试过程中请勿切换页面。', candidates: [
      { id: 'c1', name: '张伟', account: 'A001', dept: '生产部' }, { id: 'c2', name: '李娜', account: 'A002', dept: '安全部' }, { id: 'c3', name: '王强', account: 'A003', dept: '设备部' },
    ] }),
    mkExam({ id: 'e2', name: '2026 年度安全生产培训考试', session: '第 2 场', paperId: 'p1', earliest: localInput(dt(-1, 8, 0)), latest: localInput(dt(-1, 8, 40)), status: 'grading', notice: '请独立完成。', candidates: [
      { id: 'c4', name: '赵敏', account: 'B001', dept: '仓储部' }, { id: 'c5', name: '孙磊', account: 'B002', dept: '生产部' },
    ], submissions: {
      B001: { account: 'B001', name: '赵敏', answers: { q1: ['B'], q2: ['A', 'B'], q3: ['F'], q4: ['B'], q5: '先通风、再检测、后作业，并安排专人监护' }, objective: 60, subjective: null, total: null, status: 'pending_grading', submitAt: nowStr(dt(-1, 8, 36)), durationSec: 2160, submitType: '主动交卷', essayScores: {}, publicId: ulid() },
      B002: { account: 'B002', name: '孙磊', answers: { q1: ['B'], q2: ['A', 'B', 'C'], q3: ['F'], q4: ['B'], q5: '办理作业许可并做好监护' }, objective: 80, subjective: null, total: null, status: 'pending_grading', submitAt: nowStr(dt(-1, 8, 38)), durationSec: 2280, submitType: '主动交卷', essayScores: {}, publicId: ulid() },
    } }),
    mkExam({ id: 'e3', name: '新员工入职安全考核', session: '第 1 场', paperId: 'p1', earliest: localInput(dt(-7, 14, 0)), latest: localInput(dt(-7, 15, 0)), duration: 45, status: 'finished', notice: '入职考核。', candidates: [{ id: 'c6', name: '周杰', account: 'C001', dept: '新员工' }], submissions: {
      C001: { account: 'C001', name: '周杰', answers: { q1: ['B'], q2: ['A', 'B', 'C'], q3: ['F'], q4: ['B'], q5: '通风检测、作业许可、专人监护' }, objective: 80, subjective: 16, total: 96, status: 'graded', submitAt: nowStr(dt(-7, 14, 41)), durationSec: 2460, submitType: '主动交卷', essayScores: { q5: 16 }, publicId: ulid() },
    } }),
    mkExam({ id: 'e4', name: '消防应急预案专项测试', session: '第 1 场', paperId: 'p1', earliest: localInput(dt(6, 9, 0)), latest: localInput(dt(6, 10, 0)), duration: 40, status: 'draft', notice: '消防专项。' }),
  ];
  for (let xi = 2; xi <= 9; xi++) exams.push(mkExam({
    id: 'ex' + xi, name: xi % 2 === 0 ? '新员工入职安全考核' : '消防应急预案专项测试',
    session: `第 ${xi} 场`, earliest: localInput(dt(-20 - xi, 9, 0)), latest: localInput(dt(-20 - xi, 10, 0)), status: 'finished',
  }));
  return {
    banks, questions: q, papers, exams,
    settings: { sysName: '培训考试系统', passScore: 60, multiScore: 'no_partial', allowQuery: true },
    admins: [{ id: 'a1', username: 'admin', status: 1, createdAt: nowStr(dt(-30, 9, 0)) }, { id: 'a2', username: 'training', status: 1, createdAt: nowStr(dt(-12, 10, 0)) }],
    logs: [{ at: nowStr(dt(0, 9, 12)), operator: 'admin', action: '发布考试', target: '第 3 场' }, { at: nowStr(dt(0, 9, 10)), operator: 'admin', action: '导入名单', target: '第 3 场 · 3 人' }],
  };
}

let DB: DBShape = load();
save();
function load(): DBShape {
  try {
    const raw = localStorage.getItem(LS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as DBShape;
      if (parsed && Array.isArray(parsed.exams)) return parsed;
    }
  } catch { /* ignore */ }
  return seed();
}
function save(): void { try { localStorage.setItem(LS_KEY, JSON.stringify(DB)); } catch { /* ignore */ } }
export function resetMock(): void { try { localStorage.removeItem(LS_KEY); } catch { /* ignore */ } DB = seed(); save(); }

function addLog(action: string, target = ''): void {
  DB.logs.unshift({ at: nowStr(), operator: 'admin', action, target });
  if (DB.logs.length > 200) DB.logs.length = 200;
}
function getExam(id: string | number): Exam | undefined { return DB.exams.find(e => e.id === String(id)); }
function getPaper(id: string | number): Paper | undefined { return DB.papers.find(p => p.id === String(id)); }
function getQuestion(id: string | number): Q | undefined { return DB.questions.find(q => q.id === String(id)); }
function bankName(id: string): string { return DB.banks.find(b => b.id === id)?.name || '未分类'; }
function sortedParts(p?: Paper): Part[] { return p ? [...p.parts].sort((a, b) => (a.sort || 0) - (b.sort || 0)) : []; }
function partScore(pt: Part): number {
  if (pt.kind === 'fixed') return Number(pt.score || 0);
  if (pt.kind === 'adhoc') return Number(pt.question?.score || 0);
  return Number(pt.count || 0) * Number(pt.perScore || 0);
}
function paperTotal(p?: Paper): number { return sortedParts(p).reduce((s, pt) => s + partScore(pt), 0); }
function mulberry(seed: string): () => number {
  let a = 0;
  for (let i = 0; i < String(seed).length; i++) a = (a + String(seed).charCodeAt(i)) % 4294967296;
  return () => { a |= 0; a = a + 0x6D2B79F5 | 0; let t = Math.imul(a ^ a >>> 15, 1 | a); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
}
function seededShuffle<T>(arr: T[], seed: string): T[] {
  const rnd = mulberry(seed || 's'); const copy = arr.slice();
  for (let i = copy.length - 1; i > 0; i--) { const j = Math.floor(rnd() * (i + 1)); [copy[i], copy[j]] = [copy[j], copy[i]]; }
  return copy;
}
function snapshotQuestion(q?: Q): Q | undefined {
  return q ? JSON.parse(JSON.stringify(q)) : undefined;
}
function freezePaper(p?: Paper): Paper | undefined {
  if (!p) return undefined;
  const snap: Paper = JSON.parse(JSON.stringify(p));
  snap.parts.forEach(pt => {
    if (pt.kind === 'fixed') pt.question = snapshotQuestion(getQuestion(pt.qid || ''));
    else if (pt.kind === 'random') pt.pool = DB.questions.filter(q => {
      if (pt.bankId && q.bankId !== pt.bankId) return false;
      return q.type === pt.type && (!pt.difficulty || q.difficulty === pt.difficulty);
    }).map(q => snapshotQuestion(q)!);
  });
  return snap;
}
function examPaper(e: Exam): Paper | undefined {
  if (e.paperSnapshot) return e.paperSnapshot;
  if (e.status === 'draft') return getPaper(e.paperId);
  e.paperSnapshot = freezePaper(getPaper(e.paperId));
  return e.paperSnapshot;
}
function sampleRule(rule: Part, seed: string): Q[] {
  const pool = rule.pool ? rule.pool.slice() : DB.questions.filter(q => {
    if (rule.bankId && q.bankId !== rule.bankId) return false;
    return q.type === rule.type && (!rule.difficulty || q.difficulty === rule.difficulty);
  });
  const copy = seededShuffle(pool, (seed || 'demo') + '|' + rule.id);
  return copy.slice(0, Math.min(Number(rule.count) || 0, copy.length)).map(q => ({ ...q, score: Number(rule.perScore) }));
}
function buildQuestions(p: Paper | undefined, account: string): Q[] {
  const out: Q[] = [];
  sortedParts(p).forEach(pt => {
    if (pt.kind === 'fixed') {
      const q = pt.question || getQuestion(pt.qid || '');
      if (q) out.push({ ...q, score: Number(pt.score || q.score) });
    } else if (pt.kind === 'adhoc') {
      if (pt.question) out.push({ ...pt.question, options: (pt.question.options || []).slice() });
    } else if (pt.kind === 'random') {
      sampleRule(pt, account).forEach(q => out.push(q));
    }
  });
  if (p?.shuffleQuestions) {
    let arr = seededShuffle(out, (account || 'demo') + '|q');
    arr.forEach(q => { if (p.shuffleOptions && q.options?.length) q.options = seededShuffle(q.options, (account || 'demo') + '|' + q.id); });
    return arr;
  }
  if (p?.shuffleOptions) out.forEach(q => { if (q.options?.length) q.options = seededShuffle(q.options, (account || 'demo') + '|' + q.id); });
  return out;
}
function paperStat(p?: Paper): { counts: Record<string, number>; total: number } {
  const counts: Record<string, number> = { radio: 0, multiple: 0, judge: 0, essay: 0 };
  let total = 0;
  sortedParts(p).forEach(pt => {
    if (pt.kind === 'random') {
      const n = Number(pt.count) || 0;
      counts[pt.type || 'radio'] = (counts[pt.type || 'radio'] || 0) + n;
      total += n * Number(pt.perScore || 0);
      return;
    }
    const q = pt.kind === 'fixed' ? (pt.question || getQuestion(pt.qid || '')) : pt.question;
    if (!q) return;
    counts[q.type] = (counts[q.type] || 0) + 1;
    total += Number(pt.kind === 'fixed' ? pt.score || q.score : q.score);
  });
  return { counts, total };
}
function checkPaper(p?: Paper): { ok: boolean; issues: string[]; total: number } {
  const issues: string[] = [];
  if (!p?.parts?.length) issues.push('试卷还没有内容');
  sortedParts(p).forEach((pt, i) => {
    const no = `第 ${i + 1} 项`;
    if (pt.kind === 'fixed') {
      if (!getQuestion(pt.qid || '')) issues.push(`${no}：题目已被删除`);
      if (!(Number(pt.score) > 0)) issues.push(`${no}：分值必须大于 0`);
    } else if (pt.kind === 'adhoc') {
      const q = pt.question || {} as Q;
      if (!q.stem?.trim()) issues.push(`${no}：自定义题缺少题干`);
      if (!(Number(q.score) > 0)) issues.push(`${no}：自定义题分值必须大于 0`);
      if (q.type !== 'essay' && !(q.options || []).some(o => o.correct)) issues.push(`${no}：自定义题未设置正确答案`);
    } else if (pt.kind === 'random') {
      const pool = DB.questions.filter(q => {
        if (pt.bankId && q.bankId !== pt.bankId) return false;
        return q.type === pt.type && (!pt.difficulty || q.difficulty === pt.difficulty);
      });
      if (pool.length < (Number(pt.count) || 0)) issues.push(`${no}：${TYPE_LABEL[pt.type || 'radio']} 需要 ${pt.count} 道，题库仅 ${pool.length} 道`);
      if (!(Number(pt.perScore) > 0)) issues.push(`${no}：每题分值必须大于 0`);
    }
  });
  if (paperTotal(p) <= 0) issues.push('试卷总分为 0');
  return { ok: issues.length === 0, issues, total: paperTotal(p) };
}
const TYPE_LABEL: Record<string, string> = { radio: '单选题', multiple: '多选题', judge: '判断题', essay: '主观题' };
function buildNoticeItems(o: { duration: number; pass: number; stat: { counts: Record<string, number>; total: number }; multi: string; allowQuery: boolean; extra: string }): string[] {
  const c = o.stat.counts, qn = c.radio + c.multiple + c.judge + c.essay;
  const items: string[] = [];
  items.push(`本场考试时长 ${o.duration} 分钟，进入后立即计时，中途退出不暂停。`);
  items.push(`共 ${qn} 题，总分 ${fmt(o.stat.total)} 分，及格线 ${fmt(o.pass)} 分。`);
  const types: string[] = [];
  if (c.radio) types.push(`单选 ${c.radio} 题`);
  if (c.multiple) types.push(`多选 ${c.multiple} 题`);
  if (c.judge) types.push(`判断 ${c.judge} 题`);
  if (c.essay) types.push(`主观 ${c.essay} 题`);
  if (types.length) items.push('题型构成：' + types.join('、') + '。');
  if (c.multiple) items.push('多选题判分：' + (o.multi === 'partial' ? '少选得半分，错选不得分' : '少选、错选均不得分') + '。');
  if (c.essay) items.push('主观题由管理员人工阅卷，阅完才能看到最终总分。');
  items.push('系统会记录切屏行为，请勿切换页面。');
  items.push('交卷后不可再次作答，本场仅一次机会。');
  items.push(o.allowQuery ? '交卷后可立即查看本场成绩单。' : '本场不开放考生查分，成绩由管理员统一发布。');
  String(o.extra || '').split(/\r?\n/).forEach(line => { if (line.trim()) items.push(line.trim()); });
  return items;
}
function examNotice(e: Exam): string[] {
  return buildNoticeItems({ duration: e.duration, pass: e.pass, stat: paperStat(examPaper(e)), multi: DB.settings.multiScore, allowQuery: DB.settings.allowQuery, extra: e.notice });
}
function applyEssayScores(e: Exam, s: Sub): void {
  const qs = buildQuestions(examPaper(e), s.account).filter(q => q.type === 'essay');
  let subj = 0, done = true;
  qs.forEach(q => { const v = s.essayScores[q.id]; if (v == null) done = false; else subj += Number(v); });
  s.subjective = subj;
  s.total = s.objective + subj;
  s.status = done ? 'graded' : 'pending_grading';
  if (done && DB.exams.find(x => x.id === e.id)?.status === 'grading') {
    const allDone = Object.values(e.submissions).every(x => x.status === 'graded');
    if (allDone) e.status = 'finished';
  }
}
function examDto(e: Exam) {
  const submitted = Object.keys(e.submissions).length;
  const pending = Object.values(e.submissions).filter(s => s.status === 'pending_grading').length;
  return {
    id: e.id, public_id: e.ulid, ulid: e.ulid, name: e.name,
    session: e.session, session_name: e.session, paper_id: e.paperId, paperId: e.paperId,
    earliest: e.earliest, earliest_enter_at: e.earliest, latest: e.latest, latest_enter_at: e.latest,
    duration: e.duration, duration_minutes: e.duration, pass: e.pass, pass_score_x100: e.pass * 100,
    password: e.password, unified_password: e.password, notice: e.notice, status: e.status,
    candidate_count: e.candidates.length, submitted_count: submitted, pending_count: pending,
  };
}
function questionDto(q: Q) {
  return { ...q, bank_id: q.bankId, score: q.score, bankId: q.bankId };
}
function paperDto(p: Paper) {
  const chk = checkPaper(p);
  const referenced = DB.exams.some(e => e.paperId === p.id && e.status !== 'draft');
  return {
    id: p.id, name: p.name, parts: JSON.parse(JSON.stringify(p.parts)),
    shuffle_questions: !!p.shuffleQuestions, shuffleQuestions: !!p.shuffleQuestions,
    shuffle_options: !!p.shuffleOptions, shuffleOptions: !!p.shuffleOptions,
    total_score: paperTotal(p), validation_ok: chk.ok, validation_issue: chk.issues[0] || '', referenced,
  };
}
function sheetDto(e: Exam, s: Sub) {
  const items = buildQuestions(examPaper(e), s.account).map((q, i) => ({
    item_public_id: q.id, qid: q.id, type: q.type, stem: q.stem, score: q.score,
    answer: s.answers[q.id] ?? '', score_x100: null,
    objective_score: q.type === 'essay' ? null : ((s.answers[q.id] || []) as string[]).slice().sort().join(',') === q.options.filter(o => o.correct).map(o => o.k).sort().join(',') ? q.score : 0,
    options: q.options,
  }));
  return {
    account: s.account, name: s.name, objective_score: s.objective, subjective_score: s.subjective,
    total_score: s.total, status: s.status, submit_at: s.submitAt, duration_seconds: s.durationSec,
    submit_type: s.submitType, switches: s.switches || 0, score_error: s.scoreError,
    public_id: s.publicId || '', items,
  };
}
function paginate<T>(items: T[], page: number, size: number): Page<T> {
  const p = Math.max(1, Number(page) || 1), s = Math.max(1, Number(size) || 10);
  const total = items.length;
  return { items: items.slice((p - 1) * s, p * s), total, page: p, page_size: s };
}

// ---------- 考生端 mock 状态 ----------
/** 考生端单次考试运行时状态。 */
interface ExamRuntime {
  /** 考试对外 ULID。 */
  publicId: string;
  /** 考生账号。 */
  account: string;
  /** 考生会话标识。 */
  sid: string;
  /** 答卷对外 ULID。 */
  attemptId: string;
  /** 考试数据引用。 */
  exam: Exam;
  /** 抽题后的卷面题目。 */
  questions: Q[];
  /** 开考时间戳，单位：毫秒。 */
  startedAt: number;
  /** 逐题作答，键为作答项对外 ULID。 */
  answers: Record<string, string[] | string>;
  /** 标记状态，键为作答项对外 ULID。 */
  marked: Record<string, boolean>;
  /** 当前题号，从 0 开始。 */
  idx: number;
  /** 切屏次数。 */
  switches: number;
  /** 是否已交卷。 */
  submitted: boolean;
}
const runtimes = new Map<string, ExamRuntime>();

// ---------- 请求分发 ----------
/** 将请求路径拆分为段，并解析查询串到参数对象。 */
function parse(path: string, qb: Record<string, any>): string[] {
  const clean = path.replace(/^\/api\//, '').split('?')[0];
  const search = path.split('?')[1];
  if (search) {
    new URLSearchParams(search).forEach((val, key) => { if (qb[key] === undefined) qb[key] = val; });
  }
  return clean.split('/').filter(Boolean);
}

export async function mockRequest<T>(method: string, path: string, body: any): Promise<T> {
  const qb = (body || {}) as Record<string, any>;
  const seg = parse(path, qb);
  const ok = (data: any) => data as T;
  const fail = (code: number, message: string): never => { throw { code, message }; };
  await Promise.resolve();

  // ===== 管理端 =====
  if (seg[0] === 'admin') {
    if (seg[1] === 'auth' && seg[2] === 'login' && method === 'POST') {
      if (!qb.username || !qb.password) fail(40001, '账号与密码必填');
      const sid = 'adm_' + (++mockSidCounter) + '_' + uid('s');
      setAdminSid(sid);
      addLog('登录', qb.username);
      return ok({ sid, username: qb.username });
    }
    if (seg[1] === 'auth' && seg[2] === 'logout') return ok(null);
    if (seg[1] === 'me') return ok({ username: 'admin' });

    if (seg[1] === 'banks') {
      if (method === 'GET') {
        const page = Number(qb.page) || 1, size = Number(qb.page_size) || 8;
        const items = DB.banks.map(b => ({ id: b.id, name: b.name, desc: b.desc, question_count: DB.questions.filter(q => q.bankId === b.id).length }));
        return ok(paginate(items, page, size));
      }
      if (method === 'POST') {
        const bank = { id: uid('b'), name: qb.name || '新增题库', desc: qb.desc || '' };
        DB.banks.push(bank); save(); addLog('新建题库', bank.name); return ok(bank);
      }
      const bank = DB.banks.find(b => b.id === seg[2]);
      if (method === 'PUT' && bank) { Object.assign(bank, qb); save(); addLog('重命名题库', bank.name); return ok(bank); }
      if (method === 'DELETE' && bank) {
        const cnt = DB.questions.filter(q => q.bankId === bank.id).length;
        if (cnt) fail(40902, `题库下还有 ${cnt} 道题，不能删除`);
        DB.banks = DB.banks.filter(b => b.id !== bank.id); save(); addLog('删除题库', bank.name); return ok(null);
      }
    }

    if (seg[1] === 'questions') {
      if (seg[2] === 'import' && method === 'POST') {
        const bankId = qb.bank_id || 'b1';
        const samples: Q[] = [
          { id: uid('q'), bankId, type: 'radio', stem: '安全出口标志的底色应为？', score: 20, difficulty: 'easy', options: [{ k: 'A', content: '绿色', correct: true }, { k: 'B', content: '红色', correct: false }, { k: 'C', content: '黄色', correct: false }, { k: 'D', content: '蓝色', correct: false }] },
          { id: uid('q'), bankId, type: 'judge', stem: '灭火器应放置在明显且便于取用的位置。', score: 10, difficulty: 'easy', options: [{ k: 'T', content: '正确', correct: true }, { k: 'F', content: '错误', correct: false }] },
        ];
        let imported = 0, skipped = 0;
        samples.forEach(q => { if (DB.questions.some(x => x.stem === q.stem && x.bankId === bankId)) { skipped++; return; } DB.questions.push(q); imported++; });
        save(); addLog('导入题目', bankName(bankId)); return ok({ imported, skipped, details: [] });
      }
      if (method === 'GET') {
        const bankId = qb.bank_id, type = qb.type, kw = String(qb.kw || '').trim().toLowerCase();
        const list = DB.questions.filter(q => (!bankId || q.bankId === bankId) && (!type || q.type === type) && (!kw || q.stem.toLowerCase().includes(kw)));
        return ok(paginate(list.map(questionDto), Number(qb.page) || 1, Number(qb.page_size) || 10));
      }
      if (method === 'POST') {
        const q: Q = { id: uid('q'), bankId: qb.bankId || qb.bank_id || 'b1', type: qb.type, stem: qb.stem, score: Number(qb.score) || 0, difficulty: qb.difficulty, analysis: qb.analysis || '', options: qb.options || [] };
        DB.questions.push(q); save(); addLog('新增题目', q.stem.slice(0, 20)); return ok(questionDto(q));
      }
      const q = DB.questions.find(x => x.id === seg[2]);
      if (method === 'PUT' && q) { Object.assign(q, { bankId: qb.bankId || qb.bank_id || q.bankId, type: qb.type, stem: qb.stem, score: Number(qb.score), difficulty: qb.difficulty, analysis: qb.analysis, options: qb.options }); save(); addLog('编辑题目', q.stem.slice(0, 20)); return ok(questionDto(q)); }
      if (method === 'DELETE' && q) { DB.questions = DB.questions.filter(x => x.id !== q.id); save(); addLog('删除题目', q.stem.slice(0, 20)); return ok(null); }
    }

    if (seg[1] === 'papers') {
      if (method === 'GET' && !seg[2]) return ok(paginate(DB.papers.map(paperDto), Number(qb.page) || 1, Number(qb.page_size) || 10));
      if (method === 'POST') {
        const p: Paper = { id: uid('p'), name: qb.name || '未命名试卷', parts: qb.parts || [], shuffleQuestions: qb.shuffle_questions ?? qb.shuffleQuestions, shuffleOptions: qb.shuffle_options ?? qb.shuffleOptions };
        p.parts.forEach((pt, i) => { pt.sort = i + 1; pt.id = pt.id || uid('pt'); });
        DB.papers.unshift(p); save(); addLog('新增试卷', p.name); return ok(paperDto(p));
      }
      const p = getPaper(seg[2] || '');
      if (!p) fail(40401, '试卷不存在');
      if (seg[3] === 'copy' && method === 'POST') {
        const copy: Paper = JSON.parse(JSON.stringify(p));
        copy.id = uid('p'); copy.name = p.name + ' · 副本';
        copy.parts.forEach(pt => { pt.id = uid('pt'); });
        DB.papers.unshift(copy); save(); addLog('复制试卷', copy.name); return ok(paperDto(copy));
      }
      if (seg[3] === 'check' && method === 'POST') return ok(checkPaper(p));
      if (seg[3] === 'preview' && method === 'POST') return ok(previewPaper(p));
      if (method === 'GET') return ok(paperDto(p));
      if (method === 'PUT') {
        const locked = DB.exams.some(e => e.paperId === p.id && e.status !== 'draft');
        if (locked) fail(40902, '试卷已被非草稿考试引用，禁止编辑；请复制为新试卷');
        Object.assign(p, { name: qb.name ?? p.name, parts: qb.parts || p.parts, shuffleQuestions: qb.shuffle_questions ?? qb.shuffleQuestions, shuffleOptions: qb.shuffle_options ?? qb.shuffleOptions });
        p.parts.forEach((pt, i) => { pt.sort = i + 1; pt.id = pt.id || uid('pt'); });
        save(); addLog('编辑试卷', p.name); return ok(paperDto(p));
      }
      if (method === 'DELETE') {
        const used = DB.exams.filter(e => e.paperId === p.id);
        if (used.length) fail(40902, `该试卷已被 ${used.length} 场考试使用，不能删除`);
        DB.papers = DB.papers.filter(x => x.id !== p.id); save(); addLog('删除试卷', p.name); return ok(null);
      }
    }

    if (seg[1] === 'exams') {
      if (seg[2] === 'stats' && method === 'GET') {
        let people = 0, submitted = 0, pending = 0, graded = 0, passed = 0;
        DB.exams.forEach(e => {
          people += e.candidates.length;
          Object.values(e.submissions).forEach(s => {
            submitted++;
            if (s.status === 'pending_grading') pending++;
            if (s.status === 'graded') { graded++; if (s.total != null && s.total >= e.pass) passed++; }
          });
        });
        return ok({ people, submitted, pending, pass_rate: graded ? (passed / graded * 100) : null });
      }
      if (method === 'GET' && !seg[2]) {
        const kw = String(qb.kw || '').trim().toLowerCase();
        const list = DB.exams.filter(e => !kw || e.name.toLowerCase().includes(kw) || e.session.toLowerCase().includes(kw)).sort((a, b) => String(b.earliest).localeCompare(String(a.earliest)));
        return ok(paginate(list.map(examDto), Number(qb.page) || 1, Number(qb.page_size) || 10));
      }
      if (method === 'POST') {
        const e: Exam = {
          id: uid('e'), ulid: ulid(), name: qb.name || '', session: qb.session || qb.session_name || '',
          paperId: qb.paper_id || qb.paperId || 'p1', earliest: qb.earliest || qb.earliest_enter_at,
          latest: qb.latest || qb.latest_enter_at, duration: Number(qb.duration || qb.duration_minutes) || 30,
          pass: Number(qb.pass || qb.pass_score_x100) || 60, password: qb.password || qb.unified_password || 'exam2026',
          notice: qb.notice || '', status: 'draft', candidates: [], submissions: {},
        };
        DB.exams.unshift(e); save(); addLog('新增考试', e.name); return ok(examDto(e));
      }
      const e = getExam(seg[2] || '');
      if (!e) fail(40401, '考试不存在');
      const action = seg[3];
      if (action === 'publish' && method === 'POST') {
        if (!e.candidates.length) fail(42202, '请先导入本场名单再发布');
        const chk = checkPaper(getPaper(e.paperId));
        if (!chk.ok) fail(42201, '试卷校验未通过：' + chk.issues[0]);
        e.paperSnapshot = freezePaper(getPaper(e.paperId));
        e.status = 'ongoing'; save(); addLog('发布考试', e.session); return ok(examDto(e));
      }
      if (action === 'close' && method === 'POST') { e.status = 'finished'; save(); addLog('结束考试', e.session); return ok(examDto(e)); }
      if (action === 'qrcode' && method === 'GET') return ok({ url: '/e/' + e.ulid, public_id: e.ulid, password: e.password, name: e.name, session: e.session, duration: e.duration });
      if (action === 'preview' && method === 'GET') return ok(previewExam(e));
      if (action === 'candidates') {
        if (method === 'GET') return ok(e.candidates.map((c, i) => ({ ...c, has_sheet: !!e.submissions[c.account], sheet_status: e.submissions[c.account]?.status || '', attempts_used: i > 0 ? 0 : 0 })));
        if (method === 'POST') {
          const acc = String(qb.account || '').trim();
          if (!acc) fail(40001, '账号必填');
          if (e.candidates.some(c => c.account === acc)) fail(40901, '账号在本场已存在');
          const c: Candidate = { id: uid('c'), name: qb.name || '', account: acc, dept: qb.dept || '—' };
          e.candidates.push(c); save(); addLog('添加考生', c.name); return ok(c);
        }
        if (seg[4] === 'import' && method === 'POST') {
          const preset = [{ name: '陈静', account: 'A004', dept: '质检部' }, { name: '刘洋', account: 'A005', dept: '生产部' }, { name: '张伟', account: 'A001', dept: '生产部' }];
          let imported = 0, skipped = 0;
          preset.forEach(p => { if (e.candidates.some(c => c.account === p.account)) { skipped++; return; } e.candidates.push({ id: uid('c'), ...p }); imported++; });
          save(); addLog('导入名单', e.session); return ok({ imported, skipped });
        }
        if (seg[4] === 'copyable' && method === 'GET') {
          const series = DB.exams.filter(x => x.id !== e.id && x.name === e.name && x.earliest < e.earliest).sort((a, b) => String(b.earliest).localeCompare(String(a.earliest)));
          return ok(series.map(x => ({ id: x.id, session_name: x.session, earliest_enter_at: x.earliest, candidate_count: x.candidates.length, status: x.status })));
        }
        if (seg[4] === 'copy' && method === 'POST') {
          const src = getExam(qb.from_exam_id || qb.fromExamId || '');
          if (!src) fail(40401, '来源场次不存在');
          let imported = 0, skipped = 0;
          src.candidates.forEach(c => { if (e.candidates.some(x => x.account === c.account)) { skipped++; return; } e.candidates.push({ ...c, id: uid('c') }); imported++; });
          save(); addLog('复制名单', e.session); return ok({ imported, skipped });
        }
        if (seg[4] && seg[5] === 'retake' && method === 'POST') {
          const c = e.candidates.find(x => x.id === seg[4] || x.account === seg[4]);
          if (c) delete e.submissions[c.account];
          save(); addLog('开放补考', c?.name || ''); return ok(null);
        }
        if (seg[4] && method === 'DELETE') {
          const c = e.candidates.find(x => x.id === seg[4] || x.account === seg[4]);
          e.candidates = e.candidates.filter(x => x !== c); save(); addLog('移除考生', c?.name || ''); return ok(null);
        }
      }
      if (action === 'grading' && method === 'GET') {
        const mode = qb.mode || 'person';
        const subs = Object.values(e.submissions).sort((a, b) => String(b.submitAt).localeCompare(String(a.submitAt)));
        const pending = subs.filter(s => s.status === 'pending_grading').length, graded = subs.filter(s => s.status === 'graded').length;
        if (mode === 'question') {
          const groups = pendingQuestionGroups(e);
          return ok({ ...paginate(groups, Number(qb.page) || 1, Number(qb.page_size) || 10), questions: groups, summary: { pending, graded, total: subs.length } });
        }
        return ok({ ...paginate(subs.map(s => sheetDto(e, s)), Number(qb.page) || 1, Number(qb.page_size) || 10), summary: { pending, graded, total: subs.length } });
      }
      if (action === 'grading' && seg[4] === 'sheet' && method === 'POST') {
        const s = e.submissions[qb.account];
        if (!s) fail(40401, '答卷不存在');
        (qb.scores || []).forEach((x: any) => { s.essayScores[x.item_public_id] = Number(x.score); });
        applyEssayScores(e, s); save(); addLog('提交阅卷', s.name); return ok(null);
      }
      if (action === 'grading' && seg[4] === 'question' && method === 'POST') {
        (qb.scores || []).forEach((x: any) => {
          const s = e.submissions[x.account]; if (!s) return;
          s.essayScores[qb.question_id] = Number(x.score); applyEssayScores(e, s);
        });
        save(); addLog('批量阅卷', e.session); return ok(null);
      }
      if (action === 'sheets' && method === 'GET') {
        const s = e.submissions[seg[4]];
        if (!s) fail(40401, '答卷不存在');
        return ok(sheetDto(e, s));
      }
      if (action === 'results' && seg[4] === 'stats' && method === 'GET') {
        const graded = Object.values(e.submissions).filter(s => s.total != null).map(s => s.total as number);
        return ok({ graded: graded.length, passed: graded.filter(t => t >= e.pass).length, avg: graded.length ? fmt(graded.reduce((a, b) => a + b, 0) / graded.length) : 0, max: graded.length ? Math.max(...graded) : 0, min: graded.length ? Math.min(...graded) : 0, pending: Object.values(e.submissions).filter(s => s.status === 'pending_grading').length });
      }
      if (action === 'results' && seg[4] === 'question-stats' && method === 'GET') return ok(questionStats(e));
      if (action === 'results' && method === 'GET') {
        const kw = String(qb.kw || '').trim().toLowerCase(), pass = qb.pass || '';
        const all = Object.values(e.submissions).filter(s => s.status === 'pending_grading' || s.status === 'graded');
        const list = all.filter(s => {
          if (kw && !(s.name.toLowerCase().includes(kw) || s.account.toLowerCase().includes(kw))) return false;
          if (pass === 'pass' && !(s.total != null && s.total >= e.pass)) return false;
          if (pass === 'fail' && !(s.total != null && s.total < e.pass)) return false;
          if (pass === 'pending' && s.status !== 'pending_grading') return false;
          return true;
        }).sort((a, b) => String(b.submitAt).localeCompare(String(a.submitAt)));
        const graded = all.filter(s => s.total != null).map(s => s.total as number);
        const stats = {
          graded: graded.length, passed: graded.filter(t => t >= e.pass).length,
          avg: graded.length ? fmt(graded.reduce((a, b) => a + b, 0) / graded.length) : 0,
          max: graded.length ? Math.max(...graded) : 0, min: graded.length ? Math.min(...graded) : 0,
          pending: all.filter(s => s.status === 'pending_grading').length,
        };
        return ok({ ...paginate(list.map(s => ({ ...sheetDto(e, s), is_pass: s.total == null ? null : s.total >= e.pass, pass_score: e.pass })), Number(qb.page) || 1, Number(qb.page_size) || 10), stats });
      }
      if (method === 'GET') return ok(examDto(e));
      if (method === 'PUT') {
        if (qb.paper_id && String(qb.paper_id) !== e.paperId && e.status !== 'draft') fail(40901, '考试已开始，卷面已冻结，不能更换试卷');
        Object.assign(e, {
          name: qb.name ?? e.name, session: qb.session ?? qb.session_name ?? e.session,
          paperId: e.status === 'draft' ? (qb.paper_id || qb.paperId || e.paperId) : e.paperId,
          earliest: qb.earliest ?? qb.earliest_enter_at ?? e.earliest, latest: qb.latest ?? qb.latest_enter_at ?? e.latest,
          duration: Number(qb.duration ?? qb.duration_minutes ?? e.duration), pass: Number(qb.pass ?? qb.pass_score_x100 ?? e.pass),
          password: qb.password ?? qb.unified_password ?? e.password, notice: qb.notice ?? e.notice,
        });
        save(); addLog('编辑考试', e.name); return ok(examDto(e));
      }
      if (method === 'DELETE') {
        if (e.status !== 'draft') fail(40901, '仅草稿可删除');
        DB.exams = DB.exams.filter(x => x.id !== e.id); save(); addLog('删除考试', e.session); return ok(null);
      }
    }

    if (seg[1] === 'sheets' && seg[3] === 'rescore' && method === 'POST') {
      for (const e of DB.exams) for (const s of Object.values(e.submissions)) if (s.publicId === seg[2]) {
        delete s.scoreError; s.status = 'pending_grading'; save(); addLog('手动重判', s.name); return ok(null);
      }
      fail(40401, '答卷不存在');
    }
    if (seg[1] === 'settings') {
      if (method === 'GET') return ok({ ...DB.settings, sys_name: DB.settings.sysName, pass_score_x100: DB.settings.passScore * 100, multi_score_strategy: DB.settings.multiScore, allow_query: DB.settings.allowQuery });
      if (method === 'PUT') {
        Object.assign(DB.settings, {
          sysName: qb.sys_name ?? qb.sysName ?? DB.settings.sysName,
          passScore: Number(qb.pass_score_x100 ?? qb.passScore ?? DB.settings.passScore) / (String(qb.pass_score_x100 ?? '').length > 2 ? 100 : 1),
          multiScore: qb.multi_score_strategy ?? qb.multiScore ?? DB.settings.multiScore,
          allowQuery: qb.allow_query ?? qb.allowQuery ?? DB.settings.allowQuery,
        });
        save(); addLog('修改基础配置'); return ok({ ...DB.settings });
      }
    }
    if (seg[1] === 'admins') {
      if (method === 'GET') return ok(DB.admins.map(a => ({ ...a, created_at: a.createdAt })));
      if (method === 'POST') {
        if (DB.admins.some(a => a.username === qb.username)) fail(40901, '账号已存在');
        const a = { id: uid('a'), username: qb.username || 'operator', status: 1, createdAt: nowStr() };
        DB.admins.push(a); save(); addLog('新增管理员', a.username); return ok(a);
      }
      const a = DB.admins.find(x => x.id === seg[2]);
      if (method === 'PUT' && a) {
        if (qb.action === 'reset' || qb.password !== undefined) { save(); addLog('重置管理员密码', a.username); return ok({ temp_password: 'Ex' + Math.random().toString(36).slice(2, 8) + '#1' }); }
        a.status = qb.status ?? (a.status ? 0 : 1); save(); addLog(a.status ? '启用管理员' : '停用管理员', a.username); return ok(a);
      }
    }
    if (seg[1] === 'audit-logs' && method === 'GET') return ok(DB.logs.slice(0, 50));
    fail(40401, `未知管理端接口 ${method} ${path}`);
  }

  // ===== 考生端 =====
  if (seg[0] === 'exam') {
    if (seg[1] === 'entry' && method === 'GET') {
      const e = DB.exams.find(x => x.ulid === String(seg[2] || '').toUpperCase());
      if (!e) fail(40401, '考试链接不存在');
      return ok({ public_id: e.ulid, name: e.name, session_name: e.session, duration_minutes: e.duration, pass_score: e.pass, notice_items: examNotice(e), status: e.status });
    }
    if (seg[1] === 'login' && method === 'POST') {
      const e = DB.exams.find(x => x.ulid === String(qb.public_id || '').toUpperCase());
      if (!e) fail(40401, '考试链接不存在');
      if (e.status === 'finished' || e.status === 'ended') fail(40901, '本场考试已结束');
      const c = e.candidates.find(x => x.account === qb.account);
      if (!c) fail(40001, '该账号不在本场考试名单内');
      if (qb.password !== e.password) fail(40001, '密码错误，请确认本场统一密码');
      const sid = 'cand_' + uid('s');
      const attemptId = ulid();
      setCandSid(sid);
      const rt: ExamRuntime = { publicId: e.ulid, account: c.account, sid, attemptId, exam: e, questions: [], startedAt: 0, answers: {}, marked: {}, idx: 0, switches: 0, submitted: false };
      // 二次进入：已完成 → 直接返回成绩单
      const sub = e.submissions[c.account];
      if (sub && sub.status !== 'in_progress') {
        rt.submitted = true;
        runtimes.set(sid, rt);
        return ok(sessionDtoFrom(rt, true));
      }
      // 恢复未完成进度（按本地 attemptId 由前端传入）
      if (qb.attempt_id && sessionStorage.getItem('potato_runtime_' + qb.attempt_id)) {
        try {
          const restored = JSON.parse(sessionStorage.getItem('potato_runtime_' + qb.attempt_id)!);
          rt.attemptId = qb.attempt_id; rt.questions = restored.questions; rt.startedAt = restored.startedAt;
          rt.answers = restored.answers; rt.marked = restored.marked || {}; rt.idx = restored.idx || 0;
        } catch { /* ignore */ }
      }
      runtimes.set(sid, rt);
      return ok(sessionDtoFrom(rt, false));
    }
    const rt = currentRuntime();
    if (!rt) fail(40101, '会话失效，请重新扫码登录');
    if (seg[1] === 'session' && method === 'GET') return ok(sessionDtoFrom(rt, rt.submitted || !!rt.exam.submissions[rt.account]));
    if (seg[1] === 'paper' && method === 'GET') {
      if (!rt.questions.length) {
        rt.questions = buildQuestions(examPaper(rt.exam), rt.account);
        rt.startedAt = Date.now();
        persistRuntime(rt);
      }
      return ok(rt.questions.map((q, i) => ({
        item_public_id: q.id, public_id: q.id, qtype: q.type, type: q.type,
        stem: q.stem, options: q.options, score: q.score, full_score: q.score,
        answer: rt.answers[q.id] || '', marked: !!rt.marked[q.id], index: i,
      })));
    }
    if (seg[1] === 'answers' && method === 'PUT') {
      const item = rt.questions.find(q => q.id === seg[2]);
      if (!item) fail(40401, '题目不存在');
      rt.answers[seg[2]] = qb.answer;
      persistRuntime(rt);
      return ok({ remaining_seconds: remaining(rt) });
    }
    if (seg[1] === 'events' && method === 'POST') {
      if (qb.type === 'switch') rt.switches += 1;
      persistRuntime(rt);
      return ok(null);
    }
    if (seg[1] === 'submit' && method === 'POST') {
      if (rt.submitted) return ok({ submitted: true });
      rt.submitted = true;
      const e = rt.exam, c = e.candidates.find(x => x.account === rt.account)!;
      let objective = 0;
      rt.questions.forEach(q => {
        if (q.type === 'essay') return;
        const ans = (rt.answers[q.id] || []) as string[];
        const mine = ans.slice().sort().join(',');
        const right = q.options.filter(o => o.correct).map(o => o.k).sort().join(',');
        if (mine && mine === right) objective += q.score;
      });
      const hasEssay = rt.questions.some(q => q.type === 'essay');
      const sub: Sub = {
        account: c.account, name: c.name, answers: rt.answers, objective,
        subjective: null, total: hasEssay ? null : objective,
        status: hasEssay ? 'pending_grading' : 'graded',
        submitAt: nowStr(), durationSec: Math.max(1, Math.round((Date.now() - rt.startedAt) / 1000)),
        submitType: qb.type === 'timeout' ? '超时自动交卷' : '主动交卷', essayScores: {},
        switches: rt.switches, publicId: rt.attemptId,
      };
      e.submissions[c.account] = sub; save(); addLog('考生交卷', e.session + ' · ' + c.name);
      return ok({ submitted: true });
    }
    if (seg[1] === 'result' && method === 'GET') {
      const e = rt.exam, sub = e.submissions[rt.account];
      if (!sub) fail(40901, '尚未交卷');
      return ok({
        name: sub.name, session_name: e.session, exam_name: e.name, status: sub.status,
        total_score: sub.total, objective_score: sub.objective, subjective_score: sub.subjective,
        pass_score: e.pass, is_pass: sub.total == null ? undefined : sub.total >= e.pass,
        submit_at: sub.submitAt, duration_seconds: sub.durationSec, submit_type: sub.submitType,
        switches: sub.switches || 0, allow_query: DB.settings.allowQuery,
        score_error: sub.scoreError,
      });
    }
    fail(40401, `未知考生端接口 ${method} ${path}`);
  }
  fail(40401, `未知接口 ${method} ${path}`);
}

function currentRuntime(): ExamRuntime | undefined {
  const sid = sessionStorage.getItem('potato_exam_sid');
  return sid ? runtimes.get(sid) : undefined;
}
function sessionDtoFrom(rt: ExamRuntime, finished: boolean) {
  const e = rt.exam;
  return {
    public_id: e.ulid, account: rt.account, name: e.candidates.find(c => c.account === rt.account)?.name || rt.account,
    exam_name: e.name, session_name: e.session, duration_minutes: e.duration,
    remaining_seconds: remaining(rt), finished, answer_sheet_public_id: rt.attemptId,
    status: e.submissions[rt.account]?.status, switches: rt.switches, allow_query: DB.settings.allowQuery,
  };
}
function remaining(rt: ExamRuntime): number {
  if (!rt.startedAt) return rt.exam.duration * 60;
  return Math.max(0, rt.exam.duration * 60 - Math.floor((Date.now() - rt.startedAt) / 1000));
}
function persistRuntime(rt: ExamRuntime): void {
  try {
    sessionStorage.setItem('potato_runtime_' + rt.attemptId, JSON.stringify({
      questions: rt.questions, startedAt: rt.startedAt, answers: rt.answers, marked: rt.marked, idx: rt.idx,
    }));
  } catch { /* ignore */ }
}
function pendingQuestionGroups(e: Exam) {
  const groups: Array<{ question_id: string; stem: string; full_score: number; pending_count: number; items: Array<{ account: string; name: string; answer: string; item_public_id: string }> }> = [];
  Object.values(e.submissions).filter(s => s.status === 'pending_grading').forEach(s => {
    buildQuestions(examPaper(e), s.account).filter(q => q.type === 'essay').forEach(q => {
      if (s.essayScores[q.id] != null) return;
      let g = groups.find(x => x.question_id === q.id);
      if (!g) { g = { question_id: q.id, stem: q.stem, full_score: q.score, pending_count: 0, items: [] }; groups.push(g); }
      g.pending_count++; g.items.push({ account: s.account, name: s.name, answer: String(s.answers[q.id] || ''), item_public_id: q.id });
    });
  });
  return groups;
}
function questionStats(e: Exam) {
  const map = new Map<string, { stem: string; type: string; attempts: number; correct: number }>();
  Object.values(e.submissions).forEach(s => {
    buildQuestions(examPaper(e), s.account).forEach(q => {
      const a = s.answers[q.id];
      if (a == null || (Array.isArray(a) ? a.length === 0 : !String(a).trim())) return;
      const rec = map.get(q.id) || { stem: q.stem, type: q.type, attempts: 0, correct: 0 };
      rec.attempts++;
      if (q.type !== 'essay') {
        const mine = (a as string[]).slice().sort().join(',');
        const right = q.options.filter(o => o.correct).map(o => o.k).sort().join(',');
        if (mine === right) rec.correct++;
      }
      map.set(q.id, rec);
    });
  });
  return Array.from(map.values()).sort((a, b) => b.attempts - a.attempts).slice(0, 12).map(x => ({ ...x, rate: x.type === 'essay' ? '—' : (x.attempts ? Math.round(x.correct / x.attempts * 100) + '%' : '—') }));
}
function previewExam(e: Exam) {
  const p = examPaper(e);
  const counts: Record<string, number> = { radio: 0, multiple: 0, judge: 0, essay: 0 };
  let total = 0, seq = 0;
  const parts = sortedParts(p).map(pt => {
    if (pt.kind === 'random') {
      const n = Number(pt.count) || 0;
      const start = seq + 1, end = seq + n; seq = end;
      counts[pt.type || 'radio'] = (counts[pt.type || 'radio'] || 0) + n;
      total += n * Number(pt.perScore || 0);
      return { kind: 'random', display: `${start}${n > 1 ? '–' + end : ''}`, type: pt.type, count: n, per_score: pt.perScore, bank_name: pt.bankId ? bankName(pt.bankId) : '全部题库', difficulty: pt.difficulty || '', pool_size: (pt.pool || []).length };
    }
    const q = pt.kind === 'fixed' ? (pt.question || getQuestion(pt.qid || '')) : pt.question;
    if (!q) return null;
    seq++; counts[q.type] = (counts[q.type] || 0) + 1;
    total += Number(pt.kind === 'fixed' ? pt.score || q.score : q.score);
    return { kind: q.type === 'essay' ? 'essay' : 'fixed', display: String(seq), type: q.type, stem: q.stem, score: Number(pt.kind === 'fixed' ? pt.score || q.score : q.score), options: q.options.map(o => ({ k: o.k, content: o.content })) };
  }).filter(Boolean);
  return { session: e.session, duration: e.duration, pass: e.pass, total, counts, parts };
}
function previewPaper(p: Paper) {
  return buildQuestions(p, 'preview').map((q, i) => ({ index: i + 1, type: q.type, stem: q.stem, score: q.score, options: q.options.map(o => ({ k: o.k, content: o.content })) }));
}
