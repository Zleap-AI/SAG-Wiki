// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import App from '../src/App.svelte';
const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async()=>()=>{})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{}})}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:vi.fn()}));
let app:ReturnType<typeof mount>;
afterEach(async()=>{await unmount(app);document.body.innerHTML='';localStorage.clear();vi.clearAllMocks()});
async function setup(){
 invoke.mockImplementation(async(command)=>command==='get_settings'?{theme:'light',start_page:'search',editor_size:15,answer:{model:'test',models:['test'],has_key:false},jev:{model:'jev',has_key:true}}:command==='search_quick'?{hits:[],terms:[],pagination:{total:0,page:1,page_size:20}}:command==='summarize_search'?{text:'',evidence:[]}:command==='run_query'?{results:[],terms:[],trace:[],conversation:null}:[]);
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('[aria-label="搜索关键词"]')).not.toBeNull());
 const input=document.querySelector<HTMLInputElement>('[aria-label="搜索关键词"]')!;
 input.value='octx';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 return input;
}
it('搜索默认直接使用深入模式',async()=>{
 localStorage.removeItem('sag.search.mode');
 const input=await setup();
 input.closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));await tick();
 expect(invoke.mock.calls.find(([command])=>command==='run_query')![1].query.kind).toBe('deep_search');
});
it('名称搜索点击文件后在应用内读取，点击文件夹后进入文件页',async()=>{
 localStorage.setItem('sag.search.mode','search_names');
 const input=await setup();
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation((command,args)=>command==='search_entries'?Promise.resolve({
  entries:[
   {path:'/files/budget-2026.md',name:'budget-2026.md',directory:false,symlink:false},
   {path:'/files/BudgetArchive',name:'BudgetArchive',directory:true,symlink:false},
  ],pagination:{total:2,page:1,page_size:20}
 }):command==='read_document'?Promise.resolve({path:args.path,name:'budget-2026.md',body:'这是一篇仅名称匹配的文档。',hash:'same'}):base(command,args));
 input.value='udget';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 input.closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(document.querySelectorAll('.name-result')).toHaveLength(2));
 expect(invoke).toHaveBeenCalledWith('search_entries',expect.objectContaining({query:'udget'}));
 expect(invoke.mock.calls.some(([command])=>command==='run_query'||command==='summarize_search')).toBe(false);
 const [file,folder]=document.querySelectorAll<HTMLButtonElement>('.name-result');
 expect(file.textContent).toContain('budget-2026.md');
 file.click();
 await vi.waitFor(()=>expect(document.querySelector('.named-preview-dialog')?.textContent).toContain('这是一篇仅名称匹配的文档。'));
 expect(invoke).toHaveBeenCalledWith('read_document',{path:'/files/budget-2026.md'});
 expect(invoke.mock.calls.some(([command])=>command==='open_source_file')).toBe(false);
 const original=document.querySelector<HTMLButtonElement>('.named-preview-dialog .dialog-head .open-original')!;
 expect(original.nextElementSibling?.getAttribute('aria-label')).toBe('关闭');
 original.click();
 expect(invoke).toHaveBeenCalledWith('open_source_file',{path:'/files/budget-2026.md'});
 document.querySelector<HTMLButtonElement>('.named-preview-dialog [aria-label="关闭"]')!.click();
 await tick();folder.click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('list_entries',{path:'/files/BudgetArchive'}));
});
it('按名称可以翻到第 200 项之后，并保持已提交的查询',async()=>{
 localStorage.setItem('sag.search.mode','search_names');
 const input=await setup();
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation((command,args)=>{
  if(command!=='search_entries')return base(command,args);
  const start=(args.page-1)*20;
  return Promise.resolve({
   entries:Array.from({length:Math.min(20,203-start)},(_,index)=>{
    const name=`octx-${start+index+1}.md`;
    return {path:`/files/${name}`,name,directory:false,symlink:false};
   }),
   pagination:{total:203,page:args.page,page_size:20}
  });
 });
 input.closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(document.querySelector('.search-summary')?.textContent).toContain('203 个结果'));
 expect(document.querySelectorAll('.name-result')).toHaveLength(20);
 input.value='尚未提交';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 document.querySelector<HTMLButtonElement>('[aria-label="前往第 11 页"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.search-page-range')?.textContent).toContain('第 201–203 项'));
 expect(invoke).toHaveBeenCalledWith('search_entries',expect.objectContaining({query:'octx',page:11}));
 expect([...document.querySelectorAll('.result-name')].map(row=>row.textContent)).toEqual(['octx-201.md','octx-202.md','octx-203.md']);
 expect(document.querySelector<HTMLButtonElement>('[aria-label="下一页"]')!.disabled).toBe(true);
});

it('搜索框下方切换快速模式，已有查询自动重新搜索',async()=>{
 const input=await setup();
 const mode=document.querySelector<HTMLButtonElement>('.search-composer [aria-label="搜索模式"]');
 expect(mode).not.toBeNull();expect(mode!.textContent).toContain('深入');
 expect(document.querySelector('.search-composer [aria-label="搜索文件"]')).not.toBeNull();
 input.closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(document.querySelector('[aria-label="停止搜索"]')).toBeNull());
 mode!.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowDown',bubbles:true}));
 await vi.waitFor(()=>expect(document.querySelector('[role=option][data-value="search"]')).not.toBeNull());
 document.querySelector('[role=option][data-value="search"]')!.dispatchEvent(new PointerEvent('pointerup',{bubbles:true,pointerType:'mouse'}));
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('search_quick',expect.objectContaining({query:'octx',page:1})));
 expect(invoke.mock.calls.filter(([command])=>command==='run_query')).toHaveLength(1);
 expect(document.querySelector('.search-summary [aria-label="深入搜索"]')).toBeNull();
});
it('一百个文件分五页展示，合并同一文件的命中并保持后端排序',async()=>{
 const input=await setup();
 const hits=Array.from({length:100},(_,id)=>({id,document_id:id,path:`/files/${id}.md`,title:`file-${id}.md`,heading:'',content:'octx',start_line:1,end_line:1,source_ranges:[[1,1]],source_spans:[],bm25:-1,score:1-id/100,order:id,hash:'same'}));
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation((command,args)=>command==='run_query'?Promise.resolve({results:[...hits,{...hits[0],id:101}],terms:['octx'],trace:[],conversation:null}):command==='read_document'?Promise.resolve({path:args.path,name:'file.md',body:'octx',hash:'same'}):base(command,args));
 input.closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(document.querySelectorAll('.search-result')).toHaveLength(20));
 expect(document.querySelector('.search-result-more')!.textContent).toContain('2 处相关片段');
 const titles:string[]=[];
 for(let page=0;page<5;page++){
  await vi.waitFor(()=>expect(document.querySelector('.search-result strong')!.textContent).toBe(`file-${page*20}.md`));
  const rows=[...document.querySelectorAll('.search-result strong')].map(row=>row.textContent!);
  expect(rows).toEqual(hits.slice(page*20,(page+1)*20).map(hit=>hit.title));
  titles.push(...rows);
  if(page<4){document.querySelector<HTMLButtonElement>('[aria-label="下一页"]')!.click();await tick();}
 }
 expect(titles).toEqual(hits.map(hit=>hit.title));
 expect(document.querySelector<HTMLButtonElement>('[aria-label="下一页"]')!.disabled).toBe(true);
 expect(document.querySelector('.search-summary')!.textContent).toContain('100 个文件');
 expect(invoke.mock.calls.filter(([command])=>command==='run_query')).toHaveLength(1);
});

it('未配置 Jev 时默认改用快速模式，并提示深入需要配置',async()=>{
 localStorage.removeItem('sag.search.mode');
 invoke.mockImplementation(async(command)=>command==='get_settings'?{theme:'light',start_page:'search',editor_size:15,answer:{model:'test',models:['test'],has_key:true},jev:{model:'',has_key:false}}:command==='search_quick'?{hits:[],terms:[],pagination:{total:0,page:1,page_size:20}}:[]);
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('[aria-label="搜索关键词"]')).not.toBeNull());
 const input=document.querySelector<HTMLInputElement>('[aria-label="搜索关键词"]')!;
 input.value='octx';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 input.closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));await tick();
 expect(invoke).toHaveBeenCalledWith('search_quick',expect.objectContaining({query:'octx',page:1}));
 expect(document.querySelector<HTMLElement>('.search-mode')?.textContent).toContain('快速');
});
