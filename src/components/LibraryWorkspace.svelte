<script lang="ts">
 import {displayPath,inside,isImage,isPdf,isTextPreview,isBuiltinDocument,mediaKind} from '../lib/domain';
 import {entrySize,entryTime,entryType,type FileAction} from '../lib/file-details';
 import {onDestroy,tick} from 'svelte';
 import {dropFolder,highlightFolder} from '../lib/file-drop';
 import {web} from '../lib/web-connection';
 import {spaces,syncLabel} from '../lib/folder-sync';
 export let onManageSync:((sid:string,path:string)=>void)|undefined=undefined;
 $:syncing=!web&&scope?$spaces.find(row=>row.path&&!row.archived&&row.progress&&inside(scope,displayPath(row.path))):undefined;
 import {fileIndexState,indexStage} from '../lib/index-stages';
 import type {ConversionState,IndexTask} from '../lib/types';
 import {Button,DropdownMenu} from 'bits-ui';
 import {lazyFigure} from '../lib/figures';
 import FigureViewer from './FigureViewer.svelte';
 import ExploreView from './ExploreView.svelte';
 import LibraryStats from './LibraryStats.svelte';
 import WebLibraryActions from './WebLibraryActions.svelte';
 import Modal from './ui/Modal.svelte';
 import {indexTaskKey} from '../lib/stable-snapshot';
 import {t} from '../lib/i18n';import {icon} from '../lib/icons';import {basename,indexedSourcePath} from '../lib/domain';
 import type {AnswerFigure,Entry,FileInfo,Root,NoteSummary} from '../lib/types';import type {FileSort,LibrarySession} from '../lib/explore';
 import '../styles/explore.css';
 export let folderIcons:ReadonlyMap<string,string>=new Map();
 export let newestFirst=false;
 export let loadFolderTimes:(()=>Promise<Entry[]>)|undefined=undefined;
 export let folderTitle:string|undefined=undefined;
 export let scope:string;export let session:LibrarySession;export let entries:Entry[];export let reading:boolean;export let revision:number;
 export let totalFiles:number|undefined=undefined;
 export let indexedFiles:FileInfo[]=[];
 export let notes:NoteSummary[]=[];
 export let roots:Root[]=[];
 export let indexTasks:IndexTask[]=[];
 export let conversionStates:ConversionState[]=[];
 export let indexPaused=false;
 export let showIndexDetails=false;
 $:scopeRoot=scope?roots.filter(root=>inside(scope,displayPath(root.path))).sort((a,b)=>b.path.length-a.path.length)[0]:undefined;
 $:scopeTasks=scopeRoot?indexTasks.filter(task=>task.path===scopeRoot.path).sort((a,b)=>Number(a.kind==='enhancement')-Number(b.kind==='enhancement')):[];
 $:scopeTask=scopeTasks[0];
 $:scopeState=indexPaused&&(scopeTask||scopeRoot?.status==='pending')?'索引已暂停':scopeTask?(indexStage(scopeTask.stage)?.progress??'正在扫描文件'):scopeRoot?.status==='pending'||scopeRoot?.status==='indexing'?'等待后台处理':scopeRoot?.status==='error'?'索引失败':scopeRoot?.status==='partial'?'部分文件索引失败':'索引已完成';
 export let onIndexDetails:(()=>void)|undefined=undefined;
 export let onPauseChange:((paused:boolean)=>void)|undefined=undefined;
 export let ancestors:{name:string;path:string}[]=[];
 let pathWidth=0;
 $:parentLimit=Math.max(2,Math.floor(pathWidth/132)-1);
 $:hiddenParents=ancestors.length>parentLimit?ancestors.slice(1,ancestors.length-parentLimit+1):[];
 export let oncreatefolder:(()=>void)|undefined=undefined;
 export let onImportLinks:(()=>void)|undefined=undefined;
 export let onReceiveShare:(()=>void)|undefined=undefined;
 export let oncreate:(()=>void)|undefined=undefined;
 export let onManagePublication:((path:string)=>void)|undefined=undefined;
 export let onBlankMenu:((event:MouseEvent)=>void)|undefined=undefined;
 export let onadd:(()=>void)|undefined=undefined;
 export let webFolder:{path:string;canUpload:boolean}|undefined=undefined;
 export let creatingWebFolder=false;
 export let onWebFolderCreated:((path:string)=>Promise<void>)|undefined=undefined;
 export let onWebUploaded:(()=>Promise<void>)|undefined=undefined;
 export let onModeChange:(()=>void)|undefined=undefined;
 export let onSettings:(()=>void)|undefined=undefined;
 let conversionPrompt=false,fileFilter='all',promptPath='';
 // Index issues are reported per root as "path\nerror" pairs; find this file's reason.
 function issueFor(path:string):string{
  for(const root of roots){
   if(!root.error||!path.startsWith(root.path))continue;
   const lines=root.error.split('\n');
   const at=lines.indexOf(path);
   if(at>=0&&at+1<lines.length)return lines[at+1];
  }
  return '';
 }
 $:promptIssue=promptPath?issueFor(promptPath):'';
 $:promptProcessing=!!scopeTask||scopeRoot?.status==='pending'||scopeRoot?.status==='indexing';
 $:promptNeedsOcr=/OCR/.test(promptIssue);
 export let pasteRows:Entry[]=[];
 export let addingPaths:ReadonlySet<string>=new Set();
 export let removedPaths:ReadonlySet<string>=new Set();
 export let onpreview:((entry:Entry,unindexed:boolean)=>void)|undefined=undefined;
 export let onbrowse:(path:string)=>void;export let onopen:(path:string,terms:string[])=>void;export let onmenu:(event:MouseEvent,path:string,isRoot:boolean,file:boolean,selection?:Entry[])=>void;
 $:indexedByPath=new Map(indexedFiles.flatMap(file=>[[file.path,file],[indexedSourcePath(file.path,file.source_path),file]] as const));
 $:isIndexed=(path:string)=>indexedByPath.has(path)&&!removedPaths.has(path);
 $:conversionByPath=new Map(conversionStates.map(state=>[state.source,{index_status:state.status as FileInfo['index_status'],index_error:state.error,searchable:state.searchable}]));
 $:noteByPath=new Map(notes.map(note=>[note.path,note]));
 const attention=(note:NoteSummary)=>note.state==='changed'||note.state==='missing'||note.state==='unverified';
 $:scopeAttention=!!scope&&entries.some(entry=>!entry.directory&&!!noteByPath.get(entry.path)&&attention(noteByPath.get(entry.path)!));
 $:sortBy=session.sortBy??(newestFirst?'time':'name');
 const columnNames={name:'名称',time:'修改时间',size:'大小',type:'类型'};
 $:descending=session.descending?.[sortBy]??(sortBy==='time'||sortBy==='size');
 function sortColumn(column:FileSort){
  if(column===sortBy)session.descending={...session.descending,[column]:!descending};
  else session.sortBy=column;
 }
 $:directionAction=$t(descending?'切换为正序':'切换为倒序');
 $:sortAction=$t(sortBy==='name'?'按时间排序':'按名称排序');
 let searchOpen=false,query='',searchBox:HTMLInputElement,pane:HTMLElement;
 async function toggleSearch(open:boolean){
  searchOpen=open;
  if(open){await tick();searchBox.focus();searchBox.select()}
  else{query='';pane.focus({preventScroll:true})}
 }
 $:needle=query.trim().toLowerCase();
 // Match directory_entries before filtering and sorting. Prefer real metadata as it arrives.
 let listedEntries:Entry[];
 $:if(pasteRows.length){
  const byPath=new Map([...pasteRows,...entries].map(entry=>[entry.path,entry]));
  listedEntries=[...byPath.values()].sort((a,b)=>{
   if(a.directory!==b.directory)return a.directory?-1:1;
   const left=a.name.toLowerCase(),right=b.name.toLowerCase();
   return left<right?-1:left>right?1:0;
  });
 }else listedEntries=entries;
 $:filteredEntries=listedEntries.filter(entry=>{
  if(needle&&!entry.name.toLowerCase().includes(needle))return false;
  if(!scope||entry.directory||fileFilter==='all')return true;
  if(fileFilter==='notes'){const note=noteByPath.get(entry.path);return !!note&&attention(note)}
  return isIndexed(entry.path)===(fileFilter==='indexed');
 });
 // Load recursive times separately so the file list is usable during a cold scan.
 let folderTimes=new Map<string,number|undefined>();
 function modifiedTime(entry:Entry,times:Map<string,number|undefined>){
  return entry.directory&&times.has(entry.path)?times.get(entry.path):entry.modified_ms;
 }
 let loadingTimes=false,timesPending=false;
 async function updateFolderTimes(_revision:number){
  if(loadingTimes){timesPending=true;return}
  loadingTimes=true;
  try{
   do{
    timesPending=false;
    const rows=await loadFolderTimes!();
    folderTimes=new Map(rows.filter(row=>row.directory).map(row=>[row.path,row.modified_ms]));
   }while(timesPending&&sortBy==='time');
  }finally{loadingTimes=false}
 }
 $:needsFolderTimes=session.mode==='files'&&sortBy==='time'&&entries.filter(e=>e.directory).length>1;
 $:if(loadFolderTimes&&needsFolderTimes)void updateFolderTimes(revision);
 // Keep the service's name order for ties and reverse each group independently.
 $:visibleEntries=sortBy!=='name'
  ?[...filteredEntries].sort((a,b)=>{
   if(a.directory!==b.directory)return a.directory?-1:1;
   if(sortBy==='type'){
    if(a.directory)return 0;
    const order=entryType(a,$t).localeCompare(entryType(b,$t));
    return descending?-order:order;
   }
   const left=sortBy==='size'?a.size:modifiedTime(a,folderTimes);
   const right=sortBy==='size'?b.size:modifiedTime(b,folderTimes);
   if(left==null||right==null)return Number(left==null)-Number(right==null);
   return descending?right-left:left-right;
  })
  :descending?[...filteredEntries.filter(e=>e.directory).reverse(),...filteredEntries.filter(e=>!e.directory).reverse()]:filteredEntries;
 let pictures:AnswerFigure[]=[];
 let viewing:number|null=null;
 $:previewable=(entry:Entry)=>!entry.directory&&!entry.symlink&&!removedPaths.has(entry.path)&&!addingPaths.has(entry.path)&&isImage(entry.name);
 function previewImage(entry:Entry){
  const images=visibleEntries.filter(previewable);
  pictures=images.map(({path,name})=>({figure:{id:path,path,caption:name},number:0,index:-1}));
  viewing=images.indexOf(entry);
 }
 function closeImage(){viewing=null;pictures=[]}
 export let onaction:((action:FileAction,entries:Entry[])=>void)|undefined=undefined;
 export let cutPaths:string[]=[];
 export let menuPath:string|undefined=undefined;
 export let onmove:((paths:string[],folder:string)=>Promise<unknown>)|undefined=undefined;
 let multiSelect=false,marked=new Set<string>(),anchor='',cursor='';
 $:selectable=(entry:Entry)=>!entry.symlink&&!removedPaths.has(entry.path)&&!addingPaths.has(entry.path);
 $:selectedItems=()=>visibleEntries.filter(item=>marked.has(item.path)&&selectable(item));
 $:selectableCount=multiSelect?visibleEntries.filter(selectable).length:0;
 $:selectedCount=multiSelect?selectedItems().length:0;
 $:allSelected=selectableCount>0&&selectedCount===selectableCount;
 let drag:{id:number;x:number;y:number;path:string;paths:string[];active:boolean}|null=null;
 let hover:HTMLElement|null=null;
 let suppressClick=false;
 function clearSelection(){marked=new Set();anchor='';cursor=''}
 function selectAll(){
  marked=new Set(visibleEntries.filter(selectable).map(item=>item.path));
  anchor=cursor=marked.values().next().value??'';
 }
 function exitMultiSelect(){multiSelect=false;clearSelection()}
 function contextMenu(event:MouseEvent,entry:Entry){
  event.preventDefault();
  const selection=marked.has(entry.path)?selectedItems():[entry];
  onmenu(event,entry.path,!scope&&roots.some(root=>root.path===entry.path),!entry.directory,scope?selection:undefined);
 }
 export async function revealFile(path:string){
  const index=visibleEntries.findIndex(entry=>entry.path===path&&!entry.directory);
  if(index<0)return;
  anchor=cursor=path;
  marked=new Set([path]);
  await scrollToEntry(index);
 }
 async function scrollToEntry(index:number){
  pane.focus({preventScroll:true});
  if(windowed&&!renderedEntries.includes(visibleEntries[index])){
   scrollTop=Math.floor((index+parentCount)/columns)*stride;
   pane.scrollTop=scrollTop;
  }
  await tick();
  pane?.querySelector<HTMLElement>('.keyboard-current')?.scrollIntoView?.({block:'nearest'});
 }
 async function fileKeys(event:KeyboardEvent){
  if(event.defaultPrevented||event.isComposing||session.mode!=='files'||!scope||event.altKey)return;
  const key=event.key,mod=event.metaKey||event.ctrlKey;
  const target=event.target instanceof Element?event.target:null;
  if(viewing!==null){
   if(key===' '&&!event.repeat){event.preventDefault();closeImage()}
   return;
  }
  if(document.querySelector('[role="dialog"],[role="menu"],[role="alertdialog"]'))return;
  if((key===' '||key==='Enter')&&target?.closest('.list-head button,.file-tools button,.folder-search button'))return;
  if(target===searchBox&&key==='Escape'){event.preventDefault();void toggleSearch(false);return}
  if(target===searchBox&&key==='ArrowDown')pane.focus({preventScroll:true});
  else if(target?.closest('input,textarea,select,[contenteditable=true]')||window.getSelection()?.toString())return;
  if(mod&&key.toLowerCase()==='f'){event.preventDefault();void toggleSearch(true);return}
  if(key==='Escape'){
   if(searchOpen){void toggleSearch(false);return}
   if(!drag&&cutPaths.length)onaction?.('cancelCut',[]);
   cancelDrag();exitMultiSelect();return;
  }
  if(web)return;
  if(mod&&key.toLowerCase()==='a'){
   event.preventDefault();
   selectAll();
   return;
  }
  if(mod&&key.toLowerCase()==='v'&&onaction){event.preventDefault();if(!event.repeat)onaction('paste',[]);return}
  if(!mod&&key.startsWith('Arrow')){
   event.preventDefault();
   const delta=key==='ArrowDown'?columns:key==='ArrowUp'?-columns:key==='ArrowRight'?1:-1;
   const pos=visibleEntries.findIndex(item=>item.path===cursor);
   let next=pos<0?(delta>0?0:visibleEntries.length-1):pos+delta;
   while(visibleEntries[next]&&!selectable(visibleEntries[next]))next+=Math.sign(delta);
   const item=visibleEntries[next];
   if(!item)return;
   cursor=item.path;
   const start=visibleEntries.findIndex(item=>item.path===anchor);
   if(event.shiftKey&&start>=0){
    marked=new Set(visibleEntries.slice(Math.min(start,next),Math.max(start,next)+1).filter(selectable).map(e=>e.path));
   }else{anchor=cursor;marked=new Set([cursor])}
   await scrollToEntry(next);
   return;
  }
  const selection=selectedItems();
  if(!selection.length)return;
  const entry=selection[0];
  const single=selection.length===1;
  if(mod&&['c','x'].includes(key.toLowerCase())){
   event.preventDefault();onaction?.(key.toLowerCase()==='c'?'copy':'cut',selection);return;
  }
  if(!single||event.repeat)return;
  if(key===' '&&!mod){
   event.preventDefault();
   if(entry.directory)onaction?.('properties',selection);
   else if(previewable(entry))previewImage(entry);
   else if(onpreview&&(isIndexed(entry.path)||isTextPreview(entry.name)||isBuiltinDocument(entry.name)||mediaKind(entry.name)||isPdf(entry.name)))onpreview(entry,!isIndexed(entry.path));
   else onaction?.('properties',selection);
  }else if(key==='F2'||key==='Enter'&&!mod){
   event.preventDefault();onaction?.('rename',selection);
  }else if(mod&&key.toLowerCase()==='i'){
   event.preventDefault();onaction?.('properties',selection);
  }else if(key==='Delete'||mod&&key==='Backspace'){
   event.preventDefault();onaction?.('delete',selection);
  }
 }
 function clickEntry(event:MouseEvent,entry:Entry,unindexed:boolean){
  if(suppressClick&&event.detail){suppressClick=false;return}
  if(!web&&scope&&(multiSelect||event.metaKey||event.ctrlKey||event.shiftKey)){
   if(!selectable(entry))return;
   const path=entry.path;
   cursor=path;
   const from=visibleEntries.findIndex(item=>item.path===anchor);
   if(event.shiftKey&&from>=0){
    const to=visibleEntries.indexOf(entry);
    const range=visibleEntries.slice(Math.min(from,to),Math.max(from,to)+1).filter(selectable);
    marked=new Set([...(event.metaKey||event.ctrlKey?marked:[]),...range.map(item=>item.path)]);
   }else{
    anchor=path;
    if(marked.has(path))marked.delete(path);else marked.add(path);
    marked=new Set(marked);
   }
   return;
  }
  clearSelection();
  openEntry(entry,unindexed);
 }
 function startDrag(event:PointerEvent,entry:Entry){
  suppressClick=false;
  if(!onmove||!scope||event.button!==0||event.pointerType==='touch'||!selectable(entry))return;
  drag={id:event.pointerId,x:event.clientX,y:event.clientY,path:entry.path,paths:[],active:false};
 }
 function dragOver(event:PointerEvent){
  if(!drag||drag.id!==event.pointerId)return;
  if(event.type==='pointermove'&&!event.buttons){cancelDrag();return}
  if(!drag.active){
   if(Math.hypot(event.clientX-drag.x,event.clientY-drag.y)<6)return;
   const start=drag.path;
   drag.paths=marked.has(start)?selectedItems().map(item=>item.path):[start];
   marked=new Set(drag.paths);
   drag.active=true;suppressClick=true;
  }
  drag.x=event.clientX;drag.y=event.clientY;
  const row=dropFolder(drag.x,drag.y,false),folder=row?.dataset.dropFolder;
  hover=highlightFolder(hover,folder&&displayPath(folder)!==scope&&!drag.paths.some(path=>inside(folder,path))?row:null);
 }
 function cancelDrag(){
  drag=null;
  hover=highlightFolder(hover,null);
 }
 function finishDrag(event:PointerEvent){
  if(!drag||event.pointerId!==drag.id)return;
  if(drag.active)dragOver(event);
  const folder=hover?.dataset.dropFolder,paths=drag.paths;
  cancelDrag();
  if(folder&&paths.length){clearSelection();void onmove!(paths,folder)}
 }
 function clearBlank(event:PointerEvent){
  if(event.button===0&&event.target instanceof Element&&event.target.closest('.folder-browser')&&!event.target.closest('.simple-file-entry,.library-multiselect,.file-layout,.select-all'))clearSelection();
 }
 onDestroy(cancelDrag);
 function openEntry(entry:Entry,unindexed:boolean){
  if(removedPaths.has(entry.path))return onbrowse(entry.path);
  if(previewable(entry))return previewImage(entry);
  if(onpreview&&!web&&!entry.directory&&!entry.symlink&&isPdf(entry.name))return onpreview(entry,unindexed);
  if(!unindexed)return onbrowse(entry.path);
  const converting=scopeTasks.some(task=>task.files.includes(entry.path));
  const localPreview=!web&&(mediaKind(entry.name)||(!converting&&isBuiltinDocument(entry.name)));
  if(onpreview&&!entry.symlink&&(isTextPreview(entry.name)||localPreview)){
   return onpreview(entry,true);
  }
  promptPath=entry.path;
  conversionPrompt=true;
 }
 function blankMenu(event:MouseEvent){
  const target=event.target as Element;
  if(!onBlankMenu||target.closest('.simple-file-entry,button,a,input,textarea,select'))return;
  if(target!==event.currentTarget&&!target.closest('.simple-file-list,.empty'))return;
  event.preventDefault();event.stopPropagation();onBlankMenu(event);
 }
 const viewKey='sag.files.grid';
 let grid=localStorage.getItem(viewKey)!=='0';
 function setGrid(next:boolean){
  if(next===grid)return;
  localStorage.setItem(viewKey,next?'1':'0');
  grid=next;
 }
 // Keep the scroll range for the full directory, including the parent tile in row zero.
 let listWidth=0,paneHeight=0,scrollTop=session.fileScroll;
 $:windowed=visibleEntries.length>250;
 $:columns=grid?Math.max(1,Math.floor((listWidth+8)/140)):1;
 $:stride=grid?175:46;
 $:parentCount=scope?1:0;
 $:rowCount=Math.ceil((visibleEntries.length+parentCount)/columns);
 $:pageRows=Math.ceil(paneHeight/stride)+8;
 $:firstRow=windowed?Math.max(0,Math.min(Math.floor(scrollTop/stride)-4,rowCount-pageRows)):0;
 $:lastRow=windowed?Math.min(firstRow+pageRows,rowCount):rowCount;
 $:renderedEntries=windowed?visibleEntries.slice(Math.max(0,firstRow*columns-parentCount),lastRow*columns-parentCount):visibleEntries;
 function restoreScroll(node:HTMLElement){node.scrollTop=scrollTop;return{destroy(){session.fileScroll=scrollTop}}}
</script>
<svelte:window on:pointerdown={clearBlank} on:pointermove={dragOver} on:pointerup={finishDrag} on:pointercancel={cancelDrag} on:blur={cancelDrag} on:keydown={fileKeys}/>
{#if drag?.active}
 <div class="drag-name" style:left={drag.x+12+'px'} style:top={drag.y+12+'px'}>{drag.paths.length>1?$t('{value0} 项',{value0:drag.paths.length}):basename(drag.path)}</div>
{/if}
{#snippet newDocument(create:()=>void)}
 {#if onImportLinks}
  <DropdownMenu.Root>
   <DropdownMenu.Trigger class="outline library-folder-action new-document-action">{@html icon('plus')}{$t('新建文档')}{@html icon('down')}</DropdownMenu.Trigger>
   <DropdownMenu.Portal>
    <DropdownMenu.Content class="ui-select-menu new-document-menu" align="end" sideOffset={6} onCloseAutoFocus={event=>{if(document.querySelector('.link-import, .share-dialog'))event.preventDefault()}}>
     <DropdownMenu.Item class="ui-select-option" onSelect={create}>{@html icon('file')}{$t('空白文档')}</DropdownMenu.Item>
     <DropdownMenu.Item class="ui-select-option" onSelect={onImportLinks}>{@html icon('link')}{$t('导入链接')}</DropdownMenu.Item>
     {#if onReceiveShare}<DropdownMenu.Item class="ui-select-option" onSelect={onReceiveShare}>{@html icon('download')}{$t('接收分享')}</DropdownMenu.Item>{/if}
    </DropdownMenu.Content>
   </DropdownMenu.Portal>
  </DropdownMenu.Root>
 {:else}<Button.Root class="outline library-folder-action new-document-action" onclick={create}>{@html icon('plus')}{$t('新建文档')}</Button.Root>{/if}
{/snippet}
<div class="library-workspace">
 {#if session.mode==='explore'}<div class="library-explore-heading"><Button.Root class="library-mode-back" onclick={()=>{session.mode='files';onModeChange?.()}}>{@html icon('back')}{$t('返回文件模式')}</Button.Root><h1>{folderTitle??basename(scope)}</h1>{#if oncreate}{@render newDocument(oncreate)}{/if}</div><ExploreView {scope} {session} {revision} {onopen}/>{:else}
 <div class="page-wrap folder-browser library-files" bind:this={pane} data-import-folder={scope&&!web?scope:undefined} role="region" aria-label={$t(grid?'网格视图':'文件列表')} tabindex="-1" oncontextmenu={blankMenu} use:restoreScroll bind:clientHeight={paneHeight} onscroll={(e)=>{scrollTop=e.currentTarget.scrollTop}}>
  <div class="page-heading"><div class="library-folder-heading"><div class="library-folder-title" class:web-library-title={!!webFolder}><h1>{scope?(folderTitle??basename(scope)):$t('已索引文件')}</h1>
   <div class="library-folder-actions" class:web-library-actions={!!webFolder}>
   {#if webFolder&&onWebFolderCreated&&onWebUploaded}<WebLibraryActions folder={webFolder.path} canUpload={webFolder.canUpload} bind:creating={creatingWebFolder} onCreated={onWebFolderCreated} onUploaded={onWebUploaded} onCreateDocument={oncreate}/>{:else if oncreate}{#if oncreatefolder}<Button.Root class="outline library-folder-action" onclick={oncreatefolder}>{@html icon('plus')}{$t('新建文件夹')}</Button.Root>{/if}{@render newDocument(oncreate)}{/if}{#if !scope&&onadd}<Button.Root class="outline library-folder-action" onclick={onadd}>{@html icon('plus')}{$t('添加文件夹')}</Button.Root>{/if}</div></div>
  <div class="library-folder-meta">
   <div class="file-tools" role="group" aria-label={$t('文件视图')}>
    {#if scope}
     <button type="button" class="library-file-filter" aria-label={$t('按索引状态筛选')} title={$t('按索引状态筛选')} onclick={()=>fileFilter=fileFilter==='all'?'indexed':fileFilter==='indexed'?'unindexed':fileFilter==='unindexed'&&scopeAttention?'notes':'all'}>{@html icon('filter')}{$t(fileFilter==='all'?'全部':fileFilter==='indexed'?'已索引':fileFilter==='unindexed'?'未索引':'待核对笔记')}</button>
     <div class="file-sort">
      <button type="button" class="library-file-sort" aria-label={sortAction} title={sortAction} onclick={()=>sortColumn(sortBy==='name'?'time':'name')}>{$t(sortBy==='time'?'时间':columnNames[sortBy])}</button>
      <button type="button" class="sort-direction" class:descending aria-label={directionAction} title={directionAction} onclick={()=>sortColumn(sortBy)}>{@html icon('arrow')}</button>
     </div>
    {/if}
    <div class="file-layout">
     <button type="button" title={$t('列表视图')} aria-label={$t('列表视图')} aria-pressed={!grid} onclick={()=>setGrid(false)}>{@html icon('bulletList')}</button>
     <button type="button" title={$t('网格视图')} aria-label={$t('网格视图')} aria-pressed={grid} onclick={()=>setGrid(true)}>{@html icon('grid')}</button>
    </div>
    {#if scope}
     <button type="button" class="library-explore" title={$t('探索')} aria-label={$t('探索')} onclick={()=>{exitMultiSelect();session.mode='explore';onModeChange?.()}}>{@html icon('compass')}</button>
     {#if !web}
      {@const selectLabel=$t(multiSelect?'退出多选模式':'多选')}
      <button type="button" class="library-multiselect" title={selectLabel} aria-label={selectLabel} aria-pressed={multiSelect} onclick={()=>{if(multiSelect)exitMultiSelect();else multiSelect=true}}>{#if multiSelect}{selectLabel}{:else}{@html icon('tasks')}{/if}</button>
     {/if}
     {#if onManagePublication&&folderIcons.get(scope)==='globe'}
      <button type="button" class="library-manage" title={$t('管理发布')} aria-label={$t('管理发布')} onclick={()=>onManagePublication(scope)}>{@html icon('edit')}</button>
     {/if}
    {/if}
   </div>
   <div class="folder-search" class:searching={searchOpen}>
    {#if multiSelect}
     <button type="button" class="select-all" disabled={!selectableCount} onclick={()=>allSelected?clearSelection():selectAll()}>{$t(allSelected?'取消全选':'全选')}</button>
    {:else if scope}
     <button type="button" class="find-toggle" aria-label={$t('搜索当前文件夹')} title={$t('搜索当前文件夹')} aria-expanded={searchOpen} onclick={()=>toggleSearch(!searchOpen)}>{@html icon('search')}</button>
    {/if}
    {#if searchOpen}
     <input class="find-box" bind:this={searchBox} aria-label={$t('搜索当前文件夹')} placeholder={$t('搜索当前文件夹')} bind:value={query} oninput={()=>{clearSelection();pane.scrollTop=0}}/>
     <button type="button" class="find-close" aria-label={$t('关闭')} onclick={()=>toggleSearch(false)}>{@html icon('close')}</button>
    {:else if multiSelect}
     <p class="folder-count" aria-live="polite">{$t('已选 {value0} 项',{value0:selectedCount})}</p>
    {:else if syncing?.path&&onManageSync}
     <button type="button" class="select-all" aria-label={$t('管理同步')} title={syncing.progress?.path||$t('管理同步')} onclick={()=>onManageSync(syncing!.sid,syncing!.path!)}><span role="status">{$t(syncLabel(syncing))}</span></button>
    {:else}
     <p class="folder-count">{!scope&&totalFiles!==undefined?$t('{value0} 个文件夹 · {value1} 个已索引文件',{value0:entries.length,value1:totalFiles}):$t('{value0} 个文件夹 · {value1} 个文件',{value0:visibleEntries.filter(e=>e.directory).length,value1:visibleEntries.filter(e=>!e.directory).length})}</p>
    {/if}
   </div>
  </div></div></div>
  {#if !scope}<LibraryStats files={indexedFiles} {roots} {revision} onDetails={onIndexDetails} {onPauseChange}/>{/if}
  {#if showIndexDetails&&scopeRoot}<div class="folder-index-status" role="status" aria-live="polite">
   <div><strong>{$t(scopeState)}</strong>{#if scopeTask&&scopeTask.total>0}<span class="folder-index-count">{scopeTask.completed} / {scopeTask.total}</span>{/if}
    {#if scopeTask?.files.length}<p>{$t('正在处理：{value0}',{value0:scopeTask.files.map(basename).join('、')})}</p>
    {:else if scopeState==='等待后台处理'}<p>{$t(indexTasks.length?'后台正在处理其他文件夹，完成后会继续处理此文件夹。':'文件夹已加入处理队列，即将开始扫描。')}</p>
    {:else if scopeState==='索引已完成'}<p>{$t('已索引 {value0} 个文件',{value0:scopeRoot.count})}</p>{/if}
    {#if scopeTask&&scopeTask.total>0}<progress aria-label={$t('当前阶段进度')} max={scopeTask.total} value={scopeTask.completed}></progress>{/if}
    {#each scopeTasks.slice(1) as task (indexTaskKey(task))}<div class="folder-extra-task"><p><strong>{$t(indexStage(task.stage)?.progress??'正在扫描文件')}</strong>{#if task.total>0}<span class="folder-index-count">{task.completed} / {task.total}</span>{/if}</p>{#if task.files.length}<p>{$t('正在处理：{value0}',{value0:task.files.map(basename).join('、')})}</p>{/if}{#if task.total>0}<progress aria-label={$t('当前阶段进度')} max={task.total} value={task.completed}></progress>{/if}</div>{/each}
   </div><Button.Root class="outline" onclick={()=>onIndexDetails?.()}>{$t('查看索引详情')}</Button.Root>
  </div>{/if}
  {#if !grid&&scope}
   {#snippet heading(column:FileSort)}
    <button type="button" aria-pressed={sortBy===column} title={sortBy===column?directionAction:undefined} class:descending={sortBy===column&&descending} onclick={()=>sortColumn(column)}>
     {$t(columnNames[column])}{#if sortBy===column}{@html icon('arrow')}{/if}
    </button>
   {/snippet}
   <div class="list-head">
    {@render heading('name')}
    <div class="entry-details">{@render heading('time')}{@render heading('size')}{@render heading('type')}</div>
   </div>
  {/if}
  <div class="simple-file-list" class:file-grid={grid} class:windowed bind:clientWidth={listWidth}
   style:padding-top={windowed?(firstRow*stride+(grid?14:0))+'px':undefined}
   style:padding-bottom={windowed?((rowCount-lastRow)*stride+(grid?14:0))+'px':undefined}
   style:--columns={columns} style:--stride={stride+'px'}>
   {#if scope&&!firstRow}
    <Button.Root class="simple-file-row library-parent" data-drop-folder={ancestors.at(-1)?.path??""} aria-label={$t('返回上层')} onclick={()=>onbrowse(ancestors.at(-1)?.path??'')}>
     {#if grid}
      <span class="tile-visual" aria-hidden="true"><span class="parent-icon">{@html icon('back')}</span></span>
     {:else}
      {@html icon('back')}
     {/if}<span class="entry-name">{$t('返回上层')}</span>
    </Button.Root>
   {/if}
   {#each renderedEntries as entry (entry.path)}{@const fileState=entry.directory||removedPaths.has(entry.path)?undefined:fileIndexState(conversionByPath.get(entry.path)??indexedByPath.get(entry.path))}{@const image=previewable(entry)}
   {@const note=entry.directory?undefined:noteByPath.get(entry.path)}
   {@const adding=addingPaths.has(entry.path)}
   {@const folderGlyph=entry.directory?folderIcons.get(entry.path):undefined}
   {@const published=folderGlyph==='globe'}
   {@const unindexed=!!scope&&!entry.directory&&!isIndexed(entry.path)}
   <div class="simple-file-entry" class:cut={cutPaths.includes(entry.path)} class:keyboard-current={cursor===entry.path} class:marked={marked.has(entry.path)} class:menu-target={menuPath===entry.path} data-drop-folder={entry.directory?(selectable(entry)?entry.path:""):undefined} class:adding class:removed-folder={entry.directory&&removedPaths.has(entry.path)} class:removed-file={unindexed&&removedPaths.has(entry.path)} class:unindexed role="presentation" oncontextmenu={(e:MouseEvent)=>contextMenu(e,entry)}><Button.Root class="simple-file-row" aria-busy={adding} disabled={adding} title={!grid&&unindexed&&!image?undefined:displayPath(entry.path)} aria-pressed={multiSelect||marked.size?marked.has(entry.path):undefined} onpointerdown={(e:PointerEvent)=>startDrag(e,entry)} ondragstart={(e:DragEvent)=>e.preventDefault()} onclick={(e:MouseEvent)=>clickEntry(e,entry,unindexed)}>
    {#if multiSelect&&selectable(entry)}
     <i class="ui-checkbox" aria-hidden="true" data-state={marked.has(entry.path)?'checked':'unchecked'}>{#if marked.has(entry.path)}{@html icon('check')}{/if}</i>
    {/if}
    {#if grid}
     <span class="tile-visual" aria-hidden="true">
      {#if entry.directory}
       <span class="tile-folder">
        {#if folderGlyph==='folder-sync'}{@html icon('refresh')}
        {:else if folderGlyph==='folder-rss'}{@html icon('rss')}
        {:else if published}{@html icon('globe')}{/if}
       </span>
      {:else if image}
       <img alt="" decoding="async" use:lazyFigure={{path:entry.path,failed:''}} onerror={e=>e.currentTarget.removeAttribute('src')}/>
       {@html icon('image')}
      {:else}
       {@const ext=entry.name.match(/\.([a-z0-9]{1,8})$/i)?.[1].toUpperCase()}
       <span class="tile-page" data-type={ext}>
        <svg viewBox="0 0 68 84" fill="none">
         <path d="M7 1H48L67 20V77Q67 83 61 83H7Q1 83 1 77V7Q1 1 7 1Z" fill="#fff" stroke="#c8ccd2"/>
         <path d="M48 1V14Q48 20 54 20H67" fill="#e6e9ed" stroke="#c8ccd2"/>
         {#if ext==='XLSX'||ext==='CSV'||ext==='XLS'}
          <path d="M12 26H56V34H12Z" fill="currentColor" opacity=".65"/>
          <path d="M12 34H56V50H12ZM12 42H56M27 34V50M42 34V50" stroke="currentColor" opacity=".5"/>
         {:else if ext==='PPTX'||ext==='PPT'}
          <path d="M24 26a12 12 0 1 0 12 12H24Z" fill="currentColor"/>
          <path d="M27 23a12 12 0 0 1 12 12H27Z" fill="currentColor" opacity=".5"/>
          <path d="M43 39H56M43 45H53" stroke="#c8ccd2" stroke-width="2.5" stroke-linecap="round"/>
         {:else if mediaKind(entry.name)}
          <path d="M14 34V41M21 29V46M28 23V52M35 32V43M42 26V49M49 31V44M56 35V40" stroke="currentColor" stroke-linecap="round" stroke-width="3"/>
         {:else}
          <path d="M13 18H34" stroke="currentColor" stroke-width="4" stroke-linecap="round"/>
          <path d="M13 29H54M13 36H51M13 43H55M13 50H37" stroke="#c7cdd4" stroke-linecap="round" stroke-width="2.5"/>
         {/if}
        </svg>
        {#if ext}<span>{ext==='MARKDOWN'?'MD':ext}</span>{/if}
       </span>
      {/if}
     </span>
    {:else}
     {@html icon(entry.directory?folderGlyph??'folder':image?'image':mediaKind(entry.name)?'play':'file')}
    {/if}<span class="entry-name">{entry.name}</span>{#if fileState}<span class="file-index-state" data-state={indexedByPath.get(entry.path)?.index_status} title={$t(fileState.description)+((conversionByPath.get(entry.path)??indexedByPath.get(entry.path))?.index_error?`\n${(conversionByPath.get(entry.path)??indexedByPath.get(entry.path))?.index_error}`:'')}>{$t(fileState.label)}</span>{/if}{#if note&&attention(note)}<span class="note-badge" data-state={note.state} title={$t(note.state==='changed'?'笔记引用的原文已改':note.state==='missing'?'笔记引用的来源缺失':'笔记未核对')}></span>{/if}{#if !grid&&scope}
     <span class="entry-details"><span>{entryTime(sortBy==='time'?modifiedTime(entry,folderTimes):entry.modified_ms)}</span><span>{entrySize(entry.size)}</span><span>{entryType(entry,$t)}</span></span>
    {:else if entry.directory&&!grid&&!removedPaths.has(entry.path)}{@html icon('chevron')}{/if}</Button.Root>{#if adding}<i class="adding-indicator" role="status" aria-label={$t('正在添加…')}></i>
    {:else if grid&&published&&onManagePublication&&!removedPaths.has(entry.path)}
     <button type="button" class="manage-publication" title={$t('管理发布')} aria-label={$t('管理发布')+' · '+entry.name} onclick={()=>onManagePublication(entry.path)}>{@html icon('edit')}</button>
    {/if}
   </div>{/each}
  </div>
  {#if reading&&!listedEntries.length}<div class="empty" role="status">{$t('正在读取文件夹…')}</div>{:else if !listedEntries.length}<div class="empty">{scope?$t('文件夹是空的'):$t(webFolder?'先创建文件夹，再上传文件或文件夹。':'添加文件夹并完成索引后，文件会显示在这里。')}</div>{:else if !visibleEntries.length}<div class="empty">{$t('没有符合条件的文件')}</div>{/if}
 </div>
 {#if scope}
  <nav class="library-path" aria-label={$t('文件夹路径')} bind:clientWidth={pathWidth}>
   <button type="button" class="path-home" title={$t('已索引文件')} aria-label={$t('已索引文件')} onclick={()=>onbrowse('')}>{@html icon('home')}</button>
   {@html icon('chevron')}
   {@html icon(folderIcons.get(ancestors[0]?.path??scope)??'folder')}
   {#each ancestors as folder,i (folder.path)}
    {#if i===1&&hiddenParents.length}
     <DropdownMenu.Root>
      <DropdownMenu.Trigger class="path-more" aria-label={$t('切换位置')}>{@html icon('more')}</DropdownMenu.Trigger>
      <DropdownMenu.Portal>
       <DropdownMenu.Content class="folder-location-menu" side="top" align="start" sideOffset={6} collisionPadding={12}>
        {#each hiddenParents as item (item.path)}
         <DropdownMenu.Item class="folder-location-item" textValue={item.name} onSelect={()=>onbrowse(item.path)}>
          {@html icon('folder')}<span title={displayPath(item.path)}>{item.name}</span>
         </DropdownMenu.Item>
        {/each}
       </DropdownMenu.Content>
      </DropdownMenu.Portal>
     </DropdownMenu.Root>
     {@html icon('chevron')}
    {/if}
    {#if !i||i>hiddenParents.length}
     <button type="button" title={displayPath(folder.path)} data-drop-folder={folder.path} onclick={()=>onbrowse(folder.path)}>{folder.name}</button>
     {@html icon('chevron')}
    {/if}
   {/each}
   <span aria-current="page" title={scope}>{folderTitle??basename(scope)}</span>
  </nav>
 {/if}
 {/if}
</div>

{#if viewing!==null}
 {@const path=pictures[viewing].figure.path}
 <FigureViewer figures={pictures} index={viewing} onNavigate={next=>viewing=next} onClose={closeImage}
  onConverted={isIndexed(path)?()=>{onbrowse(path);closeImage()}:undefined}/>
{/if}
{#if conversionPrompt}<Modal label={$t(promptProcessing?'文件正在处理中':promptNeedsOcr?'扫描件需要图片识别组件':'需要转换文档后才能检索')} onClose={()=>conversionPrompt=false}>
 <div class="dialog-head"><h2>{$t(promptProcessing?'文件正在处理中':promptNeedsOcr?'扫描件需要图片识别组件':'需要转换文档后才能检索')}</h2></div>
 <div class="dialog-body">{#if promptProcessing}<p>{$t('当前状态：{value0}',{value0:$t(scopeState)})}</p><p>{$t('后台处理完成后即可打开和检索，请在索引详情中查看进度。')}</p>{:else if promptNeedsOcr}<p>{$t('这个文件没有文字层，需要安装图片识别（OCR）组件后才能转换。')}</p>{:else if promptIssue}<p>{$t('索引时出错：{value0}',{value0:$t(promptIssue)})}</p>{:else}<p>{$t('请前往文件设置，配置文件格式和文档转换。')}</p>{/if}</div>
 <div class="dialog-footer"><Button.Root type="button" onclick={()=>conversionPrompt=false}>{$t('取消')}</Button.Root>{#if promptProcessing||onSettings}<Button.Root type="button" class="primary" onclick={()=>{conversionPrompt=false;if(promptProcessing)onIndexDetails?.();else onSettings?.()}}>{$t(promptProcessing?'查看索引详情':'去设置')}</Button.Root>{/if}</div>
</Modal>{/if}

<style>
 :global(.new-document-menu){min-width:154px}
 :global(.new-document-menu .ui-select-option){justify-content:flex-start;gap:10px}
 :global(.new-document-menu .icon){width:16px;height:16px}
 .library-path{flex:none;display:flex;align-items:center;gap:5px;height:40px;padding:0 26px;border-top:1px solid var(--color-rule);color:var(--color-secondary);font-size:var(--text-caption);line-height:1.4}
 .library-path :global(.icon){flex:none;width:15px;height:15px}
 .library-path :global(.lucide-chevron-right){width:13px;height:13px;color:var(--color-muted)}
 .library-path button,.library-path>span{min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
 .library-path>span{flex-shrink:.4;color:var(--color-ink)}
 .library-path button,.library-path :global(.path-more){padding:5px 3px;border-radius:4px;background:transparent;color:inherit;font:inherit}
 .library-path .path-home,.library-path :global(.path-more){display:flex;flex:none;align-items:center}
 .library-path .path-home{padding:5px;margin-left:-5px}
 .library-path button:hover,.library-path :global(.path-more:hover){background:var(--color-hover);color:var(--color-ink)}
 @media(max-width:680px){.library-path{padding:0 12px;gap:2px}}
 .library-folder-title,.library-folder-actions{flex-wrap:wrap}
 .library-folder-title h1{overflow-wrap:anywhere}
 .file-tools :is(.library-explore,.library-multiselect[aria-pressed=false],.library-manage){width:28px;padding:0}
 .folder-search{margin-inline-start:auto;display:flex;align-items:center;gap:4px;max-width:100%;height:30px}
 .folder-search.searching{gap:0;width:min(232px,100%);border:1px solid var(--color-rule);border-radius:7px;background:var(--color-paper)}
 .folder-search.searching:focus-within{border-color:var(--color-secondary)}
 .folder-search button{display:grid;place-items:center;flex:none;width:28px;height:28px;padding:0;background:transparent;border:0;border-radius:6px;color:var(--color-secondary)}
 .folder-search button:hover{background:var(--color-hover);color:var(--color-ink)}
 .folder-search .select-all{width:auto;padding:0 7px;color:var(--color-ink);font:inherit}
 .folder-search :global(.icon){width:15px;height:15px}
 .folder-search .find-box{flex:1;min-width:0;height:26px;padding:0 3px;border:0;outline:none;box-shadow:none;background:transparent;font:inherit;color:var(--color-ink)}
 .library-folder-meta{flex-wrap:wrap}
 .simple-file-entry.cut{opacity:.5}
 .library-files{container-type:inline-size;scroll-padding-top:120px}
 .list-head,.entry-details{color:var(--color-secondary);font-size:var(--text-caption);font-variant-numeric:tabular-nums}
 .list-head{display:flex;align-items:center;justify-content:space-between;padding:0 10px 5px}
 .list-head button{display:flex;align-items:center;gap:4px;padding:4px 0;border:0;background:none;color:inherit;font:inherit;cursor:pointer}
 .list-head button:hover,.list-head button[aria-pressed=true]{color:var(--color-ink)}
 .list-head button :global(.icon){width:13px;height:13px}
 .list-head .entry-details button:nth-child(2){justify-content:flex-end}
 .entry-details{display:grid;flex:none;grid-template-columns:140px 84px 84px;gap:12px;white-space:nowrap}
 .entry-details>span{text-align:left;overflow:hidden;text-overflow:ellipsis}
 .entry-details>:nth-child(2){text-align:right;padding-right:14px}
 .simple-file-list:not(.file-grid) .entry-name{white-space:nowrap}
 @container (max-width:600px){.entry-details{grid-template-columns:120px 76px}.entry-details>:last-child{display:none}}
 @container (max-width:430px){.entry-details{grid-template-columns:68px}.entry-details>:first-child{display:none}.entry-details>:nth-child(2){padding-right:0}}
 .file-tools,.file-layout{display:flex;align-items:center;gap:2px}
 .file-tools{background:var(--color-hover);padding:3px;border-radius:8px;max-width:100%;flex-wrap:wrap}
 .file-tools button{display:inline-flex;align-items:center;justify-content:center;gap:5px;height:24px;padding:0 8px;border:0;border-radius:5px;background:transparent;font:inherit;color:var(--color-secondary);white-space:nowrap}
 .file-tools button:hover{background:var(--color-selected);color:var(--color-ink)}
 .file-tools :global(.icon){width:14px;height:14px}
 .file-tools :is(.file-sort+.file-layout,.library-explore,.library-manage){position:relative;margin-left:9px}
 .file-tools :is(.file-sort+.file-layout,.library-explore,.library-manage)::before{content:"";position:absolute;left:-6px;top:5px;width:1px;height:14px;background:color-mix(in srgb,var(--color-ink) 26%,transparent)}
 .file-sort{display:flex;align-items:center}
 .file-sort .library-file-sort{padding:0 5px}
 .file-sort .sort-direction{width:24px;padding:0}
 .descending :global(.icon){transform:rotate(180deg)}
 .file-layout button{width:30px;padding:0}
 .file-tools button[aria-pressed=true]{color:var(--color-ink);background:var(--color-paper);box-shadow:0 1px 3px var(--color-control-shadow)}
 .file-layout :global(.icon){width:15px;height:15px}
 .file-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(132px,100%),1fr));gap:14px 8px;padding-block:14px}
 .windowed{overflow-anchor:none}
 .windowed:not(.file-grid)>.simple-file-entry,.windowed:not(.file-grid)>:global(.library-parent){height:var(--stride)}
 .windowed.file-grid{grid-template-columns:repeat(var(--columns),minmax(0,1fr));grid-auto-rows:calc(var(--stride) - 14px)}
 .windowed.file-grid .file-index-state{position:absolute;top:88px;max-width:95%;white-space:nowrap}
 .simple-file-entry.adding{position:relative}
 .simple-file-entry>.adding-indicator{position:absolute;right:10px;pointer-events:none}
 .file-grid .simple-file-entry>.adding-indicator{top:46px;left:calc(50% - 11px);width:22px;height:22px;box-shadow:0 0 0 4px var(--color-paper);background:var(--color-paper)}
 .file-grid .simple-file-entry{position:relative;min-width:0;border:0;align-items:stretch}
 .file-grid .ui-checkbox{position:absolute;top:7px;left:7px;z-index:1}
 .simple-file-entry .ui-checkbox :global(.icon){width:12px;height:12px;color:inherit}
 .file-grid :global(.simple-file-row){position:relative;display:flex;flex-direction:column;align-items:center;justify-content:flex-start;gap:7px;padding:9px 6px;border:0;border-radius:10px;text-align:center;font-size:var(--text-ui)}
 .file-grid :global(.simple-file-row:hover),.file-grid .simple-file-entry:hover :global(.simple-file-row){background:var(--color-hover)}
 .manage-publication{position:absolute;top:4px;right:4px;display:grid;place-items:center;width:26px;height:26px;padding:0;border:0;border-radius:7px;color:var(--color-secondary);background:transparent;opacity:0;pointer-events:none}
 .manage-publication :global(.icon){width:15px;height:15px}
 .simple-file-entry:hover .manage-publication,.simple-file-entry:focus-within .manage-publication{opacity:1;pointer-events:auto}
 .manage-publication:is(:hover,:focus-visible){color:var(--color-ink);background:var(--color-paper)}
 .simple-file-entry:is(.removed-folder,.adding) :global(.simple-file-row){opacity:.45}
 .file-grid .simple-file-entry.unindexed:not(.removed-file,.adding) :global(.simple-file-row){opacity:1}
 .file-grid .unindexed:not(.removed-file) .entry-name{color:var(--color-muted)}
 .file-grid .entry-name{flex:none;font-size:var(--text-ui);display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;line-clamp:2;white-space:normal;overflow-wrap:anywhere;line-height:1.4;max-width:100%}
 .file-grid .file-index-state{flex:none;white-space:normal;line-height:1.35}
 .file-grid .note-badge{position:absolute;top:10px;right:5px;flex:none}
 .file-grid .tile-visual{display:grid;place-items:center;width:100%;height:96px;flex:none;overflow:visible;color:var(--color-secondary)}
 .tile-visual img,.tile-visual>:global(.icon){grid-area:1/1}
 .tile-visual img{visibility:hidden;width:100%;height:96px;min-width:0}
 .tile-visual :global(img[src]){visibility:visible;width:auto;height:auto;max-height:96px;max-width:100%;object-fit:contain;border-radius:5px;box-shadow:0 1px 4px var(--color-control-shadow)}
 .tile-visual :global(img[src]+.icon){display:none}
 .file-grid .tile-visual :global(.icon){width:32px;height:32px;color:inherit;stroke-width:1.45}
 .tile-folder{position:relative;width:88px;height:61px;margin-top:6px;border-radius:0 8px 8px 8px;background:linear-gradient(#489edf,#6ab2e8);box-shadow:0 2px 3px #19487629}
 .tile-folder::before,.tile-folder::after{content:"";position:absolute}
 .tile-folder::before{top:-6px;left:0;width:42px;height:7px;background:#489edf;clip-path:path("M0 7 Q0 0 7 0 H27 C33 0 33 6 40 6 V7Z")}
 .tile-folder::after{inset:10px 0 0;background:linear-gradient(#9cdcff,#67b8f4);border-radius:6px 6px 8px 8px;box-shadow:0 -4px 0 -1px #eff9ff,inset 0 1px #ffffff85,inset 0 -1px #2383cb44}
 .file-grid .tile-folder :global(.icon){position:absolute;z-index:1;bottom:12px;left:32px;width:24px;height:24px;color:#277fb9}
 .parent-icon{display:grid;place-items:center;width:84px;height:62px;border-radius:12px;border:1px solid color-mix(in srgb,var(--color-ink) 25%,var(--color-paper));background:color-mix(in srgb,var(--color-ink) 6%,var(--color-paper))}
 .file-grid .parent-icon :global(.icon){stroke-width:1.8}
 .tile-page{position:relative;display:block;width:68px;height:84px;color:#778395;filter:drop-shadow(0 2px 2px #19263d14)}
 .tile-page svg{display:block;width:100%;height:100%}
 .tile-page span{position:absolute;bottom:8px;left:-4px;min-width:35px;padding:0 6px;border-radius:4px;background:var(--file-tint,#697584);font:650 10px/17px var(--font-body);color:white;letter-spacing:.25px}
 .tile-page[data-type]{color:var(--file-tint,#8794a3)}
 .tile-page:is([data-type=MD],[data-type=MARKDOWN],[data-type=DOCX],[data-type=DOC]){--file-tint:#417ad2}
 .tile-page[data-type=PDF]{--file-tint:#de5149}
 .tile-page:is([data-type=XLSX],[data-type=XLS],[data-type=CSV]){--file-tint:#299469}
 .tile-page:is([data-type=PPTX],[data-type=PPT]){--file-tint:#dc702e}
 .web-library-actions{flex-wrap:wrap;justify-content:flex-end;gap:8px 20px}
 @media(max-width:680px){.web-library-title{flex-wrap:wrap}.web-library-actions{flex-basis:100%;justify-content:flex-start;margin-left:0}}
 .file-index-state{flex:0 1 auto;font-size:11px;padding:2px 7px;border-radius:5px;background:var(--color-panel);color:var(--color-muted)}
 .file-index-state[data-state="enhancement_failed"]{color:var(--color-ink);border:1px solid var(--color-rule)}
 .folder-index-status{display:flex;align-items:center;gap:20px;border:1px solid var(--color-rule);background:var(--color-panel);border-radius:10px;padding:14px 16px;margin:0 0 20px;font-size:12px}
 .folder-index-status>div{flex:1;min-width:0}.folder-index-status strong{font-weight:500}.folder-index-count{margin-left:12px;color:var(--color-muted);font-variant-numeric:tabular-nums}
 .folder-extra-task{margin-top:12px;padding-top:6px;border-top:1px solid var(--color-rule)}
 .folder-index-status p{margin:6px 0 0;color:var(--color-muted);line-height:1.6;overflow-wrap:anywhere}
 .folder-index-status progress{display:block;width:100%;height:4px;margin-top:10px;accent-color:var(--color-ink)}
 .folder-index-status :global(button){flex-shrink:0}
 .simple-file-entry{user-select:none;-webkit-user-select:none}
 .simple-file-entry.menu-target :global(.simple-file-row){background:var(--color-hover)}
 .simple-file-entry.marked :global(.simple-file-row){background:var(--color-selected)}
 .drag-name{position:fixed;z-index:1000;pointer-events:none;padding:5px 10px;border-radius:7px;background:var(--color-ink);color:var(--color-paper);font-size:var(--text-caption);max-width:220px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
</style>
