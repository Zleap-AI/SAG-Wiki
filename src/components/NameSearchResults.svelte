<script lang="ts">
 import {Button} from 'bits-ui';
 import {dirname,displayPath} from '../lib/domain';
 import {icon} from '../lib/icons';
 import {t} from '../lib/i18n';
 import type {Entry} from '../lib/types';

 export let entries:Entry[];
 export let total:number;
 export let paging=false;
 export let list:HTMLUListElement|null=null;
 export let onOpen:(entry:Entry)=>void;
</script>

<div class="search-options-row">
 <div class="search-summary" aria-live="polite">
  <span>{$t("{value0} 个结果",{value0:total})}</span>
 </div>
</div>
{#if entries.length}
 <ul class="name-results" aria-label={$t("搜索结果")} bind:this={list} inert={paging}>
  {#each entries as entry (entry.path)}
   <li>
    <Button.Root class="name-result" title={displayPath(entry.path)} onclick={()=>onOpen(entry)}>
     <span class="result-icon" aria-hidden="true">{@html icon(entry.directory?'folder':'file')}</span>
     <span class="result-name">{entry.name}</span>
     <span class="result-parent">{displayPath(dirname(entry.path))}</span>
    </Button.Root>
   </li>
  {/each}
 </ul>
{:else}
 <div class="search-empty"><h2>{$t("未找到匹配的文件或文件夹")}</h2></div>
{/if}

<style>
 .name-results{flex:1;min-height:0;overflow:auto;list-style:none;margin:0;padding:0 28px 16px}
 .name-results li+li{border-top:1px solid var(--color-rule)}
 .name-results :global(.name-result){display:grid;grid-template-columns:20px minmax(0,1fr) minmax(0,1fr);gap:10px;align-items:center;width:100%;min-height:42px;padding:7px 10px;text-align:left;background:transparent;color:var(--color-ink)}
 .name-results :global(.name-result:hover){background:var(--color-hover)}
 .name-results :global(.name-result:focus-visible){outline:2px solid var(--color-focus);outline-offset:-2px}
 .result-icon,.result-parent{color:var(--color-muted)}
 .result-name,.result-parent{overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
 .result-parent{font-size:var(--text-caption)}
 @container search (max-width:680px){
  .name-results{padding-inline:18px}
  .name-results :global(.name-result){grid-template-columns:20px minmax(0,1fr);row-gap:2px}
  .result-parent{grid-column:2}
 }
</style>
