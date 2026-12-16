<script lang="ts">
 import Modal from './ui/Modal.svelte';
 import Input from './ui/Input.svelte';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {displayPath} from '../lib/domain';
 import {createFolder} from '../lib/scheduled-tasks';
 export let parent:string;
 export let onClose:()=>void;
 export let onCreated:(path:string)=>void;
 let name='',saving=false,error='';
 async function save(){
  if(!name.trim()||saving)return;
  saving=true;error='';
  try{onCreated(await createFolder(parent,name.trim()))}
  catch(e){error=$t(String(e))}
  finally{saving=false}
 }
</script>
<Modal label={$t('新建文件夹')} class="new-document-dialog" onClose={()=>{if(!saving)onClose()}}>
 <form on:submit|preventDefault={save}>
  <div class="dialog-head"><h2>{$t('新建文件夹')}</h2><button type="button" class="icon-button" aria-label={$t('关闭')} disabled={saving} on:click={onClose}>{@html icon('close')}</button></div>
  <div class="dialog-body">
   <p title={parent}>{@html icon('folder')}{displayPath(parent)}</p>
   <Input data-autofocus bind:value={name} aria-label={$t('文件夹名称')} placeholder={$t('文件夹名称')} required/>
   {#if error}<p role="alert" class="form-error">{error}</p>{/if}
  </div>
  <div class="dialog-footer"><button type="button" disabled={saving} on:click={onClose}>{$t('取消')}</button><button class="primary" disabled={saving||!name.trim()}>{$t('创建')}</button></div>
 </form>
</Modal>
<style>
 p{display:flex;align-items:center;gap:8px;overflow-wrap:anywhere;color:var(--color-secondary);font-size:var(--text-ui);margin:0 0 12px}
 .dialog-body :global(input){width:100%}
</style>
