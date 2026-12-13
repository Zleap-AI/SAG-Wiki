<script lang="ts">
 import {Button} from 'bits-ui';
 import {open} from '@tauri-apps/plugin-dialog';
 import {t} from '../lib/i18n';
 import {api} from '../lib/api';
 import {basename} from '../lib/domain';
 import Switch from './ui/Switch.svelte';
 import Input from './ui/Input.svelte';
 import Modal from './ui/Modal.svelte';

 export let disabled:boolean;
 export let gallery:boolean;
 export let discover:boolean;
 export let onBeforeImport:(()=>Promise<boolean>)|undefined;
 type Preview={digest:string;published:number;subscriptions:number;mcp:number;folders:{path:string;available:boolean;title?:string}[]};
 let mode:''|'import'|'export'='',path='',password='',confirm='',error='',status='',busy=false;
 let preview:Preview|null=null,protectedBackup=false;
 let paths:Record<string,string|null>={};
 $: pendingFolders=preview?.folders.some(f=>paths[f.path]==='');
 $: selectedSites=preview?.folders.filter(f=>f.title&&paths[f.path]).length??0;
 $: title=$t(mode==='export'?'导出配置':'导入配置');
 function close(){
  if(busy)return;
  mode='';protectedBackup=false;path='';password='';confirm='';error='';preview=null;paths={};
 }
 async function chooseFile(){
  status='';error='';
  try{
   const file=await open({multiple:false,filters:[{name:'SAG Wiki',extensions:['sagconfig']}]});
   if(file){path=file;mode='import';await submit()}
  }catch(e){error=String(e)}
 }
 async function chooseFolder(old:string){
  error='';
  try{
   const selected=await open({directory:true,multiple:false});
   if(selected)paths[old]=selected;
  }catch(e){error=String(e)}
 }
 async function submit(){
  if(busy||pendingFolders)return;
  error='';busy=true;
  try{
   if(mode==='export'){
    if(protectedBackup&&Array.from(password.trim()).length<8){error='备份密码至少需要 8 个字符';return}
    if(protectedBackup&&password!==confirm){error='两次输入的密码不一致';return}
    if(await api<boolean>('export_config',{password:protectedBackup?password:'',gallery,discover,discoverFirst:localStorage.getItem('sag.discover.start')==='1'})){
     busy=false;close();status='配置已导出';
    }
   }else if(!preview){
    const result=await api<Preview|{passwordRequired:true}>('import_config',{path,password});
    if('passwordRequired' in result){protectedBackup=true;return}
    preview=result;
    paths=Object.fromEntries(preview.folders.map(f=>[f.path,f.available?f.path:'']));
   }else{
    if(onBeforeImport&&!await onBeforeImport())return;
    const result=await api<{gallery:boolean;discover:boolean;discoverFirst:boolean}>('import_config',{path,password,selection:{digest:preview.digest,paths}});
    localStorage.setItem('sag.answer.figureDisplay',result.gallery?'gallery':'inline');
    localStorage.setItem('sag.discover.visible',result.discover?'1':'0');
    localStorage.setItem('sag.discover.start',result.discover&&result.discoverFirst?'1':'0');
    window.location.reload();
   }
  }catch(e){error=String(e)}finally{busy=false}
 }
</script>

<section class="settings-group">
 <div class="setting-row transfer">
  <div><strong>{$t('配置备份')}</strong><p>{$t('应用设置、模型密钥、MCP、网站和文件夹配置')}</p></div>
  <div class="actions">
   <Button.Root type="button" class="outline" {disabled} onclick={chooseFile}>{$t('导入配置')}</Button.Root>
   <Button.Root type="button" class="outline" {disabled} onclick={()=>{status='';error='';mode='export'}}>{$t('导出配置')}</Button.Root>
  </div>
 </div>
 {#if status}<p class="feedback" role="status">{$t(status)}</p>{/if}
 {#if error&&!mode}<p class="feedback form-error" role="alert">{$t(error)}</p>{/if}
</section>

{#if mode}
 <Modal label={title} onClose={close} class="config-transfer">
  <form on:submit|preventDefault={submit}>
   <div class="dialog-head"><h2>{title}</h2></div>
   <div class="dialog-body">
    {#if mode==='export'}
     <div class="protection"><strong>{$t('密码保护')}</strong><Switch label={$t('密码保护')} bind:checked={protectedBackup} disabled={busy} onCheckedChange={()=>{password='';confirm='';error=''}}/></div>
     {#if protectedBackup}
     <p>{$t('仅导出已保存的配置，包含网站管理密钥和订阅凭证。请妥善保管密码，遗忘后无法恢复。')}</p>
     <label>{$t('备份密码')}<Input data-autofocus type="password" autocomplete="new-password" bind:value={password} placeholder={$t('至少 8 个字符')} disabled={busy}/></label>
     <label>{$t('确认密码')}<Input type="password" autocomplete="new-password" bind:value={confirm} disabled={busy}/></label>
     {:else}
      <p class="plain-notice">{$t('未加密的备份包含模型密钥、网站管理密钥和订阅凭证。请勿分享此文件。')}</p>
     {/if}
    {:else if !preview}
     <p class="file">{basename(path)}</p>
     {#if protectedBackup}<label>{$t('备份密码')}<Input data-autofocus type="password" autocomplete="off" bind:value={password} disabled={busy}/></label>{/if}
    {:else}
     <p>{$t('将替换当前设置和 MCP 配置，保留已有网站及文件夹。仅导入自己信任的备份。')}</p>
     <strong>{$t('新增网站 {value1} · 订阅 {value2} · MCP {value3}',{value1:selectedSites,value2:preview.subscriptions,value3:preview.mcp})}</strong>
     {#if preview.folders.length}
      <div class="folders">
       {#each preview.folders as f}
        <div class="folder">
         <div><strong>{f.title||basename(f.path)}</strong><small>{paths[f.path]||f.path}</small>
          {#if paths[f.path]===''}<small class="warning">{$t('请选择新位置或跳过')}</small>
          {:else if paths[f.path]===null}<small class="warning">{$t('将跳过此文件夹及对应的网站')}</small>{/if}
         </div>
         <div class="actions">
          {#if paths[f.path]!==null}<Button.Root type="button" disabled={busy} onclick={()=>paths[f.path]=null}>{$t('跳过')}</Button.Root>{/if}
          <Button.Root type="button" class="outline" disabled={busy} onclick={()=>chooseFolder(f.path)}>{$t('选择文件夹')}</Button.Root>
         </div>
        </div>
       {/each}
      </div>
     {/if}
     {#if selectedSites}<p class="notice">{$t('请先复制原文件。导入后，在「发现设置」点击「立即同步」恢复自动发布。')}</p>{/if}
    {/if}
    {#if error}<p class="form-error" role="alert">{$t(error)}</p>{/if}
   </div>
   <div class="dialog-footer">
    <Button.Root type="button" class="outline" disabled={busy} onclick={close}>{$t('取消')}</Button.Root>
    {#if mode==='export'||preview||protectedBackup}
    <Button.Root type="submit" class="primary" disabled={busy||pendingFolders||protectedBackup&&(!password||mode==='export'&&!confirm)}>
     {busy?$t('处理中…'):preview?$t('确认导入并重新加载'):mode==='import'?$t('查看配置'):$t('导出配置')}
    </Button.Root>
    {/if}
   </div>
  </form>
 </Modal>
{/if}

<style>
 .protection{display:flex;align-items:center;justify-content:space-between;margin-bottom:12px}
 .dialog-body>p.plain-notice{color:var(--color-secondary);margin:0}
 .transfer,.actions,.folder{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
 .transfer,.folder{justify-content:space-between}
 .feedback{padding:0 16px 12px}
 :global(.dialog-panel.config-transfer){width:min(500px,94vw)}
 form{display:flex;flex-direction:column;max-height:85vh}
 .dialog-body{overflow:auto}
 label{display:grid;gap:5px;font-size:var(--text-ui)}
 label+label,.folders,.notice,.form-error{margin-top:12px}
 .folder{padding:10px 0;border-top:1px solid var(--color-window-border)}
 .folder>div:first-child{min-width:130px;flex:1}
 small,.file,.folder strong{display:block;overflow-wrap:anywhere}
 small,.notice,.file{color:var(--color-secondary)}
 .warning{font-weight:600;color:var(--color-ink)}
</style>
