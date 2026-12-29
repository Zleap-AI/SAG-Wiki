<script lang="ts">
 import {Button} from 'bits-ui';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import Modal from './ui/Modal.svelte';

 export let title:string;
 export let name:string;
 export let code='';
 export let siteUrl='';
 export let rssUrl='';
 export let onClose:()=>void;
 export let onConfirm:()=>void;
</script>

<Modal label={title} class={rssUrl?'cancel-publication-dialog':'cancel-share-dialog'} {onClose}>
 <div class="dialog-head"><h2>{title}</h2></div>
 <div class="cancel-share-body">
  <div class="cancel-share-record" class:publication={!!rssUrl}>
   <strong>{#if rssUrl}<span aria-hidden="true">{@html icon('folder-up')}</span>{/if}{name}</strong>
   {#if code}<span>{$t(code.startsWith('SAG-')?'分享码':'分享 ID')}</span><code>{code}</code>{/if}
   {#if siteUrl}
    {@const split=siteUrl.lastIndexOf('/')+1}
    <span>{$t('网站链接')}</span><code class="publication-url">{siteUrl.slice(0,split)}<wbr>{siteUrl.slice(split)}</code>
   {/if}
   {#if rssUrl}
    {@const split=rssUrl.lastIndexOf('/')+1}
    <span>{$t('RSS 链接')}</span><code class="publication-url">{rssUrl.slice(0,split)}<wbr>{rssUrl.slice(split)}</code>
   {/if}
  </div>
  {#if rssUrl}
   <div class="publication-warning">
    <strong>{$t('取消发布后，所有链接将永久失效。')}</strong>
    <p>{$t('重新发布会生成新链接，原链接无法恢复。')}</p>
    <p>{$t('服务器上的文件将被删除，已下载的副本不受影响。')}</p>
   </div>
  {:else}
   <p>{$t(code.startsWith('SAG-')?'取消后分享码立即失效，服务器文件将被删除。已下载的副本不受影响。':'取消后分享链接立即失效，服务器文件将被删除。已下载的副本不受影响。')}</p>
  {/if}
 </div>
 <div class="dialog-footer">
  <Button.Root class="outline" data-autofocus onclick={onClose}>{$t('返回')}</Button.Root>
  <Button.Root class="primary" onclick={onConfirm}>{$t('确认取消')}</Button.Root>
 </div>
</Modal>

<style>
 :global(.cancel-share-dialog){width:min(440px,calc(100vw - 32px))}
 :global(.cancel-publication-dialog){width:min(500px,calc(100vw - 32px))}
 .cancel-share-body{display:grid;gap:16px;padding:4px 22px 22px}
 .cancel-share-record{display:grid;grid-template-columns:max-content minmax(0,1fr);align-items:baseline;gap:4px 8px;padding:12px;border-radius:8px;background:var(--color-panel)}
 .cancel-share-record strong{grid-column:1/-1;font-weight:600;overflow-wrap:anywhere}
 .cancel-share-record span,.cancel-share-body p{color:var(--color-secondary);font-size:var(--text-ui)}
 .cancel-share-record code{font:600 14px var(--font-mono);overflow-wrap:anywhere;user-select:all}
 .publication{padding:14px 16px;gap:8px 14px}
 .publication-warning{display:grid;gap:4px;font-size:var(--text-ui);line-height:1.6}
 .publication-warning strong{font-weight:600;color:var(--color-danger)}
 .publication strong{display:flex;align-items:center;gap:8px;padding-bottom:10px;margin-bottom:2px;border-bottom:1px solid var(--color-rule)}
 .publication strong span{display:flex;flex:none}
 .publication code{line-height:1.5;letter-spacing:.04em}
 .publication .publication-url{font:400 13px/1.5 var(--font-mono);letter-spacing:normal;white-space:normal}
 @media(max-width:480px){
  .publication{grid-template-columns:minmax(0,1fr);row-gap:3px}
  .publication>span{margin-top:6px}
 }
</style>
