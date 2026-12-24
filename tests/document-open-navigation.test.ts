// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import App from '../src/App.svelte';
const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async()=>()=>{})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{}})}));
let app:ReturnType<typeof mount>;
const files=['a.docx','b.docx','c.docx','notes.md'].map((name,id)=>({id,path:'/notes/'+name,name}));
let editorOpenMode:'edit'|'view'|undefined;
let pending=new Map<string,{resolve:(value:any)=>void;reject:(reason:any)=>void}>();
beforeEach(()=>{localStorage.clear();localStorage.setItem('sag.onboarding.seen','1');pending=new Map();editorOpenMode=undefined;invoke.mockImplementation(async(command,args)=>{
 if(command==='get_settings')return {theme:'light',start_page:'ask',editor_open_mode:editorOpenMode,editor_size:15,answer:{model:'test',models:['test']}};
 if(command==='list_roots')return [{path:'/notes',name:'Notes',status:'ready',count:files.length,error:null}];
 if(command==='list_files')return files;
 if(command==='get_index_status')return {paused:false,tasks:[]};
 if(command==='list_entries')return files.map(file=>({...file,directory:false,symlink:false}));
 if(command==='read_document')return new Promise((resolve,reject)=>pending.set(args.path,{resolve,reject}));
 if(command==='save_document')return {path:args.path,name:'notes.md',body:args.body,hash:'saved'};
 return [];
});});
afterEach(async()=>{await unmount(app);document.body.innerHTML='';vi.clearAllMocks();localStorage.clear()});
const click=(name:string)=>document.querySelector<HTMLButtonElement>(`.simple-file-row[title="/notes/${name}"]`)!.click();
async function openLibrary(){
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('.sidebar .tree-name[title="/notes"]')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.sidebar .tree-name[title="/notes"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.simple-file-row[title="/notes/a.docx"]')).not.toBeNull());
}
async function openFirst(){await openLibrary();click('a.docx');await vi.waitFor(()=>expect(pending.has('/notes/a.docx')).toBe(true));resolve('a.docx');await vi.waitFor(()=>expect(document.querySelector('.readonly-document')).not.toBeNull());}
function resolve(name:string){pending.get('/notes/'+name)!.resolve({path:'/notes/'+name,name,body:'# '+name+' content',hash:name})}
it('keeps the current preview above the folder list while another file loads',async()=>{await openFirst();click('b.docx');await vi.waitFor(()=>expect(pending.has('/notes/b.docx')).toBe(true));await tick();expect(document.querySelector('[role=dialog] .readonly-document')).not.toBeNull();expect(document.querySelector('.readonly-document')?.textContent).toContain('a.docx');resolve('b.docx');await vi.waitFor(()=>expect(document.querySelector('.readonly-document .editor-head')?.textContent).toContain('b.docx'));});
it('a slower previous file cannot replace the latest selection',async()=>{await openFirst();click('b.docx');await vi.waitFor(()=>expect(pending.has('/notes/b.docx')).toBe(true));click('c.docx');await vi.waitFor(()=>expect(pending.has('/notes/c.docx')).toBe(true));resolve('c.docx');await vi.waitFor(()=>expect(document.querySelector('.readonly-document .editor-head')?.textContent).toContain('c.docx'));resolve('b.docx');await tick();await tick();expect(document.querySelector('.readonly-document .editor-head')?.textContent).toContain('c.docx');});
it('a failed read keeps the original reader and reports the failure',async()=>{await openFirst();click('b.docx');await vi.waitFor(()=>expect(pending.has('/notes/b.docx')).toBe(true));pending.get('/notes/b.docx')!.reject('read failed');await vi.waitFor(()=>expect(document.querySelector('#notice')?.textContent).toContain('read failed'));expect(document.querySelector('.readonly-document .editor-head')?.textContent).toContain('a.docx');});
it('returning to the same folder cancels a pending file navigation',async()=>{await openFirst();document.querySelector<HTMLButtonElement>('.sidebar .tree-name[title="/notes"]')!.click();await vi.waitFor(()=>expect(document.querySelector('.readonly-document')).toBeNull());click('b.docx');await vi.waitFor(()=>expect(pending.has('/notes/b.docx')).toBe(true));document.querySelector<HTMLButtonElement>('.sidebar .tree-name[title="/notes"]')!.click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());resolve('b.docx');await tick();await tick();expect(document.querySelector('.folder-browser')).not.toBeNull();expect(document.querySelector('.readonly-document')).toBeNull();});
it.each([false,true])('previews task results over the task list even in Edit mode (large: %s)',async large=>{
 editorOpenMode='edit';
 const base=invoke.getMockImplementation()!;
 const path='/notes/notes.md';
 invoke.mockImplementation(async(command,args)=>{
  if(command==='scheduled_tasks')return {tasks:[],templates:[],results:[{task:'t',title:'周报',created:1,path,excerpt:'# 进度'}]};
  if(command==='read_document')return {path,name:'notes.md',body:'# 进度\n\n'+'正文内容。'.repeat(large?30000:1),hash:'h'};
  return base(command,args);
 });
 await openLibrary();
 document.querySelector<HTMLButtonElement>('.workspace-switch [aria-label="任务"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.result-row')).not.toBeNull());
 const row=document.querySelector<HTMLButtonElement>('.result-row')!;
 row.click();
 await vi.waitFor(()=>expect(document.querySelector('.markdown-preview .edit-document')).not.toBeNull());
 expect(document.querySelector('.workspace-switch [aria-current="page"]')?.getAttribute('aria-label')).toBe('任务');
 expect(document.querySelector('.markdown-preview .edit-document + .reading-style-trigger + .open-original')).not.toBeNull();
 expect(document.querySelector('.markdown-preview [contenteditable=true]')).toBeNull();
 expect(document.querySelector('.result-row')).toBe(row);
 if(!large){
  document.querySelector<HTMLButtonElement>('.markdown-preview .edit-document')!.click();
  await vi.waitFor(()=>expect(document.querySelector('#rich-editor [contenteditable=true]')).not.toBeNull());
 }
 document.querySelector<HTMLButtonElement>('.editor-head [title="返回任务"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.editor-head')).toBeNull());
 await vi.waitFor(()=>expect(document.querySelector('.tasks-page:not([hidden]) .result-row')).not.toBeNull());
});
it('opens a saved task citation at its relocated paragraph in the original document',async()=>{
 const base=invoke.getMockImplementation()!,path='/notes/notes.md';
 const source={id:1,path:'/notes/source.md',hash:'old',text:'验收已完成',start_byte:0,end_byte:15,start_line:1,end_line:1};
 const current={start_byte:8,end_byte:23,start_line:3,end_line:3,start_column:1,end_column:6};
 invoke.mockImplementation(async(command,args)=>{
  if(command==='scheduled_tasks')return {tasks:[],templates:[],results:[{task:'t',title:'周报',created:1,path,excerpt:'进度'}]};
  if(command==='get_note')return {summary:{path,title:'周报',question:'',state:'moved',attention:0,source_count:1},sources:[{source,state:'moved',current,current_hash:'new',current_text:source.text}]};
  if(command==='read_document'&&args.path===path)return {path,name:'notes.md',body:'---\nsag_note: 1\nquestion: ""\nsources:\n  - id: 1\n---\n\n# 周报\n\n本周进展[1]。',hash:'h'};
  if(command==='read_document'&&args.path===source.path)return {path:source.path,name:'source.md',body:'新增\n\n验收已完成\n\n无关文字',hash:'new'};
  return base(command,args);
 });
 await openLibrary();
 document.querySelector<HTMLButtonElement>('.workspace-switch [aria-label="任务"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.result-row')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.result-row')!.click();
 const citation='.markdown-preview button[data-note-citation="1"]';
 await vi.waitFor(()=>expect(document.querySelector(citation)?.textContent).toBe('1'));
 document.querySelector<HTMLButtonElement>(citation)!.click();
 await vi.waitFor(()=>expect(document.querySelector('.citation-document [data-search-match]')?.textContent).toContain('验收已完成'),{timeout:4000});
 expect(document.querySelector('.citation-body .source-warning')).toBeNull();
});
it('honors explicit Edit and keeps the document editable after saving',async()=>{
 editorOpenMode='edit';
 await openLibrary();click('notes.md');
 await vi.waitFor(()=>expect(pending.has('/notes/notes.md')).toBe(true));resolve('notes.md');
 await import('../src/components/RichEditor.svelte');
 await vi.waitFor(()=>expect(document.querySelector('[contenteditable=true]')?.textContent).toContain('notes.md content'));
 document.querySelector<HTMLButtonElement>('.editor-save-actions .primary')!.click();
 await vi.waitFor(()=>expect(document.querySelector('#notice')?.textContent).toContain('文件已保存'));
 expect(document.querySelector('#rich-editor .tiptap[contenteditable=true]')).not.toBeNull();
 expect(document.querySelector('.edit-document')).toBeNull();
});
it('resizes Markdown previews without reloading or saving the file',async()=>{
 await openLibrary();click('notes.md');
 await vi.waitFor(()=>expect(pending.has('/notes/notes.md')).toBe(true));resolve('notes.md');
 await vi.waitFor(()=>expect(document.querySelector('.markdown-preview #rich-editor .tiptap')).not.toBeNull());
 const dialog=document.querySelector<HTMLElement>('.markdown-preview')!;
 const body=dialog.querySelector('.tiptap');
 expect(dialog.dataset.previewWidth).toBe('standard');
 dialog.querySelector<HTMLButtonElement>('.reading-style-trigger')!.click();
 const options=()=>document.querySelectorAll<HTMLButtonElement>('.reading-style-menu .widths button');
 await vi.waitFor(()=>expect(options()).toHaveLength(3));
 for(const [i,width] of ['narrow','standard','wide'].entries()){
  options()[i].click();
  await vi.waitFor(()=>expect(dialog.dataset.previewWidth).toBe(width));
  expect(options()[i].getAttribute('aria-pressed')).toBe('true');
  expect(localStorage.getItem('sag.markdownPreviewWidth')).toBe(width);
  expect(dialog.querySelector('.tiptap')).toBe(body);
 }
 expect(invoke.mock.calls.some(([name])=>name==='save_document')).toBe(false);
});
it.each(['','    '])('renders a converted multiline table and preserves HTML on save (prefix %j)',async indent=>{
 await openLibrary();click('b.docx');
 await vi.waitFor(()=>expect(pending.has('/notes/b.docx')).toBe(true));
 const table=indent+'<table><tr><td rowspan="2">產品編號\nProduct number</td><td>輪徑</td></tr>\n\n<tr><td><img src="wheel.png" alt="車輪">100 mm</td></tr></table>';
 const body='測量偏差\n\n'+table+'\n\n表格後文';
 const doc={id:2,path:'/converted/b.docx.md',source_path:'/notes/b.docx',name:'b.docx.md',body,hash:'converted'};
 pending.get('/notes/b.docx')!.resolve(doc);
 await vi.waitFor(()=>expect(document.querySelector('#rich-editor .tiptap')?.textContent).toContain('表格後文'),{timeout:5000});
 const preview=document.querySelector('#rich-editor .tiptap')!;
 expect(preview.querySelectorAll('table tr')).toHaveLength(2);
 expect(preview.querySelector('td[rowspan="2"]')?.textContent).toContain('Product number');
 expect(preview.querySelector('td img[data-source]')?.getAttribute('data-source')).toBe('wheel.png');
 expect(preview.querySelector('pre')).toBeNull();
 expect(invoke.mock.calls.some(([cmd])=>cmd==='save_document'||cmd==='put_draft')).toBe(false);
 document.querySelector<HTMLButtonElement>('.editor-head .edit-document')!.click();
 await vi.waitFor(()=>expect(document.querySelector('#rich-editor [contenteditable=true] pre code')?.textContent).toBe(table));
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation((cmd,args)=>cmd==='save_document'?{...doc,body:args.body,hash:'saved'}:base(cmd,args));
 const paste=new Event('paste',{bubbles:true,cancelable:true});
 Object.defineProperty(paste,'clipboardData',{value:{getData:(format:string)=>format==='text/plain'?'前言':''}});
 document.querySelector('#rich-editor .tiptap')!.dispatchEvent(paste);
 await tick();
 document.querySelector<HTMLButtonElement>('.editor-save-actions .primary')!.click();
 await vi.waitFor(()=>expect(document.querySelectorAll('.markdown-preview table tr')).toHaveLength(2));
 const saved=invoke.mock.calls.find(([cmd])=>cmd==='save_document')![1].body;
 expect(saved).toContain('前言');
 expect(saved).toContain(table);
 expect(saved).not.toContain('sag-raw');
});
it('keeps code, two converted tables and following Markdown separate',async()=>{
 await openLibrary();click('b.docx');
 await vi.waitFor(()=>expect(pending.has('/notes/b.docx')).toBe(true));
 const table='<table><tr><td colspan="2" onclick="bad()">A</td></tr><tr><td>B</td><td>C</td></tr></table>';
 const body=['```html',table,'```','','<!-- page -->',table,table,'## Next'].join('\r\n');
 pending.get('/notes/b.docx')!.resolve({id:2,name:'b.docx.md',path:'/converted/b.docx.md',source_path:'/notes/b.docx',body,hash:'two'});
 await vi.waitFor(()=>expect(document.querySelector('#rich-editor .tiptap')?.textContent).toContain('Next'));
 expect(document.querySelectorAll('#rich-editor td[colspan="2"]')).toHaveLength(2);
 expect(document.querySelector('#rich-editor [onclick]')).toBeNull();
 expect(document.querySelector('#rich-editor pre code')?.textContent).toBe(table);
 expect(document.querySelector('#rich-editor h2')?.textContent).toBe('Next');
});
it.each([true,false])('preserves fenced and indented code examples (converted: %s)',async converted=>{
 const name=converted?'b.docx':'notes.md';
 await openLibrary();click(name);
 await vi.waitFor(()=>expect(pending.has('/notes/'+name)).toBe(true));
 const example='<table><tr><td>Example</td></tr></table>';
 const body=['```html',example,'```','','~~~html',example,'~~~','','    '+example,'','    const value = 42;','','`'+example+'`'].join('\n');
 pending.get('/notes/'+name)!.resolve({id:2,name,path:converted?'/converted/b.docx.md':'/notes/notes.md',source_path:converted?'/notes/b.docx':undefined,body,hash:'code'});
 await vi.waitFor(()=>expect(document.querySelector('#rich-editor .tiptap')?.textContent).toContain('const value = 42;'));
 expect(document.querySelector('#rich-editor table')).toBeNull();
 const blocks=Array.from(document.querySelectorAll('#rich-editor pre code'),el=>el.textContent?.trim());
 expect(blocks).toEqual([example,example,example,'const value = 42;']);
 expect(document.querySelector('#rich-editor p code')?.textContent).toBe(example);
});
it('defaults old settings to View and edits and saves without remounting the document',async()=>{
 await openLibrary();click('notes.md');
 await vi.waitFor(()=>expect(pending.has('/notes/notes.md')).toBe(true));resolve('notes.md');
 await import('../src/components/RichEditor.svelte');
 await vi.waitFor(()=>expect(document.querySelector('#rich-editor .tiptap[contenteditable=false]')?.textContent).toContain('notes.md content'));
 expect(document.querySelector('[role=dialog].markdown-preview h2')?.textContent).toBe('notes.md');
 const content=document.querySelector('#rich-editor .tiptap');
 const outline=document.querySelector('.document-outline');
 expect(outline).not.toBeNull();
 expect(document.querySelector('.editor-toolbar,.editor-save-actions .primary,.editor-footer')).toBeNull();
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'s',metaKey:true}));
 expect(invoke.mock.calls.some(([name])=>name==='save_document')).toBe(false);
 const edit=document.querySelector<HTMLButtonElement>('.editor-head .edit-document')!;
 expect(edit.textContent?.trim()).toBe('编辑');edit.click();
 await vi.waitFor(()=>expect(content?.getAttribute('contenteditable')).toBe('true'));
 expect(document.querySelector('#rich-editor .tiptap')).toBe(content);
 expect(document.querySelector('.document-outline')).toBe(outline);
 expect(document.querySelector('.markdown-preview')).toBeNull();
 expect(document.querySelector('.editor-toolbar')).not.toBeNull();
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation((command,args)=>command==='save_document'?Promise.reject(new Error('保存失败')):base(command,args));
 document.querySelector<HTMLButtonElement>('.editor-save-actions .primary')!.click();
 await vi.waitFor(()=>expect(document.querySelector('#notice')?.textContent).toContain('保存失败'));
 expect(content?.getAttribute('contenteditable')).toBe('true');
 invoke.mockImplementation(base);
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'s',metaKey:true}));
 await vi.waitFor(()=>expect(content?.getAttribute('contenteditable')).toBe('false'));
 expect(document.querySelector('#rich-editor .tiptap')).toBe(content);
 expect(document.querySelector('.document-outline')).toBe(outline);
 expect(document.querySelector('.markdown-preview .edit-document')).not.toBeNull();
 expect(document.querySelector('.editor-toolbar')).toBeNull();
 expect(invoke.mock.calls.filter(([name])=>name==='read_document')).toHaveLength(1);
});
it('keeps editing if the document changes while a save from View mode is pending',async()=>{
 editorOpenMode='view';
 const base=invoke.getMockImplementation()!;
 let finishSave:(value:unknown)=>void;
 invoke.mockImplementation((command,args)=>command==='save_document'?new Promise(resolve=>finishSave=resolve):base(command,args));
 await openLibrary();click('notes.md');
 await vi.waitFor(()=>expect(pending.has('/notes/notes.md')).toBe(true));resolve('notes.md');
 await import('../src/components/RichEditor.svelte');
 await vi.waitFor(()=>expect(document.querySelector('#rich-editor .tiptap[contenteditable=false]')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.edit-document')!.click();
 await tick();
 document.querySelector<HTMLButtonElement>('.editor-save-actions .primary')!.click();
 await tick();
 expect(document.querySelector<HTMLButtonElement>('.editor-save-actions .primary')?.disabled).toBe(true);
 const paste=new Event('paste',{bubbles:true,cancelable:true});
 Object.defineProperty(paste,'clipboardData',{value:{getData:(format:string)=>format==='text/plain'?'保存期间新增':''}});
 document.querySelector('#rich-editor .tiptap')!.dispatchEvent(paste);
 finishSave!({path:'/notes/notes.md',name:'notes.md',body:'# notes.md content',hash:'first-save'});
 await vi.waitFor(()=>expect(document.querySelector<HTMLButtonElement>('.editor-save-actions .primary')?.disabled).toBe(false));
 expect(document.querySelector('#rich-editor .tiptap[contenteditable=true]')?.textContent).toContain('保存期间新增');
 expect(document.querySelector('.document-status')?.textContent).toBe('未保存');
 invoke.mockImplementation(base);
 document.querySelector<HTMLButtonElement>('.editor-save-actions .primary')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.edit-document')).not.toBeNull());
 expect(invoke).toHaveBeenCalledWith('save_document',expect.objectContaining({expectedHash:'first-save',body:expect.stringContaining('保存期间新增')}));
});
it('shows cancellable loading, opens large converted Markdown in the progressive reader and edits the original full body on request',async()=>{
 editorOpenMode='view';
 await openFirst();click('b.docx');
 await vi.waitFor(()=>expect(document.querySelector('.document-loading [role=status]')?.textContent).toContain('正在读取'));
 const body='# Start\n\n'+'long paragraph. '.repeat(6500)+'\n\nEND-OF-DOCUMENT';
 pending.get('/notes/b.docx')!.resolve({id:2,path:'/converted/b.docx.md',source_path:'/notes/b.docx',name:'b.docx.md',body,hash:'book-1'});
 // Vite transforms these lazy chunks on demand in the test process.
 await import('../src/components/LargeDocumentReader.svelte');
 // Reading must not wait for the editor to parse the whole document.
 await vi.waitFor(()=>expect(document.querySelector('.readonly-document .large-document-reader')).not.toBeNull());
 expect(document.querySelector('#rich-editor')).toBeNull();
 expect(document.querySelector('[contenteditable=true]')).toBeNull();
 const original=document.querySelector<HTMLButtonElement>('.markdown-preview button[aria-label="打开原文件"]');
 original!.click();expect(invoke).toHaveBeenCalledWith('open_source_file',{path:'/notes/b.docx'});
 expect(document.querySelector('.edit-document')?.textContent).toBe('编辑转换稿');
 document.querySelector<HTMLButtonElement>('.edit-document')!.click();
 await import('../src/components/RichEditor.svelte');
 await vi.waitFor(()=>expect(document.querySelector('[contenteditable=true]')?.textContent).toContain('END-OF-DOCUMENT'));
 // Editing reuses the body already read for the reader.
 expect(invoke.mock.calls.filter(([name,args])=>name==='read_document'&&args.path==='/notes/b.docx')).toHaveLength(1);
});
it('delays the loading prompt and can cancel a slow read without losing the current document',async()=>{
 await openFirst();click('b.docx');
 await tick();await tick();
 expect(pending.has('/notes/b.docx')).toBe(true);
 expect(document.querySelector('.document-loading')).toBeNull();
 await vi.waitFor(()=>expect(document.querySelector('.document-loading button')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.document-loading button')!.click();
 resolve('b.docx');await tick();await tick();
 expect(document.querySelector('.document-loading')).toBeNull();
 expect(document.querySelector('.readonly-document .editor-head')?.textContent).toContain('a.docx');
});
it.each(['edit and save','ask'])('uses the relocated conversion for %s while reading the same book',async action=>{
 const original='/notes/b.docx',oldFolder='/notes/.sag-converted',newFolder='/app-data/converted';
 const newPath=newFolder+'/b.docx.md',hash='revision-'+action;
 const body=('A paragraph about reading. '.repeat(180)+'\n\n').repeat(25)+'# Chart\n\n![Chart](images/chart.png)\n\nBook end.';
 let mode='library',finishOldImage!:(value:string)=>void;
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  const path=(mode==='library'?oldFolder:newFolder)+'/b.docx.md';
  const file={id:1,path,source_path:original,name:'b.docx.md'};
  if(command==='get_settings')return {theme:'light',start_page:'ask',editor_open_mode:'view',editor_size:15,excluded:[],watch:true,show_hidden:false,conversion_storage:{mode},retrieval:{chunk_chars:512},answer:{url:'https://example.com',model:'test',models:['test']},jev:{url:'https://example.com',model:'jev',models:[]}};
  if(command==='save_settings'){mode=args.settings.conversion_storage.mode;return;}
  if(command==='list_files')return [files[0],file,files[2]];
  if(command==='read_document'&&args.path===original)return {...file,body,hash};
  if(command==='load_image')return args.path===oldFolder+'/images/chart.png'?new Promise<string>(resolve=>finishOldImage=resolve):'data:image/png;base64,YmJi';
  if(command==='save_document')return {...file,body:args.body,hash:'saved'};
  if(command==='run_query')return new Promise(()=>{});
  return base(command,args);
 });
 await openLibrary();click('b.docx');await import('../src/components/LargeDocumentReader.svelte');
 await vi.waitFor(()=>expect(document.querySelector('.readonly-document .large-document-reader .markdown-reader')).not.toBeNull());
 const scroll=document.querySelector<HTMLElement>('.readonly-document .large-document-reader .markdown-reader')!;
 scroll.scrollTop=78000;scroll.dispatchEvent(new Event('scroll'));
 await vi.waitFor(()=>expect(finishOldImage).toBeTypeOf('function'));
 const oldImage=document.querySelector<HTMLImageElement>('.readonly-document .large-document-reader img')!;
 const before=scroll.scrollTop;
 expect(before).toBeGreaterThan(0);
 document.querySelector<HTMLButtonElement>('.sidebar-settings')!.click();await tick();
 [...document.querySelectorAll<HTMLButtonElement>('.settings-nav button')].find(b=>b.textContent==='文件设置')!.click();await tick();
 document.querySelector('.conversion-storage-select')!.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowDown',bubbles:true}));
 await vi.waitFor(()=>expect(document.querySelector('[role=option]')).not.toBeNull());
 [...document.querySelectorAll('[role=option]')].find(el=>el.textContent==='应用数据目录')!.dispatchEvent(new PointerEvent('pointerup',{bubbles:true,pointerType:'mouse'}));await tick();
 document.querySelector('form.settings-form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(document.querySelector('.settings-window')).toBeNull());
 expect(mode).toBe('app_data');
 if(action==='edit and save'){
  await vi.waitFor(()=>expect(document.querySelector('.readonly-document .large-document-reader img')?.getAttribute('src')).toBe('data:image/png;base64,YmJi'));
  expect(invoke).toHaveBeenCalledWith('load_image',{path:newFolder+'/images/chart.png'});
  expect(document.querySelector<HTMLElement>('.readonly-document .large-document-reader .markdown-reader')!.scrollTop).toBe(before);
  finishOldImage('data:image/png;base64,YWFh');await new Promise(resolve=>setTimeout(resolve,0));
  expect(oldImage.getAttribute('src')).not.toBe('data:image/png;base64,YWFh');
  expect(document.querySelector('.readonly-document .large-document-reader img')?.getAttribute('src')).toBe('data:image/png;base64,YmJi');
  document.querySelector<HTMLButtonElement>('.edit-document')!.click();await import('../src/components/RichEditor.svelte');
  await vi.waitFor(()=>expect(document.querySelector('[contenteditable=true]')?.textContent).toContain('Book end.'));
  expect(document.querySelector<HTMLElement>('.rich-document-sheet')!.scrollTop).toBe(before);
  document.querySelector<HTMLButtonElement>('.editor-save-actions .primary')!.click();
  await vi.waitFor(()=>expect(invoke.mock.calls.find(([cmd])=>cmd==='save_document')?.[1].path).toBe(newPath));
  expect(invoke.mock.calls.find(([cmd])=>cmd==='save_document')![1]).toEqual({path:newPath,body,expectedHash:hash});
 }else{
  document.querySelector<HTMLButtonElement>('.document-question-toggle')!.click();await tick();
  const input=document.querySelector<HTMLInputElement>('.document-question input')!;
  input.value='Explain the chart';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
  document.querySelector<HTMLButtonElement>('.document-question [type=submit]')!.click();
  await vi.waitFor(()=>expect(invoke.mock.calls.find(([cmd])=>cmd==='run_query')?.[1].query).toMatchObject({scope:[newPath],references:[newPath]}));
  finishOldImage('data:image/png;base64,YWFh');
 }
 expect(invoke.mock.calls.filter(([cmd])=>cmd==='read_document')).toHaveLength(1);
});

it('clears largeDoc when switching to a plain text file and shows 编辑 for native large Markdown',async()=>{
 editorOpenMode='view';
 const largeBody='# Big Native\n\n'+'native paragraph. '.repeat(6500)+'\n\nEND-NATIVE';
 const customFiles=[
  files[0],
  {id:10,path:'/notes/big.md',name:'big.md',size:largeBody.length,modified:1,source_path:null},
  {id:11,path:'/notes/plain.txt',name:'plain.txt',size:20,modified:1,source_path:null},
 ];
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command:string,args?:any)=>{
  if(command==='list_files')return customFiles;
  if(command==='list_entries'&&args?.path==='/notes')return customFiles.map(f=>({path:f.path,name:f.name,directory:false,symlink:false}));
  if(command==='read_document'&&args?.path==='/notes/big.md')return {id:10,path:'/notes/big.md',source_path:null,name:'big.md',body:largeBody,hash:'h-big'};
  if(command==='read_document'&&args?.path==='/notes/plain.txt')return {id:11,path:'/notes/plain.txt',source_path:null,name:'plain.txt',body:'PLAIN-TEXT-BODY',hash:'h-txt'};
  return base(command,args);
 });
 await openLibrary();
 click('big.md');
 await import('../src/components/LargeDocumentReader.svelte');
 await vi.waitFor(()=>expect(document.querySelector('.readonly-document .large-document-reader')).not.toBeNull());
 expect(document.querySelector('.edit-document')?.textContent).toBe('编辑');

 document.querySelector<HTMLButtonElement>('.sidebar .tree-name[title="/notes"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.readonly-document')).toBeNull());
 click('plain.txt');
 await vi.waitFor(()=>expect(document.querySelector('.readonly-document .large-document-reader')).toBeNull());
 expect(document.querySelector('.edit-document')).toBeNull();
 await vi.waitFor(()=>expect(document.querySelector('.readonly-document')?.textContent).toContain('PLAIN-TEXT-BODY'));
});
