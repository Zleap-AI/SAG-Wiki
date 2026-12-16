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

it('opens the editor directly from a result and remembers the list',async()=>{
 const onEdit=vi.fn();
 invoke.mockImplementation(async(command)=>{
  if(command==='scheduled_tasks')return {tasks:[],templates:[],results:[{task:'t',title:'周报',created:1,path,excerpt:'本周进度'}]};
  if(command==='read_document')return doc;
  if(command==='load_image')return image;
  throw Error(command)
 });
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit,onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('.result-row')).toBeTruthy());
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
  if(args.action.kind==='preview')return {...doc,count:1};
  return {tasks:[{task,status:'ready'}],results:[],templates:[]}
 });
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('[title="复制任务"]')).toBeTruthy());
 document.querySelector<HTMLButtonElement>('[title="复制任务"]')!.click();await tick();
 expect(document.querySelector<HTMLInputElement>('.title-field input')?.value).toBe('周报（副本）');
 document.querySelector<HTMLButtonElement>('.try')!.click();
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

it('shows six practical presets separately from the full instructions and keeps manual settings',async()=>{
 invoke.mockResolvedValue({tasks:[],results:[],templates:[]});
 app=mount(ScheduledTasks,{target:document.body,props:{roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelectorAll('.starters button')).toHaveLength(6));
 const starters=Array.from(document.querySelectorAll<HTMLButtonElement>('.starters button'));
 expect(starters.map(button=>button.querySelector('strong')?.textContent)).toEqual(['项目周报','会议汇总','订阅简报','Agent 复盘','用户反馈','阅读笔记']);
 starters[3].click();await tick();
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
 const progress={stage:'summarizing',model:'active-model',elapsed:67,read:14,total:30,batch:3,characters:227};
 invoke.mockImplementation(async(_, {action})=>{
  if(action.kind==='progress'&&action.id==='job')return progress;
  return {tasks:[{task,status:'running'}],results:[],templates:[]}
 });
 app=mount(ScheduledTasks,{target:document.body,props:{model:'default-model',roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('.job-progress')?.textContent).toContain('正在归纳第 3 批资料'));
 const status=document.querySelector('.job-progress')!.textContent;
 expect(status).toContain('active-model');
 expect(status).toContain('已读取 14/30 份资料');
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
  if(action.kind==='preview')return pending;
  if(action.kind==='progress')return {stage:'writing',model:'test-model',elapsed:4,read:1,total:1,batch:0,characters:46};
  return {tasks:[{task,status:'ready'}],results:[],templates:[]}
 });
 app=mount(ScheduledTasks,{target:document.body,props:{model:'test-model',roots:[],onEdit:vi.fn(),onAdd:vi.fn()}});
 await vi.waitFor(()=>expect(document.querySelector('[title="编辑任务"]')).toBeTruthy());
 document.querySelector<HTMLButtonElement>('[title="编辑任务"]')!.click();await tick();
 expect(document.querySelector('.actions .model')?.textContent).toBe('test-model');
 document.querySelector<HTMLButtonElement>('.try')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.trial-progress')?.textContent).toContain('已生成 46 个字符'));
 const preview=invoke.mock.calls.find(([,args])=>args.action.kind==='preview')![1].action;
 expect(invoke).toHaveBeenCalledWith('scheduled_tasks',{action:{kind:'progress',id:'preview:'+preview.preview_id}});
 const id='preview:'+preview.preview_id;
 delta({payload:{id:'preview:other',text:'另一份试写'}});
 delta({payload:{id,text:'## 交付\n\n已完成[[F'}});
 const article=()=>document.querySelector('.trial article')?.textContent;
 await vi.waitFor(()=>expect(article()).toContain('已完成'));
 expect(article()).not.toMatch(/另一份试写|\[\[F/);
 expect(document.querySelector('.trial article h2')?.textContent).toBe('交付');
 delta({payload:{id,text:'1]]，待验收。'}});
 await vi.waitFor(()=>expect(article()).toContain('已完成，待验收。'));
 expect(document.querySelector('.trial-progress')).toBeTruthy();
 delta({payload:{id,text:'延迟渲染'}});
 finish({path,body:'本周进展',count:1});
 await vi.waitFor(()=>expect(document.querySelector('.trial article')?.textContent).toContain('本周进展'));
 expect(document.querySelector('.trial-progress')).toBeNull();
 expect(unlisten).toHaveBeenCalledTimes(1);
 expect(article()).toBe('本周进展');
});
