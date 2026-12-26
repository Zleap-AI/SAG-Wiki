// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import App from '../src/App.svelte';
const {invoke,nativeWindow}=vi.hoisted(()=>({invoke:vi.fn(),nativeWindow:{onCloseRequested:async()=>()=>{},minimize:vi.fn(async()=>{}),toggleMaximize:vi.fn(async()=>{}),isMaximized:vi.fn(async()=>false),close:vi.fn(async()=>{})}}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async()=>()=>{})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>nativeWindow}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:vi.fn()}));
const conversations=Array.from({length:50},(_,i)=>({id:`chat-${i}`,title:`会话 ${i}`,updated:i,deleted:false,messages:[{question:`问题 ${i}`,answer:i===41?'Deep connection tracing':'回答 '+i,model:'test',evidence:[],scope:[],references:[],status:'complete',error:null,retrieval_question:`问题 ${i}`}]}));
const keys=['sag.sidebar.width','sag.history.scroll','sag.assistant.history.scroll','sag.sidebar.library.scroll','sag.sidebar.expanded'];
let app:ReturnType<typeof mount>;
beforeEach(()=>{
 keys.forEach(key=>localStorage.removeItem(key));localStorage.setItem('sag.onboarding.seen','1');
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return{theme:'light',start_page:'ask',editor_size:15,answer:{model:'test',models:['test']}};
  if(command==='get_conversation')return conversations.find(c=>c.id===args.id);
  if(command==='list_conversations'){
   if(args.help)return [];
   const terms=args.query.toLowerCase().split(/\s+/);
   return conversations.filter(c=>terms.every((t:string)=>(c.title+' '+c.messages[0].answer).toLowerCase().includes(t)))
    .slice(args.offset,args.limit==null?undefined:args.offset+args.limit).map(({id,title,updated})=>({id,title,updated}));
  }
  if(command==='list_roots')return[{path:'/notes',name:'Knowledge',status:'ready',count:80,error:null}];
  if(command==='list_entries')return Array.from({length:80},(_,i)=>({path:`/notes/file-${i}.md`,name:`file-${i}.md`,directory:false,symlink:false}));
  return[];
 });
});
afterEach(async()=>{await unmount(app);document.body.innerHTML='';keys.forEach(key=>localStorage.removeItem(key));vi.restoreAllMocks();vi.clearAllMocks()});
async function start(){app=mount(App,{target:document.body});await vi.waitFor(()=>expect(document.querySelectorAll('.history-row')).toHaveLength(30));await tick()}
it('助手与知识库的会话列表和搜索仅显示各自记录',async()=>{
 const assistant={...conversations[0],id:'help-1',title:'怎么在浏览器里访问？',messages:[{...conversations[0].messages[0],help:true,answer:'助手回答'}]};
 const original=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,...args)=>command==='list_conversations'&&args[0].help?[assistant]:original(command,...args));
 localStorage.setItem('sag.history.scroll','120');
 localStorage.setItem('sag.assistant.history.scroll','24');
 await start();
 const home=()=>document.querySelector<HTMLElement>('.ask-content')!;
 const click=(selector:string)=>document.querySelector<HTMLButtonElement>(selector)!.click();
 expect(home().textContent).not.toContain(assistant.title);
 click('button[aria-label="搜索会话"]');await tick();
 expect(document.querySelectorAll('.history-search-result')).toHaveLength(30);
 expect(document.querySelector('.history-search-results')?.textContent).not.toContain(assistant.title);
 click('button[aria-label="关闭会话列表"]');await tick();
 click('.help-entry button');
 await vi.waitFor(()=>expect(document.querySelector('.conversation-item')?.textContent).toContain(assistant.title));
 expect(home().scrollTop).toBe(24);
 expect(document.querySelectorAll('.history-row')).toHaveLength(1);
 click('button[aria-label="搜索会话"]');await tick();
 expect(document.querySelectorAll('.history-search-result')).toHaveLength(1);
 expect(document.querySelector('.history-search-result')?.textContent).toContain(assistant.title);
 click('.history-search-result');
 await vi.waitFor(()=>expect(document.querySelector('.answer-text')?.textContent).toBe('助手回答'));
 click('button[aria-label="返回会话列表"]');
 await vi.waitFor(()=>expect(document.querySelector('.conversation-item')?.textContent).toContain(assistant.title));
 click('.help-entry button');
 await vi.waitFor(()=>expect(document.querySelectorAll('.history-row')).toHaveLength(30));
 expect(home().scrollTop).toBe(120);
 expect(home().textContent).not.toContain(assistant.title);
});
it('搜索历史标题和内容，键盘打开结果，并保留原列表位置',async()=>{
 await start();
 const list=document.querySelector<HTMLElement>('.ask-content')!;list.scrollTop=520;list.dispatchEvent(new Event('scroll'));
 document.querySelector<HTMLButtonElement>('button[aria-label="搜索会话"]')!.click();await tick();
 const input=document.querySelector<HTMLInputElement>('input[aria-label="搜索会话"]')!;
 input.value='TRACING';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 await vi.waitFor(()=>expect(document.querySelectorAll('.history-search-result')).toHaveLength(1));
 const result=document.querySelector<HTMLButtonElement>('.history-search-result')!;
 expect(result.tabIndex).toBe(-1);expect(result.textContent).toContain('会话 41');expect(document.querySelectorAll('.history-search-result')).toHaveLength(1);
 input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));
 await vi.waitFor(()=>expect(document.querySelector('.history-search-dialog')).toBeNull());
 expect(document.querySelector('.answer-text')?.textContent).toBe('Deep connection tracing');
 document.querySelector<HTMLButtonElement>('[aria-label="返回会话列表"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('button[aria-label="搜索会话"]')).not.toBeNull());
 expect(document.querySelector<HTMLElement>('.ask-content')!.scrollTop).toBe(520);
 document.querySelector<HTMLButtonElement>('button[aria-label="搜索会话"]')!.click();await tick();
 const titleInput=document.querySelector<HTMLInputElement>('input[aria-label="搜索会话"]')!;
 titleInput.value='会话 23';titleInput.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 await vi.waitFor(()=>expect(document.querySelector('.history-search-result')?.textContent).toContain('会话 23'));
 expect(document.querySelectorAll('.history-search-result')).toHaveLength(1);
 titleInput.value='完全不存在';titleInput.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 await vi.waitFor(()=>expect(document.querySelector('.history-search-empty')?.textContent).toContain('没有找到相关会话'));
});
it('会话列表放在右侧问答首页，左侧只保留知识库',async()=>{
 localStorage.setItem('sag.sidebar.tab','conversations');
 await start();
 expect(document.querySelector('.sidebar-tabs')).toBeNull();
 expect(document.querySelector('.conversation-sidebar')).toBeNull();
 expect(document.querySelector('.sidebar>.tree')).not.toBeNull();
 expect(document.querySelector('.sidebar .chat-new')).toBeNull();
 expect(document.querySelector('.desktop-window>.desktop-titlebar')).toBeNull();
 expect(document.querySelector('.window-title')).toBeNull();
 expect(document.querySelector('.sidebar .sidebar-titlebar[data-tauri-drag-region]')).not.toBeNull();
 expect(document.querySelector('.sidebar-titlebar [aria-label="收起侧边栏"]')).not.toBeNull();
 expect(document.querySelector('.brand-row button')).toBeNull();
 expect(document.querySelector('.workspace-header[data-tauri-drag-region]')).not.toBeNull();
 expect(document.querySelectorAll('.sidebar-titlebar .window-controls button')).toHaveLength(3);
 expect(document.querySelector('.sidebar-titlebar [aria-label="最小化"]')).not.toBeNull();
 expect(document.querySelector('.sidebar .recent-conversations')).toBeNull();
 expect(document.querySelectorAll('.workspace .recent-conversations .history-row')).toHaveLength(30);
 expect(document.querySelector('.workspace .topbar')).toBeNull();
 expect(document.querySelectorAll('.recent-conversations[aria-label="会话列表"] .recent-heading svg')).toHaveLength(2);
 expect(document.querySelector('.recent-heading')?.textContent).not.toContain('会话列表');
 expect(document.querySelector('[aria-label="调整会话与知识库区域大小"]')).toBeNull();
 document.querySelector<HTMLButtonElement>('.workspace .conversation-item')!.click();await tick();
 await vi.waitFor(()=>expect(document.querySelector('.answer-text')?.textContent).toBe('回答 0'));
 expect(document.querySelector('.workspace .recent-conversations')).toBeNull();
 expect(document.querySelector('.workspace .topbar')).toBeNull();
 document.querySelector<HTMLButtonElement>('[aria-label="返回会话列表"]')!.click();
 await vi.waitFor(()=>expect(document.querySelectorAll('.history-row')).toHaveLength(30));
 expect(document.querySelector('.answer-text')).toBeNull();
 document.querySelector<HTMLButtonElement>('.conversation-item')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.answer-text')?.textContent).toBe('回答 0'));
});
it('拖动侧栏右边缘调整宽度，折叠和重新打开后保持，双击恢复默认宽度',async()=>{
 await start();
 const handle=()=>document.querySelector<HTMLElement>('.sidebar-resizer')!;
 const width=()=>document.querySelector<HTMLElement>('.shell')!.style.getPropertyValue('--sidebar-width');
 expect(width()).toBe('252px');
 handle().setPointerCapture=vi.fn();
 const pointer=(type:string,clientX:number)=>handle().dispatchEvent(new PointerEvent(type,{pointerId:1,isPrimary:true,button:0,clientX}));
 pointer('pointerdown',250);
 pointer('pointermove',346);await tick();
 expect(width()).toBe('348px');
 expect(localStorage.getItem('sag.sidebar.width')).toBeNull();
 pointer('lostpointercapture',346);
 expect(localStorage.getItem('sag.sidebar.width')).toBe('348');
 document.querySelector<HTMLButtonElement>('[aria-label="收起侧边栏"]')!.click();await tick();
 expect(handle()).toBeNull();
 document.querySelector<HTMLButtonElement>('[aria-label="展开侧边栏"]')!.click();await tick();
 expect(handle().getAttribute('aria-valuenow')).toBe('348');
 await unmount(app);await start();
 expect(width()).toBe('348px');
 handle().dispatchEvent(new MouseEvent('dblclick'));await tick();
 expect(width()).toBe('252px');
 await unmount(app);await start();
 expect(width()).toBe('252px');
});
it('会话和知识库独立保存滚动位置，收起侧栏与重开应用后恢复',async()=>{
 await start();
 document.querySelector<HTMLButtonElement>('[aria-label="展开Knowledge"]')!.click();await tick();await tick();
 const list=document.querySelector<HTMLElement>('.ask-content')!;
 const tree=document.querySelector<HTMLElement>('.tree')!;
 list.scrollTop=430;list.dispatchEvent(new Event('scroll'));
 tree.scrollTop=170;tree.dispatchEvent(new Event('scroll'));
 document.querySelector<HTMLButtonElement>('[aria-label="收起侧边栏"]')!.click();await tick();
 expect(document.querySelector('.sidebar-titlebar [aria-label="展开侧边栏"]')).not.toBeNull();
 document.querySelector<HTMLButtonElement>('[aria-label="展开侧边栏"]')!.click();await tick();
 expect(list.scrollTop).toBe(430);expect(tree.scrollTop).toBe(170);
 await unmount(app);await start();
 expect(document.querySelector<HTMLElement>('.ask-content')!.scrollTop).toBe(430);
 expect(document.querySelector<HTMLElement>('.tree')!.scrollTop).toBe(170);
 expect(document.querySelector('[aria-label="折叠Knowledge"]')).not.toBeNull();
});

it('没有历史会话时只显示提问区，不保留列表或顶部导航的空位',async()=>{
 const original=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,...args)=>command==='list_conversations'?[]:original(command,...args));
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('[aria-label="发送问题"]')).not.toBeNull());
 expect(document.querySelector('.ask-home')).not.toBeNull();
 expect(document.querySelector('.ask-home.has-history')).toBeNull();
 expect(document.querySelector('.recent-conversations')).toBeNull();
 expect(document.querySelector('.workspace .topbar')).toBeNull();
});

it('关闭本地写入工具后，对话首页只介绍查阅能力',async()=>{
 const original=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,...args)=>{
  const value=await original(command,...args);
  return command==='get_settings'?{...value,model_profiles:{test:{sag2_enabled:true,mcp_tools:{'builtin:local':['edit']}}}}:value;
 });
 await start();
 expect(document.querySelector('.ask-home .welcome p')?.textContent).toBe('跨文件查找信息，随时查看原文。');
});
it('对话与搜索切换位于右侧顶部，折叠左栏后仍可切换并保留会话',async()=>{
 await start();
 expect(document.querySelector('.sidebar nav')).toBeNull();
 const nav=document.querySelector<HTMLElement>('.workspace-header nav')!;
 expect(nav).not.toBeNull();
 const ask=nav.querySelector<HTMLButtonElement>('[title="对话"]')!;
 const search=nav.querySelector<HTMLButtonElement>('[title="搜索（⌘ / Ctrl + K）"]')!;
 expect(ask.getAttribute('aria-current')).toBe('page');
 expect(document.querySelector('.ask-home .welcome p')?.textContent).toBe('跨文件查找资料，也能直接创建和编辑文档。');
 document.querySelector<HTMLButtonElement>('.conversation-item')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.answer-text')?.textContent).toBe('回答 0'));
 expect(document.querySelector('.workspace-header [aria-label="返回会话列表"]')).not.toBeNull();
 search.click();
 await vi.waitFor(()=>expect(search.getAttribute('aria-current')).toBe('page'));
 const searchInput=document.querySelector<HTMLInputElement>('.search-page [aria-label="搜索关键词"]');
 expect(searchInput).not.toBeNull();
 expect(document.activeElement).toBe(searchInput);
 document.querySelector<HTMLButtonElement>('[aria-label="收起侧边栏"]')!.click();await tick();
 ask.click();
 await vi.waitFor(()=>expect(ask.getAttribute('aria-current')).toBe('page'));
 expect(document.querySelector('.answer-text')?.textContent).toBe('回答 0');
});

it('没有文件夹时说明用途，快捷按钮打开文件夹选择窗口',async()=>{
 const original=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,...args)=>{
  if(command==='list_roots')return [];
  if(command==='browse_folders')return {path:'/home',parent:'/',home:'/home',folders:[]};
  return original(command,...args);
 });
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('.folder-empty-state')).not.toBeNull());
 expect(document.querySelector('.folder-empty-state')?.textContent).toContain('添加文件夹后，即可对其中的文件提问和搜索。');
 document.querySelector<HTMLButtonElement>('.folder-empty-state button')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.folder-picker')).not.toBeNull());
 expect(invoke.mock.calls.some(([command])=>command==='browse_folders')).toBe(true);
});

it('右上角三个入口直达相应设置，保留未发送的问题',async()=>{
 const original=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,...args)=>{
  if(command==='get_cli_settings')return{access:{enabled:true},installations:[]};
  if(command==='get_web_clipper')return{packages:['chrome','safari']};
  const result=await original(command,...args);
  if(command==='get_settings')return{...result,
   answer:{...result.answer,url:'https://example.com/v1',has_key:false},
   jev:{url:'https://example.com/v1',model:'jev',models:[],has_key:false},
   retrieval:{candidate_k:50,seed_k:10,expansion_term_limit:20,max_hops:1,top_k:10,chunk_chars:512},
   excluded:[],watch:true,show_hidden:false,timeout_secs:120,answer_context_tokens:65536,answer_output_tokens:2048,
  };
  return result;
 });
 await start();
 const input=document.querySelector<HTMLTextAreaElement>('[aria-label="向你的文件提问"]')!;
 input.value='未发送的问题';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 const actions=Array.from(document.querySelectorAll<HTMLButtonElement>('.workspace-header .workspace-actions button'));
 expect(actions.map(button=>button.getAttribute('aria-label'))).toEqual(['数据源','网页剪藏','CLI']);
 const pages=['数据源','网页剪藏','CLI设置'];
 for(const [index,button] of actions.entries()){
  button.click();
  await vi.waitFor(()=>expect(document.querySelector('.settings-page-heading h2')?.textContent).toBe(pages[index]));
  if(index===2)expect(document.querySelector('.cli-settings')).not.toBeNull();
  document.querySelector<HTMLButtonElement>('[aria-label="关闭设置"]')!.click();await tick();
  expect(input.value).toBe('未发送的问题');
 }
 expect(invoke.mock.calls.some(([command])=>command==='install_cli_integration'||command==='run_query')).toBe(false);
});


it('Windows 侧栏展开与收起时均可操作窗口，并同步最大化与还原',async()=>{
 await start();
 const controls=()=>document.querySelector('.sidebar-titlebar .window-controls')!;
 expect(controls()).not.toBeNull();
 controls().querySelector<HTMLButtonElement>('[aria-label="最小化"]')!.click();
 expect(nativeWindow.minimize).toHaveBeenCalledOnce();
 nativeWindow.isMaximized.mockResolvedValueOnce(true);
 controls().querySelector<HTMLButtonElement>('[aria-label="最大化"]')!.click();
 await vi.waitFor(()=>expect(controls().querySelector('[aria-label="还原窗口"]')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('[aria-label="收起侧边栏"]')!.click();await tick();
 expect(document.querySelector('.real-client.compact-sidebar')).not.toBeNull();
 expect(controls().querySelectorAll('button')).toHaveLength(3);
 controls().querySelector<HTMLButtonElement>('[aria-label="还原窗口"]')!.click();
 await vi.waitFor(()=>expect(controls().querySelector('[aria-label="最大化"]')).not.toBeNull());
 expect(nativeWindow.toggleMaximize).toHaveBeenCalledTimes(2);
 controls().querySelector<HTMLButtonElement>('[aria-label="关闭"]')!.click();
 expect(nativeWindow.close).toHaveBeenCalledOnce();
 document.querySelector<HTMLButtonElement>('[aria-label="展开侧边栏"]')!.click();await tick();
 expect(controls().querySelectorAll('button')).toHaveLength(3);
});

it('macOS 不渲染自定义窗口按钮，继续使用原生窗口控件',async()=>{
 vi.spyOn(navigator,'userAgent','get').mockReturnValue('Mozilla/5.0 (Macintosh; Intel Mac OS X)');
 await start();
 expect(document.querySelector('.windows-client')).toBeNull();
 expect(document.querySelector('.window-controls')).toBeNull();
 expect(document.querySelector('.desktop-window>.desktop-titlebar')).toBeNull();
 expect(document.querySelector('.sidebar-titlebar [aria-label="收起侧边栏"]')).not.toBeNull();
});

it('首屏只取 30 条，整组选中包含下一页，打开后返回保留已加载记录',async()=>{
 await start();
 const click=(selector:string)=>document.querySelector<HTMLButtonElement>(selector)!.click();
 expect(invoke).toHaveBeenCalledWith('list_conversations',{offset:0,limit:30,help:false,query:''});
 expect(invoke.mock.calls.some(([name])=>name==='get_conversation')).toBe(false);
 click('[aria-label="多选"]');
 await vi.waitFor(()=>expect(document.querySelector('.history-group button')).not.toBeNull());
 click('.history-group button');await tick();
 expect(document.querySelector('.recent-heading')!.textContent).toContain('已选 50 项');
 click('.history-more-page');
 await vi.waitFor(()=>expect(document.querySelectorAll('.history-row')).toHaveLength(50));
 expect(document.querySelectorAll('.conversation-item[aria-pressed=true]')).toHaveLength(50);
 click('.history-actions:last-child button:last-child');await tick();
 click('[title="会话 44"]');
 await vi.waitFor(()=>expect(document.querySelector('.answer-text')?.textContent).toBe('回答 44'));
 expect(invoke).toHaveBeenCalledWith('get_conversation',{id:'chat-44'});
 click('[aria-label="返回会话列表"]');
 await vi.waitFor(()=>expect(document.querySelectorAll('.history-row')).toHaveLength(50));
});
