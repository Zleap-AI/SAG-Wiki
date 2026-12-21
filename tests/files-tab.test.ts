// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import type {Window} from 'happy-dom';
import {loadDocumentBridge} from './helpers/document-bridge';
import App from '../src/App.svelte';
import {indexedDirectoryEntries,publicationOrigin} from '../src/lib/domain';
const {invoke,listeners}=vi.hoisted(()=>({invoke:vi.fn(),listeners:new Map<string,(event:{payload:any})=>void>()}));
vi.mock('@tauri-apps/api/core',()=>({invoke,convertFileSrc:(id:string,scheme:string)=>scheme+'://localhost/'+id}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async(name,handler)=>{listeners.set(name,handler);return()=>listeners.delete(name)})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{}})}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:vi.fn()}));
const files=[{id:1,path:'/notes/intro.txt',name:'intro.txt'},{id:2,path:'/notes/nested/deep/result.txt',name:'result.txt'}];
let app:ReturnType<typeof mount>|undefined;
beforeEach(()=>{
 localStorage.removeItem('sag.sidebar.expanded');
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return{theme:'light',start_page:'ask',editor_size:15,answer:{model:'test',models:['test']}};
  if(command==='list_roots')return[{path:'/notes',name:'Notes',status:'ready',count:2,error:null}];
  if(command==='list_files')return files;
  if(command==='get_index_status')return{paused:false,tasks:[]};
  if(command==='browse_folders')return{path:'/home',parent:'/',home:'/home',folders:[]};
  if(command==='list_entries'){
   if(args.path==='/notes')return[{path:'/notes/intro.txt',name:'intro.txt',directory:false,symlink:false},{path:'/notes/private.bin',name:'private.bin',directory:false,symlink:false},{path:'/notes/nested',name:'nested',directory:true,symlink:false}];
   if(args.path==='/notes/nested')return[{path:'/notes/nested/deep',name:'deep',directory:true,symlink:false}];
   if(args.path==='/notes/nested/deep')return[{path:'/notes/nested/deep/result.txt',name:'result.txt',directory:false,symlink:false}];
   return[];
  }
  if(command==='read_document')return{id:2,path:args.path,name:args.path.split('/').at(-1),body:'已索引文档正文',hash:'original'};
  return[];
 });
});
afterEach(async()=>{if(app)await unmount(app);app=undefined;document.body.innerHTML='';vi.clearAllMocks();listeners.clear();localStorage.removeItem('sag.sidebar.expanded')});
const fileTab=()=>document.querySelector<HTMLButtonElement>('.workspace-switch [title="文件"]')!;
async function start(){app=mount(App,{target:document.body});await vi.waitFor(()=>expect(document.querySelector('.ask-content')).not.toBeNull())}
it.runIf(import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1')('发现页等待目录就绪，慢速时可重试，切换标签保留已加载页面',async()=>{
 const settings=(window as unknown as Window).happyDOM.settings;
 const enabled=settings.enableIframePageLoading;
 settings.enableIframePageLoading=true;
 try{
  app=mount(App,{target:document.body,props:{discoverUrl:'data:text/html,discover'}});
  await vi.waitFor(()=>expect(document.querySelector('.ask-content')).not.toBeNull());
  const discover=()=>document.querySelector<HTMLButtonElement>('.workspace-switch [title="发现"]')!.click();
  const frame=()=>document.querySelector<HTMLIFrameElement>('.discover-frame')!;
  const loading=()=>document.querySelector('.discover-loading');
  vi.useFakeTimers();
  discover();
  await tick();
  const first=frame();
  expect(new URL(first.src).searchParams.get("lang")).toBe("zh");
  expect(loading()?.textContent).toContain('正在加载');
  expect(first.inert).toBe(true);
  await vi.advanceTimersByTimeAsync(15000);
  loading()!.querySelector('button')!.click();
  await tick();
  const second=frame();
  expect(second).not.toBe(first);
  expect(second.contentWindow).toBeTruthy();
  expect(loading()?.querySelector('button')).toBeNull();
  const message=(type:string)=>window.dispatchEvent(new MessageEvent('message',{source:second.contentWindow,origin:new URL(second.src).origin,data:{type,active:false,codes:[]}}));
  message('sag-wiki:sharing-view');
  await tick();
  expect(loading()).toBeTruthy();
  fileTab().click();
  await tick();
  expect(loading()).toBeNull();
  message('sag-wiki:site-ids');
  await tick();
  discover();
  await tick();
  expect(frame()).toBe(second);
  expect(second.inert).toBe(false);
  expect(loading()).toBeNull();
 }finally{vi.useRealTimers();settings.enableIframePageLoading=enabled;sessionStorage.removeItem('sag.discover.sharing-view')}
});
it.each(['success','failed'] as const)('首次同步 %s 后按结果处理导入窗口和文件侧栏',async(status)=>{
 const root='/Documents/sag-wiki';
 const platform=`${root}/data-sources/github`;
 const directory=`${platform}/repo`;
 const branch='github:tree:main:';
 const readme='github:blob:main:README.md';
 const succeeded=status==='success';
 let saved=false,finished=false;
 const fallback=invoke.getMockImplementation()!;
 const source={id:'github-saved',name:'owner/repo',connection:{platform:'github',address:'https://github.com/owner/repo',app_id:'',drive:false},resources:[readme],directory,schedule:'manual',daily_time:'09:00',paused:false};
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return {
   ...await fallback(command,args),language:'zh-CN',
   answer:{url:'http://localhost',model:'test',models:['test'],has_key:false},
   jev:{url:'http://localhost',model:'jev',models:[],has_key:false},
   retrieval:{candidate_k:50,seed_k:10,expansion_term_limit:20,max_hops:1,top_k:10,chunk_chars:512},
  };
  if(command==='list_roots')return finished&&succeeded?[{path:root,name:'sag-wiki',status:'ready',count:1,error:null}]:[];
  if(command==='list_files')return [];
  if(command==='list_entries'){
   const children:Record<string,string>={[root]:`${root}/data-sources`,[`${root}/data-sources`]:platform,[platform]:directory,[directory]:`${directory}/main`};
   const path=children[args.path];
   return path?[{path,name:path.split('/').at(-1),directory:true,symlink:false}]:[];
  }
  if(command==='get_share_settings')return {directory:'',clipboard:false};
  if(command==='online_import'){
   const {action}=args;
   if(action.action==='browse')return {cursor:null,items:action.parent
    ?[{id:readme,title:'README.md',expandable:false}]
    :[{id:branch,title:'main',expandable:true}]};
   if(action.action==='save'){saved=true;return source;}
   return {documents:'/Documents',sources:saved?[{
    source,next_at:null,running:!finished,last:{started:1,finished:finished?2:null,result:{
     status:finished?status:'running',imported:finished&&succeeded?1:0,updated:0,skipped:0,conflicts:0,
     failed:finished&&!succeeded?1:0,issues:[],
    }},
   }]:[]};
  }
  return fallback(command,args);
 });
 const labelled=(label:string)=>document.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
 const named=(label:string)=>[...document.querySelectorAll<HTMLButtonElement>('button')].find(button=>button.textContent?.trim()===label);
 await start();
 labelled('设置')!.click();await tick();
 named('数据源')!.click();await tick();
 labelled('配置 GitHub')!.click();
 const url=await vi.waitFor(()=>{
  const input=document.querySelector<HTMLInputElement>('input[placeholder="https://github.com/owner/repo"]');
  expect(input).not.toBeNull();return input!;
 });
 url.value=source.connection.address;url.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 named('浏览分支')!.click();
 await vi.waitFor(()=>expect(labelled('打开 main')).not.toBeNull());
 labelled('打开 main')!.click();
 const checkbox=await vi.waitFor(()=>{
  const label=[...document.querySelectorAll('label')].find(label=>label.textContent?.trim()==='README.md');
  expect(label).toBeDefined();return label!.querySelector('input')!;
 });
 checkbox.click();await tick();named('保存并导入')!.click();
 await vi.waitFor(()=>expect(named('停止同步')).toBeDefined());
 expect(document.querySelector('.online-import')).not.toBeNull();
 expect(document.querySelector('.folder-browser')).toBeNull();
 finished=true;
 if(succeeded){
  await vi.waitFor(()=>expect(document.querySelector('.settings-window')).toBeNull(),{timeout:3500});
  expect(document.querySelector('.online-import')).toBeNull();
  expect(document.querySelector('.folder-browser h1')?.textContent).toBe('repo');
  expect(document.querySelector(`.tree-name[title="${directory}"]`)?.getAttribute('aria-current')).toBe('page');
  expect(invoke).toHaveBeenCalledWith('list_entries',{path:directory});
 }else{
  await vi.waitFor(()=>expect(named('重试失败项')).toBeDefined(),{timeout:3500});
  expect(document.querySelector('.settings-window')).not.toBeNull();
  expect(document.querySelector('.folder-browser')).toBeNull();
 }
});
it('Windows 侧栏和文件列表提示显示普通路径，浏览仍提交原始路径',async()=>{
 const path=String.raw`\\?\D:\资料`,child=path+'\\intro.txt';
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='list_roots')return[{path,name:'资料',status:'ready',count:1,error:null}];
  if(command==='list_files')return[{id:1,path:child,name:'intro.txt'}];
  if(command==='list_entries')return[{path:child,name:'intro.txt',directory:false,symlink:false}];
  return fallback(command,args);
 });
 await start();
 const root=document.querySelector<HTMLButtonElement>('.tree-name')!;
 expect(root.title).toBe(String.raw`D:\资料`);root.click();
 await vi.waitFor(()=>expect(document.querySelector<HTMLButtonElement>('.simple-file-entry .simple-file-row')?.title).toBe(String.raw`D:\资料\intro.txt`));
 expect(invoke).toHaveBeenCalledWith('list_entries',{path});
 document.querySelector<HTMLButtonElement>('.simple-file-entry .simple-file-row')!.click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('read_document',{path:child}));
});
async function open(path:string){document.querySelector<HTMLButtonElement>(`.simple-file-list [title="${path}"]`)!.click();await vi.waitFor(()=>expect(path.endsWith('.txt')?document.querySelector('.readonly-document'):document.querySelector(`.folder-browser h1`)?.textContent===path.split('/').at(-1)).toBeTruthy())}
it('转换仍在运行时，已发布的文件会更新总数和类型图表',async()=>{
 let completed=1;
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return{theme:'light',start_page:'files',editor_size:15,answer:{model:'test',models:['test']}};
  if(command==='list_roots')return[{path:'/notes',name:'Notes',status:'indexing',count:completed,error:null}];
  if(command==='get_index_status')return{paused:false,tasks:[{path:'/notes',stage:'converting',completed,total:50,files:['/notes/next.pdf']}]};
  if(command==='list_files')return Array.from({length:completed},(_,i)=>({id:i+1,path:`/notes/.sag-converted/report-${i}.pdf.md`,name:`report-${i}.pdf.md`}));
  return fallback(command,args);
 });
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(listeners.has('data-changed')).toBe(true));
 await vi.waitFor(()=>expect(document.querySelector('.file-stats-heading strong')?.textContent).toBe('1'));
 completed=2;listeners.get('data-changed')!({payload:null});
 await vi.waitFor(()=>expect(document.querySelector('.file-stats-heading strong')?.textContent).toBe('2'));
 expect(document.querySelector('.file-type-legend')?.textContent).toContain('PDF2');
 expect(document.querySelector('.folder-count')?.textContent).toContain('2 个已索引文件');
 expect(document.querySelector('.index-state')?.textContent).toBe('正在索引');
});
it('未索引图片可直接预览，按列表顺序切换时只加载当前图片',async()=>{
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='list_entries'&&args.path==='/notes'){
   return ['a.JPG','private.bin','folder.png','link.jpg','b.png','c.gif'].map(name=>({
    path:'/notes/'+name,name,directory:name==='folder.png',symlink:name==='link.jpg'
   }));
  }
  if(command==='load_image')return 'data:image/png;base64,AA==';
  return fallback(command,args);
 });
 await start();fileTab().click();await tick();await open('/notes');
 const row=document.querySelector<HTMLButtonElement>('.simple-file-row[title="/notes/b.png"]')!;
 expect(row.closest('.unindexed')).not.toBeNull();
 expect(invoke.mock.calls.some(([command])=>command==='load_image')).toBe(false);
 row.click();
 const image=()=>document.querySelector('.figure-viewer img')?.getAttribute('alt');
 await vi.waitFor(()=>expect(image()).toBe('b.png'));
 expect(document.querySelector('.figure-viewer-bar')?.textContent).toContain('2 / 3');
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowLeft'}));
 await vi.waitFor(()=>expect(image()).toBe('a.JPG'));
 document.querySelector<HTMLButtonElement>('.figure-viewer [aria-label="下一张"]')!.click();
 await vi.waitFor(()=>expect(image()).toBe('b.png'));
 expect(invoke.mock.calls.filter(([command])=>command==='load_image').map(([,args])=>args.path)).toEqual(['/notes/b.png','/notes/a.JPG']);
 document.querySelector<HTMLButtonElement>('[aria-label="关闭图片"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.figure-viewer')).toBeNull());
 expect(document.querySelector('.folder-browser h1')?.textContent).toBe('notes');
});
it('灰色文件只读预览文本、网页与媒体，关闭播放器后释放文件',async()=>{
 const names=['readme.md','sample.py','app.toml','debug.log','page.html','song.mp3','video.mov','private.bin'];
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='list_entries'&&args.path==='/notes')return names.map(name=>({path:'/notes/'+name,name,directory:false,symlink:false}));
  if(command==='read_document')return {id:0,path:args.path,body:args.path.endsWith('.md')?'# test':'test <script>bad()</script>',hash:''};
  return fallback(command,args);
 });
 await start();fileTab().click();await tick();await open('/notes');
 const selectors=['.search-preview-body','pre','pre','pre','iframe','audio','video'];
 for(const [i,selector] of selectors.entries()){
  const row=document.querySelectorAll<HTMLButtonElement>('.simple-file-entry.unindexed button')[i];
  expect(row.textContent).toBe(names[i]);
  row.click();
  const element=()=>document.querySelector('.named-file-preview '+selector);
  await vi.waitFor(()=>expect(element(),names[i]).not.toBeNull());
  if(i===0)expect(element()?.textContent).toBe('test');
  if(selector==='pre')expect(element()?.textContent).toContain('<script>bad()</script>');
  if(selector==='iframe'){
   const frame=element() as HTMLIFrameElement;
   expect(frame.srcdoc).not.toContain('bad()');
   expect(frame.srcdoc).toContain('test');
   loadDocumentBridge(frame,frame.contentDocument!);
  }
  const media=selector==='audio'||selector==='video';
  const id=media?element()?.getAttribute('src')?.split('/').at(-1):null;
  if(media)expect(invoke).toHaveBeenCalledWith('open_media_preview',{id,path:'/notes/'+names[i]});
  document.querySelector<HTMLButtonElement>('.named-preview-dialog [aria-label="关闭"]')!.click();
  await vi.waitFor(()=>expect(document.querySelector('.named-preview-dialog')).toBeNull());
  if(media)expect(invoke).toHaveBeenCalledWith('close_media_preview',{id});
 }
 document.querySelectorAll<HTMLButtonElement>('.simple-file-entry.unindexed button')[7].click();await tick();
 expect(document.querySelector('[role=dialog]')?.textContent).toContain('需要转换文档后才能检索');
 expect(invoke.mock.calls.some(([name])=>['save_document','install_docling','save_settings','open_source_file'].includes(name))).toBe(false);
});
it('文件标签从总览逐层进入，保留未索引文件，原文返回所属目录',async()=>{
 await start();fileTab().click();
 await vi.waitFor(()=>expect(fileTab().getAttribute('aria-current')).toBe('page'));
 expect(document.querySelector('.folder-browser h1')?.textContent).toBe('已索引文件');
 expect(document.querySelector('.folder-count')?.textContent).toBe('1 个文件夹 · 2 个已索引文件');
 expect([...document.querySelectorAll('.library-folder-title .library-folder-action')].map(button=>button.textContent)).toEqual(['新建文档','添加文件夹']);
 expect(document.querySelector('.workspace-header .library-folder-action')).toBeNull();
 expect(document.querySelector('.file-stats-heading strong')?.textContent).toBe('2');
 document.querySelector<HTMLButtonElement>('.library-index-details')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.index-issues-dialog')).not.toBeNull());
 expect(document.querySelector('.index-history')).not.toBeNull();
 document.querySelector<HTMLButtonElement>('[aria-label="关闭索引详情"]')!.click();await tick();
 await open('/notes');
 await vi.waitFor(()=>expect(document.querySelector('.folder-browser h1')?.textContent).toBe('notes'));
 expect(document.querySelector('.simple-file-list [title="/notes/intro.txt"]')).not.toBeNull();
 expect(document.querySelector('.library-topbar')).toBeNull();
 expect(document.querySelector('.library-tabs')).toBeNull();
 expect(document.querySelector('.workspace-header .workspace-back')).toBeNull();
 expect([...document.querySelectorAll('.library-folder-title .library-folder-action')].map(button=>button.textContent)).toEqual(['新建文件夹','新建文档']);
 expect(document.querySelector('.library-folder-title .library-explore')?.textContent).toBe('探索模式');
 expect(document.querySelector('.library-stats')).toBeNull();
 expect([...document.querySelectorAll('.simple-file-entry.unindexed')].some(entry=>entry.textContent==='private.bin')).toBe(true);
 await open('/notes/nested');await open('/notes/nested/deep');await open('/notes/nested/deep/result.txt');
 await vi.waitFor(()=>expect(document.querySelector('.readonly-document')?.textContent).toContain('已索引文档正文'));
 expect(fileTab().getAttribute('aria-current')).toBe('page');
 document.querySelector<HTMLButtonElement>('.editor-head [title="返回文件夹"]')!.click();await tick();
 await vi.waitFor(()=>expect(document.querySelector('.folder-browser h1')?.textContent).toBe('deep'));
 for(const title of ['nested','notes','已索引文件']){
  document.querySelector<HTMLButtonElement>('.library-parent')!.click();await tick();
  await vi.waitFor(()=>expect(document.querySelector('.folder-browser h1')?.textContent).toBe(title));
 }
 expect(invoke.mock.calls.some(([command,args])=>command==='list_entries'&&args.path==='/')).toBe(false);
});
it('从问答页点击侧边栏文件，自动选中文件标签，返回时显示文件夹',async()=>{
 await start();
 document.querySelector<HTMLButtonElement>('[aria-label="展开Notes"]')!.click();await tick();
 await vi.waitFor(()=>expect(document.querySelector('.tree [title="/notes/intro.txt"]')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.tree [title="/notes/intro.txt"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.readonly-document')).not.toBeNull());
 expect(fileTab().getAttribute('aria-current')).toBe('page');
 expect(document.querySelector('.editor-head [title="返回会话"]')).toBeNull();
 document.querySelector<HTMLButtonElement>('.editor-head [title="返回文件夹"]')!.click();await tick();
 await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());
});
it('文件标签切换保留问答和搜索输入',async()=>{
 await start();
 const ask=document.querySelector<HTMLTextAreaElement>('[aria-label="向你的文件提问"]')!;
 ask.value='未发送的问题';ask.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 fileTab().click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.workspace-switch [title="问答"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('[aria-label="向你的文件提问"]')).not.toBeNull());
 expect(document.querySelector<HTMLTextAreaElement>('[aria-label="向你的文件提问"]')!.value).toBe('未发送的问题');
 document.querySelector<HTMLButtonElement>('.workspace-switch [title^="搜索"]')!.click();await vi.waitFor(()=>expect(document.querySelector('[aria-label="搜索关键词"]')).not.toBeNull());
 const search=document.querySelector<HTMLInputElement>('[aria-label="搜索关键词"]')!;
 search.value='未搜索的内容';search.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 fileTab().click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.workspace-switch [title^="搜索"]')!.click();await vi.waitFor(()=>expect(document.querySelector('[aria-label="搜索关键词"]')).not.toBeNull());
 expect(document.querySelector<HTMLInputElement>('[aria-label="搜索关键词"]')!.value).toBe('未搜索的内容');
});
it('点击文件夹管理从文档返回已索引文件最外层，添加按钮仍独立工作',async()=>{
 await start();fileTab().click();
 await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());
 await open('/notes');await open('/notes/intro.txt');
 document.querySelector<HTMLButtonElement>('.folder-management-link')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.folder-browser h1')?.textContent).toBe('已索引文件'));
 expect(fileTab().getAttribute('aria-current')).toBe('page');
 await open('/notes');
 document.querySelector<HTMLButtonElement>('.tree-heading [aria-label="添加文件夹"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('[role="dialog"]')).not.toBeNull());
 expect(document.querySelector('.folder-browser h1')?.textContent).toBe('notes');
});
it('Windows 路径只生成当前目录的直接子项，不混入相似目录',()=>{
 const entries=indexedDirectoryEntries([{id:1,path:'C:\\notes\\deep\\a.txt',name:'a.txt'},{id:2,path:'C:\\notes\\deep\\b.txt',name:'b.txt'},{id:3,path:'C:\\notes-other\\outside.txt',name:'outside.txt'}],'C:\\notes');
 expect(entries).toEqual([{path:'C:\\notes\\deep',name:'deep',directory:true,symlink:false}]);
});
it('文件页面隐藏顶部返回按钮，保留逐级返回和文件夹管理入口',async()=>{
 await start();fileTab().click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());
 expect(document.querySelector('.library-parent')).toBeNull();
 await open('/notes');await open('/notes/nested');await open('/notes/nested/deep');
 expect(document.querySelector('.simple-file-list')?.firstElementChild?.textContent).toBe('返回上层');
 expect(document.querySelector('.workspace-header .workspace-back')).toBeNull();
 document.querySelector<HTMLButtonElement>('.folder-management-link')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.folder-browser h1')?.textContent).toBe('已索引文件'));
 await open('/notes');await open('/notes/intro.txt');
 expect(document.querySelector('.workspace-header .workspace-back')).toBeNull();
 document.querySelector<HTMLButtonElement>('.folder-management-link')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.folder-browser h1')?.textContent).toBe('已索引文件'));
});
async function fileAction(label:string){
 document.querySelector<HTMLButtonElement>('.simple-file-entry [title="/notes/intro.txt"]')!.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,button:2}));
 await vi.waitFor(()=>expect(document.querySelector('#context-menu')).not.toBeNull());
 [...document.querySelectorAll<HTMLElement>('#context-menu [role="menuitem"]')].find(item=>item.textContent===label)!.click();await tick();
}
it('文件列表仅用右键打开菜单，连续右键可以切换文件与文件夹',async()=>{
 await start();fileTab().click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());await open('/notes');
 expect(document.querySelector('.simple-file-list .file-options')).toBeNull();
 for(const path of ['/notes/intro.txt','/notes/nested','/notes/intro.txt']){
  const row=document.querySelector<HTMLButtonElement>(`.simple-file-list [title="${path}"]`)!;
  row.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,cancelable:true,button:2,pointerType:'mouse'}));
  row.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,button:2}));
  await tick();
  await vi.waitFor(()=>expect(document.querySelectorAll('#context-menu')).toHaveLength(1));
  expect(getComputedStyle(document.body).pointerEvents).not.toBe('none');
 }
 [...document.querySelectorAll<HTMLElement>('#context-menu [role="menuitem"]')].find(item=>item.textContent==='问答')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.reference-chip')?.textContent).toContain('intro.txt'));
});
it('单文件菜单限定问答引用与搜索范围',async()=>{
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return{...await base(command,args),search_summary_enabled:false};
  if(command==='run_query')return{terms:[],results:[],trace:[],conversation:null};
  return base(command,args);
 });
 await start();fileTab().click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());await open('/notes');
 await fileAction('问答');await vi.waitFor(()=>expect(document.querySelector('.reference-chip')?.textContent).toContain('intro.txt'));
 const ask=document.querySelector<HTMLTextAreaElement>('[aria-label="向你的文件提问"]')!;ask.value='这篇文档讲了什么？';ask.dispatchEvent(new Event('input',{bubbles:true}));await tick();ask.closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(invoke.mock.calls.some(([command])=>command==='run_query')).toBe(true));
 expect(invoke.mock.calls.find(([command])=>command==='run_query')![1].query).toMatchObject({scope:['/notes/intro.txt'],references:['/notes/intro.txt']});
 fileTab().click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());await fileAction('搜索');
 await vi.waitFor(()=>expect(document.querySelector('[aria-label="搜索关键词"]')).not.toBeNull());
 const search=document.querySelector<HTMLInputElement>('[aria-label="搜索关键词"]')!;search.value='正文';search.dispatchEvent(new Event('input',{bubbles:true}));await tick();search.closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(invoke.mock.calls.filter(([command])=>command==='run_query')).toHaveLength(2));
 expect(invoke.mock.calls.filter(([command])=>command==='run_query')[1][1].query.scope).toEqual(['/notes/intro.txt']);
});
it('桌面单文件移入回收站需要确认，取消时不修改文件',async()=>{
 await start();fileTab().click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());await open('/notes');
 const confirm=(label:string)=>[...document.querySelectorAll<HTMLButtonElement>('[role=dialog] button')].find(x=>x.textContent?.trim()===label)!;
 await fileAction('移入回收站');
 await vi.waitFor(()=>expect(confirm('取消')).toBeDefined());
 confirm('取消').click();await tick();
 expect(invoke.mock.calls.some(([command])=>command==='trash_file')).toBe(false);
 await fileAction('移入回收站');
 await vi.waitFor(()=>expect(confirm('移入回收站')).toBeDefined());
 confirm('移入回收站').click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('trash_file',{path:'/notes/intro.txt'}));
});

it('单文件从知识库移除后列表更新，撤销只恢复该文件',async()=>{
 const base=invoke.getMockImplementation()!;let removed=false;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='remove_root'){removed=true;return;}
  if(command==='add_root'){removed=false;return '/notes';}
  if(command==='list_removed_directories')return removed?['/notes/intro.txt']:[];
  if(command==='list_files')return removed?files.slice(1):files;
  const result=await base(command,args);
  return command==='list_entries'&&removed?result.filter((entry:{path:string})=>entry.path!=='/notes/intro.txt'):result;
 });
 await start();fileTab().click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());await open('/notes');
 await fileAction('从知识库移除');
 await vi.waitFor(()=>expect(document.querySelector('.simple-file-list [title="/notes/intro.txt"]')).toBeNull());
 expect(invoke.mock.calls.find(([command])=>command==='remove_root')![1]).toEqual({path:'/notes/intro.txt'});
 await vi.waitFor(()=>expect(document.querySelector('#notice')?.textContent).toContain('原文件保留'));
 [...document.querySelectorAll<HTMLButtonElement>('#notice button')].find(button=>button.textContent==='恢复')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.simple-file-list [title="/notes/intro.txt"]')).not.toBeNull());
 expect(invoke.mock.calls.find(([command])=>command==='add_root')![1]).toEqual({path:'/notes/intro.txt'});
});

it('总览支持导入，文件夹内部和文件夹右键菜单支持新建子文件夹',async()=>{
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return{theme:'light',start_page:'ask',editor_size:15,answer:{url:'https://example.com',model:'test',models:['test']},jev:{url:'https://example.com',model:'test'},retrieval:{candidate_k:50,seed_k:10,expansion_term_limit:20,max_hops:1,top_k:10,chunk_chars:512},excluded:[]};
  if(command==='get_share_settings')return{directory:'/Documents/sag-wiki/share',clipboard:true};
  return fallback(command,args);
 });
 await start();fileTab().click();
 await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());
 const blank=()=>document.querySelector<HTMLElement>('.folder-browser')!;
 const openMenu=async()=>{blank().dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:500,clientY:450,cancelable:true}));await tick()};
 await openMenu();
 expect([...document.querySelectorAll('#context-menu .menu-item')].map(item=>item.textContent?.trim())).toEqual(['新建文档','导入数据','接收分享']);
 [...document.querySelectorAll<HTMLElement>('#context-menu .menu-item')].find(item=>item.textContent?.trim()==='导入数据')!.click();
 await vi.waitFor(()=>expect(document.querySelector('#add-data-tab-imports')?.getAttribute('aria-selected')).toBe('true'));
 expect(document.querySelector('#add-data-panel-imports')?.textContent).toContain('Claude Code');
 document.querySelector<HTMLButtonElement>('.folder-picker [aria-label="关闭"]')!.click();await tick();
 await openMenu();
 [...document.querySelectorAll<HTMLElement>('#context-menu .menu-item')].find(item=>item.textContent?.trim()==='接收分享')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.share-dialog .share-path')?.textContent).toBe('/Documents/sag-wiki/share'));
 expect(document.querySelector('[role="tablist"]')).toBeNull();
 document.querySelector<HTMLButtonElement>('.share-dialog [aria-label="关闭"]')!.click();await tick();
 await open('/notes');
 await openMenu();
 // Inside a folder the blank-area menu also offers adding existing files.
 expect([...document.querySelectorAll('#context-menu .menu-item')].map(item=>item.textContent?.trim())).toEqual(['新建文档','新建文件夹','添加文件','接收分享']);
 [...document.querySelectorAll<HTMLElement>('#context-menu .menu-item')].find(item=>item.textContent?.trim()==='接收分享')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.share-dialog')).not.toBeNull());
 expect(document.querySelector('[role="tablist"]')).toBeNull();
 await vi.waitFor(()=>expect(document.querySelector('.share-dialog .share-path')?.textContent).toBe('/notes'));
 expect(invoke.mock.calls.some(([command])=>command==='save_share_settings')).toBe(false);
 document.querySelector<HTMLButtonElement>('.share-dialog [aria-label="关闭"]')!.click();await tick();
 document.querySelector<HTMLElement>('.simple-file-entry [title="/notes/nested"]')!.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:500,clientY:300,cancelable:true}));await tick();
 expect(document.querySelector('#context-menu')?.textContent).toContain('索引设置');
 expect(document.querySelector('#context-menu')?.textContent).toContain('新建文件夹');
 expect(document.querySelector('#context-menu')?.textContent).not.toContain('新建文档');
});

it('右键重命名子文件夹，重名后可修改并重试',async()=>{
 const fallback=invoke.getMockImplementation()!;
 let renamed=false;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='rename_folder'){
   if(args.name==='taken')throw '已存在同名文件或文件夹';
   renamed=true;
   return '/notes/archive';
  }
  const result=await fallback(command,args);
  if(renamed&&['list_files','list_entries'].includes(command))return JSON.parse(JSON.stringify(result).replaceAll('nested','archive'));
  return result;
 });
 await start();fileTab().click();
 await vi.waitFor(()=>expect(document.querySelector('.simple-file-list [title="/notes"]')).not.toBeNull());
 await open('/notes');
 document.querySelector<HTMLElement>('.simple-file-entry [title="/notes/nested"]')!.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,button:2}));
 await tick();
 [...document.querySelectorAll<HTMLElement>('#context-menu .menu-item')].find(item=>item.textContent?.trim()==='重命名')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.new-document-dialog input')).not.toBeNull());
 const input=document.querySelector<HTMLInputElement>('.new-document-dialog input')!;
 const save=document.querySelector<HTMLButtonElement>('.new-document-dialog .primary')!;
 expect(input.value).toBe('nested');
 expect(save.disabled).toBe(true);
 for(const name of ['taken','archive']){
  input.value=name;input.dispatchEvent(new Event('input',{bubbles:true}));await tick();save.click();
  if(name==='taken')await vi.waitFor(()=>expect(document.querySelector('.new-document-dialog [role=alert]')?.textContent).toContain('已存在同名文件或文件夹'));
 }
 await vi.waitFor(()=>expect(document.querySelector('.simple-file-entry [title="/notes/archive"]')).not.toBeNull());
 expect(invoke).toHaveBeenCalledWith('rename_folder',{path:'/notes/nested',name:'archive'});
 expect(document.querySelector('.new-document-dialog')).toBeNull();
});

it.runIf(import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1')('右键订阅文件夹需确认取消订阅，仅移除该订阅记录并保留文件夹',async()=>{
 const path='/notes/nested',code='ABC123ABC123';
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>command==='list_sites'?[{
  id:'reader',kind:'subscribed',localPath:path,code,rssUrl:publicationOrigin+'/'+code+'.xml',
  settings:{title:'测试网站'},progress:{checked:Date.now(),checkMinute:12,checkSecond:10,revision:1}
 }]:fallback(command,args));
 await start();
 document.querySelector<HTMLButtonElement>('.tree-row .tree-toggle')!.click();
 const folder=()=>document.querySelector<HTMLButtonElement>(`.tree-name[title="${path}"]`)!;
 await vi.waitFor(()=>expect(folder()).toBeTruthy());
 expect(folder().querySelector('.lucide-folder-rss')).toBeTruthy();
 const menu=async()=>{
  folder().dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,button:2}));
  await vi.waitFor(()=>expect(document.querySelector('#context-menu .menu-item')).toBeTruthy());
  return [...document.querySelectorAll<HTMLElement>('#context-menu .menu-item')];
 };
 for(const confirm of [false,true]){
  const items=await menu();
  expect(items.some(item=>item.textContent==='发布')).toBe(false);
  items.find(item=>item.textContent==='取消订阅')!.click();
  await vi.waitFor(()=>expect(document.querySelector('.dialog-body')?.textContent).toContain('已下载的文件会保留在本机。'));
  expect(document.querySelector('.dialog-body')?.textContent).toContain('测试网站');
  expect(invoke.mock.calls.some(([cmd])=>cmd==='delete_site')).toBe(false);
  document.querySelector<HTMLButtonElement>(confirm?'.dialog-footer .primary':'.dialog-footer .outline')!.click();
  await vi.waitFor(()=>expect(document.querySelector('.dialog-body')).toBeNull());
 }
 expect(invoke.mock.calls.filter(([cmd])=>/^(delete|remove|trash)_/.test(cmd))).toEqual([['delete_site',{id:'reader',published:false}]]);
 expect((await menu()).some(item=>item.textContent==='取消订阅')).toBe(false);
 expect(folder().querySelector('.lucide-folder')).toBeTruthy();
});

it.runIf(import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1')('订阅和发布目录按修改时间倒序，同名前缀的普通目录按名称排序',async()=>{
 const library='/Users/test/Documents/sag-wiki',subscriptions=library+'/subscriptions',published='/notes/blog';
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='list_sites')return [{id:'mine',kind:'published',code:'ABC123ABC128',path:published,
   settings:{origin:publicationOrigin},progress:{checked:Date.now(),revision:1,checkMinute:12}}];
  if(command==='list_roots')return [library,published,published+'-draft'].map(path=>({path,name:path.split('/').pop(),status:'ready',count:0,error:null}));
  if(command==='list_entries'){
   const names=args.path===library?['subscriptions']:['nested','z-folder','a.md','b.md','c.md'];
   return names.map((name,i)=>({name,path:args.path+'/'+name,directory:i<2,symlink:false,modified_ms:[undefined,args.folderTimes?20:undefined,10,30,30][i]}));
  }
  return fallback(command,args);
 });
 await start();
 const rows=()=>[...document.querySelectorAll('.simple-file-entry .simple-file-row span:first-of-type')].map(row=>row.textContent);
 for(const path of [subscriptions,published,published+'-draft']){
  document.querySelector<HTMLButtonElement>(`.tree-name[title="${path}"]`)!.click();
  const expected=path===published+'-draft'?['nested','z-folder','a.md','b.md','c.md']:['z-folder','nested','b.md','c.md','a.md'];
  await vi.waitFor(()=>expect(rows()).toEqual(expected));
  await vi.waitFor(()=>expect(invoke.mock.calls.some(([cmd,args])=>cmd==='list_entries'&&args.path===path&&args.folderTimes),path).toBe(path!==published+'-draft'));
  document.querySelectorAll<HTMLButtonElement>('.simple-file-entry .simple-file-row')[expected.indexOf('nested')].click();
  await vi.waitFor(()=>expect(document.querySelector('.folder-browser h1')?.textContent).toBe('nested'));
  await vi.waitFor(()=>expect(rows()).toEqual(expected));
 }
});

it.each([['zh-CN','订阅内容'],['en','Subscriptions']])('订阅文件夹按界面语言显示在最外层，保留原始路径 %s',async(language,label)=>{
 const library='/Users/test/Documents/sag-wiki',subscriptions=library+'/subscriptions',site=subscriptions+'/示例';
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return {...await fallback(command,args),language};
  if(command==='list_roots')return [{path:library,name:'sag-wiki',status:'ready',count:1,error:null}];
  if(command==='list_files')return [];
  if(command==='list_entries'){
   const names=args.path===library?['clippings','subscriptions']:args.path===subscriptions?['示例']:[];
   return names.map(name=>({path:args.path+'/'+name,name,directory:true,symlink:false}));
  }
  return fallback(command,args);
 });
 await start();
 const sidebar=(path:string)=>document.querySelector<HTMLButtonElement>(`.tree-name[title="${path}"]`)!;
 const row=(path:string)=>document.querySelector<HTMLButtonElement>(`.simple-file-entry .simple-file-row[title="${path}"]`);
 const toggle=(path:string)=>sidebar(path).closest('.tree-row')!.querySelector<HTMLButtonElement>('.tree-toggle')!.click();
 await vi.waitFor(()=>expect(sidebar(subscriptions)?.textContent?.trim()).toBe(label));
 toggle(library);
 await vi.waitFor(()=>expect(sidebar(library+'/clippings')).toBeTruthy());
 expect(document.querySelectorAll(`.tree-name[title="${subscriptions}"]`)).toHaveLength(1);
 expect(sidebar(subscriptions).closest<HTMLElement>('.tree-row')!.style.paddingLeft).toBe(sidebar(library).closest<HTMLElement>('.tree-row')!.style.paddingLeft);
 toggle(subscriptions);
 await vi.waitFor(()=>expect(sidebar(site)).toBeTruthy());
 expect(sidebar(subscriptions).querySelector('.lucide-folder-rss circle')).toBeTruthy();
 for(const path of [library,library+'/clippings',site])expect(sidebar(path).querySelector('.lucide-folder')).toBeTruthy();
 sidebar(library).click();
 await vi.waitFor(()=>expect(row(library+'/clippings')).toBeTruthy());
 expect(row(subscriptions)).toBeNull();
 sidebar(subscriptions).click();
 await vi.waitFor(()=>expect(row(site)).toBeTruthy());
 expect(row(site)?.querySelector('.lucide-folder')).toBeTruthy();
 expect(document.querySelector('.folder-browser h1')?.textContent).toBe(label);
 document.querySelector<HTMLButtonElement>('.library-parent')!.click();
 await vi.waitFor(()=>expect(row(subscriptions)?.textContent?.trim()).toBe(label));
 expect(row(library)).toBeTruthy();
});
it('切换预览图片时仅当前图片已有转换稿才显示入口，并打开对应的 Markdown',async()=>{
 const source='/notes/scan.PNG';
 const converted={id:1,path:'/notes/.sag-converted/scan.PNG.md',name:'scan.PNG.md',source_path:source};
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='list_files')return [converted];
  if(command==='list_entries'&&args.path==='/notes')return ['photo.jpg','scan.PNG'].map(name=>({path:'/notes/'+name,name,directory:false,symlink:false}));
  if(command==='load_image')return 'data:image/png;base64,AA==';
  if(command==='read_document'&&args.path===source)return {...converted,body:'图片识别结果',hash:'original'};
  return fallback(command,args);
 });
 await start();fileTab().click();await tick();await open('/notes');
 document.querySelector<HTMLButtonElement>('.simple-file-row[title="/notes/photo.jpg"]')!.click();
 const action=()=>[...document.querySelectorAll<HTMLButtonElement>('.figure-viewer button')].find(button=>button.textContent==='查看转换稿');
 await vi.waitFor(()=>expect(document.querySelector('.figure-viewer img')?.getAttribute('alt')).toBe('photo.jpg'));
 expect(action()).toBeUndefined();
 document.querySelector<HTMLButtonElement>('.figure-viewer [aria-label="下一张"]')!.click();
 await vi.waitFor(()=>expect(action()).toBeDefined());
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowLeft'}));await tick();
 expect(action()).toBeUndefined();
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight'}));await tick();
 expect(invoke.mock.calls.some(([name])=>name==='read_document')).toBe(false);
 action()!.click();
 await vi.waitFor(()=>expect(document.querySelector('.wysiwyg-editor')?.textContent).toContain('图片识别结果'),{timeout:4000});
 expect(document.querySelector('.figure-viewer')).toBeNull();
});

it('已索引的 PDF 默认显示原页，可切换到转换稿',async()=>{
 const source='/notes/print.PDF';
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='list_files')return[{id:1,path:'/notes/.sag-converted/print.PDF.md',name:'print.PDF.md',source_path:source}];
  if(command==='list_entries'&&args.path==='/notes')return[{path:source,name:'print.PDF',directory:false,symlink:false}];
  if(command==='preview_pdf_page')return {pages:1,src:'data:image/png;base64,AA=='};
  return fallback(command,args);
 });
 await start();
 document.querySelector<HTMLButtonElement>('.tree-name')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.simple-file-row[title="/notes/print.PDF"]')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.simple-file-row[title="/notes/print.PDF"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.pdf-preview img')).not.toBeNull());
 expect(invoke.mock.calls.some(([name])=>name==='read_document')).toBe(false);
 document.querySelector<HTMLButtonElement>('.pdf-preview .actions .outline')!.click();
 await vi.waitFor(()=>expect(invoke.mock.calls.some(([name])=>name==='read_document')).toBe(true));
 expect(document.querySelector('.pdf-preview')).toBeNull();
});

it.runIf(import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1')('订阅目录内的发布源独立展示，管理发布仍按原始路径定位',async()=>{
 const fallback=invoke.getMockImplementation()!;
 const library='/Users/test/Documents/sag-wiki',subscriptions=library+'/subscriptions',path=subscriptions+'/deep';
 const record={id:'my-site',kind:'published',path,code:'ABC123ABC128',owner:'private',
  settings:{origin:publicationOrigin,title:'博客',subtitle:'',avatar:'',theme:null,protectedSite:true,recommend:false,access:[{note:'',token:'saved'}]},
  progress:{checked:Date.now(),checkMinute:12,revision:1}};
 invoke.mockImplementation(async(command,args)=>{
  if(command==='list_sites')return [record,{id:'reader',kind:'subscribed',code:'ABC123ABC129',localPath:subscriptions+'/news',rssUrl:publicationOrigin+'/ABC123ABC129.xml',settings:{title:'资讯'},progress:{revision:1,checked:Date.now(),checkMinute:20,checkSecond:12}}];
  if(command==='list_roots')return [{path:library,name:'sag-wiki',status:'ready',count:1,error:null}];
  if(command==='list_entries'){
   const names=args.path===library?['subscriptions']:args.path===subscriptions?['deep','news']:['result.txt'];
   return names.map(name=>({name,path:args.path+'/'+name,directory:args.path!==path,symlink:false}));
  }
  return fallback(command,args);
 });
 const config=(window as unknown as Window).happyDOM.settings;
 const enabled=config.enableIframePageLoading;
 config.enableIframePageLoading=true;
 try{
  app=mount(App,{target:document.body,props:{discoverUrl:'data:text/html,discover'}});
  await vi.waitFor(()=>expect(document.querySelector('.ask-content')).not.toBeNull());
  document.querySelector<HTMLButtonElement>('.workspace-switch [title="发现"]')!.click();
  await tick();
  const frame=document.querySelector<HTMLIFrameElement>('.discover-frame')!;
  window.dispatchEvent(new MessageEvent('message',{source:frame.contentWindow,origin:new URL(frame.src).origin,
   data:{type:'sag-wiki:manage-publication',id:record.id}}));
 }finally{config.enableIframePageLoading=enabled}
 await vi.waitFor(()=>expect(document.querySelector('.source-folder')?.textContent).toContain('deep'));
 document.querySelector<HTMLButtonElement>('.source-folder')!.click();
 await vi.waitFor(()=>expect(document.querySelector(".simple-file-entry .simple-file-row")?.textContent).toContain("result.txt"));
 expect(fileTab().getAttribute('aria-current')).toBe('page');
 expect(document.querySelector('.tree-name[aria-current=page]')?.getAttribute('title')).toBe(path);
 expect(JSON.parse(localStorage.getItem('sag.sidebar.expanded')!)).toEqual([]);
 expect(document.querySelector('.tree-name[aria-current=page] .lucide-folder-up')).toBeTruthy();
 expect(document.querySelector('.publish-dialog')).toBeNull();
 document.querySelector<HTMLButtonElement>('.library-parent')!.click();
 const row=(p:string)=>document.querySelector<HTMLButtonElement>(`.simple-file-row[title="${p}"]`);
 await vi.waitFor(()=>expect(row(path)?.querySelector('.lucide-folder-up')).toBeTruthy());
 row(subscriptions)!.click();
 await vi.waitFor(()=>expect(row(subscriptions+'/news')?.querySelector('.lucide-folder-rss')).toBeTruthy());
 expect(row(path)).toBeNull();
 expect(document.querySelectorAll(`.tree-name[title="${path}"]`)).toHaveLength(1);
});

it.runIf(import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1')('我创建的仅打开网站，列表和管理窗口都可立即上传文档且不提交未保存的设置',async()=>{
 const config=(window as unknown as Window).happyDOM.settings;
 const enabled=config.enableIframePageLoading;
 config.enableIframePageLoading=true;
 const records=['site','rss'].map((id,index)=>({
  id,kind:'published',path:'/notes/'+id,code:'ABC123ABC12'+index,owner:'private',
  settings:{origin:publicationOrigin,title:id,subtitle:'',avatar:'',theme:index?null:'list',protectedSite:false,recommend:false,access:[]},
  progress:{checked:Date.now(),checkMinute:12,revision:1}
 }));
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='list_sites')return records;
  if(command==='list_entries')return [{path:args.path+'/a.md',name:'a.md',directory:false,symlink:false}];
  return fallback(command,args);
 });
 const uploads:any[]=[];
 const fetch=vi.spyOn(globalThis,'fetch').mockImplementation(async(url,init)=>{
  if(String(url).endsWith('/api/subscription'))return Response.json({protected:false});
  const meta=JSON.parse((init!.body as FormData).get('meta') as string);
  uploads.push(meta);
  return Response.json({code:meta.code,revision:meta.baseRevision+1});
 });
 try{
  app=mount(App,{target:document.body,props:{discoverUrl:'data:text/html,discover'}});
  await vi.waitFor(()=>expect(document.querySelector('.ask-content')).not.toBeNull());
  document.querySelector<HTMLButtonElement>('.workspace-switch [title="发现"]')!.click();
  await tick();
  const frame=document.querySelector<HTMLIFrameElement>('.discover-frame')!;
  const send=vi.spyOn(frame.contentWindow!,'postMessage').mockImplementation(()=>{});
  const message=(type:string,id:string)=>window.dispatchEvent(new MessageEvent('message',{source:frame.contentWindow,origin:new URL(frame.src).origin,data:{type:'sag-wiki:'+type,id,active:true,published:true}}));
  message('sharing-view','');
  await vi.waitFor(()=>expect(fetch).toHaveBeenCalledTimes(2));
  message('open-publication','rss');
  message('open-publication','site');
  expect(invoke.mock.calls.filter(([cmd])=>cmd==='open_external_link')).toEqual([['open_external_link',{url:publicationOrigin+'/'+records[0].code}]]);
  const finished=()=>send.mock.calls.filter(([data])=>data.type==='sag-wiki:sync-finished'&&data.id==='site').length;
  message('sync-publication','site');
  await vi.waitFor(()=>expect(finished()).toBe(1));
  expect(uploads).toHaveLength(1);
  message('sync-publication','site');
  await vi.waitFor(()=>expect(finished()).toBe(2));
  expect(uploads).toHaveLength(1);
  message('manage-publication','rss');
  const sync=()=>document.querySelector<HTMLButtonElement>('.published-links [aria-label="立即同步"]');
  await vi.waitFor(()=>expect(sync()).toBeTruthy());
  const title=document.querySelector<HTMLInputElement>('#publish-title')!;
  title.value='待保存';
  title.dispatchEvent(new Event('input'));
  fetch.mockResolvedValueOnce(Response.json({},{status:503}));
  sync()!.click();
  await vi.waitFor(()=>expect(document.querySelector('.submit-error')?.textContent).toContain('网站服务暂时不可用'));
  expect(uploads).toHaveLength(1);
  const retry=sync()!;
  retry.click();
  retry.click();
  await tick();
  expect(document.querySelector<HTMLButtonElement>('.dialog-footer .primary')!.disabled).toBe(true);
  await vi.waitFor(()=>expect(sync()).toBeTruthy());
  expect(document.querySelector('.submit-error')).toBeNull();
  expect(title.value).toBe('待保存');
  expect(uploads.map(({action,code,title})=>[action,code,title])).toEqual(records.map(r=>['upload',r.code,undefined]));
  expect(invoke.mock.calls.filter(([cmd])=>cmd==='save_site').at(-1)![1].record.settings.title).toBe('rss');
 }finally{config.enableIframePageLoading=enabled;fetch.mockRestore()}
});

it.runIf(import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1')('两个列表分开检查，失效记录保留到确认删除，未加密的网站不显示锁',async()=>{
 const config=(window as unknown as Window).happyDOM.settings;
 const enabled=config.enableIframePageLoading;
 config.enableIframePageLoading=true;
 const fallback=invoke.getMockImplementation()!;
 const records=['plain','locked','rss','custom'].map((id,i)=>({
  id,kind:'published',path:'/notes/'+id,code:'ABC123ABC12'+i,owner:'private',
  settings:{origin:publicationOrigin,title:id,protectedSite:id==='locked',theme:id==='rss'?null:'list',avatar:id==='custom'?'💡':''},
  progress:{checked:Date.now(),checkMinute:12,revision:1}
 }));
 const reader={id:'reader',kind:'subscribed',code:'ABC123ABC129',localPath:'/subscriptions/test',rssUrl:publicationOrigin+'/ABC123ABC129.xml',settings:{title:'我的订阅'},progress:{revision:1,checked:Date.now(),checkMinute:20,checkSecond:12}};
 invoke.mockImplementation(async(command,args)=>command==='list_sites'?[...records,reader]:fallback(command,args));
 const fetch=vi.spyOn(globalThis,'fetch').mockResolvedValueOnce(Response.json({error:'not_found'},{status:404}))
  .mockImplementation(async()=>Response.json({protected:true}));
 try{
  app=mount(App,{target:document.body,props:{discoverUrl:'data:text/html,discover'}});
  await vi.waitFor(()=>expect(document.querySelector('.ask-content')).not.toBeNull());
  document.querySelector<HTMLButtonElement>('.workspace-switch [title="发现"]')!.click();
  await tick();
  const frame=document.querySelector<HTMLIFrameElement>('.discover-frame')!;
  const send=vi.spyOn(frame.contentWindow!,'postMessage').mockImplementation(()=>{});
  frame.dispatchEvent(new Event('load'));
  const published=()=>send.mock.calls.map(([v])=>v).filter(v=>v.type==='sag-wiki:sharing-preview').at(-1).records.published;
  expect(published().map((p:any)=>decodeURIComponent(p.avatar).match(/lucide-([a-z]+)/)?.[1]??p.avatar)).toEqual(['globe','lock','rss','💡']);
  expect(JSON.stringify(published())).not.toContain('private');
  const enter=()=>window.dispatchEvent(new MessageEvent('message',{source:frame.contentWindow,origin:new URL(frame.src).origin,data:{type:'sag-wiki:sharing-view',active:true,published:true}}));
  enter();enter();
  await vi.waitFor(()=>expect(fetch).toHaveBeenCalledTimes(4));
  expect(published().map((p:any)=>p.name)).toEqual(['plain','locked','rss','custom']);
  expect(published().filter((p:any)=>p.expired).map((p:any)=>p.name)).toEqual(['plain']);
  expect(invoke.mock.calls.some(([cmd])=>cmd==='delete_site')).toBe(false);
  expect(invoke.mock.calls.filter(([cmd])=>cmd==='save_site')).toHaveLength(1);
  const message=(data:object)=>window.dispatchEvent(new MessageEvent('message',{source:frame.contentWindow,origin:new URL(frame.src).origin,data}));
  const remove=(id:string)=>message({type:'sag-wiki:delete-expired',id});
  remove('locked');await tick();
  expect(document.querySelector('[role=dialog]')).toBeNull();
  remove('plain');
  const confirm=async()=>{
   await vi.waitFor(()=>expect(document.querySelector('[role=dialog] .primary')?.textContent).toContain('删除'));
   document.querySelector<HTMLButtonElement>('[role=dialog] .primary')!.click();
   await vi.waitFor(()=>expect(document.querySelector('[role=dialog]')).toBeNull());
  };
  await confirm();
  expect(invoke).toHaveBeenCalledWith('delete_site',{id:'plain',published:true});
  expect(published().map((p:any)=>p.name)).toEqual(['locked','rss','custom']);
  fetch.mockResolvedValueOnce(Response.json({error:'not_found'},{status:404}));
  const subscribed=()=>send.mock.calls.map(([v])=>v).filter(v=>v.type==='sag-wiki:sharing-preview').at(-1).records.subscribed;
  message({type:'sag-wiki:sharing-view',active:true,published:false});
  await vi.waitFor(()=>expect(subscribed()[0].expired).toBe(true));
  expect(fetch).toHaveBeenCalledTimes(5);
  remove('reader');await confirm();
  expect(invoke).toHaveBeenCalledWith('delete_site',{id:'reader',published:false});
  expect(subscribed()).toHaveLength(0);
  expect(fetch).toHaveBeenCalledTimes(5);
 }finally{fetch.mockRestore();config.enableIframePageLoading=enabled;sessionStorage.removeItem('sag.discover.sharing-view')}
});

it.each(['演示 文稿.PPTX','历史.ppt','预算.xlsx'])('先预览 %s 的正文，再按需打开原文件',async name=>{
 const path='/notes/'+name;
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='list_entries'&&args.path==='/notes')return[{name,path,directory:false,symlink:false}];
  if(command==='preview_document')return '# Slides';
  return fallback(command,args);
 });
 await start();fileTab().click();await tick();await open('/notes');
 document.querySelector<HTMLButtonElement>('.simple-file-entry.unindexed .simple-file-row')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.named-file-preview')?.textContent).toContain('Slides'));
 expect(invoke).toHaveBeenCalledWith('preview_document',{path});
 expect(invoke.mock.calls.some(([name])=>name==='open_source_file')).toBe(false);
 const openFile=document.querySelector<HTMLButtonElement>('.named-preview-dialog .open-original')!;
 expect(openFile.title).toBe('打开原文件');
 expect(openFile.textContent).toBe('');
 expect(openFile.querySelector('svg')).not.toBeNull();
 openFile.click();
 expect(invoke).toHaveBeenCalledWith('open_source_file',{path});
});

it.runIf(import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1')('自己的发布可预览但不能重复订阅，同名的其他网站仍可订阅',async()=>{
 const config=(window as unknown as Window).happyDOM.settings;
 const enabled=config.enableIframePageLoading;
 config.enableIframePageLoading=true;
 const code='ABCDE1234567';
 const site={id:'mine',kind:'published',code,owner:'owner-secret',path:'/notes',progress:{revision:1,checked:Date.now(),checkMinute:12},
  settings:{origin:publicationOrigin,title:'测试站',protectedSite:true,access:[{token:'private-token',note:''}],theme:null}};
 const fallback=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(cmd,args)=>{
  if(cmd==='list_sites')return [site];
  if(cmd==='channel_folder')return '/notes/subscriptions/test';
  return fallback(cmd,args);
 });
 const fetch=vi.spyOn(globalThis,'fetch').mockImplementation(async(_,init)=>{
  const query=JSON.parse(String(init?.body));
  if(query.action==='info')return Response.json({protected:false,title:'测试站',mode:'site_rss'});
  if(query.action==='access'){
   expect(query.token).toBe('private-token');
   return Response.json({protected:true,title:'测试站',credential:'reader-secret',mode:'rss_only'});
  }
  expect(new Headers(init?.headers).get('Authorization')).toBe('Bearer reader-secret');
  if(query.action==='preview')return Response.json({articles:[]});
  expect(query.action).toBe('sync');
  return Response.json({files:[],removed:[],targetRevision:1,title:'测试站',mode:'rss_only'});
 });
 try{
  app=mount(App,{target:document.body,props:{discoverUrl:'data:text/html,discover'}});
  await vi.waitFor(()=>expect(document.querySelector('.ask-content')).not.toBeNull());
  document.querySelector<HTMLButtonElement>('.workspace-switch [title="发现"]')!.click();
  await tick();
  const frame=document.querySelector<HTMLIFrameElement>('.discover-frame')!;
  const send=vi.spyOn(frame.contentWindow!,'postMessage').mockImplementation(()=>{});
  const message=(type:string,values:object={id:site.id})=>window.dispatchEvent(new MessageEvent('message',{source:frame.contentWindow,origin:new URL(frame.src).origin,data:{type:'sag-wiki:'+type,subscribed:true,...values}}));
  message('preview-site');
  await vi.waitFor(()=>expect(send.mock.calls.some(([data])=>data.type==='sag-wiki:site-articles'&&data.articles)).toBe(true));
  message('lookup-publication',{origin:publicationOrigin,code,rss:true,token:'private-token',request:1});
  await vi.waitFor(()=>expect(send.mock.calls.find(([data])=>data.type==='sag-wiki:publication-result')?.[0].result.id).toBe(site.id));
  const other='ABCDE1234568';
  message('site-ids',{codes:[code,other]});
  const records=send.mock.calls.filter(([data])=>data.type==='sag-wiki:sharing-preview').at(-1)![0].records;
  expect(records.published[0].code).toBe(code);
  message('preview-subscribe');
  message('preview-subscribe',{code});
  await vi.waitFor(()=>expect(send.mock.calls.filter(([data])=>data.type==='sag-wiki:subscription-finished')).toHaveLength(2));
  const confirm=()=>document.querySelector<HTMLButtonElement>('.dialog-footer .primary');
  expect(confirm()).toBeNull();
  expect(invoke.mock.calls.some(([cmd])=>cmd==='save_site')).toBe(false);
  message('preview-subscribe',{code:other});
  await vi.waitFor(()=>expect(confirm()?.textContent).toBe('确认订阅'));
  document.querySelector<HTMLButtonElement>('.dialog-footer .outline')!.click();
  expect(JSON.stringify(send.mock.calls)).not.toMatch(/owner-secret|private-token|reader-secret/);
 }finally{config.enableIframePageLoading=enabled;fetch.mockRestore()}
});

it.runIf(import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1')('发现设置按创建、订阅分组，保存后隐藏入口，重开仍可管理和恢复',async()=>{
 const config=(window as unknown as Window).happyDOM.settings;
 const enabled=config.enableIframePageLoading;
 config.enableIframePageLoading=true;
 const fallback=invoke.getMockImplementation()!;
 let saved={};
 const progress={revision:1,checked:Date.now(),checkMinute:12,checkSecond:30};
 invoke.mockImplementation(async(cmd,args)=>{
  if(cmd==='save_settings'){saved=args.settings;return}
  if(cmd==='get_settings')return {...await fallback(cmd,args),...saved,answer:{url:'https://example.com',model:'demo',models:['demo']},jev:{url:'https://example.com',model:'jev',models:[]},retrieval:{},excluded:[]};
  if(cmd==='list_sites')return [
   {id:'read',kind:'subscribed',code:'ABC123ABC129',localPath:'/subscriptions/news',rssUrl:publicationOrigin+'/ABC123ABC129.xml',settings:{title:'订阅示例'},progress},
   {id:'post',kind:'published',code:'ABC123ABC128',path:'/notes',settings:{origin:publicationOrigin,title:'发布示例',theme:'list',access:[],avatar:'💡',subtitle:''},progress}
  ];
  return fallback(cmd,args);
 });
 const tab=()=>document.querySelector<HTMLButtonElement>('.workspace-switch [title="发现"]');
 const toggle=()=>document.querySelector<HTMLButtonElement>('.home-tabs [role=checkbox][aria-label="发现"]')!;
 const first=()=>document.querySelector<HTMLButtonElement>('.start-page-select')!;
 const click=(selector:string)=>document.querySelector<HTMLButtonElement>(selector)!.click();
 async function openSettings(){
  click('.sidebar-settings');
  await tick();
 }
 async function sites(){
  const nav=[...document.querySelectorAll<HTMLButtonElement>('.settings-nav button')];
  const index=nav.findIndex(b=>b.textContent==='发现设置');
  expect(nav[index-1].textContent).toBe('网页剪藏');
  nav[index].click();
  await tick();
  expect([...document.querySelectorAll('.settings-content h3')].map(h=>h.textContent)).toEqual(['我创建的','我订阅的']);
 }
 try{
  app=mount(App,{target:document.body,props:{discoverUrl:'data:text/html,discover'}});
  await vi.waitFor(()=>expect(document.querySelector('.ask-content')).toBeTruthy());
  tab()!.click();await tick();
  await openSettings();
  expect(toggle().getAttribute('aria-checked')).toBe('true');
  expect(first().textContent).toBe('问答');
  first().dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,button:0,pointerType:'mouse'}));
  const option='[role=option][data-value="discover"]';
  await vi.waitFor(()=>expect(document.querySelector(option)?.textContent).toContain('发现'));
  document.querySelector(option)!.dispatchEvent(new PointerEvent('pointerup',{bubbles:true,pointerType:'mouse'}));await tick();
  click('.settings-footer .primary');
  await vi.waitFor(()=>expect(saved).toMatchObject({start_page:'discover',hidden_tabs:[]}));
  await unmount(app);app=undefined;
  app=mount(App,{target:document.body,props:{discoverUrl:'data:text/html,discover'}});
  await vi.waitFor(()=>expect(tab()?.getAttribute('aria-current')).toBe('page'));
  await openSettings();
  expect(first().textContent).toBe('发现');
  await sites();
  expect(document.querySelector('[aria-label="我创建的"]')?.textContent).toContain('发布示例');
  expect(document.querySelector('[aria-label="我订阅的"]')?.textContent).toContain('订阅示例');
  click('[aria-label="我创建的"] .site-icon');
  click('[aria-label="我订阅的"] .site-label strong');
  expect(invoke.mock.calls.filter(([cmd])=>cmd==='open_external_link')).toEqual([
   ['open_external_link',{url:publicationOrigin+'/ABC123ABC128'}],
   ['open_external_link',{url:publicationOrigin+'/ABC123ABC129'}]
  ]);
  click('.settings-nav button');await tick();
  toggle().click();await tick();
  click('.settings-cancel');
  await vi.waitFor(()=>expect(document.querySelector('.settings-window')).toBeNull());
  expect(tab()).toBeTruthy();
  await openSettings();
  expect(toggle().getAttribute('aria-checked')).toBe('true');
  toggle().click();await tick();
  click('.settings-footer .primary');
  await vi.waitFor(()=>expect(tab()).toBeNull());
  expect(document.querySelector('.discover-frame')).toBeNull();
  expect(document.querySelector('.workspace-switch .active')?.textContent).toBe('问答');
  await unmount(app);app=undefined;
  await start();
  expect(tab()).toBeNull();
  await openSettings();
  expect(toggle().getAttribute('aria-checked')).toBe('false');
  expect(first().textContent).toBe('问答');
  await sites();
  click('[aria-label="我创建的"] .outline');
  await vi.waitFor(()=>expect(document.querySelector('.publish-dialog h2')?.textContent).toBe('管理发布'));
  click('.publish-dialog .dialog-head button');
  await vi.waitFor(()=>expect(document.querySelector('.publish-dialog')).toBeNull());
  click('[aria-label="我订阅的"] .outline');
  await vi.waitFor(()=>expect(document.querySelector('.dialog-body')?.textContent).toContain('已下载的文件会保留在本机'));
  click('.dialog-footer .primary');
  await vi.waitFor(()=>expect(document.querySelector('[aria-label="我订阅的"]')?.textContent).toContain('还没有订阅网站'));
  expect(invoke).toHaveBeenCalledWith('delete_site',{id:'read',published:false});
  expect(document.querySelector('[aria-label="我创建的"]')?.textContent).toContain('发布示例');
  click('.settings-nav button');await tick();
  toggle().click();await tick();
  click('.settings-footer .primary');
  await vi.waitFor(()=>expect(tab()).toBeTruthy());
 }finally{config.enableIframePageLoading=enabled;localStorage.removeItem('sag.discover.visible');localStorage.removeItem('sag.discover.start')}
});

it.runIf(import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1')('发现设置只在订阅列表提供对应的复制操作，专属订阅链接保留访问令牌',async()=>{
 const fallback=invoke.getMockImplementation()!;
 const code='ABC123ABC120',url=publicationOrigin+'/'+code;
 invoke.mockImplementation(async(cmd,args)=>{
  if(cmd==='get_settings')return {...await fallback(cmd,args),answer:{url:'https://example.com',model:'demo',models:['demo']},jev:{url:'https://example.com',model:'jev',models:[]},retrieval:{},excluded:[]};
  if(cmd==='list_sites')return ['protected','rss','expired','legacy'].map((id,i)=>({
   id,kind:'subscribed',code:code.slice(0,-1)+i,localPath:'/subscriptions/'+id,
   rssUrl:url.slice(0,-1)+i+'.xml'+(i===0?'?token=demo':''),
   credential:i===0||i===3?'private':undefined,settings:{title:id,hasSite:i!==1},
   progress:{revision:1,checked:Date.now(),checkMinute:12,checkSecond:30,remoteRemoved:i===2}
  }));
  return fallback(cmd,args);
 });
 const write=vi.spyOn(navigator.clipboard,'writeText').mockResolvedValue(undefined);
 try{
  await start();
  document.querySelector<HTMLButtonElement>('.sidebar-settings')!.click();
  await tick();
  [...document.querySelectorAll<HTMLButtonElement>('.settings-nav button')].find(b=>b.textContent==='发现设置')!.click();
  await tick();
  const rows=document.querySelectorAll('[aria-label="我订阅的"] .site-row');
  rows[0].querySelector<HTMLButtonElement>('.site-label')!.click();
  expect(invoke).toHaveBeenCalledWith('open_external_link',{url});
  expect(rows[2].querySelector<HTMLButtonElement>('.site-label')!.disabled).toBe(true);
  const site='[aria-label="复制网站链接"]',rss='[aria-label="复制 RSS 链接"]';
  rows[0].querySelector<HTMLButtonElement>(site)!.click();
  expect(write).toHaveBeenLastCalledWith(url);
  rows[0].querySelector<HTMLButtonElement>(rss)!.click();
  expect(write).toHaveBeenLastCalledWith(url+'.xml?token=demo');
  expect(rows[1].querySelector(site)).toBeNull();
  rows[1].querySelector<HTMLButtonElement>(rss)!.click();
  expect(write).toHaveBeenLastCalledWith(url.slice(0,-1)+'1.xml');
  expect(rows[2].querySelector(site+','+rss)).toBeNull();
  rows[3].querySelector<HTMLButtonElement>(rss)!.click();
  expect(write).toHaveBeenCalledTimes(3);
  await tick();
  expect(document.querySelector('#notice')?.textContent).toContain('重新输入网站链接和密码');
  rows[1].querySelector<HTMLButtonElement>('.site-label')!.click();
  await vi.waitFor(()=>expect(document.querySelector('.settings-window')).toBeNull());
  expect(fileTab().getAttribute('aria-current')).toBe('page');
  expect(invoke.mock.calls.filter(([cmd])=>cmd==='open_external_link')).toHaveLength(1);
 }finally{write.mockRestore()}
});

it('切换顶部标签保留未提交的任务，主动返回后才退出编辑',async()=>{
 const fallback=invoke.getMockImplementation()!;
 const tasks=vi.fn((_kind:string)=>({tasks:[],results:[],templates:[]}));
 invoke.mockImplementation(async(cmd,args)=>cmd==='scheduled_tasks'?tasks(args.action.kind):fallback(cmd,args));
 await start();
 const click=async(selector:string)=>{document.querySelector<HTMLButtonElement>(selector)!.click();await tick()};
 const switchTab=(label:string)=>click(`.workspace-switch [aria-label="${label}"]`);
 const input=(selector:string,value:string)=>{
  const field=document.querySelector<HTMLInputElement>(selector)!;
  field.value=value;field.dispatchEvent(new Event('input',{bubbles:true}));
 };
 await switchTab('任务');
 await vi.waitFor(()=>expect(document.querySelector('.tasks-page .feed')).toBeTruthy());
 await click('.new-task');
 input('.title-field input','季度盘点');
 input('#task-prompt','列出各项目进展');
 input('.tasks-page input[type=time]','14:30');
 await click('.tasks-page .picker');
 await click('.scheduled-dialog .scope-tree-label [role=checkbox]');
 await click('.scheduled-dialog .dialog-footer .primary');
 for(const label of ['问答','搜索','文件']){
  await switchTab(label);
  expect(document.querySelector('.workspace-switch .active')?.textContent).toBe(label);
  expect(document.querySelector('.tasks-page:not([hidden])')).toBeNull();
  await switchTab('任务');
  expect(document.querySelector<HTMLInputElement>('.title-field input')?.value).toBe('季度盘点');
  expect(document.querySelector<HTMLTextAreaElement>('#task-prompt')?.value).toBe('列出各项目进展');
  expect(document.querySelector<HTMLInputElement>('.tasks-page input[type=time]')?.value).toBe('14:30');
  expect(document.querySelector('.tasks-page .picker')?.textContent).toContain('notes');
 }
 expect(tasks.mock.calls).toEqual([['list']]);
 await click('.compose-head [aria-label="返回任务"]');
 await switchTab('搜索');
 expect(document.querySelector('.tasks-page')).toBeNull();
 await switchTab('任务');
 await vi.waitFor(()=>expect(document.querySelector('.tasks-page .feed')).toBeTruthy());
 expect(document.querySelector('#task-prompt')).toBeNull();
});

it('首页标签栏保留至少一项，关闭首屏后选中首个可见项并在重启时恢复',async()=>{
 const fallback=invoke.getMockImplementation()!;
 let saved={};
 invoke.mockImplementation(async(cmd,args)=>{
  if(cmd==='save_settings'){saved=args.settings;return}
  if(cmd==='get_settings')return {...await fallback(cmd,args),...saved,answer:{url:'https://example.com',model:'demo',models:['demo']},jev:{url:'https://example.com',model:'jev',models:[]},retrieval:{},excluded:[]};
  if(cmd==='scheduled_tasks')return {tasks:[],results:[],templates:[]};
  return fallback(cmd,args);
 });
 await start();
 document.querySelector<HTMLButtonElement>('.sidebar-settings')!.click();await tick();
 const toggle=(name:string)=>document.querySelector<HTMLButtonElement>(`.home-tabs [aria-label="${name}"]`)!;
 for(const name of ['问答','搜索','文件','发现']){
  if(name==='发现'&&!toggle(name))continue;
  toggle(name).click();await tick();
 }
 expect(toggle('任务').disabled).toBe(true);
 expect(toggle('启动页面').textContent).toBe('任务');
 expect(toggle('启动页面').disabled).toBe(true);
 document.querySelector<HTMLButtonElement>('.settings-footer .primary')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.workspace-switch .active')?.textContent).toBe('任务'));
 expect(document.querySelectorAll('.workspace-switch button')).toHaveLength(1);
 await unmount(app!);app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('.workspace-switch .active')?.textContent).toBe('任务'));
 expect(document.querySelectorAll('.workspace-switch button')).toHaveLength(1);
});
