<script lang="ts">
 import SyncEncryption from './SyncEncryption.svelte';
 import {onMount,onDestroy} from 'svelte';
 import {copyText,requestId} from '../lib/web-connection';
 import FolderSyncCredential from './FolderSyncCredential.svelte';
 let exportOpen=false;
 import FolderSyncHistory from './FolderSyncHistory.svelte';
 let historyOpen=false,devicesOpen=false,moreOpen=false;
 import FolderSyncActivity from './FolderSyncActivity.svelte';
 import Input from './ui/Input.svelte';
 import {Button} from 'bits-ui';
 import Modal from './ui/Modal.svelte';
 import {t} from '../lib/i18n';
 import {basename,displayPath} from '../lib/domain';
 import {icon} from '../lib/icons';
 import {spaces,syncNotice,syncRequest,refreshSpaces,beginSync,syncError,syncSize,type Direction,type Inspection,type Space,type Status,type Member} from '../lib/folder-sync';

 export let path='';
 export let sid='';
 export let onClose:()=>void;
 let page=sid?'manage':'create',direction:Direction='one',inspection:Inspection|null=null;
 let statusRound:number|null|undefined;
 let status:Status|null=null,busy=false,error='',denied=false;
 $:revoked=denied||row?.plan.error==='access_required';
 let created:Space|null=null;
 const durations=[{seconds:600,label:'10 分钟'},{seconds:3600,label:'1 小时'},{seconds:86400,label:'24 小时'}];
 let ttl=600,note='',copied='',copyTimer=0;
 let now=Math.floor(Date.now()/1000);
 function countdown(seconds:number){
  const parts=[Math.floor(seconds/60)%60,seconds%60];
  if(seconds>=3600)parts.unshift(Math.floor(seconds/3600));
  return parts.map(v=>String(v).padStart(2,'0')).join(':');
 }
 function updateTime(){
  now=Math.floor(Date.now()/1000);
  if(ticket&&ticket.expires<=now){
   ticket=null;
   copied='';
   error='授权码已过期，请重新生成。';
  }
 }
 let chosen:Member|null=null;
 let ticket:{code:string;expires:number;iid:string}|null=null;
 $:link='https://sag.wiki/s/'+sid;
 $:row=$spaces.find(s=>s.sid===sid);
 $:space=row||created;
 $:managing=page==='manage'&&!revoked;
 $:activeInvites=status?.invites.filter(i=>i.expires>now)??[];
 const maxDevices=20;
 const maxPendingInvites=20;
 $:deviceFull=!!status&&status.devices.length>=maxDevices;
 $:title=$t(page==='create'?'创建同步':page==='invite'?'邀请设备':page==='note'?'设备备注':page==='revoke'?'移除设备':page==='stop'?(revoked?'解除本机绑定':space?.manager?'关闭同步':'退出同步'):'管理同步');
 $:overBytes=(inspection?.bytes||0)-100000000;
 $:overFiles=(inspection?.files||0)-10000;
 async function act(action:()=>Promise<void>){
  if(busy)return;
  error='';busy=true;
  try{await action()}catch(e){
   if((e instanceof Error?e.message:String(e))==='access_required'&&sid){denied=true;back()}
   else error=syncError(e)
  }finally{busy=false}
 }
 let checking='';
 $:locked=busy&&!checking;
 function cancelInspection(){
  if(!checking)return;
  const id=checking;
  checking='';
  void syncRequest('cancel_inspect',{id}).catch(e=>syncNotice.set(syncError(e)));
 }
 function dismiss(){
  if(locked)return;
  cancelInspection();
  onClose();
 }
 async function load(){
  if(!sid){
   inspection=null;
   const id=checking=requestId();
   try{
    const result=await syncRequest<Inspection>('inspect',{path,id});
    if(checking===id)inspection=result;
   }finally{checking=''}
   return;
  }
  const round=row?.plan.last;
  const updated=await syncRequest<Status>('status',{sid});
  if(status&&updated.devices.length>status.devices.length)devicesOpen=true;
  status=updated;
  statusRound=round;
 }
 async function create(){
  created=await syncRequest<Space>('create',{path,mode:direction});
  sid=created.sid;page='manage';
  beginSync(sid);
  await refreshSpaces();await load();
 }
 function invite(){
  page='invite';note='';ttl=600;ticket=null;error='';copied='';
 }
 async function stop(){
  await syncRequest(revoked?'forget_revoked':space?.manager?'close':'leave',{sid});
  await refreshSpaces();onClose();
 }
 async function issue(){
  ticket=await syncRequest('invite',{sid,note:note.trim(),ttl});
  updateTime();
 }
 function selectDevice(member:Member,action:'note'|'revoke'){
  chosen=member;note=member.note;page=action;error='';
 }
 function back(){
  page='manage';chosen=null;ticket=null;note='';error='';copied='';
 }
 async function changeDevice(){
  if(!chosen)return;
  const device=chosen.device;
  if(page==='note'){
   await syncRequest('update_note',{sid,device,note:note.trim()});
   await load();
  }else{
   statusRound=row?.plan.last;
   status=await syncRequest<Status>('revoke',{sid,device});
   await refreshSpaces();
  }
  back();
 }
 async function finishInvitation(){
  ticket=null;note='';copied='';page='manage';await load();
 }
 async function cancelInvite(iid:string){
  await syncRequest('cancel_invite',{sid,iid});await finishInvitation();
 }
 async function copy(value:string,label:string){
  await copyText(value);
  copied=label;window.clearTimeout(copyTimer);
  copyTimer=window.setTimeout(()=>copied='',1800);
 }
 onDestroy(()=>{cancelInspection();window.clearTimeout(copyTimer)});
 onMount(()=>{
  void act(load);
  const timer=setInterval(()=>{if(ticket||status?.invites.length)updateTime()},1000);
  const poll=setInterval(()=>{
   if(document.hidden||busy||revoked||!sid||!(ticket||page==='manage'&&status?.invites.length))return;
   void act(async()=>{
    await load();
    if(ticket&&!status?.invites.some(i=>i.iid===ticket?.iid))back();
   });
  },15000);
  return ()=>{clearInterval(timer);clearInterval(poll)};
 });
</script>
<Modal label={title} class="sync-dialog" onClose={dismiss}>
 <div class="dialog-head">
  <div class="sync-heading"><h2>{title}</h2>{#if page==='create'||managing||page==='invite'}<SyncEncryption/>{/if}</div>
  <Button.Root type="button" class="icon-button" aria-label={$t('关闭')} disabled={locked} onclick={dismiss}>{@html icon('close')}</Button.Root>
 </div>
 <div class="dialog-body">
  {#if managing&&space}
   <div class="folder-summary">
    <span class="folder-icon">{@html icon('folder')}</span>
    <div>
     <div class="folder-title"><strong>{space.path?basename(space.path):space.name}</strong>
      <span>{@html icon(space.mode==='two'?'switch':'forward')}{$t(space.mode==='two'?'双向同步':'单向同步')}</span>
     </div>
     <bdi title={displayPath(space.path||path)}>{displayPath(space.path||path)}</bdi>
    </div>
   </div>
  {:else}
   <div class="context">{@html icon('folder')}<span title={displayPath(space?.path||path)}>{displayPath(space?.path||path)}</span>
    {#if space}<span>{$t(space.mode==='two'?'双向同步':'单向同步')}</span>{/if}
   </div>
  {/if}
  {#if page==='create'}
   <div class="direction" role="group" aria-label={$t('同步方向')}>
    <Button.Root type="button" disabled={busy&&!!inspection} aria-pressed={direction==='one'} onclick={()=>direction='one'}>{@html icon('forward')}{$t('单向同步')}</Button.Root>
    <Button.Root type="button" disabled={busy&&!!inspection} aria-pressed={direction==='two'} onclick={()=>direction='two'}>{@html icon('switch')}{$t('双向同步')}</Button.Root>
   </div>
   <small>{$t(direction==='one'?'只有这台电脑可以上传修改，其他设备仅接收更新。':'成员可以新增、修改和删除文件，变更会同步到其他设备。')}</small>
   {#if inspection}
    <div class="capacity"><strong>{$t('{value0} 个文件',{value0:inspection.files})}</strong><span>{overBytes>0||overFiles>0?'≈ ':''}{syncSize(inspection.bytes)} / 100 MB</span></div>
    <progress max="100000000" value={inspection.bytes} aria-label={$t('空间用量')}></progress>
    {#if overFiles>0}<p class="form-error">{$t('超过 10,000 个文件上限，请减少 {value0} 个文件。',{value0:overFiles})}</p>{/if}
    {#if overBytes>0}<p class="form-error">{$t('请至少减少 {value0}。',{value0:syncSize(overBytes)})}</p>{/if}
    {#if inspection.cloud}<p>{$t('此目录位于云盘内，建议改用普通本机目录，避免重复同步。')}</p>{/if}
    {#if inspection.skipped.length}
     <details><summary>{$t('已跳过 {value0} 项',{value0:inspection.skipped.length})}</summary>
      {#each inspection.skipped as item}<div class="issue"><bdi>{item.path}</bdi><span>{$t(syncError(item.reason))}</span></div>{/each}
     </details>
    {/if}
    {#if busy}<small role="status">{$t('等待服务器确认')}</small>
    {:else}<small>{$t('仅同步 Markdown 和图片。')}</small>{/if}
   {:else if busy}<small role="status">{$t('正在检查文件…')}</small>{/if}
  {:else if revoked}
   <p>{$t('本机已无访问权限，请联系创建者。')}</p>
   {#if page==='stop'}
    <p>{$t('解绑后保留本机文件和未过期的历史版本。')}</p>
   {:else}
    <div class="between end">
     <Button.Root onclick={()=>historyOpen=true}>{@html icon('history')}{$t('本地历史版本')}</Button.Root>
     <Button.Root class="danger" disabled={busy} onclick={()=>page='stop'}>{$t('解除本机绑定')}</Button.Root>
    </div>
   {/if}
  {:else if space}
   {#if space.manager&&page==='invite'}
    <div class="field"><span>{$t('同步链接')}</span>
     <div class="copy-row"><bdi>{link}</bdi><Button.Root type="button" class="outline icon-button" disabled={busy} aria-label={$t('复制同步链接')} onclick={()=>act(()=>copy(link,'link'))}>{@html icon(copied==='link'?'check':'copy')}</Button.Root></div>
    </div>
   {/if}
   {#if page==='stop'}
    <p>{$t(space.manager?'关闭后所有设备都将停止同步，链接和授权码立即失效。各设备已下载的文件会保留。':'退出后保留本机文件。再次加入需要新的授权码。')}</p>
    {#if busy}<p role="status">{$t('等待服务器确认')}</p>{/if}
   {:else if chosen}
    <div class="device">
     {@html icon('desktop')}
     <div><strong>{chosen.note||$t('已加入的设备')}</strong><small>{chosen.device.slice(0,8)} · {new Date(chosen.seen*1000).toLocaleString()}</small></div>
    </div>
    {#if page==='note'}
     <label class="field">{$t('设备备注')}<Input data-autofocus maxlength={120} aria-label={$t('设备备注')} placeholder={$t('可选，仅本机可见')} bind:value={note}/></label>
    {:else}
     <small>{$t('移除后，这台设备不能继续同步。已下载的文件会保留，未使用的授权码将作废。')}</small>
     {#if busy}<p role="status">{$t('等待服务器确认')}</p>{/if}
    {/if}
   {:else if page==='invite'}
    {#if ticket}
     <div class="field"><span>{$t('一次性授权码')}</span>
      <div class="copy-row"><bdi>{ticket.code}</bdi><Button.Root class="outline icon-button" disabled={busy} aria-label={$t('复制授权码')} onclick={()=>act(()=>copy(ticket!.code,'code'))}>{@html icon(copied==='code'?'check':'copy')}</Button.Root></div>
     </div>
     <div class="between"><small>{$t('剩余 {value0}，仅显示一次。',{value0:countdown(ticket.expires-now)})}</small>
      <Button.Root disabled={busy} class="danger" onclick={()=>act(()=>cancelInvite(ticket!.iid))}>{$t('作废')}</Button.Root>
     </div>
     <small>{$t('建议分开发送链接和授权码。获得完整邀请的人可以先行加入。')}</small>
    {:else}
     <label class="field">{$t('设备备注')}<Input maxlength={120} aria-label={$t('设备备注')} placeholder={$t('可选，仅本机可见')} bind:value={note}/></label>
     <div class="field"><span>{$t('授权码有效期')}</span>
      <div class="direction three" role="group" aria-label={$t('授权码有效期')}>
       {#each durations as option}
        <Button.Root type="button" aria-pressed={option.seconds===ttl} onclick={()=>ttl=option.seconds}>{$t(option.label)}</Button.Root>
       {/each}
      </div>
     </div>
     <small>{$t('每个授权码仅供一台设备加入。')}</small>
    {/if}
   {:else}
   {#if row}
    <FolderSyncActivity {row} status={statusRound===row.plan.last?status:null}/>
    {#if row.conflicts}<div class="between"><span>{$t('存在冲突')} · {row.conflicts}</span><Button.Root class="outline" onclick={()=>historyOpen=true}>{$t('处理冲突')}</Button.Root></div>{/if}
   {/if}
   {#if row&&!row.plan.last}<small>{$t('首次同步尚未完成，其他设备只能接收已上传的内容。')}</small>{/if}
   {#if space.manager}
    <div class="manage-line">
     <Button.Root class="disclosure" aria-label={$t('已加入的设备')} aria-expanded={devicesOpen} disabled={!status} onclick={()=>devicesOpen=!devicesOpen}>
      {@html icon('desktop')}{$t('已加入的设备')}{#if status}<span class="count">{devicesOpen?status.devices.length+' / '+maxDevices:status.devices.length}</span>{/if}{@html icon(devicesOpen?'down':'chevron')}
     </Button.Root>
     <Button.Root type="button" class="outline invite" disabled={!status||busy||deviceFull||activeInvites.length>=maxPendingInvites} onclick={invite}>{@html icon('plus')}{$t('邀请设备')}</Button.Root>
    </div>
    {#if deviceFull}<small class="limit">{$t('设备数量已达上限，请先移除旧设备。')}</small>
    {:else if activeInvites.length>=maxPendingInvites}<small class="limit">{$t(syncError('invitation_quota'))}</small>{/if}
    {#if devicesOpen&&status}
     <div class="devices">
      {#each status.devices as member (member.device)}
       <div class="device">
        {@html icon('desktop')}
        <div><strong>{member.manager?$t('这台电脑'):member.note||$t('已加入的设备')}</strong>
         <small title={member.device}>{member.manager?$t('创建者 · 本机'):(space.mode==='two'?$t('可读写'):$t('仅接收'))+' · '+member.device.slice(0,8)+' · '+ new Date(member.seen*1000).toLocaleString()}</small>
        </div>
        {#if !member.manager}
         <Button.Root disabled={busy} onclick={()=>selectDevice(member,'note')}>{$t('备注')}</Button.Root>
         <Button.Root disabled={busy} class="danger" onclick={()=>selectDevice(member,'revoke')}>{$t('移除')}</Button.Root>
        {/if}
       </div>
      {/each}
     </div>
    {/if}
    {#each activeInvites as pending}
     <div class="between"><small>{pending.note?pending.note+' · ':''}{$t('待使用的授权码')} · {countdown(pending.expires-now)}</small>
      <Button.Root class="danger" disabled={busy} onclick={()=>act(()=>cancelInvite(pending.iid))}>{$t('作废')}</Button.Root>
     </div>
    {/each}
   {/if}
   <div class="manage-line options">
    <Button.Root class="disclosure" aria-expanded={moreOpen} onclick={()=>moreOpen=!moreOpen}>
     {@html icon('settings')}{$t('更多选项')}{@html icon(moreOpen?'down':'chevron')}
    </Button.Root>
   </div>
   {#if space.manager&&(moreOpen||row?.plan.recovery_due)}
    <div class="between recovery"><small>{row?.plan.recovery_due?$t('文件夹密钥已更新，请重新导出恢复凭据。'):$t('用于更换管理设备')}</small>
     <Button.Root class="outline" disabled={busy} onclick={()=>exportOpen=true}>{$t('导出恢复凭据')}</Button.Root>
    </div>
   {/if}
   {#if moreOpen}
    <div class="between stop">
     <Button.Root class="danger" disabled={busy||!!row?.progress} onclick={()=>{page='stop';error=''}}>{$t(space.manager?'关闭同步':'退出同步')}</Button.Root>
    </div>
   {/if}
   {/if}
  {/if}
  {#if error}<p class="form-error" role="alert">{$t(error)}</p>{/if}
 </div>
 <div class="dialog-footer">
  {#if page==='create'}
   <Button.Root class="outline" disabled={locked} onclick={dismiss}>{$t('取消')}</Button.Root>
   {#if !inspection&&error||overFiles>0||overBytes>0}
    <Button.Root class="primary" disabled={busy} onclick={()=>act(load)}>{$t('重新检查')}</Button.Root>
   {:else}
    <Button.Root class="primary" disabled={busy||!inspection} onclick={()=>act(create)}>{$t('创建同步')}</Button.Root>
   {/if}
  {:else if page==='stop'}
   <Button.Root class="outline" disabled={busy} onclick={back}>{$t('取消')}</Button.Root>
   <Button.Root class="trash-confirm" disabled={busy} onclick={()=>act(stop)}>{$t(revoked?'确认解绑':space?.manager?'确认关闭':'确认退出')}</Button.Root>
  {:else if chosen}
   <Button.Root class="outline" disabled={busy} onclick={back}>{$t('取消')}</Button.Root>
   <Button.Root class={page==='note'?'primary':'trash-confirm'} disabled={busy} onclick={()=>act(changeDevice)}>{$t(page==='note'?'保存备注':'确认移除')}</Button.Root>
  {:else if page==='invite'}
   {#if ticket}
    <Button.Root class="outline" disabled={busy} onclick={()=>act(()=>copy(link+'\n'+ticket!.code,'both'))}>{$t(copied==='both'?'已复制':'复制邀请信息')}</Button.Root>
    <Button.Root class="primary" disabled={busy} onclick={()=>act(finishInvitation)}>{$t('完成')}</Button.Root>
   {:else}
    <Button.Root class="outline" disabled={busy} onclick={()=>{page='manage';error=''}}>{$t('取消')}</Button.Root>
    <Button.Root class="primary" disabled={busy} onclick={()=>act(issue)}>{$t('生成授权码')}</Button.Root>
   {/if}
  {:else}
   {#if managing&&row}<Button.Root class="history" onclick={()=>historyOpen=true}>{@html icon('history')}{$t('本地历史版本')}</Button.Root>{/if}
   <Button.Root class={managing?'outline':'primary'} disabled={busy} onclick={onClose}>{$t('完成')}</Button.Root>
  {/if}
 </div>
</Modal>
{#if exportOpen}<FolderSyncCredential {sid} onClose={()=>exportOpen=false}/>{/if}
{#if historyOpen&&row}<FolderSyncHistory row={revoked?{...row,archived:true}:row} onClose={()=>historyOpen=false}/>{/if}

<style>
 :global(.dialog-panel.sync-dialog){display:flex;flex-direction:column;max-height:calc(100dvh - 56px);width:520px;max-width:calc(100vw - 40px)}
 .sync-heading{display:flex;align-items:center;flex-wrap:wrap;gap:6px 10px}
 .dialog-head,.dialog-footer{flex-shrink:0}
 .dialog-body{overflow-y:auto;min-height:0;font-size:14px}
 .context,.capacity,.issue{display:flex;align-items:center;gap:8px;justify-content:space-between}
 .context{color:var(--color-secondary);font-size:13px;margin-bottom:18px}
 .context span:first-of-type{flex:1;white-space:nowrap;text-overflow:ellipsis;overflow:hidden;direction:rtl;text-align:left;unicode-bidi:plaintext}
 .context :global(svg){flex-shrink:0}
 .direction{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));padding:3px;border-radius:9px;gap:4px;background:var(--color-hover)}
 .direction :global(button){display:inline-flex;align-items:center;justify-content:center}
 .direction :global(button){padding:7px 6px;gap:7px;font-size:14px;white-space:normal;color:var(--color-secondary);border-radius:7px}
 .direction :global(button[aria-pressed=true]){background:var(--color-paper);color:var(--color-ink);box-shadow:0 1px 3px #0001}
 small,summary,.issue{font-size:13px;color:var(--color-secondary)}
 small{display:block;margin-top:9px;line-height:1.55}
 .capacity{margin-top:18px;font-size:13px}
 progress{display:block;width:100%;height:5px;border:0;border-radius:8px;overflow:hidden;background:var(--color-hover);accent-color:var(--color-ink);margin:6px 0 14px}
 progress::-webkit-progress-bar{background:var(--color-hover)}
 progress::-webkit-progress-value{background:var(--color-ink)}
 details{margin:12px 0}
 summary{cursor:pointer}
 .issue{padding:6px 0;border-bottom:1px solid var(--color-rule);align-items:start}
 .issue bdi{overflow-wrap:anywhere;color:var(--color-ink)}
 .issue span{text-align:end}
 .devices{max-height:220px;overflow:auto;border:1px solid var(--color-rule);border-radius:10px;margin:0 0 12px;background:var(--color-panel)}
 .device{display:flex;gap:9px;align-items:center;padding:11px 12px}
 .device+.device{border-top:1px solid var(--color-rule)}
 .device div{flex:1;min-width:0;overflow-wrap:anywhere}
 .device small{margin-top:2px;font-size:12px}
 .device :global(button){flex-shrink:0;font-size:13px}
 .device :global(svg){color:var(--color-secondary);flex-shrink:0}
 .direction.three{grid-template-columns:repeat(3,minmax(0,1fr))}
 .dialog-body .field{display:grid;gap:5px;margin-top:14px;font-size:13px;font-weight:500}
 .copy-row,.between{display:flex;gap:9px;align-items:center;justify-content:space-between;min-width:0}
 .copy-row bdi{border:1px solid var(--color-rule);border-radius:7px;flex:1;min-width:0;overflow-wrap:anywhere;user-select:text;padding:7px 10px;font:12px/20px ui-monospace,monospace}
 .copy-row :global(button){min-height:36px;min-width:36px}
 .between{margin-top:8px;flex-wrap:wrap}
 .dialog-footer :global(button.history){display:inline-flex;align-items:center;margin-right:auto;gap:6px;padding-inline:4px;color:var(--color-secondary)}
 .folder-summary{display:flex;align-items:center;gap:12px;margin:0 0 18px}
 .folder-icon{display:grid;place-items:center;width:40px;height:40px;flex-shrink:0;background:var(--color-hover);border-radius:10px}
 .folder-icon :global(svg){width:22px;height:22px}
 .folder-summary>div{min-width:0;flex:1}
 .folder-title,.folder-title span,.manage-line,.manage-line :global(button){display:flex;align-items:center;gap:8px}
 .folder-title strong,.folder-summary bdi{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 .folder-title strong{font-size:16px;font-weight:600}
 .folder-summary bdi{display:block;font-size:12px;color:var(--color-secondary);direction:rtl;text-align:left;unicode-bidi:plaintext}
 .folder-title span{gap:4px;font-size:12px;color:var(--color-secondary);white-space:nowrap}
 .folder-title :global(svg){width:13px;height:13px}
 .manage-line{justify-content:space-between;border-top:1px solid var(--color-rule);min-height:56px;flex-wrap:wrap;padding-block:10px}
 .manage-line.options{margin-bottom:-14px}
 .manage-line.options+.between{margin-top:12px}
 .manage-line :global(button.disclosure){font-size:14px;font-weight:500;min-height:32px;flex:1;text-align:left;padding-inline:0;border-radius:5px}
 .manage-line :global(button.disclosure:hover){color:var(--color-ink);background:var(--color-panel)}
 .manage-line :global(.disclosure svg){color:var(--color-secondary);flex-shrink:0}
 .manage-line :global(.disclosure svg:last-child){height:14px;width:14px}
 .count{font-size:12px;line-height:20px;min-width:20px;padding-inline:5px;text-align:center;background:var(--color-hover);border-radius:6px}
 .manage-line :global(.invite){font-size:13px;gap:5px}
 .manage-line :global(.invite svg){width:14px;height:14px}
 .limit{margin:0 0 12px}
 .between.stop{justify-content:flex-end}
 .between.recovery small{flex:1}
 .between+.manage-line,.dialog-body small+.manage-line{margin-top:10px}
 .between.end{border-top:1px solid var(--color-rule);padding-top:12px;margin-top:16px;justify-content:flex-end}
 .between small{margin:0;overflow-wrap:anywhere}
 .between :global(button){font-size:13px;flex-shrink:0}
 :global(.sync-dialog button.danger){color:var(--color-danger-text)}
 .form-error{color:var(--color-danger-text);overflow-wrap:anywhere;margin:10px 0 0}
</style>
