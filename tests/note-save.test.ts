// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import App from '../src/App.svelte';
import type {Conversation,NoteDetail} from '../src/lib/types';

const {invoke,listeners}=vi.hoisted(()=>({invoke:vi.fn(),listeners:new Map<string,(event:{payload:unknown})=>void>()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async(name,callback)=>{listeners.set(name,callback);return()=>listeners.delete(name)})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{}})}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:vi.fn()}));

const evidence={id:1,document_id:1,path:'/kb/src/guard.rs',title:'guard.rs',heading:'',content:'fn check()',start_line:2,end_line:4,source_ranges:[[10,20]] as [number,number][],source_spans:[{start_byte:10,end_byte:20,start_line:2,start_column:1,end_line:4,end_column:1}],bm25:0,score:1,order:0,hash:'h1'};
const conversation:Conversation={id:'chat',title:'权限问题',updated:0,deleted:false,messages:[
 {question:'登录后权限在哪里校验？',answer:'在 guard 里 [1]。',scope:['/kb/src'],references:[],model:'test',evidence:[evidence],status:'complete',error:null,retrieval_question:'登录后权限在哪里校验？'},
 {question:'未完成的问题',answer:'',scope:[],references:[],model:'test',evidence:[],status:'failed',error:'x',retrieval_question:'未完成的问题'},
]};
const note:NoteDetail={summary:{path:'/kb/notes/登录后权限在哪里校验.md',title:'登录后权限在哪里校验',question:'登录后权限在哪里校验？',asked_at:1_761_370_800_000,model:'test',scope:['/kb/src'],state:'intact',source_count:1,attention:0,checked_at:1_761_370_800_000},
 sources:[{source:{id:1,path:'/kb/src/guard.rs',hash:'h1',start_byte:10,end_byte:20,start_line:2,end_line:4,text:'fn check()'},state:'intact',current:{start_byte:10,end_byte:20,start_line:2,start_column:1,end_line:4,end_column:1},current_text:'fn check()',similarity:1}]};
let app:ReturnType<typeof mount>,saved:Conversation,saveArgs:Record<string,unknown>|null,noteBody:string;
beforeEach(async()=>{
 vi.clearAllMocks();saved=structuredClone(conversation);saveArgs=null;localStorage.clear();localStorage.setItem('sag.onboarding.seen','1');
 noteBody='---\nsag_note: 1\nquestion: "登录后权限在哪里校验？"\nsources: []\n---\n\n在 guard 里 [1]。\n';
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return{theme:'light',start_page:'ask',editor_size:15,answer:{model:'test',models:['test']},notes:{folder:null,ask_location:false}};
  if(command==='list_conversations')return[saved];
  if(command==='list_roots')return[{path:'/kb',name:'kb',status:'ready',count:2,error:null}];
  if(command==='list_files')return[{id:1,path:'/kb/src/guard.rs',name:'guard.rs'}];
  if(command==='get_index_status')return{paused:false,tasks:[]};
  if(command==='list_entries')return args.path==='/kb'?[{path:'/kb/notes',name:'notes',directory:true,symlink:false},{path:'/kb/src',name:'src',directory:true,symlink:false}]:[];
  if(command==='excerpt_target')return null;
  if(command==='list_notes')return[note.summary];
  if(command==='save_note'){saveArgs=args as Record<string,unknown>;saved={...saved,messages:saved.messages.map((m,i)=>i===0?{...m,note_path:note.summary.path}:m)};return note;}
  if(command==='read_document')return{path:args.path,name:'登录后权限在哪里校验.md',body:noteBody,hash:'n1'};
  if(command==='get_note')return note;
  if(command==='verify_notes')return[note.summary];
  return[];
 });
 app=mount(App,{target:document.body});await vi.waitFor(()=>expect(listeners.has('query-progress')).toBe(true));
 document.querySelector<HTMLButtonElement>('[title="权限问题"]')!.click();await tick();
});
afterEach(async()=>{await unmount(app);document.body.innerHTML='';vi.clearAllMocks()});
const buttons=(label:string)=>[...document.querySelectorAll<HTMLButtonElement>(`[aria-label="${label}"]`)];

it('完成的回答可以保存为笔记，失败的回答不能',async()=>{
 await vi.waitFor(()=>expect(buttons('保存为笔记').length).toBe(2));
 const [complete,failed]=buttons('保存为笔记');
 expect(complete.disabled).toBe(false);
 expect(failed.disabled).toBe(true);
 complete.click();await tick();
 const dialog=document.querySelector('.save-note-dialog')!;
 expect(dialog).not.toBeNull();
 expect(dialog.querySelector<HTMLInputElement>('[aria-label="文件名"]')!.value).toBe('登录后权限在哪里校验.md');
 expect(dialog.textContent).toContain('1 条引用，来自 1 个文件');
 expect(dialog.textContent).toContain('默认笔记文件夹');
 dialog.querySelector<HTMLButtonElement>('.primary')!.click();
 await vi.waitFor(()=>expect(saveArgs).not.toBeNull());
 expect(saveArgs).toMatchObject({conversationId:'chat',messageIndex:0,target:null,fileName:'登录后权限在哪里校验.md',remember:false});
 await vi.waitFor(()=>expect(document.querySelector('.save-note-dialog')).toBeNull());
 await vi.waitFor(()=>expect(buttons('打开笔记').length).toBe(1));
 expect(document.querySelector('#notice')?.textContent).toContain('已保存笔记《登录后权限在哪里校验》');
});

it('选择文件夹后保存到该目录并可记住位置',async()=>{
 await vi.waitFor(()=>expect(buttons('保存为笔记').length).toBe(2));
 buttons('保存为笔记')[0].click();await tick();
 const dialog=document.querySelector('.save-note-dialog')!;
 dialog.querySelector<HTMLButtonElement>('.save-folder-tree [aria-label="展开kb"]')!.click();
 await vi.waitFor(()=>expect(dialog.querySelector('.save-folder-tree [title="notes"]')).not.toBeNull());
 dialog.querySelector<HTMLButtonElement>('.save-folder-tree [title="notes"]')!.click();await tick();
 expect(dialog.textContent).toContain('/kb/notes');
 dialog.querySelector<HTMLButtonElement>('[aria-label="记住此位置，下次直接保存"]')!.click();await tick();
 dialog.querySelector<HTMLButtonElement>('.primary')!.click();
 await vi.waitFor(()=>expect(saveArgs).not.toBeNull());
 expect(saveArgs).toMatchObject({target:'/kb/notes',fileName:'登录后权限在哪里校验.md',remember:true});
});

it('默认目录下修改的文件名会传给服务',async()=>{
 await vi.waitFor(()=>expect(buttons('保存为笔记').length).toBe(2));
 buttons('保存为笔记')[0].click();await tick();
 const input=document.querySelector<HTMLInputElement>('.save-note-dialog [aria-label="文件名"]')!;
 input.value='权限校验要点';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 document.querySelector<HTMLButtonElement>('.save-note-dialog .primary')!.click();
 await vi.waitFor(()=>expect(saveArgs).not.toBeNull());
 expect(saveArgs).toMatchObject({target:null,fileName:'权限校验要点.md'});
});

it('保存期间关闭面板仍然完成并提示；切换会话后不污染当前会话',async()=>{
 let resolveSave:(note:NoteDetail)=>void=()=>{};
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>command==='save_note'?new Promise<NoteDetail>(resolve=>{saveArgs=args as Record<string,unknown>;resolveSave=resolve}):base(command,args));
 await vi.waitFor(()=>expect(buttons('保存为笔记').length).toBe(2));
 buttons('保存为笔记')[0].click();await tick();
 document.querySelector<HTMLButtonElement>('.save-note-dialog .primary')!.click();
 await vi.waitFor(()=>expect(saveArgs).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.save-note-dialog [aria-label="关闭"]')!.click();await tick();
 expect(document.querySelector('.save-note-dialog')).toBeNull();
 document.querySelector<HTMLButtonElement>('[aria-label="返回会话列表"]')!.click();await tick();
 // Switch to another conversation while the save is still in flight.
 const other:Conversation={id:'other',title:'另一个会话',updated:1,deleted:false,messages:[{question:'别的问题',answer:'别的回答',scope:[],references:[],model:'test',evidence:[],status:'complete',error:null,retrieval_question:'别的问题'}]};
 invoke.mockImplementation(async(command,args)=>command==='list_conversations'?[saved,other]:command==='save_note'?new Promise<NoteDetail>(resolve=>{resolveSave=resolve}):base(command,args));
 listeners.get('history-changed')?.({payload:null});
 await vi.waitFor(()=>expect(document.querySelector('[title="另一个会话"]')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('[title="另一个会话"]')!.click();await tick();
 saved={...saved,messages:saved.messages.map((m,i)=>i===0?{...m,note_path:note.summary.path}:m)};
 resolveSave(note);await tick();
 await vi.waitFor(()=>expect(document.querySelector('#notice')?.textContent).toContain('已保存笔记'));
 expect(buttons('打开笔记').length).toBe(0);
});

it('记住位置且关闭询问时直接保存，按住 Option 仍打开面板',async()=>{
 await unmount(app);document.body.innerHTML='';
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>command==='get_settings'?{theme:'light',start_page:'ask',editor_size:15,answer:{model:'test',models:['test']},notes:{folder:'/kb/notes',ask_location:false}}:base(command,args));
 app=mount(App,{target:document.body});await vi.waitFor(()=>expect(listeners.has('query-progress')).toBe(true));
 document.querySelector<HTMLButtonElement>('[title="权限问题"]')!.click();await tick();
 await vi.waitFor(()=>expect(buttons('保存为笔记').length).toBe(2));
 buttons('保存为笔记')[0].click();
 await vi.waitFor(()=>expect(saveArgs).not.toBeNull());
 expect(document.querySelector('.save-note-dialog')).toBeNull();
 expect(saveArgs).toMatchObject({target:'/kb/notes',fileName:null,remember:false});
 await vi.waitFor(()=>expect(buttons('打开笔记').length).toBe(1));
 saveArgs=null;saved=structuredClone(conversation);listeners.get('history-changed')?.({payload:null});
 await vi.waitFor(()=>expect(buttons('保存为笔记').length).toBe(2));
 buttons('保存为笔记')[0].dispatchEvent(new MouseEvent('click',{bubbles:true,altKey:true}));await tick();
 expect(document.querySelector('.save-note-dialog')).not.toBeNull();
 expect(saveArgs).toBeNull();
});

async function openNote(){
 saved={...saved,messages:saved.messages.map((m,i)=>i===0?{...m,note_path:note.summary.path}:m)};
 listeners.get('history-changed')?.({payload:null});
 await vi.waitFor(()=>expect(buttons('打开笔记').length).toBe(1));
 buttons('打开笔记')[0].click();
 await vi.waitFor(()=>expect(document.querySelector('#rich-editor button.citation')).not.toBeNull(),{timeout:4000});
}

it('旧摘录在引文末尾显示可点击的编号，直接显示想法和精确到分钟的时间',async()=>{
 const entry={...note.sources[0].source,quote:'fn check()',thought:'入口检查',created:'2026-12-22T03:06:10.321',english:false};
 noteBody='---\nsag_note: 1\nsag_manual: '+JSON.stringify({standalone:true,excerpt_of:entry.path,sources:[entry]})+
  '\n---\n\n> fn check()\n\n**我的想法**\n\n入口检查\n\n查看原文 [1] · 2026-12-22\n';
 await openNote();
 const editor=document.querySelector('#rich-editor')!;
 expect(editor.querySelector('.excerpt-time')?.textContent).toBe('2026-12-22 03:06');
 expect(editor.textContent).toContain('入口检查');
 expect(editor.textContent).not.toMatch(/我的想法|查看原文/);
 expect(invoke.mock.calls.some(([command])=>command==='save_document')).toBe(false);
 editor.querySelector<HTMLButtonElement>('blockquote button.citation')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.source-dialog .citation-title')?.textContent).toBe('guard.rs'));
});

it('正常笔记直接从正文打开引用，切换编辑后保留 Markdown 编号',async()=>{
 await openNote();
 expect(document.querySelector('.note-status')).toBeNull();
 const citation=document.querySelector<HTMLButtonElement>('#rich-editor button.citation')!;
 expect(citation.textContent).toBe('1');
 expect(citation.title).toContain('guard.rs');
 expect(citation.title).toContain('fn check()');
 citation.click();
 await vi.waitFor(()=>expect(document.querySelector('.source-dialog .citation-title')?.textContent).toBe('guard.rs'));
 buttons('关闭引用')[0].click();await tick();
 document.querySelector<HTMLButtonElement>('.edit-document')!.click();await tick();
 const editing=document.querySelector<HTMLButtonElement>('#rich-editor .citation')!;
 expect(editing.textContent).toBe('[1]');
 const down=new MouseEvent('mousedown',{bubbles:true,cancelable:true});
 editing.dispatchEvent(down);
 expect(down.defaultPrevented).toBe(true);
 editing.click();
 await vi.waitFor(()=>expect(document.querySelector('.source-dialog .citation-title')?.textContent).toBe('guard.rs'));
 buttons('关闭引用')[0].click();await tick();
 expect(document.querySelector('#rich-editor')!.textContent).toContain('在 guard 里 [1]。');
 expect(document.querySelector('.document-status')?.textContent).toBe('已保存');
});

it('异常笔记显示状态条，并能重新检查和打开原文',async()=>{
 const base=invoke.getMockImplementation()!;
 const changed={...note,summary:{...note.summary,state:'changed',attention:1},sources:[{...note.sources[0],state:'changed'}]};
 invoke.mockImplementation(async(command,args)=>command==='get_note'?changed:base(command,args));
 await openNote();
 expect(document.querySelector('#rich-editor .citation')?.getAttribute('data-state')).toBe('changed');
 const status=document.querySelector('.note-status')!;
 expect(status.textContent).toContain('登录后权限在哪里校验？');
 expect(status.textContent).toContain('1 条引用需要关注');
 [...status.querySelectorAll<HTMLButtonElement>('button')].find(b=>b.textContent?.includes('重新检查'))!.click();
 await vi.waitFor(()=>expect(invoke.mock.calls.some(([command,args])=>command==='verify_notes'&&(args as {paths:string[]}).paths[0]===note.summary.path)).toBe(true));
 [...status.querySelectorAll<HTMLButtonElement>('button')].find(b=>b.textContent?.includes('查看引用'))!.click();await tick();
 expect(status.querySelector('.note-source')?.textContent).toContain('guard.rs');
 [...status.querySelectorAll<HTMLButtonElement>('button')].find(b=>b.textContent?.includes('打开原文'))!.click();await tick();
 await vi.waitFor(()=>expect(document.querySelector('.source-dialog')).not.toBeNull());
 expect(document.querySelector('.source-dialog .citation-title')?.textContent).toBe('guard.rs');
});

it.each(['missing','unverified'])('来源 %s 时点击编号查看保存的原文',async state=>{
 const base=invoke.getMockImplementation()!;
 const unavailable={...note,summary:{...note.summary,state,attention:1},sources:[{source:note.sources[0].source,state}]};
 invoke.mockImplementation(async(command,args)=>command==='get_note'?unavailable:base(command,args));
 await openNote();
 document.querySelector<HTMLButtonElement>('#rich-editor .citation')!.click();await tick();
 expect(document.querySelector('.note-compare-diff')?.textContent).toBe('fn check()');
 expect(document.querySelector('.source-dialog')).toBeNull();
});

it('重新核对后段落仅移动时收起汇总并更新正文引用',async()=>{
 const base=invoke.getMockImplementation()!;
 let state='changed';
 invoke.mockImplementation(async(command,args)=>{
  if(command==='verify_notes')state='moved';
  if(command==='get_note')return {...note,summary:{...note.summary,state,attention:state==='changed'?1:0},sources:[{...note.sources[0],state}]};
  return base(command,args);
 });
 await openNote();
 document.querySelector<HTMLButtonElement>('.note-status-actions button:last-child')!.click();
 await vi.waitFor(()=>expect(document.querySelector('#rich-editor .citation')?.getAttribute('data-state')).toBe('moved'));
 expect(document.querySelector('.note-status')).toBeNull();
});

it('编辑普通文档时新插入的引用立即可点，预览不会触发保存或切走草稿',async()=>{
 noteBody='# 临时笔记\n\n一行文字';
 saved.messages[0].note_path=note.summary.path;
 listeners.get('history-changed')?.({payload:null});
 await vi.waitFor(()=>expect(buttons('打开笔记')).toHaveLength(1));
 buttons('打开笔记')[0].click();
 await vi.waitFor(()=>expect(document.querySelector('.tiptap')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.edit-document')!.click();await tick();
 buttons('插入引用')[0].click();await tick();
 document.querySelector<HTMLButtonElement>('.reference-picker [role=option]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('#rich-editor .citation')?.textContent).toBe('[1]'));
 const before=document.querySelector('#rich-editor')!.textContent;
 document.querySelector<HTMLButtonElement>('#rich-editor .citation')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.source-dialog .citation-title')?.textContent).toBe('guard.rs'));
 expect(invoke.mock.calls.some(([cmd,args])=>cmd==='read_document'&&args.path==='/kb/src/guard.rs')).toBe(true);
 buttons('关闭引用')[0].click();await tick();
 expect(document.querySelector('#rich-editor')!.textContent).toBe(before);
 expect(document.querySelector('.document-status')?.textContent).toBe('未保存');
 expect(invoke.mock.calls.some(([command])=>command==='save_document')).toBe(false);
});

it('普通 Markdown 不显示笔记状态或引用按钮',async()=>{
 noteBody='# 普通文档\n\n正文 [1]';
 saved={...saved,messages:saved.messages.map((m,i)=>i===0?{...m,note_path:'/kb/notes/plain.md'}:m)};
 listeners.get('history-changed')?.({payload:null});
 await vi.waitFor(()=>expect(buttons('打开笔记').length).toBe(1));
 buttons('打开笔记')[0].click();
 await vi.waitFor(()=>expect(document.querySelector('.tiptap')).not.toBeNull());
 await tick();
 expect(document.querySelector('.note-status')).toBeNull();
 expect(document.querySelector('#rich-editor .citation')).toBeNull();
 expect(invoke.mock.calls.some(([command])=>command==='get_note')).toBe(false);
});
