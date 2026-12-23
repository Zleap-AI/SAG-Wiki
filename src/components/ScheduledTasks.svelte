<script lang="ts">
 import {onMount,tick} from 'svelte';
 import Modal from './ui/Modal.svelte';
 import ActionMenu, {type MenuState} from './ui/ActionMenu.svelte';
 import Input from './ui/Input.svelte';
 import Textarea from './ui/Textarea.svelte';
 import Tree from './Tree.svelte';
 import NewFolder from './NewFolder.svelte';
 import {t,language} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {plainText} from '../lib/search-highlights';
 import {api} from '../lib/api';
 import {listen} from '../lib/app-events';
 import {web,requestId} from '../lib/web-connection';
 import ModelCost from './ModelCost.svelte';
 import type {PriceList} from '../lib/model-prices';
 import TaskHistory from './TaskHistory.svelte';
 import TaskProgress from './TaskProgress.svelte';
 import {basename,dirname,inside,normalizeScope,displayPath} from '../lib/domain';
 import {requestTasks,estimateTask,type TrialEstimate,previewTask,exportReport,type Frequency,type WritingTemplate,type Snapshot,type Report,type WritingTask} from '../lib/scheduled-tasks';
 import type {Root,Entry,Document,NoteSourceStatus} from '../lib/types';

 export let roots:Root[];
 export let hidden=false;
 export let editing=false;
 export let model='';
 export let prices:PriceList|undefined=undefined;
 export let models:string[]=[];
 $:modelOptions=[...new Set([model,...models].filter(Boolean))];
 let estimate:TrialEstimate|null=null;
 let previewId='';
 export let webLibrary='';
 const canCreate=(path:string)=>!web||!!webLibrary&&inside(path,webLibrary);
 export let onEdit:(path:string,state:{tab:'recent'|'manage';filter:string;scroll:number;query?:string})=>void;
 export let onOpenSource:((status:NoteSourceStatus)=>void)|undefined=undefined;
 export let onAdd:()=>void;
 export let cache:Record<string,Entry[]>={};
 export let resume:{tab:'recent'|'manage';filter:string;scroll:number;query?:string}|null=null;
 let data:Snapshot={tasks:[],results:[],templates:[]},loading=true,busy=false,error='';
 let tab:'recent'|'manage'='manage',filter='',scroll=0;
 let screen:'list'|'edit'|'source'|'dest'|'templates'|'template'|'deleteTemplate'|'estimate'='list';
 let historyId='';
 let deleting:WritingTask|Report|null=null;
 let resultMenu:MenuState|null=null;
 $:if(hidden)resultMenu=null;
 let task:WritingTask,selection:string[]=[],expanded=new Set<string>(),parent='';
 let template:WritingTemplate,html='',article:HTMLElement,feed:HTMLElement;
 let previewCount=0,previewing=false,showPreview=false,previewError='',previewPanel:HTMLElement;
 let stopStream:(()=>void)|undefined;
 $:if(!showPreview)stopStream?.();
 let query='';
 $:dateLabel=new Intl.DateTimeFormat($language,{year:'numeric',month:'long',day:'numeric',weekday:'short'});
 $:clock=new Intl.DateTimeFormat($language,{hour:'2-digit',minute:'2-digit',hour12:false});
 $:editing=screen!=='list';
 $:inDialog=!!deleting||(editing&&screen!=='edit');
 let alive=true,request=0;
 let keepSchedule=false,keepRange=false;
 $:templates=[
  {
   id:'weekly',icon:'clock',title:$t('项目周报'),day:5,time:'18:00',range:'week' as const,
   description:$t('从周会纪要和发布记录中整理交付成果、延期风险和下周安排。'),
   prompt:$t("给项目负责人写一份周报。开头用两句话说明本周最重要的变化，以及需要谁做什么决定。\n\n用以下二级标题组织正文，缺少依据的部分省略。\n\n本周交付　按项目写清交付了什么、谁能用、有什么变化。区分已上线、已完成待验收和进行中。不要把旧成果算进本周。\n\n风险与求助　列出受影响的里程碑、阻碍和需要的支持。若日期有变化，写出原计划和最新日期。\n\n下周计划　用勾选清单列出已约定的交付物、负责人和期限。每项标注来源，缺失的信息写“待确认”。")
  },
  {
   id:'meeting',icon:'chat',title:$t('会议汇总'),day:1,time:'09:00',range:'changes' as const,
   description:$t('合并多场会议的决定和待办，列出负责人、期限和未决问题。'),
   prompt:$t("写一份可以直接发给参会者的跟进纪要。合并多场会议中重复的议题，标注会议日期和来源。\n\n已定事项　按议题写明最终决定、理由和影响。方案有变时说明哪条决定被替代。没有明确结论的提议放入待讨论。\n\n行动清单　用 Markdown 表格列出待办、负责人、截止日期、交付标准和来源。按期限排序，排除明确已完成或取消的事项。未指定的字段填“待确认”。\n\n待讨论　把尚未解决的分歧改写成下次会议能直接回答的问题，列出需要补充的证据。")
  },
  {
   id:'digest',icon:'rss',title:$t('订阅简报'),day:0,time:'08:30',range:'changes' as const,
   description:$t('合并重复报道，选出最多五条重要变化，附上值得读的原文。'),
   prompt:$t("为只有三分钟的读者写一份简报。把同一事件的转载和评论合为一条，优先采用原始公告和有数据的报道，跳过广告和没有新信息的内容。\n\n按影响选出最多五件事。每件事用具体变化做小标题，用两三句话说明发生了什么、影响谁、为什么值得关注。保留关键数字及其比较基准，区分已发布和仅宣布的内容。\n\n每条附来源，有原文链接时保留。不同报道说法不一时写明分歧。最后推荐一篇最值得精读的原文，说明它能回答什么问题。")
  },
  {
   id:'agent',icon:'codeBlock',title:$t('Agent 复盘'),day:0,time:'18:00',range:'changes' as const,
   description:$t('从 Claude Code、Codex 对话中提取已验证的做法和下次继续的步骤。'),
   prompt:$t("从编程助手的会话中整理一份交接笔记，方便下次继续工作。按项目和问题合并多次对话，跳过寒暄、重复日志和无关操作。\n\n已验证的结果　逐项写出原始问题、最后采用的改动和验证结果，保留关键文件名及测试名称。只有方案或助手自述、缺少验证记录的，标为“待验证”。\n\n失败尝试　记录无效做法、错误现象和已证实的原因，避免重复尝试。\n\n下次继续　按依赖顺序列出未完成事项、第一步操作和通过标准。标注来源，隐去密钥、令牌和个人信息。")
  },
  {
   id:'feedback',icon:'bulletList',title:$t('用户反馈'),day:5,time:'16:00',range:'week' as const,
   description:$t('从工单和访谈中找出反复出现的问题，附用户原话和影响范围。'),
   prompt:$t("为产品团队整理本期用户反馈。合并同一问题的不同说法，剔除重复转发。同一个用户重复提及只计一次。无法区分用户时，只统计独立记录数并注明。\n\n按影响程度和出现频次排序，优先列出阻止用户完成任务的问题。每个问题说明使用场景、用户预期、实际结果和受影响人数或记录数。附一句脱敏原话和来源。\n\n把用户提出的解决方案和实际困难分开写。保留相反意见。最后列出最需要验证的三个问题，材料不足时少列。")
  },
  {
   id:'reading',icon:'book',title:$t('阅读笔记'),day:0,time:'21:00',range:'changes' as const,
   description:$t('对照收藏的文章和论文，整理核心观点、证据、分歧与适用条件。'),
   prompt:$t("把文章、论文和摘录整理成便于日后检索的阅读笔记。按资料能回答的具体问题分节，每节用问题作标题，第一句直接回答。\n\n用原文中的数据、案例或实验支撑结论，保留样本、单位和适用条件。有图表能说明关键差异时放在相应结论下，并解释读图要点。\n\n同一问题有多篇资料时，对照共识和分歧，指出方法或样本的差异。区分作者观点和你的推断，逐条标注来源。最后列出仍缺少证据的问题。")
  },
  {id:'custom',icon:'edit',title:$t('自定义'),day:0,time:'09:00',range:'changes' as const,description:'',prompt:''}
 ];
 $:days=[$t('每天'),$t('每周一'),$t('每周二'),$t('每周三'),$t('每周四'),$t('每周五'),$t('每周六'),$t('每周日')];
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
 $:titles={estimate:$t('试写用量预估'),list:$t('任务'),edit:task?.id?$t('编辑任务'):$t('新建任务'),source:$t('选择资料文件夹'),dest:$t('选择保存位置'),templates:$t('我的模板'),template:template?.id?$t('编辑模板'):$t('存为模板'),deleteTemplate:$t('删除模板')};
 $:dialogTitle=deleting?$t('path' in deleting?'删除记录':'删除任务'):titles[screen];
 $:runningTasks=data.tasks.filter(row=>row.status==='running');
 // Stored excerpts collapse line breaks, including those before Markdown headings.
 $:reports=data.results.map(r=>({...r,excerpt:plainText(r.path,r.excerpt.replace(/\[S?\d+\](?!\()/g,'').replace(/\s+#{1,6}\s+/g,' · '))}));
 $:visible=reports.filter(r=>(!filter||filter===r.task)&&(r.title+' '+r.excerpt+' '+basename(r.path)).toLowerCase().includes(query.trim().toLowerCase()));
 $:options=Array.from(new Map([...data.results].reverse().map(r=>[r.task,r.title])).entries());
 $:if(filter&&!options.some(([id])=>id===filter))filter='';
 $:historyRow=data.tasks.find(row=>row.task.id===historyId);
 function stamp(ms:number){return new Date(ms).toLocaleString($language,{month:'short',day:'numeric',hour:'2-digit',minute:'2-digit',hour12:false})}
 function glyph(id:string){return templates.find(v=>v.id===id)?.icon??'file'}
 function setTemplate(v:typeof templates[number]){
  if(!task.name||templates.some(item=>item.title===task.name))task.name=v.id==='custom'?'':v.title;
  if(!keepSchedule){
   task.frequency=v.day?'weekly':'daily';
   task.day=v.day;
   task.month=undefined;
   task.time=v.time;
  }
  if(!keepRange)task.range=v.range;
  task.template=v.id;
  task.prompt=v.prompt;
 }
 function duplicate(value:WritingTask){
  const suffix=$t('（副本）');
  edit({...value,id:'',name:Array.from(value.name).slice(0,60-suffix.length).join('')+suffix});
 }
 function edit(value?:WritingTask,preset=templates[0]){
  keepSchedule=keepRange=!!value;
  if(value)task={...value,frequency:value.frequency??(value.day?'weekly':'daily'),sources:[...value.sources]};
  else{
   const folder=roots.find(r=>r.name==='sag-wiki');
   task={id:'',name:preset.title,sources:[],output:folder?.path??'',range:preset.range,frequency:preset.day?'weekly':'daily',day:preset.day,time:preset.time,template:preset.id,enabled:true,prompt:preset.prompt};
  }
  scroll=feed.scrollTop;error='';showPreview=false;screen='edit'
 }
 async function restore(){
  await tick();
  if(feed)feed.scrollTop=scroll
 }
 function showResultMenu(event:MouseEvent,r:Report){
  if(busy)return;
  const trigger=(event.currentTarget as HTMLElement).querySelector<HTMLButtonElement>('.result-row')!;
  const rect=trigger.getBoundingClientRect();
  const items:MenuState['items']=[];
  if(!web)items.push({label:$t(/Mac/i.test(navigator.userAgent)?'在 Finder 中打开':'在文件资源管理器中打开'),glyph:'folder',run:async()=>{
   error='';
   try{await api('reveal_path',{path:r.path})}catch(e){error=$t(String(e))}
  }});
  items.push({label:$t('删除记录'),glyph:'delete',run:()=>askRemove(r)});
  resultMenu={trigger,items,x:Math.min(event.clientX||rect.left,innerWidth-240),y:Math.min(event.clientY||rect.bottom,innerHeight-items.length*38-12)};
 }
 function askRemove(item:WritingTask|Report){
  error='';deleting=item
 }
 function confirmRemove(item:WritingTask|Report){
  if('path' in item)return change({kind:'remove_result',path:item.path,task:item.task,created:item.created});
  return change({kind:'remove',id:item.id})
 }
 function back(){
  if(busy)return;
  error='';
  if(deleting){deleting=null;return}
  if((screen==='template'&&template.id)||screen==='deleteTemplate'){screen='templates';return}
  if(screen!=='edit'){screen='edit';return}
  showPreview=false;screen='list';void restore()
 }
 export function renameFolder(remap:(path:string)=>string){
  if(task)task={...task,sources:task.sources.map(remap),output:remap(task.output)};
  selection=selection.map(remap);
  expanded=new Set([...expanded].map(remap));
  void refresh();
 }
 async function refresh(initial=false){
  const seq=++request;
  try{
   const response=await requestTasks({kind:'list'});
   if(!alive||seq!==request)return;
   data=response;
   if(initial){
    tab=resume?.tab??(data.results.length?'recent':'manage');
    filter=resume?.filter??'';query=resume?.query??'';scroll=resume?.scroll??0;
    loading=false;void restore()
   }
  }catch(e){if(alive&&seq===request)error=$t(String(e))}
  finally{if(initial)loading=false}
 }
 onMount(()=>{
  void refresh(true);
  const timer=setInterval(()=>{if(!busy&&!loading&&!previewing&&!deleting&&screen==='list')void refresh()},3000);
  return ()=>{alive=false;stopStream?.();clearInterval(timer)}
 });
 async function change(action:Parameters<typeof requestTasks>[0]){
  if(busy)return;
  busy=true;error='';request++;
  try{
   data=await requestTasks(action);
   if(action.kind==='remove_result'){
    deleting=null;
    if(!data.results.length)query='';
   }
   if(action.kind==='save_template')screen=action.id?'templates':'edit';
   if(action.kind==='remove_template')screen='templates';
   if(action.kind==='save'||action.kind==='remove'){deleting=null;showPreview=false;screen='list';tab='manage';scroll=0;void restore()}
  }catch(e){error=$t(String(e))}
  finally{busy=false}
 }
 function openResult(r:Report){
  onEdit(r.path,{tab,filter,query,scroll:feed.scrollTop})
 }
 async function download(r:Report){
  busy=true;error='';request++;
  try{
   const [doc,markdown]=await Promise.all([api<Document>('read_document',{path:r.path}),import('../lib/markdown')]);
   const host=document.createElement('article');
   host.innerHTML=markdown.renderMarkdown(doc.body);
   await markdown.hydrateImages(host,doc.path);
   await exportReport(doc,host)
  }catch(e){error=$t(String(e))}finally{busy=false}
 }
 async function checkUsage(){
  screen='estimate';estimate=null;error='';
  const seq=++request;
  try{
   const usage=await estimateTask(task);
   if(alive&&screen==='estimate'&&seq===request)estimate=usage
  }catch(e){if(alive&&screen==='estimate'&&seq===request)error=$t(String(e))}
 }
 async function preview(){
  screen='edit';
  previewId=requestId();previewing=true;showPreview=true;previewError='';error='';html='';
  await tick();
  if(!alive||!showPreview){previewing=false;return}
  previewPanel.scrollIntoView({block:'nearest'});
  previewPanel.scrollTop=0;
  const draft={...task},id='preview:'+previewId;
  try{
   const markdown=await import('../lib/markdown');
   if(!alive||!showPreview)return;
   let text='',timer:ReturnType<typeof setTimeout>|undefined;
   const unlisten=await listen<{id:string;text:string}>('task-preview-delta',({payload})=>{
    if(payload.id!==id||!alive||!showPreview||!stopStream)return;
    text+=payload.text;
    if(timer!==undefined)return;
    timer=setTimeout(async()=>{
     timer=undefined;
     const follow=previewPanel.scrollHeight-previewPanel.scrollTop-previewPanel.clientHeight<36;
     // Image references can span chunks. Resolve them only in the completed draft.
     const body=text.replace(/\[S[\dS ,，]*(?:\]|$)/g,'').replace(/\[\[F\d+\]\]|\[(?:\[(?:F\d*\]?)?)?$/g,'').replace(/!\[/g,'[');
     html=markdown.renderMarkdown('# '+draft.name+'\n\n'+body);
     await tick();
     if(follow&&!hidden&&alive&&showPreview)previewPanel.scrollTop=previewPanel.scrollHeight
    },80);
   });
   stopStream=()=>{stopStream=undefined;clearTimeout(timer);unlisten()};
   if(!alive||!showPreview)return;
   const result=await previewTask(draft,previewId);
   stopStream?.();
   if(!alive||!showPreview)return;
   previewCount=result.count;
   const sources=result.sources??[];
   html=markdown.renderCitations(result.body,result.body,sources.length,index=>index+1).body.innerHTML;
   await tick();
   const panel=article;
   if(alive&&panel){
    for(const button of panel.querySelectorAll<HTMLButtonElement>('button[data-citation]')){
     const source=sources[Number(button.dataset.citation)];
     if(!source)continue;
     button.title=basename(source.display_path||source.path)+'\n'+source.text.slice(0,180);
     button.onclick=()=>onOpenSource?.({source,state:'intact'});
    }
    await markdown.hydrateImages(panel,result.path,()=>alive&&showPreview&&article===panel)
   }
  }catch(e){if(alive&&showPreview)previewError=$t(String(e))}
  finally{stopStream?.();previewing=false}
 }
 function applyTemplate(item:WritingTemplate){
  task={...task,name:!task.name||templates.some(t=>t.title===task.name)?item.name:task.name,template:'custom',prompt:item.prompt};
  screen='edit';error=''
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
  screen='edit';error=''
 }
</script>

<section class="tasks-page" {hidden} aria-label={$t('任务')}>
{#if screen==='list'}
 <header class="heading">
  <h1>{$t('任务')}</h1>
  <button class="primary new-task" disabled={busy||loading} on:click={()=>edit()}>{@html icon('plus')}{$t('新建任务')}</button>
 </header>
 {#if loading}<div class="empty">{$t('正在加载…')}</div>
 {:else}
  <div class="toolbar">
   <nav aria-label={$t('任务')}>
    <button aria-pressed={tab==='recent'} on:click={()=>{tab='recent';error=''}}>{$t('近期结果')}</button>
    <button aria-pressed={tab==='manage'} on:click={()=>{tab='manage';error=''}}>{$t('管理任务')}</button>
   </nav>
   {#if tab==='recent'&&data.results.length}
    <div class="tools">
     {#if options.length>1}
      <select aria-label={$t('筛选任务')} bind:value={filter} on:change={()=>feed.scrollTop=0}><option value="">{$t('全部任务')}</option>{#each options as [id,name]}<option value={id}>{name}</option>{/each}</select>
     {/if}
     <label class="search">{@html icon('search')}<input type="search" aria-label={$t('搜索任务结果')} placeholder={$t('搜索任务结果')} bind:value={query} on:input={()=>feed.scrollTop=0}/></label>
    </div>
   {/if}
  </div>
  {#key tab}
  <div class="feed" bind:this={feed}>
   {#if tab==='recent'}
    {#each runningTasks as row (row.task.id)}
     <div class="recent-progress"><TaskProgress id={row.task.id} title={row.task.name} model={row.task.model||model}/></div>
    {/each}
    {#each visible as r,i (r.path)}
     {#if i===0||dateLabel.format(r.created)!==dateLabel.format(visible[i-1].created)}
      <h2 class="date">{dateLabel.format(r.created)}</h2>
     {/if}
     <div class="report-line" role="presentation" on:contextmenu|preventDefault={(event)=>showResultMenu(event,r)}>
      <button class="result-row" disabled={busy} on:click={()=>openResult(r)} title={basename(r.path)}>
       <span class="report-icon">{@html icon('file')}</span>
       <span class="grow"><strong>{r.title}</strong><small>{r.excerpt||basename(r.path)}</small></span>
       <time>{clock.format(r.created)}</time>
      </button>
      <button class="icon-button" disabled={busy} aria-label={$t('下载')} title={$t('下载')} on:click={()=>download(r)}>{@html icon('download')}</button>
     </div>
    {:else}{#if !runningTasks.length}<p class="empty">{$t(data.results.length?'没有匹配的结果':'还没有任务结果')}</p>{/if}{/each}
   {:else if data.tasks.length}
    <div class="columns labels"><span>{$t('任务名称')}</span><span>{$t('执行时间')}</span><span>{$t('下次运行')}</span><span></span></div>
    {#each data.tasks as row (row.task.id)}
     {@const item=row.task}{@const running=row.status==='running'}
     <div class="columns job">
      <div class="identity">
       <span class="job-icon">{@html icon(glyph(item.template))}</span>
       <div class="grow">
        <button class="task-name" disabled={running||busy} on:click={()=>edit(item)}><strong>{item.name}</strong></button>
        <small title={item.sources.join(' · ')}>{item.sources.map(basename).join('、')}</small>
        {#if row.error}<span class="failure">{$t(row.error)}</span>
        {:else if row.status==='unchanged'}<small>{$t('没有更新的文件')}</small>{/if}
        <button class="history" on:click={()=>historyId=item.id}>{@html icon('history')}{$t('运行记录')}</button>
       </div>
      </div>
      <span class="schedule">
       {#if item.frequency==='hourly'}{$t('每小时 {value0} 分',{value0:item.time.slice(3)})}
       {:else if item.frequency==='monthly'}{$t('每月 {value0} 日',{value0:item.day})} {item.time}
       {:else if item.frequency==='yearly'}{$t('每年')} {new Date(2000,Number(item.month)-1,item.day).toLocaleDateString($language,{month:'short',day:'numeric'})} {item.time}
       {:else}{days[item.day]} {item.time}{/if}
      </span>
      <span class="due">{row.due?stamp(row.due):$t('已暂停')}</span>
      <div class="row buttons">
       <button class="icon-button" disabled={running||busy} aria-label={$t('立即运行')} title={$t('立即运行')} on:click={()=>change({kind:'run',id:item.id})}>{@html icon('play')}</button>
       <button class="icon-button" disabled={running||busy} aria-label={$t('编辑任务')} title={$t('编辑任务')} on:click={()=>edit(item)}>{@html icon('edit')}</button>
       <button class="icon-button" disabled={busy} aria-label={$t('复制任务')} title={$t('复制任务')} on:click={()=>duplicate(item)}>{@html icon('copy')}</button>
       <button class="icon-button remove" disabled={running||busy} aria-label={$t('删除任务')} title={$t('删除任务')} on:click={()=>askRemove(item)}>{@html icon('delete')}</button>
       <button class="toggle" role="switch" aria-label={item.name} aria-checked={item.enabled} disabled={running||busy} on:click={()=>change({kind:'enable',id:item.id,enabled:!item.enabled})}><span></span></button>
      </div>
      {#if running}
       <div class="job-progress"><TaskProgress id={item.id} model={item.model||model}/></div>
      {/if}
     </div>
    {/each}
   {:else}
    <div class="no-tasks">
     <h2>{$t('还没有定时任务')}</h2>
     <p>{$t('选择资料文件夹，按设定的时间自动生成报告。')}</p>
     <div class="starters">
      {#each templates.filter(v=>v.id!=='custom') as v}
       <button on:click={()=>edit(undefined,v)}>
        <span class="starter-meta">{@html icon(v.icon)}{days[v.day]} {v.time}</span>
        <strong>{v.title}</strong>
        <span class="description">{v.description}</span>
        <span class="start">{@html icon('plus')}{$t('使用模板')}</span>
       </button>
      {/each}
     </div>
    </div>
   {/if}
  </div>
  {/key}
 {/if}
{:else}
 <header class="heading compose-head">
  <button class="icon-button" aria-label={$t('返回任务')} title={$t('返回任务')} disabled={busy} on:click={back}>{@html icon('back')}</button>
  <h1>{titles.edit}</h1>
  <div class="actions">
   {#if task.id}<button class="icon-button remove" disabled={busy} aria-label={$t('删除任务')} title={$t('删除任务')} on:click={()=>askRemove(task)}>{@html icon('delete')}</button>{/if}
   {#if modelOptions.length||task.model}
   <select class="model" aria-label={$t('任务模型')} title={task.model||model} value={task.model||model} on:change={e=>task.model=e.currentTarget.value} disabled={previewing||busy}>
    {#each modelOptions as name}<option value={name}>{name}</option>{/each}
    {#if task.model&&!modelOptions.includes(task.model)}<option disabled value={task.model}>{task.model}</option>{/if}
   </select>
   {/if}
   <button class="outline try" title={$t('使用符合文件范围的全部资料试写，不保存文件。')} disabled={previewing||busy||!task.name.trim()||!task.prompt.trim()||!task.sources.length} on:click={checkUsage}>{@html icon('eye')}{$t(previewing?'正在生成…':'试写')}</button>
   <button class="primary submit" disabled={busy||!task.name.trim()||!task.prompt.trim()||!task.sources.length||!task.output||!task.time} on:click={()=>change({kind:'save',task})}>{$t(task.id?'保存修改':'创建任务')}</button>
  </div>
 </header>
 <div class="composer-grid" class:with-preview={showPreview}>
  <section class="writing">
   <label class="title-field"><span class="sr-only">{$t('任务名称')}</span><Input bind:value={task.name} maxlength={60} placeholder={$t('任务名称')}/>{@html icon('edit')}</label>
   <div class="templates" aria-label={$t('模板')}>
    {#each templates as v}
     <button aria-pressed={v.id===task.template} on:click={()=>{if(v.id!==task.template)setTemplate(v)}}>{#if v.id==='custom'}{@html icon(v.icon)}{/if}{v.title}</button>
    {/each}
    {#if data.templates.length}<button class="my-templates" on:click={()=>{screen='templates';error=''}}>{@html icon('star')}{$t('我的模板')}{@html icon('chevron')}</button>{/if}
   </div>
   <div class="prompt-area">
    <div class="prompt-bar">
     <label for="task-prompt">{$t('写作要求')}</label>
     <button class="save-template" disabled={!task.prompt.trim()} on:click={()=>{template={id:'',name:task.name,prompt:task.prompt};screen='template';error=''}}>{@html icon('star')}{$t('存为模板')}</button>
    </div>
    <Textarea id="task-prompt" bind:value={task.prompt} rows={9} placeholder={$t('希望总结哪些内容？可以指定重点、结构和字数。')}/>
   </div>
  </section>
  {#if showPreview}
   <section class="trial" bind:this={previewPanel}>
    <div class="trial-head"><h2>{$t('试写结果')}</h2><button class="icon-button" aria-label={$t('关闭')} on:click={()=>showPreview=false}>{@html icon('close')}</button></div>
    {#if previewing}<div class="trial-progress"><TaskProgress id={'preview:'+previewId} model={estimate?.model||model}/></div>
    {:else if previewError}<p class="failure" role="alert">{previewError}</p>
    {:else if html}<small>{$t('使用了 {value0} 份资料，未保存',{value0:previewCount})}</small>{/if}
    {#if html&&!previewError}<article class="tiptap" bind:this={article}>{@html html}</article>{/if}
   </section>
  {:else}
   <section class="settings-pane">
    <div class="setting">
     <h2>{@html icon('folder')}{$t('资料文件夹')}</h2>
     <button class="picker" title={task.sources.map(displayPath).join(' · ')} on:click={()=>choose('source')}><span>{task.sources.map(basename).join('、')||$t('选择文件夹')}</span>{@html icon('chevron')}</button>
    </div>
    <div class="setting">
     <h2>{@html icon('bulletList')}{$t('文件范围')}</h2>
     <select value={task.range} on:change={e=>{task.range=e.currentTarget.value as WritingTask['range'];keepRange=true}} aria-label={$t('文件范围')}><option value="changes">{$t('上次运行后新增或修改的文件')}</option><option value="week">{$t('最近 7 天更新的文件')}</option><option value="all">{$t('全部文件')}</option></select>
     {#if task.range==='changes'&&!task.id}<small>{$t('首次运行会处理所选文件夹中全部已索引的文件。')}</small>{/if}
    </div>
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
     <small>{task.name||$t('任务名称')}-YYYY-MM-DD.md</small>
    </div>
   </section>
  {/if}
 </div>
{/if}
{#if error&&!inDialog}<p class="form-error" role="alert">{error}</p>{/if}
</section>

{#if resultMenu}<ActionMenu menu={resultMenu} onClose={()=>resultMenu=null}/>{/if}
{#if !hidden&&historyRow}
 <TaskHistory row={historyRow} results={data.results} {prices}
  onClose={()=>historyId=''} onOpen={result=>{historyId='';openResult(result)}}/>
{/if}

{#if !hidden&&inDialog}
<Modal label={dialogTitle} class="scheduled-dialog" onClose={back}>
 <div class="dialog-head">
  {#if screen==='template'&&template.id||screen==='deleteTemplate'}<button class="icon-button" disabled={busy} aria-label={$t('返回')} on:click={back}>{@html icon('back')}</button>{/if}
  <h2>{dialogTitle}</h2>
  <button class="icon-button" disabled={busy} aria-label={$t('关闭')} on:click={()=>{if(deleting)back();else{screen='edit';error=''}}}>{@html icon('close')}</button>
 </div>
 {#if screen==='source'||screen==='dest'}
  <div class="content">
   {#if roots.length}
    {#if screen==='source'}<p class="hint">{$t('可多选，包含子文件夹。')}</p>{/if}
    <Tree nodes={roots} mode={screen==='source'?'scope':'folder'} {expanded} {cache} checked={selection} selected={screen==='dest'?selection[0]:''} oncheck={check} onbrowse={check} ontoggle={toggle} oncreatefolder={path=>parent=path} {canCreate}/>
   {:else}<button class="outline" on:click={onAdd}>{@html icon('plus')}{$t('添加文件夹')}</button>{/if}
  </div>
 {:else if screen==='estimate'}
  <div class="content usage" aria-live="polite">
   {#if estimate}
    <div><span>{$t('任务模型')}</span><strong>{estimate.model}</strong></div>
    <div><span>{$t('资料范围')}</span><strong>{$t('{value0} 份资料 · {value1} 批',{value0:estimate.count,value1:estimate.batches})}</strong></div>
    <div><span>{$t('预计输入')}</span><strong>{estimate.input_tokens.toLocaleString($language)} Token</strong></div>
    <div><span>{$t('每次输出预留')}</span><strong>{estimate.output_tokens.toLocaleString($language)} Token</strong></div>
    <ModelCost {prices} trial={estimate}/>
   {:else if !error}{$t('正在本地估算用量…')}{/if}
  </div>
 {:else if deleting&&'path' in deleting}
  <div class="content">{$t('确定删除「{value0}」的记录？原文件和任务运行历史会保留。',{value0:basename(deleting.path)})}</div>
 {:else if deleting}
  <div class="content">{$t('确定删除「{value0}」？已生成的文件会保留。',{value0:deleting.name})}</div>
 {:else if screen==='templates'}
  <div class="content">
   {#each data.templates as item (item.id)}
    <div class="task-row">
     <button class="use-template grow" on:click={()=>applyTemplate(item)}><strong>{item.name}</strong><small>{item.prompt}</small></button>
     <button class="icon-button" title={$t('编辑模板')} aria-label={$t('编辑模板')} on:click={()=>{template={...item};screen='template';error=''}}>{@html icon('edit')}</button>
     <button class="icon-button" title={$t('删除模板')} aria-label={$t('删除模板')} on:click={()=>{template=item;screen='deleteTemplate';error=''}}>{@html icon('delete')}</button>
    </div>
   {:else}<p class="empty">{$t('暂无模板')}</p>{/each}
  </div>
 {:else if screen==='template'}
  <div class="content">
   <label class="field">{$t('模板名称')}<Input data-autofocus bind:value={template.name} maxlength={60}/></label>
   {#if template.id}<label class="field">{$t('写作要求')}<Textarea bind:value={template.prompt} rows={6}/></label>{/if}
  </div>
 {:else if screen==='deleteTemplate'}
  <div class="content">{$t('删除模板「{value0}」？已有任务不受影响。',{value0:template.name})}</div>
 {/if}
 {#if error}<p class="form-error" role="alert">{error}</p>{/if}
 {#if screen!=='templates'}
  <div class="dialog-footer">
   {#if screen==='source'||screen==='dest'}
    {#if screen==='source'}<small class="left">{$t('已选 {value0} 个文件夹',{value0:selection.length})}</small>
    {:else if !web||selection.length&&canCreate(selection[0])}<button class="left" disabled={!selection.length} on:click={()=>parent=selection[0]}>{@html icon('plus')}{$t('新建文件夹')}</button>{/if}
    <button on:click={back}>{$t('取消')}</button><button class="primary" disabled={!selection.length} on:click={confirmFolders}>{$t('确定')}</button>
   {:else if screen==='estimate'}
    <button on:click={back}>{$t('取消')}</button><button class="primary" disabled={!estimate} on:click={preview}>{$t('开始试写')}</button>
   {:else if deleting}
    <button on:click={back}>{$t('取消')}</button><button class="danger" disabled={busy} on:click={()=>confirmRemove(deleting!)}>{$t('删除')}</button>
   {:else if screen==='template'}
    <button on:click={back}>{$t('取消')}</button>
    <button class="primary" disabled={busy||!template.name.trim()||!template.prompt.trim()} on:click={()=>change({kind:'save_template',...template})}>{$t('保存')}</button>
   {:else if screen==='deleteTemplate'}
    <button on:click={back}>{$t('取消')}</button><button class="danger" disabled={busy} on:click={()=>change({kind:'remove_template',id:template.id})}>{$t('删除')}</button>
   {/if}
  </div>
 {/if}
</Modal>
{/if}
{#if !hidden&&parent}<NewFolder {parent} onClose={()=>parent=''} onCreated={created}/>{/if}
<style>
 .tasks-page[hidden]{display:none}
 .tasks-page{height:100%;display:flex;flex-direction:column;min-height:0;margin:auto;padding:26px 28px 0;container-type:inline-size;font:400 var(--text-ui)/1.5 var(--font-body);color:var(--color-ink)}
 button,.heading,.toolbar,nav,.actions,.tools,.search,.identity,.buttons,.report-line,.prompt-bar,.templates,.timing,.trial-head,.task-row,.starter-meta,.start,.setting h2{display:flex;align-items:center;gap:8px;min-width:0}
 button{border-radius:7px;justify-content:center}
 button:hover:not(.primary,.toggle,.result-row,.danger,.outline){background:var(--color-hover)}
 button:disabled{opacity:.5;cursor:default}
 .heading,.toolbar,.trial-head,.prompt-bar{justify-content:space-between;flex:none}
 .heading{margin:0 0 18px;min-height:34px}
 h1,h2,p{margin:0}
 h1{font-size:22px;font-weight:600;line-height:1.4;letter-spacing:-.45px}
 .heading .primary,.heading .outline{height:33px;padding:0 13px;font-size:13px;white-space:nowrap;gap:6px}
 .heading :global(.icon),.tasks-page :global(.icon){width:16px;height:16px;flex:none}
 .toolbar{border-bottom:1px solid var(--color-rule);gap:16px}
 nav{gap:24px}
 nav button{height:43px;padding:0 1px;border-radius:0;color:var(--color-secondary);border-bottom:2px solid transparent;margin-bottom:-1px;font-size:14px;white-space:nowrap}
 nav button[aria-pressed=true]{color:var(--color-ink);border-color:currentColor;font-weight:600}
 .tools{gap:14px;color:var(--color-secondary);font-size:13px}
 .tools select{max-width:140px;border:none;color:inherit;background:transparent;font:inherit}
 .search{height:31px;width:186px;padding:0 9px;border:1px solid var(--color-rule);border-radius:8px;background:var(--color-panel)}
 .search input{width:100%;min-width:0;outline:none;border:none;box-shadow:none;background:transparent;font:inherit;color:var(--color-ink);padding:0}
 .search:focus-within,.prompt-area:focus-within{border-color:var(--color-secondary)}
 .feed{flex:1;min-height:0;overflow:auto;padding:0 0 36px}
 .empty,.no-tasks{text-align:center;color:var(--color-secondary);padding:56px 0}
 .no-tasks{max-width:820px;margin:auto;padding-top:clamp(24px,5vh,60px)}
 .no-tasks h2{color:var(--color-ink);font-size:21px;letter-spacing:-.02em;font-weight:600}
 .no-tasks p{margin:9px 0 30px;white-space:normal}
 .starters{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:16px}
 .starters button{white-space:normal;flex-direction:column;align-items:stretch;text-align:left;justify-content:flex-start;color:var(--color-ink);padding:20px;border:1px solid var(--color-window-border);border-radius:12px;background:var(--color-paper);box-shadow:0 2px 5px color-mix(in srgb,var(--color-control-shadow) 38%,transparent)}
 .starters button:hover:not(.primary){background:var(--color-panel);border-color:var(--color-secondary)}
 .starter-meta,.description,.start{font-size:13px;color:var(--color-secondary);font-weight:400}
 .starter-meta{margin-bottom:8px;font-variant-numeric:tabular-nums}
 .starter-meta :global(.icon){width:18px;height:18px}
 .description{white-space:normal;overflow-wrap:anywhere;flex:1;line-height:1.75}
 .start{margin-top:12px;gap:5px;color:var(--color-ink)}
 .starters strong{font-weight:600;font-size:16px}
 .date{display:flex;align-items:center;gap:12px;position:sticky;top:0;z-index:1;background:var(--color-paper);padding:22px 0 7px;font-weight:500;font-size:13px;color:var(--color-secondary)}
 .date::after{content:'';height:1px;background:var(--color-rule);flex:1}
 .report-line,.job{border-radius:8px;padding:0 10px}
 .report-line{-webkit-user-select:none;user-select:none}
 .report-line:hover,.job:hover{background:var(--color-panel)}
 .report-line .result-row:hover{background:transparent}
 .report-line+.report-line,.job+.job{border-top:1px solid var(--color-rule)}
 .result-row{flex:1;justify-content:flex-start;text-align:left;gap:14px;padding:13px 6px 13px 0}
 .report-icon,.job-icon{display:grid;place-items:center;flex:none;color:var(--color-secondary)}
 .report-icon :global(.icon){width:20px;height:20px}
 .grow{flex:1;min-width:0}
 strong,.grow small,.picker span{display:block;white-space:nowrap;text-overflow:ellipsis;overflow:hidden}
 strong{font-weight:550;font-size:15px}
 time,.due,.schedule,.labels,small,.history,.icon-button,.hint{color:var(--color-secondary);font-size:13px;font-weight:400}
 time,.due,.schedule{font-variant-numeric:tabular-nums}
 time,.due{white-space:nowrap}
 .report-line .icon-button,.buttons .icon-button{color:var(--color-secondary)}
 .grow small{margin-top:4px}
 .columns{display:grid;grid-template-columns:minmax(0,1fr) minmax(120px,19%) minmax(132px,19%) 172px;align-items:center;gap:12px}
 .labels{padding:18px 10px 8px}
 .job{padding-block:18px}
 .identity{gap:13px}
 .actions .model{padding:0;border:none;background:transparent;cursor:pointer;min-width:0;max-width:min(25vw,260px);height:32px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;color:var(--color-secondary);font-size:13px}
 .trial-progress{margin-top:22px}
 .recent-progress{padding:16px 10px;border-bottom:1px solid var(--color-rule)}
 .job-progress{grid-column:1/-1;padding-left:49px}
 .job-icon{width:36px;height:36px;border:1px solid var(--color-rule);border-radius:10px;background:var(--color-panel)}
 .job-icon :global(.icon){width:18px;height:18px}
 .task-name,.history{min-height:0;height:auto;padding:0;max-width:100%;justify-content:flex-start;text-align:left}
 .history{font-size:12px;gap:4px;margin-top:6px}
 .history :global(.icon){width:13px;height:13px}
 .task-name:hover,.history:hover{text-decoration:underline;text-underline-offset:3px}
 .buttons{gap:3px;justify-content:flex-end}
 .toggle{flex:none;background:var(--color-window-border);width:32px;height:19px;padding:3px;justify-content:flex-start;border-radius:20px;margin-left:8px}
 .toggle span{background:white;width:13px;height:13px;border-radius:50%}
 .toggle[aria-checked=true]{background:var(--color-ink)}
 .toggle[aria-checked=true] span{margin-left:auto;background:var(--color-paper)}
 .compose-head{justify-content:flex-start;border-bottom:1px solid var(--color-rule);padding-bottom:18px;margin:0}
 .compose-head h1{font-size:18px}
 .actions{margin-left:auto;gap:10px}
 .remove:hover:enabled,.remove:focus-visible{color:var(--color-danger)}
 .composer-grid{min-height:0;flex:1;overflow:auto;display:grid;grid-template-columns:minmax(0,1fr) clamp(286px,34%,390px)}
 .composer-grid.with-preview{grid-template-columns:repeat(2,minmax(0,1fr))}
 .writing,.settings-pane,.trial{min-width:0;padding:28px 28px 28px 0;overflow:auto}
 .title-field{display:flex;align-items:center;gap:8px;cursor:text}
 .title-field :global(.icon){color:var(--color-secondary);width:15px;height:15px}
 .title-field :global(input){font:600 25px/1.4 var(--font-body);letter-spacing:-.02em;color:var(--color-ink);width:100%;border:none;background:transparent;border-radius:0;padding:0;box-shadow:none;height:auto}
 .templates{flex-wrap:wrap;gap:6px;margin:16px 0 20px}
 .templates button,.save-template{font-size:13px;line-height:1.45;padding:6px 9px;gap:5px;color:var(--color-secondary)}
 .templates button{border:1px solid var(--color-rule)}
 .templates button[aria-pressed=true]{background:var(--color-hover);border-color:transparent;color:var(--color-ink);font-weight:550}
 .templates :global(.icon),.save-template :global(.icon){width:14px;height:14px}
 .prompt-bar{padding:10px 10px 8px 17px;font-weight:550}
 .save-template{font-weight:400}
 .prompt-area{overflow:hidden;border:1px solid var(--color-window-border);border-radius:12px}
 .prompt-area :global(textarea){display:block;width:100%;border:none;resize:vertical;min-height:230px;height:clamp(280px,45vh,540px);line-height:1.85;font-size:15px;color:var(--color-ink);border-radius:0;outline:none;box-shadow:none;background:transparent;padding:0 17px 16px}
 .settings-pane,.trial{padding-inline:26px 0;border-left:1px solid var(--color-rule)}
 .setting+.setting{margin-top:26px}
 .setting h2,.trial-head h2{font-size:14px;font-weight:550;margin-bottom:10px}
 .setting h2 :global(.icon){color:var(--color-secondary)}
 .setting select,.setting input,.picker{display:flex;background:var(--color-paper);border:1px solid var(--color-window-border);border-radius:8px;width:100%;min-width:0;height:37px;color:var(--color-ink);padding:0 10px;font-size:13px;text-align:left;justify-content:space-between}
 .timing select{flex:1;padding:0 6px}
 .timing input{width:96px;padding:0 6px}
 .timing.yearly{display:grid;grid-template-columns:repeat(2,minmax(0,1fr))}
 .timing.yearly input{width:100%}
 .setting small{display:block;font-size:12px;margin-top:6px;line-height:1.6;overflow-wrap:anywhere}
 .trial-head h2{margin:0}
 article{white-space:normal;overflow-wrap:anywhere;line-height:1.75;font-size:15px;margin-top:24px}
 article :global(img){max-width:100%;height:auto}
 .failure,.form-error{color:var(--color-danger);overflow-wrap:anywhere;white-space:normal}
 .form-error{padding:12px 20px;margin:0;max-height:110px;overflow:auto}
 :global(.dialog-panel.scheduled-dialog){width:min(540px,calc(100vw - 32px));max-height:calc(100dvh - 60px);display:flex;flex-direction:column;overflow:hidden;font-size:var(--text-ui)}
 .dialog-head h2{flex:1;text-align:left}
 .content{padding:5px 22px 22px;overflow:auto;min-height:0}
 .usage{display:grid;gap:13px;color:var(--color-secondary)}
 .usage>div{display:flex;justify-content:space-between;gap:16px}
 .usage strong{color:var(--color-ink);font-weight:550;text-align:right;overflow-wrap:anywhere;font-variant-numeric:tabular-nums}
 .hint{margin:0 0 8px}
 .dialog-footer .left{margin-right:auto;color:var(--color-secondary)}
 .dialog-footer .danger{background:var(--color-danger);color:var(--color-danger-ink)}
 .task-row{min-height:66px;gap:6px}
 .task-row+.task-row{border-top:1px solid var(--color-rule)}
 .use-template{display:block;text-align:left;padding:6px}
 .field{display:flex;flex-direction:column;gap:7px;margin-bottom:14px;font-weight:500}
 .field :global(input),.field :global(textarea){font-size:14px;line-height:1.6;padding:8px 11px;border:1px solid var(--color-window-border);border-radius:8px;font-weight:400;width:100%;min-width:0;color:var(--color-ink);background:var(--color-paper)}
 @container(max-width:750px){
  .columns{grid-template-columns:minmax(0,1fr) 130px 172px}
  .columns>:nth-child(3){display:none}
  .starters{grid-template-columns:1fr;gap:10px}
  .starters button{display:grid;grid-template-columns:1fr auto;gap:4px;padding:14px 16px}
  .starters strong{grid-row:1;grid-column:1}
  .starter-meta{grid-column:2;grid-row:1;margin:0}
  .description{grid-column:1/-1}
  .start{display:none}
  .no-tasks{padding-top:32px}
  .composer-grid,.composer-grid.with-preview{display:block}
  .settings-pane,.trial,.writing{border:0;padding:20px 0;overflow:visible}
  .trial{border-top:1px solid var(--color-rule)}
  .templates{margin:12px 0 18px}
  .prompt-area :global(textarea){min-height:125px;height:150px}
 }
 @container(max-width:560px){
  .toolbar{flex-wrap:wrap;gap:8px}
  .tools{width:100%;padding-bottom:10px}
  .search{flex:1;width:auto}
  .columns{display:grid;grid-template-columns:minmax(0,1fr) auto;gap:4px}
  .labels,.job-icon{display:none}
  .job{padding:14px 0}
  .job-progress{padding:8px 0 0}
  .schedule{grid-row:2;grid-column:1}
  .buttons{grid-column:2;grid-row:1/3}
  .compose-head{flex-wrap:wrap;gap:4px}
  .actions{gap:4px;max-width:100%}
  .actions .model{flex:1;max-width:40vw}
  .heading .outline,.heading .primary{padding:0 9px}
  .result-row{gap:8px}
  .report-line{padding:0}
 }
 @media(max-width:660px){.tasks-page{padding:16px 16px 0}}
</style>
