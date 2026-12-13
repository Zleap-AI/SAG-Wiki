<script lang="ts">
 import {Button} from 'bits-ui';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';

 type Site={awaitingSync?:boolean;id:string;name:string;avatar:string;expired:boolean;hasSite?:boolean;visit:()=>Promise<void>;sync:()=>Promise<void>;open:()=>void|Promise<void>};
 export let title:string;
 export let empty:string;
 export let action:string;
 export let sites:Site[];
 export let onCopy:((id:string,kind:'site'|'rss')=>Promise<void>)|undefined=undefined;
 export let onDelete:(id:string)=>Promise<void>;

 let syncing='';
 let error='';
 async function run(task:Site['open'],syncId=''){
  error='';
  if(syncId)syncing=syncId;
  try{await task()}
  catch(e){error=$t(String(e))}
  finally{if(syncId)syncing=''}
 }
</script>

<h3 class="settings-section-title">{title}</h3>
<section class="settings-group" aria-label={title}>
 {#each sites as site (site.id)}
  <div class="setting-row site-row">
   <button type="button" class="site-label" disabled={site.expired}
    title={site.expired?site.name:site.name+' · '+$t(site.hasSite===false?'前往文件夹':'在默认浏览器中打开')}
    onclick={()=>run(site.visit)}>
    <span class="site-icon" aria-hidden="true">
     {#if site.avatar.startsWith('data:image/')}<img src={site.avatar} alt=""/>{:else}{site.avatar}{/if}
    </span>
    <strong>{site.name}</strong>
   </button>
   <div class="site-actions">
    {#if site.expired}
     <span class="setting-value">{$t('已失效')}</span>
     <Button.Root type="button" class="outline" disabled={!!syncing} onclick={()=>run(()=>onDelete(site.id))}>{$t('删除')}</Button.Root>
    {:else}
     {#if site.awaitingSync}<span class="setting-value">{$t('待手动同步')}</span>{/if}
     <Button.Root type="button" class="icon-button" title={$t('立即同步')} aria-label={$t('立即同步')} disabled={!!syncing} aria-busy={syncing===site.id} onclick={()=>run(site.sync,site.id)}>{@html icon('refresh')}</Button.Root>
     {#if onCopy}
      {#if site.hasSite}
       <Button.Root type="button" class="icon-button" title={$t('复制网站链接')} aria-label={$t('复制网站链接')} onclick={()=>onCopy?.(site.id,'site')}>{@html icon('link')}</Button.Root>
      {/if}
      <Button.Root type="button" class="icon-button" title={$t('复制 RSS 链接')} aria-label={$t('复制 RSS 链接')} onclick={()=>onCopy?.(site.id,'rss')}>{@html icon('rss')}</Button.Root>
     {/if}
     <Button.Root type="button" class="outline" disabled={!!syncing} onclick={()=>run(site.open)}>{action}</Button.Root>
    {/if}
   </div>
  </div>
 {:else}
  <div class="setting-row"><span class="setting-value">{empty}</span></div>
 {/each}
 {#if error}<p role="alert" class="form-error">{error}</p>{/if}
</section>

<style>
 .settings-group .site-row{gap:12px;padding-block:12px}
 .site-label,.site-actions{display:flex;align-items:center;gap:10px}
 .site-label{min-width:0;max-width:100%;padding:0;background:transparent;border:0;border-radius:8px}
 .site-label:enabled{cursor:pointer}
 .site-label:enabled:is(:hover,:focus-visible) strong{text-decoration:underline;text-underline-offset:3px}
 .site-label:disabled{cursor:default;opacity:1}
 .site-label strong{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 .site-icon{display:grid;place-items:center;width:32px;height:32px;flex:none;border-radius:8px;overflow:hidden;background:color-mix(in srgb,#598be5 11%,transparent);font-size:18px}
 .site-icon img{width:100%;height:100%;object-fit:cover}
 .site-actions{flex-shrink:0;gap:4px}
 .site-actions :global(.outline){margin-left:4px}
 @media(max-width:620px){
  .settings-group .site-row{flex-wrap:wrap;gap:6px}
  .site-actions{margin-left:auto}
 }
 .site-actions :global(button){min-height:30px;font-size:var(--text-caption)}
 .site-actions :global(.icon-button){color:var(--color-secondary)}
 .form-error{padding:10px 17px}
 @media(prefers-reduced-motion:no-preference){
  .site-actions :global([aria-busy=true] .icon){animation:spin 1s linear infinite}
 }
 @keyframes spin{to{transform:rotate(360deg)}}
</style>
