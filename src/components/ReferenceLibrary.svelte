<script lang="ts">
 import Input from './ui/Input.svelte';
 import Textarea from './ui/Textarea.svelte';
 import {Button} from 'bits-ui';
 import {api} from '../lib/api';
 import {icon} from '../lib/icons';
 import {t} from '../lib/i18n';
 import {buildCollectionTree,collectionPath,notePayload,notePreview,annotationColor,annotationColors,cslRequest,cslStyles,exportFilename,exportFormats,buildBatchAction,buildAdvancedQuery,renderNoteMarkdown,relatedLabel,syncSummary,tagColorStyle,annotationFromSelection,type CollectionItem,type CollectionNode} from '../lib/reference-features';
 type ItemNote={id:string;item_id:string;title:string;content:string;created_at:number};
 type Annotation={id:string;item_id:string;page:number;rect:string;text:string;comment:string;color:string;created_at:number};
 type Attachment={id:string;item_id:string;path:string;title:string;mime:string;size:number;hash:string;created_at:number};
 type Relation={item_id:string;related_id:string};
 type SavedSearch={id:string;name:string;query:string;sort:string;collection?:string|null;tag?:string|null;created_at:number};
 type TagInfo={tag:string;color:string;auto:boolean;count:number};
 type AutoTagRule={id:string;pattern:string;tag:string};
 type Feed={id:string;url:string;title:string;last_fetch:number};
 type GroupLib={id:string;name:string;share_code:string;read_only:boolean};
 type SyncConfig={url:string;username:string;password:string;enabled:boolean;last_sync:number};
 type ReaderPage={page:number;text:string};
 type CslStyleOpt={id:string;label:string};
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
 let viewMode=$state<'all'|'recent'|'dups'|'trash'>('all');
 let trashItems=$state<Reference[]>([]);
 let selectedIds=$state<string[]>([]);
 let compact=$state(false);
 let contextMenu=$state<{x:number;y:number;id:string}|null>(null);
 let advOpen=$state(false);
 let adv=$state({text:'',title:'',author:'',yearFrom:'',yearTo:'',kind:'',tag:'',collection:'',doi:'',hasAttachment:false});
 let advIds=$state<string[]|null>(null);
 let bulkCollection=$state('');
 let bulkTag=$state('');
 let savedSearches=$state<SavedSearch[]>([]);
 let tagInfos=$state<TagInfo[]>([]);
 let autoRules=$state<AutoTagRule[]>([]);
 let feeds=$state<Feed[]>([]);
 let groupLibs=$state<GroupLib[]>([]);
 let syncCfg=$state<SyncConfig>({url:'',username:'',password:'',enabled:false,last_sync:0});
 let panel=$state<'feed'|'group'|'sync'|'autotag'|'style'|null>(null);
 let newFeed=$state('');let newGroup=$state('');let newRulePattern=$state('');let newRuleTag=$state('');let newStyleName=$state('');let newStyleBase=$state('apa');
 let attachments=$state<Attachment[]>([]);let related=$state<Relation[]>([]);let newAttachment=$state('');let relatedTarget=$state('');
 let readerOpen=$state(false);let readerPages=$state<ReaderPage[]>([]);let readerIndex=$state(0);let readerItemId=$state('');
 let cslStyleOpts=$state<CslStyleOpt[]>(cslStyles.map(x=>({id:x.id,label:x.label})));
 let searchName=$state('');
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
  const pool=viewMode==='trash'?trashItems:items;
  const base=viewMode==='dups'?items.filter(i=>dupIds.has(i.id)):pool;
  const allowed=advIds?new Set(advIds):null;
  const list=base.filter(i=>(!allowed||allowed.has(i.id))&&(!filterCollection||(i.collections||[]).some(c=>c===filterCollection||c.startsWith(filterCollection+'/')))&&(!filterTag||(i.tags||[]).includes(filterTag))&&(!q||[i.title,i.title_translated,i.authors?.join(' '),i.venue,i.doi,i.url,...(i.collections||[]),...(i.tags||[])].filter(Boolean).join(' ').toLowerCase().includes(q)));
  const s=[...list];
  if(viewMode==='recent')s.sort((a,b)=>(b.created_at||0)-(a.created_at||0));
  else if(sort==='title')s.sort((a,b)=>(a.title||'').localeCompare(b.title||''));
  else if(sort==='year')s.sort((a,b)=>(b.year||0)-(a.year||0));
  return s;
 });
 async function load(){
  try{
   items=await api<Reference[]>('list_references');
   collections=await api<CollectionItem[]>('list_collections');
   savedSearches=await refAct<SavedSearch[]>({action:'saved_searches'});
   tagInfos=await refAct<TagInfo[]>({action:'tags_info'});
   autoRules=await refAct<AutoTagRule[]>({action:'auto_tag_rules'});
   feeds=await refAct<Feed[]>({action:'feeds'});
   groupLibs=await refAct<GroupLib[]>({action:'group_libraries'});
   syncCfg=await refAct<SyncConfig>({action:'sync_config'});
   cslStyleOpts=await refAct<CslStyleOpt[]>({action:'csl_styles'});
   if(viewMode==='trash')await loadTrash();
  }catch(e){message=String(e)}
 }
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
  try{notes=await api<ItemNote[]>('item_notes',{itemId:item.id});annotations=await api<Annotation[]>('list_annotations',{itemId:item.id});attachments=await api<Attachment[]>('attachments',{itemId:item.id});related=await api<Relation[]>('relations',{itemId:item.id})}catch(e){message=String(e)}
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
 async function refAct<T=unknown>(action:Record<string,unknown>):Promise<T>{return api<T>('reference_action',{action})}
 async function loadTrash(){try{trashItems=await refAct<Reference[]>({action:'trash'})}catch(e){message=String(e)}}
 async function switchView(mode:'all'|'recent'|'dups'|'trash'){viewMode=mode;if(mode==='trash')await loadTrash()}
 async function toggleSelect(id:string){selectedIds=selectedIds.includes(id)?selectedIds.filter(x=>x!==id):[...selectedIds,id]}
 function toggleSelectAll(){selectedIds=selectedIds.length===shown.length?[]:shown.map(i=>i.id)}
 async function batchAction(kind:'delete'|'restore'|'purge'){
  if(!selectedIds.length)return;
  try{await refAct(buildBatchAction(kind,selectedIds));selectedIds=[];await load();if(viewMode==='trash')await loadTrash()}catch(e){message=String(e)}
 }
 async function batchAddCollection(){
  const name=(bulkCollection||filterCollection).trim();
  if(!selectedIds.length||!name)return;
  try{await refAct({action:'batch_add_to_collection',ids:selectedIds,collection:name});selectedIds=[];await load()}catch(e){message=String(e)}
 }
 async function batchTagSelected(){
  const tag=(bulkTag||filterTag).trim();
  if(!selectedIds.length||!tag)return;
  try{await refAct({action:'batch_tag',ids:selectedIds,tags:[tag]});selectedIds=[];await load()}catch(e){message=String(e)}
 }
 async function restoreItem(id:string){try{await api('restore_reference',{id});await load();await loadTrash()}catch(e){message=String(e)}}
 async function purgeItem(id:string){if(!confirm($t('永久删除该文献？')))return;try{await api('purge_reference',{id});await load();await loadTrash()}catch(e){message=String(e)}}
 async function emptyTrash(){if(!confirm($t('清空回收站？')))return;try{await refAct({action:'empty_trash'});await loadTrash()}catch(e){message=String(e)}}
 async function undoDelete(){try{const restored=await refAct<Reference|null>({action:'undo_delete'});if(restored)message=$t('已恢复');await load();if(viewMode==='trash')await loadTrash()}catch(e){message=String(e)}}
 async function runAdvancedSearch(){
  try{const found=await refAct<Reference[]>({action:'search_references',query:buildAdvancedQuery(adv)});advIds=found.map(r=>r.id)}catch(e){message=String(e)}
 }
 function clearAdvanced(){advIds=null;adv={text:'',title:'',author:'',yearFrom:'',yearTo:'',kind:'',tag:'',collection:'',doi:'',hasAttachment:false}}
 async function saveCurrentSearch(){
  if(!searchName.trim())return;
  try{await refAct({action:'save_search',name:searchName.trim(),query:query,sort,collection:filterCollection||null,tag:filterTag||null});searchName='';await load()}catch(e){message=String(e)}
 }
 function applySavedSearch(se:SavedSearch){query=se.query;sort=se.sort||'updated';filterCollection=se.collection||'';filterTag=se.tag||'';viewMode='all'}
 async function removeSavedSearch(id:string){try{await refAct({action:'delete_saved_search',id});await load()}catch(e){message=String(e)}}
 async function setTagColor(tag:string){
  const color=prompt($t('标签颜色（#rrggbb）'),'#4b86c5');if(color===null)return;
  try{await refAct({action:'set_tag_color',tag,color});await load()}catch(e){message=String(e)}
 }
 async function addFeed(){if(!newFeed.trim())return;try{await refAct({action:'add_feed',url:newFeed.trim()});newFeed='';await load()}catch(e){message=String(e)}}
 async function fetchFeed(id:string){try{const saved=await refAct<Reference[]>({action:'fetch_feed',id});message=$t('已抓取 {value0} 条文献',{value0:saved.length});await load()}catch(e){message=String(e)}}
 async function removeFeed(id:string){try{await refAct({action:'delete_feed',id});await load()}catch(e){message=String(e)}}
 async function createGroup(){if(!newGroup.trim())return;try{await refAct({action:'create_group_library',name:newGroup.trim()});newGroup='';await load()}catch(e){message=String(e)}}
 async function exportGroup(id:string){try{const snap=await refAct<string>({action:'group_snapshot',id});await navigator.clipboard.writeText(snap);message=$t('群组快照已复制')}catch(e){message=String(e)}}
 async function importGroup(id:string){try{const snap=await navigator.clipboard.readText();const added=await refAct<number>({action:'group_import',id,snapshot:snap});message=$t('已导入 {value0} 条',{value0:added});await load()}catch(e){message=String(e)}}
 async function removeGroup(id:string){if(!confirm($t('删除该群组库？')))return;try{await refAct({action:'delete_group_library',id});await load()}catch(e){message=String(e)}}
 async function saveSync(){try{await refAct({action:'save_sync_config',config:syncCfg});message=$t('同步配置已保存');await load()}catch(e){message=String(e)}}
 async function syncNow(kind:'push'|'pull'){busy=true;try{if(kind==='push'){await refAct({action:'sync_push'})}else{const res=await refAct<{added:number}>({action:'sync_pull'});message=$t('已合并 {value0} 条',{value0:res.added})}await load()}catch(e){message=String(e)}finally{busy=false}}
 async function addRule(){if(!newRulePattern.trim()||!newRuleTag.trim())return;try{await refAct({action:'add_auto_tag_rule',pattern:newRulePattern.trim(),tag:newRuleTag.trim()});newRulePattern='';newRuleTag='';await load()}catch(e){message=String(e)}}
 async function removeRule(id:string){try{await refAct({action:'delete_auto_tag_rule',id});await load()}catch(e){message=String(e)}}
 async function runAutoTags(){try{const changed=await refAct<number>({action:'apply_auto_tags'});message=$t('已为 {value0} 条文献自动打标',{value0:changed});await load()}catch(e){message=String(e)}}
 async function addStyle(){if(!newStyleName.trim())return;try{await refAct({action:'import_csl_style',name:newStyleName.trim(),base:newStyleBase});newStyleName='';message=$t('已添加引用样式');await load()}catch(e){message=String(e)}}
 async function reloadAttachments(){if(!activeItem)return;try{attachments=await api<Attachment[]>('attachments',{itemId:activeItem.id})}catch(e){message=String(e)}}
 async function addAttachment(){if(!activeItem||!newAttachment.trim())return;try{await api('add_attachment',{attachment:{item_id:activeItem.id,path:newAttachment.trim()}});newAttachment='';await reloadAttachments();await load()}catch(e){message=String(e)}}
 async function removeAttachment(id:string){try{await api('delete_attachment',{id});await reloadAttachments();await load()}catch(e){message=String(e)}}
 async function dedupeAttachments(){if(!activeItem)return;try{const removed=await api<number>('dedupe_attachments',{itemId:activeItem.id});message=$t('已去重 {value0} 个附件',{value0:removed});await reloadAttachments()}catch(e){message=String(e)}}
 async function reloadRelations(){if(!activeItem)return;try{related=await api<Relation[]>('relations',{itemId:activeItem.id})}catch(e){message=String(e)}}
 async function addRelation(){if(!activeItem||!relatedTarget)return;try{await api('add_relation',{itemId:activeItem.id,relatedId:relatedTarget});relatedTarget='';await reloadRelations()}catch(e){message=String(e)}}
 async function removeRelation(relId:string){if(!activeItem)return;try{await api('remove_relation',{itemId:activeItem.id,relatedId:relId});await reloadRelations()}catch(e){message=String(e)}}
 async function openReader(){if(!activeItem)return;readerItemId=activeItem.id;readerIndex=0;try{readerPages=await api<ReaderPage[]>('reader_pages',{id:activeItem.id});readerOpen=true}catch(e){message=String(e)}}
 async function annotateSelection(){
  if(!activeItem||!readerPages.length)return;
  const page=readerPages[readerIndex];
  const selected=window.getSelection()?.toString().trim()||'';
  if(!selected){message=$t('请先在页面中选中文字');return}
  try{await api('add_annotation',{annotation:annotationFromSelection({item_id:activeItem.id,page:page.page,text:selected,color:annColor})});message=$t('已添加标注');await reloadAnnotations()}catch(e){message=String(e)}
 }
 async function insertCitationIntoNote(){
  if(!activeItem)return;
  try{const res=await api<{entries:string[]}>('render_csl',{ids:[activeItem.id],style:cslStyle});noteContent=(noteContent?noteContent+' ':'')+res.entries.join(' ')}catch(e){message=String(e)}
 }
 function openContext(e:MouseEvent,id:string){e.preventDefault();contextMenu={x:e.clientX,y:e.clientY,id}}
 function contextDetail(){const id=contextMenu?.id;contextMenu=null;const item=[...items,...trashItems].find(i=>i.id===id);if(item)void openItem(item)}
 function contextEdit(){const id=contextMenu?.id;contextMenu=null;const item=items.find(i=>i.id===id);if(item)editItem(item)}
 function contextDelete(){const id=contextMenu?.id;contextMenu=null;if(id)void (viewMode==='trash'?purgeItem(id):remove(id))}
 async function exportServerBibtex(){
  if(!items.length)return;
  try{const res=await api<{text:string}>('export_references',{format:'bibtex',ids:items.map(i=>i.id)});const blob=new Blob([res.text],{type:'application/x-bibtex'});const a=document.createElement('a');a.href=URL.createObjectURL(blob);a.download='references.bib';a.click();URL.revokeObjectURL(a.href)}catch(e){message=String(e)}
 }
</script>
<div class="ref-page" role="region" aria-label={$t('文献库')}>
 <header class="ref-page-head"><h2>{$t('文献库')}</h2><Button.Root type="button" class="icon-button" aria-label={$t('关闭')} onclick={onClose}>{@html icon('close')}</Button.Root></header>
 <div class="ref-page-layout" class:has-detail={!!activeItem} class:reading={readerOpen}>
  <aside class="ref-side" aria-label={$t('文献库导航')}>
   <nav class="ref-side-group">
    <p class="ref-side-heading">{$t('文献库')}</p>
    <button type="button" class="ref-side-item" aria-current={viewMode==='all'&&!filterCollection&&!filterTag?'page':undefined} class:active={viewMode==='all'&&!filterCollection&&!filterTag} onclick={()=>{void switchView('all');filterCollection='';filterTag='';advIds=null}}>{@html icon('book')}<span>{$t('全部文献')}</span><em>{items.length}</em></button>
    <button type="button" class="ref-side-item" aria-current={viewMode==='recent'?'page':undefined} class:active={viewMode==='recent'} onclick={()=>{void switchView('recent');filterCollection='';filterTag=''}}>{@html icon('clock')}<span>{$t('最近添加')}</span></button>
    <button type="button" class="ref-side-item" aria-current={viewMode==='dups'?'page':undefined} class:active={viewMode==='dups'} onclick={()=>{void switchView('dups');filterCollection='';filterTag=''}}>{@html icon('copy')}<span>{$t('重复条目')}</span>{#if dupGroups.length}<em>{dupGroups.length}</em>{/if}</button>
    <button type="button" class="ref-side-item" aria-current={viewMode==='trash'?'page':undefined} class:active={viewMode==='trash'} onclick={()=>{void switchView('trash');filterCollection='';filterTag=''}}>{@html icon('delete')}<span>{$t('回收站')}</span></button>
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
       <li class="ref-collection-row" style={'--depth:'+depth}>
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
    {#if tagInfos.length}
     <div class="ref-tag-cloud">{#each tagInfos as t (t.tag)}<button type="button" class="ref-tag-chip" class:active={filterTag===t.tag} aria-pressed={filterTag===t.tag} style={'--tag-color:'+tagColorStyle(t.color)} onclick={()=>filterTag=filterTag===t.tag?'':t.tag} ondblclick={()=>void setTagColor(t.tag)}>#{t.tag}<em>{t.count}</em></button>{/each}</div>
    {:else}
     <p class="ref-side-empty">{$t('暂无标签')}</p>
    {/if}
   </nav>
   <nav class="ref-side-group">
    <p class="ref-side-heading">{$t('已保存搜索')}</p>
    {#each savedSearches as se (se.id)}
     <div class="ref-side-row"><button type="button" class="ref-side-item" onclick={()=>applySavedSearch(se)}><span>{se.name}</span></button><button type="button" class="ref-row-action ref-editor-close" aria-label={$t('删除')} title={$t('删除')} onclick={()=>void removeSavedSearch(se.id)}>{@html icon('delete')}</button></div>
    {/each}
   </nav>
   <nav class="ref-side-group">
    <p class="ref-side-heading">{$t('工具')}</p>
    <button type="button" class="ref-side-item" class:active={panel==='feed'} onclick={()=>panel=panel==='feed'?null:'feed'}>{@html icon('rss')}<span>{$t('RSS 订阅')}</span></button>
    <button type="button" class="ref-side-item" class:active={panel==='group'} onclick={()=>panel=panel==='group'?null:'group'}>{@html icon('network')}<span>{$t('群组库')}</span></button>
    <button type="button" class="ref-side-item" class:active={panel==='sync'} onclick={()=>panel=panel==='sync'?null:'sync'}>{@html icon('history')}<span>{$t('WebDAV 同步')}</span></button>
    <button type="button" class="ref-side-item" class:active={panel==='autotag'} onclick={()=>panel=panel==='autotag'?null:'autotag'}>{@html icon('plug')}<span>{$t('自动标签')}</span></button>
    <button type="button" class="ref-side-item" class:active={panel==='style'} onclick={()=>panel=panel==='style'?null:'style'}>{@html icon('edit')}<span>{$t('引用样式')}</span></button>
   </nav>
  </aside>
  <main class="ref-main">
   <div class="ref-main-toolbar">
    <div class="ref-search-wrap">{@html icon('search')}<Input class="ref-search" bind:value={query} placeholder={$t('搜索标题、作者、DOI')} aria-label={$t('搜索标题、作者、DOI')}/></div>
    <select class="ref-select" bind:value={sort} aria-label={$t('排序')}>
     <option value="updated">{$t('最近更新')}</option>
     <option value="title">{$t('标题')}</option>
     <option value="year">{$t('年份')}</option>
    </select>
    <Button.Root type="button" class="outline small" onclick={()=>{formOpen=!formOpen;bibtexOpen=false}}>{@html icon('plus')}{$t('添加文献')}</Button.Root>
    <Button.Root type="button" class="outline small" onclick={()=>{bibtexOpen=!bibtexOpen;formOpen=false}}>{@html icon('download')}{$t('导入文献')}</Button.Root>
    <Button.Root type="button" class="outline small" aria-pressed={selectedIds.length>0} onclick={toggleSelectAll}>{@html icon('check')}{$t('选择')}</Button.Root>
    <Button.Root type="button" class={advOpen?'outline small active':'outline small'} onclick={()=>advOpen=!advOpen}>{@html icon('filter')}{$t('高级搜索')}</Button.Root>
    <Button.Root type="button" class="outline small" onclick={()=>compact=!compact}>{@html icon('grid')}{compact?$t('卡片视图'):$t('紧凑视图')}</Button.Root>
   </div>
   {#if advOpen}
    <div class="ref-panel ref-adv">
     <div class="ref-form">
      <Input class="ref-span" placeholder={$t('全部字段')} bind:value={adv.text}/>
      <Input placeholder={$t('标题')} bind:value={adv.title}/>
      <Input placeholder={$t('作者')} bind:value={adv.author}/>
      <Input placeholder={$t('年份从')} bind:value={adv.yearFrom}/>
      <Input placeholder={$t('年份到')} bind:value={adv.yearTo}/>
      <Input placeholder={$t('类型（article/book）')} bind:value={adv.kind}/>
      <Input placeholder="DOI" bind:value={adv.doi}/>
      <Input placeholder={$t('标签')} bind:value={adv.tag}/>
      <Input placeholder={$t('集合')} bind:value={adv.collection}/>
      <label class="ref-check"><input type="checkbox" bind:checked={adv.hasAttachment}/>{$t('仅有附件')}</label>
      <div class="ref-form-actions"><Button.Root type="button" class="outline small" onclick={()=>void runAdvancedSearch()}>{$t('搜索')}</Button.Root><Button.Root type="button" class="outline small" onclick={clearAdvanced}>{$t('清除筛选')}</Button.Root></div>
     </div>
     <div class="ref-side-row"><Input bind:value={searchName} placeholder={$t('保存为搜索名')}/><Button.Root type="button" class="outline small" onclick={()=>void saveCurrentSearch()}>{$t('保存搜索')}</Button.Root></div>
    </div>
   {/if}
   {#if panel==='feed'}
    <section class="ref-panel ref-tool">
     <div class="ref-panel-head"><h3 class="ref-panel-title">{$t('RSS 订阅')}</h3><button type="button" class="ref-row-action ref-editor-close" aria-label={$t('关闭')} onclick={()=>panel=null}>{@html icon('close')}</button></div>
     <div class="ref-side-row"><Input bind:value={newFeed} placeholder={$t('RSS/Atom 地址')}/><Button.Root type="button" class="outline small" onclick={()=>void addFeed()}>{$t('添加订阅')}</Button.Root></div>
     {#each feeds as f (f.id)}<div class="ref-side-row"><span class="ref-tool-text">{f.title||f.url}</span><Button.Root type="button" class="outline small" onclick={()=>void fetchFeed(f.id)}>{$t('抓取')}</Button.Root><Button.Root type="button" class="outline small ref-delete" onclick={()=>void removeFeed(f.id)}>{$t('删除')}</Button.Root></div>{/each}
    </section>
   {/if}
   {#if panel==='group'}
    <section class="ref-panel ref-tool">
     <div class="ref-panel-head"><h3 class="ref-panel-title">{$t('群组库')}</h3><button type="button" class="ref-row-action ref-editor-close" aria-label={$t('关闭')} onclick={()=>panel=null}>{@html icon('close')}</button></div>
     <div class="ref-side-row"><Input bind:value={newGroup} placeholder={$t('群组库名称')}/><Button.Root type="button" class="outline small" onclick={()=>void createGroup()}>{$t('创建群组库')}</Button.Root></div>
     {#each groupLibs as g (g.id)}<div class="ref-side-row"><span class="ref-tool-text">{g.name} · {g.share_code}</span><Button.Root type="button" class="outline small" onclick={()=>void exportGroup(g.id)}>{$t('复制快照')}</Button.Root><Button.Root type="button" class="outline small" onclick={()=>void importGroup(g.id)}>{$t('粘贴导入')}</Button.Root><Button.Root type="button" class="outline small ref-delete" onclick={()=>void removeGroup(g.id)}>{$t('删除')}</Button.Root></div>{/each}
    </section>
   {/if}
   {#if panel==='sync'}
    <section class="ref-panel ref-tool">
     <div class="ref-panel-head"><h3 class="ref-panel-title">{$t('WebDAV 同步')}</h3><button type="button" class="ref-row-action ref-editor-close" aria-label={$t('关闭')} onclick={()=>panel=null}>{@html icon('close')}</button></div>
     <div class="ref-form">
      <Input class="ref-span" bind:value={syncCfg.url} placeholder="WebDAV URL"/>
      <Input bind:value={syncCfg.username} placeholder={$t('用户名')}/>
      <Input type="password" bind:value={syncCfg.password} placeholder={$t('密码')}/>
      <label class="ref-check"><input type="checkbox" bind:checked={syncCfg.enabled}/>{$t('启用同步')}</label>
      <div class="ref-form-actions"><Button.Root type="button" class="outline small" onclick={()=>void saveSync()}>{$t('保存配置')}</Button.Root><Button.Root type="button" class="outline small" disabled={busy} onclick={()=>void syncNow('push')}>{$t('上传快照')}</Button.Root><Button.Root type="button" class="outline small" disabled={busy} onclick={()=>void syncNow('pull')}>{$t('下载合并')}</Button.Root></div>
     </div>
     <p class="ref-msg">{syncSummary(syncCfg)}</p>
    </section>
   {/if}
   {#if panel==='autotag'}
    <section class="ref-panel ref-tool">
     <div class="ref-panel-head"><h3 class="ref-panel-title">{$t('自动标签')}</h3><button type="button" class="ref-row-action ref-editor-close" aria-label={$t('关闭')} onclick={()=>panel=null}>{@html icon('close')}</button></div>
     <div class="ref-side-row"><Input bind:value={newRulePattern} placeholder={$t('匹配关键词')}/><Input bind:value={newRuleTag} placeholder={$t('标签')}/><Button.Root type="button" class="outline small" onclick={()=>void addRule()}>{$t('添加规则')}</Button.Root><Button.Root type="button" class="outline small" onclick={()=>void runAutoTags()}>{$t('应用规则')}</Button.Root></div>
     {#each autoRules as r (r.id)}<div class="ref-side-row"><span class="ref-tool-text">{r.pattern} → #{r.tag}</span><Button.Root type="button" class="outline small ref-delete" onclick={()=>void removeRule(r.id)}>{$t('删除')}</Button.Root></div>{/each}
    </section>
   {/if}
   {#if panel==='style'}
    <section class="ref-panel ref-tool">
     <div class="ref-panel-head"><h3 class="ref-panel-title">{$t('引用样式')}</h3><button type="button" class="ref-row-action ref-editor-close" aria-label={$t('关闭')} onclick={()=>panel=null}>{@html icon('close')}</button></div>
     <div class="ref-side-row"><Input bind:value={newStyleName} placeholder={$t('自定义样式名')}/><select class="ref-select" bind:value={newStyleBase} aria-label={$t('基础样式')}>{#each cslStyles as st (st.id)}<option value={st.id}>{st.label}</option>{/each}</select><Button.Root type="button" class="outline small" onclick={()=>void addStyle()}>{$t('添加样式')}</Button.Root></div>
    </section>
   {/if}
   {#if filterCollection||filterTag}
    <div class="ref-filter-bar">
     {#if filterCollection}<span class="ref-filter-chip">{@html icon('folder')}{filterCollection.split('/').join(' / ')}</span>{/if}
     {#if filterTag}<span class="ref-filter-chip">#{filterTag}</span>{/if}
     <button type="button" class="ref-side-add" aria-label={$t('清除筛选')} title={$t('清除筛选')} onclick={()=>{filterCollection='';filterTag=''}}>{@html icon('close')}</button>
    </div>
   {/if}
   {#if message}<p class="ref-msg" role="status">{message}</p>{/if}
   {#if selectedIds.length}
    <div class="ref-batch" role="toolbar" aria-label={$t('批量操作')}>
     <span class="ref-toolbar-label">{$t('已选 {value0} 条',{value0:selectedIds.length})}</span>
     {#if viewMode==='trash'}
      <Button.Root type="button" class="outline small" onclick={()=>void batchAction('restore')}>{$t('恢复')}</Button.Root>
      <Button.Root type="button" class="outline small ref-delete" onclick={()=>void batchAction('purge')}>{$t('永久删除')}</Button.Root>
     {:else}
      <Button.Root type="button" class="outline small" onclick={()=>void batchAction('delete')}>{$t('删除')}</Button.Root>
      <Input class="ref-batch-input" bind:value={bulkCollection} placeholder={$t('目标集合')}/>
      <Button.Root type="button" class="outline small" onclick={()=>void batchAddCollection()}>{$t('加入集合')}</Button.Root>
      <Input class="ref-batch-input" bind:value={bulkTag} placeholder={$t('标签')}/>
      <Button.Root type="button" class="outline small" onclick={()=>void batchTagSelected()}>{$t('添加标签')}</Button.Root>
     {/if}
     <Button.Root type="button" class="outline small" onclick={()=>selectedIds=[]}>{$t('取消选择')}</Button.Root>
    </div>
   {/if}
   {#if viewMode==='trash'}
    <div class="ref-side-row ref-msg">{#if trashItems.length}<Button.Root type="button" class="outline small" onclick={()=>void undoDelete()}>{$t('撤销删除')}</Button.Root><Button.Root type="button" class="outline small ref-delete" onclick={()=>void emptyTrash()}>{$t('清空回收站')}</Button.Root>{:else}<span>{$t('回收站为空')}</span>{/if}</div>
   {/if}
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
     <select class="ref-select" bind:value={importFormat} aria-label={$t('导入格式')}><option value="import_bibtex">BibTeX</option><option value="import_biblatex">BibLaTeX</option><option value="import_ris">RIS</option><option value="import_csl">CSL-JSON</option><option value="import_zotero">Zotero JSON</option><option value="import_endnote">EndNote XML</option></select>
     <Textarea rows={4} bind:value={bibtex} placeholder={$t('粘贴 BibTeX / RIS / CSL-JSON 文本')}/>
     <Button.Root type="button" class="outline small" onclick={()=>void importBibtex()}>{$t('导入')}</Button.Root>
    </section>
   {/if}
   {#if dupGroups.length&&viewMode!=='dups'}
    <div class="ref-msg ref-dup-bar" role="status"><span>{$t('发现重复文献')}：{dupGroups.length}</span><Button.Root type="button" class="outline small" disabled={busy} onclick={()=>void mergeDuplicates()}>{$t('合并重复')}</Button.Root></div>
   {/if}
   <ul class="ref-list" class:compact>
    {#each shown as item (item.id)}
     <li class="ref-item" class:selected={activeItem?.id===item.id} class:picked={selectedIds.includes(item.id)} oncontextmenu={(e)=>openContext(e,item.id)}>
      <input type="checkbox" class="ref-check-box" aria-label={$t('选择文献')} checked={selectedIds.includes(item.id)} onchange={()=>toggleSelect(item.id)}/>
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
       {#if viewMode==='trash'}
        <Button.Root type="button" class="text-button" onclick={()=>void restoreItem(item.id)}>{$t('恢复')}</Button.Root>
        <Button.Root type="button" class="text-button ref-delete" onclick={()=>void purgeItem(item.id)}>{$t('永久删除')}</Button.Root>
       {:else}
        <Button.Root type="button" class="text-button" onclick={()=>void openItem(item)}>{$t('详情')}</Button.Root>
        {#if item.file_path}<Button.Root type="button" class="text-button" onclick={()=>void openFile(item.file_path!)}>{$t('打开 PDF')}</Button.Root>{/if}
        <Button.Root type="button" class="icon-button" title={$t('翻译')} aria-label={$t('翻译')} disabled={busy} onclick={()=>void translateItem(item.id)}>{@html icon('globe')}</Button.Root>
        <Button.Root type="button" class="icon-button" title={$t('编辑')} aria-label={$t('编辑')} onclick={()=>editItem(item)}>{@html icon('edit')}</Button.Root>
        <Button.Root type="button" class="icon-button ref-delete" title={$t('删除')} aria-label={$t('删除')} onclick={()=>void remove(item.id)}>{@html icon('delete')}</Button.Root>
       {/if}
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
    <div class="ref-panel-head"><strong>{activeItem.title||$t('未命名文献')}</strong><span class="ref-detail-actions">{#if activeItem.file_path}<Button.Root type="button" class="text-button" onclick={()=>void openReader()}>{$t('阅读')}</Button.Root>{/if}<Button.Root type="button" class="text-button" onclick={()=>{activeItem=null;notes=[];annotations=[];attachments=[];related=[]}}>{$t('收起')}</Button.Root></span></div>
    {#if activeItem.authors?.length||activeItem.year||activeItem.venue||activeItem.volume||activeItem.issue||activeItem.pages||activeItem.publisher||activeItem.isbn||activeItem.language||activeItem.doi}
     <small class="ref-detail-meta">{[activeItem.authors?.join(', '),activeItem.year,activeItem.venue,activeItem.volume&&$t('卷')+' '+activeItem.volume,activeItem.issue&&$t('期')+' '+activeItem.issue,activeItem.pages&&$t('页码')+' '+activeItem.pages,activeItem.publisher,activeItem.isbn&&'ISBN '+activeItem.isbn,activeItem.language,activeItem.doi].filter(Boolean).join(' · ')}</small>
    {/if}
    <section class="ref-detail-section">
     <h3>{$t('条目笔记')}</h3>
     {#if notes.length}
      <ul class="ref-detail-list">{#each notes as n (n.id)}<li><div class="ref-detail-body"><strong title={notePreview(n.content,20)}>{n.title}</strong><span class="ref-note-preview">{@html renderNoteMarkdown(n.content)}</span></div><div class="ref-actions"><Button.Root type="button" class="icon-button ref-delete" title={$t('删除笔记')} aria-label={$t('删除笔记')} onclick={()=>void deleteNote(n.id)}>{@html icon('delete')}</Button.Root></div></li>{/each}</ul>
     {:else}<p class="ref-empty">{$t('暂无笔记')}</p>{/if}
     <div class="ref-detail-form">
      <Input bind:value={noteTitle} placeholder={$t('笔记标题')}/>
      <Textarea rows={2} bind:value={noteContent} placeholder={$t('笔记内容')}/>
      <div class="ref-detail-form-actions"><Button.Root type="button" class="outline small" onclick={()=>void insertCitationIntoNote()}>{$t('插入引用')}</Button.Root><Button.Root type="button" class="outline small" onclick={()=>void addNote()}>{$t('添加笔记')}</Button.Root></div>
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
    <section class="ref-detail-section">
     <h3>{$t('附件')}</h3>
     {#if attachments.length}
      <ul class="ref-detail-list">{#each attachments as a (a.id)}<li><div class="ref-detail-body"><strong>{a.title||a.path}</strong><small>{a.mime} · {a.size}</small></div><div class="ref-actions"><Button.Root type="button" class="icon-button ref-delete" title={$t('删除附件')} aria-label={$t('删除附件')} onclick={()=>void removeAttachment(a.id)}>{@html icon('delete')}</Button.Root></div></li>{/each}</ul>
     {/if}
     <div class="ref-detail-form">
      <Input bind:value={newAttachment} placeholder={$t('附件文件路径')}/>
      <div class="ref-detail-form-actions"><Button.Root type="button" class="outline small" onclick={()=>void dedupeAttachments()}>{$t('附件去重')}</Button.Root><Button.Root type="button" class="outline small" onclick={()=>void addAttachment()}>{$t('添加附件')}</Button.Root></div>
     </div>
    </section>
    <section class="ref-detail-section">
     <h3>{$t('相关条目')}</h3>
     {#if related.length}
      <ul class="ref-detail-list">{#each related as rel (rel.related_id)}<li><div class="ref-detail-body"><strong>{relatedLabel(rel.related_id,items)}</strong></div><div class="ref-actions"><Button.Root type="button" class="icon-button ref-delete" title={$t('移除关联')} aria-label={$t('移除关联')} onclick={()=>void removeRelation(rel.related_id)}>{@html icon('delete')}</Button.Root></div></li>{/each}</ul>
     {/if}
     <div class="ref-detail-form">
      <select class="ref-select" bind:value={relatedTarget} aria-label={$t('选择相关文献')}>
       <option value="">{$t('选择相关文献')}</option>
       {#each items.filter(i=>i.id!==activeItem?.id) as other (other.id)}<option value={other.id}>{other.title||other.id}</option>{/each}
      </select>
      <div class="ref-detail-form-actions"><Button.Root type="button" class="outline small" onclick={()=>void addRelation()}>{$t('添加关联')}</Button.Root></div>
     </div>
    </section>
   </aside>
  {/if}
  {#if readerOpen&&readerPages.length}
   <aside class="ref-reader" aria-label={$t('文献阅读器')}>
    <div class="ref-panel-head"><strong>{$t('第 {value0} / {value1} 页',{value0:readerIndex+1,value1:readerPages.length})}</strong><span class="ref-detail-actions"><Button.Root type="button" class="text-button" disabled={readerIndex<=0} onclick={()=>readerIndex--}>{$t('上一页')}</Button.Root><Button.Root type="button" class="text-button" disabled={readerIndex>=readerPages.length-1} onclick={()=>readerIndex++}>{$t('下一页')}</Button.Root><Button.Root type="button" class="text-button" onclick={()=>void annotateSelection()}>{$t('标注选中')}</Button.Root><Button.Root type="button" class="text-button" onclick={()=>readerOpen=false}>{$t('关闭')}</Button.Root></span></div>
    <div class="ref-reader-body" data-item={readerItemId} role="article" aria-label={$t('正文')}>{readerPages[readerIndex].text}</div>
   </aside>
  {/if}
 </div>
 <footer class="ref-page-foot">
  <div class="ref-export-group">
   <span class="ref-toolbar-label">{$t('引用样式')}</span>
   <select class="ref-select" bind:value={cslStyle} aria-label={$t('引用样式')}>{#each cslStyleOpts as s (s.id)}<option value={s.id}>{s.label}</option>{/each}</select>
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
   <Button.Root type="button" class="outline small" disabled={!items.length} onclick={()=>void exportServerBibtex()}>{@html icon('download')}{$t('导出 BibTeX')}</Button.Root>
   <Button.Root type="button" class="outline small" disabled={!items.length} onclick={exportCsljson}>{@html icon('download')}CSL-JSON</Button.Root>
  </div>
  <Button.Root type="button" class="outline small ref-foot-close" onclick={onClose}>{$t('关闭')}</Button.Root>
 </footer>
 {#if contextMenu}
  <ul class="ref-context-menu" style={'left:'+contextMenu.x+'px;top:'+contextMenu.y+'px'} role="menu">
   <li><button type="button" role="menuitem" onclick={contextDetail}>{$t('详情')}</button></li>
   <li><button type="button" role="menuitem" onclick={contextEdit}>{$t('编辑')}</button></li>
   <li><button type="button" role="menuitem" onclick={contextDelete}>{viewMode==='trash'?$t('永久删除'):$t('删除')}</button></li>
  </ul>
 {/if}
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
 .ref-side-row{display:flex;gap:6px;align-items:center;flex-wrap:wrap}
 .ref-side-row :global(input){flex:1;min-width:120px}
 .ref-tool-text{flex:1;min-width:0;font-size:12px;color:var(--color-secondary);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 .ref-tag-chip{border-left:3px solid var(--tag-color,var(--color-rule))}
 .ref-adv,.ref-tool{gap:10px}
 .ref-batch{display:flex;gap:8px;align-items:center;flex-wrap:wrap;padding:8px 12px;border:1px solid var(--color-rule);border-radius:10px;background:var(--color-panel)}
 .ref-batch :global(.outline){display:inline-flex;align-items:center;gap:6px;height:30px;padding:0 10px}
 .ref-batch :global(.ref-batch-input){width:130px;height:30px;padding:0 8px;font-size:12px}
 .ref-item.picked{background:var(--color-selected)}
 .ref-check-box{width:15px;height:15px;margin:11px 0 0;flex-shrink:0;accent-color:var(--color-accent)}
 .ref-list.compact{gap:4px}
 .ref-list.compact .ref-item{padding:6px 10px;border-radius:8px}
 .ref-list.compact .ref-item-icon{height:24px}
 .ref-list.compact .ref-summary,.ref-list.compact .ref-file{display:none}
 .ref-detail-actions{display:flex;gap:4px;align-items:center;flex-shrink:0}
 .ref-note-preview{display:block}
 .ref-note-preview :global(p){margin:0;font-size:12px;line-height:18px;color:var(--color-secondary);overflow-wrap:anywhere}
 .ref-note-preview :global(ul){margin:2px 0;padding-left:16px;font-size:12px;line-height:18px;color:var(--color-secondary)}
 .ref-note-preview :global(h2),.ref-note-preview :global(h3),.ref-note-preview :global(h4){margin:2px 0;font-size:13px;font-weight:500;color:var(--color-ink)}
 .ref-reader{display:flex;flex-direction:column;gap:10px;padding:14px 18px;border-left:1px solid var(--color-rule);background:var(--color-panel);overflow:auto;min-height:0}
 .ref-reader-body{white-space:pre-wrap;font-size:13px;line-height:1.7;color:var(--color-ink);overflow-wrap:anywhere;user-select:text}
 .ref-context-menu{position:fixed;z-index:90;margin:0;padding:4px;list-style:none;min-width:140px;border:1px solid var(--color-rule);border-radius:8px;background:var(--color-panel);box-shadow:0 8px 24px var(--color-shadow,rgba(0,0,0,.16))}
 .ref-context-menu button{width:100%;padding:6px 10px;border:0;border-radius:6px;background:transparent;color:var(--color-ink);font-size:13px;text-align:left}
 .ref-context-menu button:hover{background:var(--color-hover)}
 .ref-page-layout.has-detail.reading{grid-template-columns:252px minmax(0,1fr) 320px 360px}
 .ref-main-toolbar :global(.outline.active){background:var(--color-selected)}
 @media (max-width:1180px){.ref-page-layout.has-detail.reading{grid-template-columns:252px minmax(0,1fr) 320px}.ref-reader{position:absolute;top:0;right:0;bottom:0;width:min(400px,100vw);z-index:6;border-left:1px solid var(--color-rule)}}
</style>
