<script lang="ts">
 import {open} from '@tauri-apps/plugin-dialog';
 import {displayPath} from '../lib/domain';
 import {Button} from 'bits-ui';
 import Input from './ui/Input.svelte';
 import Modal from './ui/Modal.svelte';
 import {icon} from '../lib/icons';
 import {t} from '../lib/i18n';
 import {syncRequest,refreshSpaces,syncError,type Space} from '../lib/folder-sync';
 export let sid='';
 export let onRecovered:((space:Space)=>void)|undefined=undefined;
 let file='';
 $:title=$t(sid?'导出恢复凭据':'恢复管理权限');
 async function select(){
  error='';
  try{
   const selected=await open({directory:false,multiple:false,filters:[{name:'SAG Wiki',extensions:['sagrecovery']}]});
   if(selected)file=selected;
  }catch(e){error=syncError(e)}
 }
 export let onClose:()=>void;
 let pass='',again='',error='',busy=false,done=false;
 $:ready=Array.from(pass.trim()).length>=10&&(sid?pass===again:!!file);
 async function save(){
  if(!ready||busy)return;
  busy=true;error='';
  try{
   if(!sid){
    const space=await syncRequest<Space>('recover',{path:file,pass});
    pass='';await refreshSpaces();onRecovered?.(space);return;
   }
   const path=await syncRequest<string|null>('export_recovery',{sid,pass});
   if(path){done=true;pass='';again='';await refreshSpaces()}
  }catch(e){error=syncError(e)}finally{busy=false}
 }
</script>
<Modal label={title} class="sync-credential" onClose={()=>{if(!busy)onClose()}}>
 <form on:submit|preventDefault={save}>
  <div class="dialog-head">
   <h2>{title}</h2>
   <Button.Root type="button" class="icon-button" aria-label={$t('关闭')} disabled={busy} onclick={onClose}>{@html icon('close')}</Button.Root>
  </div>
  <div class="dialog-body">
   {#if done}
    <strong role="status">{$t('已导出恢复凭据')}</strong>
    <small>{$t('请将文件和口令分开保管。')}</small>
   {:else if !sid}
    <p>{$t('接管后，原管理设备将失效，待使用的授权码将作废。已加入的其他设备可继续同步。')}</p>
    <Button.Root type="button" class="outline path" disabled={busy} onclick={select}>{@html icon('folder')}{file?displayPath(file):$t('选择恢复凭据')}</Button.Root>
    <label>{$t('保护口令')}<Input aria-label={$t('保护口令')} type="password" bind:value={pass} autocomplete="off"/></label>
   {:else}
    <p>{$t('凭据可接管此同步空间。请保存在同步目录外，口令遗失后无法找回。')}</p>
    <label>{$t('保护口令')}<Input type="password" bind:value={pass} aria-label={$t('保护口令')} data-autofocus autocomplete="new-password" placeholder={$t('至少 10 个字符')}/></label>
    <label>{$t('再次输入口令')}<Input type="password" bind:value={again} aria-label={$t('再次输入口令')} autocomplete="new-password"/></label>
    {#if again&&again!==pass}<small>{$t('两次输入的口令不一致')}</small>{/if}
   {/if}
   {#if error}<p class="form-error" role="alert">{$t(error)}</p>{/if}
  </div>
  <div class="dialog-footer">
   {#if done}
    <Button.Root type="button" class="primary" onclick={onClose}>{$t('完成')}</Button.Root>
   {:else}
    <Button.Root type="button" class="outline" disabled={busy} onclick={onClose}>{$t('取消')}</Button.Root>
    <Button.Root type="submit" class="primary" disabled={busy||!ready}>{$t(busy?'处理中…':sid?'导出':'确认接管')}</Button.Root>
   {/if}
  </div>
 </form>
</Modal>
<style>
 label{display:grid;gap:6px;margin:10px 0;font-size:13px}
 small{display:block;margin-top:8px;color:var(--color-secondary);font-size:13px}
 :global(.sync-credential button.path){display:inline-flex;align-items:center;gap:6px;max-width:100%;white-space:normal;overflow-wrap:anywhere}
 .form-error{color:var(--color-danger-text);overflow-wrap:anywhere}
</style>
