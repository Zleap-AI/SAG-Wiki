<script lang="ts">
 import Modal from './ui/Modal.svelte';
 import {api} from '../lib/api';
 import {language} from '../lib/i18n';
 type Reference={id:string;type?:string;title:string;authors:string[];year?:number|null;venue?:string;doi?:string;url?:string;summary?:string;tags?:string[];file_path?:string|null};
 let {onClose}:{onClose:()=>void}=$props();
 let items=$state<Reference[]>([]);
 let message=$state('');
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
  <div class="ref-form">
   <input placeholder={en?'Title':'标题'} bind:value={title}/>
   <input placeholder={en?'Authors (comma separated)':'作者（逗号分隔）'} bind:value={authors}/>
   <input placeholder={en?'Year':'年份'} bind:value={year}/>
   <input placeholder={en?'Venue / Journal':'期刊/会议'} bind:value={venue}/>
   <input placeholder="DOI" bind:value={doi}/>
   <input placeholder="URL" bind:value={url}/>
   <button type="button" onclick={save}>{en?'Add':'添加'}</button>
  </div>
  <textarea rows="4" placeholder={en?'Paste BibTeX here':'粘贴 BibTeX 文本'} bind:value={bibtex}></textarea>
  <button type="button" onclick={importBibtex}>{en?'Import BibTeX':'导入 BibTeX'}</button>
  <ul class="ref-list">
   {#each items as item (item.id)}
    <li>
     <div><strong>{item.title||'(no title)'}</strong>
      <small>{[item.authors?.join(', '),item.year,item.venue,item.doi].filter(Boolean).join(' · ')}</small>
     </div>
     <button type="button" onclick={()=>remove(item.id)}>{en?'Delete':'删除'}</button>
    </li>
   {:else}
    <li class="ref-empty">{en?'No references yet':'暂无文献'}</li>
   {/each}
  </ul>
 </div>
</Modal>
<style>
 .ref-body{min-width:min(560px,80vw);max-height:70vh;overflow:auto}
 .ref-form{display:grid;grid-template-columns:1fr 1fr;gap:6px;margin-bottom:8px}
 .ref-form input,.ref-body textarea{width:100%;box-sizing:border-box}
 .ref-body textarea{margin-bottom:6px}
 .ref-list{list-style:none;padding:0;margin:10px 0 0;display:flex;flex-direction:column;gap:6px}
 .ref-list li{display:flex;justify-content:space-between;gap:10px;align-items:center;border-top:1px solid var(--color-border,#ddd);padding-top:6px}
 .ref-list small{display:block;color:var(--color-secondary,#666)}
 .ref-empty{color:var(--color-secondary,#666);justify-content:center}
 .ref-msg{color:var(--color-secondary,#666)}
</style>
