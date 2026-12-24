<script lang="ts">
 import {onMount} from 'svelte';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {checkUpdates,defaultUpdateSettings,downloadUpdate,installUpdate,updateDownload,updateKey,updateState} from '../lib/updates';
 import type {UpdateSettings} from '../lib/types';
 export let config:UpdateSettings=defaultUpdateSettings;
 export let onBeforeInstall:()=>Promise<boolean>;
 let running=false,mounted=false,checkedKey='';
 onMount(()=>{
  mounted=true;
  const timer=setInterval(()=>{void checkUpdates(config,{automatic:true})},8*60*60*1000);
  return()=>clearInterval(timer);
 });
 $: key=updateKey(config);
 $: if(mounted&&checkedKey!==key&&$updateDownload.stage==='idle'){
  checkedKey=key;
  void checkUpdates(config,{automatic:true});
 }
 $: info=$updateState.key===key?$updateState.info:null;
 $: stage=$updateDownload.stage;
 $: busy=stage==='downloading'||stage==='verifying'||stage==='installing';
 $: percent=stage==='downloading'&&$updateDownload.total?Math.min(100,Math.floor($updateDownload.downloaded/$updateDownload.total*100)):null;
 $: progressLabel=stage==='installing'?$t('正在安装更新…'):stage==='verifying'?$t('正在校验更新…'):$t('正在下载更新…');
 $: label=stage==='ready'?$t('重启并更新'):$t('下载更新并重启（{value0}）',{value0:info?.latest_version??''});
 $: hint=$updateDownload.error?$t('更新操作失败，请重试。')+' '+$t($updateDownload.error)+' · '+label:label;
 async function update(){
  if(running||busy)return;
  running=true;
  try{
   if($updateDownload.stage==='idle'&&info?.available)await downloadUpdate(config,info);
   if($updateDownload.stage==='ready'&&await onBeforeInstall())await installUpdate();
  }finally{running=false}
 }
</script>

{#if busy}
 <span class="sidebar-update" role="progressbar" aria-label={progressLabel} aria-valuenow={percent??undefined} title={percent===null?progressLabel:progressLabel+' '+percent+'%'}>
  <svg width="16" height="16" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true" class:spinning={percent===null}>
   <circle cx="9" cy="9" r="7" opacity=".2"/>
   <circle cx="9" cy="9" r="7" pathLength="100" stroke-dasharray={`${percent??28} 100`} transform="rotate(-90 9 9)"/>
  </svg>
 </span>
{:else if info?.available||stage==='ready'}
 <button type="button" class="sidebar-update" class:failed={!!$updateDownload.error} aria-label={hint} title={hint} disabled={running} onclick={update}>
  {@html icon($updateDownload.error?'alert':'update')}
 </button>
{/if}

<style>
 :global(.real-client .sidebar-tools) .sidebar-update{display:flex;align-items:center;justify-content:center;width:28px;height:28px;min-height:28px;flex-shrink:0;padding:6px;color:#1671dc}
 .sidebar-update :global(.icon){stroke-width:2}
 :global([data-theme=dark] .real-client .sidebar-tools) .sidebar-update{color:#69b1ff}
 :global(.real-client .sidebar-tools) .sidebar-update.failed{color:var(--color-danger)}
 @media(prefers-reduced-motion:no-preference){.spinning{animation:spin 1.2s linear infinite}}
 @keyframes spin{to{transform:rotate(360deg)}}
</style>
