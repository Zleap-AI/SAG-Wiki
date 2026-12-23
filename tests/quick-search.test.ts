// @vitest-environment happy-dom
import {afterEach,beforeEach,describe,expect,it,vi} from 'vitest';
import {mount,unmount,tick} from 'svelte';
import QuickSearch from '../src/QuickSearch.svelte';
import QuickSearchSettings from '../src/components/QuickSearchSettings.svelte';
import {shortcutFromKey} from '../src/lib/quick-search';
import type {Candidate,QuickSearchHit} from '../src/lib/types';
const {invoke,events}=vi.hoisted(()=>({invoke:vi.fn(),events:new Map<string,(event?:{payload:unknown})=>void>()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async(name,handler)=>{events.set(name,handler);return()=>events.delete(name)})}));
const hit=(id:number):Candidate=>({id,document_id:id,path:`/notes/${id}.md`,title:`${id}.md`,heading:'',content:`匹配内容 ${id}`,start_line:1,end_line:1,source_ranges:[[1,1]],source_spans:[],bm25:0,score:1,order:id,hash:'same'});
const output=(id:number)=>({results:[hit(id),hit(id+1)],terms:[],trace:[],conversation:null});
const quickOutput=(hits:QuickSearchHit[],terms:string[]=[])=>({
 hits,terms,pagination:{total:hits.length,page:1,page_size:20}
});
const quickHits=(id:number)=>quickOutput(output(id).results.map(candidate=>({candidate})));
let app:ReturnType<typeof mount>;
beforeEach(()=>{
 invoke.mockReset();events.clear();
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return {language:'zh-CN',theme:'light',answer:{model:'answer'},jev:{model:'jev',url:'http://localhost',has_key:true}};
  if(command==='list_roots')return [{path:'/notes',name:'笔记',status:'ready'}];
  if(command==='get_quick_search')return {preferences:{enabled:true,shortcut:'CommandOrControl+Shift+Space'},error:null};
  if(command==='search_quick')return quickHits(1);
  if(command==='run_query')return output(1);
  if(command==='read_document'){const id=Number(args.path.match(/(\d+)\.md$/)[1]);return {path:args.path,name:`${id}.md`,body:`匹配内容 ${id}`,hash:'same'};}
 });
});
afterEach(async()=>{if(app)await unmount(app);document.body.innerHTML='';vi.useRealTimers();});
async function setup(){app=mount(QuickSearch,{target:document.body});await vi.waitFor(()=>expect(document.activeElement?.getAttribute('aria-label')).toBe('快捷搜索关键词'));}
function type(text:string){const input=document.querySelector('input')!;input.value=text;input.dispatchEvent(new Event('input',{bubbles:true}));return input;}
function key(key:string,target:EventTarget=document.querySelector('input')!,options:KeyboardEventInit={}){target.dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true,...options}));}
async function search(text='测试'){const input=type(text);key('Enter',input);await vi.waitFor(()=>expect(document.querySelectorAll('[role=option]')).toHaveLength(2));}
describe('快捷搜索',()=>{
 it.each([['ja','ショートカット検索'],['zh-TW','快捷搜尋'],['ko','단축키 검색'],['es','Búsqueda rápida']])
 ('updates an open shortcut search window after the saved language changes to %s',async(locale,label)=>{
  await setup();
  events.get('interface-language-changed')!({payload:locale});
  await tick();
  expect(document.documentElement.lang).toBe(locale);
  expect(document.querySelector('main')?.getAttribute('aria-label')).toBe(label);
 });

 it('keeps a saved language change received while the initial roots are loading',async()=>{
  const original=invoke.getMockImplementation()!;
  let finishRoots!:(roots:unknown)=>void;
  invoke.mockImplementation((command,args)=>command==='list_roots'
   ?new Promise(resolve=>{finishRoots=resolve})
   :original(command,args));
  app=mount(QuickSearch,{target:document.body});
  await vi.waitFor(()=>expect(finishRoots).toBeDefined());
  events.get('interface-language-changed')!({payload:'ja'});
  await tick();
  expect(document.documentElement.lang).toBe('ja');
  finishRoots([]);
  await vi.waitFor(()=>expect(document.activeElement?.tagName).toBe('INPUT'));
  expect(document.documentElement.lang).toBe('ja');
 });
 it('最多展示十个文件，点击或方向键只更新右侧高亮预览',async()=>{
  await setup();const base=invoke.getMockImplementation()!;
  invoke.mockImplementation((c,a)=>c==='search_quick'?Promise.resolve(quickOutput(Array.from({length:12},(_,i)=>({candidate:hit(i+1)})),['匹配'])):base(c,a));
  type('匹配');key('Enter');await vi.waitFor(()=>expect(document.querySelectorAll('[role=option]')).toHaveLength(10));
  document.querySelectorAll<HTMLButtonElement>('[role=option]')[8].click();await tick();
  await vi.waitFor(()=>expect(document.querySelector('.quick-preview .search-hit')?.textContent).toContain('匹配内容 9'));
  expect(invoke.mock.calls.some(([c])=>c==='open_quick_search_result')).toBe(false);
  key('ArrowDown');await tick();
  await vi.waitFor(()=>expect(document.querySelector('.quick-preview .search-hit')?.textContent).toContain('匹配内容 10'));
  expect(invoke.mock.calls.filter(([c])=>c==='search_quick')).toHaveLength(1);
 });
 it('默认只调用本地检索，去重展示并用方向键及回车打开原文',async()=>{
  await setup();await search();
  expect(invoke).toHaveBeenCalledWith('search_quick',expect.objectContaining({query:'测试',scope:[],page:1}));
  expect(invoke.mock.calls.some(([c])=>c==='summarize_search')).toBe(false);
  key('ArrowDown');await tick();key('Enter');await tick();
  expect(invoke).toHaveBeenCalledWith('open_quick_search_result',{request:{query:'测试',candidate:hit(2),deep:false}});
 });
 it('快捷搜索沿用后端正文优先顺序，并预览转换文档',async()=>{
  await setup();
  const base=invoke.getMockImplementation()!;
  const original='/notes/budget-2026.pdf';
  const converted={...hit(1),source_path:original};
  const folder={path:'/notes/BudgetArchive',name:'BudgetArchive',directory:true,symlink:false};
  invoke.mockImplementation((command,args)=>command==='search_quick'
   ?Promise.resolve(quickOutput([{candidate:converted},{candidate:hit(2)},{entry:folder}],['匹配']))
   :base(command,args));
  type('udget');key('Enter');
  const titles=()=>[...document.querySelectorAll('[role=option] strong')].map(element=>element.textContent);
  await vi.waitFor(()=>expect(titles()).toEqual(['budget-2026.pdf','2.md','BudgetArchive']));
  expect(invoke).toHaveBeenCalledWith('search_quick',expect.objectContaining({query:'udget',scope:[],page:1}));
  await vi.waitFor(()=>expect(document.querySelector('.quick-preview .search-hit')?.textContent).toContain('匹配内容 1'));
  key('Enter');
  expect(invoke).toHaveBeenCalledWith('open_quick_search_result',{request:{query:'udget',candidate:converted,deep:false}});
  document.querySelector<HTMLButtonElement>('.quick-input-row .open-original')!.click();
  expect(invoke).toHaveBeenCalledWith('open_source_file',{path:original});
  key('ArrowUp');await tick();key('Enter');
  expect(invoke).toHaveBeenCalledWith('open_quick_search_result',{request:{query:'udget',candidate:null,deep:false,entry:folder}});
  expect(document.querySelector('.quick-input-row .open-original')).toBeNull();
 });
 it('正文结果排在前面，选中仅名称命中的图片也能预览',async()=>{
  await setup();const base=invoke.getMockImplementation()!;
  const entries=Array.from({length:10},(_,index)=>({path:`/notes/photo-${index}.png`,name:`photo-${index}.png`,directory:false,symlink:false}));
  invoke.mockImplementation((command,args)=>command==='search_quick'?Promise.resolve(quickOutput([{candidate:hit(1)},{candidate:hit(2)},...entries.map(entry=>({entry}))]))
   :command==='load_image'?Promise.resolve('data:image/png;base64,AA=='):base(command,args));
  type('photo');key('Enter');
  await vi.waitFor(()=>expect(document.querySelector('.quick-preview-heading strong')?.textContent).toBe('1.md'));
  const rows=document.querySelectorAll<HTMLButtonElement>('[role=option]');
  expect(rows).toHaveLength(10);
  expect(rows[0].textContent).toContain('1.md');
  expect(rows[1].textContent).toContain('2.md');
  expect(rows[2].textContent).toContain('photo-0.png');
  rows[2].click();
  await vi.waitFor(()=>expect(document.querySelector('.quick-preview img')?.getAttribute('alt')).toBe('photo-0.png'));
  expect(invoke).toHaveBeenCalledWith('load_image',{path:'/notes/photo-0.png'});
 });
 it('深入检索只在点击后执行，完整搜索交给主窗口',async()=>{
  await setup();await search();
  [...document.querySelectorAll('button')].find(b=>b.textContent==='深入检索')!.click();
  await vi.waitFor(()=>expect(invoke.mock.calls.filter(([c])=>c==='run_query').at(-1)![1].query.kind).toBe('deep_search'));
  key('Enter',undefined,{ctrlKey:true});await tick();
  expect(invoke).toHaveBeenCalledWith('open_quick_search_result',{request:{query:'测试',candidate:null,deep:true}});
 });
 it('深入检索过程中展示后端阶段、进度与心跳状态',async()=>{
  await setup();await search();
  const base=invoke.getMockImplementation()!;
  let resolveDeep!:(value:unknown)=>void;
  invoke.mockImplementation((command,args)=>command==='run_query'&&args.query.kind==='deep_search'
   ?new Promise(resolve=>{resolveDeep=resolve;})
   :base(command,args));
  [...document.querySelectorAll('button')].find(b=>b.textContent==='深入检索')!.click();
  await vi.waitFor(()=>expect(resolveDeep).toBeDefined());
  const queryId=invoke.mock.calls.find(([c,a])=>c==='run_query'&&a.query.kind==='deep_search')![1].query.id;
  events.get('query-progress')!({payload:{
   id:queryId,stage:'Jev 正在判断相关原文',count:60,delta:null,
   search:{round:1,total_rounds:2,completed:1,total:2,elapsed_ms:6500,heartbeat:true,detail:'模型响应较慢，正在第 1 次重试'},
  }});
  await tick();
  const status=document.querySelector('.quick-message')!;
  expect(status.getAttribute('data-heartbeat')).toBe('1');
  expect(status.textContent).toContain('正在按相关性排序');
  expect(status.textContent).toContain('第 1/2 轮');
  expect(status.textContent).toContain('已完成 1/2 批');
  expect(status.textContent).toContain('后台运行中');
  expect(status.textContent).toContain('模型响应较慢，正在第 1 次重试');
  resolveDeep(output(1));
  await vi.waitFor(()=>expect(document.querySelectorAll('[role=option]')).toHaveLength(2));
 });
 it('新查询清除旧结果，晚到结果不能覆盖新查询',async()=>{
  await setup();let resolve!:(value:unknown)=>void;const base=invoke.getMockImplementation()!;
  invoke.mockImplementation((c,a)=>c==='search_quick'&&a.query==='旧问题'?new Promise(r=>resolve=r):base(c,a));
  type('旧问题');key('Enter');await vi.waitFor(()=>expect(resolve).toBeDefined());
  type('新问题');key('Enter');await vi.waitFor(()=>expect(document.querySelectorAll('[role=option]')).toHaveLength(2));
  resolve(quickHits(9));await tick();await tick();expect(document.querySelector('[role=option]')!.textContent).toContain('1.md');
  expect(invoke.mock.calls.some(([c])=>c==='cancel_query')).toBe(true);
 });
 it('中文组合输入的回车不触发搜索或打开',async()=>{
  await setup();const input=type('拼音');input.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));key('Enter',input,{isComposing:true});await tick();
  expect(invoke.mock.calls.some(([c])=>c==='search_quick'||c==='run_query'||c==='open_quick_search_result')).toBe(false);
  input.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));key('Enter',input);await tick();
  expect(invoke.mock.calls.some(([c])=>c==='open_quick_search_result')).toBe(false);
 });
 it('Esc 隐藏；失焦通知取消查询并屏蔽迟到结果；再打开重新聚焦',async()=>{
  await setup();let resolve!:(value:unknown)=>void;const base=invoke.getMockImplementation()!;
  invoke.mockImplementation((c,a)=>c==='search_quick'?new Promise(r=>resolve=r):base(c,a));
  type('测试');key('Enter');await vi.waitFor(()=>expect(resolve).toBeDefined());key('Escape');await tick();expect(invoke).toHaveBeenCalledWith('hide_quick_search',undefined);
  events.get('quick-search-hidden')!();resolve(quickHits(8));await tick();await tick();expect(document.querySelector('[role=option]')).toBeNull();
  events.get('quick-search-shown')!();await vi.waitFor(()=>expect(document.activeElement?.tagName).toBe('INPUT'));
 });
});
describe('快捷键设置',()=>{
 it('记录组合键并保存，冲突错误明确显示且保留用户选择',async()=>{
  app=mount(QuickSearchSettings,{target:document.body});await vi.waitFor(()=>expect(document.querySelector<HTMLInputElement>('#quick-search-shortcut')!.disabled).toBe(false));
  const input=document.querySelector<HTMLInputElement>('#quick-search-shortcut')!;input.focus();key('k',input,{code:'KeyK',ctrlKey:true,shiftKey:true});await tick();
  const base=invoke.getMockImplementation()!;invoke.mockImplementation((c,a)=>c==='save_quick_search'?Promise.reject(new Error('快捷键已占用')):base(c,a));
  [...document.querySelectorAll('button')].find(b=>b.textContent==='应用快捷键')!.click();await vi.waitFor(()=>expect(document.querySelector('[role=alert]')!.textContent).toContain('快捷键已占用'));
  expect(invoke).toHaveBeenCalledWith('save_quick_search',{preferences:{enabled:true,shortcut:'Control+Shift+KeyK'}});
  expect(input.value).toContain('K');
 });
 it('忽略纯修饰键和中文组合输入',()=>{
  expect(shortcutFromKey(new KeyboardEvent('keydown',{key:'Control',code:'ControlLeft',ctrlKey:true}))).toBeNull();
  expect(shortcutFromKey(new KeyboardEvent('keydown',{key:'k',code:'KeyK',ctrlKey:true,isComposing:true}))).toBeNull();
 });
});
