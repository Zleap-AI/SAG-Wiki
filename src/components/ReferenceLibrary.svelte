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
 let bibtex=$state('');
 let title=$state('');let authors=$state('');let year=$state('');let venue=$state('');let doi=$state('');let url=$state('');
 const en=$derived($language==='en');
 async function load(){try{items=await api<Reference[]>('list_references')}catch(e){message=String(e)}}
 $effect(()=>{void load()});
 async function save(){
  if(!title.trim()){message=en?'Title required':"请填写标题";return}
  try{
   await api('save_reference',{reference:{title:title.trim(),authors:authors.split(',').map(s=>s.trim()).filter(Boolean),year:year?Number(year):null,venue:venue.trim(),doi:doi.trim(),url:url.trim()}});
   title=authors=year=venue=doi=url='';message=en?'Saved':'已保存';await load();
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
  try{await api('delete_reference',{id});await load()}catch(e){message=String(e)}
 }
 async function importBibtex(){
  if(!bibtex.trim())return;
  try{const saved=await api<Reference[]>('import_bibtex',{text:bibtex});message=en?`Imported ${saved.length}`:`已导入 ${saved.length} 条`;bibtex='';await load()}catch(e){message=String(e)}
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
  <input class="ref-wide" placeholder={en?'Title':'标题'} bind:value={title}/>
  <div class="ref-form">
   <input placeholder={en?'Authors (comma separated)':'作者（逗号分隔）'} bind:value={authors}/>
   <input placeholder={en?'Year':'年份'} bind:value={year}/>
   <input placeholder={en?'Venue / Journal':'期刊/会议'} bind:value={venue}/>
   <input placeholder="DOI" bind:value={doi}/>
   <input placeholder="URL" bind:value={url}/>
   <button type="button" onclick={save}>{en?'Add':'添加'}</button>
  </div>
  <textarea rows="3" placeholder={en?'Paste BibTeX here':'粘贴 BibTeX 文本'} bind:value={bibtex}></textarea>
  <button type="button" onclick={importBibtex}>{en?'Import BibTeX':'导入 BibTeX'}</button>
  <ul class="ref-list">
   {#each items as item (item.id)}
    <li>
     <div class="ref-info">
      <strong>{item.title||'(no title)'}</strong>
      {#if item.title_translated}<em class="ref-translated">{item.title_translated}</em>{/if}
      <small>{[item.authors?.join(', '),item.year,item.venue,item.doi].filter(Boolean).join(' · ')}</small>
      {#if item.file_path}<small class="ref-file">PDF: {item.file_path}</small>{/if}
     </div>
     <div class="ref-actions">
      <button type="button" disabled={busy} onclick={()=>void translateItem(item.id)}>{en?'Translate':'翻译'}</button>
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
 .ref-body{min-width:min(620px,82vw);max-height:72vh;overflow:auto;display:flex;flex-direction:column;gap:6px}
 .ref-capture{display:flex;gap:6px;align-items:center;margin-bottom:4px}
 .ref-capture input:first-child{flex:1}
 .ref-capture label{display:flex;gap:4px;align-items:center;white-space:nowrap;font-size:12px}
 .ref-form{display:grid;grid-template-columns:1fr 1fr;gap:6px}
 .ref-form input,.ref-wide,.ref-body textarea{width:100%;box-sizing:border-box}
 .ref-list{list-style:none;padding:0;margin:8px 0 0;display:flex;flex-direction:column;gap:6px}
 .ref-list li{display:flex;justify-content:space-between;gap:10px;align-items:flex-start;border-top:1px solid var(--color-border,#ddd);padding-top:6px}
 .ref-info{min-width:0}
 .ref-info strong{overflow-wrap:anywhere}
 .ref-translated{display:block;color:var(--color-secondary,#666)}
 .ref-info small{display:block;color:var(--color-secondary,#666);overflow-wrap:anywhere}
 .ref-actions{display:flex;gap:4px;flex-shrink:0}
 .ref-empty{color:var(--color-secondary,#666);justify-content:center}
 .ref-msg{color:var(--color-secondary,#666);overflow-wrap:anywhere}
</style>
