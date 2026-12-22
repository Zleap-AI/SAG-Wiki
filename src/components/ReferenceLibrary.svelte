<script lang="ts">
 import Modal from './ui/Modal.svelte';
 import {api} from '../lib/api';
 import {language} from '../lib/i18n';
 type Reference={id:string;type?:string;title:string;authors:string[];year?:number|null;venue?:string;doi?:string;url?:string;summary?:string;title_translated?:string|null;summary_translated?:string|null;tags?:string[];file_path?:string|null};
 let {onClose}:{onClose:()=>void}=$props();
 let items=$state<Reference[]>([]);
 let message=$state('');
 let busy=$state(false);
 let captureInput=$state('');
 let autoTranslate=$state(true);
 let query=$state('');
 let sort=$state('updated');
 const shown=$derived.by(()=>{
  const q=query.trim().toLowerCase();
  const list=items.filter(i=>!q||[i.title,i.title_translated,i.authors?.join(' '),i.venue,i.doi,i.url].filter(Boolean).join(' ').toLowerCase().includes(q));
  const s=[...list];
  if(sort==='title')s.sort((a,b)=>(a.title||'').localeCompare(b.title||''));
  else if(sort==='year')s.sort((a,b)=>(b.year||0)-(a.year||0));
  return s;
 });
 let bibtex=$state('');
 let editingId=$state('');
 let title=$state('');let authors=$state('');let year=$state('');let venue=$state('');let doi=$state('');let url=$state('');
 const en=$derived($language==='en');
 async function load(){try{items=await api<Reference[]>('list_references')}catch(e){message=String(e)}}
 $effect(()=>{void load()});
 function resetForm(){editingId='';title=authors=year=venue=doi=url=''}
 function editItem(item:Reference){
  editingId=item.id;title=item.title||'';authors=(item.authors||[]).join(', ');year=item.year?String(item.year):'';venue=item.venue||'';doi=item.doi||'';url=item.url||'';
 }
 async function save(){
  if(!title.trim()){message=en?'Title required':"请填写标题";return}
  try{
   await api('save_reference',{reference:{id:editingId,title:title.trim(),authors:authors.split(',').map(s=>s.trim()).filter(Boolean),year:year?Number(year):null,venue:venue.trim(),doi:doi.trim(),url:url.trim()}});
   resetForm();message=en?'Saved':'已保存';await load();
  }catch(e){message=String(e)}
 }
 async function capture(){
  if(!captureInput.trim())return;
  busy=true;message=en?'Capturing…':'正在抓取…';
  try{const ref=await api<Reference>('capture_reference',{input:captureInput.trim(),translate:autoTranslate});message=(en?'Captured: ':'已抓取：')+(ref.title||ref.doi||ref.url);captureInput='';await load()}
  catch(e){message=String(e)}
  finally{busy=false}
 }
 async function translateItem(id:string){
  busy=true;message=en?'Translating…':'正在翻译…';
  try{await api('translate_reference',{id,lang:null});message=en?'Translated':'翻译完成';await load()}
  catch(e){message=String(e)}
  finally{busy=false}
 }
 async function remove(id:string){
  if(!confirm(en?'Delete this reference?':'确定删除这条文献？'))return;
  try{await api('delete_reference',{id});if(editingId===id)resetForm();await load()}catch(e){message=String(e)}
 }
 async function importBibtex(){
  if(!bibtex.trim())return;
  try{const saved=await api<Reference[]>('import_bibtex',{text:bibtex});message=en?`Imported ${saved.length}`:`已导入 ${saved.length} 条`;bibtex='';await load()}catch(e){message=String(e)}
 }
 async function openFile(path:string){try{await api('open_source_file',{path})}catch(e){message=String(e)}}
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
</script>
<Modal label={en?'References':'文献库'} onClose={onClose}>
 <div class="dialog-head"><h2>{en?'References':'文献库'}</h2></div>
 <div class="dialog-body ref-body">
  {#if message}<p class="ref-msg">{message}</p>{/if}
  <div class="ref-capture">
   <input placeholder={en?'DOI, arXiv ID or URL':'DOI、arXiv 编号或网页链接'} bind:value={captureInput} on:keydown={(e)=>{if(e.key==='Enter')void capture()}}/>
   <label><input type="checkbox" bind:checked={autoTranslate}/>{en?'Auto translate':'自动翻译'}</label>
   <button type="button" disabled={busy} onclick={()=>void capture()}>{en?'Capture':'抓取'}</button>
  </div>
  <div class="ref-form">
   <input class="ref-span" placeholder={en?'Title':'标题'} bind:value={title}/>
   <input placeholder={en?'Authors (comma separated)':'作者（逗号分隔）'} bind:value={authors}/>
   <input placeholder={en?'Year':'年份'} bind:value={year}/>
   <input placeholder={en?'Venue / Journal':'期刊/会议'} bind:value={venue}/>
   <input placeholder="DOI" bind:value={doi}/>
   <input placeholder="URL" bind:value={url}/>
   <div class="ref-form-actions">
    <button type="button" onclick={()=>void save()}>{editingId?(en?'Save':'保存'):(en?'Add':'添加')}</button>
    {#if editingId}<button type="button" onclick={resetForm}>{en?'Cancel':'取消'}</button>{/if}
   </div>
  </div>
  <div class="ref-toolbar">
   <input class="ref-search" placeholder={en?'Search title, author, DOI':'搜索标题、作者、DOI'} bind:value={query}/>
   <select bind:value={sort} aria-label={en?'Sort':'排序'}>
    <option value="updated">{en?'Recently updated':'最近更新'}</option>
    <option value="title">{en?'Title':'标题'}</option>
    <option value="year">{en?'Year':'年份'}</option>
   </select>
   <button type="button" disabled={!items.length} onclick={exportBibtex}>{en?'Export BibTeX':'导出 BibTeX'}</button>
  </div>
  <details>
   <summary>{en?'Import BibTeX':'导入 BibTeX'}</summary>
   <textarea rows="3" placeholder={en?'Paste BibTeX here':'粘贴 BibTeX 文本'} bind:value={bibtex}></textarea>
   <button type="button" onclick={()=>void importBibtex()}>{en?'Import':'导入'}</button>
  </details>
  <ul class="ref-list">
   {#each shown as item (item.id)}
    <li>
     <div class="ref-info">
      <strong>{item.title||'(no title)'}</strong>
      {#if item.title_translated}<em class="ref-translated">{item.title_translated}</em>{/if}
      <small>{[item.authors?.join(', '),item.year,item.venue,item.doi].filter(Boolean).join(' · ')}</small>
      {#if item.summary}<details class="ref-summary"><summary>{en?'Abstract':'摘要'}</summary><p>{item.summary}</p>{#if item.summary_translated}<p class="ref-translated">{item.summary_translated}</p>{/if}</details>{/if}
      {#if item.file_path}<small class="ref-file">PDF: {item.file_path}</small>{/if}
     </div>
     <div class="ref-actions">
      {#if item.file_path}<button type="button" onclick={()=>void openFile(item.file_path!)}>{en?'Open PDF':'打开 PDF'}</button>{/if}
      <button type="button" disabled={busy} onclick={()=>void translateItem(item.id)}>{en?'Translate':'翻译'}</button>
      <button type="button" onclick={()=>editItem(item)}>{en?'Edit':'编辑'}</button>
      <button type="button" onclick={()=>void remove(item.id)}>{en?'Delete':'删除'}</button>
     </div>
    </li>
   {:else}
    <li class="ref-empty">{en?'No references yet':'暂无文献'}</li>
   {/each}
  </ul>
 </div>
</Modal>
<style>
 .ref-body{min-width:min(640px,84vw);max-height:72vh;overflow:auto;display:flex;flex-direction:column;gap:6px}
 .ref-capture{display:flex;gap:6px;align-items:center;margin-bottom:4px}
 .ref-capture input:first-child{flex:1}
 .ref-capture label{display:flex;gap:4px;align-items:center;white-space:nowrap;font-size:12px}
 .ref-toolbar{display:flex;gap:6px;align-items:center}
 .ref-search{flex:1}
 .ref-form{display:grid;grid-template-columns:1fr 1fr;gap:6px}
 .ref-form input,.ref-form textarea,.ref-body textarea{width:100%;box-sizing:border-box}
 .ref-span,.ref-form-actions{grid-column:1/-1}
 .ref-form-actions{display:flex;gap:6px}
 details summary{cursor:pointer;font-size:12px;color:var(--color-secondary,#666)}
 .ref-list{list-style:none;padding:0;margin:8px 0 0;display:flex;flex-direction:column;gap:6px}
 .ref-list li{display:flex;justify-content:space-between;gap:10px;align-items:flex-start;border-top:1px solid var(--color-border,#ddd);padding-top:6px}
 .ref-info{min-width:0}
 .ref-info strong{overflow-wrap:anywhere}
 .ref-translated{display:block;color:var(--color-secondary,#666)}
 .ref-info small{display:block;color:var(--color-secondary,#666);overflow-wrap:anywhere}
 .ref-summary p{white-space:pre-wrap;overflow-wrap:anywhere;margin:4px 0;font-size:13px}
 .ref-actions{display:flex;gap:4px;flex-shrink:0;flex-wrap:wrap;justify-content:flex-end}
 .ref-empty{color:var(--color-secondary,#666);justify-content:center}
 .ref-msg{color:var(--color-secondary,#666);overflow-wrap:anywhere}
</style>
