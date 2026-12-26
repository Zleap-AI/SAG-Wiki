<script lang="ts">
 import {Button} from 'bits-ui';
 import {icon} from '../lib/icons';
 import {t,language,interfaceLocales} from '../lib/i18n';
 import {onMount} from 'svelte';
 import {conversationPage,historyGroup,loadNextPage,type HistoryItem} from '../lib/conversation-history';
 import Modal from './ui/Modal.svelte';
 import Timestamp from './Timestamp.svelte';

 export let conversations:HistoryItem[];
 export let activeId:string|undefined;
 export let onOpen:(conversation:HistoryItem)=>void;
 export let onMenu:(event:MouseEvent,conversation:HistoryItem)=>void;
 export let onSearch:()=>void;
 export let onDelete:(ids:string[])=>Promise<boolean>;
 export let help:boolean,more:boolean,loading:boolean;
 export let onMore:()=>void;

 let selecting=false,confirming=false,busy=false;
 let selected=new Set<string>(),pool:HistoryItem[]|null=null,today=new Date(),failure='';
 onMount(()=>{
  const refresh=()=>today=new Date();
  const timer=setInterval(refresh,60000);
  window.addEventListener('focus',refresh);
  return ()=>{clearInterval(timer);window.removeEventListener('focus',refresh)};
 });
 $: month=new Intl.DateTimeFormat(interfaceLocales[$language].format,{year:'numeric',month:'long'});
 $: sections=groupRows(conversations,today,month);
 $: groups=pool?groupRows(pool,today,month):sections;
 $: ids=(pool??conversations).filter(c=>selected.has(c.id)).map(c=>c.id);
 $: all=ids.length===(pool??conversations).length;
 function groupRows(rows:HistoryItem[],day:Date,formatter:Intl.DateTimeFormat){
  const grouped=new Map<string,HistoryItem[]>();
  for(const row of rows){
   const label=historyGroup(row.updated,day,formatter);
   if(!grouped.has(label))grouped.set(label,[]);
   grouped.get(label)!.push(row);
  }
  return grouped;
 }
 async function begin(){
  failure='';
  if(more){
   busy=true;
   try{pool=await conversationPage(help,0,null)}
   catch(e){failure=$t(String(e));return}
   finally{busy=false}
  }
  selecting=true;
 }
 function toggle(rows:HistoryItem[]){
  const clear=rows.every(c=>selected.has(c.id));
  for(const c of rows){if(clear)selected.delete(c.id);else selected.add(c.id)}
  selected=new Set(selected);
 }
 function cancel(){
  selecting=false;
  pool=null;
  selected=new Set();
 }
 async function remove(){
  confirming=false;
  busy=true;
  try{if(await onDelete(ids))cancel();}
  finally{busy=false}
 }
</script>

<section class="recent-conversations" class:selecting aria-label={$t('会话列表')}>
 {#if failure}<p role="alert">{failure}</p>{/if}
 <div class="recent-heading">
  {#if selecting}
   <div class="history-actions">
    <Button.Root disabled={busy} onclick={()=>toggle(pool??conversations)}>{$t(all?'清空选择':'全选')}</Button.Root>
    <span aria-live="polite">{$t('已选 {value0} 项',{value0:ids.length})}</span>
   </div>
   <div class="history-actions">
    <Button.Root class="history-delete" disabled={busy||!ids.length} onclick={()=>confirming=true}>{@html icon('delete')}{$t('删除')}</Button.Root>
    <Button.Root disabled={busy} onclick={cancel}>{$t('取消')}</Button.Root>
   </div>
  {:else}
   <div class="history-actions">
    <Button.Root class="icon-button" title={$t('搜索会话')} aria-label={$t('搜索会话')} onclick={onSearch}>{@html icon('search')}</Button.Root>
    <Button.Root class="icon-button" title={$t('多选')} aria-label={$t('多选')} disabled={busy} onclick={begin}>{@html icon('tasks')}</Button.Root>
   </div>
  {/if}
 </div>
 <div class="recent-list">
  {#each sections as [label,rows](label)}
   {@const group=groups.get(label)??rows}
   <div class="history-section">
    <div class="history-group">
     {#if selecting}
      {@const checked=group.every(c=>selected.has(c.id))}
      <Button.Root disabled={busy} aria-pressed={checked} onclick={()=>toggle(group)}>
       {@html icon(checked?'tasks':'stop')}{$t(label)} <span>{group.length}</span>
      </Button.Root>
     {:else}{$t(label)}{/if}
    </div>
    {#each rows as c(c.id)}
     {@const checked=selected.has(c.id)}
     <div class="history-row" class:active={selecting?checked:activeId===c.id}>
      {#if selecting}
       <Button.Root class="conversation-item" title={c.title} disabled={busy} aria-pressed={checked} onclick={()=>toggle([c])}>
        {@html icon(checked?'tasks':'stop')}<span>{c.title}</span><Timestamp value={c.updated}/>
       </Button.Root>
      {:else}
       <Button.Root class="conversation-item" title={c.title} onclick={()=>onOpen(c)}><span>{c.title}</span></Button.Root>
       <Timestamp value={c.updated}/>
       <Button.Root class="history-more" aria-label={$t('{value0} 的选项',{value0:c.title})} onclick={(e:MouseEvent)=>onMenu(e,c)}>{@html icon('more')}</Button.Root>
      {/if}
     </div>
    {/each}
   </div>
  {/each}
  {#if more}
   {#key conversations.length}
    <button class="history-more-page" type="button" use:loadNextPage={()=>{if(!loading)onMore()}} disabled={loading} onclick={onMore}>{$t(loading?'正在加载…':'加载更多')}</button>
   {/key}
  {/if}
 </div>
</section>

{#if confirming}
 <Modal label={$t('删除会话')} onClose={()=>confirming=false}>
  <div class="dialog-head"><h2>{$t('删除会话')}</h2></div>
  <div class="dialog-body"><p>{$t('确定删除选中的 {value0} 个会话吗？',{value0:ids.length})}</p></div>
  <div class="dialog-footer">
   <Button.Root data-autofocus onclick={()=>confirming=false}>{$t('取消')}</Button.Root>
   <Button.Root class="trash-confirm" disabled={!ids.length} onclick={remove}>{$t('删除')}</Button.Root>
  </div>
 </Modal>
{/if}

<style>
 .history-group{display:flex;align-items:center;min-height:32px;padding-inline:4px;color:var(--color-secondary);font-size:var(--text-ui);font-weight:600}
 .recent-conversations:not(.selecting) .history-group{position:sticky;top:0;z-index:1;background:var(--color-paper);padding-right:68px}
 .history-section+.history-section{margin-top:14px}
 .history-group :global(button){display:flex;align-items:center;gap:10px;min-height:28px;padding:0;color:inherit;font:inherit}
 .history-group :global(button:hover){color:var(--color-ink)}
 .history-group span{font-weight:400;color:var(--color-muted)}
 .history-more-page{display:block;margin:10px auto;color:var(--color-secondary);font-size:var(--text-ui)}
</style>
