<script lang="ts">
 import Modal from './ui/Modal.svelte';
 import Textarea from './ui/Textarea.svelte';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {importLink} from '../lib/link-import';

 let {folder,onClose,onSaved}:{folder:string;onClose:()=>void;onSaved:()=>Promise<void>}=$props();
 type Row={url:string;status:'等待处理'|'正在导入…'|'已导入'|'失败'|'已取消';name:string;error:string;missingImages:number};
 let input=$state(''),rows=$state<Row[]>([]),busy=$state(false),stopped=$state(false);
 function start(){
  const urls=new Set(input.split(/\r?\n/).map(line=>line.trim()).filter(Boolean));
  rows=Array.from(urls,url=>({url,status:'等待处理',name:'',error:'',missingImages:0}));
  void run(rows);
 }
 async function run(batch:Row[]){
  busy=true;stopped=false;
  try{
   for(const row of batch){
    if(stopped){row.status='已取消';continue}
    row.status='正在导入…';row.error='';
    try{
     const result=await importLink(folder,row.url);
     row.name=result.name;row.missingImages=result.missingImages;
     row.status='已导入';
    }catch(error){
     row.status='失败';
     row.error=$t(error instanceof Error?error.message:String(error));
    }
   }
   if(batch.some(row=>row.status==='已导入'))await onSaved();
  }finally{busy=false}
 }
</script>
<Modal class="link-import new-document-dialog" label={$t('导入链接')} onClose={()=>{if(!busy)onClose()}}>
 <div class="dialog-head">
  <h2>{$t('导入链接')}</h2>
  <button class="icon-button" aria-label={$t('关闭')} disabled={busy} onclick={onClose}>{@html icon('close')}</button>
 </div>
 <div class="dialog-body">
  {#if !rows.length}
   <Textarea data-autofocus rows={6} spellcheck="false" bind:value={input} aria-label={$t('导入链接')} placeholder={$t('粘贴网页链接，每行一个')}/>
  {:else}
   <ul aria-live="polite">
    {#each rows as row}
     <li>
      <div><span title={row.url}>{row.name||row.url}</span>
       {#if row.error}<div class="issue">{row.error}</div>
       {:else if row.missingImages}<small>{$t('{value0} 张图片未下载，已保留原链接',{value0:row.missingImages})}</small>{/if}
      </div>
      {#if row.status==='失败'||row.status==='已取消'}
       <button class="outline" disabled={busy} onclick={()=>run([row])}>{$t('重试')}</button>
      {:else}<span>{$t(row.status)}</span>{/if}
     </li>
    {/each}
   </ul>
  {/if}
 </div>
 <div class="dialog-footer">
  {#if !rows.length}
   <button onclick={onClose}>{$t('取消')}</button>
   <button class="primary" disabled={!input.trim()} onclick={start}>{$t('导入')}</button>
  {:else}
   <span>{rows.filter(row=>row.status==='已导入').length} / {rows.length} {$t('已导入')}</span>
   {#if busy}<button disabled={stopped||!rows.some(row=>row.status==='等待处理')} onclick={()=>stopped=true}>{$t('停止')}</button>
   {:else}<button class="primary" onclick={onClose}>{$t('完成')}</button>{/if}
  {/if}
 </div>
</Modal>
<style>
 .dialog-body :global(textarea){display:block;width:100%;padding:10px 12px;line-height:1.65;border:1px solid var(--color-rule);background:var(--color-paper);border-radius:8px}
 ul{list-style:none;padding:0;margin:0;max-height:45vh;overflow:auto}
 li{display:flex;align-items:center;gap:16px;padding:10px 0;font-size:var(--text-ui)}
 li+li{border-top:1px solid var(--color-rule)}
 li>div{flex:1;min-width:0}
 li>div>span{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
 .issue{color:var(--color-danger);font-size:var(--text-caption);overflow-wrap:anywhere}
 small{color:var(--color-secondary);font-size:var(--text-caption)}
 li>span,.dialog-footer>span{color:var(--color-secondary);font-size:var(--text-ui)}
 .dialog-footer>span{margin-right:auto}
</style>
