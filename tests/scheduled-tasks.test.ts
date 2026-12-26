// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import {unzipSync,strFromU8} from 'fflate';
import ScheduledTasks from '../src/components/ScheduledTasks.svelte';
import {exportReport} from '../src/lib/scheduled-tasks';
import type {Document} from '../src/lib/types';
import {hydrateImages,renderMarkdown} from '../src/lib/markdown';

const invoke=vi.hoisted(()=>vi.fn());
const unlisten=vi.fn();
let delta:(event:{payload:{id:string;text:string}})=>void;
vi.mock('../src/lib/app-events',()=>({listen:async(name:string,callback:typeof delta)=>{
 expect(name).toBe('task-preview-delta');
 delta=callback;
 return unlisten;
}}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
const path='/kb/周报 A.md';
const asset='周报 A.assets/fig-0123456789abcdef.png';
const doc={path,name:'周报 A.md',body:'# 周报\n\n![进度图]('+encodeURI(asset)+')\n',hash:'h',id:1} as Document;
const image='data:image/png;base64,AQID';
let app:ReturnType<typeof mount>|undefined;
afterEach(async()=>{if(app)await unmount(app);app=undefined;document.body.innerHTML='';invoke.mockReset();unlisten.mockClear()});

it('downloads the saved Markdown and its referenced image together with the original relative path',async()=>{
 const article=document.createElement('article');
 article.innerHTML=renderMarkdown(doc.body);
 invoke.mockResolvedValueOnce(image);
 await hydrateImages(article,path);
 expect(invoke).toHaveBeenCalledWith('load_image',{path:'/kb/'+asset});
 await exportReport(doc,article);
 const [action,body]=invoke.mock.calls[1];
 expect(action).toBe('export_task_result');
 const files=unzipSync(body);
 expect(strFromU8(files[doc.name])).toBe(doc.body);
 expect(Array.from(files[asset])).toEqual([1,2,3]);
});

it('renders a readable excerpt from flattened Markdown and remembers the list when opening a result',async()=>{
 const onEdit=vi.fn();
 invoke.mockImplementation(async(command)=>{
  if(command==='scheduled_tasks')return {tasks:[],templates:[],results:[{task:'t',title:'周报',created:1,path,excerpt:'# 周报 ## 今日五件事 ### **发布**[1][2] [说明](https://example.com)[S2] C#'}]};
  if(command==='read_document')return doc;
  if(command==='load_image')return image;
  throw Error(command)
 });
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit,onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('.result-row')).toBeTruthy());
 expect(document.querySelector('.result-row small')?.textContent).toBe('周报 · 今日五件事 · 发布 说明 C#');
 document.querySelector<HTMLButtonElement>('.result-row')!.click();
 expect(document.querySelector('.scheduled-dialog')).toBeNull();
 expect(onEdit).toHaveBeenCalledWith(path,{tab:'recent',filter:'',query:'',scroll:0});
});

it('opens management when empty and saves an editable template using selected folders',async()=>{
 invoke.mockResolvedValue({tasks:[],results:[],templates:[]});
 const roots=[{name:'sag-wiki',path:'/kb',count:1,status:'ready',error:null}];
 app=mount(ScheduledTasks,{target:document.body,props:{roots,onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('.feed')?.textContent).toContain('还没有定时任务'));
 const click=async(selector:string)=>{document.querySelector<HTMLButtonElement>(selector)!.click();await tick()};
 await click('.new-task');
 await click('.picker');
 expect(document.querySelector('.dialog-footer .left')?.tagName).toBe('SMALL');
 await click('.scope-tree-label [role=checkbox]');
 await click('.dialog-footer .primary');
 await click('.submit');
 expect(invoke).toHaveBeenCalledWith('scheduled_tasks',{action:{kind:'save',task:expect.objectContaining({sources:['/kb'],output:'/kb',time:'18:00',day:5,range:'week',template:'weekly'})}});
});


it('copies a task into an unsaved form and previews its actual sources without creating a report',async()=>{
 const task={id:'prior',name:'周报',prompt:'请整理进度',template:'custom',day:3,time:'17:00',sources:['/kb'],output:'/kb',range:'all',enabled:true};
 invoke.mockImplementation(async(command,args)=>{
  if(command==='load_image')return image;
  if(args.action.kind==='estimate')return {count:1,batches:1,request_inputs:[900],input_tokens:1620,output_tokens:1024,model:'test'};
  if(args.action.kind==='preview')return {...doc,count:1};
  return {tasks:[{task,status:'ready'}],results:[],templates:[]}
 });
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('[title="复制任务"]')).toBeTruthy());
 document.querySelector<HTMLButtonElement>('[title="复制任务"]')!.click();await tick();
 expect(document.querySelector<HTMLInputElement>('.title-field input')?.value).toBe('周报（副本）');
 document.querySelector<HTMLButtonElement>('.try')!.click();
 await vi.waitFor(()=>expect(document.querySelector<HTMLButtonElement>('.dialog-footer .primary')?.disabled).toBe(false));
 expect(document.querySelector('.usage')?.textContent).toContain('1,620 Token');
 expect(document.querySelector('.trial-cost')).toBeNull();
 document.querySelector<HTMLButtonElement>('.dialog-footer .primary')!.click();
 await vi.waitFor(()=>expect(document.querySelector<HTMLImageElement>('article img')?.src).toBe(image));
 expect(invoke.mock.calls.filter(([cmd])=>cmd==='scheduled_tasks').map(([,args])=>args.action)).toEqual(expect.arrayContaining([{kind:'list'},{kind:'preview',preview_id:expect.any(String),task:{...task,frequency:'weekly',id:'',name:'周报（副本）'}}]));
});

it('saves only the writing instructions and reuses them without overwriting a schedule',async()=>{
 let templates:unknown[]=[];
 invoke.mockImplementation(async(_, {action})=>{
  if(action.kind==='save_template')templates=[{id:'saved',name:action.name,prompt:action.prompt}];
  return {tasks:[],results:[],templates}
 });
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 const click=async(selector:string)=>{document.querySelector<HTMLButtonElement>(selector)!.click();await tick()};
 await vi.waitFor(()=>expect(document.querySelector('.no-tasks')).toBeTruthy());
 await click('.new-task');
 const prompt=document.querySelector<HTMLTextAreaElement>('#task-prompt')!;
 prompt.value='每项注明日期';prompt.dispatchEvent(new Event('input'));await tick();
 await click('.save-template');await click('.dialog-footer .primary');
 await vi.waitFor(()=>expect(document.querySelector('.my-templates')).toBeTruthy());
 expect(invoke).toHaveBeenCalledWith('scheduled_tasks',{action:{kind:'save_template',name:'项目周报',id:'',prompt:'每项注明日期'}});
 await click('.templates button:nth-child(3)');await click('.my-templates');await click('.use-template');
 expect(document.querySelector<HTMLTextAreaElement>('#task-prompt')?.value).toBe('每项注明日期');
 expect(document.querySelector<HTMLInputElement>('input[type=time]')?.value).toBe('08:30');
});

it('edits legacy schedules and saves the selected calendar day or minute',async()=>{
 const task={id:'prior',name:'简报',prompt:'整理进度',template:'custom',day:0,time:'09:15',sources:['/kb'],output:'/kb',range:'all',enabled:true};
 invoke.mockResolvedValue({tasks:[{task,status:'ready'}],results:[],templates:[]});
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 const click=async(selector:string)=>{document.querySelector<HTMLButtonElement>(selector)!.click();await tick()};
 const control=(label:string)=>document.querySelector<HTMLSelectElement>('.timing [aria-label="'+label+'"]')!;
 const select=async(label:string,value:string)=>{
  const field=control(label);
  field.value=value;field.dispatchEvent(new Event('change',{bubbles:true}));await tick();
 };
 await vi.waitFor(()=>expect(document.querySelector('[title="编辑任务"]')).toBeTruthy());
 await click('[title="编辑任务"]');
 expect(control('执行频率').value).toBe('daily');
 await select('执行频率','weekly');
 await select('星期','7');
 expect(control('星期').value).toBe('7');
 await select('执行频率','monthly');
 await select('日期','31');
 await select('执行频率','yearly');
 await select('月份','2');
 expect(control('日期').value).toBe('29');
 await click('.submit');
 expect(invoke).toHaveBeenCalledWith('scheduled_tasks',{action:{kind:'save',task:{...task,frequency:'yearly',month:2,day:29}}});
 await vi.waitFor(()=>expect(document.querySelector('[title="编辑任务"]')).toBeTruthy());
 await click('[title="编辑任务"]');
 await select('执行频率','hourly');
 expect(control('分钟').value).toBe('15');
 expect(document.querySelector('.timing input')).toBeNull();
 await select('分钟','45');
 await click('.submit');
 expect(invoke).toHaveBeenCalledWith('scheduled_tasks',{action:{kind:'save',task:{...task,frequency:'hourly',time:'09:45'}}});
});

it('allows tools alone and hides the unrelated document range',async()=>{
 invoke.mockResolvedValue({tasks:[],results:[],templates:[]});
 const roots=[{name:'sag-wiki',path:'/kb',count:1,status:'ready',error:null}];
 app=mount(ScheduledTasks,{target:document.body,props:{roots,onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('.starters')).toBeTruthy());
 const click=async(selector:string)=>{document.querySelector<HTMLElement>(selector)!.click();await tick()};
 await click('.new-task');
 expect(document.querySelector('[aria-label="文件范围"]')).toBeNull();
 expect(document.querySelector<HTMLButtonElement>('.submit')!.disabled).toBe(true);
 [...document.querySelectorAll<HTMLButtonElement>('.picker')].find(el=>el.textContent?.includes('选择工具'))!.click();await tick();
 await click('.tool input');
 await click('.dialog-footer .primary');
 await click('.submit');
 expect(invoke).toHaveBeenCalledWith('scheduled_tasks',{action:{kind:'save',task:expect.objectContaining({sources:[],tools:{'builtin:local':['fetch']}})}});
});

it('shows six practical presets separately from the full instructions and keeps manual settings',async()=>{
 invoke.mockResolvedValue({tasks:[],results:[],templates:[]});
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[{name:'sag-wiki',path:'/kb',count:1,status:'ready',error:null}],onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelectorAll('.starters button')).toHaveLength(6));
 const starters=Array.from(document.querySelectorAll<HTMLButtonElement>('.starters button'));
 expect(starters.map(button=>button.querySelector('strong')?.textContent)).toEqual(['项目周报','会议汇总','订阅简报','Agent 复盘','用户反馈','阅读笔记']);
 starters[3].click();await tick();
 for(const selector of ['.picker','.scope-tree-label [role=checkbox]','.dialog-footer .primary']){
  document.querySelector<HTMLElement>(selector)!.click();await tick();
 }
 const prompt=document.querySelector<HTMLTextAreaElement>('#task-prompt')!;
 expect(prompt.value).toContain('待验证');
 expect(prompt.value).toContain('失败尝试');
 const range=document.querySelector<HTMLSelectElement>('[aria-label="文件范围"]')!;
 const time=document.querySelector<HTMLInputElement>('.timing input')!;
 expect(range.value).toBe('changes');
 range.value='all';range.dispatchEvent(new Event('change',{bubbles:true}));
 time.value='14:25';time.dispatchEvent(new Event('input',{bubbles:true}));time.dispatchEvent(new Event('change',{bubbles:true}));
 await tick();
 document.querySelector<HTMLButtonElement>('.templates button')!.click();await tick();
 expect(prompt.value).toContain('风险与求助');
 expect(range.value).toBe('all');
 expect(time.value).toBe('14:25');
 expect(document.querySelector<HTMLSelectElement>('.timing select')!.value).toBe('daily');
});

it('shows the model and actual job progress in both task views',async()=>{
 const task={id:'job',name:'日报',prompt:'进度',template:'custom',day:0,time:'17:00',sources:['/kb'],output:'/kb',range:'all',enabled:true};
 const progress={stage:'summarizing',model:'active-model',elapsed:67,read:30,total:30,batch:3,batches:8,characters:227};
 invoke.mockImplementation(async(_, {action})=>{
  if(action.kind==='progress'&&action.id==='job')return progress;
  return {tasks:[{task,status:'running'}],results:[],templates:[]}
 });
 app=mount(ScheduledTasks,{target:document.body,props:{model:'default-model',roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('.job-progress')?.textContent).toContain('正在归纳资料，已完成 3/8 批'));
 const status=document.querySelector('.job-progress')!.textContent;
 expect(status).toContain('active-model');
 expect(status).toContain('已读取 30/30 份资料');
 expect(status).toContain('01:07');
 expect(status).toContain('已生成 227 个字符');
 document.querySelector<HTMLButtonElement>('nav button')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.recent-progress')?.textContent).toContain('active-model'));
 expect(document.querySelector('.recent-progress')?.textContent).toContain('日报');
});

it('streams only the active draft, keeps progress visible and replaces the stream with the completed report',async()=>{
 const task={id:'job',name:'日报',prompt:'进度',template:'custom',day:0,time:'17:00',sources:['/kb'],output:'/kb',range:'all',enabled:true};
 let finish!:(value:unknown)=>void;
 const pending=new Promise(resolve=>finish=resolve);
 invoke.mockImplementation(async(_, {action})=>{
  if(action.kind==='estimate')return {count:1,batches:1,request_inputs:[900],input_tokens:900,output_tokens:512,model:'test-model'};
  if(action.kind==='preview')return pending;
  if(action.kind==='progress')return {stage:'writing',model:'test-model',elapsed:4,read:1,total:1,batch:0,characters:46};
  return {tasks:[{task,status:'ready'}],results:[],templates:[]}
 });
 const onOpenSource=vi.fn();
 app=mount(ScheduledTasks,{target:document.body,props:{onOpenSource,model:'test-model',roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('[title="编辑任务"]')).toBeTruthy());
 document.querySelector<HTMLButtonElement>('[title="编辑任务"]')!.click();await tick();
 expect(document.querySelector<HTMLSelectElement>('.actions .model')?.selectedOptions[0].textContent).toContain('test-model');
 document.querySelector<HTMLButtonElement>('.try')!.click();
 await vi.waitFor(()=>expect(document.querySelector<HTMLButtonElement>('.dialog-footer .primary')?.disabled).toBe(false));
 document.querySelector<HTMLButtonElement>('.dialog-footer .primary')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.trial-progress')?.textContent).toContain('已生成 46 个字符'));
 const preview=invoke.mock.calls.find(([,args])=>args.action.kind==='preview')![1].action;
 expect(invoke).toHaveBeenCalledWith('scheduled_tasks',{action:{kind:'progress',id:'preview:'+preview.preview_id}});
 const id='preview:'+preview.preview_id;
 delta({payload:{id:'preview:other',text:'另一份试写'}});
 delta({payload:{id,text:'## 交付\n\n已完成[S78][[F'}});
 const article=()=>document.querySelector('.trial article')?.textContent;
 await vi.waitFor(()=>expect(article()).toContain('已完成'));
 expect(article()).not.toMatch(/另一份试写|\[\[F/);
 expect(document.querySelector('.trial article h2')?.textContent).toBe('交付');
 delta({payload:{id,text:'1]]，待验收。'}});
 await vi.waitFor(()=>expect(article()).toContain('已完成，待验收。'));
 expect(document.querySelector('.trial-progress')).toBeTruthy();
 delta({payload:{id,text:'延迟渲染'}});
 const source={id:1,path:'/kb/source.md',text:'交付进度',hash:'h',start_line:3,end_line:3,start_byte:5,end_byte:17};
 finish({path,body:'本周进展[1]',count:1,sources:[source]});
 await vi.waitFor(()=>expect(document.querySelector('.trial article')?.textContent).toContain('本周进展'));
 expect(document.querySelector('.trial-progress')).toBeNull();
 expect(unlisten).toHaveBeenCalledTimes(1);
 expect(article()).toBe('本周进展1');
 document.querySelector<HTMLButtonElement>('.trial article .citation')!.click();
 expect(onOpenSource).toHaveBeenCalledWith({source,state:'intact'});
});

it('deletes only the confirmed task from management and keeps previous results',async()=>{
 const task={id:'first',name:'周报',prompt:'总结',template:'custom',day:0,time:'09:00',sources:['/kb'],output:'/kb',range:'all',enabled:true};
 const results=[{task:task.id,title:task.name,created:1,path,excerpt:'进展'}];
 const row={task,status:'ready'};
 const other={task:{...task,id:'other',name:'简报'},status:'ready'};
 invoke.mockImplementation(async(_,{action})=>{
  if(action.kind==='list')return {tasks:[other,row],results,templates:[]};
  if(action.kind==='remove')return {tasks:[other],results,templates:[]};
  throw Error(action.kind);
 });
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit:vi.fn(),onAdd:vi.fn(),resume:{tab:'manage',filter:'',scroll:0}}});
 const click=async(selector:string)=>{document.querySelector<HTMLButtonElement>(selector)!.click();await tick()};
 const remove='.job:last-child [title="删除任务"]';
 await vi.waitFor(()=>expect(document.querySelector(remove)).toBeTruthy());
 await click(remove);
 expect(document.querySelector('.scheduled-dialog .content')?.textContent).toContain('确定删除「周报」');
 expect(document.querySelector('.composer-grid')).toBeNull();
 await click('.dialog-footer button:first-child');
 await vi.waitFor(()=>expect(document.querySelector('.scheduled-dialog')).toBeNull());
 expect(invoke).toHaveBeenCalledTimes(1);
 expect(document.querySelectorAll('.job')).toHaveLength(2);
 await click(remove);
 await click('.dialog-footer .danger');
 await vi.waitFor(()=>expect(document.querySelectorAll('.job')).toHaveLength(1));
 expect(invoke).toHaveBeenLastCalledWith('scheduled_tasks',{action:{kind:'remove',id:'first'}});
 expect(document.querySelector('.task-name')?.textContent).toBe('简报');
 await click('nav button:first-child');
 expect(document.querySelector('.result-row')?.textContent).toContain('周报');
});

it('keeps the task editor open when its delete dialog is dismissed',async()=>{
 const task={id:'t',name:'周报',prompt:'总结',template:'custom',day:0,time:'09:00',sources:['/kb'],output:'/kb',range:'all',enabled:true};
 invoke.mockResolvedValue({tasks:[{task,status:'ready'}],results:[],templates:[]});
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 const click=async(selector:string)=>{document.querySelector<HTMLButtonElement>(selector)!.click();await tick()};
 await vi.waitFor(()=>expect(document.querySelector('.task-name')).toBeTruthy());
 await click('.task-name');
 await click('.actions [title="删除任务"]');
 await click('.scheduled-dialog [aria-label="关闭"]');
 await vi.waitFor(()=>expect(document.querySelector('.scheduled-dialog')).toBeNull());
 expect(document.querySelector('#task-prompt')).toBeTruthy();
 expect(invoke).toHaveBeenCalledTimes(1);
});

it('estimates the selected model before sending anything and keeps the selection on cancel and save',async()=>{
 const task={id:'one',name:'周报',prompt:'总结',template:'custom',day:0,time:'09:00',sources:['/kb'],output:'/kb',range:'all',enabled:true};
 invoke.mockImplementation(async(_,{action})=>{
  if(action.kind==='estimate')return {model:action.task.model,count:100,batches:8,request_inputs:[5100,5100,5100,5100,5100,5100,5100,5100,207],input_tokens:41007,output_tokens:1024};
  if(action.kind==='list'||action.kind==='save')return {tasks:[{task,status:'ready'}],results:[],templates:[]};
  throw Error(action.kind)
 });
 app=mount(ScheduledTasks,{target:document.body,props:{prices:{writer:{input_cost_per_token:0.000001,output_cost_per_token:0.000002}},model:'standard',models:['standard','writer'],roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('[title="编辑任务"]')).toBeTruthy());
 const click=async(selector:string)=>{document.querySelector<HTMLButtonElement>(selector)!.click();await tick()};
 await click('[title="编辑任务"]');
 const field=document.querySelector<HTMLSelectElement>('.model')!;
 expect(field.value).toBe('standard');
 expect(Array.from(field.options,o=>o.text)).toEqual(['standard','writer']);
 field.value='writer';field.dispatchEvent(new Event('change',{bubbles:true}));await tick();
 await click('.try');
 await vi.waitFor(()=>expect(document.querySelector('.usage')?.textContent).toContain('100 份资料 · 8 批'));
 expect(document.querySelector('.usage')?.textContent).toContain('writer');
 expect(document.querySelector('.usage')?.textContent).toContain('41,007 Token');
 await vi.waitFor(()=>expect(document.querySelector('.trial-cost')?.textContent).toContain('$0.0676'));
 await click('.dialog-footer button');
 await vi.waitFor(()=>expect(document.querySelector('.scheduled-dialog')).toBeNull());
 expect(field.value).toBe('writer');
 await click('.submit');
 expect(invoke.mock.calls.map(([,args])=>args.action.kind)).toEqual(['list','estimate','save']);
 expect(invoke.mock.calls[2][1].action.task.model).toBe('writer');
});

it('keeps a removed model visible and blocks writing until a fresh estimate succeeds',async()=>{
 const task={id:'old',model:'removed',name:'简报',prompt:'总结',template:'custom',day:0,time:'09:00',sources:['/kb'],output:'/kb',range:'all',enabled:true};
 invoke.mockImplementation(async(_,{action})=>{
  if(action.kind==='list')return {tasks:[{task,status:'ready'}],results:[],templates:[]};
  if(action.kind==='estimate')throw '请先在设置中添加这个问答模型';
  throw Error(action.kind)
 });
 app=mount(ScheduledTasks,{target:document.body,props:{model:'default',roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('[title="编辑任务"]')).toBeTruthy());
 document.querySelector<HTMLButtonElement>('[title="编辑任务"]')!.click();await tick();
 expect(document.querySelector<HTMLSelectElement>('.model')?.value).toBe('removed');
 document.querySelector<HTMLButtonElement>('.try')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.scheduled-dialog [role="alert"]')?.textContent).toContain('请先在设置中添加这个问答模型'));
 expect(document.querySelector<HTMLButtonElement>('.dialog-footer .primary')?.disabled).toBe(true);
 expect(invoke.mock.calls.map(([,args])=>args.action.kind)).toEqual(['list','estimate']);
});

it.each([false,true])('shows only the selected task’s runs and respects cost estimates (%s)',async enabled=>{
 const onEdit=vi.fn();
 const task={id:'weekly',name:'周报',template:'custom',day:1,time:'09:00',sources:['/kb'],enabled:true};
 const report={task:task.id,title:task.name,created:7,path,excerpt:'进展'};
 const usage={model:'demo',calls:[[2000,100],[1000,100]]};
 const run={started:6,elapsed_ms:1500,status:'complete',report_created:7,usage};
 const prices=enabled?{demo:{input_cost_per_token:0.001,input_cost_per_token_above_1k_tokens:0.002,output_cost_per_token:0.01}}:undefined;
 invoke.mockImplementation(async(_,{action})=>{
  if(action.kind==='list')return {tasks:[{task,status:'complete'},{task:{...task,id:'copy'},status:'ready'}],templates:[],
   results:[report,{...report,created:1,path:'/kb/旧文档.md'},{...report,task:'other',created:2}]};
  if(action.kind==='history')return action.id==='copy'?[]:[run,
   {...run,started:5,status:'failed',report_created:null,usage:null,error:'模型请求超时'},
   {...run,started:4,status:'unchanged',report_created:null,usage:null},
   {...run,started:3,report_created:3,usage:{...usage,calls:[[10,1],[5,null]]}}];
  throw Error(action.kind);
 });
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],prices,onEdit,onAdd:vi.fn(),resume:{tab:'manage',filter:'',scroll:0}}});
 await vi.waitFor(()=>expect(document.querySelectorAll('.job .history')).toHaveLength(2));
 expect(invoke).toHaveBeenCalledTimes(1);
 expect(document.querySelector('.job')?.textContent).not.toContain('.md');
 document.querySelectorAll<HTMLButtonElement>('.job .history')[1].click();
 await vi.waitFor(()=>expect(document.querySelector('.runs')?.textContent).toContain('还没有运行记录'));
 document.querySelector<HTMLButtonElement>('.task-history .icon-button')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.task-history')).toBeNull());
 document.querySelector<HTMLButtonElement>('.job .history')!.click();
 await vi.waitFor(()=>expect(document.querySelectorAll('.runs tbody tr')).toHaveLength(5));
 expect(invoke).toHaveBeenCalledWith('scheduled_tasks',{action:{kind:'history',id:'weekly'}});
 const text=document.querySelector('.runs')!.textContent!;
 for(const label of ['1.5s','模型请求超时','没有更新的文件','文档不可用'])expect(text).toContain(label);
 expect(text.includes('预估费用')).toBe(enabled);
 expect(text.match(/\$[\d.]+/g)??[]).toEqual(enabled?['$7.00']:[]);
 expect(document.querySelectorAll('.runs button')).toHaveLength(2);
 document.querySelector<HTMLButtonElement>('.runs button')!.click();
 expect(onEdit).toHaveBeenCalledWith(path,expect.objectContaining({tab:'manage'}));
});

it('refreshes open history when a run finishes between two list updates',async()=>{
 const task={id:'daily',name:'简报',sources:['/kb'],day:0,time:'09:00',template:'custom'};
 let lastRun=1;
 const history=vi.fn(()=>Array.from({length:lastRun},(_,i)=>({started:i,elapsed_ms:64,status:'unchanged',report_created:null,usage:null})));
 invoke.mockImplementation(async(_,{action})=>action.kind==='history'?history():{
  tasks:[{task,status:'unchanged',last_run:lastRun}],results:[],templates:[]
 });
 vi.useFakeTimers({toFake:['setInterval','clearInterval']});
 try{
  app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
  await vi.waitFor(()=>expect(document.querySelector('.job .history')).toBeTruthy());
  document.querySelector<HTMLButtonElement>('.job .history')!.click();
  await vi.waitFor(()=>expect(document.querySelectorAll('.runs tbody tr')).toHaveLength(1));
  await vi.advanceTimersByTimeAsync(3000);
  expect(history).toHaveBeenCalledTimes(1);
  lastRun++;
  await vi.advanceTimersByTimeAsync(3000);
  await vi.waitFor(()=>expect(document.querySelectorAll('.runs tbody tr')).toHaveLength(2));
  expect(history).toHaveBeenCalledTimes(2);
 }finally{vi.useRealTimers()}
});

it('近期结果右键定位文件，文件失效后仍可手动删除单条记录',async()=>{
 const report={task:'t',title:'周报',created:1,path,excerpt:'项目进度'};
 const other={...report,task:'s',title:'日报',path:'/kb/日报.md',created:2};
 const onEdit=vi.fn();
 let results=[report,other];
 invoke.mockImplementation(async(command,{action})=>{
  if(command==='reveal_path')throw Error('原文件已不存在');
  expect(command).toBe('scheduled_tasks');
  if(action.kind==='remove_result'){
   expect(action).toEqual({kind:'remove_result',path,task:'t',created:1});
   results=[other];
  }else expect(action.kind).toBe('list');
  return {tasks:[],templates:[],results}
 });
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit,onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelectorAll('.result-row')).toHaveLength(2));
 const select=document.querySelector<HTMLSelectElement>('.tools select')!;
 select.value='t';select.dispatchEvent(new Event('change'));await tick();
 const context=async(text:string)=>{
  document.querySelector('.result-row')!.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,clientX:120,clientY:160}));
  await vi.waitFor(()=>expect(document.querySelector('#context-menu')?.textContent).toContain(text));
  const item=[...document.querySelectorAll<HTMLElement>('#context-menu [role=menuitem]')].find(i=>i.textContent?.trim()===text)!;
  item.click();
  await vi.waitFor(()=>expect(document.querySelector('#context-menu')).toBeNull());
 };
 await context(/Mac/i.test(navigator.userAgent)?'在 Finder 中打开':'在文件资源管理器中打开');
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('reveal_path',{path}));
 expect(document.querySelector('.result-row')?.textContent).toContain('周报');
 await context('删除记录');
 const dialog=()=>document.querySelector('[role=dialog]');
 await vi.waitFor(()=>expect(dialog()?.textContent).toContain('周报 A.md'));
 dialog()!.querySelector<HTMLButtonElement>('.dialog-footer button')!.click();
 await vi.waitFor(()=>expect(dialog()).toBeNull());
 expect(results).toHaveLength(2);
 await context('删除记录');
 await vi.waitFor(()=>expect(dialog()).toBeTruthy());
 dialog()!.querySelector<HTMLButtonElement>('.danger')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.result-row')?.textContent).toContain('日报'));
 expect(results).toEqual([other]);
 expect(onEdit).not.toHaveBeenCalled();
 expect(document.querySelector('.report-line [aria-label="下载"]')).toBeTruthy();
});
