<script lang="ts">
 import Modal from './ui/Modal.svelte';
 import Input from './ui/Input.svelte';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {api} from '../lib/api';
 import {basename,displayPath} from '../lib/domain';
 import {createFolder} from '../lib/scheduled-tasks';
 export let parent:string;
 export let renamePath='';
 export let onClose:()=>void;
 export let onCreated:(path:string)=>void;
 const original=renamePath?basename(renamePath):'';
 let name=original,saving=false,error='';
 $:title=$t(renamePath?'重命名文件夹':'新建文件夹');
 $:disabled=saving||!name.trim()||name.trim()===original;
 async function save(){
  if(disabled)return;
  saving=true;error='';
  try{onCreated(renamePath
   ?await api<string>('rename_folder',{path:renamePath,name:name.trim()})
   :await createFolder(parent,name.trim()))}
  catch(e){error=$t(String(e))}
  finally{saving=false}
 }
</script>
<Modal label={title} class="new-document-dialog" onClose={()=>{if(!saving)onClose()}}>
 <form on:submit|preventDefault={save}>
  <div class="dialog-head"><h2>{title}</h2><button type="button" class="icon-button" aria-label={$t('关闭')} disabled={saving} on:click={onClose}>{@html icon('close')}</button></div>
  <div class="dialog-body">
   <p title={parent}>{@html icon('folder')}{displayPath(parent)}</p>
   <Input data-autofocus bind:value={name} aria-label={$t('文件夹名称')} placeholder={$t('文件夹名称')} required/>
   {#if error}<p role="alert" class="form-error">{error}</p>{/if}
  </div>
  <div class="dialog-footer"><button type="button" disabled={saving} on:click={onClose}>{$t('取消')}</button><button class="primary" {disabled}>{$t(renamePath?'保存':'创建')}</button></div>
 </form>
</Modal>
<style>
 p{display:flex;align-items:center;gap:8px;overflow-wrap:anywhere;color:var(--color-secondary);font-size:var(--text-ui);margin:0 0 12px}
 .dialog-body :global(input){width:100%}
</style>
