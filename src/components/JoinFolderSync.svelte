<script lang="ts">
 import SyncEncryption from './SyncEncryption.svelte';
 import {onMount} from 'svelte';
 import {Button} from 'bits-ui';
 import {open} from '@tauri-apps/plugin-dialog';
 import Input from './ui/Input.svelte';
 import {t} from '../lib/i18n';
 import {displayPath} from '../lib/domain';
 import {icon} from '../lib/icons';
 import {spaces,syncRequest,refreshSpaces,beginSync,syncError,type Space} from '../lib/folder-sync';

 export let initialDirectory='';
 export let pending:Space|null=null;
 export let busy=false;
 export let onClose:()=>void;
 export let onJoined:((path:string)=>void)|undefined=undefined;
 let directory=initialDirectory,link='',code='',name='',error='',confirmLeave=false;
 let joined=pending,cloud=false;
 $:validName=!!name.trim()&&!name.trim().startsWith('.')&&!/[\\/]/.test(name);
 $:valid=/^https:\/\/sag\.wiki\/s\/[\w-]{22}$/.test(link.trim()) && /^[A-H][A-HJ-NP-Z2-9]{25}$/i.test(code.replace(/[-\s]/g,''));
 function paste(event:ClipboardEvent){
  const raw=event.clipboardData?.getData('text/plain')||'';
  const match=raw.match(/https:\/\/sag\.wiki\/s\/[\w-]{22}/);
  const ticket=raw.replace(match?.[0]??'','').match(/\b[A-H][A-HJ-NP-Z2-9]{4}(?:-?[A-HJ-NP-Z2-9]{5}){3}-?[A-HJ-NP-Z2-9]{6}\b/i);
  if(match&&ticket){event.preventDefault();link=match[0];code=ticket[0];error=''}
 }
 async function suggest(){
  name='';cloud=false;
  if(joined&&directory){
   const target=await syncRequest<{name:string;cloud:boolean}>('suggest',{sid:joined.sid,directory});
   name=target.name;cloud=target.cloud;
  }
 }
 async function choose(){
  const selected=await open({directory:true,multiple:false,title:$t('选择保存位置')});
  if(selected){directory=selected;await suggest()}
 }
 async function act(action:()=>Promise<void>){
  if(busy)return;
  error='';busy=true;
  try{await action()}catch(e){error=syncError(e,!joined)}finally{busy=false}
 }
 async function submit(){
  if(!joined){
   if(!valid||!directory)return;
   joined=await syncRequest<Space>('join',{link:link.trim(),code:code.trim(),directory});
   code='';link='';
   await refreshSpaces();await suggest();return;
  }
  if(!validName||!directory)return;
  const bound=await syncRequest<Space>('bind',{sid:joined.sid,directory,name:name.trim()});
  spaces.update(rows=>rows.map(row=>row.sid===bound.sid?{...row,...bound}:row));
  beginSync(bound.sid);
  onJoined?.(bound.path!);onClose();
 }
 async function leave(){
  await syncRequest('leave',{sid:joined!.sid});
  await refreshSpaces();onClose();
 }
 onMount(()=>{if(pending)void act(suggest)});
</script>

<form class="join-sync" on:submit|preventDefault={()=>act(confirmLeave?leave:submit)}>
 <div class="dialog-body">
  {#if confirmLeave}
   <p>{$t('退出后保留本机文件。再次加入需要新的授权码。')}</p>
  {:else}
   {#if joined}
    <div class="summary">{@html icon('folder')}<strong>{joined.name}</strong><SyncEncryption/><span>{$t(joined.mode==='one'?'单向同步':'双向同步')}</span></div>
    <p>{$t(joined.mode==='one'?'本机只能接收更新。':'本机的修改和删除也会同步给其他设备。')}</p>
   {:else}
    <div class="link-field">
     <div class="summary"><label for="sync-link">{$t('同步链接')}</label><SyncEncryption/></div>
     <Input id="sync-link" data-autofocus autocomplete="off" spellcheck={false} aria-label={$t('同步链接')} placeholder="https://sag.wiki/s/…" bind:value={link} onpaste={paste}/>
    </div>
    <label>{$t('一次性授权码')}<Input aria-label={$t('一次性授权码')} autocomplete="off" spellcheck={false} placeholder="XXXXX-XXXXX-XXXXX-XXXXX-XXXXXX" bind:value={code} onpaste={paste}/></label>
   {/if}
   <div class="location"><span>{$t('保存到')}</span>
    <Button.Root type="button" class="outline" disabled={busy} onclick={()=>act(choose)}>{@html icon('folder')}<span dir="auto">{directory?displayPath(directory):$t('选择保存位置')}</span>{@html icon('chevron')}</Button.Root>
    {#if cloud}<small>{$t('此目录位于云盘内，建议改用普通本机目录，避免重复同步。')}</small>{/if}
   </div>
   {#if joined&&directory}
    <label>{$t('文件夹名称')}<Input aria-label={$t('文件夹名称')} autocomplete="off" spellcheck={false} disabled={busy} bind:value={name}/></label>
   {/if}
   {#if !joined}<small>{$t('验证成功后授权码即失效。确认保存位置后再接收文件。')}</small>{/if}
  {/if}
  {#if error}<p class="form-error" role="alert">{$t(error)}</p>{/if}
 </div>
 <div class="dialog-footer">
  {#if joined&&!joined.manager&&!confirmLeave}<Button.Root class="exit" type="button" disabled={busy} onclick={()=>confirmLeave=true}>{$t('退出同步')}</Button.Root>{/if}
  <Button.Root type="button" class="outline" disabled={busy} onclick={()=>{if(confirmLeave)confirmLeave=false;else onClose()}}>{$t(joined&&!confirmLeave?'稍后设置':'取消')}</Button.Root>
  <Button.Root type="submit" class={confirmLeave?'trash-confirm':'primary'} disabled={busy||(!confirmLeave&&(!directory||(joined?!validName:!valid)))}>{busy?$t('处理中…'):$t(confirmLeave?'确认退出':joined?'开始同步':'验证并加入')}</Button.Root>
 </div>
</form>
<style>
 .join-sync .dialog-body{display:grid;gap:16px;padding:8px 24px 24px}
 .dialog-body label,.link-field,.location{display:grid;margin:0;gap:6px;font-size:13px;font-weight:500;min-width:0}
 .join-sync .dialog-body :global(input),.location :global(button){width:100%;padding:6px 10px;font-size:14px;min-height:36px;font-weight:400}
 .location :global(button){display:flex;align-items:center;justify-content:flex-start;gap:8px;max-width:100%}
 .location span[dir]{flex:1;text-align:start;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 .summary{display:flex;align-items:center;flex-wrap:wrap;gap:8px}
 .summary strong{overflow-wrap:anywhere}
 .summary span{margin-left:auto;white-space:nowrap;font-size:13px;color:var(--color-secondary)}
 .join-sync small,.join-sync p{font-size:13px;color:var(--color-secondary);margin:0;font-weight:400;overflow-wrap:anywhere}
 .join-sync .form-error,.dialog-footer :global(button.exit){color:var(--color-danger-text)}
 .dialog-footer :global(button.exit){margin-right:auto;padding-left:0}
</style>
