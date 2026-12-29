<script lang="ts">
 import {onMount,onDestroy,tick} from 'svelte';
 import {Button} from 'bits-ui';
 import {open} from '@tauri-apps/plugin-dialog';
 import Modal from './ui/Modal.svelte';
 import Input from './ui/Input.svelte';
 import ShareHelp from './ShareHelp.svelte';
 import SyncEncryption from './SyncEncryption.svelte';
 import ShareHistory from './ShareHistory.svelte';
 let historyOpen=false;
 import {api} from '../lib/api';
 import {isShareLink} from '../lib/external-links';
 import {t,language} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {copyText} from '../lib/web-connection';
 export let embedded=false;
 export let busy=false;
 export let path='';
 export let initialCode='';
 export let initialDirectory='';
 export let onClose:()=>void;
 export let onReceived:(path:string)=>void;
 let codeInput:HTMLInputElement|null=null;
 type Preview={id:string;name:string;markdown_count:number;image_count:number;removed_nul_count:number;size:number};
 let preview:Preview|null=null,error='',code=initialCode,shared='',expires='',directory='',received='',copied=false,preparing=true;
 $: encryptedLink=isShareLink(code);
 $: displaySize=preview ? (preview.size<1024 ? `${preview.size} B` : preview.size<1048576 ? `${(preview.size/1024).toFixed(1)} KB` : `${(preview.size/1048576).toFixed(2)} MB`) : '';
 const close=()=>{if(!busy)onClose()};
 onMount(async()=>{
  busy=true;
  try{directory=initialDirectory||(await api<{directory:string}>('get_share_settings')).directory;if(path)preview=await api<Preview>('prepare_share',{path})}
  catch(e){error=String(e)}finally{busy=false;preparing=false;await tick();if(!path)codeInput?.focus()}
 });
 onDestroy(()=>{if(preview)void api('close_share',{id:preview.id}).catch(console.error)});
 async function changeDirectory(){try{const value=await open({directory:true,multiple:false,title:$t('选择保存位置')});if(value)directory=value;error=''}catch(e){error=String(e)}}
 async function submit(){
  busy=true;error='';
  try{
   if(path&&preview){const result=await api<{link:string;expiresAt:string}>('upload_share',{id:preview.id});shared=result.link;expires=result.expiresAt;}
   else{const result=await api<{path:string}>('receive_share',{code:code.trim(),directory});received=result.path;onReceived(result.path);}
  }catch(e){error=String(e)}finally{busy=false}
 }
</script>
{#snippet content()}
 {#if !embedded}<div class="dialog-head"><h2>{$t(path?'分享':'接收分享')}</h2><Button.Root class="icon-button" aria-label={$t('关闭')} disabled={busy} onclick={close}>{@html icon('close')}</Button.Root></div>{/if}
 <div class="share-body">
  {#if received}<p class="share-complete">{$t('下载完成')}</p><p class="share-path">{received}</p>
  {:else if shared}
   <div class="share-result">
    <div class="share-result-heading"><strong>{preview?.name}</strong><ShareHelp onError={message=>error=message}/></div>
    <p class="share-instructions">{$t('完整链接包含解密密钥。请仅发给接收方，在 SAG Wiki 中粘贴链接下载。')}</p>
    <Button.Root class="outline" onclick={async()=>{try{await copyText(shared);copied=true;error=''}catch(e){error=String(e)}}}>{@html icon('copy')}{$t(copied?'已复制':'复制分享链接')}</Button.Root>
   </div>
  {:else if path}
   {#if preview}
    <div class="share-package">
     <span class="share-package-icon" aria-hidden="true">{@html icon(path.toLowerCase().endsWith('.md')?'file':'folder')}</span>
     <div class="share-package-details">
      <h3>{preview.name}</h3>
      <p class="share-metadata">{$t(preview.markdown_count===1?'1 篇文档':'{value0} 篇文档',{value0:preview.markdown_count})} · {$t(preview.image_count===1?'1 张图片':'{value0} 张图片',{value0:preview.image_count})}</p>
     </div>
     <span class="share-size">{displaySize}</span>
    </div>
    {#if preview.removed_nul_count>0}
     <p class="share-hint">{$t('分享副本已清理 {value0} 个空字符',{value0:preview.removed_nul_count})}</p>
    {/if}
   {:else if busy}<p role="status">{$t('正在准备分享…')}</p>{/if}
  {:else}
   <div class="share-label"><div class="share-label-heading"><label for="share-code-input">{$t('分享链接')}</label><ShareHelp onError={message=>error=message}/></div>
    {#if encryptedLink}
     <div class="share-private-link">
      <Input id="share-code-input" readonly value={code.trim().split('#')[0]+'#••••••'} />
      <Button.Root class="icon-button" aria-label={$t('清空')} disabled={busy} onclick={async()=>{code='';error='';await tick();codeInput?.focus()}}>{@html icon('close')}</Button.Root>
     </div>
    {:else}
     <Input id="share-code-input" bind:ref={codeInput} data-autofocus bind:value={code} placeholder={$t('粘贴完整链接')} spellcheck={false} autocomplete="off" autocapitalize="none" disabled={busy}/>
    {/if}
   </div>
   <div class="share-destination"><div class="share-location"><span class="share-label">{$t('保存位置')}</span><span class="share-path">{directory}</span></div><Button.Root class="text-button" disabled={busy} onclick={changeDirectory}>{$t('更改')}</Button.Root></div>
  {/if}
  {#if path&&preview}
   <div class="share-security">
    <SyncEncryption share/>
    <p class="share-hint share-expiry"><span aria-hidden="true">{@html icon('clock')}</span>{shared?$t('有效期至 {value0}',{value0:new Date(expires).toLocaleString($language,{month:'short',day:'numeric',hour:'2-digit',minute:'2-digit'})}):$t('分享有效期为 1 小时')}</p>
   </div>
  {:else if !path&&!received&&encryptedLink}
   <div class="share-security"><SyncEncryption share/></div>
  {:else if !path&&!received&&code.trim()}
   <p class="share-hint">{$t('请粘贴完整的分享链接')}</p>
  {/if}
  {#if error}<p class="share-error" role="alert">{$t(error)}</p>{/if}
 </div>
 <div class="dialog-footer">{#if path}<Button.Root type="button" class="share-history-button" disabled={busy} onclick={()=>historyOpen=true}>{$t('分享记录')}</Button.Root>{/if}<Button.Root class="outline" disabled={busy} onclick={close}>{$t(shared||received?'关闭':'取消')}</Button.Root>{#if !shared&&!received}<Button.Root class="primary" disabled={busy||(path?!preview:!encryptedLink||!directory)} onclick={submit}><span aria-hidden="true">{@html icon(path?'share':'download')}</span>{$t(preparing?'正在准备…':busy?(path?'正在上传…':'正在下载…'):(path?'分享':'下载'))}</Button.Root>{/if}</div>
{/snippet}
{#if embedded}<div class="share-embedded">{@render content()}</div>{:else}<Modal label={$t(path?'分享':'接收分享')} class="share-dialog" onClose={close}>{@render content()}</Modal>{/if}
{#if historyOpen}<ShareHistory onClose={()=>historyOpen=false}/>{/if}
<style>
 .dialog-footer :global(.share-history-button){margin-right:auto;color:var(--color-secondary)}
 .share-label-heading,.share-result-heading{display:flex;align-items:center;gap:4px}
 .share-result-heading{justify-content:center;overflow-wrap:anywhere;font-size:16px}
 .share-security{display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}
 .share-private-link{display:flex;align-items:center;gap:6px}
 .share-private-link :global(input){flex:1;min-width:0;text-overflow:ellipsis}
 .share-private-link :global(button){flex:none}
 .share-label-heading{min-height:24px}
 .share-embedded{width:100%}
 .share-embedded .share-body{padding:4px 24px 32px}
 .share-package{display:flex;align-items:center;gap:12px;padding:16px;min-width:0;border:1px solid var(--color-rule);border-radius:10px;background:var(--color-panel)}
 .share-package-icon{display:grid;place-items:center;flex-shrink:0;width:32px;height:40px;color:var(--color-secondary)}
 .share-package-icon :global(.icon){width:28px;height:28px;stroke-width:1.25}
 .share-package-details{min-width:0;flex:1;display:flex;flex-direction:column;gap:4px}
 .share-package h3{font-size:15px;font-weight:500;line-height:1.5;overflow-wrap:anywhere}
 .share-metadata{font-size:12px;line-height:18px;color:var(--color-muted);font-variant-numeric:tabular-nums}
 .share-size{flex-shrink:0;align-self:center;font-size:12px;line-height:20px;color:var(--color-secondary);font-variant-numeric:tabular-nums}
 .share-expiry{display:flex;align-items:center;gap:8px;line-height:20px}
 .share-expiry :global(.icon){display:block;width:14px;height:14px;stroke-width:1.5}
 .dialog-head{padding:20px 24px 4px}
 .dialog-footer :global(.primary){display:inline-flex;align-items:center;justify-content:center;gap:8px}
 .dialog-footer :global(.primary .icon){display:block;width:15px;height:15px;stroke-width:1.5}
 :global(.share-dialog){width:min(480px,calc(100vw - 32px))}.share-body{padding:20px 24px 24px;display:flex;flex-direction:column;gap:16px;min-width:0}.share-body h3,.share-body p{margin:0}.share-label{display:flex;flex-direction:column;gap:8px}.share-result{display:flex;flex-direction:column;align-items:center;gap:20px;padding:8px 0;text-align:center}.share-result :global(button){display:inline-flex;align-items:center;justify-content:center;gap:8px}.share-instructions{max-width:360px;font-size:13px;line-height:1.7;color:var(--color-secondary)}.share-hint{font-size:13px;color:var(--color-muted)}.share-path{overflow-wrap:anywhere;font-size:13px}.share-location{display:flex;flex-direction:column;gap:8px;min-width:0}.share-location>.share-label{font-size:13px}.share-destination{display:flex;align-items:center;gap:16px;justify-content:space-between}.share-error{color:var(--color-danger,#b42318);font-size:13px;white-space:pre-wrap}.share-complete{font-weight:600}
</style>
