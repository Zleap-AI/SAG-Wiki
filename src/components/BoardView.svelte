<script lang="ts">
/**
 * 紧急 × 重要 四象限事项督办看板（CEOBuddy）。
 * 后端：Tauri 本地 sqlite（board.sqlite，应用数据目录）——事项 / 批示·汇报时间线 / 统计聚合 / 导出导入。
 * 无后端（浏览器预览或旧环境）时回落到 localStorage，保证可用。
 */
import {onMount} from 'svelte';
import {api} from '../lib/api';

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

const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

onMount(async () => {
 if (inTauri) {
  try {
   const list = await api<Item[]>('board_list');
   backend = true;
   if (!list.length) await seedBackend();
   await refresh();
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

function flash(message: string) {
 notice = message;
 setTimeout(() => { notice = ''; }, 1800);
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
 if (backend) await api('board_delete', {id: detailId});
 items = items.filter(item => item.id !== detailId);
 detailId = '';
 if (backend) await refresh(); else persistLocal();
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
  flash(`检索失败：${error instanceof Error ? error.message : String(error)}`);
 } finally {
  kbBusy = false;
 }
}

async function aiDigest() {
 if (aiBusy) return;
 const current = detail;
 if (!current) return;
 let results = kbResults;
 if (!results.length) { await searchKb(); results = kbResults; }
 if (!results.length) { flash('知识库中没有可作为依据的材料'); return; }
 aiBusy = true;
 try {
  const output = await api<{model: string; text: string}>('summarize_search', {
   id: 'board-ai-' + Date.now(),
   question: `事项「${current.title}」的下一步应该是什么？请结合材料给出简要研判。`,
   results,
  });
  await addEntry('report', `【AI 研判 · ${output.model}】${output.text}`);
  flash('AI 研判已记为汇报');
 } catch (error) {
  flash(`AI 研判失败：${error instanceof Error ? error.message : String(error)}`);
 } finally {
  aiBusy = false;
 }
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
   flash(`导入失败：${error instanceof Error ? error.message : String(error)}`);
   return;
  }
 }
 try {
  const parsed = JSON.parse(payload) as Item[];
  items = parsed.map((item, index) => ({...item, position: index + 1}));
  persistLocal();
  flash(`已导入 ${items.length} 项事项`);
 } catch (error) {
  flash(`导入失败：${error instanceof Error ? error.message : String(error)}`);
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

 {#if notice}<p class="board-notice" role="status">{notice}</p>{/if}

 <form class="board-compose" onsubmit={(event) => {event.preventDefault(); void addItem();}}>
  <input aria-label="新事项" placeholder="新增事项：输入标题，回车创建…" bind:value={draftTitle} />
  <select aria-label="所属象限" bind:value={draftQuadrant}>
   {#each QUADRANTS as quadrant}
    <option value={quadrant.key}>{quadrant.label}</option>
   {/each}
  </select>
  <button type="submit" class="primary" disabled={!draftTitle.trim()}>＋ 新增</button>
 </form>

 <div class="board-body" class:has-detail={detail}>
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
       <button type="button" class="card" class:active={item.id === detailId} onclick={() => { detailId = item.id; kbResults = []; kbSearched = false; }}>
        <span class="card-title">{item.title}</span>
        <span class="card-meta">
         <span class="chip status-{item.status}">{statusLabel(item.status)}</span>
         {#if last}<span class="card-last">{last.kind === 'order' ? '批' : '报'} · {formatTime(last.createdAt)}</span>{/if}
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
     <input class="detail-title" aria-label="事项标题" value={detail.title} oninput={() => update({})} />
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
     <h2>知识库 · AI 研判</h2>
     <div class="kb-search">
      <input aria-label="知识库检索词" placeholder="检索与当前事项相关的文档证据…" value={kbQuery} oninput={(event) => (kbQuery = event.currentTarget.value)} />
      <button type="button" class="outline" disabled={kbBusy || !backend} onclick={searchKb}>{kbBusy ? '检索中…' : '检索证据'}</button>
      <button type="button" class="primary" disabled={aiBusy || kbBusy || !kbResults.length || !backend} onclick={aiDigest}>{aiBusy ? '生成中…' : 'AI 研判'}</button>
     </div>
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

    <div class="composer">
     <label class="field">
      <span>批示（下一步修正的指令）</span>
      <textarea rows="2" bind:value={orderDraft} placeholder="例：把启动警告去掉后重新打包"></textarea>
     </label>
     <button type="button" class="primary" disabled={!orderDraft.trim()} onclick={() => addEntry('order')}>下达批示</button>
    </div>
    <div class="composer">
     <label class="field">
      <span>汇报（本步执行结果 / 进展）</span>
      <textarea rows="2" bind:value={reportDraft} placeholder="例：已改构建脚本，警告消失"></textarea>
     </label>
     <button type="button" class="outline" disabled={!reportDraft.trim()} onclick={() => addEntry('report')}>记录汇报</button>
    </div>

    <button type="button" class="danger-link" onclick={removeItem}>删除事项</button>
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
 @media (max-width:980px){
  .board-grid{grid-template-columns:1fr;grid-template-rows:none}
  .board-body.has-detail{grid-template-columns:minmax(0,1fr)}
  .detail{position:sticky;bottom:0;max-height:60vh}
 }
</style>
