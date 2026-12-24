<script lang="ts">
/**
 * 紧急 × 重要 四象限事项督办看板（CEOBuddy）。
 * 后端：Tauri 本地 sqlite（board.sqlite，应用数据目录）——事项 / 批示·汇报时间线 / 统计聚合 / 导出导入。
 * 无后端（浏览器预览或旧环境）时回落到 localStorage，保证可用。
 */
import {onMount, tick} from 'svelte';
import {api} from '../lib/api';
import {kernelChat} from '../lib/kernel';

type Quadrant = 'do' | 'schedule' | 'delegate' | 'eliminate';
type Status = 'pending' | 'active' | 'done' | 'hold';
type Entry = {id: number; itemId: string; kind: 'order' | 'report'; text: string; createdAt: number};
type Item = {id: string; title: string; quadrant: Quadrant; status: Status; position: number; createdAt: number; updatedAt: number; entries: Entry[]};
type Stats = {
 total: number; pending: number; active: number; done: number; hold: number;
 completionRate: number; avgOrderToReportMs: number | null; overdue: number; overdueDays: number; oldestOpenDays: number;
 byQuadrant: {do: number; schedule: number; delegate: number; eliminate: number};
};

const QUADRANTS: Array<{key: Quadrant; label: string; hint: string}> = [
 {key: 'do', label: '重要且紧急', hint: '立即处理'},
 {key: 'schedule', label: '重要不紧急', hint: '计划推进'},
 {key: 'delegate', label: '紧急不重要', hint: '委托 / 快速处理'},
 {key: 'eliminate', label: '不重要不紧急', hint: '删除 / 搁置'},
];
const STATUSES: Array<{key: Status; label: string}> = [
 {key: 'pending', label: '待批示'},
 {key: 'active', label: '进行中'},
 {key: 'done', label: '已完成'},
 {key: 'hold', label: '已搁置'},
];
const STORAGE_KEY = 'ceobuddy.board.v1';
const OVERDUE_DAYS = 7;

function seedItems(): Item[] {
 const now = Date.now();
 const base: Array<[string, string, Quadrant, Status, Array<['order' | 'report', string]>]> = [
  ['q1-ci', 'CI build-desktop 复验（run 51100394194 全绿）', 'do', 'done', [['report', '冒烟 STATUS={}：JSON.stringify(Promise) 所致，改表达式为 status().then(s=>JSON.stringify(s)) + awaitPromise；build-desktop 11 步全绿。']]],
  ['q2-exe', '独立 exe 产物同步与校验（SHA-512 一致）', 'do', 'done', [['report', '最新 CI 产物已落地并校验通过，dist 三件套同步更新。']]],
  ['q3-board', '桌面端改版：默认首页换成四象限督办界面', 'do', 'active', [['order', '采用 SAG Wiki 桌面版外壳，保留知识库/问答，只换默认主页。']]],
  ['q4-upstream', '上游漂移跟进（orca-lite / SAG-Wiki 版本）', 'schedule', 'active', []],
  ['q5-readme', 'README / 每日记忆同步', 'schedule', 'pending', []],
  ['q6-cleanup', '历史遗留临时目录清理（.tmp-laya-* / .tmp-crlf 等）', 'delegate', 'pending', []],
  ['q7-legacy', '.wt-rebase / D:/t/port-aibuddy 残留处理', 'eliminate', 'hold', []],
 ];
 return base.map(([id, title, quadrant, status, entries], index) => ({
  id, title, quadrant, status, position: index + 1, createdAt: now, updatedAt: now,
  entries: entries.map(([kind, text], entryIndex) => ({id: entryIndex + 1, itemId: id, kind, text, createdAt: now})),
 }));
}

let backend = false;
let items: Item[] = [];
let stats: Stats | null = null;
let loading = true;
// 「删除事项」两段式确认：避免误点直接删库。
let deleting = false;
let noticeKind: 'info' | 'error' = 'info';
let draftTitle = '';
let draftQuadrant: Quadrant = 'do';
let detailId = '';
let orderDraft = '';
let reportDraft = '';
let summaryOpen = false;
let copied = false;
let notice = '';

// 知识库联动：检索文档证据、AI 研判（依赖本地 SAG 服务，浏览器模式下不可用）。
type KbHit = {path: string; title: string; content: string};
type KbPage = {hits: Array<{candidate?: KbHit}>};
let kbQuery = '';
let kbResults: KbHit[] = [];
let kbBusy = false;
let aiBusy = false;
let kbSearched = false;

// AI 研判前置补信息与批示建议修正留痕（自训练进化）。
type MissingKey = 'goal' | 'progress' | 'stakeholder';
type MissingQuestion = {key: MissingKey; label: string; placeholder: string};
type EvolutionRecord = {id: string; itemId: string; itemTitle: string; at: number; original: string; edited: string};
const EVOLUTION_KEY = 'ceobuddy.opinion-evolution.v1';
let aiStage: 'idle' | 'asking' | 'running' = 'idle';
let missing: MissingQuestion[] = [];
let supplement: Record<string, string> = {};
let suggestion: {itemId: string; text: string} | null = null;
let evolution: EvolutionRecord[] = [];
let evolutionOpen = false;

const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

onMount(async () => {
 await loadEvolution();
 if (inTauri) {
  try {
   const list = await api<Item[]>('board_list');
   backend = true;
   if (!list.length) await seedBackend();
   await refresh();
   loading = false;
   return;
  } catch (error) {
   console.warn('看板后端不可用，回落本地存储：', error);
  }
 }
 backend = false;
 try {
  const raw = localStorage.getItem(STORAGE_KEY);
  items = raw ? JSON.parse(raw) : seedItems();
 } catch { items = seedItems(); }
 computeLocalStats();
 loading = false;
});

async function seedBackend() {
 for (const item of seedItems()) {
  await api('board_save', {input: {id: item.id, title: item.title, quadrant: item.quadrant, status: item.status, position: item.position}});
  for (const entry of item.entries) {
   await api('board_add_entry', {itemId: item.id, kind: entry.kind, text: entry.text});
  }
 }
}

async function refresh() {
 if (!backend) return;
 const [list, aggregate] = await Promise.all([
  api<Item[]>('board_list'),
  api<Stats>('board_stats', {overdueDays: OVERDUE_DAYS}),
 ]);
 items = list;
 stats = aggregate;
}

function persistLocal() {
 try { localStorage.setItem(STORAGE_KEY, JSON.stringify(items)); } catch { /* 忽略配额错误 */ }
 computeLocalStats();
}

function computeLocalStats() {
 const total = items.length;
 const done = items.filter(item => item.status === 'done').length;
 const cutoff = Date.now() - OVERDUE_DAYS * 24 * 60 * 60 * 1000;
 const open = items.filter(item => item.status === 'pending' || item.status === 'active');
 stats = {
  total,
  pending: items.filter(item => item.status === 'pending').length,
  active: items.filter(item => item.status === 'active').length,
  done,
  hold: items.filter(item => item.status === 'hold').length,
  completionRate: total ? done / total : 0,
  avgOrderToReportMs: null,
  overdue: open.filter(item => item.createdAt < cutoff).length,
  overdueDays: OVERDUE_DAYS,
  oldestOpenDays: open.length ? Math.floor(Math.max(...open.map(item => Date.now() - item.createdAt)) / 86400000) : 0,
  byQuadrant: {
   do: items.filter(item => item.quadrant === 'do').length,
   schedule: items.filter(item => item.quadrant === 'schedule').length,
   delegate: items.filter(item => item.quadrant === 'delegate').length,
   eliminate: items.filter(item => item.quadrant === 'eliminate').length,
  },
 };
}

function flash(message: string, kind: 'info' | 'error' = 'info') {
 notice = message;
 noticeKind = kind;
 setTimeout(() => { notice = ''; }, 1800);
}

/** 事项是否超期：未完成且创建超过 OVERDUE_DAYS 天。 */
function isOverdue(item: Item): boolean {
 if (item.status === 'done' || item.status === 'hold') return false;
 return Date.now() - item.createdAt > OVERDUE_DAYS * 24 * 60 * 60 * 1000;
}

/** 事项滞留天数（未完成才有意义）。 */
function idleDays(item: Item): number {
 return Math.floor((Date.now() - item.createdAt) / 86400000);
}

/** 相对时间：刚发生的动态显示「N 分钟前」，更早显示日期。 */
function relativeTime(value: number): string {
 if (!value) return '';
 const delta = Date.now() - value;
 if (delta < 60_000) return '刚刚';
 if (delta < 3_600_000) return `${Math.floor(delta / 60_000)} 分钟前`;
 if (delta < 86_400_000) return `${Math.floor(delta / 3_600_000)} 小时前`;
 return formatTime(value);
}

/** 校验失败时把输入框焦点交回给用户（空态「新增第一项」用）。 */
function focusComposer() {
 tick().then(() => document.querySelector<HTMLInputElement>('.board-compose input')?.focus());
}

async function addItem() {
 const title = draftTitle.trim();
 if (!title) return;
 if (backend) {
  const item = await api<Item>('board_save', {input: {id: `i${Date.now()}`, title, quadrant: draftQuadrant, status: 'pending'}});
  items = [item, ...items];
  await refresh();
 } else {
  items = [{id: `i${Date.now()}`, title, quadrant: draftQuadrant, status: 'pending', position: items.length + 1, createdAt: Date.now(), updatedAt: Date.now(), entries: []}, ...items];
  persistLocal();
 }
 draftTitle = '';
 flash('已新增事项');
}

/** 标题输入时只改本地状态，失焦（change）才写库——避免每敲一个字就全量刷新列表。 */
function onTitleInput(event: Event) {
 const item = items.find(candidate => candidate.id === detailId);
 if (!item) return;
 item.title = (event.currentTarget as HTMLInputElement).value;
 items = items;
}

async function saveTitle() {
 const item = items.find(candidate => candidate.id === detailId);
 if (!item || !item.title.trim()) return;
 item.updatedAt = Date.now();
 if (backend) {
  await api('board_save', {input: {id: item.id, title: item.title, quadrant: item.quadrant, status: item.status, position: item.position}});
  await refresh();
 } else {
  items = items;
  persistLocal();
 }
}

/** 批示 / 汇报输入：Enter 提交、Shift+Enter 换行、Esc 关闭详情；避开中文输入法组合态。 */
function entryKey(event: KeyboardEvent, kind: 'order' | 'report') {
 if (event.isComposing) return;
 if (event.key === 'Enter' && !event.shiftKey) {
  event.preventDefault();
  if (kind === 'order') void addOrder(); else void addEntry('report');
  return;
 }
 if (event.key === 'Escape') {
  event.preventDefault();
  detailId = '';
 }
}

async function update(patch: Partial<Item>) {
 const item = items.find(candidate => candidate.id === detailId);
 if (!item) return;
 Object.assign(item, patch, {updatedAt: Date.now()});
 if (backend) {
  await api('board_save', {input: {id: item.id, title: item.title, quadrant: item.quadrant, status: item.status, position: item.position}});
  await refresh();
 } else {
  items = items;
  persistLocal();
 }
}

async function removeItem() {
 // 两段式确认：第一次点击只进入待确认态，2.6 秒内再点才真删。
 if (!deleting) {
  deleting = true;
  setTimeout(() => { deleting = false; }, 2600);
  return;
 }
 deleting = false;
 if (backend) await api('board_delete', {id: detailId});
 items = items.filter(item => item.id !== detailId);
 detailId = '';
 if (backend) await refresh(); else persistLocal();
 flash('已删除事项');
}

async function addEntry(kind: 'order' | 'report', textOverride?: string) {
 const text = (textOverride ?? (kind === 'order' ? orderDraft : reportDraft)).trim();
 if (!text) return;
 const item = items.find(candidate => candidate.id === detailId);
 if (!item) return;
 if (backend) {
  const entry = await api<Entry>('board_add_entry', {itemId: item.id, kind, text});
  item.entries = [...item.entries, entry];
  await refresh();
 } else {
  item.entries = [...item.entries, {id: Date.now(), itemId: item.id, kind, text, createdAt: Date.now()}];
  items = items;
  persistLocal();
 }
 if (textOverride == null) { if (kind === 'order') orderDraft = ''; else reportDraft = ''; }
}

async function searchKb() {
 const current = detail;
 if (!current) return;
 const query = kbQuery.trim() || current.title;
 if (!query) return;
 kbBusy = true;
 try {
  const page = await api<KbPage>('search_quick', {id: 'board-kb-' + Date.now(), query, scope: [], page: 1});
  kbResults = (page.hits ?? []).map(hit => hit.candidate).filter((hit): hit is KbHit => !!hit);
  kbSearched = true;
 } catch (error) {
  flash(`检索失败：${error instanceof Error ? error.message : String(error)}`, 'error');
 } finally {
  kbBusy = false;
 }
}

/** 研判前需要向用户补齐的缺失信息（最多 3 条）。 */
function missingQuestions(item: Item): MissingQuestion[] {
 const questions: MissingQuestion[] = [];
 if (!item.entries.some(entry => entry.kind === 'order')) {
  questions.push({key: 'goal', label: '目标 / 背景', placeholder: '这件事要达成什么？为什么现在做？'});
 }
 if (!item.entries.some(entry => entry.kind === 'report')) {
  questions.push({key: 'progress', label: '当前进展 / 卡点', placeholder: '已经做到哪一步？卡在哪里？'});
 }
 const overdue = Date.now() - item.createdAt > OVERDUE_DAYS * 24 * 60 * 60 * 1000;
 const stale = item.status !== 'done' && Date.now() - item.updatedAt > 3 * 24 * 60 * 60 * 1000;
 if (overdue || stale) {
  questions.push({key: 'stakeholder', label: '相关方关切与时间底线', placeholder: '谁最关心结果？最晚什么时候要？'});
 }
 return questions.slice(0, 3);
}

/** 从内核回复里拆出「建议批示」行；正文保留，仅摘掉标记行。 */
function splitSuggestion(text: string): {body: string; suggestion: string} {
 const kept: string[] = [];
 let suggestion = '';
 for (const line of text.split(/\r?\n/)) {
  const marked = line.match(/【建议批示】[:：]?\s*(.*)$/);
  if (marked) { suggestion = marked[1].trim(); continue; }
  const plain = line.trim().match(/^建议批示[:：]\s*(.+)$/);
  if (plain) { suggestion = plain[1].trim(); continue; }
  kept.push(line);
 }
 return {body: kept.join('\n').trim(), suggestion};
}

/** 先检查缺失信息：有则先问，问完再研判（也可直接跳过）。 */
async function startAiDigest() {
 if (aiBusy || aiStage === 'running') return;
 const current = detail;
 if (!current) return;
 if (!inTauri) { flash('网页预览模式无法调用内核，请使用桌面版', 'error'); return; }
 missing = missingQuestions(current);
 supplement = {};
 aiStage = 'asking';
 if (!missing.length) await runDigest(false);
}

async function submitSupplement() { await runDigest(true); }

async function skipAsking() { await runDigest(false); }

async function runDigest(withSupplement: boolean) {
 const current = detail;
 if (!current) return;
 aiStage = 'running';
 let results = kbResults;
 if (!results.length) { await searchKb(); results = kbResults; }
 aiBusy = true;
 try {
  // 把事项上下文交给 ceobuddy 内核：路由选路 + 记忆注入 + pi 模型，由内核内部决定如何使用材料。
  const quadrant = QUADRANTS.find(entry => entry.key === current.quadrant);
  const orders = current.entries.filter(entry => entry.kind === 'order').slice(-3).map(entry => entry.text);
  const reports = current.entries.filter(entry => entry.kind === 'report').slice(-3).map(entry => entry.text);
  const material = results.slice(0, 5).map(hit => `- ${hit.title}：${hit.content.slice(0, 400)}`).join('\n');
  const extra = withSupplement
   ? missing.map(question => ({question, value: (supplement[question.key] ?? '').trim()})).filter(entry => entry.value)
   : [];
  const prompt = [
   '你是 CEOBuddy 总裁助理。请针对以下督办事项给出下一步研判：结论先行、可执行、简洁（200 字内）。',
   '在回答末尾另起一行给出可直接下达的批示建议，格式：【建议批示】<一句指令，不超过 40 字>。',
   `【事项】${current.title}`,
   `【象限】${quadrant?.label ?? current.quadrant}（${quadrant?.hint ?? ''}）`,
   `【状态】${statusLabel(current.status)}`,
   ...(orders.length ? [`【最近批示】\n${orders.map(text => `- ${text}`).join('\n')}`] : []),
   ...(reports.length ? [`【最近汇报】\n${reports.map(text => `- ${text}`).join('\n')}`] : []),
   ...(material ? [`【相关材料】\n${material}`] : []),
   ...(extra.length ? [`【补充信息】\n${extra.map(entry => `- ${entry.question.label}：${entry.value}`).join('\n')}`] : []),
   '只输出研判本身，不要复述以上字段。'
  ].join('\n');
  const reply = await kernelChat(prompt);
  if (reply.ok) {
   const parsed = splitSuggestion(reply.response.trim());
   if (parsed.body) {
    await addEntry('report', `【AI 研判 · 内核】${parsed.body}`);
    flash(reply.warning ? 'AI 研判已记为汇报（内核返回提示）' : 'AI 研判已记为汇报');
   } else {
    flash(reply.warning ?? '内核未给出可读回答');
   }
   if (parsed.suggestion) {
    suggestion = {itemId: current.id, text: parsed.suggestion};
    orderDraft = parsed.suggestion;
    flash('已填入 AI 批示建议，可修改后下达');
   }
  } else {
   flash(`AI 研判失败：${reply.error ?? '未知错误'}`, 'error');
  }
 } catch (error) {
  flash(`AI 研判失败：${error instanceof Error ? error.message : String(error)}`, 'error');
 } finally {
  aiBusy = false;
  aiStage = 'idle';
  missing = [];
  supplement = {};
 }
}

/** 下达批示：若改动过 AI 建议，先记一条修正样本（自训练进化留痕）。 */
async function addOrder() {
 const item = detail;
 const text = orderDraft.trim();
 if (!item || !text) return;
 if (suggestion && suggestion.itemId === item.id && text !== suggestion.text) {
  await recordEvolution(item, suggestion.text, text);
 }
 await addEntry('order');
 suggestion = null;
}

async function loadEvolution() {
 if (inTauri) {
  try {
   evolution = await api<EvolutionRecord[]>('board_evolution_list');
   return;
  } catch (error) {
   console.warn('修正记录读取失败：', error);
  }
 }
 try { evolution = JSON.parse(localStorage.getItem(EVOLUTION_KEY) ?? '[]') as EvolutionRecord[]; }
 catch { evolution = []; }
}

async function recordEvolution(item: Item, original: string, edited: string) {
 const record: EvolutionRecord = {
  id: `evo-${Date.now()}`,
  itemId: item.id,
  itemTitle: item.title,
  at: Date.now(),
  original,
  edited,
 };
 evolution = [record, ...evolution];
 if (inTauri) {
  try { await api('board_evolution_save', {record}); } catch (error) { console.warn('修正记录写入失败：', error); }
 } else {
  try { localStorage.setItem(EVOLUTION_KEY, JSON.stringify(evolution)); } catch { /* 忽略配额错误 */ }
 }
 flash('已修改 AI 建议，记为修正样本（自训练进化）');
}

async function clearEvolution() {
 evolution = [];
 if (inTauri) {
  try { await api('board_evolution_clear'); } catch (error) { console.warn('修正记录清空失败：', error); }
 } else {
  try { localStorage.removeItem(EVOLUTION_KEY); } catch { /* 忽略 */ }
 }
 flash('修正记录已清空');
}

async function attachEvidence(hit: KbHit) {
 await addEntry('report', `[${hit.title}](${hit.path}) ${hit.content.slice(0, 160)}`);
 flash('已挂为汇报证据');
}

async function removeEntry(entry: Entry) {
 if (backend) await api('board_delete_entry', {id: entry.id});
 const item = items.find(candidate => candidate.id === detailId);
 if (item) item.entries = item.entries.filter(candidate => candidate.id !== entry.id);
 items = items;
 if (backend) await refresh(); else persistLocal();
}

function lastEntry(item: Item): Entry | undefined {
 return item.entries[item.entries.length - 1];
}

function formatTime(value: number): string {
 if (!value) return '';
 const date = new Date(value);
 const pad = (part: number) => String(part).padStart(2, '0');
 return `${date.getMonth() + 1}-${date.getDate()} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function formatDuration(ms: number | null): string {
 if (ms == null) return '—';
 const hours = ms / 3600000;
 if (hours < 1) return `${Math.round(ms / 60000)} 分钟`;
 if (hours < 48) return `${hours.toFixed(1)} 小时`;
 return `${(hours / 24).toFixed(1)} 天`;
}

function statusLabel(status: Status): string {
 return STATUSES.find(entry => entry.key === status)?.label ?? status;
}

$: detail = items.find(item => item.id === detailId) ?? null;
$: summary = buildSummary();

function buildSummary(): string {
 const lines: string[] = ['CEOBuddy 事项督办汇总', ''];
 for (const quadrant of QUADRANTS) {
  const group = items.filter(item => item.quadrant === quadrant.key);
  lines.push(`【${quadrant.label}】`);
  if (!group.length) lines.push('  （暂无事项）');
  for (const item of group) {
   lines.push(`  • ${item.title} —— ${statusLabel(item.status)}`);
   const last = lastEntry(item);
   if (last) lines.push(`    最近${last.kind === 'order' ? '批示' : '汇报'}：${last.text}`);
  }
  lines.push('');
 }
 if (stats) {
  lines.push(`完成率 ${(stats.completionRate * 100).toFixed(0)}%（${stats.done}/${stats.total}） · 超期 ${stats.overdue} 项 · 最老未完成 ${stats.oldestOpenDays} 天`);
  if (stats.avgOrderToReportMs != null) lines.push(`平均批示→汇报耗时 ${formatDuration(stats.avgOrderToReportMs)}`);
 }
 return lines.join('\n').trim();
}

async function copyText(text: string): Promise<boolean> {
 try { await navigator.clipboard.writeText(text); return true; } catch { return false; }
}

async function copySummary() {
 const ok = await copyText(summary);
 copied = ok;
 if (ok) setTimeout(() => { copied = false; }, 1600);
 else summaryOpen = true;
 flash(ok ? '汇总已复制' : '复制失败，请手动选择文本');
}

async function exportBoard() {
 let payload = summary;
 if (backend) {
  try { payload = await api<string>('board_export'); } catch (error) { console.warn(error); }
 }
 const ok = await copyText(payload);
 flash(ok ? '看板数据已复制为 JSON' : '导出失败');
}

async function importBoard(event: Event) {
 const input = event.currentTarget as HTMLInputElement;
 const file = input.files?.[0];
 input.value = '';
 if (!file) return;
 const payload = await file.text();
 if (backend) {
  try {
   const count = await api<number>('board_import', {payload, replace: true});
   await refresh();
   flash(`已导入 ${count} 项事项`);
   return;
  } catch (error) {
   flash(`导入失败：${error instanceof Error ? error.message : String(error)}`, 'error');
   return;
  }
 }
 try {
  const parsed = JSON.parse(payload) as Item[];
  items = parsed.map((item, index) => ({...item, position: index + 1}));
  persistLocal();
  flash(`已导入 ${items.length} 项事项`);
 } catch (error) {
  flash(`导入失败：${error instanceof Error ? error.message : String(error)}`, 'error');
 }
}
</script>

<section class="board" aria-label="紧急重要事项督办">
 <header class="board-head">
  <div class="board-title">
   <h1>紧急 × 重要 · 事项督办</h1>
   <p>
    {items.length} 项 · 待批示 {stats?.pending ?? 0} · 进行中 {stats?.active ?? 0} · 已完成 {stats?.done ?? 0}
    {#if stats}<span class="dot">·</span>完成率 {(stats.completionRate * 100).toFixed(0)}%<span class="dot">·</span>超期 {stats.overdue} 项{/if}
    <span class="storage">{backend ? '后端数据库' : '本地缓存'}</span>
   </p>
   {#if stats && stats.total > 0}
    <div class="progress" role="img" aria-label={`完成率 ${(stats.completionRate * 100).toFixed(0)}%`}><span style={`width:${Math.min(100, Math.round(stats.completionRate * 100))}%`}></span></div>
   {/if}
  </div>
  <div class="board-actions">
   <div class="summary">
    <button type="button" class="summary-toggle" aria-expanded={summaryOpen} onclick={() => (summaryOpen = !summaryOpen)}>汇总汇报</button>
    {#if summaryOpen}<pre>{summary}</pre>{/if}
   </div>
   <button type="button" class="outline" onclick={copySummary}>{copied ? '已复制' : '复制汇总'}</button>
   <button type="button" class="outline" onclick={exportBoard}>导出</button>
   <label class="outline file-button">
    导入
    <input type="file" accept="application/json,.json" onchange={importBoard} />
   </label>
  </div>
 </header>

 {#if notice}<p class="board-notice" class:error={noticeKind === 'error'} role="status">{notice}</p>{/if}

 <form class="board-compose" onsubmit={(event) => {event.preventDefault(); void addItem();}}>
  <input aria-label="新事项" placeholder="新增事项：输入标题，回车创建…" bind:value={draftTitle} />
  <select aria-label="所属象限" bind:value={draftQuadrant}>
   {#each QUADRANTS as quadrant}
    <option value={quadrant.key}>{quadrant.label}</option>
   {/each}
  </select>
  <button type="submit" class="primary" disabled={!draftTitle.trim()}>＋ 新增</button>
 </form>

 {#if loading}
  <div class="board-state" role="status">
   <p class="state-title">正在载入督办数据…</p>
   <div class="skeleton-grid" aria-hidden="true">
    {#each QUADRANTS as quadrant}
     <div class="skeleton-quad"><span class="sk sk-head"></span><span class="sk"></span><span class="sk short"></span></div>
    {/each}
   </div>
  </div>
 {:else if !items.length}
  <div class="board-state">
   <p class="state-title">还没有事项</p>
   <p class="state-sub">四象限把「重要 × 紧急」分清楚：先新增一件事项，再下批示、跟汇报。</p>
   <div class="state-actions">
    <button type="button" class="primary" onclick={focusComposer}>＋ 新增第一项</button>
   </div>
   <ul class="state-legend">
    {#each QUADRANTS as quadrant}
     <li><strong>{quadrant.label}</strong><span>{quadrant.hint}</span></li>
    {/each}
   </ul>
  </div>
 {/if}

 <div class="board-body" class:has-detail={detail} class:hidden={loading || !items.length}>
  <div class="board-grid">
   {#each QUADRANTS as quadrant}
    {@const group = items.filter(item => item.quadrant === quadrant.key)}
    <section class="quad">
     <header class="quad-head">
      <span class="quad-label">{quadrant.label}</span>
      <span class="quad-hint">{quadrant.hint}</span>
      <span class="quad-count">{group.length}</span>
     </header>
     <div class="quad-list">
      {#each group as item (item.id)}
       {@const last = lastEntry(item)}
       <button type="button" class="card" class:active={item.id === detailId} onclick={() => { detailId = item.id; kbResults = []; kbSearched = false; aiStage = 'idle'; missing = []; supplement = {}; suggestion = null; }}>
        <span class="card-title">{item.title}</span>
        <span class="card-meta">
         <span class="chip status-{item.status}">{statusLabel(item.status)}</span>
         {#if isOverdue(item)}<span class="chip status-overdue" title={`已滞留 ${idleDays(item)} 天`}>超期 {idleDays(item)} 天</span>{/if}
         {#if last}<span class="card-last">{last.kind === 'order' ? '批' : '报'} · {relativeTime(last.createdAt)}</span>{/if}
         <span class="card-count" title={`${item.entries.length} 条批示 / 汇报`}>{item.entries.length}</span>
        </span>
       </button>
      {:else}
       <p class="quad-empty">新增事项会落在这里</p>
      {/each}
     </div>
    </section>
   {/each}
  </div>

  {#if detail}
   <aside class="detail" aria-label="事项详情">
    <div class="detail-head">
     <input class="detail-title" aria-label="事项标题" value={detail.title} oninput={onTitleInput} onchange={saveTitle} />
     <button type="button" class="icon-button" title="关闭" aria-label="关闭" onclick={() => (detailId = '')}>✕</button>
    </div>

    <div class="detail-row">
     <label class="field">
      <span>象限</span>
      <select value={detail.quadrant} onchange={(event) => update({quadrant: event.currentTarget.value as Quadrant})}>
       {#each QUADRANTS as quadrant}
        <option value={quadrant.key}>{quadrant.label}</option>
       {/each}
      </select>
     </label>
     <div class="field">
      <span>状态</span>
      <div class="status-row">
       {#each STATUSES as status}
        <button type="button" class="chip status-{status.key}" class:on={detail.status === status.key} onclick={() => update({status: status.key})}>{status.label}</button>
       {/each}
      </div>
     </div>
    </div>

    <div class="timeline">
     <h2>批示 / 汇报（{detail.entries.length}）</h2>
     {#each detail.entries.slice().reverse() as entry, index (entry.id + '-' + index)}
      <div class="timeline-entry {entry.kind}">
       <span class="timeline-kind">
        {entry.kind === 'order' ? '批示' : '汇报'}
        <button type="button" class="timeline-remove" title="删除该条" aria-label="删除该条" onclick={() => removeEntry(entry)}>✕</button>
       </span>
       <p>{entry.text}</p>
       <time>{formatTime(entry.createdAt)}</time>
      </div>
     {:else}
      <p class="timeline-empty">还没有记录：先下一条「批示」，再跟踪「汇报」。</p>
     {/each}
    </div>

     <div class="kb">
      <h2>知识库 · AI 研判（内核 pi+jev）</h2>
     <div class="kb-search">
      <input aria-label="知识库检索词" placeholder="检索与当前事项相关的文档证据…" value={kbQuery} oninput={(event) => (kbQuery = event.currentTarget.value)} />
      <button type="button" class="outline" disabled={kbBusy || aiBusy || !backend} onclick={searchKb}>{kbBusy ? '检索中…' : '检索证据'}</button>
      <button type="button" class="primary" disabled={aiBusy || kbBusy || aiStage === 'asking' || !inTauri} onclick={startAiDigest}>{aiBusy ? '内核处理中…' : aiStage === 'asking' ? '待补充信息…' : 'AI 研判'}</button>
     </div>
     {#if aiStage === 'asking'}
      <div class="ask">
       <h3>AI 研判前先补齐缺失信息</h3>
       {#each missing as question (question.key)}
        <label class="field">
         <span>{question.label}</span>
         <textarea rows="2" bind:value={supplement[question.key]} placeholder={question.placeholder}
       onkeydown={(event) => {if (event.isComposing) return; if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {event.preventDefault(); void submitSupplement();}}}></textarea>
        </label>
       {/each}
       <div class="ask-actions">
        <button type="button" class="primary" onclick={submitSupplement}>提交并研判</button>
        <button type="button" class="outline" onclick={skipAsking}>跳过，直接研判</button>
       </div>
      </div>
     {/if}
     {#if aiStage === 'running'}
      <p class="ai-running" role="status">正在检索证据并请内核研判，通常需要几十秒…</p>
     {/if}
     {#if kbResults.length}
      <ul class="kb-results">
       {#each kbResults as hit (hit.path)}
        <li>
         <button type="button" class="kb-attach" title={hit.path} onclick={() => attachEvidence(hit)}>
          {hit.title}<span>{hit.path}</span>
         </button>
         <p>{hit.content.slice(0, 140)}</p>
        </li>
       {/each}
      </ul>
     {:else if kbSearched}
      <p class="timeline-empty">知识库中没有相关材料。</p>
     {/if}
    </div>

    <div class="evolution">
     <div class="evo-head">
      <h2>修正记录 · 自训练进化（{evolution.length}）</h2>
      {#if evolution.length}
       <button type="button" class="icon-button" title="清空修正记录" aria-label="清空修正记录" onclick={clearEvolution}>✕</button>
      {/if}
     </div>
     {#if evolution.length}
      <ul class="evo-list">
       {#each evolution.slice(0, 5) as record (record.id)}
        <li>
         <strong>{record.itemTitle}</strong>
         <time>{formatTime(record.at)}</time>
         <p class="evo-original">原建议：{record.original}</p>
         <p class="evo-edited">改后下达：{record.edited}</p>
        </li>
       {/each}
      </ul>
      {#if evolution.length > 5}<p class="timeline-empty">仅显示最近 5 条，共 {evolution.length} 条。</p>{/if}
     {:else}
      <p class="timeline-empty">修改过 AI 批示建议并下达后，会在这里留下修正样本。</p>
     {/if}
    </div>

    <div class="composer">
     <label class="field">
      <span>批示（下一步修正的指令）</span>
      {#if suggestion && suggestion.itemId === detail.id}
       <em class="suggest-hint">来自 AI 建议，可直接改；改动将记为修正样本</em>
      {/if}
      <textarea rows="2" bind:value={orderDraft} placeholder="例：把启动警告去掉后重新打包（Enter 下达，Shift+Enter 换行）"
       onkeydown={(event) => entryKey(event, 'order')}></textarea>
     </label>
     <button type="button" class="primary" disabled={!orderDraft.trim()} onclick={addOrder}>下达批示</button>
    </div>
    <div class="composer">
     <label class="field">
      <span>汇报（本步执行结果 / 进展）</span>
      <textarea rows="2" bind:value={reportDraft} placeholder="例：已改构建脚本，警告消失（Enter 记录，Shift+Enter 换行）"
       onkeydown={(event) => entryKey(event, 'report')}></textarea>
     </label>
     <button type="button" class="outline" disabled={!reportDraft.trim()} onclick={() => addEntry('report')}>记录汇报</button>
    </div>

    <button type="button" class="danger-link" class:confirming={deleting} onclick={removeItem}>{deleting ? '再点一次确认删除' : '删除事项'}</button>
   </aside>
  {/if}
 </div>
</section>

<style>
 .board{display:flex;flex-direction:column;height:100%;min-height:0;box-sizing:border-box;padding:14px 20px 18px;gap:10px;background:var(--color-paper)}
 .board-head{display:flex;align-items:flex-end;justify-content:space-between;gap:16px;flex-wrap:wrap}
 .board-title h1{margin:0;font-size:19px;font-weight:600;letter-spacing:.2px}
 .board-title p{margin:4px 0 0;font-size:12px;color:var(--color-muted);display:flex;align-items:center;gap:6px;flex-wrap:wrap}
 .dot{opacity:.5}
 .storage{margin-left:auto;font-size:11px;color:var(--color-secondary);border:1px solid var(--color-rule);border-radius:var(--radius-pill);padding:2px 8px;background:var(--color-panel)}
 .board-actions{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
 .board-notice{margin:0;padding:6px 10px;font-size:12px;border-radius:var(--radius-md);background:var(--color-selected);color:var(--color-ink)}
 .board-compose{display:flex;gap:8px}
 .board-compose input{flex:1;min-width:0;padding:9px 12px;font:inherit;font-size:13px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper);color:var(--color-ink)}
 .board-compose select{padding:9px 10px;font:inherit;font-size:13px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper);color:var(--color-ink)}
 .board-body{flex:1;min-height:0;display:grid;grid-template-columns:minmax(0,1fr);gap:14px}
 .board-body.has-detail{grid-template-columns:minmax(0,1fr) 400px}
 .board-grid{display:grid;grid-template-columns:1fr 1fr;grid-template-rows:1fr 1fr;gap:12px;min-height:0;overflow:auto;padding-right:2px}
 .quad{display:flex;flex-direction:column;min-height:0;border:1px solid var(--color-rule);border-radius:var(--radius-lg);background:var(--color-panel);overflow:hidden}
 .quad-head{display:flex;align-items:center;gap:8px;padding:10px 12px;border-bottom:1px solid var(--color-rule);background:var(--color-sidebar)}
 .quad-label{font-size:13px;font-weight:600}
 .quad-hint{font-size:11px;color:var(--color-muted)}
 .quad-count{margin-left:auto;min-width:20px;text-align:center;font-size:11px;font-variant-numeric:tabular-nums;border-radius:var(--radius-pill);padding:2px 7px;background:var(--color-selected);color:var(--color-secondary)}
 .quad-list{flex:1;min-height:0;overflow:auto;padding:8px;display:flex;flex-direction:column;gap:6px}
 .quad-empty{margin:0;padding:14px 10px;text-align:center;font-size:12px;color:var(--color-muted)}
 .card{display:block;width:100%;text-align:left;padding:9px 10px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper);color:var(--color-ink);cursor:pointer;font:inherit}
 .card:hover{background:var(--color-hover)}
 .card.active{border-color:var(--color-accent);box-shadow:inset 0 0 0 1px var(--color-accent)}
 .card-title{display:block;font-size:12.5px;line-height:1.55;overflow-wrap:anywhere}
 .card-meta{display:flex;align-items:center;gap:8px;margin-top:6px}
 .card-last{font-size:11px;color:var(--color-muted);font-variant-numeric:tabular-nums}
 .chip{display:inline-flex;align-items:center;border-radius:var(--radius-pill);padding:2px 8px;font-size:11px;border:1px solid var(--color-rule);background:var(--color-paper);color:var(--color-secondary);cursor:default}
 button.chip{cursor:pointer}
 .chip.on{border-color:var(--color-accent);color:var(--color-accent);background:var(--color-selected)}
 .status-pending{background:#fff4d6;border-color:#ecd9a0;color:#7a5b12}
 .status-active{background:#e2efff;border-color:#bcd8f7;color:#1c5c9c}
 .status-done{background:#e4f5e9;border-color:#bfe6cc;color:#1c7a3d}
 .status-hold{background:#f0f0f0;border-color:#dcdcdc;color:#6c6c6c}
 .detail{display:flex;flex-direction:column;gap:12px;min-height:0;overflow:auto;border:1px solid var(--color-rule);border-radius:var(--radius-lg);background:var(--color-panel);padding:14px 16px}
 .detail-head{display:flex;align-items:center;gap:8px}
 .detail-title{flex:1;min-width:0;margin:0;padding:8px 10px;font:inherit;font-size:14px;font-weight:600;border:1px solid transparent;border-radius:var(--radius-md);background:transparent;color:var(--color-ink)}
 .detail-title:focus{border-color:var(--color-rule);background:var(--color-paper);outline:none}
 .detail-row{display:grid;grid-template-columns:150px minmax(0,1fr);gap:12px}
 .field{display:flex;flex-direction:column;gap:6px;font-size:12px;color:var(--color-secondary)}
 .field select,.field textarea{width:100%;box-sizing:border-box;margin:0;padding:8px 10px;font:inherit;font-size:12.5px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper);color:var(--color-ink);resize:vertical}
 .status-row{display:flex;flex-wrap:wrap;gap:6px}
 .timeline{display:flex;flex-direction:column;gap:8px;border-top:1px solid var(--color-rule);padding-top:12px}
 .timeline h2{margin:0 0 2px;font-size:13px}
 .timeline-entry{display:flex;flex-direction:column;gap:3px;padding:8px 10px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper)}
 .timeline-entry.order{border-left:3px solid #d97706}
 .timeline-entry.report{border-left:3px solid #2563eb}
 .timeline-kind{display:flex;align-items:center;gap:8px;font-size:11px;font-weight:600;color:var(--color-secondary)}
 .timeline-remove{margin-left:auto;padding:0 6px;border:0;background:none;color:var(--color-muted);cursor:pointer;font:inherit;font-size:11px}
 .timeline-remove:hover{color:var(--color-danger)}
 .timeline-entry p{margin:0;font-size:12.5px;line-height:1.7;overflow-wrap:anywhere;white-space:pre-wrap}
 .timeline-entry time{font-size:11px;color:var(--color-muted);font-variant-numeric:tabular-nums}
 .timeline-empty{margin:0;font-size:12px;color:var(--color-muted)}
.kb{border-top:1px solid var(--color-rule);padding-top:12px;display:flex;flex-direction:column;gap:8px}
.kb h2{margin:0;font-size:13px}
.kb-search{display:flex;gap:6px}
.kb-search input{flex:1;padding:7px 9px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper);color:var(--color-text);font:inherit;font-size:12.5px}
.kb-results{margin:0;padding:0;list-style:none;display:flex;flex-direction:column;gap:6px}
.kb-results li{display:flex;flex-direction:column;gap:2px;padding:7px 9px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper)}
.kb-attach{display:flex;flex-direction:column;gap:1px;padding:0;border:0;background:none;color:var(--color-text);cursor:pointer;font:inherit;font-size:12.5px;font-weight:600;text-align:left}
.kb-attach span{font-weight:400;font-size:11px;color:var(--color-muted);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.kb-attach:hover{color:var(--color-accent,#2563eb)}
.kb-results p{margin:0;font-size:12px;line-height:1.6;color:var(--color-secondary);overflow-wrap:anywhere}
.ask{padding:9px 10px;border:1px dashed var(--color-rule);border-radius:var(--radius-md);background:var(--color-selected);display:flex;flex-direction:column;gap:7px}
.ask h3{margin:0;font-size:12.5px}
.ask-actions{display:flex;gap:6px;justify-content:flex-end}
.evolution{border-top:1px solid var(--color-rule);padding-top:10px;display:flex;flex-direction:column;gap:6px}
.evo-head{display:flex;align-items:center;justify-content:space-between;gap:8px}
.evo-head h2{margin:0;font-size:13px}
.evo-list{margin:0;padding:0;list-style:none;display:flex;flex-direction:column;gap:6px}
.evo-list li{display:flex;flex-direction:column;gap:1px;padding:7px 9px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper)}
.evo-list strong{font-size:12.5px}
.evo-list time{font-size:11px;color:var(--color-muted)}
.evo-list p{margin:3px 0 0;font-size:12px;line-height:1.55;overflow-wrap:anywhere}
.evo-original{color:var(--color-muted);text-decoration:line-through}
.evo-edited{color:var(--color-ink)}
.suggest-hint{font-size:11px;font-style:normal;color:var(--color-accent,#2563eb)}
.composer{display:flex;flex-direction:column;gap:6px}
 .composer button{align-self:flex-end}
 .danger-link{margin-top:2px;padding:6px;border:0;background:none;color:var(--color-danger);font:inherit;font-size:12px;cursor:pointer;text-align:left}
 .summary{position:relative}
 .summary-toggle{cursor:pointer;font:inherit;font-size:12px;color:var(--color-secondary);padding:6px 10px;border:1px solid var(--color-rule);border-radius:var(--radius-pill);background:var(--color-paper)}
 .summary-toggle:hover{background:var(--color-hover)}
 .summary pre{position:absolute;right:0;top:calc(100% + 6px);z-index:20;width:min(560px,calc(100vw - 48px));max-height:60vh;overflow:auto;margin:0;padding:12px 14px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper);box-shadow:0 12px 40px var(--color-shadow);white-space:pre-wrap;overflow-wrap:anywhere;font:12px/1.7 var(--font-mono)}
 .outline{padding:7px 12px;font:inherit;font-size:12.5px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper);color:var(--color-ink);cursor:pointer;display:inline-flex;align-items:center}
 .outline:hover:not(:disabled){background:var(--color-hover)}
 .outline:disabled{opacity:.55;cursor:default}
 .file-button{position:relative;overflow:hidden}
 .file-button input{position:absolute;inset:0;opacity:0;cursor:pointer}
 .primary{padding:7px 14px;font:inherit;font-size:12.5px;border:1px solid var(--color-accent);border-radius:var(--radius-md);background:var(--color-accent);color:var(--color-accent-ink);cursor:pointer}
 .primary:hover:not(:disabled){filter:brightness(1.06)}
 .primary:disabled{opacity:.55;cursor:default}
 .icon-button{width:28px;height:28px;display:grid;place-items:center;padding:0;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper);color:var(--color-secondary);cursor:pointer;font:inherit;font-size:12px}
 .icon-button:hover{background:var(--color-hover)}
 .progress{height:4px;margin-top:8px;border-radius:var(--radius-pill);background:var(--color-selected);overflow:hidden}
 .progress span{display:block;height:100%;border-radius:inherit;background:var(--color-accent,#2563eb);transition:width .3s ease}
 .board-notice.error{background:#fdeaea;color:#a11a1a;border:1px solid #f3c2c2}
 .board-body.hidden{display:none}
 .board-state{flex:1;min-height:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:10px;padding:24px;text-align:center}
 .state-title{margin:0;font-size:16px;font-weight:600}
 .state-sub{margin:0;max-width:46ch;font-size:12.5px;line-height:1.7;color:var(--color-muted)}
 .state-actions{display:flex;gap:8px}
 .state-legend{list-style:none;margin:10px 0 0;padding:0;display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:8px;width:min(680px,100%)}
 .state-legend li{display:flex;flex-direction:column;gap:2px;padding:8px 10px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-panel)}
 .state-legend strong{font-size:12px}
 .state-legend span{font-size:11px;color:var(--color-muted)}
 .skeleton-grid{display:grid;grid-template-columns:1fr 1fr;gap:12px;width:100%;max-width:900px}
 .skeleton-quad{display:flex;flex-direction:column;gap:8px;padding:12px;border:1px solid var(--color-rule);border-radius:var(--radius-lg);background:var(--color-panel)}
 .sk{display:block;height:12px;border-radius:6px;background:linear-gradient(90deg,var(--color-selected) 25%,var(--color-hover) 37%,var(--color-selected) 63%);background-size:400% 100%;animation:sk-shimmer 1.3s ease-in-out infinite}
 .sk-head{width:40%}
 .sk.short{width:70%}
 @keyframes sk-shimmer{0%{background-position:100% 0}100%{background-position:0 0}}
 .status-overdue{background:#fdeaea;border-color:#f3c2c2;color:#a11a1a}
 .card-count{margin-left:auto;font-size:10.5px;font-variant-numeric:tabular-nums;color:var(--color-muted);border:1px solid var(--color-rule);border-radius:var(--radius-pill);padding:1px 6px}
 .ai-running{margin:0;font-size:12px;color:var(--color-secondary)}
 .danger-link.confirming{color:#fff;background:var(--color-danger);border-radius:var(--radius-md);text-align:center}
 .board :is(button,input,select,textarea):focus-visible{outline:2px solid var(--color-accent,#2563eb);outline-offset:1px}
 @media (prefers-reduced-motion:reduce){
  .progress span{transition:none}
  .sk{animation:none}
 }
 @media (max-width:980px){
  .board-grid{grid-template-columns:1fr;grid-template-rows:none}
  .board-body.has-detail{grid-template-columns:minmax(0,1fr)}
  .detail{position:sticky;bottom:0;max-height:60vh}
  .skeleton-grid{grid-template-columns:1fr}
 }
</style>
