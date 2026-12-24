<script lang="ts">
/**
 * CEOBuddy 助理：直接对话 ceobuddy 内核（pi + jev）。
 * 后端经 Tauri kernel_chat 常驻调用 ceobuddy.exe serve；消息保存在本地 localStorage，刷新不丢。
 */
import {afterUpdate, onMount, tick} from 'svelte';
import {kernelChat, kernelStatus, inTauri, type KernelStatus} from '../lib/kernel';

type Message = {
 role: 'user' | 'assistant';
 text: string;
 warning?: string | null;
 error?: string | null;
 at: number;
};

const STORAGE_KEY = 'ceobuddy.assistant.v1';

let messages: Message[] = [];
let input = '';
let busy = false;
let status: KernelStatus | null = null;
let notice = '';

let logEl: HTMLDivElement;
let composerEl: HTMLTextAreaElement;
// 「清空会话」两段式确认。
let clearing = false;
let copiedIndex = -1;
// 用户上翻历史时不强制拉回底部；回到近底部或新消息到达时自动跟随。
let pinned = true;
function checkPinned() {
 if (!logEl) return;
 pinned = logEl.scrollHeight - logEl.scrollTop - logEl.clientHeight < 48;
}
afterUpdate(() => {
 if (pinned && logEl) logEl.scrollTop = logEl.scrollHeight;
});

onMount(async () => {
 try {
  const raw = localStorage.getItem(STORAGE_KEY);
  if (raw) {
   const parsed = JSON.parse(raw) as Message[];
   if (Array.isArray(parsed)) messages = parsed.filter(m => m && (m.role === 'user' || m.role === 'assistant') && typeof m.text === 'string');
  }
 } catch { /* 忽略损坏的本地记录 */ }
 status = await kernelStatus();
 tick().then(() => { checkPinned(); composerEl?.focus({preventScroll: true}); });
});

function persist() {
 try { localStorage.setItem(STORAGE_KEY, JSON.stringify(messages.slice(-200))); } catch { /* 配额满时仅保留内存态 */ }
}

function flash(message: string) {
 notice = message;
 setTimeout(() => { notice = ''; }, 2200);
}

function formatTime(value: number): string {
 const date = new Date(value);
 const pad = (part: number) => String(part).padStart(2, '0');
 return `${date.getMonth() + 1}-${date.getDate()} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

async function copyMessage(text: string, index: number) {
 try {
  await navigator.clipboard.writeText(text);
  copiedIndex = index;
  setTimeout(() => { copiedIndex = -1; }, 1400);
 } catch { flash('复制失败，请手动选择文本'); }
}

/** 重试：抹掉末尾失败的回答，用同一条问题再问一次。 */
function retry() {
 const lastUser = [...messages].reverse().find(message => message.role === 'user');
 if (!lastUser || busy) return;
 while (messages.length && messages[messages.length - 1].role !== 'user') messages = messages.slice(0, -1);
 void send(lastUser.text);
}

async function confirmClear() {
 if (!clearing) {
  clearing = true;
  setTimeout(() => { clearing = false; }, 2600);
  return;
 }
 clearing = false;
 await clearAll();
}

async function refreshStatus() {
 status = await kernelStatus();
}

async function send(text = input) {
 const content = text.trim();
 if (busy) { flash('内核正在处理上一条，请稍候'); return; }
 if (!content) return;
 if (!inTauri) { flash('网页预览模式无法连接内核，请使用桌面版'); return; }
 messages = [...messages, {role: 'user', text: content, at: Date.now()}];
 input = '';
 busy = true;
 persist();
 try {
  const reply = await kernelChat(content);
  messages = [...messages, {
   role: 'assistant',
   text: reply.ok ? reply.response : '',
   warning: reply.ok ? reply.warning : null,
   error: reply.ok ? null : (reply.error ?? '内核未返回错误详情'),
   at: Date.now()
  }];
  if (!reply.ok && reply.error?.includes('未找到 CEOBuddy 内核')) status = await kernelStatus();
 } catch (error) {
  messages = [...messages, {role: 'assistant', text: '', error: error instanceof Error ? error.message : String(error), at: Date.now()}];
 } finally {
  busy = false;
  persist();
 }
}

async function clearAll() {
 messages = [];
 persist();
 flash('已清空会话');
}

const suggestions = [
 '今天督办事项里最该先推进的是哪一件？',
 '帮我起草一份给团队的周报要点',
 '把最近的事项批示整理成待办清单'
];

function statusLabel(): string {
 if (!status) return '内核状态未知';
 if (!status.available) return '未找到内核';
 return status.running ? '内核运行中' : '内核未启动';
}
</script>

<section class="assistant" aria-label="CEOBuddy 助理">
 <header class="head">
  <div>
   <h1>CEOBuddy 助理</h1>
   <p class="sub">直连 ceobuddy 内核 · pi 本地模型 + Jev 决策路由 · 记忆与能力画像随对话自动维护</p>
  </div>
  <div class="head-actions">
   <span class="kernel-pill" class:ok={status?.running} class:bad={status && !status.available} title={status ? `${status.exe}\n工作目录：${status.work_dir}` : ''}>
    {statusLabel()}
   </span>
   <button type="button" class="outline" onclick={refreshStatus}>刷新状态</button>
   <button type="button" class="outline" class:confirming={clearing} onclick={confirmClear} disabled={!messages.length && !clearing}>{clearing ? '再点一次确认清空' : '清空会话'}</button>
  </div>
 </header>

 {#if notice}<p class="notice" role="status">{notice}</p>{/if}
 {#if status && !status.available}
  <p class="hint-bad">未找到内核可执行文件（{status.exe}）。已安装包含内核的安装包后会自动携带 bin/ceobuddy.exe；开发环境可设置 CEOBUDDY_EXE 指向 ceobuddy/dist/ceobuddy.exe。</p>
 {:else if inTauri && status && !status.running}
  <p class="hint">首次提问时会自动拉起内核进程（ceobuddy.exe serve），启动约需数秒。</p>
 {/if}

 <div class="log" bind:this={logEl} onscroll={checkPinned}>
  {#each messages as message, index (index)}
   <div class="turn {message.role}">
    <div class="who">{message.role === 'user' ? '我' : 'CEOBuddy'}</div>
    <div class="bubble">
     {#if message.text}<p>{message.text}</p>{/if}
     {#if message.warning}<p class="warn" role="status">⚠ {message.warning}</p>{/if}
     {#if message.error}<p class="err" role="alert">✕ {message.error}</p>{/if}
     {#if !message.text && !message.error}<p class="empty">（内核未给出可读回答）</p>{/if}
    </div>
    <div class="meta">
     <time>{formatTime(message.at)}</time>
     {#if message.role === 'assistant' && message.text}
      <button type="button" class="link-button" onclick={() => copyMessage(message.text, index)}>{copiedIndex === index ? '已复制' : '复制'}</button>
     {/if}
     {#if message.error}
      <button type="button" class="link-button retry" onclick={retry} disabled={busy}>重试</button>
     {/if}
    </div>
   </div>
  {:else}
   <div class="welcome">
    <p>你好，我是你的总裁助理。可以直接把批示、进展或问题交给我——我会结合路由选路、本地模型与长期记忆给出回应。</p>
    <div class="chips">
     {#each suggestions as item}
      <button type="button" onclick={() => send(item)} disabled={busy}>{item}</button>
     {/each}
    </div>
   </div>
  {/each}
  {#if busy}<div class="turn assistant"><div class="who">CEOBuddy</div><div class="bubble"><p class="thinking" role="status">思考中…（内核串行处理，可能需要几十秒）</p></div></div>{/if}
 </div>

 <form class="composer" onsubmit={(event) => {event.preventDefault(); void send();}}>
  <textarea rows="3" bind:this={composerEl} bind:value={input} placeholder="向 CEOBuddy 内核提问…（Enter 发送，Shift+Enter 换行）"
   onkeydown={(event) => {if (event.key === 'Enter' && !event.shiftKey) {event.preventDefault(); void send();}}}></textarea>
  <button type="submit" class="primary" disabled={busy || !input.trim()}>{busy ? '内核处理中…' : '发送'}</button>
 </form>
</section>

<style>
 .assistant{display:flex;flex-direction:column;height:100%;min-height:0;box-sizing:border-box;padding:14px 20px 18px;gap:12px;background:var(--color-paper)}
 .head{display:flex;align-items:flex-start;justify-content:space-between;gap:16px;flex-wrap:wrap}
 .head h1{margin:0;font-size:19px;font-weight:600;letter-spacing:.2px}
 .head .sub{margin:4px 0 0;font-size:12px;color:var(--color-muted)}
 .head-actions{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
 .kernel-pill{font-size:11px;border:1px solid var(--color-rule);border-radius:var(--radius-pill);padding:3px 9px;color:var(--color-secondary);background:var(--color-panel)}
 .kernel-pill.ok{border-color:#bfe6cc;background:#e4f5e9;color:#1c7a3d}
 .kernel-pill.bad{border-color:#ecd9a0;background:#fff4d6;color:#7a5b12}
 .notice{margin:0;padding:6px 10px;font-size:12px;border-radius:var(--radius-md);background:var(--color-selected);color:var(--color-ink)}
 .hint,.hint-bad{margin:0;padding:8px 10px;font-size:12px;line-height:1.6;border-radius:var(--radius-md);background:var(--color-panel);color:var(--color-secondary)}
 .hint-bad{background:#fff4d6;color:#7a5b12}
 .log{flex:1;min-height:0;overflow:auto;display:flex;flex-direction:column;gap:12px;padding:2px 2px 8px}
 .turn{display:flex;flex-direction:column;gap:5px;max-width:min(760px,100%)}
 .turn.user{align-self:flex-end;align-items:flex-end}
 .who{font-size:11px;font-weight:600;color:var(--color-muted)}
 .bubble{padding:9px 12px;border:1px solid var(--color-rule);border-radius:var(--radius-lg);background:var(--color-panel)}
 .turn.user .bubble{background:var(--color-selected)}
 .bubble p{margin:0;font-size:13px;line-height:1.75;white-space:pre-wrap;overflow-wrap:anywhere}
 .bubble .warn{margin-top:6px;font-size:11.5px;color:#7a5b12}
 .bubble .err{margin-top:6px;font-size:11.5px;color:var(--color-danger)}
 .bubble .empty{color:var(--color-muted);font-size:12px}
 .bubble .thinking{color:var(--color-muted);font-size:12.5px}
 .welcome{display:flex;flex-direction:column;gap:10px;margin:auto 0;padding:18px 16px;border:1px dashed var(--color-rule);border-radius:var(--radius-lg)}
 .welcome p{margin:0;font-size:13px;line-height:1.8;color:var(--color-secondary)}
 .chips{display:flex;gap:8px;flex-wrap:wrap}
 .chips button{padding:6px 11px;font:inherit;font-size:12px;border:1px solid var(--color-rule);border-radius:var(--radius-pill);background:var(--color-paper);color:var(--color-secondary);cursor:pointer;text-align:left}
 .chips button:hover:not(:disabled){background:var(--color-hover)}
.chips button:disabled{opacity:.55;cursor:default}
.meta{display:flex;align-items:center;gap:10px;font-size:11px;color:var(--color-muted)}
.turn.user .meta{justify-content:flex-end}
.link-button{padding:1px 6px;border:0;background:none;color:var(--color-muted);cursor:pointer;font:inherit;font-size:11px;border-radius:4px}
.link-button:hover:not(:disabled){color:var(--color-accent,#2563eb);background:var(--color-hover)}
.link-button.retry{color:#7a5b12}
.link-button:disabled{opacity:.5;cursor:default}
.outline.confirming{color:#fff;background:var(--color-danger);border-color:var(--color-danger)}
.assistant :is(button,textarea):focus-visible{outline:2px solid var(--color-accent,#2563eb);outline-offset:1px}
.composer{display:flex;gap:10px;align-items:flex-end;border-top:1px solid var(--color-rule);padding-top:12px}
 .composer textarea{flex:1;min-width:0;padding:10px 12px;font:inherit;font-size:13px;line-height:1.6;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper);color:var(--color-ink);resize:none}
 .composer textarea:focus{border-color:var(--color-accent);outline:none}
 .primary{padding:10px 18px;font:inherit;font-size:13px;border:1px solid var(--color-accent);border-radius:var(--radius-md);background:var(--color-accent);color:var(--color-accent-ink);cursor:pointer;white-space:nowrap}
 .primary:disabled{opacity:.55;cursor:default}
 .outline{padding:7px 12px;font:inherit;font-size:12.5px;border:1px solid var(--color-rule);border-radius:var(--radius-md);background:var(--color-paper);color:var(--color-ink);cursor:pointer}
 .outline:hover:not(:disabled){background:var(--color-hover)}
 .outline:disabled{opacity:.55;cursor:default}
</style>
