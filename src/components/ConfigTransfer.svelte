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
 export let discoverFirst:boolean;
 export let onBeforeImport:(()=>Promise<boolean>)|undefined;
 type Preview={digest:string;published:number;subscriptions:number;mcp:number;folders:{path:string;available:boolean;title?:string}[]};
 type Library={digest:string;folders:Preview['folders'];documents:number;conversations:number;tasks:number;bytes:number;originals:boolean;cache:boolean;keys:boolean};
 export let busy=false;
 let library=false,originals=true,cache=false,keys=false,destination='';
 let summary:Library|null=null;
 let mode:''|'import'|'export'='',path='',password='',confirm='',error='',status='';
 let preview:Preview|null=null,protectedBackup=false;
 let paths:Record<string,string|null>={};
 $: pendingFolders=(summary||preview)?.folders.some(f=>!summary?.originals&&paths[f.path]==='');
 $: selectedSites=preview?.folders.filter(f=>f.title&&paths[f.path]).length??0;
 $: title=$t(mode==='export'?'导出备份':'导入备份');
 function close(){
  if(busy)return;
  mode='';summary=null;library=false;originals=true;cache=false;keys=false;destination='';protectedBackup=false;path='';password='';confirm='';error='';preview=null;paths={};
 }
 async function chooseFile(){
  status='';error='';
  try{
   const file=await open({multiple:false,filters:[{name:'SAG Wiki',extensions:['sagconfig','sagbackup']}]});
   if(typeof file==='string'){path=file;library=file.toLowerCase().endsWith('.sagbackup');mode='import';await submit()}
  }catch(e){error=String(e)}
 }
 async function chooseFolder(old:string){
  error='';
  try{
   const selected=await open({directory:true,multiple:false});
   if(typeof selected==='string'){if(old)paths[old]=selected;else destination=selected;}
  }catch(e){error=String(e)}
 }
 async function submit(){
  if(busy||pendingFolders)return;
  error='';busy=true;
  let restarting=false;
  try{
   if(mode==='export'){
    if(protectedBackup&&Array.from(password.trim()).length<8){error='备份密码至少需要 8 个字符';return}
    if(protectedBackup&&password!==confirm){error='两次输入的密码不一致';return}
    const secret=protectedBackup?password:'';
    const saved=library
     ?await api('library_backup',{request:{action:'export',password:secret,originals,cache,keys}})
     :await api<boolean>('export_config',{password:secret,gallery,discover,discoverFirst});
    if(saved){
     busy=false;close();status='备份已导出';
    }
   }else if(library){
    if(!summary){
     const info=await api<Library|{passwordRequired:true}>('library_backup',{request:{action:'preview',path,password}});
     if('passwordRequired' in info){protectedBackup=true;return}
     summary=info;
     paths=Object.fromEntries(info.folders.map(f=>[f.path,f.available?f.path:'']));
    }else{
     if(!destination||onBeforeImport&&!await onBeforeImport())return;
     await api('library_backup',{request:{action:'restore',path,password,selection:{digest:summary.digest,destination,paths,keys}}});
     restarting=true;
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
  }catch(e){error=String(e)}finally{if(!restarting)busy=false}
 }
</script>

<section class="settings-group">
 <div class="setting-row transfer">
  <div><strong>{$t('备份与恢复')}</strong><p>{$t('备份配置，或连同知识库和原文件一起备份')}</p></div>
  <div class="actions">
   <Button.Root type="button" class="outline" {disabled} onclick={chooseFile}>{$t('导入备份')}</Button.Root>
   <Button.Root type="button" class="outline" {disabled} onclick={()=>{status='';error='';mode='export'}}>{$t('导出备份')}</Button.Root>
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
     <div class="kinds" role="group" aria-label={$t('备份内容')}>
      <Button.Root type="button" aria-pressed={!library} disabled={busy} onclick={()=>{library=false;keys=false;error=''}}>{$t('仅配置')}</Button.Root>
      <Button.Root type="button" aria-pressed={library} disabled={busy} onclick={()=>{library=true;error=''}}>{$t('知识库')}</Button.Root>
     </div>
     {#if library}
      <p class="notice">{$t('包含设置、索引、问答记录、聊天图片和定时任务。')}</p>
      <label class="protection"><strong>{$t('附带已索引的原文件')}</strong><Switch label={$t('附带已索引的原文件')} bind:checked={originals} disabled={busy}/></label>
      {#if !originals}<p class="notice">{$t('恢复时需指定原文件所在的文件夹。')}</p>{/if}
      <label class="protection"><strong>{$t('附带转换缓存')}</strong><Switch label={$t('附带转换缓存')} bind:checked={cache} disabled={busy}/></label>
      <label class="protection"><strong>{$t('附带模型密钥')}</strong><Switch label={$t('附带模型密钥')} bind:checked={keys} disabled={busy} onCheckedChange={value=>{if(value)protectedBackup=true}}/></label>
     {:else}
      <p class="notice">{$t('应用设置、模型密钥、MCP、网站和文件夹配置')}</p>
     {/if}
     <label class="protection"><strong>{$t('密码保护')}</strong><Switch label={$t('密码保护')} bind:checked={protectedBackup} disabled={busy||keys} onCheckedChange={()=>{password='';confirm='';error=''}}/></label>
     {#if protectedBackup}
     {#if library}<p class="notice">{$t('请妥善保管密码，遗忘后无法恢复。')}</p>{:else}
     <p>{$t('仅导出已保存的配置，包含网站管理密钥和订阅凭证。请妥善保管密码，遗忘后无法恢复。')}</p>{/if}
     <label>{$t('备份密码')}<Input data-autofocus type="password" autocomplete="new-password" bind:value={password} placeholder={$t('至少 8 个字符')} disabled={busy}/></label>
     <label>{$t('确认密码')}<Input type="password" autocomplete="new-password" bind:value={confirm} disabled={busy}/></label>
     {:else if library}
      <p class="plain-notice">{$t('即使不附带原文件，索引也包含正文。请勿分享未加密的备份。')}</p>
     {:else}
      <p class="plain-notice">{$t('未加密的备份包含模型密钥、网站管理密钥和订阅凭证。请勿分享此文件。')}</p>
     {/if}
    {:else if summary}
     <strong>{$t('文档 {value0} · 对话 {value1} · 任务 {value2}',{value0:summary.documents,value1:summary.conversations,value2:summary.tasks})}</strong>
     <p class="notice">{$t('恢复到新建的独立目录，原知识库保留。恢复后定时任务将暂停。')}</p>
     <div class="folder">
      <div><strong>{$t('恢复位置')}</strong><small>{destination||$t('请选择文件夹')}</small></div>
      <Button.Root type="button" class="outline" disabled={busy} onclick={()=>chooseFolder('')}>{$t('选择文件夹')}</Button.Root>
     </div>
     {#if summary.keys}
      <label class="protection"><strong>{$t('恢复模型密钥')}</strong><Switch label={$t('恢复模型密钥')} bind:checked={keys} disabled={busy}/></label>
     {/if}
     {#if summary.originals}<p class="notice">{$t('原文件将一起恢复。')}</p>
     {:else}<p class="notice">{$t('请选择已复制到本机的原文件夹。')}</p>
      {#each summary.folders as f}
       <div class="folder">
        <div><strong>{basename(f.path)}</strong><small>{paths[f.path]||f.path}</small></div>
        <Button.Root type="button" class="outline" disabled={busy} onclick={()=>chooseFolder(f.path)}>{$t('选择文件夹')}</Button.Root>
       </div>
      {/each}
     {/if}
     <small>{(summary.bytes/1024/1024).toFixed(1)} MiB · {$t('仅恢复自己信任的备份。')}</small>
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
    {#if mode==='export'||preview||summary||protectedBackup}
    <Button.Root type="submit" class="primary" disabled={busy||pendingFolders||!!summary&&!destination||protectedBackup&&(!password||mode==='export'&&!confirm)}>
     {busy?$t('处理中…'):summary?$t('恢复并重启'):preview?$t('确认导入并重新加载'):mode==='import'?$t('查看备份'):$t('导出备份')}
    </Button.Root>
    {/if}
   </div>
  </form>
 </Modal>
{/if}

<style>
 .kinds{display:grid;grid-template-columns:1fr 1fr;background:var(--color-hover);padding:3px;border-radius:9px;gap:3px}
 .kinds :global(button){border-radius:7px;min-height:32px;font-weight:500}
 .kinds :global(button[aria-pressed=true]){background:var(--color-paper);box-shadow:0 1px 3px #0002;font-weight:600}
 .dialog-body .notice{margin:10px 0 16px}
 .protection{display:flex;align-items:center;justify-content:space-between;min-height:36px;cursor:pointer}
 .protection:has(:disabled){cursor:default}
 .protection+.protection{margin-top:0}
 .protection+.plain-notice,.protection+label:not(.protection){margin-top:12px}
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
