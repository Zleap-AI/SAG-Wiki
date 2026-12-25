<script lang="ts">
 import {tick,onDestroy} from 'svelte';
 import {Button} from 'bits-ui';
 import Modal from './ui/Modal.svelte';
 import Timestamp from './Timestamp.svelte';
 import Input from './ui/Input.svelte';
 import {icon} from '../lib/icons';
 import {t} from '../lib/i18n';
 import {conversationPage,historyPageSize,loadNextPage,type HistoryItem} from '../lib/conversation-history';
 export let conversations:HistoryItem[];
 export let help:boolean;
 export let onClose:()=>void;
 export let onSelect:(conversation:HistoryItem)=>Promise<void>;
 let query='',selected=0,list:HTMLDivElement;
 let results:HistoryItem[]=[],busy=false,more=false,failure='',request=0;
 let timer:ReturnType<typeof setTimeout>;
 $:matches=query.trim()?results:conversations;
 onDestroy(()=>{clearTimeout(timer);request++});
 async function search(id:number,offset:number){
  busy=true;
  try{
   const page=await conversationPage(help,offset,historyPageSize,query.trim());
   if(id!==request)return;
   results=offset?[...results,...page]:page;
   more=page.length===historyPageSize;
  }catch(e){if(id===request)failure=$t(String(e))}
  finally{if(id===request)busy=false}
 }
 function changed(event:Event){
  query=(event.target as HTMLInputElement).value;
  selected=0;list.scrollTop=0;results=[];more=false;failure='';
  clearTimeout(timer);
  const id=++request;
  busy=!!query.trim();
  if(busy)timer=setTimeout(()=>search(id,0),180);
 }
 async function key(event:KeyboardEvent){
  if(event.isComposing||event.keyCode===229)return;
  if(event.key==='Enter'){event.preventDefault();if(matches[selected])await onSelect(matches[selected])}
  else if(event.key==='ArrowDown'||event.key==='ArrowUp'){
   event.preventDefault();selected=Math.max(0,Math.min(matches.length-1,selected+(event.key==='ArrowDown'?1:-1)));await tick();list.querySelector<HTMLElement>('[aria-selected="true"]')?.scrollIntoView({block:'nearest'});
  }
 }
</script>
<Modal label={$t('会话列表')} class="history-search-dialog" {onClose}>
 <div class="dialog-head"><h2>{$t('会话列表')}</h2><Button.Root class="icon-button" aria-label={$t('关闭会话列表')} onclick={onClose}>{@html icon('close')}</Button.Root></div>
 <div class="history-search-input">{@html icon('search')}<Input data-autofocus aria-label={$t('搜索会话')} placeholder={$t('搜索会话标题和内容…')} role="combobox" aria-expanded={true} aria-controls="history-search-results" aria-autocomplete="list" aria-activedescendant={matches[selected]?`history-result-${matches[selected].id}`:undefined} bind:value={query} oninput={changed} onkeydown={key}/></div>
 <div class="history-search-results" id="history-search-results" role="listbox" aria-label={$t('会话列表')} bind:this={list}>
  {#each matches as item,i(item.id)}<Button.Root id={`history-result-${item.id}`} class="history-search-result" role="option" tabindex={-1} aria-selected={i===selected} onclick={()=>onSelect(item)}>{@html icon('chat')}<span><strong>{item.title}</strong>{#if item.snippet}<small>{item.snippet}</small>{/if}</span><Timestamp value={item.updated}/></Button.Root>
  {/each}
  {#if failure}<p role="alert">{failure}</p>
  {:else if busy}<p class="history-search-empty">{$t('正在加载…')}</p>
  {:else if !matches.length}<p class="history-search-empty">{$t('没有找到相关会话')}</p>
  {:else if more}
   <button type="button" use:loadNextPage={()=>search(request,results.length)} onclick={()=>search(request,results.length)}>{$t('加载更多')}</button>
  {/if}
 </div>
</Modal>
<style>
 :global(.history-search-dialog){width:640px;max-width:calc(100vw - 48px);display:flex;flex-direction:column;overflow:hidden}
 :global(.history-search-dialog .dialog-head){display:flex;align-items:center;justify-content:space-between;padding:18px 20px 12px;flex-shrink:0}
 .history-search-input{display:flex;align-items:center;gap:9px;margin:0 20px 12px;padding:10px 12px;border:1px solid var(--color-rule);border-radius:9px;background:var(--color-panel)}
 .history-search-input :global(.icon){width:17px;height:17px;color:var(--color-muted);flex-shrink:0}
 .history-search-input :global(input){flex:1;padding:0;border:0;background:transparent;outline:none}
 .history-search-input:focus-within{border-color:var(--color-focus)}
 .history-search-results{min-height:120px;max-height:55vh;overflow:auto;padding:0 10px 10px;overscroll-behavior:contain}
 .history-search-results :global(.history-search-result){display:flex;align-items:flex-start;gap:10px;width:100%;padding:12px 10px;text-align:left;border-radius:8px}
 .history-search-results :global(.history-search-result[aria-selected=true]),.history-search-results :global(.history-search-result:hover){background:var(--color-hover)}
 .history-search-results :global(.history-search-result>.icon){width:17px;height:17px;flex-shrink:0;color:var(--color-secondary);margin-top:2px}
 .history-search-results :global(.history-search-result>span){display:flex;flex:1;min-width:0;flex-direction:column;gap:4px}
 .history-search-results :global(strong){font-weight:550;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 .history-search-results :global(small){font-size:var(--text-caption);color:var(--color-secondary);line-height:1.5;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;overflow-wrap:anywhere}
 .history-search-empty{padding:26px 12px;text-align:center;color:var(--color-muted);font-size:var(--text-ui)}
</style>
