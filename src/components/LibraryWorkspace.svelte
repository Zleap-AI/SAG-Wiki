<script lang="ts">
 import {displayPath,inside,isImage,isPdf,isTextPreview,isBuiltinDocument,mediaKind} from '../lib/domain';
 import {web} from '../lib/web-connection';
 import {fileIndexState,indexStage} from '../lib/index-stages';
 import type {ConversionState,IndexTask} from '../lib/types';
 import {Button} from 'bits-ui';
 import {lazyFigure} from '../lib/figures';
 import FigureViewer from './FigureViewer.svelte';
 import ExploreView from './ExploreView.svelte';
 import LibraryStats from './LibraryStats.svelte';
 import WebLibraryActions from './WebLibraryActions.svelte';
 import Modal from './ui/Modal.svelte';
 import {indexTaskKey} from '../lib/stable-snapshot';
 import {t} from '../lib/i18n';import {icon} from '../lib/icons';import {basename,indexedSourcePath} from '../lib/domain';
 import type {AnswerFigure,Entry,FileInfo,Root,NoteSummary} from '../lib/types';import type {LibrarySession} from '../lib/explore';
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
 export let parent='';
 export let oncreatefolder:(()=>void)|undefined=undefined;
 export let oncreate:(()=>void)|undefined=undefined;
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
 export let onpreview:((entry:Entry,unindexed:boolean)=>void)|undefined=undefined;
 export let onbrowse:(path:string)=>void;export let onopen:(path:string,terms:string[])=>void;export let onmenu:(event:MouseEvent,path:string,isRoot:boolean,file:boolean)=>void;
 $:indexedPaths=new Set(indexedFiles.flatMap(file=>[file.path,indexedSourcePath(file.path,file.source_path)]));
 $:indexedByPath=new Map(indexedFiles.flatMap(file=>[[file.path,file],[indexedSourcePath(file.path,file.source_path),file]] as const));
 $:conversionByPath=new Map(conversionStates.map(state=>[state.source,{index_status:state.status as FileInfo['index_status'],index_error:state.error,searchable:state.searchable}]));
 $:noteByPath=new Map(notes.map(note=>[note.path,note]));
 const attention=(note:NoteSummary)=>note.state==='changed'||note.state==='missing'||note.state==='unverified';
 $:scopeAttention=!!scope&&entries.some(entry=>!entry.directory&&!!noteByPath.get(entry.path)&&attention(noteByPath.get(entry.path)!));
 function folderAttention(path:string){const prefix=path.replace(/[\\/]$/,'')+(path.includes('\\')?'\\':'/');return notes.filter(note=>note.path.startsWith(prefix)&&attention(note)).length;}
 $:sortBy=session.sortBy??(newestFirst?'time':'name');
 $:sortAction=$t(sortBy==='time'?'按名称排序':'按时间排序');
 $:filteredEntries=entries.filter(entry=>!scope||entry.directory||fileFilter==='all'||(fileFilter==='indexed'?indexedPaths.has(entry.path):fileFilter==='notes'?!!noteByPath.get(entry.path)&&attention(noteByPath.get(entry.path)!):!indexedPaths.has(entry.path)));
 // Load recursive times separately so the file list is usable during a cold scan.
 let folderTimes=new Map<string,number|undefined>();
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
 // The service lists folders first, then files. Preserve name order for ties.
 $:visibleEntries=sortBy==='time'
  ?[...filteredEntries].sort((a,b)=>Number(b.directory)-Number(a.directory)
    ||(folderTimes.get(b.path)??b.modified_ms??-1)-(folderTimes.get(a.path)??a.modified_ms??-1))
  :filteredEntries;
 let pictures:AnswerFigure[]=[];
 let viewing:number|null=null;
 const previewable=(entry:Entry)=>!entry.directory&&!entry.symlink&&isImage(entry.name);
 function previewImage(entry:Entry){
  const images=visibleEntries.filter(previewable);
  pictures=images.map(({path,name})=>({figure:{id:path,path,caption:name},number:0,index:-1}));
  viewing=images.indexOf(entry);
 }
 function closeImage(){viewing=null;pictures=[]}
 function openEntry(entry:Entry,unindexed:boolean){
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
 // The overview and each folder keep independent view preferences.
 $:viewKey='sag.files.grid:'+scope;
 $:grid=localStorage.getItem(viewKey)==='1';
 function setGrid(next:boolean){
  if(next===grid)return;
  if(next)localStorage.setItem(viewKey,'1');
  else localStorage.removeItem(viewKey);
  grid=next;
 }
 function restoreScroll(node:HTMLElement){node.scrollTop=session.fileScroll;return{destroy(){session.fileScroll=node.scrollTop}}}
</script>
<div class="library-workspace">
 {#if session.mode==='explore'}<div class="library-explore-heading"><Button.Root class="library-mode-back" onclick={()=>{session.mode='files';onModeChange?.()}}>{@html icon('back')}{$t('返回文件树模式')}</Button.Root><h1>{folderTitle??basename(scope)}</h1>{#if oncreate}<Button.Root class="outline library-folder-action new-document-action" onclick={oncreate}>{@html icon('plus')}{$t('新建文档')}</Button.Root>{/if}</div><ExploreView {scope} {session} {revision} {onopen}/>{:else}
 <div class="page-wrap folder-browser library-files" role="region" aria-label={$t(grid?'网格视图':'文件列表')} tabindex="-1" oncontextmenu={blankMenu} use:restoreScroll onscroll={(e)=>{session.fileScroll=e.currentTarget.scrollTop}}>
  <div class="page-heading"><div class="library-folder-heading"><div class="library-folder-title" class:web-library-title={!!webFolder}><h1>{scope?(folderTitle??basename(scope)):$t('已索引文件')}</h1>{#if scope}<Button.Root type="button" class="library-explore" onclick={()=>{session.mode='explore';onModeChange?.()}}>{$t('探索模式')}</Button.Root>{/if}<div class="library-folder-actions" class:web-library-actions={!!webFolder}>
   {#if webFolder&&onWebFolderCreated&&onWebUploaded}<WebLibraryActions folder={webFolder.path} canUpload={webFolder.canUpload} bind:creating={creatingWebFolder} onCreated={onWebFolderCreated} onUploaded={onWebUploaded} onCreateDocument={oncreate}/>{:else if oncreate}{#if oncreatefolder}<Button.Root class="outline library-folder-action" onclick={oncreatefolder}>{@html icon('plus')}{$t('新建文件夹')}</Button.Root>{/if}<Button.Root class="outline library-folder-action new-document-action" onclick={oncreate}>{@html icon('plus')}{$t('新建文档')}</Button.Root>{/if}{#if !scope&&onadd}<Button.Root class="outline library-folder-action" onclick={onadd}>{@html icon('plus')}{$t('添加文件夹')}</Button.Root>{/if}</div></div>
  <div class="library-folder-meta">
   <div class="file-tools" role="group" aria-label={$t('文件视图')}>
    {#if scope}
     <button type="button" class="library-file-filter" aria-label={$t('按索引状态筛选')} title={$t('按索引状态筛选')} onclick={()=>fileFilter=fileFilter==='all'?'indexed':fileFilter==='indexed'?'unindexed':fileFilter==='unindexed'&&scopeAttention?'notes':'all'}>{@html icon('filter')}{$t(fileFilter==='all'?'全部':fileFilter==='indexed'?'已索引':fileFilter==='unindexed'?'未索引':'待核对笔记')}</button>
     <button type="button" class="library-file-sort" aria-label={sortAction} title={sortAction} onclick={()=>session.sortBy=sortBy==='time'?'name':'time'}>{@html icon('sort')}{$t(sortBy==='time'?'时间':'名称')}</button>
    {/if}
    <div class="file-layout">
     <button type="button" title={$t('列表视图')} aria-label={$t('列表视图')} aria-pressed={!grid} onclick={()=>setGrid(false)}>{@html icon('bulletList')}</button>
     <button type="button" title={$t('网格视图')} aria-label={$t('网格视图')} aria-pressed={grid} onclick={()=>setGrid(true)}>{@html icon('grid')}</button>
    </div>
   </div>
   <p class="folder-count">{!scope&&totalFiles!==undefined?$t('{value0} 个文件夹 · {value1} 个已索引文件',{value0:entries.length,value1:totalFiles}):$t('{value0} 个文件夹 · {value1} 个文件',{value0:entries.filter(e=>e.directory).length,value1:visibleEntries.filter(e=>!e.directory).length})}</p>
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
  <div class="simple-file-list" class:file-grid={grid}>
   {#if scope}
    <Button.Root class="simple-file-row library-parent" aria-label={$t('返回上层')} onclick={()=>onbrowse(parent)}>
     {#if grid}
      <span class="tile-visual" aria-hidden="true"><span class="parent-icon">{@html icon('parent')}</span></span>
     {:else}
      {@html icon('back')}
     {/if}<span class="entry-name">{$t('返回上层')}</span>
    </Button.Root>
   {/if}
   {#each visibleEntries as entry}{@const fileState=entry.directory?undefined:fileIndexState(conversionByPath.get(entry.path)??indexedByPath.get(entry.path))}{@const image=previewable(entry)}
   {@const unindexed=!!scope&&!entry.directory&&!indexedPaths.has(entry.path)}
   <div class="simple-file-entry" class:unindexed role="presentation" oncontextmenu={(e:MouseEvent)=>{e.preventDefault();onmenu(e,entry.path,!scope&&roots.some(root=>root.path===entry.path),!entry.directory)}}><Button.Root class="simple-file-row" title={!grid&&unindexed&&!image?undefined:displayPath(entry.path)} onclick={()=>openEntry(entry,unindexed)}>
    {#if grid}
     <span class="tile-visual" aria-hidden="true">
      {#if entry.directory}
       <span class="tile-folder">{#if folderIcons.get(entry.path)==='folder-rss'}{@html icon('rss')}{:else if folderIcons.get(entry.path)==='folder-up'}{@html icon('arrow')}{/if}</span>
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
     {@html icon(entry.directory?folderIcons.get(entry.path)??'folder':image?'image':mediaKind(entry.name)?'play':'file')}
    {/if}<span class="entry-name">{entry.name}</span>{#if fileState}<span class="file-index-state" data-state={indexedByPath.get(entry.path)?.index_status} title={$t(fileState.description)+((conversionByPath.get(entry.path)??indexedByPath.get(entry.path))?.index_error?`\n${(conversionByPath.get(entry.path)??indexedByPath.get(entry.path))?.index_error}`:'')}>{$t(fileState.label)}</span>{/if}{#if !entry.directory&&noteByPath.get(entry.path)}{@const note=noteByPath.get(entry.path)!}<span class="note-badge" data-state={note.state} title={$t(note.state==='intact'?'笔记引用一致':note.state==='moved'?'笔记引用位置已更新':note.state==='changed'?'笔记引用的原文已改':note.state==='missing'?'笔记引用的来源缺失':'笔记未核对')}></span>{:else if entry.directory}{@const count=folderAttention(entry.path)}{#if count}<span class="note-badge-count" title={$t('{value0} 篇笔记需要关注',{value0:count})}>{count}</span>{/if}{/if}{#if entry.directory&&!grid}{@html icon('chevron')}{/if}</Button.Root></div>{/each}
  </div>
  {#if reading}<div class="empty" role="status">{$t('正在读取文件夹…')}</div>{:else if !entries.length}<div class="empty">{scope?$t('文件夹是空的'):$t(webFolder?'先创建文件夹，再上传文件或文件夹。':'添加文件夹并完成索引后，文件会显示在这里。')}</div>{:else if !visibleEntries.length}<div class="empty">{$t('没有符合条件的文件')}</div>{/if}
 </div>{/if}
</div>

{#if viewing!==null}
 {@const path=pictures[viewing].figure.path}
 <FigureViewer figures={pictures} index={viewing} onNavigate={next=>viewing=next} onClose={closeImage}
  onConverted={indexedPaths.has(path)?()=>{onbrowse(path);closeImage()}:undefined}/>
{/if}
{#if conversionPrompt}<Modal label={$t(promptProcessing?'文件正在处理中':promptNeedsOcr?'扫描件需要图片识别组件':'需要转换文档后才能检索')} onClose={()=>conversionPrompt=false}>
 <div class="dialog-head"><h2>{$t(promptProcessing?'文件正在处理中':promptNeedsOcr?'扫描件需要图片识别组件':'需要转换文档后才能检索')}</h2></div>
 <div class="dialog-body">{#if promptProcessing}<p>{$t('当前状态：{value0}',{value0:$t(scopeState)})}</p><p>{$t('后台处理完成后即可打开和检索，请在索引详情中查看进度。')}</p>{:else if promptNeedsOcr}<p>{$t('这个文件没有文字层，需要安装图片识别（OCR）组件后才能转换。')}</p>{:else if promptIssue}<p>{$t('索引时出错：{value0}',{value0:$t(promptIssue)})}</p>{:else}<p>{$t('请前往文件设置，配置文件格式和文档转换。')}</p>{/if}</div>
 <div class="dialog-footer"><Button.Root type="button" onclick={()=>conversionPrompt=false}>{$t('取消')}</Button.Root>{#if promptProcessing||onSettings}<Button.Root type="button" class="primary" onclick={()=>{conversionPrompt=false;if(promptProcessing)onIndexDetails?.();else onSettings?.()}}>{$t(promptProcessing?'查看索引详情':'去设置')}</Button.Root>{/if}</div>
</Modal>{/if}

<style>
 .library-folder-title,.library-folder-actions{flex-wrap:wrap}
 .library-folder-title h1{overflow-wrap:anywhere}
 .file-tools,.file-layout{display:flex;align-items:center;gap:2px}
 .file-tools{background:var(--color-hover);padding:3px;border-radius:8px;max-width:100%;flex-wrap:wrap}
 .file-tools button{display:inline-flex;align-items:center;justify-content:center;gap:5px;height:24px;padding:0 8px;border:0;border-radius:5px;background:transparent;font:inherit;color:var(--color-secondary);white-space:nowrap}
 .file-tools button:hover{background:var(--color-selected);color:var(--color-ink)}
 .file-tools :global(.icon){width:14px;height:14px}
 .library-file-sort+.file-layout::before{content:"";width:1px;height:14px;margin:0 4px 0 1px;background:color-mix(in srgb,currentColor 26%,transparent)}
 .file-layout button{width:30px;padding:0}
 .file-layout button[aria-pressed=true]{color:var(--color-ink);background:var(--color-paper);box-shadow:0 1px 3px var(--color-control-shadow)}
 .file-layout :global(.icon){width:15px;height:15px}
 .file-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(132px,100%),1fr));gap:14px 8px;padding-block:14px}
 .file-grid .simple-file-entry{min-width:0;border:0;align-items:stretch}
 .file-grid :global(.simple-file-row){position:relative;display:flex;flex-direction:column;align-items:center;justify-content:flex-start;gap:7px;padding:9px 6px;border:0;border-radius:10px;text-align:center;font-size:var(--text-ui)}
 .file-grid :global(.simple-file-row:hover){background:var(--color-hover)}
 .file-grid .simple-file-entry.unindexed :global(.simple-file-row){opacity:1}
 .file-grid .unindexed .entry-name{color:var(--color-muted)}
 .file-grid .entry-name{flex:none;font-size:var(--text-ui);display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;line-clamp:2;white-space:normal;overflow-wrap:anywhere;line-height:1.4;max-width:100%}
 .file-grid .file-index-state{flex:none;white-space:normal;line-height:1.35}
 .file-grid :is(.note-badge,.note-badge-count){position:absolute;top:10px;right:5px;flex:none}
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
 .parent-icon{display:grid;place-items:center;width:64px;height:64px;border:1px solid color-mix(in srgb,var(--color-ink) 32%,var(--color-paper));border-radius:50%;background:color-mix(in srgb,var(--color-ink) 7%,var(--color-paper))}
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
</style>
