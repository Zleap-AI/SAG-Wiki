<script lang="ts">
 import {onMount,tick} from 'svelte';
 import {api} from '../lib/api';
 import {t} from '../lib/i18n';
 import {copyText} from '../lib/web-connection';
 import type {Document as FileDocument,Draft} from '../lib/types';
 import {appendExcerpt,changeExcerpt,entriesOf,excerptRanges,selectedPassage,copyReference,type Excerpt} from '../lib/excerpts';

 export let doc:FileDocument|Draft;
 export let onAsk:(question:string)=>Promise<void>;
 export let onOpen:(path:string)=>void;
 export let onError:(message:string)=>void;
 let anchor:HTMLSpanElement,host:HTMLElement,panel:HTMLDivElement,field:HTMLTextAreaElement;
 let target:FileDocument|null=null,active:Excerpt|null=null;
 let highlights:{entry:Excerpt;range:Range}[]=[];
 let range:Range,quote='',value='',mode:'bar'|'thought'|'question'|''='',busy=false;
 let x=0,y=0,frame=0,disposed=false;

 function paint(){
  const entries=target?entriesOf(target.body):[];
  highlights=[];
  if(entries.length){
   const nodes:Text[]=[];
   const walker=document.createTreeWalker(host,NodeFilter.SHOW_TEXT);
   while(walker.nextNode())nodes.push(walker.currentNode as Text);
   const matches=excerptRanges(host.textContent!,entries);
   for(const {from,to,entry} of matches){
    const mark=new Range();
    let offset=0;
    for(const node of nodes){
     const end=offset+node.length;
     if(from>=offset&&from<end)mark.setStart(node,from-offset);
     if(to<=end){mark.setEnd(node,to-offset);break}
     offset=end;
    }
    highlights.push({entry,range:mark});
   }
  }
  if(CSS.highlights)CSS.highlights.set('sag-excerpt',new Highlight(...highlights.map(item=>item.range)));
 }
 async function show(next:typeof mode){
  mode=next;
  await tick();
  if(!panel||!mode)return;
  const rect=range.getBoundingClientRect(),width=panel.offsetWidth,height=panel.offsetHeight;
  x=Math.max(10,Math.min(innerWidth-width-10,rect.left+(rect.width-width)/2));
  y=Math.max(10,rect.top-height>18?rect.top-height-8:Math.min(innerHeight-height-10,rect.bottom+8));
  if(mode==='question')field.focus({preventScroll:true});
 }
 function open(entry:Excerpt,mark:Range){
  active=entry;value=entry.thought;range=mark;
  window.getSelection()?.removeAllRanges();
  void show('thought');
 }
 function select(event:MouseEvent|KeyboardEvent){
  if(busy||panel?.contains(event.target as Node)||!host.contains(event.target as Node))return;
  const selection=window.getSelection();
  if(selection?.rangeCount&&!selection.isCollapsed&&selection.toString().trim()){
   const selected=selection.getRangeAt(0);
   if(!host.contains(selected.commonAncestorContainer))return;
   range=selected.cloneRange();quote=selection.toString().trim();
   active=null;value='';void show('bar');
  }else if(event instanceof MouseEvent){
   const mark=highlights.find(item=>[...item.range.getClientRects()].some(r=>event.clientX>=r.left&&event.clientX<=r.right&&event.clientY>=r.top&&event.clientY<=r.bottom));
   if(mark)open(mark.entry,mark.range);
  }
 }
 function chosen(){
  const prefix=new Range();
  prefix.selectNodeContents(host);prefix.setEnd(range.startContainer,range.startOffset);
  const pieces=host.querySelectorAll<HTMLElement>('.reader-piece[data-state="rendered"]');
  return selectedPassage(doc,host.textContent!,prefix.toString().length,range.toString().length,quote,
   pieces.length?Number(pieces[0].dataset.from):undefined,pieces.length?Number(pieces[pieces.length-1].dataset.to):undefined);
 }
 async function copy(reference:boolean){
  try{
   if(reference)copyReference(chosen());else await copyText(quote);
   mode='';window.getSelection()?.removeAllRanges();
  }catch(e){onError($t(e instanceof Error?e.message:String(e)))}
 }
 async function write(file:FileDocument,body:string){
  target=await api<FileDocument>('save_document',{path:file.path,body,expectedHash:file.hash||null});
  if(!disposed)paint();
 }
 async function collect(){
  busy=true;
  try{
   const existing=highlights.find(h=>h.range.toString()===range.toString()&&h.range.compareBoundaryPoints(Range.START_TO_START,range)===0);
   if(existing){open(existing.entry,existing.range);return}
   const selected=chosen();
   const file=await api<FileDocument>('excerpt_target',{path:doc.path,create:true});
   const duplicate=entriesOf(file.body).find(entry=>entry.start_byte===selected.start_byte&&entry.text===selected.text);
   if(duplicate){target=file;open(duplicate,range);return}
   const result=appendExcerpt(file,selected);
   await write(file,result.body);
   if(!disposed)open(result.entry,range);
  }catch(e){onError($t(e instanceof Error?e.message:String(e)))}finally{busy=false}
 }
 async function finish(remove=false){
  if(busy)return;
  busy=true;
  try{
   if(mode==='thought'&&target&&active&&(remove||value.trim()!==active.thought)){
    await write(target,changeExcerpt(target.body,active,remove?null:value));
   }
   mode='';
  }catch(e){onError($t(e instanceof Error?e.message:String(e)))}finally{busy=false}
 }
 function outside(event:Event){
  if(mode&&!panel?.contains(event.target as Node))void finish();
 }
 async function ask(){
  mode='';
  await onAsk('> '+quote.replace(/\n/g,'\n> ')+'\n\n'+value.trim());
 }
 onMount(()=>{
  host=anchor.parentElement!.querySelector<HTMLElement>('#rich-editor .tiptap,.search-preview-body')!;
  const observer=new MutationObserver(()=>{
   if(!target)return;
   cancelAnimationFrame(frame);frame=requestAnimationFrame(paint);
  });
  observer.observe(host,{childList:true,subtree:true});
  void api<FileDocument|null>('excerpt_target',{path:doc.path,create:false}).then(file=>{
   if(!disposed&&!target&&file?.body){target=file;paint()}
  }).catch(e=>{if(!disposed)onError($t(e instanceof Error?e.message:String(e)))});
  function scroll(){if(mode==='bar')mode='';else if(mode)void show(mode)}
  document.addEventListener('scroll',scroll,true);
  return ()=>{
   disposed=true;cancelAnimationFrame(frame);observer.disconnect();
   document.removeEventListener('scroll',scroll,true);
   CSS.highlights?.delete('sag-excerpt');
  };
 });
</script>

<svelte:window on:pointerdown={outside} on:mouseup={select} on:keyup={event=>{if(event.key==='Escape')mode='';else if(event.shiftKey)select(event)}}/>
<span hidden bind:this={anchor}></span>
{#if mode}
 <div class="reading-actions" bind:this={panel} style:left={x+'px'} style:top={y+'px'}>
  {#if mode==='bar'}
   <div class="actions" role="group" aria-label={$t('选中文字')}>
    <button disabled={busy} on:click={()=>copy(false)}>{$t('复制')}</button>
    <button disabled={busy} on:click={()=>copy(true)}>{$t('复制引用')}</button>
    <button disabled={busy} on:click={()=>show('question')}>{$t('提问')}</button>
    <button disabled={busy} on:click={collect}>{$t('摘录')}</button>
   </div>
  {:else}
   <form on:submit|preventDefault={()=>mode==='question'?ask():finish()}>
    <textarea bind:this={field} bind:value rows="3" aria-label={$t(mode==='question'?'提问':'我的想法')} placeholder={$t(mode==='question'?'对选中内容提问…':'写下你的想法…')} disabled={busy}></textarea>
    <div class="actions">
     {#if mode==='thought'}
      <button type="button" class="remove" disabled={busy} on:click={()=>finish(true)}>{$t('取消摘录')}</button>
      <button type="button" disabled={busy} on:click={async()=>{await finish();if(!mode&&target)onOpen(target.path)}}>{$t('打开摘录')}</button>
     {:else}
      <button type="button" on:click={()=>mode=''}>{$t('取消')}</button>
     {/if}
     <button class="primary" type="submit" disabled={busy||mode==='question'&&!value.trim()}>{$t(mode==='question'?'发送':'完成')}</button>
    </div>
   </form>
  {/if}
 </div>
{/if}
<style>
 :global(::highlight(sag-excerpt)){background-color:rgba(247,190,44,.34)}
 .reading-actions{position:fixed;z-index:80;border:1px solid var(--color-rule);border-radius:10px;background:var(--color-paper);color:var(--color-ink);box-shadow:0 5px 22px var(--color-shadow);padding:4px;font-size:var(--text-ui)}
 .actions{display:flex;gap:2px;align-items:center}
 button{border-radius:6px;padding:6px 10px;white-space:nowrap;font-size:inherit}
 button:not(.primary):hover{background:var(--color-panel)}
 form{width:min(300px,80vw);padding:6px}
 form .actions{justify-content:flex-end}
 textarea{display:block;width:100%;resize:none;background:transparent;padding:4px;color:inherit;border:0;outline:none;font:inherit;line-height:1.6;margin-bottom:8px}
 .remove{margin-right:auto;color:var(--color-secondary)}
 .remove:hover{color:#c54343}
</style>
