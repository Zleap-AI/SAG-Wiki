<script lang="ts">
 import {onMount} from 'svelte';
 import {Button} from 'bits-ui';
 import Modal from './ui/Modal.svelte';
 import {icon} from '../lib/icons';
 import {language,t} from '../lib/i18n';
 import {displayPath} from '../lib/domain';
 import {syncRequest,syncSize,refreshSpaces,syncError,type SyncRow} from '../lib/folder-sync';

 export let row:SyncRow;
 export let filter='';
 export let onClose:()=>void;
 type Version={id:string;path:string;current_path?:string;current_version:number;current_modified?:number;version:number;time:number;size:number;source:string;eid:string};
 type History={history:Version[];conflicts:Version[]};
 type Preview={image?:string;text?:string};
 let versions:History={history:[],conflicts:[]},preview:Preview|null=null;
 let other:Preview|null=null;
 let selected:Version|null=null,confirm='',error='',busy=false,feedback='';
 $:canWrite=!row.archived&&!row.missing&&row.plan.error!=='access_required'&&(row.manager||row.mode==='two');
 $:format=new Intl.DateTimeFormat($language,{dateStyle:'medium',timeStyle:'short'});
 $:conflicts=versions.conflicts.filter(v=>!filter||(v.current_path??v.path)===filter);
 $:comparing=selected&&conflicts.some(v=>v.id===selected?.id);
 $:old=versions.history.filter(v=>!filter||(v.current_path??v.path)===filter);
 $:usage=versions.history.concat(versions.conflicts).reduce((size,v)=>size+v.size,0);
 async function act(action:()=>Promise<void>){
  busy=true;error='';feedback='';
  try{await action()}catch(e){
   if(String(e)==='revision_conflict'||(e instanceof Error&&e.message==='revision_conflict')){back();await load()}
   error=syncError(e)
  }finally{busy=false}
 }
 async function load(){versions=await syncRequest<History>('history',{sid:row.sid})}
 async function show(v:Version){
  other=!row.archived&&conflicts.some(c=>c.id===v.id)?await syncRequest<Preview|null>('compare',{sid:row.sid,cid:v.id}):null;
  preview=await syncRequest<Preview>('preview',{sid:row.sid,cid:v.id});selected=v;
 }
 async function save(){
  const path=await syncRequest<string|null>('export_copy',{sid:row.sid,cid:selected!.id});
  if(path)feedback=$t('已另存到 {value0}',{value0:displayPath(path)});
 }
 function back(){selected=null;preview=null;confirm='';feedback='';error=''}
 async function apply(){
  if(confirm==='restore'){
   await syncRequest('restore',{sid:row.sid,cid:selected!.id,expected:selected!.current_version});
   back();feedback=$t('已恢复，将在下次同步时提交。');
  }else{
   await syncRequest('resolve',{sid:row.sid,cid:selected!.id,choice:confirm,expected:selected!.current_version});
   back();feedback=$t('冲突已处理');
  }
  await refreshSpaces();await load();
 }
 onMount(()=>{void act(load)});
</script>
<Modal label={$t('本地历史版本')} class="sync-dialog sync-history" onClose={()=>{if(!busy)onClose()}}>
 <div class="dialog-head">
  {#if selected}<Button.Root class="icon-button" aria-label={$t('返回')} disabled={busy} onclick={back}>{@html icon('back')}</Button.Root>{/if}
  <h2>{$t('本地历史版本')}</h2>
  <Button.Root class="icon-button" aria-label={$t('关闭')} disabled={busy} onclick={onClose}>{@html icon('close')}</Button.Root>
 </div>
 <div class="dialog-body">
  {#if selected}
   <strong><bdi>{selected.path}</bdi></strong>
   <small>{$t('第 {value0} 版',{value0:selected.version})} · {format.format(selected.time*1000)} · {syncSize(selected.size)} · {selected.source.slice(0,8)}</small>
   <div class:comparison={comparing&&!row.archived}><div>
   {#if comparing}<h3>{$t('我的版本')}</h3>{/if}
   {#if preview?.image}<img alt={selected.path} src={preview.image}/>
   {:else}<pre>{preview?.text||$t('空文件')}</pre>{/if}
   </div>
   {#if comparing&&!row.archived}<div>
    <h3>{$t('上次收到的版本')}</h3>
    {#if other&&selected.current_modified}<small>{$t('第 {value0} 版',{value0:selected.current_version})} · {format.format(selected.current_modified*1000)}</small>{/if}
    {#if other?.image}<img alt={selected.path} src={other.image}/>
    {:else if other}<pre>{other.text||$t('空文件')}</pre>
    {:else}<small>{$t('共享文件已删除。')}</small>{/if}
   </div>{/if}
   </div>
   {#if confirm}
    <p>{$t(confirm==='both'?'本机副本会作为新文件同步到其他设备。':confirm==='theirs'?'本机冲突副本将移入系统回收站。':'将替换当前文件，现有版本会保存在本机历史中。')}</p>
   {/if}
  {:else}
   <div class="summary"><bdi>{filter||row.name}</bdi><span>{$t('本机占用')} · {syncSize(usage)}</span></div>
   <small>{$t('仅保留本机最近 7 天被替换或删除的版本。')}</small>
   {#if conflicts.length}<h3>{$t('存在冲突')}</h3>
    {#each conflicts as v (v.id)}
     <div class="version">
      <div><bdi>{v.path}</bdi><small>{format.format(v.time*1000)} · {syncSize(v.size)}</small></div>
      <Button.Root class="outline" disabled={busy} onclick={()=>act(()=>show(v))}>{$t(row.archived?'预览':'对比')}</Button.Root>
     </div>
    {/each}
   {/if}
   {#if !old.length&&!conflicts.length&&!busy&&!error}<p>{$t('暂无本地历史版本')}</p>{/if}
   {#each old as v (v.id)}
    <div class="version">
     <div><bdi>{v.path}</bdi><small>{$t('第 {value0} 版',{value0:v.version})} · {format.format(v.time*1000)} · {syncSize(v.size)} · {v.source.slice(0,8)}</small></div>
     <Button.Root class="outline" disabled={busy} onclick={()=>act(()=>show(v))}>{$t('预览')}</Button.Root>
    </div>
   {/each}
  {/if}
  {#if busy}<small role="status">{$t('处理中…')}</small>{/if}
  {#if feedback}<small role="status">{feedback}</small>{/if}
  {#if error}<p class="form-error" role="alert">{$t(error)}</p>{/if}
 </div>
 <div class="dialog-footer">
  {#if confirm}
   <Button.Root class="outline" disabled={busy} onclick={()=>confirm=''}>{$t('取消')}</Button.Root>
   <Button.Root class="trash-confirm" disabled={busy} onclick={()=>act(apply)}>{$t(confirm==='restore'?'确认恢复':'确认处理')}</Button.Root>
  {:else if comparing}
   <Button.Root class="outline" disabled={busy} onclick={()=>act(save)}>{$t('另存为')}</Button.Root>
   {#if !row.archived&&row.plan.error!=='access_required'}
    <Button.Root class="outline" disabled={busy} onclick={()=>confirm='theirs'}>{$t('保留对方版本')}</Button.Root>
    {#if canWrite}
     <Button.Root class="outline" disabled={busy} onclick={()=>confirm='mine'}>{$t('保留我的版本')}</Button.Root>
     {#if other}<Button.Root class="primary" disabled={busy} onclick={()=>confirm='both'}>{$t('两份都保留')}</Button.Root>{/if}
    {/if}
   {/if}
  {:else if selected}
   {#if canWrite}<Button.Root class="outline" disabled={busy} onclick={()=>confirm='restore'}>{$t('恢复并替换')}</Button.Root>{/if}
   <Button.Root class="primary" disabled={busy} onclick={()=>act(save)}>{$t('另存为')}</Button.Root>
  {:else}
   <Button.Root class="primary" disabled={busy} onclick={onClose}>{$t('完成')}</Button.Root>
  {/if}
 </div>
</Modal>
<style>
 :global(.dialog-panel.sync-history){width:640px;max-height:calc(100dvh - 64px);max-width:calc(100vw - 40px);display:flex;flex-direction:column}
 .dialog-head,.dialog-footer{flex:none}
 .dialog-footer{flex-wrap:wrap}
 .comparison{display:grid;gap:12px;grid-template-columns:repeat(2,minmax(0,1fr))}
 :global(.dialog-panel.sync-history:has(.comparison)){width:880px}
 @media(max-width:640px){.comparison{grid-template-columns:1fr}}
 h3{font-weight:600;font-size:14px;margin:12px 0 7px}
 .dialog-body{min-height:0;overflow:auto;overflow-wrap:anywhere;font-size:14px}
 .summary,.version{display:flex;gap:12px;align-items:center;justify-content:space-between}
 .summary span,.version :global(button){flex-shrink:0;font-size:13px}
 .version{border-top:1px solid var(--color-rule);padding:12px 0}
 .version div{min-width:0}
 small{display:block;color:var(--color-secondary);font-size:12px;margin-top:4px;line-height:1.65}
 .dialog-body>small{margin-bottom:14px}
 p{margin:16px 0 0}
 .form-error{color:var(--color-danger-text)}
 pre,img{max-height:45vh;max-width:100%;border-radius:9px}
 img{display:block;margin:8px auto;object-fit:contain}
 pre{user-select:text;overflow:auto;white-space:pre-wrap;font-size:14px;line-height:1.75;font-family:inherit;background:var(--color-panel);padding:12px;border:1px solid var(--color-rule)}
</style>
