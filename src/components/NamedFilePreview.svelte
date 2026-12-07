<script lang="ts">
 import {api} from '../lib/api';
 import {isHtml,isMarkdown,readonlyHtml} from '../lib/domain';
 import {t} from '../lib/i18n';
 import {isLargeMarkdown} from '../lib/large-document-policy';
 import type {Document,Entry} from '../lib/types';
 import HighlightedDocument from './HighlightedDocument.svelte';
 import HtmlDocument from './HtmlDocument.svelte';

 export let entry:Entry;

 async function read(path:string){
  if(/\.(png|jpe?g|gif|webp|svg|bmp|tiff?|hei[cf])$/i.test(path)){
   return {image:await api<string>('load_image',{path})};
  }
  const doc=await api<Document>('read_document',{path});
  if(isLargeMarkdown(doc)){
   const {default:Reader}=await import('./LargeDocumentReader.svelte');
   return {doc,Reader};
  }
  const html=isMarkdown(doc.path)?(await import('../lib/markdown')).renderMarkdown(doc.body):readonlyHtml(doc.path,doc.body);
  return {doc,html};
 }
 $:preview=read(entry.path);
</script>

<div class="named-file-preview">
 {#await preview}
  <p role="status">{$t('正在读取文件…')}</p>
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
 {/await}
</div>

<style>
 .named-file-preview{flex:1;min-height:0;min-width:0;display:flex;flex-direction:column;overflow:hidden}
 .named-file-preview>p{margin:0;padding:20px 24px;color:var(--color-secondary)}
 .named-file-preview :global(.search-preview-body){flex:1;min-height:0;overflow:auto;padding:20px 24px;overflow-wrap:anywhere}
 .named-image-preview{flex:1;min-height:0;display:grid;place-items:center;padding:16px}
 .named-image-preview img{max-width:100%;max-height:100%;width:auto;height:auto;object-fit:contain}
</style>
