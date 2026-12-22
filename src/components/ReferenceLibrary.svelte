<script lang="ts">
 import Input from './ui/Input.svelte';
 import Textarea from './ui/Textarea.svelte';
 import {Button} from 'bits-ui';
 import {api} from '../lib/api';
 import {icon} from '../lib/icons';
 import {t} from '../lib/i18n';
 import {buildCollectionTree,collectionPath,notePayload,notePreview,annotationColor,annotationColors,cslRequest,cslStyles,exportFilename,exportFormats,type CollectionItem,type CollectionNode} from '../lib/reference-features';
 type ItemNote={id:string;item_id:string;title:string;content:string;created_at:number};
 type Annotation={id:string;item_id:string;page:number;rect:string;text:string;comment:string;color:string;created_at:number};
 type Reference={id:string;type?:string;title:string;authors:string[];year?:number|null;venue?:string;doi?:string;url?:string;summary?:string;title_translated?:string|null;summary_translated?:string|null;tags?:string[];collections?:string[];file_path?:string|null;created_at?:number;volume?:string;issue?:string;pages?:string;publisher?:string;isbn?:string;language?:string;extra?:string};
 let {onClose}:{onClose:()=>void}=$props();
 let items=$state<Reference[]>([]);
 let tagsText=$state('');let collectionsText=$state('');let filterCollection=$state('');let filterTag=$state('');let importFormat=$state('import_bibtex');
 let message=$state('');
 let busy=$state(false);
 let captureInput=$state('');
 let autoTranslate=$state(true);
 let query=$state('');
 let sort=$state('updated');
 let bibtexOpen=$state(false);
 let bibtex=$state('');
 let editingId=$state('');
 let title=$state('');let authors=$state('');let year=$state('');let venue=$state('');let doi=$state('');let url=$state('');
 let volume=$state('');let issue=$state('');let pages=$state('');let publisher=$state('');let isbn=$state('');let language=$state('');let extra=$state('');
 let collections=$state<CollectionItem[]>([]);
 let newCollection=$state('');
 let newCollectionParent=$state('');
 let renamingId=$state('');
 let renameValue=$state('');
 let activeItem=$state<Reference|null>(null);
 let notes=$state<ItemNote[]>([]);
 let noteTitle=$state('');
 let noteContent=$state('');
 let annotations=$state<Annotation[]>([]);
 let annPage=$state('1');
 let annRect=$state('');
 let annText=$state('');
 let annComment=$state('');
 let annColor=$state('yellow');
 let cslStyle=$state('apa');
 let cslEntries=$state<string[]>([]);
 let exportFormat=$state('biblatex');
 let viewMode=$state<'all'|'recent'|'dups'>('all');
 let formOpen=$state(false);
 let createOpen=$state(false);
 const collectionTree=$derived(buildCollectionTree(collections));
 const dupGroups=$derived.by(()=>{
  const by=new Map<string,string[]>();
  for(const i of items){
   const key=(i.doi||'').trim().toLowerCase()||(i.title||'').trim().toLowerCase().replace(/\s+/g,' ');
   if(!key)continue;
   by.set(key,[...(by.get(key)||[]),i.id]);
  }
  return [...by.values()].filter(g=>g.length>1);
 });
 const dupIds=$derived(new Set(dupGroups.flat()));
 const allCollections=$derived.by(()=>{
  const set=new Set<string>();
  for(const i of items)for(const c of i.collections||[]){
   const parts=c.split('/').map(p=>p.trim()).filter(Boolean);
   parts.forEach((_,k)=>set.add(parts.slice(0,k+1).join('/')));
  }
  return [...set].sort((a,b)=>a.localeCompare(b));
 });
 const allTags=$derived([...new Set(items.flatMap(i=>i.tags||[]))].sort());
 const shown=$derived.by(()=>{
  const q=query.trim().toLowerCase();
  const base=viewMode==='dups'?items.filter(i=>dupIds.has(i.id)):items;
  const list=base.filter(i=>(!filterCollection||(i.collections||[]).some(c=>c===filterCollection||c.startsWith(filterCollection+'/')))&&(!filterTag||(i.tags||[]).includes(filterTag))&&(!q||[i.title,i.title_translated,i.authors?.join(' '),i.venue,i.doi,i.url,...(i.collections||[]),...(i.tags||[])].filter(Boolean).join(' ').toLowerCase().includes(q)));
  const s=[...list];
  if(viewMode==='recent')s.sort((a,b)=>(b.created_at||0)-(a.created_at||0));
  else if(sort==='title')s.sort((a,b)=>(a.title||'').localeCompare(b.title||''));
  else if(sort==='year')s.sort((a,b)=>(b.year||0)-(a.year||0));
  return s;
 });
 async function load(){try{items=await api<Reference[]>('list_references');collections=await api<CollectionItem[]>('list_collections')}catch(e){message=String(e)}}
 $effect(()=>{void load()});
 function resetForm(){formOpen=false;editingId='';title=authors=year=venue=doi=url=tagsText=collectionsText=volume=issue=pages=publisher=isbn=language=extra=''}
 function editItem(item:Reference){
  formOpen=true;editingId=item.id;title=item.title||'';authors=(item.authors||[]).join(', ');year=item.year?String(item.year):'';venue=item.venue||'';doi=item.doi||'';url=item.url||'';tagsText=(item.tags||[]).join(', ');collectionsText=(item.collections||[]).join(', ');volume=item.volume||'';issue=item.issue||'';pages=item.pages||'';publisher=item.publisher||'';isbn=item.isbn||'';language=item.language||'';extra=item.extra||'';
 }
 async function save(){
  if(!title.trim()){message=$t('请填写标题');return}
  try{
   await api('save_reference',{reference:{id:editingId,title:title.trim(),authors:authors.split(',').map(s=>s.trim()).filter(Boolean),year:year?Number(year):null,venue:venue.trim(),doi:doi.trim(),url:url.trim(),tags:tagsText.split(',').map(s=>s.trim()).filter(Boolean),collections:collectionsText.split(',').map(s=>s.trim()).filter(Boolean),volume:volume.trim(),issue:issue.trim(),pages:pages.trim(),publisher:publisher.trim(),isbn:isbn.trim(),language:language.trim(),extra:extra.trim()}});
   resetForm();message=$t('已保存');await load();
  }catch(e){message=String(e)}
 }
 async function capture(){
  if(!captureInput.trim())return;
  busy=true;message=$t('正在抓取…');
  try{const ref=await api<Reference>('capture_reference',{input:captureInput.trim(),translate:autoTranslate});message=$t('已抓取文献')+(ref.title?('：'+ref.title):(ref.doi||ref.url||''));captureInput='';await load()}
  catch(e){message=String(e)}
  finally{busy=false}
 }
 async function translateItem(id:string){
  busy=true;message=$t('正在翻译…');
  try{await api('translate_reference',{id,lang:null});message=$t('翻译完成');await load()}
  catch(e){message=String(e)}
  finally{busy=false}
 }
 async function remove(id:string){
  if(!confirm($t('确定删除这条文献？')))return;
  try{await api('delete_reference',{id});if(editingId===id)resetForm();await load()}catch(e){message=String(e)}
 }
 async function importBibtex(){
  if(!bibtex.trim())return;
  try{const saved=await api<Reference[]>(importFormat,{text:bibtex});message=$t('已导入 {value0} 条文献',{value0:saved.length});bibtex='';bibtexOpen=false;await load()}catch(e){message=String(e)}
 }
 function exportBibtex(){
  const clean=(v:unknown)=>String(v??'').replace(/[{}]/g,'');
  const entries=items.map((r,i)=>{
   const surname=(r.authors?.[0]||'ref').split(/\s+/).pop()?.toLowerCase().replace(/[^a-z0-9]/g,'')||'ref';
   const fields:Array<[string,string]>=[['title',r.title],['author',(r.authors||[]).join(' and ')],['journal',r.venue||''],['year',r.year?String(r.year):''],['doi',r.doi||''],['url',r.url||'']];
   const body=fields.filter(([,v])=>v).map(([k,v])=>`  ${k} = {${clean(v)}}`).join(',\n');
   return `@${r.type||'article'}{${surname}${r.year||''}${i},\n${body}\n}`;
  });
  const blob=new Blob([entries.join('\n\n')],{type:'text/plain'});
  const a=document.createElement('a');a.href=URL.createObjectURL(blob);a.download='references.bib';a.click();URL.revokeObjectURL(a.href);
 }
 function exportCsljson(){
  const list=items.map(r=>({type:r.type||'article-journal',title:r.title,author:(r.authors||[]).map(a=>{const p=a.trim().split(/\s+/);return p.length>1?{family:p.pop(),given:p.join(' ')}:{literal:a}}),issued:r.year?{'date-parts':[[r.year]]}:undefined,'container-title':r.venue||undefined,DOI:r.doi||undefined,URL:r.url||undefined,abstract:r.summary||undefined,keyword:(r.tags||[]).join(',')||undefined}));
  const blob=new Blob([JSON.stringify(list,null,2)],{type:'application/json'});
  const a=document.createElement('a');a.href=URL.createObjectURL(blob);a.download='references.csl.json';a.click();URL.revokeObjectURL(a.href);
 }
 async function mergeDuplicates(){
  if(!confirm($t('合并重复文献？')))return;
  busy=true;
  try{
   for(const ids of dupGroups){
    const group=ids.map(id=>items.find(i=>i.id===id)).filter((x):x is Reference=>!!x);
    const [first,...rest]=group;
    if(!first||!rest.length)continue;
    const merged={...first};
    for(const r of rest){
     if(!merged.summary&&r.summary)merged.summary=r.summary;
     if(!merged.title_translated&&r.title_translated)merged.title_translated=r.title_translated;
     if(!merged.summary_translated&&r.summary_translated)merged.summary_translated=r.summary_translated;
     if(!merged.file_path&&r.file_path)merged.file_path=r.file_path;
     if(!merged.url&&r.url)merged.url=r.url;
     if(!merged.doi&&r.doi)merged.doi=r.doi;
     if(!merged.venue&&r.venue)merged.venue=r.venue;
     if(!merged.year&&r.year)merged.year=r.year;
     if(!merged.authors?.length&&r.authors?.length)merged.authors=r.authors;
    }
    merged.tags=[...new Set(group.flatMap(x=>x.tags||[]))];
    merged.collections=[...new Set(group.flatMap(x=>x.collections||[]))];
    await api('save_reference',{reference:merged});
    for(const r of rest)await api('delete_reference',{id:r.id});
   }
   message=$t('已合并重复文献');await load();
  }catch(e){message=String(e)}finally{busy=false}
 }
 async function openFile(path:string){try{await api('open_source_file',{path})}catch(e){message=String(e)}}
 async function createCollection(){
  if(!newCollection.trim())return;
  try{await api('create_collection',{name:newCollection.trim(),parent:newCollectionParent.trim()||null});newCollection='';await load()}catch(e){message=String(e)}
 }
 async function renameCollection(id:string,name:string){
  if(!name.trim())return;
  try{await api('rename_collection',{id,name:name.trim()});renamingId='';await load()}catch(e){message=String(e)}
 }
 async function deleteCollection(id:string){
  if(!confirm($t('确定删除该集合？')))return;
  try{await api('delete_collection',{id});await load()}catch(e){message=String(e)}
 }
 async function openItem(item:Reference){
  activeItem=item;noteTitle='';noteContent='';
  try{notes=await api<ItemNote[]>('item_notes',{itemId:item.id});annotations=await api<Annotation[]>('list_annotations',{itemId:item.id})}catch(e){message=String(e)}
 }
 async function reloadNotes(){
  if(!activeItem)return;
  try{notes=await api<ItemNote[]>('item_notes',{itemId:activeItem.id})}catch(e){message=String(e)}
 }
 async function addNote(){
  if(!activeItem||!noteContent.trim())return;
  const payload=notePayload(activeItem.id,noteTitle,noteContent);
  try{await api('attach_item_note',{itemId:payload.item_id,title:payload.title,content:payload.content});noteTitle='';noteContent='';await reloadNotes()}catch(e){message=String(e)}
 }
 async function deleteNote(id:string){
  try{await api('detach_item_note',{id});await reloadNotes()}catch(e){message=String(e)}
 }
 async function reloadAnnotations(){
  if(!activeItem)return;
  try{annotations=await api<Annotation[]>('list_annotations',{itemId:activeItem.id})}catch(e){message=String(e)}
 }
 async function addAnnotation(){
  if(!activeItem||!annRect.trim())return;
  try{await api('add_annotation',{annotation:{item_id:activeItem.id,page:Number(annPage)||1,rect:annRect.trim(),text:annText,comment:annComment,color:annotationColor(annColor)}});annRect=annText=annComment='';await reloadAnnotations()}catch(e){message=String(e)}
 }
 async function deleteAnnotation(id:string){
  try{await api('delete_annotation',{id});await reloadAnnotations()}catch(e){message=String(e)}
 }
 async function renderCitations(){
  try{const res=await api<{style:string;entries:string[]}>('render_csl',{ids:cslRequest(shown.map(i=>i.id),cslStyle).ids,style:cslStyle});cslEntries=res.entries}catch(e){message=String(e)}
 }
 async function copyCitations(){
  try{await navigator.clipboard.writeText(cslEntries.join('\n'));message=$t('已复制参考文献')}catch(e){message=String(e)}
 }
 async function exportLibrary(){
  if(!items.length)return;
  try{
   const res=await api<{format:string;text:string}>('export_references',{format:exportFormat,ids:items.map(i=>i.id)});
   const meta=exportFormats.find(f=>f.id===exportFormat);
   const blob=new Blob([res.text],{type:meta?.mime||'text/plain'});
   const a=document.createElement('a');a.href=URL.createObjectURL(blob);a.download=exportFilename(exportFormat);a.click();URL.revokeObjectURL(a.href);
  }catch(e){message=String(e)}
 }
</script>
<div class="ref-page" role="region" aria-label={$t('文献库')}>
 <header class="ref-page-head"><h2>{$t('文献库')}</h2><Button.Root type="button" class="icon-button" aria-label={$t('关闭')} onclick={onClose}>{@html icon('close')}</Button.Root></header>
 <div class="ref-page-layout" class:has-detail={!!activeItem}>
  <aside class="ref-side" aria-label={$t('文献库导航')}>
   <nav class="ref-side-group">
    <p class="ref-side-heading">{$t('文献库')}</p>
    <button type="button" class="ref-side-item" aria-current={viewMode==='all'&&!filterCollection&&!filterTag?'page':undefined} class:active={viewMode==='all'&&!filterCollection&&!filterTag} onclick={()=>{viewMode='all';filterCollection='';filterTag=''}}>{@html icon('book')}<span>{$t('全部文献')}</span><em>{items.length}</em></button>
    <button type="button" class="ref-side-item" aria-current={viewMode==='recent'?'page':undefined} class:active={viewMode==='recent'} onclick={()=>{viewMode='recent';filterCollection='';filterTag=''}}>{@html icon('clock')}<span>{$t('最近添加')}</span></button>
    <button type="button" class="ref-side-item" aria-current={viewMode==='dups'?'page':undefined} class:active={viewMode==='dups'} onclick={()=>{viewMode='dups';filterCollection='';filterTag=''}}>{@html icon('copy')}<span>{$t('重复条目')}</span>{#if dupGroups.length}<em>{dupGroups.length}</em>{/if}</button>
   </nav>
   <nav class="ref-side-group">
    <p class="ref-side-heading"><span>{$t('集合')}</span><button type="button" class="ref-side-add" aria-label={$t('新建集合')} title={$t('新建集合')} onclick={()=>createOpen=!createOpen}>{@html icon('plus')}</button></p>
    {#if createOpen}
     <div class="ref-side-create">
      <Input bind:value={newCollection} placeholder={$t('新建集合名')}/>
      <select class="ref-select" bind:value={newCollectionParent} aria-label={$t('父集合')}>
       <option value="">{$t('顶层')}</option>
       {#each collections as c (c.id)}<option value={c.id}>{collectionPath(collections,c.id).join(' / ')}</option>{/each}
      </select>
      <Button.Root type="button" class="outline small" onclick={()=>void createCollection()}>{$t('新建集合')}</Button.Root>
     </div>
    {/if}
    {#if collectionTree.length}
     <ul class="ref-collection-list">
      {#snippet collectionRow(node: CollectionNode, depth: number)}
       <li class="ref-collection-row" style={`--depth:${depth}`}>
        {#if renamingId===node.id}
         <Input class="ref-collection-rename" bind:value={renameValue} placeholder={$t('集合名')}/>
         <Button.Root type="button" class="outline small" onclick={()=>void renameCollection(node.id,renameValue)}>{$t('保存')}</Button.Root>
        {:else}
         <button type="button" class="ref-side-item ref-collection-open" title={collectionPath(collections,node.id).join(' / ')} aria-pressed={filterCollection===collectionPath(collections,node.id).join('/')} onclick={()=>{filterCollection=collectionPath(collections,node.id).join('/');filterTag=''}}>{@html icon('folder')}<span>{node.name}</span></button>
         <button type="button" class="ref-row-action" title={$t('重命名')} aria-label={$t('重命名')} onclick={()=>{renamingId=node.id;renameValue=node.name}}>{@html icon('edit')}</button>
        {/if}
        <button type="button" class="ref-row-action ref-delete" title={$t('删除')} aria-label={$t('删除')} onclick={()=>void deleteCollection(node.id)}>{@html icon('delete')}</button>
       </li>
       {#each node.children as child (child.id)}{@render collectionRow(child, depth+1)}{/each}
      {/snippet}
      {#each collectionTree as node (node.id)}{@render collectionRow(node, 0)}{/each}
     </ul>
    {/if}
   </nav>
   <nav class="ref-side-group">
    <p class="ref-side-heading">{$t('标签')}</p>
    {#if allTags.length}
     <div class="ref-tag-cloud">{#each allTags as g (g)}<button type="button" class="ref-tag-chip" class:active={filterTag===g} aria-pressed={filterTag===g} onclick={()=>filterTag=filterTag===g?'':g}>#{g}</button>{/each}</div>
    {:else}
     <p class="ref-side-empty">{$t('暂无标签')}</p>
    {/if}
   </nav>
  </aside>

  <main class="ref-main">
   <div class="ref-main-toolbar">
    <div class="ref-search-wrap">{@html icon('search')}<Input class="ref-search" bind:value={query} placeholder={$t('搜索标题、作者、DOI')}/></div>
    <select class="ref-select" bind:value={sort} aria-label={$t('排序')}>
     <option value="updated">{$t('最近更新')}</option>
     <option value="title">{$t('标题')}</option>
     <option value="year">{$t('年份')}</option>
    </select>
    <Button.Root type="button" class="outline small" onclick={()=>{formOpen=!formOpen;bibtexOpen=false}}>{@html icon('plus')}{$t('添加文献')}</Button.Root>
    <Button.Root type="button" class="outline small" onclick={()=>{bibtexOpen=!bibtexOpen;formOpen=false}}>{@html icon('download')}{$t('导入文献')}</Button.Root>
   </div>
   {#if filterCollection||filterTag}
    <div class="ref-filter-bar">
     {#if filterCollection}<span class="ref-filter-chip">{@html icon('folder')}{filterCollection.split('/').join(' / ')}</span>{/if}
     {#if filterTag}<span class="ref-filter-chip">#{filterTag}</span>{/if}
     <button type="button" class="ref-side-add ref-clear-filter" aria-label={$t('清除筛选')} title={$t('清除筛选')} onclick={()=>{filterCollection='';filterTag=''}}>{@html icon('close')}</button>
    </div>
   {/if}
   {#if message}<p class="ref-msg" role="status">{message}</p>{/if}
   {#if formOpen||editingId}
    <section class="ref-panel ref-editor">
     <div class="ref-panel-head"><h3 class="ref-panel-title">{editingId?$t('编辑'):$t('添加文献')}</h3><button type="button" class="ref-row-action ref-editor-close" aria-label={$t('取消')} title={$t('取消')} onclick={resetForm}>{@html icon('close')}</button></div>
     <div class="ref-capture">
      <Input class="ref-capture-input" bind:value={captureInput} placeholder={$t('DOI、arXiv 编号或网页链接')} onkeydown={(e)=>{if(e.key==='Enter')void capture()}}/>
      <label class="ref-check"><input type="checkbox" bind:checked={autoTranslate}/>{$t('自动翻译')}</label>
      <Button.Root type="button" class="primary small" disabled={busy} onclick={()=>void capture()}>{@html icon('download')}{$t('抓取')}</Button.Root>
     </div>
     <div class="ref-form">
      <Input class="ref-span" bind:value={title} placeholder={$t('标题')}/>
      <Input bind:value={authors} placeholder={$t('作者（逗号分隔）')}/>
      <Input bind:value={year} placeholder={$t('年份')}/>
      <Input bind:value={venue} placeholder={$t('期刊/会议')}/>
      <Input bind:value={doi} placeholder="DOI"/>
      <Input bind:value={language} placeholder={$t('语言')}/>
      <Input bind:value={url} placeholder="URL"/>
      <Input bind:value={volume} placeholder={$t('卷')}/>
      <Input bind:value={issue} placeholder={$t('期')}/>
      <Input bind:value={pages} placeholder={$t('页码')}/>
      <Input bind:value={publisher} placeholder={$t('出版社')}/>
      <Input bind:value={isbn} placeholder="ISBN"/>
      <Input bind:value={extra} placeholder={$t('其他')}/>
      <Input class="ref-span" bind:value={collectionsText} placeholder={$t('集合（逗号分隔，/ 表示层级）')}/>
      <Input class="ref-span" bind:value={tagsText} placeholder={$t('标签（逗号分隔）')}/>
      <div class="ref-form-actions">
       <Button.Root type="button" class="primary small" onclick={()=>void save()}>{editingId?$t('保存'):$t('添加')}</Button.Root>
       <Button.Root type="button" class="outline small" onclick={resetForm}>{$t('取消')}</Button.Root>
      </div>
     </div>
    </section>
   {/if}
   {#if bibtexOpen}
    <section class="ref-panel ref-bibtex">
     <div class="ref-panel-head"><h3 class="ref-panel-title">{$t('导入文献')}</h3><button type="button" class="ref-row-action ref-editor-close" aria-label={$t('关闭')} title={$t('关闭')} onclick={()=>bibtexOpen=false}>{@html icon('close')}</button></div>
     <select class="ref-select" bind:value={importFormat} aria-label={$t('导入格式')}><option value="import_bibtex">BibTeX</option><option value="import_ris">RIS</option><option value="import_csl">CSL-JSON</option></select>
     <Textarea rows={4} bind:value={bibtex} placeholder={$t('粘贴 BibTeX / RIS / CSL-JSON 文本')}/>
     <Button.Root type="button" class="outline small" onclick={()=>void importBibtex()}>{$t('导入')}</Button.Root>
    </section>
   {/if}
   {#if dupGroups.length&&viewMode!=='dups'}
    <div class="ref-msg ref-dup-bar" role="status"><span>{$t('发现重复文献')}：{dupGroups.length}</span><Button.Root type="button" class="outline small" disabled={busy} onclick={()=>void mergeDuplicates()}>{$t('合并重复')}</Button.Root></div>
   {/if}
   <ul class="ref-list">
    {#each shown as item (item.id)}
     <li class="ref-item" class:selected={activeItem?.id===item.id}>
      <span class="ref-item-icon" aria-hidden="true">{@html icon('book')}</span>
      <div class="ref-info">
       <strong>{item.title||$t('未命名文献')}</strong>
       {#if item.title_translated}<em class="ref-translated">{item.title_translated}</em>{/if}
       <small>{[item.authors?.join(', '),item.year,item.venue,item.doi].filter(Boolean).join(' · ')}</small>
       {#if dupIds.has(item.id)}<small class="ref-translated">{$t('重复')}</small>{/if}
       {#if item.collections?.length||item.tags?.length}<small class="ref-translated">{[...(item.collections||[]).map(c=>$t('集合')+'：'+c.split('/').join(' / ')),...(item.tags||[]).map(g=>'#'+g)].join(' · ')}</small>{/if}
       {#if item.summary}<details class="ref-summary"><summary>{$t('摘要')}</summary><p>{item.summary}</p>{#if item.summary_translated}<p class="ref-translated">{item.summary_translated}</p>{/if}</details>{/if}
       {#if item.file_path}<small class="ref-file">{@html icon('file')}<span>{item.file_path}</span></small>{/if}
      </div>
      <div class="ref-actions">
       <Button.Root type="button" class="text-button" onclick={()=>void openItem(item)}>{$t('详情')}</Button.Root>
       {#if item.file_path}<Button.Root type="button" class="text-button" onclick={()=>void openFile(item.file_path!)}>{$t('打开 PDF')}</Button.Root>{/if}
       <Button.Root type="button" class="icon-button" title={$t('翻译')} aria-label={$t('翻译')} disabled={busy} onclick={()=>void translateItem(item.id)}>{@html icon('globe')}</Button.Root>
       <Button.Root type="button" class="icon-button" title={$t('编辑')} aria-label={$t('编辑')} onclick={()=>editItem(item)}>{@html icon('edit')}</Button.Root>
       <Button.Root type="button" class="icon-button ref-delete" title={$t('删除')} aria-label={$t('删除')} onclick={()=>void remove(item.id)}>{@html icon('delete')}</Button.Root>
      </div>
     </li>
    {:else}
     <li class="ref-empty">{@html icon('book')}<span>{$t('暂无文献')}</span></li>
    {/each}
   </ul>
   {#if cslEntries.length}
    <section class="ref-panel ref-cite-result"><h3 class="ref-panel-title">{$t('参考文献')}</h3><ol class="ref-citation-list">{#each cslEntries as entry, i (i)}<li>{entry}</li>{/each}</ol></section>
   {/if}
  </main>

  {#if activeItem}
   <aside class="ref-detail" aria-label={$t('条目详情')}>
    <div class="ref-panel-head"><strong>{activeItem.title||$t('未命名文献')}</strong><Button.Root type="button" class="text-button" onclick={()=>{activeItem=null;notes=[];annotations=[]}}>{$t('收起')}</Button.Root></div>
    {#if activeItem.authors?.length||activeItem.year||activeItem.venue||activeItem.volume||activeItem.issue||activeItem.pages||activeItem.publisher||activeItem.isbn||activeItem.language||activeItem.doi}
     <small class="ref-detail-meta">{[activeItem.authors?.join(', '),activeItem.year,activeItem.venue,activeItem.volume&&$t('卷')+' '+activeItem.volume,activeItem.issue&&$t('期')+' '+activeItem.issue,activeItem.pages&&$t('页码')+' '+activeItem.pages,activeItem.publisher,activeItem.isbn&&'ISBN '+activeItem.isbn,activeItem.language,activeItem.doi].filter(Boolean).join(' · ')}</small>
    {/if}
    <section class="ref-detail-section">
     <h3>{$t('条目笔记')}</h3>
     {#if notes.length}
      <ul class="ref-detail-list">{#each notes as n (n.id)}<li><div class="ref-detail-body"><strong>{n.title}</strong><span>{notePreview(n.content)}</span></div><div class="ref-actions"><Button.Root type="button" class="icon-button ref-delete" title={$t('删除笔记')} aria-label={$t('删除笔记')} onclick={()=>void deleteNote(n.id)}>{@html icon('delete')}</Button.Root></div></li>{/each}</ul>
     {:else}<p class="ref-empty">{$t('暂无笔记')}</p>{/if}
     <div class="ref-detail-form">
      <Input bind:value={noteTitle} placeholder={$t('笔记标题')}/>
      <Textarea rows={2} bind:value={noteContent} placeholder={$t('笔记内容')}/>
      <div class="ref-detail-form-actions"><Button.Root type="button" class="outline small" onclick={()=>void addNote()}>{$t('添加笔记')}</Button.Root></div>
     </div>
    </section>
    <section class="ref-detail-section">
     <h3>{$t('PDF 标注')}</h3>
     {#if annotations.length}
      <ul class="ref-detail-list">{#each annotations as a (a.id)}<li><span class="ref-annotation-swatch" data-color={a.color}></span><div class="ref-detail-body"><strong>{$t('第 {value0} 页',{value0:a.page})}</strong><span>{a.text}</span>{#if a.comment}<em class="ref-translated">{a.comment}</em>{/if}<small>{a.rect}</small></div><div class="ref-actions"><Button.Root type="button" class="icon-button ref-delete" title={$t('删除标注')} aria-label={$t('删除标注')} onclick={()=>void deleteAnnotation(a.id)}>{@html icon('delete')}</Button.Root></div></li>{/each}</ul>
     {:else}<p class="ref-empty">{$t('暂无标注')}</p>{/if}
     <div class="ref-detail-form">
      <div class="ref-detail-grid">
       <Input bind:value={annPage} placeholder={$t('页码')}/>
       <select class="ref-select" bind:value={annColor} aria-label={$t('颜色')}>{#each annotationColors as c (c)}<option value={c}>{c}</option>{/each}</select>
       <Input class="ref-span" bind:value={annRect} placeholder={$t('选区 x1,y1,x2,y2')}/>
       <Input class="ref-span" bind:value={annText} placeholder={$t('高亮文本')}/>
       <Input class="ref-span" bind:value={annComment} placeholder={$t('批注')}/>
      </div>
      <div class="ref-detail-form-actions"><Button.Root type="button" class="outline small" onclick={()=>void addAnnotation()}>{$t('添加标注')}</Button.Root></div>
     </div>
    </section>
   </aside>
  {/if}
 </div>
 <footer class="ref-page-foot">
  <div class="ref-export-group">
   <span class="ref-toolbar-label">{$t('引用样式')}</span>
   <select class="ref-select" bind:value={cslStyle} aria-label={$t('引用样式')}>{#each cslStyles as s (s.id)}<option value={s.id}>{s.label}</option>{/each}</select>
   <Button.Root type="button" class="outline small" disabled={!shown.length} onclick={()=>void renderCitations()}>{$t('生成参考文献')}</Button.Root>
   <Button.Root type="button" class="outline small" disabled={!cslEntries.length} onclick={()=>void copyCitations()}>{@html icon('copy')}{$t('复制引用')}</Button.Root>
  </div>
  <span class="ref-foot-divider" aria-hidden="true"></span>
  <div class="ref-export-group">
   <span class="ref-toolbar-label">{$t('导出格式')}</span>
   <select class="ref-select" bind:value={exportFormat} aria-label={$t('导出格式')}>{#each exportFormats as f (f.id)}<option value={f.id}>{f.label}</option>{/each}</select>
   <Button.Root type="button" class="outline small" disabled={!items.length} onclick={()=>void exportLibrary()}>{@html icon('download')}{$t('导出所选格式')}</Button.Root>
  </div>
  <div class="ref-export-group">
   <Button.Root type="button" class="outline small" disabled={!items.length} onclick={exportBibtex}>{@html icon('download')}{$t('导出 BibTeX')}</Button.Root>
   <Button.Root type="button" class="outline small" disabled={!items.length} onclick={exportCsljson}>{@html icon('download')}CSL-JSON</Button.Root>
  </div>
  <Button.Root type="button" class="outline small ref-foot-close" onclick={onClose}>{$t('关闭')}</Button.Root>
 </footer>
</div>
<style>
 .ref-page{position:absolute;inset:0;z-index:30;display:flex;flex-direction:column;background:var(--color-paper);color:var(--color-ink);font-family:var(--font-body)}
 .ref-page-head{display:flex;align-items:center;justify-content:space-between;height:44px;min-height:44px;padding:0 16px 0 24px;border-bottom:1px solid var(--color-rule);background:var(--color-titlebar)}
 .ref-page-head h2{margin:0;font-family:var(--font-body);font-size:15px;font-weight:600;line-height:1.3;letter-spacing:0}
 .ref-page-head :global(.icon-button){width:28px;height:28px;border-radius:50%;color:var(--color-secondary)}
 .ref-page-head :global(.icon){width:15px;height:15px}
 .ref-page-layout{position:relative;flex:1;min-height:0;display:grid;grid-template-columns:252px minmax(0,1fr)}
 .ref-page-layout.has-detail{grid-template-columns:252px minmax(0,1fr) 320px}
 .ref-side{display:flex;flex-direction:column;gap:16px;padding:14px 10px;border-right:1px solid var(--color-rule);background:var(--color-panel);overflow:auto;min-height:0}
 .ref-side-group{display:flex;flex-direction:column;gap:2px}
 .ref-side-heading{display:flex;align-items:center;justify-content:space-between;margin:0 0 4px;padding:0 10px;font-size:11px;font-weight:500;letter-spacing:0;color:var(--color-muted)}
 .ref-side-add{display:grid;place-items:center;width:24px;height:24px;padding:0;border:0;border-radius:6px;background:transparent;color:var(--color-secondary);cursor:pointer}
 .ref-side-add:hover{background:var(--color-hover);color:var(--color-ink)}
 .ref-side-add :global(.icon){width:13px;height:13px}
 .ref-side-item{display:flex;align-items:center;gap:8px;width:100%;min-height:30px;padding:4px 10px;border:0;border-radius:7px;background:transparent;color:var(--color-ink);font:inherit;font-size:13px;line-height:20px;text-align:left;cursor:pointer;white-space:nowrap}
 .ref-side-item:hover{background:var(--color-hover)}
 .ref-side-item.active{background:var(--color-selected);color:var(--color-ink);font-weight:500}
 .ref-side-item :global(.icon){width:15px;height:15px;flex-shrink:0;color:var(--color-secondary)}
 .ref-side-item span{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 .ref-side-item em{font-style:normal;font-size:11px;color:var(--color-muted);font-variant-numeric:tabular-nums}
 .ref-side-empty{margin:0;padding:0 10px;font-size:12px;color:var(--color-muted)}
 .ref-side-create{display:flex;flex-direction:column;gap:6px;padding:6px 8px 8px}
 .ref-side-create :global(input){min-width:0}
 .ref-collection-list{list-style:none;margin:0;padding:0;display:flex;flex-direction:column;gap:1px}
 .ref-collection-row{display:flex;align-items:center;gap:2px;padding-left:calc(var(--depth,0)*14px)}
 .ref-collection-row .ref-collection-open{flex:1;min-width:0}
 .ref-row-action{display:grid;place-items:center;width:24px;height:24px;padding:0;flex-shrink:0;border:0;border-radius:6px;background:transparent;color:var(--color-muted);cursor:pointer;opacity:0}
 .ref-collection-row .ref-collection-open[aria-pressed="true"]+.ref-row-action,.ref-editor-close{opacity:1}
 @media (hover:none){.ref-row-action{opacity:1}}
 .ref-collection-row:hover .ref-row-action,.ref-collection-row:focus-within .ref-row-action,.ref-collection-row .ref-row-action:focus-visible{opacity:1}
 .ref-row-action:hover{background:var(--color-hover);color:var(--color-ink)}
 .ref-row-action.ref-delete:hover{color:var(--color-danger,#c0392b)}
 .ref-row-action :global(.icon){width:13px;height:13px}
 .ref-collection-row :global(.ref-collection-rename){width:110px;height:28px}
 .ref-tag-cloud{display:flex;flex-wrap:wrap;gap:4px;padding:0 8px}
 .ref-tag-chip{max-width:100%;padding:2px 8px;border:1px solid var(--color-rule);border-radius:999px;background:var(--color-paper);color:var(--color-secondary);font-size:12px;line-height:18px;cursor:pointer;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 .ref-tag-chip:hover{color:var(--color-ink);border-color:var(--color-focus)}
 .ref-tag-chip.active{background:var(--color-selected);color:var(--color-ink);border-color:var(--color-selected)}
 .ref-main{min-width:0;min-height:0;overflow:auto;display:flex;flex-direction:column;gap:10px;padding:14px 24px 18px}
 .ref-main-toolbar{display:flex;gap:8px;align-items:center;flex-wrap:wrap}
 .ref-main-toolbar :global(.outline){display:inline-flex;align-items:center;gap:6px;height:32px;padding:0 10px}
 .ref-main-toolbar :global(.outline .icon){display:block;width:14px;height:14px;stroke-width:1.5}
 .ref-search-wrap{position:relative;flex:1;min-width:180px}
 .ref-search-wrap :global(.icon){position:absolute;left:10px;top:50%;width:14px;height:14px;transform:translateY(-50%);color:var(--color-secondary);pointer-events:none}
 .ref-search-wrap :global(.ref-search){width:100%;height:34px;padding:0 10px 0 30px;border-radius:8px;background:var(--color-panel);font-size:13px}
 .ref-filter-bar{display:flex;gap:6px;align-items:center;flex-wrap:wrap}
 .ref-filter-chip{display:inline-flex;align-items:center;gap:5px;padding:2px 8px;border:1px solid var(--color-rule);border-radius:999px;background:var(--color-panel);font-size:12px;line-height:18px;color:var(--color-secondary)}
 .ref-filter-chip :global(.icon){width:12px;height:12px}
 .ref-panel{display:flex;flex-direction:column;gap:8px;padding:12px;border:1px solid var(--color-rule);border-radius:10px;background:var(--color-panel)}
 .ref-panel-title{margin:0;font-size:12px;font-weight:500;line-height:18px;color:var(--color-secondary)}
 .ref-editor{gap:10px}
 .ref-capture{display:flex;gap:8px;align-items:center}
 .ref-capture :global(.ref-capture-input){flex:1;min-width:0;height:32px;padding:0 10px;border-radius:8px;font-size:13px}
 .ref-check{display:flex;gap:4px;align-items:center;white-space:nowrap;font-size:12px;color:var(--color-secondary)}
 .ref-capture :global(.primary){display:inline-flex;align-items:center;gap:6px}
 .ref-capture :global(.icon){display:block;width:14px;height:14px;stroke-width:1.5}
 .ref-form{display:grid;grid-template-columns:1fr 1fr;gap:6px}
 .ref-form :global(.ref-span),.ref-form-actions{grid-column:1/-1}
 .ref-form-actions{display:flex;gap:8px;align-items:center}
 .ref-form-actions :global(.outline){display:inline-flex;align-items:center;gap:6px}
 .ref-bibtex{gap:8px}
 .ref-bibtex .ref-select{max-width:100%;height:32px;padding:0 8px;border:1px solid var(--color-rule);border-radius:8px;background:var(--color-paper);color:var(--color-ink);font-size:13px;line-height:30px}
 .ref-form :global(.ui-input),.ref-detail-form :global(.ui-input),.ref-side-create :global(input){height:32px;padding:0 10px;border-radius:8px;font-size:13px}
 .ref-bibtex :global(textarea),.ref-detail-form :global(textarea){padding:8px 10px;border-radius:8px;font-size:13px;line-height:1.5;resize:vertical}
 .ref-bibtex :global(.outline){display:inline-flex;align-items:center;gap:6px;align-self:flex-start}
 .ref-dup-bar{display:flex;gap:8px;align-items:center}
 .ref-list{list-style:none;padding:0;margin:0;display:flex;flex-direction:column;gap:8px}
 .ref-item{display:flex;gap:10px;align-items:flex-start;padding:12px;border:1px solid var(--color-rule);border-radius:10px;background:var(--color-panel)}
 .ref-item.selected{border-color:var(--color-focus)}
 .ref-item-icon{display:grid;place-items:center;flex-shrink:0;width:28px;height:36px;color:var(--color-secondary)}
 .ref-item-icon :global(.icon){width:24px;height:24px;stroke-width:1.25}
 .ref-info{min-width:0;flex:1;display:flex;flex-direction:column;gap:2px}
 .ref-info strong{font-size:14px;font-weight:500;line-height:1.5;overflow-wrap:anywhere}
 .ref-translated{font-style:normal;color:var(--color-secondary);font-size:13px;line-height:1.5;overflow-wrap:anywhere}
 .ref-info small{font-size:12px;line-height:18px;color:var(--color-muted);overflow-wrap:anywhere;font-variant-numeric:tabular-nums}
 .ref-file{display:flex;gap:4px;align-items:center}
 .ref-file :global(.icon){width:12px;height:12px;flex-shrink:0}
 .ref-summary summary{cursor:pointer;font-size:12px;color:var(--color-secondary);line-height:20px}
 .ref-summary p{margin:4px 0;font-size:13px;line-height:1.55;white-space:pre-wrap;overflow-wrap:anywhere}
 .ref-actions{display:flex;gap:2px;align-items:center;flex-shrink:0}
 .ref-actions :global(.icon-button){width:28px;height:28px;min-height:28px}
 .ref-actions :global(.ref-delete:hover){color:var(--color-danger,#c0392b)}
 .ref-empty{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:8px;padding:48px 20px;color:var(--color-muted);font-size:13px;margin:0;list-style:none}
 .ref-empty :global(.icon){width:28px;height:28px;opacity:.45}
 .ref-msg{margin:0;font-size:12px;line-height:18px;color:var(--color-secondary);overflow-wrap:anywhere}
 .ref-select{height:32px;padding:0 8px;border:1px solid var(--color-rule);border-radius:8px;background:var(--color-paper);color:var(--color-ink);font-size:13px}
 .ref-page-foot :global(.outline){display:inline-flex;align-items:center;gap:6px;height:32px;padding:0 10px}
 .ref-foot-divider{width:1px;height:20px;background:var(--color-rule)}
 .ref-toolbar-label{font-size:12px;color:var(--color-secondary)}
 .ref-page-foot :global(.outline .icon){display:block;width:14px;height:14px;stroke-width:1.5}
 .ref-cite-result{gap:6px}
 .ref-citation-list{list-style:decimal;padding-left:20px;margin:0;display:flex;flex-direction:column;gap:4px}
 .ref-citation-list li{font-size:13px;line-height:1.5;color:var(--color-ink);overflow-wrap:anywhere}
 .ref-citation-list li::marker{color:var(--color-muted);font-size:12px}
 .ref-detail{display:flex;flex-direction:column;gap:10px;padding:14px 18px 18px;border-left:1px solid var(--color-rule);background:var(--color-panel);overflow:auto;min-height:0}
 .ref-panel-head{display:flex;gap:8px;align-items:flex-start;justify-content:space-between}
 .ref-panel-head :global(.text-button){flex-shrink:0}
 .ref-panel-head strong{font-size:14px;font-weight:500;line-height:1.5;overflow-wrap:anywhere}
 .ref-detail-meta{font-size:12px;line-height:18px;color:var(--color-muted);overflow-wrap:anywhere;font-variant-numeric:tabular-nums}
 .ref-detail-section{display:flex;flex-direction:column;gap:6px;border-top:1px solid var(--color-rule);padding-top:10px}
 .ref-detail-section h3{margin:0;font-size:12px;font-weight:500;line-height:18px;color:var(--color-secondary)}
 .ref-detail-list{list-style:none;margin:0;padding:0;display:flex;flex-direction:column;gap:6px}
 .ref-detail-list li{display:flex;gap:6px;align-items:center;min-height:32px;padding:6px 8px;border:1px solid var(--color-rule);border-radius:8px;background:var(--color-paper)}
 .ref-detail-list :global(.icon-button){width:26px;height:26px;min-height:26px}
 .ref-detail-list :global(.icon-button .icon){width:14px;height:14px;stroke-width:1.5}
 .ref-detail-body{min-width:0;flex:1;display:flex;flex-direction:column;gap:1px}
 .ref-detail-body strong{font-size:13px;font-weight:500;line-height:1.45;overflow-wrap:anywhere}
 .ref-detail-body span{font-size:12px;line-height:18px;color:var(--color-secondary);overflow-wrap:anywhere}
 .ref-detail-body small{font-size:12px;line-height:18px;color:var(--color-muted);font-variant-numeric:tabular-nums}
 .ref-annotation-swatch{width:10px;height:10px;border-radius:50%;flex-shrink:0;background:var(--color-rule)}
 .ref-annotation-swatch[data-color="yellow"]{background:#e0b23c}
 .ref-annotation-swatch[data-color="green"]{background:#4f9d69}
 .ref-annotation-swatch[data-color="blue"]{background:#4b86c5}
 .ref-annotation-swatch[data-color="red"]{background:#c0564b}
 .ref-annotation-swatch[data-color="purple"]{background:#8a6bbf}
 .ref-detail-form{display:flex;flex-direction:column;gap:6px}
 .ref-detail-grid{display:grid;grid-template-columns:minmax(0,1fr) 110px;gap:6px}
 .ref-detail-grid :global(.ref-span){grid-column:1/-1}
 .ref-detail-form-actions{display:flex;justify-content:flex-end}
 .ref-detail-form-actions :global(.outline){display:inline-flex;align-items:center;gap:6px}
 .ref-page-foot{display:flex;gap:8px;align-items:center;flex-wrap:wrap;padding:10px 24px;border-top:1px solid var(--color-rule);background:var(--color-panel)}
 .ref-export-group{display:flex;gap:6px;align-items:center;flex-wrap:wrap}
 .ref-page-foot :global(.ref-foot-close){margin-left:auto}
 @media (max-width:960px){.ref-page-layout.has-detail{grid-template-columns:252px minmax(0,1fr)}.ref-detail{position:absolute;top:0;right:0;bottom:0;width:min(340px,100vw);z-index:5}}
 @media (max-width:760px){.ref-page-layout,.ref-page-layout.has-detail{grid-template-columns:1fr;grid-template-rows:auto minmax(0,1fr)}.ref-side{border-right:0;border-bottom:1px solid var(--color-rule);max-height:220px}.ref-detail{position:static;width:auto}}
</style>
