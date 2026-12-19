<script lang="ts">
 import {Button} from 'bits-ui';
 import {open,save} from '@tauri-apps/plugin-dialog';
 import {api} from '../lib/api';
 import {t} from '../lib/i18n';
 import {basename,displayPath} from '../lib/domain';
 import Modal from './ui/Modal.svelte';
 import Switch from './ui/Switch.svelte';
 export let pending=false;
 export let disabled=false;
 export let onBeforeRestart:(()=>Promise<boolean>)|undefined=undefined;
 type ExportResult={output:string;roots:number;files:number;secrets:number;archive_bytes:number;includes_files:boolean;includes_converted:boolean;warnings:string[]};
 type ArchiveRoot={name:string;source:string;archive:string;files:number};
 type ArchiveInfo={roots:ArchiveRoot[];files:number;secrets:number;conversions:number;includes_files:boolean;includes_converted:boolean;created_at:number;archive_bytes:number};
 let mode:''|'export'|'import'='',error='',status='',inspecting=false;
 let includeFiles=true,includeConverted=false,includeSecrets=false,exported:ExportResult|null=null;
 let archive='',info:ArchiveInfo|null=null,dataDir='',filesDir='',restoreSecrets=false;
 $: canImport=!!info&&!!dataDir&&(!info.includes_files||!!filesDir);
 $: title=$t(mode==='export'?'导出迁移包':'导入迁移包');
 function formatBytes(bytes:number){
  if(bytes<1024)return `${bytes} B`;
  const units=['KB','MB','GB','TB'];
  let value=bytes,unit=-1;
  do{value/=1024;unit++}while(value>=1024&&unit<units.length-1);
  return `${value.toFixed(1)} ${units[unit]}`;
 }
 function close(){
  if(pending)return;
  mode='';error='';exported=null;archive='';info=null;dataDir='';filesDir='';restoreSecrets=false;
 }
 function startExport(){
  status='';error='';exported=null;mode='export';
  includeFiles=true;includeConverted=false;includeSecrets=false;
 }
 async function exportArchive(){
  if(pending||disabled)return;
  error='';
  let target:string|null;
  try{
   const stamp=new Date().toISOString().replace(/[-:T]/g,'').slice(0,14);
   target=await save({title:$t('导出迁移包'),defaultPath:`sag-export-${stamp}.zip`,filters:[{name:$t('SAG 迁移包'),extensions:['zip']}]});
  }catch(e){error=String(e);return}
  if(!target)return;
  if(!target.toLowerCase().endsWith('.zip'))target+='.zip';
  pending=true;
  try{
   exported=await api<ExportResult>('export_knowledge_base',{output:target,includeFiles,includeConverted,includeSecrets});
  }catch(e){error=String(e)}finally{pending=false}
 }
 async function chooseImport(){
  if(pending||disabled||inspecting)return;
  status='';error='';archive='';info=null;dataDir='';filesDir='';restoreSecrets=false;
  let file:string|null;
  try{
   file=await open({multiple:false,filters:[{name:$t('SAG 迁移包'),extensions:['zip']}]});
  }catch(e){error=String(e);return}
  if(typeof file!=='string')return;
  archive=file;inspecting=true;error='';
  try{
   info=await api<ArchiveInfo>('inspect_archive',{archive:file});
   mode='import';
  }catch(e){error=String(e);archive=''}finally{inspecting=false}
 }
 async function chooseFilesDir(){
  error='';
  try{
   const selected=await open({directory:true,multiple:false,title:$t('选择原文件存放位置（归档将恢复到该文件夹下的同名子文件夹）')});
   if(typeof selected==='string')filesDir=selected;
  }catch(e){error=String(e)}
 }
 async function chooseDataDir(){
  error='';
  try{
   const selected=await open({directory:true,multiple:false,title:$t('选择导入后的数据目录（空文件夹）')});
   if(typeof selected==='string')dataDir=selected;
  }catch(e){error=String(e)}
 }
 async function runImport(){
  if(pending||!info||!canImport)return;
  error='';
  try{
   if(onBeforeRestart&&!await onBeforeRestart())return;
   pending=true;
   await api('import_knowledge_base',{archive,dataDir,filesDir:info.includes_files?filesDir:null,includeSecrets:restoreSecrets});
   // Remain locked until the native client restarts into the imported data directory.
  }catch(e){error=String(e);pending=false}
 }
</script>

<section class="settings-group">
 <div class="setting-row transfer">
  <div><strong>{$t('跨电脑迁移')}</strong><p>{$t('导出或导入知识库索引、原文件和聊天记录')}</p></div>
  <div class="actions">
   <Button.Root type="button" class="outline" disabled={pending||disabled||inspecting} onclick={chooseImport}>{$t('导入迁移包')}</Button.Root>
   <Button.Root type="button" class="outline" disabled={pending||disabled||inspecting} onclick={startExport}>{$t('导出迁移包')}</Button.Root>
  </div>
 </div>
 {#if inspecting}<p class="feedback" role="status">{$t('正在读取归档…')}</p>{/if}
 {#if status}<p class="feedback" role="status">{$t(status)}</p>{/if}
 {#if error&&!mode}<p class="feedback form-error" role="alert">{$t(error)}</p>{/if}
</section>

{#if mode==='export'}
 <Modal label={title} onClose={close} class="config-transfer">
  <form on:submit|preventDefault={exportArchive}>
   <div class="dialog-head"><h2>{title}</h2></div>
   <div class="dialog-body">
    {#if exported}
     <p>{$t('已导出 {value0} 个文件夹 · {value1} 个原文件 · {value2}',{value0:exported.roots,value1:exported.files,value2:formatBytes(exported.archive_bytes)})}</p>
     <p class="plain-notice">{$t('归档位置')}</p>
     <p class="file">{displayPath(exported.output)}</p>
     {#if !exported.includes_files}<p class="plain-notice">{$t('未包含原文件')}</p>{/if}
     {#if exported.secrets>0}<p class="plain-notice">{$t('包含 API 密钥文件 {value0} 个',{value0:exported.secrets})}</p>{/if}
     {#if exported.warnings.length}
      <div class="warnings"><strong>{$t('提示')}</strong><ul>{#each exported.warnings as warning}<li>{warning}</li>{/each}</ul></div>
     {/if}
    {:else}
     <p>{$t('将知识库导出为归档文件，用于在另一台电脑上导入。')}</p>
     <div class="option"><div><strong>{$t('附带原文件')}</strong><small>{$t('不附带时只导出索引、设置、聊天记录和聊天图片')}</small></div><Switch label={$t('附带原文件')} bind:checked={includeFiles} disabled={pending}/></div>
     <div class="option"><div><strong>{$t('附带转换缓存')}</strong><small>{$t('附带文档转换缓存，导入后无需重新转换')}</small></div><Switch label={$t('附带转换缓存')} bind:checked={includeConverted} disabled={pending}/></div>
     <div class="option"><div><strong>{$t('附带 API 密钥')}</strong><small>{$t('包含模型 API 密钥和 HTTP API 密钥；归档未加密，请妥善保管')}</small></div><Switch label={$t('附带 API 密钥')} bind:checked={includeSecrets} disabled={pending}/></div>
     {#if pending}<p role="status">{$t('正在导出，请稍候…')}</p>{/if}
    {/if}
    {#if error}<p class="form-error" role="alert">{$t(error)}</p>{/if}
   </div>
   <div class="dialog-footer">
    <Button.Root type="button" class="outline" disabled={pending} onclick={close}>{exported?$t('完成'):$t('取消')}</Button.Root>
    {#if !exported}<Button.Root type="submit" class="primary" disabled={pending}>{pending?$t('正在导出，请稍候…'):$t('导出')}</Button.Root>{/if}
   </div>
  </form>
 </Modal>
{/if}

{#if mode==='import'&&info}
 <Modal label={title} onClose={close} class="config-transfer">
  <form on:submit|preventDefault={runImport}>
   <div class="dialog-head"><h2>{title}</h2></div>
   <div class="dialog-body data-transfer-import">
    <p class="file">{basename(archive)}</p>
    <p>{$t('文件夹 {value0} 个 · 原文件 {value1} 个 · 归档大小 {value2}',{value0:info.roots.length,value1:info.files,value2:formatBytes(info.archive_bytes)})}</p>
    {#if info.roots.length}
     <ul class="roots">{#each info.roots as root}<li><strong>{root.name}</strong><small>{displayPath(root.source)}</small></li>{/each}</ul>
    {/if}
    {#if info.secrets>0}
     <div class="option"><div><strong>{$t('恢复 API 密钥')}</strong><small>{$t('归档包含 API 密钥文件 {value0} 个；不开启时跳过密钥',{value0:info.secrets})}</small></div><Switch label={$t('恢复 API 密钥')} bind:checked={restoreSecrets} disabled={pending}/></div>
    {/if}
    {#if info.includes_files}
     <div class="field">
      <strong>{$t('原文件位置')}</strong>
      <p class="file">{filesDir?displayPath(filesDir):$t('未选择文件夹')}</p>
      <p class="plain-notice">{$t('原文件将恢复到所选文件夹下的同名子文件夹')}</p>
      <Button.Root type="button" class="outline" disabled={pending} onclick={chooseFilesDir}>{$t('选择原文件位置')}</Button.Root>
      {#if !filesDir}<p class="warning">{$t('请选择原文件位置')}</p>{/if}
     </div>
    {:else}
     <p class="plain-notice">{$t('归档不包含原文件，导入后需要在新电脑重新添加文件夹。')}</p>
    {/if}
    <div class="field">
     <strong>{$t('导入后的数据目录')}</strong>
     <p class="file">{dataDir?displayPath(dataDir):$t('未选择文件夹')}</p>
     <p class="plain-notice">{$t('请选择已存在的空文件夹；导入完成后应用将重启并使用该位置，当前数据目录保留不变。')}</p>
     <Button.Root type="button" class="outline" disabled={pending} onclick={chooseDataDir}>{$t('选择数据目录')}</Button.Root>
     {#if !dataDir}<p class="warning">{$t('请选择数据目录')}</p>{/if}
    </div>
    {#if pending}<p role="status">{$t('正在导入，请稍候…')}</p>{/if}
    {#if error}<p class="form-error" role="alert">{$t(error)}</p>{/if}
   </div>
   <div class="dialog-footer">
    <Button.Root type="button" class="outline" disabled={pending} onclick={close}>{$t('取消')}</Button.Root>
    <Button.Root type="submit" class="primary" disabled={pending||!canImport}>{pending?$t('正在导入，请稍候…'):$t('导入并重启')}</Button.Root>
   </div>
  </form>
 </Modal>
{/if}

<style>
 .transfer,.actions{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
 .transfer{justify-content:space-between}
 .feedback{padding:0 16px 12px}
 :global(.dialog-panel.config-transfer){width:min(500px,94vw)}
 form{display:flex;flex-direction:column;max-height:85vh}
 .dialog-body{overflow:auto}
 .dialog-body>p{margin:0 0 8px;line-height:1.6}
 .plain-notice{color:var(--color-secondary);margin:0 0 8px;line-height:1.6}
 .option,.field{display:flex;gap:10px;padding:10px 0;border-top:1px solid var(--color-window-border)}
 .option{justify-content:space-between;align-items:center}
 .option small{display:block;color:var(--color-secondary);line-height:1.5;margin-top:2px}
 .field{flex-direction:column;align-items:flex-start}
 .field .file{margin:0}
 .warnings{margin-top:12px}
 .warnings ul{margin:6px 0 0;padding-left:20px;color:var(--color-secondary);line-height:1.6}
 .roots{list-style:none;margin:0 0 8px;padding:0;max-height:120px;overflow:auto}
 .roots li{padding:4px 0;border-bottom:1px solid var(--color-window-border)}
 .roots small,.file{display:block;overflow-wrap:anywhere;color:var(--color-secondary)}
 .roots strong{margin-right:8px}
 .warning{font-weight:600;color:var(--color-ink);margin:4px 0 0}
</style>
