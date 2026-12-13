<script lang="ts">
 import {api} from '../lib/api';
 import {isBuiltinDocument,isHtml,isImage,isMarkdown,isPdf,isPowerPoint,mediaKind,readonlyHtml} from '../lib/domain';
 import {t} from '../lib/i18n';
 import {isLargeMarkdown} from '../lib/large-document-policy';
 import type {Document,Entry} from '../lib/types';
 import HighlightedDocument from './HighlightedDocument.svelte';
 import HtmlDocument from './HtmlDocument.svelte';

 import {web} from '../lib/web-connection';
 import PdfPreview from './PdfPreview.svelte';
 import MediaPreview from './MediaPreview.svelte';

 export let entry:Entry;
 export let unindexed=false;
 export let onConverted:(()=>void)|undefined=undefined;
 let openError='';
 async function openOriginal(){
  try{await api('open_source_file',{path:entry.path})}
  catch(error){openError=String(error)}
 }

 async function read(path:string,convert:boolean){
  if(isImage(path)){
   return {image:await api<string>('load_image',{path})};
  }
  const doc:Document=convert
   ? {path:path+'.md',source_path:path,name:entry.name,id:0,hash:'',body:await api<string>('preview_document',{path})}
   : await api<Document>('read_document',{path});
  if(isLargeMarkdown(doc)){
   const {default:Reader}=await import('./LargeDocumentReader.svelte');
   return {doc,Reader};
  }
  const html=isMarkdown(doc.path)?(await import('../lib/markdown')).renderMarkdown(doc.body):readonlyHtml(doc.path,doc.body);
  return {doc,html};
 }
 $:media=unindexed?mediaKind(entry.name):null;
 $:convert=unindexed&&isBuiltinDocument(entry.name);
 $:pdf=!web&&isPdf(entry.name);
 $:preview=media||pdf?null:read(entry.path,convert);
</script>

<div class="named-file-preview">
 {#if pdf}
  {#key entry.path}<PdfPreview path={entry.path} {openOriginal} {onConverted}/>{/key}
 {:else if media}
  <MediaPreview kind={media} path={entry.path} {openOriginal}/>
 {:else if preview}
 {#await preview}
  <p role="status">{$t(convert?'正在生成预览…':'正在读取文件…')}</p>
 {:then result}
  {#if result.image}
   <div class="named-image-preview"><img src={result.image} alt={entry.name}/></div>
  {:else if result.doc}
   {#key result.doc.path}
    {#if result.Reader}<svelte:component this={result.Reader} doc={result.doc} candidate={null} showNavigation={false}/>
    {:else if isHtml(result.doc.path)}<HtmlDocument body={result.doc.body} showNavigation={false}/>
    {:else}<HighlightedDocument html={result.html} path={result.doc.path} showNavigation={false}/>{/if}
   {/key}
  {/if}
 {:catch error}
  <p role="status">{$t(String(error))}</p>
  {#if convert&&!isPowerPoint(entry.name)}<button class="outline" on:click={openOriginal}>{$t('打开原文件')}</button>{/if}
 {/await}
 {/if}
 {#if openError}<p role="alert">{$t(openError)}</p>{/if}
</div>

<style>
 .named-file-preview{flex:1;min-height:0;min-width:0;display:flex;flex-direction:column;overflow:hidden}
 .named-file-preview:has(:global(.media-preview)){flex:auto}
 .named-file-preview>button{align-self:flex-start;margin:0 24px;padding:6px 12px}
 .named-file-preview>p{margin:0;padding:20px 24px;color:var(--color-secondary)}
 .named-file-preview :global(.search-preview-body){flex:1;min-height:0;overflow:auto;padding:20px 24px;overflow-wrap:anywhere}
 .named-image-preview{flex:1;min-height:0;display:grid;place-items:center;padding:16px}
 .named-image-preview img{max-width:100%;max-height:100%;width:auto;height:auto;object-fit:contain}
</style>
