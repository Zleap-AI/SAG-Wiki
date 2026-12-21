<script lang="ts">
 import {onMount,onDestroy,tick} from 'svelte';
 import {t} from '../lib/i18n';
 import {api} from '../lib/api';
 import {basename,dirname} from '../lib/domain';
 import {icon} from '../lib/icons';
 import {passage,searchPassage,type Passage} from '../lib/excerpts';
 import {splitFrontmatter} from '../lib/markdown-source';
 import {requestId} from '../lib/web-connection';
 import type {FileInfo,Candidate,QuickSearchPage,Document} from '../lib/types';

 export let files:FileInfo[];
 export let currentPath='';
 export let inlineQuery:string|undefined=undefined;
 export let recentDocuments:string[];
 export let anchor:()=>{left:number;top:number;bottom:number};
 export let onPick:(source:Passage)=>void;
 export let onClose:(restoreFocus:boolean)=>void;

 let field:HTMLInputElement,options:HTMLDivElement,query='',composing=false;
 let compositionEndedAt=-Infinity;
 const pageSize=20;
 let limit=pageSize;
 let panel:HTMLDivElement,active=0,loading=false,reading=false,error='';
 let results:Candidate[]=[],timer:ReturnType<typeof setTimeout>,current='';
 function catalog(files:FileInfo[],recent:string[]){
  const names=new Map<string,string[]>();
  const items=files.map(file=>{
   const path=file.source_path||file.path,name=basename(path);
   if(!names.has(name))names.set(name,[]);
   names.get(name)!.push(path);
   return {file,name:name.toLowerCase(),path:path.replaceAll('\\','/').toLowerCase()};
  });
  const folders=new Map<string,string>();
  for(const paths of names.values()){
   if(paths.length<2)continue;
   const parents=paths.map(path=>dirname(path).split(/[\\/]/));
   let depth=1;
   let labels=parents.map(parts=>parts.at(-1)!);
   while(new Set(labels).size<paths.length&&parents.some(parts=>parts.length>depth)){
    depth++;
    labels=parents.map(parts=>parts.slice(-depth).join('/'));
   }
   paths.forEach((path,i)=>folders.set(path,labels[i]));
  }
  const byPath=new Map(items.map(item=>[item.file.path,item]));
  const first=recent.flatMap(path=>byPath.get(path)??[]);
  return {items:[...first,...items.filter(item=>!recent.includes(item.file.path))],folders};
 }
 function otherDocument(item:FileInfo|Candidate,path:string){
  return !path||(item.path!==path&&item.source_path!==path);
 }
 $:index=catalog(files.filter(file=>otherDocument(file,currentPath)),recentDocuments);
 $:if(inlineQuery!==undefined){
  query=inlineQuery;
  if(panel)place();
 }
 $:term=query.trim().replaceAll('\\','/').toLowerCase();
 $:search(query.trim(),currentPath);
 $:matches=term?[...index.items.filter(item=>item.name.includes(term)),
  ...index.items.filter(item=>!item.name.includes(term)&&item.path.includes(term))]:index.items;
 $:found=matches.slice(0,limit);
 $:choices=[...found.map(item=>item.file),...results];
 function more(){
  active=found.length;
  limit+=pageSize;
  reveal();
 }
 function reveal(){
  void tick().then(()=>panel?.querySelector('[aria-selected=true]')?.scrollIntoView({block:'nearest'}));
 }
 function search(term:string,path:string){
  clearTimeout(timer);
  current=requestId();const id=current;
  active=0;limit=pageSize;results=[];error='';loading=!!term;reading=false;
  if(options)options.scrollTop=0;
  if(term)timer=setTimeout(async()=>{
   try{
    const page=await api<QuickSearchPage>('search_quick',{id,query:term,scope:[],page:1});
    if(id===current)results=page.hits.flatMap(hit=>'candidate' in hit&&otherDocument(hit.candidate,path)?[hit.candidate]:[]);
   }catch(e){if(id===current)error=String(e)}
   finally{if(id===current)loading=false}
  },220);
 }
 async function choose(item:FileInfo|Candidate){
  if(reading)return;
  const id=current;
  reading=true;
  try{
   const doc=await api<Document>('read_document',{path:item.path});
   if(id!==current)return;
   if('hash' in item){
    if(doc.hash!==item.hash){error=$t('原文已更新，请重新搜索。');return}
    onPick(searchPassage(doc,item));
   }else{
    const {prefix,body}=splitFrontmatter(doc.body);
    const first=body.search(/\S/);
    if(first<0){error=$t('文档没有正文');return}
    const start=prefix.length+first;
    const title=doc.body.slice(start).split('\n',1)[0].slice(0,180);
    onPick({...passage(doc,start,start+title.length,title),file:true});
   }
  }catch(e){if(id===current)error=String(e)}
  finally{if(id===current)reading=false}
 }
 export function compositionEnded(){compositionEndedAt=performance.now()}
 export function releaseEnter(){compositionEndedAt=-Infinity}
 export function handleKey(event:KeyboardEvent){
  if(event.target===field)event.stopPropagation();
  if(composing||event.isComposing||event.keyCode===229||event.ctrlKey||event.metaKey||event.altKey||event.shiftKey)return false;
  if(event.key==='Escape')onClose(true);
  else if(event.key==='Enter'&&performance.now()-compositionEndedAt<100){event.preventDefault();return true}
  else if(event.key==='Enter'&&choices.length)void choose(choices[active]);
  else if(event.key==='ArrowDown'&&active===choices.length-1&&found.length<matches.length)more();
  else if((event.key==='ArrowDown'||event.key==='ArrowUp')&&choices.length){
   active=(active+(event.key==='ArrowDown'?1:-1)+choices.length)%choices.length;
   reveal();
  }else return false;
  event.stopPropagation();
  event.preventDefault();
  return true;
 }

 function place(){
  const rect=anchor();
  const menu=panel;
  const above=rect.top-16,below=innerHeight-rect.bottom-16;
  const up=below<270&&above>below;
  menu.style.maxHeight=Math.min(270,up?above:below)+'px';
  menu.style.left=Math.max(10,Math.min(rect.left,innerWidth-menu.offsetWidth-10))+'px';
  menu.style.top=up?'auto':rect.bottom+6+'px';
  menu.style.bottom=up?innerHeight-rect.top+6+'px':'auto';
 }
 function scroll(event:Event){if(!panel.contains(event.target as Node))place()}
 onMount(()=>{
  place();
  if(inlineQuery===undefined)field.focus({preventScroll:true});
  window.addEventListener('scroll',scroll,true);
  return ()=>window.removeEventListener('scroll',scroll,true);
 });
 onDestroy(()=>{clearTimeout(timer);current=''});
</script>

<svelte:window on:resize={place} on:pointerdown|capture={event=>{if(!panel.contains(event.target as Node))onClose(false)}}/>
<div class="reference-picker" bind:this={panel} role="dialog" aria-label={$t('插入引用')}>
 <div class="picker-search">
  {@html icon('search')}
  <input bind:this={field} value={inlineQuery??''} placeholder={$t('搜索文件或段落')} aria-label={$t('搜索文件或段落')}
   autocomplete="off" spellcheck="false" role="combobox" aria-expanded="true" aria-controls="reference-results"
   aria-activedescendant={choices.length?'reference-option-'+active:undefined}
   on:compositionstart={()=>composing=true}
   on:compositionend={()=>{composing=false;compositionEnded();query=field.value}}
   on:keyup={event=>{if(event.key==='Enter')releaseEnter()}}
   on:input={()=>{if(!composing)query=field.value}}
   on:keydown={handleKey} on:blur={event=>{if(event.relatedTarget)onClose(false)}}/>
 </div>
 <div class="options" bind:this={options} id="reference-results" role="listbox" aria-label={$t('搜索文件或段落')}>
 {#if error}<p role="alert">{$t(error)}</p>{/if}
 {#each choices as item,i}
  {@const path=item.source_path||item.path}
  {@const name=basename(path)}
  {@const passage='content' in item}
  {#if term&&i===0&&!passage}<p>{$t('文件')}</p>{/if}
  {#if i===found.length}<p>{$t('段落')}</p>{/if}
  <button type="button" role="option" id={"reference-option-"+i} aria-selected={active===i} tabindex="-1"
   on:mousedown|preventDefault on:mousemove={()=>active=i} on:click={()=>choose(item)}>
   {@html icon(passage?'blockquote':'file')}
   <span><strong>{name}</strong>
    {#if index.folders.has(path)}<small title={path}>{index.folders.get(path)}</small>{/if}
    {#if passage}<small class="snippet">{item.content}</small>{/if}
   </span>
  </button>
 {/each}
 {#if found.length<matches.length}
  <button type="button" role="option" aria-selected="false" tabindex="-1" on:mousedown|preventDefault on:click={more}>{$t('加载更多')}</button>
 {/if}
 {#if loading}<p>{$t('正在搜索…')}</p>
 {:else if term&&!choices.length&&!error}<p>{$t('未找到匹配项')}</p>{/if}
 </div>
</div>
<style>
 .reference-picker{position:fixed;z-index:80;width:min(336px,calc(100vw - 20px));display:flex;flex-direction:column;overflow:hidden;border:1px solid var(--color-rule);border-radius:11px;background:var(--color-paper);color:var(--color-ink);box-shadow:0 5px 22px var(--color-shadow)}
 .picker-search{display:flex;flex:none;align-items:center;gap:9px;padding:0 15px;height:40px}
 .picker-search :global(svg){width:15px;height:15px;flex:none;color:var(--color-secondary)}
 .picker-search input{width:100%;min-width:0;padding:0;background:none;border:0;outline:none;box-shadow:none;font-size:var(--text-ui);color:inherit}
 .options{min-height:0;overflow:auto;overscroll-behavior:contain}
 .options:has(button,p){padding:5px;border-top:1px solid var(--color-rule)}
 button{display:flex;align-items:flex-start;gap:9px;width:100%;padding:8px 10px;border-radius:6px;text-align:left;line-height:19px}
 button[aria-selected=true]{background:var(--color-panel)}
 button :global(svg){flex:none;width:15px;height:15px;margin-top:2px;color:var(--color-secondary)}
 span{display:flex;flex-wrap:wrap;min-width:0;column-gap:8px}
 strong,small{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
 strong{font-size:var(--text-ui);font-weight:500}
 small,p{font-size:var(--text-caption);color:var(--color-secondary)}
 small.snippet{width:100%}
 p{margin:8px 10px}
</style>
