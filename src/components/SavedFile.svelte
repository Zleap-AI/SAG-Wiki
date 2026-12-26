<script lang="ts">
 import {basename,dirname} from '../lib/domain';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import type {SavedFile} from '../lib/saved-files';
 export let file:SavedFile;
 let expanded=false;
 export let onOpen:(path:string)=>void;
 export let onFolder:(path:string)=>void;

 function lines(text:string){return text?text.split(/\r?\n/).length-Number(text.endsWith('\n')):0}
</script>

 <div class="saved-file">
  <div class="saved-row">
   <button type="button" title={file.path} on:click={()=>onOpen(file.path)}>{@html icon('file')}<span>{basename(file.path)}</span></button>
   {#if file.changes.length}
     <button class="toggle" aria-expanded={expanded} on:click={()=>expanded=!expanded} title={$t("查看修改")}>{$t("已修改")} <span class="plus">+{file.changes.reduce((n,c)=>n+lines(c.after),0)}</span> <span class="minus">−{file.changes.reduce((n,c)=>n+lines(c.before),0)}</span>{@html icon('down')}</button>
   {:else}
    <span>{file.created?$t("已创建"):$t("已修改")}</span>
   {/if}
   <button type="button" title={dirname(file.path)} aria-label={$t("打开所在文件夹")} on:click={()=>onFolder(file.path)}>{@html icon('folder')}</button>
  </div>
  {#if expanded}
     <div class="changes">
      {#each file.changes as change}
       {#if change.before}<pre class="minus"><del>{change.before}</del></pre>{/if}
       {#if change.after}<pre class="plus"><ins>{change.after}</ins></pre>{/if}
      {/each}
     </div>
  {/if}
 </div>

<style>
 .saved-file{max-width:100%;width:fit-content;margin:10px 0;font-size:13px;border:1px solid var(--color-rule);border-radius:10px}
 .saved-row{display:flex;align-items:center;column-gap:10px;padding:6px 9px;color:var(--color-secondary)}
 button{display:flex;align-items:center;gap:5px;color:inherit;cursor:pointer;background:none;border:0;padding:3px;border-radius:5px;font:inherit}
 button:first-child{min-width:0;flex:1 1 auto;color:var(--color-ink);font-weight:500}
 button span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 button:hover{background:var(--color-hover)}
 .saved-row :global(svg){width:15px;height:15px;flex:none}
 .toggle{white-space:nowrap}
 .toggle[aria-expanded=true] :global(svg){transform:rotate(180deg)}
 .changes{max-height:240px;overflow:auto;padding:3px 9px;border-top:1px solid var(--color-rule)}
 pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:4px 0;padding:4px 6px;background:color-mix(in srgb,currentColor 7%,transparent)}
 ins{text-decoration:none}
 .plus{color:light-dark(#137349,#6ddaa3)}
 .minus{color:var(--color-danger)}
</style>
