<script lang="ts">
 import SyncEncryption from './SyncEncryption.svelte';
 import {onMount} from 'svelte';
 import {Button} from 'bits-ui';
 import {icon} from '../lib/icons';
 import {t,language} from '../lib/i18n';
 import {displayPath} from '../lib/domain';
 import {spaces,refreshSpaces,syncRequest,syncError,syncLabel,syncSize,syncNow,type SyncRow} from '../lib/folder-sync';
 import Modal from './ui/Modal.svelte';
 import FolderSyncCredential from './FolderSyncCredential.svelte';
 import FolderSyncHistory from './FolderSyncHistory.svelte';
 import JoinFolderSync from './JoinFolderSync.svelte';
 import FolderSyncDialog from './FolderSyncDialog.svelte';
 export let onJoined:((path:string)=>void)|undefined=undefined;
 let recovering=false,binding=false;
 export let onOpen:((path:string)=>Promise<void>)|undefined=undefined;
 let selected:SyncRow|null=null;
 let error='',loading=true,batch=false;
 let pending=new Set<string>();
 $:groups=[
  {name:'我创建的',rows:$spaces.filter(r=>r.manager&&!r.archived)},
  {name:'我加入的',rows:$spaces.filter(r=>!r.manager&&!r.archived)},
  {name:'本地历史版本',rows:$spaces.filter(r=>r.archived)}
 ];
 $:format=new Intl.DateTimeFormat($language,{month:'short',day:'numeric',hour:'2-digit',minute:'2-digit'});
 $:available=new Set($spaces.filter(row=>row.path&&!row.archived&&!row.missing&&row.plan.error!=='access_required'&&!row.plan.paused&&!row.progress&&!row.plan.report?.review&&!pending.has(row.sid)).map(row=>row.sid));
 async function load(){
  error='';loading=true;
  try{await refreshSpaces()}catch(e){error=syncError(e)}finally{loading=false}
 }
 async function run(sid:string){
  pending=new Set(pending).add(sid);
  try{await syncNow(sid)}catch(e){error=syncError(e)}finally{pending.delete(sid);pending=new Set(pending)}
 }
 async function runAll(){
  batch=true;error='';
  try{
   const ids=await syncRequest<string[]>('available');
   for(const sid of ids){
    if(available.has(sid))await run(sid);
   }
  }catch(e){error=syncError(e)}finally{batch=false}
 }
 onMount(()=>{void load()});
</script>

<section class="sync-settings">
 <header class="settings-page-heading">
  <div class="sync-heading"><h2>{$t('同步设置')}</h2><SyncEncryption/></div>
  <Button.Root type="button" class="outline" disabled={batch||loading||!available.size} onclick={runAll}>{@html icon('refresh')}{$t(batch?'正在同步':'全部同步')}</Button.Root>
 </header>
 {#if error}<div class="form-error" role="alert">{$t(error)} <Button.Root type="button" onclick={load}>{$t('重试')}</Button.Root></div>{/if}
 {#if !loading&&!$spaces.length&&!error}
  <div class="empty">{@html icon('refresh')}
   <strong>{$t('还没有同步文件夹')}</strong>
   <p>{$t('右键文件夹选择「同步」，或右键空白处选择「加入同步」。')}</p>
  </div>
 {/if}
 {#each groups as group}
  {#if group.rows.length}
   <section class="sync-group">
    <h3>{$t(group.name)}</h3>
    <div class="group-list">
     {#each group.rows as row (row.sid)}
      <article>
       <div class="top">
        <Button.Root class="name" type="button" title={displayPath(row.path||row.name)} onclick={()=>{if(row.path&&onOpen&&!row.missing&&!row.archived)void onOpen(row.path);else selected=row}}>
         {@html icon(row.archived?'history':'folder')}<span>{row.name}</span>
        </Button.Root>
        {#if !row.archived&&row.path}
         <Button.Root type="button" class="icon-button" title={$t('立即同步')} aria-label={$t('立即同步')} disabled={batch||!available.has(row.sid)} onclick={()=>{error='';void run(row.sid)}}>{@html icon('refresh')}</Button.Root>
        {/if}
        <Button.Root type="button" class="outline" onclick={()=>selected=row}>{$t(row.archived?'查看':row.path?'详情':'继续设置')}</Button.Root>
       </div>
       {#if !row.archived}
        <p class="facts"><span>{$t(row.mode==='one'?'单向同步':'双向同步')}</span><span>{$t(syncLabel(row))}</span>
         {#if row.path}<span>{syncSize(row.bytes)} / 100 MB</span><span>{$t('{value0} 个文件',{value0:row.files})}</span>{/if}
        </p>
        {#if row.path}
         <p class="time"><span>{$t('上次同步')} · {row.plan.last?format.format(row.plan.last*1000):'—'}</span>
          <span>{$t('下次同步')} · {row.plan.next?format.format(row.plan.next*1000):row.plan.manual?$t('仅手动'):'—'}</span></p>
        {/if}
       {/if}
      </article>
     {/each}
    </div>
   </section>
  {/if}
 {/each}
 <Button.Root class="recovery" type="button" onclick={()=>recovering=true}>{@html icon('undo')}{$t('恢复管理权限')}</Button.Root>
</section>
{#if recovering}
 <FolderSyncCredential onClose={()=>recovering=false} onRecovered={space=>{recovering=false;selected=$spaces.find(s=>s.sid===space.sid)!}}/>
{:else if selected?.archived}
 <FolderSyncHistory row={selected} onClose={()=>selected=null}/>
{:else if selected&&!selected.path}
 <Modal label={$t('选择保存位置')} onClose={()=>{if(!binding)selected=null}}>
  <div class="dialog-head"><h2>{$t('选择保存位置')}</h2></div>
  <JoinFolderSync pending={selected} bind:busy={binding} onClose={()=>selected=null} {onJoined}/>
 </Modal>
{:else if selected}
 <FolderSyncDialog sid={selected.sid} path={selected.path||''} onClose={()=>selected=null}/>
{/if}
<style>
 .sync-heading{display:flex;align-items:center;flex-wrap:wrap;gap:6px 10px}
 .sync-settings .sync-heading h2{margin:0}
 .settings-page-heading{flex-wrap:wrap}
 .settings-page-heading,.top{display:flex;align-items:center;justify-content:space-between;gap:8px}
 .sync-settings :global(button.outline){display:inline-flex;align-items:center;justify-content:center;font-size:13px;gap:6px}
 .sync-settings :global(button.recovery){display:flex;margin:20px 0 0 auto;font-size:13px;gap:6px;color:var(--color-secondary);padding:4px}
 .sync-group{margin-top:22px}
 .sync-group h3{font-size:14px;font-weight:600;margin-bottom:9px}
 .group-list{background:var(--color-paper);border:1px solid var(--color-rule);border-radius:12px;overflow:hidden}
 article{padding:13px 16px 15px}
 article+article{border-top:1px solid var(--color-rule)}
 .top :global(button.name){display:flex;align-items:center;justify-content:flex-start;gap:8px;min-width:0;max-width:75%;font-size:14px;font-weight:550;text-align:left;margin-right:auto;padding:3px 0}
 .top :global(button.name:hover span){text-decoration:underline}
 .top span{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
 .top :global(button:not(.name)),.top :global(svg){flex-shrink:0}
 .facts,.time{display:flex;gap:3px 16px;flex-wrap:wrap;margin:5px 0 0 24px;font-size:12px;line-height:1.6;color:var(--color-secondary)}
 .facts span:nth-child(2){color:var(--color-ink)}
 .empty{display:grid;justify-items:center;gap:10px;padding:70px 12px;text-align:center;color:var(--color-secondary);font-size:13px}
 .empty strong{font-size:15px;color:var(--color-ink)}
 .empty :global(svg){width:26px;height:26px}
 .form-error{color:var(--color-danger-text);font-size:13px;margin:12px 0}
</style>
