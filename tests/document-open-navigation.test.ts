// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import App from '../src/App.svelte';
const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async()=>()=>{})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{}})}));
let app:ReturnType<typeof mount>;
const files=['a.pdf','b.pdf','c.pdf','notes.md'].map((name,id)=>({id,path:'/notes/'+name,name}));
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
const click=(name:string)=>document.querySelector<HTMLButtonElement>(`.sidebar .tree-name[title="/notes/${name}"]`)!.click();
async function openLibrary(){app=mount(App,{target:document.body});await vi.waitFor(()=>expect(document.querySelector('.tree-toggle[aria-label="展开Notes"]')).not.toBeNull());document.querySelector<HTMLButtonElement>('.tree-toggle[aria-label="展开Notes"]')!.click();await vi.waitFor(()=>expect(document.querySelector('.sidebar .tree-name[title="/notes/a.pdf"]')).not.toBeNull());}
async function openFirst(){await openLibrary();click('a.pdf');await vi.waitFor(()=>expect(pending.has('/notes/a.pdf')).toBe(true));resolve('a.pdf');await vi.waitFor(()=>expect(document.querySelector('.readonly-document')).not.toBeNull());}
function resolve(name:string){pending.get('/notes/'+name)!.resolve({path:'/notes/'+name,name,body:'# '+name+' content',hash:name})}
it('keeps the current reader while another file loads, without painting the folder list',async()=>{await openFirst();click('b.pdf');await vi.waitFor(()=>expect(pending.has('/notes/b.pdf')).toBe(true));await tick();expect(document.querySelector('.folder-browser')).toBeNull();expect(document.querySelector('.readonly-document')?.textContent).toContain('a.pdf');resolve('b.pdf');await vi.waitFor(()=>expect(document.querySelector('.readonly-document .editor-head')?.textContent).toContain('b.pdf'));});
it('a slower previous file cannot replace the latest selection',async()=>{await openFirst();click('b.pdf');await vi.waitFor(()=>expect(pending.has('/notes/b.pdf')).toBe(true));click('c.pdf');await vi.waitFor(()=>expect(pending.has('/notes/c.pdf')).toBe(true));resolve('c.pdf');await vi.waitFor(()=>expect(document.querySelector('.readonly-document .editor-head')?.textContent).toContain('c.pdf'));resolve('b.pdf');await tick();await tick();expect(document.querySelector('.readonly-document .editor-head')?.textContent).toContain('c.pdf');});
it('a failed read keeps the original reader and reports the failure',async()=>{await openFirst();click('b.pdf');await vi.waitFor(()=>expect(pending.has('/notes/b.pdf')).toBe(true));pending.get('/notes/b.pdf')!.reject('read failed');await vi.waitFor(()=>expect(document.querySelector('#notice')?.textContent).toContain('read failed'));expect(document.querySelector('.readonly-document .editor-head')?.textContent).toContain('a.pdf');});
it('returning to the same folder cancels a pending file navigation',async()=>{await openFirst();document.querySelector<HTMLButtonElement>('.sidebar .tree-name[title="/notes"]')!.click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());click('b.pdf');await vi.waitFor(()=>expect(pending.has('/notes/b.pdf')).toBe(true));document.querySelector<HTMLButtonElement>('.sidebar .tree-name[title="/notes"]')!.click();await vi.waitFor(()=>expect(document.querySelector('.folder-browser')).not.toBeNull());resolve('b.pdf');await tick();await tick();expect(document.querySelector('.folder-browser')).not.toBeNull();expect(document.querySelector('.readonly-document')).toBeNull();});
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
 await openFirst();click('b.pdf');
 await vi.waitFor(()=>expect(document.querySelector('.document-loading [role=status]')?.textContent).toContain('正在读取'));
 const body='# Start\n\n'+'long paragraph. '.repeat(6500)+'\n\nEND-OF-DOCUMENT';
 pending.get('/notes/b.pdf')!.resolve({id:2,path:'/converted/b.pdf.md',source_path:'/notes/b.pdf',name:'b.pdf.md',body,hash:'book-1'});
 // Vite transforms these lazy chunks on demand in the test process.
 await import('../src/components/LargeDocumentReader.svelte');
 // Reading must not wait for the editor to parse the whole document.
 await vi.waitFor(()=>expect(document.querySelector('.readonly-document .large-document-reader')).not.toBeNull());
 expect(document.querySelector('#rich-editor')).toBeNull();
 expect(document.querySelector('[contenteditable=true]')).toBeNull();
 const original=document.querySelector<HTMLButtonElement>('.markdown-preview button[aria-label="打开原文件"]');
 original!.click();expect(invoke).toHaveBeenCalledWith('open_source_file',{path:'/notes/b.pdf'});
 expect(document.querySelector('.edit-document')?.textContent).toBe('编辑转换稿');
 document.querySelector<HTMLButtonElement>('.edit-document')!.click();
 await import('../src/components/RichEditor.svelte');
 await vi.waitFor(()=>expect(document.querySelector('[contenteditable=true]')?.textContent).toContain('END-OF-DOCUMENT'));
 // Editing reuses the body already read for the reader.
 expect(invoke.mock.calls.filter(([name,args])=>name==='read_document'&&args.path==='/notes/b.pdf')).toHaveLength(1);
});
it('delays the loading prompt and can cancel a slow read without losing the current document',async()=>{
 await openFirst();click('b.pdf');
 await tick();await tick();
 expect(pending.has('/notes/b.pdf')).toBe(true);
 expect(document.querySelector('.document-loading')).toBeNull();
 await vi.waitFor(()=>expect(document.querySelector('.document-loading button')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.document-loading button')!.click();
 resolve('b.pdf');await tick();await tick();
 expect(document.querySelector('.document-loading')).toBeNull();
 expect(document.querySelector('.readonly-document .editor-head')?.textContent).toContain('a.pdf');
});
it.each(['edit and save','ask'])('uses the relocated conversion for %s while reading the same book',async action=>{
 const original='/notes/b.pdf',oldFolder='/notes/.sag-converted',newFolder='/app-data/converted';
 const newPath=newFolder+'/b.pdf.md',hash='revision-'+action;
 const body=('A paragraph about reading. '.repeat(180)+'\n\n').repeat(25)+'# Chart\n\n![Chart](images/chart.png)\n\nBook end.';
 let mode='library',finishOldImage!:(value:string)=>void;
 const base=invoke.getMockImplementation()!;
 invoke.mockImplementation(async(command,args)=>{
  const path=(mode==='library'?oldFolder:newFolder)+'/b.pdf.md';
  const file={id:1,path,source_path:original,name:'b.pdf.md'};
  if(command==='get_settings')return {theme:'light',start_page:'ask',editor_open_mode:'view',editor_size:15,excluded:[],watch:true,show_hidden:false,conversion_storage:{mode},retrieval:{chunk_chars:512},answer:{url:'https://example.com',model:'test',models:['test']},jev:{url:'https://example.com',model:'jev',models:[]}};
  if(command==='save_settings'){mode=args.settings.conversion_storage.mode;return;}
  if(command==='list_files')return [files[0],file,files[2]];
  if(command==='read_document'&&args.path===original)return {...file,body,hash};
  if(command==='load_image')return args.path===oldFolder+'/images/chart.png'?new Promise<string>(resolve=>finishOldImage=resolve):'data:image/png;base64,YmJi';
  if(command==='save_document')return {...file,body:args.body,hash:'saved'};
  if(command==='run_query')return new Promise(()=>{});
  return base(command,args);
 });
 await openLibrary();click('b.pdf');await import('../src/components/LargeDocumentReader.svelte');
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

 // Switching directly from a large Markdown document to a plain text file in the sidebar
 // must clear largeDoc and render the plain text document rather than the stale reader.
 document.querySelector<HTMLButtonElement>('.sidebar .tree .tree-name')!.click();await tick();
 const plainButton=[...document.querySelectorAll<HTMLButtonElement>('.sidebar .tree .tree-name')].find(node=>node.textContent?.trim()==='plain.txt')!;
 plainButton.click();
 await vi.waitFor(()=>expect(document.querySelector('.readonly-document .large-document-reader')).toBeNull());
 expect(document.querySelector('.edit-document')).toBeNull();
 expect(document.querySelector('.readonly-document')?.textContent).toContain('PLAIN-TEXT-BODY');
});
