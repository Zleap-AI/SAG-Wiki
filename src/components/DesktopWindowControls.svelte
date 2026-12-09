<script lang="ts">
 import {onMount} from 'svelte';
 import {getCurrentWindow} from '@tauri-apps/api/window';
 import {t} from '../lib/i18n';
 let maximized=false;
 async function updateMaximized(){maximized=await getCurrentWindow().isMaximized()}
 async function toggleMaximized(){await getCurrentWindow().toggleMaximize();await updateMaximized()}
 onMount(()=>{
  if(!('isTauri' in window&&window.isTauri))return;
  let disposed=false;
  const update=()=>{void getCurrentWindow().isMaximized().then(value=>{if(!disposed)maximized=value})};
  update();window.addEventListener('resize',update);
  return()=>{disposed=true;window.removeEventListener('resize',update)};
 });
</script>

<div class="window-controls windows">
  <button type="button" aria-label={$t('最小化')} title={$t('最小化')} on:click={()=>getCurrentWindow().minimize()}><svg aria-hidden="true" viewBox="0 0 14 14"><path d="M2.5 7h9"/></svg></button>
  <button type="button" aria-label={$t(maximized?'还原窗口':'最大化')} title={$t(maximized?'还原窗口':'最大化')} on:click={toggleMaximized}><svg aria-hidden="true" viewBox="0 0 14 14">{#if maximized}<path d="M5.5 2.5v3h-3M8.5 11.5v-3h3M5.5 5.5 2 2M8.5 8.5 12 12"/>{:else}<path d="M8.5 2.5h3v3M5.5 11.5h-3v-3M11.5 2.5 7.75 6.25M2.5 11.5 6.25 7.75"/>{/if}</svg></button>
  <button type="button" class="caption-close" aria-label={$t('关闭')} title={$t('关闭')} on:click={()=>getCurrentWindow().close()}><svg aria-hidden="true" viewBox="0 0 14 14"><path d="m3 3 8 8m0-8-8 8"/></svg></button>
</div>

<style>
 .window-controls{display:flex;align-items:center;gap:2px;height:100%}
 .window-controls button{display:flex;align-items:center;justify-content:center;width:30px;height:28px;padding:0;border:0;border-radius:6px;flex-shrink:0;color:var(--color-secondary);background:transparent}
 .window-controls button:hover{background:var(--color-hover);color:var(--color-ink)}
 .window-controls button:focus-visible{outline-offset:-2px}
 .window-controls .caption-close:hover{background:#c42b1c;color:#fff}
 svg{width:13px;height:13px;fill:none;stroke:currentColor;stroke-width:1.4;stroke-linecap:round;stroke-linejoin:round}
</style>
