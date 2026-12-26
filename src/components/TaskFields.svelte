<script lang="ts">
 import {t,language} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {api} from '../lib/api';
 import {web} from '../lib/web-connection';
 import {basename,dirname,inside,normalizeScope,displayPath} from '../lib/domain';
 import {taskTools,type WritingTask,type Frequency} from '../lib/scheduled-tasks';
 import type {Root,Entry,Settings} from '../lib/types';
 import Modal from './ui/Modal.svelte';
 import Tree from './Tree.svelte';
 import NewFolder from './NewFolder.svelte';
 export let task:WritingTask;
 export let roots:Root[];
 export let cache:Record<string,Entry[]>={};
 export let webLibrary='';
 export let onAdd:(()=>void)|undefined=undefined;
 export let settings:Settings|null=null;
 export let hidden=false,inline=false,keepSchedule=false,keepRange=false;
 let screen:'source'|'dest'|'tools'|null=null;
 let selection:string[]=[],expanded=new Set<string>(),parent='',error='';
 let selected:Record<string,string[]>={};
 const canCreate=(path:string)=>!web||!!webLibrary&&inside(path,webLibrary);
 export function renameFolder(remap:(path:string)=>string){
  selection=selection.map(remap);
  expanded=new Set([...expanded].map(remap));
 }
 $:label=screen==='source'?$t('选择资料文件夹'):screen==='dest'?$t('选择保存位置'):$t('可用工具');
 $:labels=taskTools(task,$t('读取网页'));
 $:profile=settings?.model_profiles?.[task.model||settings.answer.model];
 const local='builtin:local';
 $:groups=[
  {id:local,name:$t('内置工具'),tools:profile?.sag2_enabled===false||profile?.mcp_tools?.[local]&&!profile.mcp_tools[local].includes('fetch')?[]:['fetch'],confirm:false},
  ...(settings?.mcp_servers??[]).filter(s=>profile?.mcp_servers.includes(s.id)).map(s=>({
   id:s.id,name:s.name,confirm:s.require_confirmation,
   tools:profile?.mcp_tools?.[s.id]??s.tools?.map(t=>t.name)??[]
  }))
 ];
 function chooseTools(){
  selected=structuredClone(task.tools??{});error='';screen='tools'
 }
 function updateTool(id:string,name:string,checked:boolean){
  const values=selected[id]??[];
  selected[id]=checked?[...values,name]:values.filter(v=>v!==name);
  if(!selected[id].length){delete selected[id];selected={...selected}}
 }
 $:weekdays=Array.from({length:7},(_,i)=>new Date(2024,0,i+1).toLocaleDateString($language,{weekday:'short'}));
 $:months=Array.from({length:12},(_,i)=>new Date(2000,i,1).toLocaleDateString($language,{month:'short'}));
 const minutes=Array.from({length:60},(_,i)=>String(i).padStart(2,'0'));
 const monthDays=(month=1)=>new Date(2000,month,0).getDate();
 function changeFrequency(frequency:Frequency){
  const calendar=frequency==='monthly'||frequency==='yearly';
  const day=calendar&&(task.frequency==='monthly'||task.frequency==='yearly')?task.day:calendar||frequency==='weekly'?1:0;
  task={...task,frequency,day,month:frequency==='yearly'?1:undefined,time:task.time||'09:00'};
 }
 function changeMonth(month:number){
  task={...task,month,day:Math.min(task.day,monthDays(month))};
 }
 async function load(path:string){
  const entries=await api<Entry[]>('list_entries',{path});
  cache={...cache,[path]:entries.filter(e=>!e.symlink)};
  expanded=new Set([...expanded,path])
 }
 async function toggle(path:string){
  if(expanded.has(path)){expanded=new Set([...expanded].filter(v=>v!==path));return}
  try{await load(path)}catch(e){error=$t(String(e))}
 }
 async function choose(mode:'source'|'dest'){
  screen=mode;error='';expanded=new Set();
  selection=mode==='source'?[...task.sources]:task.output?[task.output]:[];
  const ancestors=new Set<string>();
  for(const path of selection){
   const root=roots.find(r=>inside(path,r.path));
   if(!root)continue;
   let p=path;
   while(p!==root.path&&dirname(p)!==p){p=dirname(p);ancestors.add(p)}
  }
  try{await Promise.all([...ancestors].filter(Boolean).map(load))}catch(e){error=$t(String(e))}
 }
 function check(path:string){
  if(screen==='dest'){selection=[path];return}
  selection=selection.some(v=>inside(path,v))?selection.filter(v=>!inside(path,v)):normalizeScope([...selection,path])
 }
 async function created(path:string){
  const dir=parent;parent='';
  try{await load(dir);selection=screen==='dest'?[path]:normalizeScope([...selection,path])}
  catch(e){error=$t(String(e))}
 }
 function confirmFolders(){
  if(screen==='source')task.sources=selection;
  else task.output=selection[0];
  screen=null;error=''
 }
</script>
<div class="task-fields" class:inline>
    <div class="setting">
     <h2>{@html icon('folder')}{$t('资料文件夹')}</h2>
     <button class="picker" title={task.sources.map(displayPath).join(' · ')} on:click={()=>choose('source')}><span>{task.sources.map(basename).join('、')||$t('选择文件夹')}</span>{@html icon('chevron')}</button>
    </div>
    {#if task.sources.length}
    <div class="setting">
     <h2>{@html icon('bulletList')}{$t('文件范围')}</h2>
     <select value={task.range} on:change={e=>{task.range=e.currentTarget.value as WritingTask['range'];keepRange=true}} aria-label={$t('文件范围')}><option value="changes">{$t('上次运行后新增或修改的文件')}</option><option value="week">{$t('最近 7 天更新的文件')}</option><option value="all">{$t('全部文件')}</option></select>
     {#if !inline&&task.range==='changes'&&!task.id}<small>{$t('首次运行会处理所选文件夹中全部已索引的文件。')}</small>{/if}
    </div>
    {/if}
    {#if !web}
    <div class="setting">
     <h2>{@html icon('plug')}{$t('可用工具')}</h2>
     <button class="picker" on:click={chooseTools} title={labels.join(' · ')}><span>{labels.join('、')||$t('选择工具（可选）')}</span>{@html icon('chevron')}</button>
    </div>
    {/if}
    <div class="setting">
     <h2>{@html icon('clock')}{$t('执行时间')}</h2>
     <div class="timing" on:change={()=>keepSchedule=true} class:yearly={task.frequency==='yearly'}>
      <select value={task.frequency} aria-label={$t('执行频率')} on:change={e=>changeFrequency(e.currentTarget.value as Frequency)}>
       <option value="hourly">{$t('每小时')}</option>
       <option value="daily">{$t('每天')}</option>
       <option value="weekly">{$t('每周')}</option>
       <option value="monthly">{$t('每月')}</option>
       <option value="yearly">{$t('每年')}</option>
      </select>
      {#if task.frequency==='hourly'}
       <select aria-label={$t('分钟')} value={task.time.slice(3)} on:change={e=>task.time=task.time.slice(0,3)+e.currentTarget.value}>
        {#each minutes as minute}<option value={minute}>{$t('{value0} 分',{value0:minute})}</option>{/each}
       </select>
      {:else}
       {#if task.frequency==='weekly'}
        <select aria-label={$t('星期')} value={task.day} on:change={e=>task.day=Number(e.currentTarget.value)}>
         {#each weekdays as weekday,i}<option value={i+1}>{weekday}</option>{/each}
        </select>
       {:else if task.frequency==='monthly'||task.frequency==='yearly'}
        {#if task.frequency==='yearly'}
         <select aria-label={$t('月份')} value={task.month} on:change={e=>changeMonth(Number(e.currentTarget.value))}>
          {#each months as month,i}<option value={i+1}>{month}</option>{/each}
         </select>
        {/if}
        <select aria-label={$t('日期')} value={task.day} on:change={e=>task.day=Number(e.currentTarget.value)}>
         {#each Array(monthDays(task.month)) as _,i}<option value={i+1}>{$t('{value0} 日',{value0:i+1})}</option>{/each}
        </select>
       {/if}
       <input type="time" bind:value={task.time} aria-label={$t('执行时间')}/>
      {/if}
     </div>
    </div>
    <div class="setting">
     <h2>{@html icon('folder')}{$t('保存到')}</h2>
     <button class="picker" title={task.output} on:click={()=>choose('dest')}><span>{task.output?displayPath(task.output):$t('选择文件夹')}</span>{@html icon('chevron')}</button>
     {#if !inline}<small>{task.name||$t('任务名称')}-YYYY-MM-DD.md</small>{/if}
    </div>
</div>
{#if !hidden&&screen}
 <Modal {label} class="scheduled-dialog" onClose={()=>screen=null}>
  <div class="dialog-head"><h2>{label}</h2><button class="icon-button" aria-label={$t('关闭')} on:click={()=>screen=null}>{@html icon('close')}</button></div>
  {#if screen==='tools'}
   <div class="content">
    {#each groups as group}
     {#if group.tools.length}
      <h3>{group.name}</h3>
      {#if group.confirm}<p class="hint">{$t('此服务需要逐次确认，无法定时运行')}</p>{/if}
      {#each group.tools as name}
       <label class="tool"><input type="checkbox" disabled={group.confirm&&!selected[group.id]?.includes(name)} checked={selected[group.id]?.includes(name)??false} on:change={e=>updateTool(group.id,name,e.currentTarget.checked)}/>{group.id===local?$t('读取网页'):name}</label>
      {/each}
     {/if}
    {/each}
    {#each Object.entries(selected) as [id,names]}
     {#each names.filter(n=>!groups.some(g=>g.id===id&&g.tools.includes(n))) as name}
      <label class="tool"><input type="checkbox" checked on:change={()=>updateTool(id,name,false)}/>{name} · {$t('不可用')}</label>
     {/each}
    {/each}
    {#if !groups.some(g=>g.tools.length)}<p>{$t('当前模型没有可用工具')}</p>{/if}
   </div>
  {:else}
  <div class="content">
   {#if roots.length}
    {#if screen==='source'}<p class="hint">{$t('可多选，包含子文件夹。')}</p>{/if}
    <Tree nodes={roots} mode={screen==='source'?'scope':'folder'} {expanded} {cache} checked={selection} selected={screen==='dest'?selection[0]:''} oncheck={check} onbrowse={check} ontoggle={toggle} oncreatefolder={path=>parent=path} {canCreate}/>
   {:else if onAdd}<button class="outline" on:click={onAdd}>{@html icon('plus')}{$t('添加文件夹')}</button>{/if}
  </div>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
  <div class="dialog-footer">
   {#if screen==='tools'}
    <button on:click={()=>screen=null}>{$t('取消')}</button>
    <button class="primary" on:click={()=>{task.tools=selected;screen=null}}>{$t('确定')}</button>
   {:else}
    {#if screen==='source'}<small class="left">{$t('已选 {value0} 个文件夹',{value0:selection.length})}</small>
    {:else if !web||selection.length&&canCreate(selection[0])}<button class="left" disabled={screen==='dest'&&!selection.length} on:click={()=>parent=selection[0]}>{@html icon('plus')}{$t('新建文件夹')}</button>{/if}
    <button on:click={()=>screen=null}>{$t('取消')}</button><button class="primary" disabled={screen==='dest'&&!selection.length} on:click={confirmFolders}>{$t('确定')}</button>
   {/if}
  </div>
 </Modal>
{/if}
{#if !hidden&&parent}<NewFolder {parent} onClose={()=>parent=''} onCreated={created}/>{/if}
<style>
 button,.timing,.setting h2,.tool{display:flex;align-items:center;gap:8px;min-width:0}
 button{justify-content:center;border-radius:7px}
 .picker span{display:block;white-space:nowrap;text-overflow:ellipsis;overflow:hidden}
 .setting h2{margin:0}
 .setting small,.hint,.left{color:var(--color-secondary)}
 .left{margin-right:auto}
 .content{padding:5px 22px 22px;overflow:auto;min-height:0}
 .hint,h3{margin:0 0 8px;font-size:13px}
 .tool{min-height:36px;overflow-wrap:anywhere}
 .tool+h3{margin-top:12px;border-top:1px solid var(--color-rule);padding-top:12px}
 .tool input{accent-color:var(--color-ink)}
 .dialog-head h2{flex:1;text-align:left}
 [role=alert]{color:var(--color-danger);padding:8px 22px}
 :global(.dialog-panel.scheduled-dialog){width:min(540px,calc(100vw - 32px));max-height:calc(100dvh - 60px);display:flex;flex-direction:column;overflow:hidden;font-size:var(--text-ui)}
 .setting+.setting{margin-top:26px}
 .setting h2{font-size:14px;font-weight:550;margin-bottom:10px}
 .setting h2 :global(.icon){color:var(--color-secondary)}
 .setting select,.setting input,.picker{display:flex;background:var(--color-paper);border:1px solid var(--color-window-border);border-radius:8px;width:100%;min-width:0;height:37px;color:var(--color-ink);padding:0 10px;font-size:13px;text-align:left;justify-content:space-between}
 .timing select{flex:1;padding:0 6px}
 .timing input{width:96px;padding:0 6px}
 .timing.yearly{display:grid;grid-template-columns:repeat(2,minmax(0,1fr))}
 .timing.yearly input{width:100%}
 .setting small{display:block;font-size:12px;margin-top:6px;line-height:1.6;overflow-wrap:anywhere}

 .inline{container-type:inline-size}
 .inline .setting{display:grid;grid-template-columns:126px minmax(0,1fr);gap:10px;align-items:center;margin:0}
 .inline .setting+.setting{margin-top:8px}
 .inline .setting h2{margin:0;font-size:13px;color:var(--color-secondary);font-weight:400}
 .inline .setting :is(input,select,button){height:34px}
 @container(max-width:450px){.inline .setting{grid-template-columns:1fr;gap:5px}}
</style>
