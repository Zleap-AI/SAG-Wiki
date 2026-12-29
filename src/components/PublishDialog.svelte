<script lang="ts">
 import {onMount,onDestroy} from 'svelte';
 import {Button,Popover,Tooltip} from 'bits-ui';
 import {connected,newSecret,type PublishFeedback,type PublishProgress} from '../lib/channel-client';
 import {spaces,publicationFolders,publicationPath} from '../lib/folder-sync';
 import {inside} from '../lib/domain';
 import {api} from '../lib/api';
 import {type Publication,type PublicationSettings,type SiteTheme,basename,isMarkdown,discoveryUrl,publicationOrigin,localPublicationOrigin,publicationRssUrl,publicationSiteUrl} from '../lib/domain';
 import {t,language} from '../lib/i18n';
 import {icon,logo} from '../lib/icons';
 import {channelEmojis} from '../lib/channel-emojis';
 import type {Entry} from '../lib/types';
 import {copyText} from '../lib/web-connection';
 import Modal from './ui/Modal.svelte';
 import Input from './ui/Input.svelte';
 import Select from './ui/Select.svelte';
 import Switch from './ui/Switch.svelte';
 import SitePreview from './SitePreview.svelte';
 import CancelShareDialog from './CancelShareDialog.svelte';

 export let path:string;
 export let discoverUrl=discoveryUrl;
 export let publication:Publication|undefined=undefined;
 export let onPublish:(path:string,settings:PublicationSettings,passwords?:string[],feedback?:PublishFeedback)=>string|Promise<string>;
 export let onNotify:(message:string)=>void=()=>{};
 export let onUnpublish:(id:string)=>void;
 export let onSync:((id:string)=>Promise<void>)|undefined=undefined;
 export let onOpenFolder:((path:string)=>void)|undefined=undefined;
 export let onClose:()=>void;
 export let onDone:()=>void;

 const themes=[
  {id:'list',icon:'home',label:'简洁列表'},
  {id:'blog',icon:'blog',label:'图文博客'},
  {id:'docs',icon:'book',label:'知识库'},
 ] as const;
 const existing=publication;
 let syncFolders=existing?.syncFolders??[];
 $: privateFolders=publicationFolders(path,$spaces);
 $: privateRoot=privateFolders.some(s=>inside(publicationPath(path),publicationPath(s.path))&&!syncFolders.includes(s.sid));
 let confirming=false,confirmFolder=false;
 let title=existing?.title??basename(path),subtitle=existing?.subtitle??'';
 let website=existing?.theme!==null,theme:SiteTheme=existing?.theme??'list';
 let emojiGroup=channelEmojis[0];
 let avatar=existing?.avatar??'',avatarError='',iconOpen=false,readingIcon=false;
 let filePicker:HTMLInputElement;
 async function chooseImage(){
  const file=filePicker.files?.[0];
  if(!file)return;
  filePicker.value='';
  readingIcon=true;
  avatarError='';
  try{
   if(!['image/png','image/jpeg','image/webp'].includes(file.type)){
    avatarError=$t('请选择 PNG、JPG 或 WebP 图片。');
    return;
   }
   const bitmap=await createImageBitmap(file);
   const canvas=document.createElement('canvas');
   canvas.width=canvas.height=160;
   const size=Math.min(bitmap.width,bitmap.height);
   canvas.getContext('2d')!.drawImage(bitmap,(bitmap.width-size)/2,(bitmap.height-size)/2,size,size,0,0,160,160);
   bitmap.close();
   avatar=canvas.toDataURL('image/webp',.9);
  }catch(cause){
   avatarError=$t('无法读取图片，请重新选择。');
   console.error(cause);
  }finally{
   readingIcon=false;
  }
 }
 let protectedSite=existing?.protectedSite??false,passwordHelpOpen=false;
 let recommend=existing?.recommend??false,recommendHelpOpen=false;
 let category=existing?.category??'';
 let categories:{value:string;label:string}[]=[];
 let categoryError=false,loadingCategories=false;
 $: if(protectedSite)recommend=false;
 $: if(!recommend)category='';
 $: if(recommend&&!categories.length&&!loadingCategories&&!categoryError)void loadCategories();
 async function loadCategories(){
  loadingCategories=true;
  categoryError=false;
  try{
   const url=new URL('data/categories.json',discoverUrl);
   url.searchParams.set('lang',$language.startsWith('zh')?'zh':'en');
   const response=await fetch(url,{credentials:'omit',signal:AbortSignal.timeout(8000)});
   if(!response.ok)throw new Error('Categories HTTP '+response.status);
   const labels:Record<string,string>=await response.json();
   const options=Object.entries(labels).map(([value,label])=>({value,label}));
   if(!options.length||options.some(o=>!o.value||typeof o.label!=='string'||!o.label.trim()))throw new Error('Invalid categories');
   categories=options;
  }catch(cause){
   categoryError=true;
   console.error(cause);
  }finally{loadingCategories=false}
 }
 let passwords=existing?.access?.length
  ?existing.access.map(({note,token})=>({note,token,password:''}))
  :[{note:'',token:'',password:''}];
 const initialPasswords=JSON.stringify(passwords);
 function goToFolder(){
  if(!existing)return;
  if(JSON.stringify(syncFolders)!==JSON.stringify(existing.syncFolders??[])||title!==existing.title||subtitle!==existing.subtitle||avatar!==existing.avatar||
     (website?theme:null)!==existing.theme||protectedSite!==existing.protectedSite||
     recommend!==existing.recommend||category!==(existing.category??'')||JSON.stringify(passwords)!==initialPasswords){
   confirmFolder=true;
  }else onOpenFolder?.(path);
 }
 let access:PublicationSettings['access']=[];
 let articles:string[]=[];
 $: duplicate=protectedSite&&new Set(passwords.map(p=>p.password).filter(Boolean)).size<passwords.filter(p=>p.password).length;
 $: invalid=protectedSite&&(duplicate||passwords.some(p=>!p.password.trim()&&(!p.token||p.password!=='')));

 let markdownCount=0,code='',error='',copied='',uploading=false,syncing=false;
 let progress:PublishProgress={phase:'checking',count:0};
 let controller:AbortController;
 let background=false;
 let elapsed=0,timer:ReturnType<typeof setInterval>;
 onDestroy(()=>clearInterval(timer));
 $: percent=progress.phase==='checking'&&markdownCount?Math.min(100,100*progress.count/markdownCount):
  progress.phase==='uploading'?progress.percent:undefined;
 $: phaseLabel=$t(!connected?'正在模拟上传…':progress.phase==='checking'?'正在检查文档':
  progress.phase==='retrying'?'正在重试…':progress.phase==='confirming'?'等待服务器确认…':
  progress.phase==='saving'?'正在保存…':'正在上传…');
 $: canPublish=!privateRoot&&(!!existing||markdownCount>0)&&!!title.trim()&&(!recommend||categories.some(item=>item.value===category))&&!invalid&&!uploading&&!syncing&&!readingIcon;
 $: dialogTitle=$t(existing?'管理发布':code?(connected?'发布完成':'模拟发布完成'):'发布网站');
 $: siteUrl=website?publicationSiteUrl(code):'';
 $: rssUrl=publicationRssUrl(code);
 $: results=[
  ...(website?[{label:$t('网站链接'),action:$t('复制网站链接'),value:siteUrl}]:[]),
  ...(protectedSite?access.map(({note,token},i)=>({
   label:$t('专属 RSS 链接')+' · '+(note||String(i+1)),
   action:$t('复制 RSS 链接'),value:rssUrl+'?token='+token
  })):[{label:$t('RSS 链接'),action:$t('复制 RSS 链接'),value:rssUrl}])
 ];
 let active=true;
 onMount(()=>{
  async function checkFolder(){
   try{
    const directories=[path];
    let count=0;
    for(const directory of directories){
     const entries=await api<Entry[]>('list_entries',{path:directory});
     if(!active)return;
     for(const entry of entries){
      if(entry.symlink||connected&&entry.name.startsWith('.'))continue;
      if(entry.directory)directories.push(entry.path);
      else if(connected?/\.md$/i.test(entry.name):isMarkdown(entry.name)){
       count++;
       if(articles.length<3)articles=[...articles,entry.name.replace(/\.[^.]+$/,'')];
      }
     }
    }
    if(!active)return;
    if(!count&&!existing){
     error=$t('此文件夹没有可发布的 Markdown 文件。');
     return;
    }
    markdownCount=count;
   }catch(cause){
    if(active)error=$t(String(cause));
   }
  }
  void checkFolder();
  return ()=>{active=false};
 });

 async function publish(){
  if(!canPublish)return;
  controller=new AbortController();
  progress=connected&&!existing?{phase:'checking',count:0}:{phase:'saving'};
  const start=Date.now();
  elapsed=0;
  timer=setInterval(()=>elapsed=Math.floor((Date.now()-start)/1000),1000);
  uploading=true;
  error='';
  try{
   if(!connected&&!existing)await new Promise(resolve=>setTimeout(resolve,900));
   if(!active)return;
   access=protectedSite?passwords.map(({note,password,token})=>({
    note:note.trim(),token:password?(connected?newSecret():crypto.randomUUID()):token
   })):[];
   const settings={...(privateFolders.length?{syncFolders}:{}),title:title.trim(),subtitle:subtitle.trim(),theme:website?theme:null,protectedSite,recommend,category:recommend?category:undefined,avatar,access};
   const savedCode=connected?await onPublish(path,settings,passwords.map(p=>p.password),{
    signal:controller.signal,report:state=>{if(active)progress=state}
   }):await onPublish(path,settings);
   passwords=[];
   if(background)onNotify(settings.title+' · '+$t(existing?'修改已保存':'发布完成'));
   else if(existing)onClose();
   else code=savedCode;
  }catch(cause){
   if(controller.signal.aborted)return;
   const message=$t(cause instanceof Error?cause.message:String(cause));
   if(background)onNotify(title+' · '+message);
   else if(active)error=message;
  }finally{
   clearInterval(timer);
   uploading=false;
  }
 }

 async function syncNow(id:string){
  if(!onSync||syncing||uploading)return;
  syncing=true;
  error='';
  try{await onSync(id)}
  catch(cause){
   const message=$t(cause instanceof Error?cause.message:String(cause));
   if(active)error=message;
   else onNotify(message);
  }finally{syncing=false}
 }

 async function openSite(url:string){
  error='';
  try{await api('open_external_link',{url})}
  catch(cause){error=$t(String(cause))}
 }

 async function copy(value:string){
  copied='';
  try{
   await copyText(value);
   copied=value;
   error='';
  }catch(cause){
   error=$t('复制失败：{value0}',{value0:$t(String(cause))});
  }
 }
</script>

{#snippet linkButton(value:string,label:string,glyph:string,action:'copy'|'open'|'sync'='copy')}
 {@const isCopied=action==='copy'&&copied===value}
 {@const busy=action==='sync'&&syncing}
 {@const hint=busy?$t('正在同步'):isCopied?$t('已复制'):label}
 <Tooltip.Provider delayDuration={0}>
  <Tooltip.Root disableCloseOnTriggerClick disableHoverableContent>
   <Tooltip.Trigger type="button" class="icon-button" aria-label={hint} aria-busy={busy} disabled={busy||action==='sync'&&uploading}
    onclick={()=>action==='sync'?syncNow(value):action==='open'?openSite(value):copy(value)}>
    {@html icon(isCopied?'check':glyph)}
   </Tooltip.Trigger>
   <Tooltip.Portal>
    <Tooltip.Content class="publish-copy-tip" side="top" sideOffset={5} collisionPadding={8}>{hint}</Tooltip.Content>
   </Tooltip.Portal>
  </Tooltip.Root>
 </Tooltip.Provider>
{/snippet}

{#snippet linkUses(isSite:boolean)}
 {@const hint=isSite?$t('网站链接用途'):$t('RSS 链接用途')}
 {@const uses=[
  ...(isSite?[
   {mark:icon('share'),text:protectedSite?$t('把网站链接和密码发给朋友，朋友输入密码后即可访问。'):$t('复制网站链接，发给朋友。')},
   {mark:icon('globe'),text:$t('在浏览器中打开网站，阅读文章。')}
  ]:[{mark:icon('rss'),text:$t('在 RSS 阅读器中添加订阅，粘贴这条链接。')}]),
  {mark:logo,text:$t('在 SAG Wiki 的「发现」中打开「订阅信息」，粘贴链接，点击「查看内容」后订阅。')}
 ]}
 <Popover.Root>
  <Popover.Trigger type="button" class="publish-uses" aria-label={hint}>
   {#each uses as use}{@html use.mark}{/each}
  </Popover.Trigger>
  <Popover.Portal>
   <Popover.Content class="publish-uses-detail" aria-label={hint} side="top" align="start" sideOffset={6} collisionPadding={10}>
    {#each uses as use}
     <div class="use-row">{@html use.mark}<span>{use.text}</span></div>
    {/each}
    {#if !isSite&&protectedSite}
     <div class="use-row">{@html icon('lock')}<span>{$t('任何人都能用完整链接直接订阅，无需输入密码。请勿公开转发。')}</span></div>
    {/if}
   </Popover.Content>
  </Popover.Portal>
 </Popover.Root>
{/snippet}

{#if confirmFolder}
 <Modal label={$t('打开源文件夹')} onClose={()=>confirmFolder=false}>
  <div class="dialog-head"><h2>{$t('打开源文件夹')}</h2></div>
  <div class="dialog-body"><p>{$t('离开后将放弃未保存的发布设置。')}</p></div>
  <div class="dialog-footer">
   <Button.Root class="outline" onclick={()=>confirmFolder=false}>{$t('返回')}</Button.Root>
   <Button.Root class="primary" onclick={()=>onOpenFolder?.(path)}>{$t('打开源文件夹')}</Button.Root>
  </div>
 </Modal>
{:else if existing&&confirming}
 <CancelShareDialog title={$t('取消发布')} name={existing.title}
  siteUrl={existing.theme===null?'':publicationSiteUrl(existing.code)}
  rssUrl={publicationRssUrl(existing.code)} onClose={()=>confirming=false} onConfirm={async()=>{
   if(uploading)return;
   uploading=true;
   try{await onUnpublish(existing.id)}catch(cause){error=String(cause);confirming=false}finally{uploading=false}
  }}/>
{:else}
<Modal label={dialogTitle} class={`publish-dialog${website&&!code?' with-site':''}`} onClose={()=>{if(!uploading)onClose()}}>
 <div class="dialog-head">
  <div>
   <h2 aria-live="polite">{dialogTitle}</h2>
   {#if existing&&!connected}<p class="update-note">{$t('仅模拟发布，不上传文件或保存密码。')}</p>
   {:else if !code}<p class="update-note">{$t('每小时自动同步 Markdown 文件的新增、修改和删除。')}</p>{/if}
  </div>
  <Button.Root class="icon-button" aria-label={$t('关闭')} disabled={uploading} onclick={onClose}>{@html icon('close')}</Button.Root>
 </div>
 <div class="publish-body">
  <div class="publish-settings">
   <div class="publish-folder">
    {#snippet channelIcon()}
     {#if avatar.startsWith('data:image/')}<img src={avatar} alt=""/>
     {:else if avatar}{avatar}
     {:else}{@html icon('folder')}{/if}
    {/snippet}
    {#if code}
     <div class="avatar" aria-hidden="true">{@render channelIcon()}</div>
    {:else}
     <input type="file" hidden accept="image/png,image/jpeg,image/webp" bind:this={filePicker} onchange={chooseImage}/>
     <Popover.Root bind:open={iconOpen}>
      <Popover.Trigger type="button" class="avatar" disabled={uploading||readingIcon} aria-label={$t('更换图标')} title={$t('更换图标')}>
       {@render channelIcon()}
      </Popover.Trigger>
      <Popover.Portal>
       <Popover.Content class="publish-icon-menu" aria-label={$t('更换图标')} align="start" sideOffset={6} collisionPadding={10}>
        <div class="icon-actions">
         <button type="button" onclick={()=>{iconOpen=false;filePicker.click()}}>{@html icon('image')}{$t('上传图片')}</button>
         {#if avatar}
          <button type="button" onclick={()=>{avatar='';avatarError='';iconOpen=false}}>{@html icon('refresh')}{$t('恢复默认')}</button>
         {/if}
        </div>
        <div class="emoji-groups" role="group" aria-label={$t('选择 Emoji')}>
         {#each channelEmojis as group}
          <button type="button" title={$t(group.label)} aria-label={$t(group.label)} aria-pressed={group===emojiGroup} onclick={()=>emojiGroup=group}>{@html icon(group.glyph)}</button>
         {/each}
        </div>
        {#key emojiGroup}
         <div class="publish-emojis" role="group" aria-label={$t(emojiGroup.label)}>
          {#each emojiGroup.items as emoji}
           <button type="button" aria-pressed={avatar===emoji} onclick={()=>{avatar=emoji;avatarError='';iconOpen=false}}>{emoji}</button>
          {/each}
         </div>
        {/key}
       </Popover.Content>
      </Popover.Portal>
     </Popover.Root>
    {/if}
    <div class="folder-meta">
     {#if existing&&onOpenFolder}
      <Tooltip.Provider delayDuration={200}>
       <Tooltip.Root>
        <Tooltip.Trigger type="button" class="source-folder" aria-label={$t('打开源文件夹')+' · '+basename(path)}
         disabled={uploading||readingIcon} onclick={goToFolder}>
         <strong>{basename(path)}</strong>{@html icon('chevron')}
        </Tooltip.Trigger>
        <Tooltip.Portal>
         <Tooltip.Content class="publish-copy-tip folder-tip" side="top" sideOffset={5} collisionPadding={8}>{$t('打开源文件夹')}<br/>{path}</Tooltip.Content>
        </Tooltip.Portal>
       </Tooltip.Root>
      </Tooltip.Provider>
     {:else}
      <strong>{code?title.trim():basename(path)}</strong>
     {/if}
     {#if markdownCount}<span class="publish-count">{$t(markdownCount===1?'1 篇文档':'{value0} 篇文档',{value0:markdownCount})}</span>{/if}
    </div>
    {#if existing&&(connected&&onSync||existing.theme!==null||!existing.protectedSite)}
     <div class="published-links">
      {#if connected&&onSync}{@render linkButton(existing.id,$t('立即同步'),'refresh','sync')}{/if}
      {#if existing.theme!==null}
       {@const url=publicationSiteUrl(existing.code)}
       {@render linkButton(url,$t('复制网站链接'),'globe')}
       {@render linkButton(url,$t('在默认浏览器中打开'),'externalLink','open')}
      {/if}
      {#if !existing.protectedSite}{@render linkButton(publicationRssUrl(existing.code),$t('复制 RSS 链接'),'rss')}{/if}
     </div>
    {/if}
   </div>
   {#if !code}
    {#if avatarError}<p class="publish-error" role="alert">{avatarError}</p>{/if}
    <div class="field">
     <label for="publish-title">{$t('标题')}</label>
     <Input id="publish-title" bind:value={title} required disabled={uploading}/>
    </div>
    <div class="field">
     <label for="publish-subtitle">{$t('副标题（选填）')}</label>
     <Input id="publish-subtitle" bind:value={subtitle} disabled={uploading}/>
    </div>
    <fieldset class="field" disabled={uploading}>
     <legend>{$t('发布方式')}</legend>
     <div class="choices">
      <button type="button" aria-pressed={website} onclick={()=>website=true}>{@html icon('globe')}{$t('网站 + RSS')}</button>
      <button type="button" aria-pressed={!website} onclick={()=>website=false}>{@html icon('rss')}{$t('仅 RSS')}</button>
     </div>
    </fieldset>
    {#each privateFolders as folder}
     {@const label=$t('允许发布同步文件夹「{value0}」',{value0:folder.name})}
     <div class="switch-row">
      <span title={folder.path}>{@html icon('refresh')}{label}</span>
      <Switch {label} checked={syncFolders.includes(folder.sid)} disabled={uploading}
       onCheckedChange={allow=>syncFolders=allow?[...syncFolders,folder.sid]:syncFolders.filter(s=>s!==folder.sid)}/>
     </div>
    {/each}
    <div class="protection">
     <div class="switch-row">
      <span>
       {@html icon('lock')}{$t('密码保护')}
       <Tooltip.Provider delayDuration={200}>
        <Tooltip.Root bind:open={passwordHelpOpen} disableCloseOnTriggerClick>
         <Tooltip.Trigger type="button" class="setting-help" disabled={uploading} aria-label={$t('如何使用密码保护')} onclick={()=>passwordHelpOpen=true}>{@html icon('help')}</Tooltip.Trigger>
         <Tooltip.Portal>
          <Tooltip.Content class="setting-tip" side="top" sideOffset={6} collisionPadding={12}>
           <p>{$t('可为每位朋友单独设置密码，用备注区分。')}</p>
           {#if website}<p>{$t('把网站链接和密码发给朋友，朋友输入密码后即可访问。')}</p>{/if}
           <p>{$t('每个密码对应一条专属 RSS 链接，格式如下。')}</p>
           <code class="rss-example">{publicationRssUrl('ABCD2345EFGH')}<strong>?token=&lt;{$t('随机只读令牌')}&gt;</strong></code>
           <p>{$t('任何人都能用完整链接直接订阅，无需输入密码。请勿公开转发。')}</p>
          </Tooltip.Content>
         </Tooltip.Portal>
        </Tooltip.Root>
       </Tooltip.Provider>
      </span>
      <Switch label={$t('密码保护')} bind:checked={protectedSite} disabled={uploading}/>
     </div>
     {#if protectedSite}
      {#if existing?.protectedSite&&!existing.access}
       <p class="update-note">{$t('旧版预览未保存密码设置，请重新设置。')}</p>
      {/if}
      {#each passwords as entry,i}
       <div class="password-row">
        <Input aria-label={$t('备注（选填）')+' '+(i+1)} placeholder={$t('备注（选填）')} bind:value={entry.note} disabled={uploading}/>
        <Input type="password" autocomplete="new-password" aria-label={$t('访问密码')+' '+(i+1)} placeholder={$t(entry.token?'留空保留原密码':'访问密码')} bind:value={entry.password} disabled={uploading} required={!entry.token}/>
        {#if existing&&entry.token}
         {@render linkButton(publicationRssUrl(existing.code)+'?token='+entry.token,$t('复制 RSS 链接')+' '+(i+1),'rss')}
        {/if}
        {#if passwords.length>1}
         <Button.Root class="icon-button" aria-label={$t('移除')+' '+(i+1)} disabled={uploading} onclick={()=>passwords=passwords.filter((_,index)=>index!==i)}>{@html icon('close')}</Button.Root>
        {/if}
       </div>
      {/each}
      {#if duplicate}<p class="publish-error" role="alert">{$t('密码不能重复')}</p>{/if}
      <button class="add-password" type="button" disabled={uploading} onclick={()=>passwords=[...passwords,{note:'',password:'',token:''}]}>{@html icon('plus')}{$t('添加密码')}</button>
     {/if}
     <div class="recommendation" class:unavailable={protectedSite}>
      <div class="switch-row">
       <span>
        {@html icon('star')}{$t('推荐到首页')}
        <Tooltip.Provider delayDuration={200}>
         <Tooltip.Root bind:open={recommendHelpOpen} disableCloseOnTriggerClick>
          <Tooltip.Trigger type="button" class="setting-help" disabled={uploading} aria-label={$t('推荐到首页说明')} onclick={()=>recommendHelpOpen=true}>{@html icon('help')}</Tooltip.Trigger>
          <Tooltip.Portal>
           <Tooltip.Content class="setting-tip" side="top" sideOffset={6} collisionPadding={12}>
            {$t(protectedSite?'已开启密码保护，无法推荐。':'通过 AI 审核后，所有人都能查看和订阅。')}
           </Tooltip.Content>
          </Tooltip.Portal>
         </Tooltip.Root>
        </Tooltip.Provider>
       </span>
       <Switch label={$t('推荐到首页')} bind:checked={recommend} disabled={protectedSite||uploading}/>
      </div>
      {#if recommend}
       <div class="category-row">
        <span>{$t('网站分类')}</span>
        {#if categoryError}
         <span role="alert">{$t('分类加载失败')} <button type="button" onclick={loadCategories}>{$t('重试')}</button></span>
        {:else}
         <Select label={$t('网站分类')} bind:value={category} disabled={uploading||loadingCategories}
          placeholder={$t(loadingCategories?'正在加载…':'请选择分类')}
          items={categories.map(item=>({value:item.value,label:$t(item.label)}))}/>
        {/if}
       </div>
      {/if}
     </div>
    </div>
   {:else}
    {#each results as item}
     <div class="publish-result">
      <div class="result-label"><span>{item.label}</span>{@render linkUses(item.value===siteUrl)}</div>
      <div class="publish-value">
       <code aria-label={item.label}>{item.value}</code>
       {#if item.value===siteUrl}
        {@render linkButton(siteUrl,$t('在默认浏览器中打开'),'externalLink','open')}
       {/if}
       {@render linkButton(item.value,item.action,'copy')}
      </div>
     </div>
    {/each}
   {/if}
   {#if !existing&&!code&&!uploading&&!markdownCount&&!error}
    <div class="publish-status" role="status">
     <p>{$t('正在检查 Markdown 文件…')}</p>
     <progress aria-hidden="true"></progress>
    </div>
   {/if}
  </div>
  {#if website&&!code}
   <div class="theme-preview">
    <fieldset class="field" disabled={uploading}>
     <legend>{$t('网站主题')}</legend>
     <div class="choices">
      {#each themes as item}
       <button type="button" aria-pressed={theme===item.id} onclick={()=>theme=item.id}>{@html icon(item.icon)}{$t(item.label)}</button>
      {/each}
     </div>
    </fieldset>
    <SitePreview {theme} title={title.trim()||basename(path)} subtitle={subtitle.trim()} {articles} {avatar}/>
   </div>
  {/if}
 </div>
 {#if error}<p class="publish-error submit-error" role="alert">{error}</p>{/if}
 <div class="dialog-footer">
  {#if uploading}
   <div class="transfer">
    <div class="transfer-label">
     <span role="status">{phaseLabel}</span>
     {#if elapsed>0}<time>{Math.floor(elapsed/60)}:{String(elapsed%60).padStart(2,'0')}</time>{/if}
     {#if progress.phase==='checking'}{progress.count} / {Math.max(markdownCount,progress.count)}
     {:else if progress.phase==='uploading'&&progress.percent!==undefined}{progress.percent}%
     {:else if progress.phase==='retrying'}{progress.attempt} / 2{/if}
    </div>
    {#if percent!==undefined}
     <progress aria-label={phaseLabel} max="100" value={percent}></progress>
    {:else}
     <progress aria-label={phaseLabel}></progress>
    {/if}
   </div>
   {#if progress.phase==='checking'}
    <Button.Root class="outline" onclick={()=>controller.abort()}>{$t('取消')}</Button.Root>
   {:else if connected}
    <Button.Root class="outline" onclick={()=>{background=true;onClose()}}>{$t('后台运行')}</Button.Root>
   {/if}
  {:else}
  {#if existing}
   <Button.Root class="unpublish" disabled={uploading||syncing} onclick={()=>confirming=true}>{$t('取消发布')}</Button.Root>
  {:else}
   <p class="publish-policy">{$t(connected?(code&&publicationOrigin===localPublicationOrigin?'本机测试链接仅在这台电脑上可用。':'发布此文件夹及子文件夹中的 Markdown 文档和正文图片。'):(code?'链接仅供演示，暂不支持访问或订阅。':'仅模拟发布，不上传文件或保存密码。'))}</p>
  {/if}
  {#if code}
   <Button.Root class="primary" onclick={onDone}>{$t('完成')}</Button.Root>
  {:else}
   <Button.Root class="outline" disabled={uploading} onclick={onClose}>{$t(error?'关闭':'取消')}</Button.Root>
   <Button.Root class="primary" disabled={!canPublish} onclick={publish}>{$t(existing?'保存修改':'确认发布')}</Button.Root>
  {/if}
  {/if}
 </div>
</Modal>
{/if}

<style>
 :global(.dialog-panel.publish-dialog){width:min(510px,calc(100vw - 32px));max-height:calc(100dvh - 40px);display:flex;flex-direction:column;overflow:hidden}
 :global(.dialog-panel.publish-dialog.with-site){width:min(830px,calc(100vw - 32px))}
 .dialog-head,.dialog-footer{flex:none}
 .dialog-head{align-items:flex-start}
 .update-note{margin:5px 0 0;color:var(--color-secondary);font-size:13px;line-height:1.55}
 .publish-body{display:grid;grid-template-columns:minmax(0,1fr);gap:24px;padding:6px 22px 22px;overflow:auto;font-size:var(--text-ui)}
 :global(.with-site) .publish-body{grid-template-columns:minmax(0,.88fr) minmax(0,1.12fr)}
 .publish-settings,.theme-preview{display:grid;grid-template-columns:minmax(0,1fr);align-content:start;gap:15px}
 .theme-preview{border-left:1px solid var(--color-rule);padding-left:24px}
 .publish-folder,.switch-row,.switch-row span,.add-password,.password-row{display:flex;align-items:center;gap:8px}
 .publish-folder{gap:12px}
 .published-links{display:flex;align-items:center;margin-left:auto}
 .published-links :global(.icon-button),.password-row :global(.icon-button){width:30px;height:30px;flex:none;color:var(--color-secondary)}
 .published-links :global(svg){width:16px;height:16px}
 @keyframes syncing{to{transform:rotate(360deg)}}
 @media(prefers-reduced-motion:no-preference){
  .published-links :global([aria-busy=true] svg){animation:syncing 1s linear infinite}
 }
 :global(.publish-copy-tip){z-index:90;padding:4px 8px;border-radius:6px;background:var(--color-ink);color:var(--color-paper);font-size:12px;line-height:1.5;white-space:nowrap}
 .dialog-footer :global(.unpublish){margin-right:auto;color:var(--color-danger);padding-inline:6px}
 .publish-folder :global(.avatar){display:grid;place-items:center;flex:none;width:48px;height:48px;padding:0;border:1px solid var(--color-rule);border-radius:12px;background:var(--color-panel);overflow:hidden;font-size:27px}
 .publish-folder :global(button.avatar:is(:hover,[data-state=open])){cursor:pointer;background:var(--color-selected);border-color:var(--color-muted)}
 .publish-folder img{width:100%;height:100%;object-fit:cover}
 .publish-folder :global(.avatar svg){width:23px;height:23px;color:var(--color-secondary)}
 .folder-meta{display:grid;gap:2px;min-width:0}
 .folder-meta :global(.source-folder){display:flex;align-items:center;gap:3px;justify-self:start;min-width:0;max-width:100%;padding:0;border:0;background:none;color:inherit;font:inherit;cursor:pointer}
 .folder-meta :global(.source-folder svg){width:14px;height:14px;flex:none;color:var(--color-secondary)}
 .folder-meta :global(.source-folder strong){overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
 .folder-meta :global(.source-folder:enabled:hover strong){text-decoration:underline;text-underline-offset:3px}
 :global(.publish-copy-tip.folder-tip){max-width:min(420px,calc(100vw - 24px));white-space:normal;overflow-wrap:anywhere}
 .folder-meta strong{overflow-wrap:anywhere;font-weight:600}
 :global(.publish-icon-menu){z-index:90;padding:6px;border:1px solid var(--color-rule);background:var(--color-paper);border-radius:12px;box-shadow:0 6px 24px #0002}
 .icon-actions{display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;margin-bottom:5px;padding-bottom:5px;border-bottom:1px solid var(--color-rule)}
 .icon-actions button,.emoji-groups button,.publish-emojis button{display:flex;align-items:center;border:0;background:none;border-radius:6px}
 .icon-actions button{padding:6px 8px;gap:6px;color:var(--color-ink);font-size:13px}
 .icon-actions button+button,.icon-actions :global(svg){color:var(--color-secondary)}
 .icon-actions :global(svg){width:15px;height:15px}
 .emoji-groups,.publish-emojis{display:grid;grid-template-columns:repeat(8,minmax(0,1fr));width:min(280px,calc(100vw - 40px))}
 .emoji-groups{margin-bottom:5px}
 .emoji-groups button,.publish-emojis button{justify-content:center;padding:0}
 .emoji-groups button{height:30px;color:var(--color-secondary)}
 .emoji-groups :global(svg){width:16px;height:16px}
 .emoji-groups button[aria-pressed=true]{color:var(--color-ink)}
 .publish-emojis{max-height:min(204px,calc(100dvh - 130px));overflow-y:auto;overscroll-behavior:contain;scrollbar-width:thin}
 .publish-emojis button{height:34px;font-size:20px}
 .icon-actions button:hover,.emoji-groups button:is(:hover,[aria-pressed=true]),.publish-emojis button:is(:hover,[aria-pressed=true]){background:var(--color-selected)}
 .publish-count,.publish-policy,.publish-status{color:var(--color-secondary);font-size:13px}
 .publish-count{flex:none}
 .publish-policy{margin:0 auto 0 0;line-height:1.5}
 .dialog-footer{align-items:center}
 .dialog-footer :global(button){flex:none}
 .field{display:grid;gap:6px;margin:0;padding:0;border:0;min-width:0}
 legend,label,.switch-row span{font-weight:550;padding:0}
 legend{margin-bottom:6px}
 .publish-settings :global(.ui-input){width:100%;height:36px;padding:6px 10px;border:1px solid var(--color-rule);border-radius:7px;background:var(--color-paper)}
 .choices{display:flex;border-radius:9px;background:var(--color-selected);padding:3px;gap:2px}
 .choices button,.add-password{display:flex;align-items:center;justify-content:center;gap:6px;border:0;background:none;color:var(--color-secondary);font-size:13px;line-height:1.35}
 .choices button{flex:1;min-width:0;padding:6px 3px;border-radius:7px;min-height:31px}
 .choices button[aria-pressed=true]{color:var(--color-ink);font-weight:600;background:var(--color-paper);box-shadow:0 1px 4px #00000018}
 .choices button:not([aria-pressed=true]):hover,.add-password:hover{color:var(--color-ink)}
 .choices :global(svg),.protection :global(svg){width:15px;height:15px;flex:none}
 .protection{display:grid;gap:10px;border-top:1px solid var(--color-rule);padding-top:14px}
 .category-row{display:flex;align-items:center;justify-content:space-between;gap:10px;margin-top:10px;padding-left:23px}
 .category-row :global(.ui-select){width:58%;height:34px;background:var(--color-paper)}
 .category-row button{border:0;background:none;color:var(--color-ink);text-decoration:underline;cursor:pointer}
 .recommendation.unavailable{color:var(--color-secondary)}
 .switch-row{justify-content:space-between;min-height:24px}
 .switch-row :global(svg){color:var(--color-secondary)}
 .switch-row :global(.setting-help){display:grid;place-items:center;width:22px;height:22px;margin-left:-5px;padding:0;border:0;border-radius:5px;background:transparent;cursor:help}
 .switch-row :global(.setting-help:is(:hover,:focus-visible)){background:var(--color-hover)}
 :global(.setting-tip){z-index:90;width:min(336px,calc(100vw - 32px));padding:12px 14px;border:1px solid var(--color-rule);border-radius:10px;background:var(--color-paper);color:var(--color-ink);font-size:13px;line-height:1.55;box-shadow:0 4px 18px #0002}
 :global(.setting-tip) p{margin:0}
 :global(.setting-tip) p+p{margin-top:7px}
 .rss-example{display:block;margin:7px 0;padding:6px 8px;background:var(--color-hover);border-radius:6px;font-size:12px;color:var(--color-secondary);overflow-wrap:anywhere}
 .rss-example strong{display:block;color:var(--color-ink)}
 .password-row :global(input:first-child){width:34%;flex:none}
 .add-password{padding:0;justify-self:start}
 .publish-result{display:grid;gap:6px;font-size:var(--text-ui);font-weight:500;overflow-wrap:anywhere}
 .result-label{display:flex;align-items:center;gap:6px}
 :global(.publish-uses){display:inline-flex;align-items:center;flex:none;gap:8px;height:24px;padding:0 6px;color:var(--color-secondary);background:transparent;border:0;border-radius:6px;cursor:pointer}
 :global(.publish-uses:hover),:global(.publish-uses[data-state=open]){background:var(--color-hover);color:var(--color-ink)}
 :global(.publish-uses-detail){z-index:90;display:grid;gap:10px;width:300px;max-width:calc(100vw - 24px);padding:14px;border:1px solid var(--color-rule);background:var(--color-paper);color:var(--color-ink);border-radius:12px;box-shadow:0 6px 24px #0002;font-size:13px;line-height:1.55}
 .use-row{display:flex;align-items:flex-start;gap:10px}
 .use-row :global(.icon),.use-row :global(.brand-mark){margin-top:2px;color:var(--color-secondary)}
 :global(.publish-uses .icon),.use-row :global(.icon){width:15px;height:15px;flex:none}
 :global(.publish-uses .brand-mark),.use-row :global(.brand-mark){width:17px;height:17px;mix-blend-mode:multiply}
 :global([data-theme=dark] .publish-uses .brand-mark),:global([data-theme=dark]) .use-row :global(.brand-mark){filter:invert(1);mix-blend-mode:screen}
 .publish-value{display:flex;align-items:center;justify-content:space-between;gap:8px;padding:6px 8px 6px 12px;border:1px solid var(--color-rule);border-radius:8px}
 .publish-value code{flex:1;min-width:0;font:400 13px/1.5 var(--font-mono);overflow-wrap:anywhere;user-select:all}
 .publish-value :global(button){flex:none}
 .transfer{flex:1;min-width:0;margin-right:8px;font-size:13px;color:var(--color-secondary)}
 .transfer-label{display:flex;justify-content:space-between;gap:8px;font-variant-numeric:tabular-nums}
 .transfer-label span{margin-right:auto;color:var(--color-ink);font-weight:500}
 progress{display:block;width:100%;height:6px;margin-top:8px;accent-color:var(--color-accent)}
 .transfer progress{appearance:none;overflow:hidden;border:0;border-radius:4px;background:var(--color-rule)}
 .transfer progress::-webkit-progress-bar{background:transparent}
 .transfer progress::-webkit-progress-value{background:var(--color-accent);border-radius:4px;transition:width .16s ease-out}
 .transfer progress:indeterminate{background:linear-gradient(var(--color-accent) 0 0) no-repeat 50%/35% 100%,var(--color-rule);animation:publishing 1.15s ease-in-out infinite alternate}
 @keyframes publishing{from{background-position:0%}to{background-position:100%}}
 @media(prefers-reduced-motion:reduce){
  .transfer progress:indeterminate{animation:none}
  .transfer progress::-webkit-progress-value{transition:none}
 }
 .submit-error{margin:0 22px 14px;overflow-wrap:anywhere;font-size:13px}
 .publish-error{color:var(--color-danger)}
 @media(max-width:740px){
  :global(.dialog-panel.publish-dialog.with-site){width:min(510px,calc(100vw - 32px))}
  :global(.with-site) .publish-body{grid-template-columns:minmax(0,1fr)}
  .theme-preview{padding:0;border:0}
  .dialog-footer{flex-wrap:wrap}
  .publish-policy{width:100%}
 }
 @media(max-width:390px){.choices :global(svg){display:none}}
</style>
