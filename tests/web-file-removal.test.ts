// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import App from '../src/App.svelte';
import type {Candidate} from '../src/lib/types';

const {webRequest,events}=vi.hoisted(()=>({
 webRequest:vi.fn(),
 events:new EventTarget(),
}));
vi.mock('../src/lib/web-connection',async importOriginal=>({
 ...await importOriginal<typeof import('../src/lib/web-connection')>(),
 web:true,
 webRequest,
 webListen:(name:string,handler:()=>void)=>{
  events.addEventListener(name,handler);
  return()=>events.removeEventListener(name,handler);
 },
}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({})}));

let app:ReturnType<typeof mount>|undefined;
afterEach(async()=>{
 if(app)await unmount(app);
 app=undefined;
 document.body.innerHTML='';
 localStorage.clear();
 vi.clearAllMocks();
});

it('confirms removal of an indexed file and restores it from file settings',async()=>{
 const path='/project/report.txt';
 const hit:Candidate={
  id:1,document_id:1,path,title:'report.txt',heading:'',content:'release checklist preview',hash:'same',
  start_line:1,end_line:1,source_ranges:[[1,1]],source_spans:[],bm25:-1,score:0,order:1,
 };
 let removed=false;
 const entries=[
  {path,name:'report.txt',directory:false,symlink:false},
  {path:'/project/draft.bin',name:'draft.bin',directory:false,symlink:false},
  {path:'/project/folder',name:'folder',directory:true,symlink:false},
 ];
 webRequest.mockImplementation(async({operation,args})=>{
  if(operation==='get_settings')return {
   theme:'light',language:'zh-CN',start_page:'ask',editor_size:15,show_hidden:false,watch:true,
   excluded:[],answer:{model:'test',models:['test']},jev:{model:'test',models:[]},
   retrieval:{chunk_chars:512},search_summary_enabled:false,
  };
  if(operation==='list_roots')return [{path:'/project',name:'project',status:'ready',count:removed?0:1}];
  if(operation==='list_files')return removed?[]:[{id:1,path,name:'report.txt'}];
  if(operation==='list_entries')return entries;
  if(operation==='get_index_status')return {paused:false,tasks:[]};
  if(operation==='docling_status')return {installed:false,running:false,formats:[]};
  if(operation==='run_query')return {results:[hit],terms:['release'],trace:[],conversation:null};
  if(operation==='read_document')return {id:1,path,name:hit.title,body:hit.content,hash:hit.hash};
  if(operation==='removed_directories'||operation==='removed_files')return removed?[path]:[];
  if(operation==='web_library')return '/library';
  if(operation==='remove_indexed_file'||operation==='restore_removed_file'){
   expect(args).toEqual({path});
   removed=operation==='remove_indexed_file';
   events.dispatchEvent(new Event('data-changed'));
   return null;
  }
  return [];
 });

 const row=(name:string)=>[...document.querySelectorAll<HTMLButtonElement>('.simple-file-row')].find(button=>button.textContent?.trim()===name);
 const button=(label:string,scope:ParentNode=document)=>[...scope.querySelectorAll<HTMLButtonElement>('button')].find(node=>node.textContent?.trim()===label);
 const menu=()=>document.querySelector('#context-menu');
 const openMenu=async(element:HTMLElement)=>{
  element.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,button:2}));
  await vi.waitFor(()=>expect(menu()).not.toBeNull());
 };
 const closeMenu=async()=>{
  document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));
  await vi.waitFor(()=>expect(menu()).toBeNull());
 };

 app=mount(App,{target:document.body,props:{webVerified:true}});
 await vi.waitFor(()=>expect(row('report.txt')).toBeDefined());
 for(const name of ['draft.bin','folder']){
  await openMenu(row(name)!);
  expect(menu()?.textContent).not.toContain('从知识库移除');
  await closeMenu();
 }
 const openRemoval=async(element:HTMLElement)=>{
  await openMenu(element);
  const action=[...menu()!.querySelectorAll<HTMLElement>('[role=menuitem]')].find(item=>item.textContent==='从知识库移除');
  expect(action).toBeDefined();
  action!.click();
  await vi.waitFor(()=>expect(document.querySelector('[role=dialog]')?.textContent).toContain('原文件'));
  expect(document.querySelector('.trash-folder')).toBeNull();
 };
 await openRemoval(row('report.txt')!);
 button('取消',document.querySelector('[role=dialog]')!)!.click();
 await vi.waitFor(()=>expect(document.querySelector('[role=dialog]')).toBeNull());
 expect(removed).toBe(false);
 document.querySelector<HTMLButtonElement>('.sidebar .tree-toggle')!.click();
 const indexedRow=await vi.waitFor(()=>{
  const indexed=document.querySelector<HTMLElement>(`.sidebar .tree-name[title="${path}"]`);
  expect(indexed).not.toBeNull();
  return indexed!;
 });
 const tab=(label:string)=>button(label,document.querySelector('.workspace-switch')!)!;
 const searchInput=()=>document.querySelector<HTMLInputElement>('[aria-label="搜索关键词"]')!;
 tab('搜索').click();
 await vi.waitFor(()=>expect(searchInput()).not.toBeNull());
 searchInput().value='release';
 searchInput().dispatchEvent(new Event('input',{bubbles:true}));
 await tick();
 searchInput().closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(document.querySelector('.search-result')?.textContent).toContain(hit.title));
 await vi.waitFor(()=>expect(document.querySelector('.search-preview-body')?.textContent).toContain(hit.content));
 await openRemoval(indexedRow);
 button('确认移除',document.querySelector('[role=dialog]')!)!.click();
 await vi.waitFor(()=>{
  expect(webRequest).toHaveBeenCalledWith({operation:'remove_indexed_file',args:{path}});
  expect(document.querySelector('.search-result')).toBeNull();
  expect(document.querySelector('.search-preview')).toBeNull();
 });
 expect(searchInput().value).toBe('release');
 tab('文件').click();
 await vi.waitFor(()=>expect(row('report.txt')?.closest('.unindexed')).toBeTruthy());
 await openMenu(row('report.txt')!);
 expect(menu()?.textContent).not.toContain('从知识库移除');
 await closeMenu();
 document.querySelector<HTMLButtonElement>('button[aria-label="设置"]')!.click();
 await tick();
 button('文件设置')!.click();
 const removedFiles=await vi.waitFor(()=>{
  const section=document.querySelector('[aria-label="已移除的文件"]');
  expect(section?.textContent).toContain(path);
  return section!;
 });
 button('恢复文件',removedFiles)!.click();
 await vi.waitFor(()=>expect(webRequest).toHaveBeenCalledWith({operation:'restore_removed_file',args:{path}}));
 await vi.waitFor(()=>expect(removedFiles.textContent).toContain('暂无已移除的文件。'));
 await vi.waitFor(()=>expect(row('report.txt')?.closest('.unindexed')).toBeNull());
});
