<script lang="ts">
 import {onMount} from 'svelte';
 import {api} from '../lib/api';
 import {requestId} from '../lib/web-connection';
 import Modal from './ui/Modal.svelte';
 import {entrySize,entryTime,entryType} from '../lib/file-details';
 import {displayPath} from '../lib/domain';
 import {icon} from '../lib/icons';
 import {t} from '../lib/i18n';
 import type {Entry} from '../lib/types';
 export let entry:Entry;
 export let onClose:()=>void;
 let stats:{bytes:number;files:number;folders:number}|null=null;
 let job='',error='';
 async function calculate(){
  const id=requestId();
  job=id;
  try{
   const result=await api<NonNullable<typeof stats>>('folder_properties',{path:entry.path,id});
   if(job===id)stats=result;
  }catch(e){
   if(job===id)error=$t(String(e));
  }finally{job=''}
 }
 function cancel(){
  if(!job)return;
  const id=job;
  job='';
  void api('cancel_query',{id}).catch(e=>console.error(e));
 }
 function dismiss(){cancel();onClose()}
 onMount(()=>{
  if(entry.directory&&!entry.symlink)void calculate();
  return cancel;
 });
</script>
<Modal label={$t('属性')} class="new-document-dialog" onClose={dismiss}>
 <div class="dialog-head"><h2>{$t('属性')}</h2><button class="icon-button" aria-label={$t('关闭')} on:click={dismiss}>{@html icon('close')}</button></div>
 <div class="dialog-body">
  <strong>{entry.name}</strong>
  <dl>
   <dt>{$t('类型')}</dt><dd>{entryType(entry,$t)}</dd>
   {#if entry.directory&&!entry.symlink}
    <dt>{$t('大小')}</dt>
    <dd aria-live="polite">
     {#if error}<span class="error">{error}</span>
     {:else if stats}{entrySize(stats.bytes,1000,2)}{#if stats.bytes>=1000}<span>({stats.bytes.toLocaleString()} B)</span>{/if}
     {:else}{$t('正在计算…')}{/if}
    </dd>
    <dt>{$t('包含')}</dt>
    <dd>{stats?$t('{value0} 个文件，{value1} 个文件夹',{value0:stats.files.toLocaleString(),value1:stats.folders.toLocaleString()}):'—'}</dd>
   {:else if entry.size!==undefined}<dt>{$t('大小')}</dt><dd>{entrySize(entry.size)}{#if entry.size>=1024}<span>({entry.size.toLocaleString()} B)</span>{/if}</dd>{/if}
   <dt>{$t('修改时间')}</dt><dd>{entryTime(entry.modified_ms)}</dd>
   <dt>{$t('路径')}</dt><dd>{displayPath(entry.path)}</dd>
  </dl>
 </div>
</Modal>
<style>
 .dialog-body{user-select:text;-webkit-user-select:text;overflow-wrap:anywhere}
 dl{display:grid;grid-template-columns:auto minmax(0,1fr);gap:12px 20px;margin:18px 0 0}
 dt{color:var(--color-secondary)}
 dd{margin:0}
 dd span{margin-left:6px;color:var(--color-secondary)}
 dd .error{margin:0;color:var(--color-danger)}
</style>
