<script lang="ts">
 import Modal from './ui/Modal.svelte';
 import {Button} from 'bits-ui';
 import {open} from '@tauri-apps/plugin-dialog';
 import {icon} from '../lib/icons';
 import {t,language} from '../lib/i18n';
 import {syncError,syncLabel,syncSize,syncRequest,syncNow,refreshSpaces,type Report,type SyncRow} from '../lib/folder-sync';
 export let row:SyncRow;
 export let status:{files:number;bytes:number}|null=null;
 let reviewing=false;
 let saving=false,error='',running=false;
 $:plan=row.plan;
 $:label=syncLabel(row);
 $:report=plan.report;
 $:progress=row.progress;
 $:format=new Intl.DateTimeFormat($language,{month:'short',day:'numeric',hour:'2-digit',minute:'2-digit'});
 async function configure(manual:boolean,paused:boolean){
  saving=true;error='';
  try{
   await syncRequest('configure',{sid:row.sid,paused,manual});await refreshSpaces();
  }catch(e){error=syncError(e)}finally{saving=false}
 }
 async function run(){
  running=true;error='';
  try{await syncNow(row.sid)}catch(e){error=syncError(e)}finally{running=false}
 }
 async function confirmDeletion(keep=false){
  if(!report?.review)return;
  saving=true;error='';
  try{
   const result=await syncRequest<Report>(keep?'keep_missing':'confirm_deletions',{sid:row.sid,token:report.review.token});
   if(result.review)error='清单已变化，请重新核对。';
   else reviewing=false;
  }catch(e){error=syncError(e)}finally{saving=false;await refreshSpaces().catch(e=>error=syncError(e))}
 }
 async function locate(){
  saving=true;error='';
  try{
   const path=await open({directory:true,multiple:false,title:$t('重新定位')});
   if(path){await syncRequest('relocate',{sid:row.sid,path});await refreshSpaces()}
  }catch(e){error=syncError(e)}finally{saving=false}
 }
</script>

<div class="sync-activity">
 <div class="summary">
  <div class="line">
   <div class="status-copy">
    <strong role="status" class:ok={label==='已同步'}><i></i>{$t(label)}</strong>
    {#if plan.last}<small>{$t('上次同步')} · {format.format(plan.last*1000)}</small>{/if}
   </div>
   {#if plan.paused}
    <Button.Root class="primary" disabled={saving} onclick={()=>configure(plan.manual,false)}>{@html icon('play')}{$t('恢复同步')}</Button.Root>
   {:else}
    <Button.Root class="primary" disabled={saving||running||!!progress||row.missing||!!report?.review} onclick={run}>{@html icon('refresh')}{$t('立即同步')}</Button.Root>
   {/if}
  </div>
  {#if progress}
   <div class="line metrics"><bdi>{progress.path}</bdi>{#if progress.total}<span>{progress.done}/{progress.total}</span>{/if}</div>
  {/if}
  <div class="line metrics usage">
   <span>{$t('空间用量')} · {syncSize(status?.bytes??row.bytes)} / 100 MB</span>
   <span>{$t('{value0} 个文件',{value0:(status?.files??row.files)+' / '+(10000).toLocaleString($language)})}</span>
  </div>
  <progress max="100000000" value={status?.bytes??row.bytes} aria-label={$t('空间用量')}></progress>
 </div>
 <div class="line schedule">
  <div>
   <span>{@html icon('clock')}{$t('同步频率')}</span>
   {#if plan.next&&!plan.manual&&!plan.paused}<small>{$t('下次同步')} · {format.format(plan.next*1000)}</small>{/if}
  </div>
  <div role="group" aria-label={$t('同步频率')} class="frequency">
   <Button.Root disabled={saving} aria-pressed={!plan.manual} onclick={()=>configure(false,plan.paused)}>{$t('每小时')}</Button.Root>
   <Button.Root disabled={saving} aria-pressed={plan.manual} onclick={()=>configure(true,plan.paused)}>{$t('仅手动')}</Button.Root>
  </div>
  {#if !plan.paused}
   <Button.Root class="icon-button" aria-label={$t('暂停本机')} title={$t('暂停本机')} disabled={saving} onclick={()=>configure(plan.manual,true)}>{@html icon('pause')}</Button.Root>
  {/if}
 </div>
 {#if row.missing}<Button.Root class="outline relocate" disabled={saving} onclick={locate}>{@html icon('folder')}{$t('重新定位')}</Button.Root>{/if}
 {#if error||(plan.error&&!plan.paused)}<p role="alert" class="form-error">{$t(error||syncError(plan.error))}</p>{/if}
 {#if report?.review}
  <div class="line">
   <span>{$t('待确认删除')} · {report.review.paths.length}</span>
   <Button.Root class="outline" disabled={saving||running||plan.paused} onclick={()=>{reviewing=true;error=''}}>{$t('核对删除')}</Button.Root>
  </div>
 {/if}
 {#if plan.queue?.length}
  <details><summary>{$t('待同步')} · {plan.queue.length}</summary>
   {#each plan.queue as path}<div class="item">{path}</div>{/each}
  </details>
 {/if}
 {#if report?.skipped.length}
  <details><summary>{$t('已跳过 {value0} 项',{value0:report.skipped.length})}</summary>
   {#each report.skipped as item}
    <div class="item"><bdi>{item.path}</bdi> · {$t(syncError(item.reason))}
     {#if report.references?.[item.path]?.length}<small>{$t('引用文档')} · {report.references[item.path].join(' · ')}</small>{/if}
    </div>
   {/each}
  </details>
 {/if}
</div>
{#if reviewing&&report?.review}
 {@const outgoing=new Set(report.review.outgoing)}
 <Modal label={$t('核对删除')} class="sync-review" onClose={()=>{if(!saving)reviewing=false}}>
  <div class="dialog-head"><h2>{$t('核对删除')}</h2></div>
  <div class="dialog-body">
   {#if report.review.uncertain}<p>{$t('删除记录已过期，无法核实这些文件的状态。')}</p>{/if}
   {#if report.review.incoming}
    <p>{$t('其他设备的删除将同步到本机，文件会移入系统回收站。')}</p>
    <ul>{#each report.review.paths.filter(path=>!outgoing.has(path)) as path}<li><bdi>{path}</bdi></li>{/each}</ul>
   {/if}
   {#if !report.review.incoming||outgoing.size}
    <p>{$t('本机的删除将同步到其他设备。')}</p>
    <ul>{#each report.review.incoming ? [...outgoing] : report.review.paths as path}<li><bdi>{path}</bdi></li>{/each}</ul>
   {/if}
  </div>
  <div class="dialog-footer">
   <Button.Root disabled={saving} class="outline" onclick={()=>reviewing=false}>{$t('取消')}</Button.Root>
   {#if report.review.uncertain}
    <Button.Root disabled={saving} class="outline" onclick={()=>confirmDeletion(true)}>{$t(row.manager||row.mode==='two'?'保留并重新同步':'保留在本机')}</Button.Root>
   {/if}
   <Button.Root disabled={saving} class="trash-confirm" onclick={()=>confirmDeletion()}>{$t('确认删除')}</Button.Root>
  </div>
 </Modal>
{/if}
<style>
 ul{max-height:42vh;overflow:auto;padding:0;margin:4px 0;list-style:none;overflow-wrap:anywhere}
 li{border-top:1px solid var(--color-rule);padding:6px 0;font-size:13px}
 .sync-activity{font-size:13px}
 .summary{padding:14px 16px;border:1px solid var(--color-rule);background:var(--color-panel);border-radius:10px}
 .summary :global(button.primary){min-height:32px;padding-inline:12px;border-radius:7px}
 .status-copy strong,.schedule span{display:flex;align-items:center;gap:8px;font-weight:500;font-size:14px}
 .status-copy strong{font-weight:600;font-size:15px}
 .status-copy i{width:8px;height:8px;border-radius:50%;background:var(--color-secondary)}
 .status-copy .ok i{background:var(--color-success)}
 .schedule{padding:14px 0}
 .schedule :global(svg){flex-shrink:0;color:var(--color-secondary)}
 .schedule small{padding-left:24px}
 .schedule .frequency{margin-left:auto}
 .status-copy small,.schedule small{margin-top:2px}
 progress{display:block;width:100%;height:5px;overflow:hidden;border:0;border-radius:5px;accent-color:var(--color-ink);margin:6px 0 1px}
 .metrics.usage{margin-top:13px}
 progress::-webkit-progress-bar{background:var(--color-rule)}
 progress::-webkit-progress-value{background:var(--color-ink);border-radius:5px}
 .line{display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}
 .line :global(button){display:inline-flex;align-items:center;justify-content:center;font-size:13px;gap:6px}
 .frequency{display:flex;border-radius:8px;background:var(--color-hover);padding:3px;gap:2px}
 .frequency :global(button){padding:4px 10px;border-radius:6px;color:var(--color-secondary)}
 .frequency :global(button[aria-pressed=true]){background:var(--color-paper);color:var(--color-ink);box-shadow:0 1px 3px #0001}
 .metrics,small,summary{color:var(--color-secondary);font-size:12px;line-height:1.6;margin-top:8px}
 .metrics bdi{flex:1;min-width:0;white-space:nowrap;text-overflow:ellipsis;overflow:hidden}
 .form-error{color:var(--color-danger-text);overflow-wrap:anywhere;margin-top:8px}
 .sync-activity :global(.relocate){font-size:13px;gap:6px;margin-top:8px}
 .item{padding:5px 0;overflow-wrap:anywhere}
 small{display:block}
 summary{cursor:pointer;font-size:13px}
 details[open]{max-height:150px;overflow:auto}
</style>
