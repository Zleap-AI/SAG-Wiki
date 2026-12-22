<script lang="ts">
 import {onMount} from 'svelte';
 import {language} from '../lib/i18n';
 let status:{time?:string;reason?:string;command?:string}|null=null;
 let dismissed=false;
 onMount(async()=>{
  try{
   const res=await fetch('/__sync-status',{cache:'no-store'});
   if(res.ok) status=await res.json();
  }catch{}
 });
 async function copyCommand(){
  try{await navigator.clipboard.writeText(status?.command||'git rebase main');}catch{}
 }
 const text=()=>$language==='en'?'Upstream sync conflict: dev was not rebased. Fix manually:':'上游同步冲突，dev 未能自动 rebase，请手动修复：';
 const copyLabel=()=>$language==='en'?'Copy command':'复制命令';
</script>
{#if status&&!dismissed}
<div class="upstream-sync-banner" role="alert">
 <span>{text()}<code>{status.command||'git rebase main'}</code></span>
 <button type="button" onclick={copyCommand}>{copyLabel()}</button>
 <button type="button" aria-label="关闭" onclick={()=>{dismissed=true}}>×</button>
</div>
{/if}
<style>
 .upstream-sync-banner{position:fixed;top:0;left:0;right:0;z-index:9999;display:flex;gap:8px;align-items:center;justify-content:center;padding:6px 12px;background:#b45309;color:#fff;font-size:13px}
 code{background:rgba(0,0,0,.25);padding:1px 5px;border-radius:4px}
 button{background:rgba(255,255,255,.2);border:0;color:#fff;border-radius:4px;padding:2px 8px;cursor:pointer}
</style>
