// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import App from '../src/App.svelte';
import {setLanguage} from '../src/lib/i18n';

const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async()=>()=>{})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{}})}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:vi.fn()}));
let app:ReturnType<typeof mount>;
const previous={id:'previous',title:'已有会话',updated:0,deleted:false,messages:[{
 question:'原来的问题',answer:'原来的回答',model:'test',evidence:[],scope:[],references:[],status:'complete',error:null,retrieval_question:'原来的问题',
}]};
const paths=['/notes/项目说明.md','/notes/其他文档.md','/notes/文本.txt'];
beforeEach(()=>{
 localStorage.clear();localStorage.setItem('sag.onboarding.seen','1');
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return{theme:'light',start_page:'ask',editor_size:15,answer:{model:'test',models:['test']}};
  if(command==='list_roots')return[{path:'/notes',name:'Notes',status:'ready',count:paths.length,error:null}];
  if(command==='get_index_status')return{paused:false,tasks:[]};
  if(command==='list_files')return paths.map((path,id)=>({id,path,name:path.split('/').at(-1)}));
  if(command==='list_entries')return paths.map(path=>({path,name:path.split('/').at(-1),directory:false,symlink:false}));
  if(command==='list_conversations')return[previous];
  if(command==='read_document')return{path:args.path,name:args.path.split('/').at(-1),body:args.path.endsWith('.html')?'<h1>网页正文</h1>':'# 项目说明\n\n当前文档的正文。',hash:'original'};
  if(command==='save_document')return{path:args.path,name:args.path.split('/').at(-1),body:args.body,hash:'saved'};
  if(command==='run_query')return new Promise(()=>{});
  return[];
 });
});
afterEach(async()=>{await unmount(app);document.body.innerHTML='';localStorage.clear();vi.clearAllMocks();});
async function start(){
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('.sidebar .tree-name[title="/notes"]')).not.toBeNull());
}
async function openDocument(name='项目说明.md'){
 document.querySelector<HTMLButtonElement>('.sidebar .tree-name[title="/notes"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.document-question-toggle')).toBeNull());
 const row=`.simple-file-row[title="/notes/${name}"]`;
 await vi.waitFor(()=>expect(document.querySelector(row)).not.toBeNull());
 document.querySelector<HTMLButtonElement>(row)!.click();
 await vi.waitFor(()=>expect(document.querySelector('.document-question-toggle')).not.toBeNull());
}
async function expand(){document.querySelector<HTMLButtonElement>('.document-question-toggle')!.click();await tick();}
async function typeQuestion(value='这份文档的重点是什么？'){
 const input=document.querySelector<HTMLInputElement>('.document-question input')!;
 input.value=value;input.dispatchEvent(new Event('input',{bubbles:true}));await tick();return input;
}
function submit(){document.querySelector<HTMLButtonElement>('.document-question [type="submit"]')!.click();}
async function request(){await vi.waitFor(()=>expect(invoke.mock.calls.some(([command])=>command==='run_query')).toBe(true));return invoke.mock.calls.find(([command])=>command==='run_query')![1].query;}

it('展开文档问答并聚焦输入框，空问题不能发送，收起后保留输入',async()=>{
 await start();await openDocument();await expand();
 const input=document.querySelector<HTMLInputElement>('.document-question input')!;
 expect(input.placeholder).toBe('对当前文档想问些什么？');expect(document.activeElement).toBe(input);
 expect(document.querySelector('.document-question textarea')).toBeNull();
 expect(document.querySelector('.document-question-form')?.lastElementChild?.getAttribute('type')).toBe('submit');
 expect(document.querySelector('.document-question-form')?.textContent).not.toContain('项目说明.md');
 expect(document.querySelector<HTMLButtonElement>('.document-question [type="submit"]')!.disabled).toBe(true);
 await typeQuestion('  ');expect(document.querySelector<HTMLButtonElement>('.document-question [type="submit"]')!.disabled).toBe(true);
 await typeQuestion();input.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));await tick();
 expect(document.querySelector('.document-question-form')).toBeNull();
 await vi.waitFor(()=>expect(document.activeElement).toBe(document.querySelector('.document-question-toggle')));
 await expand();expect(document.querySelector<HTMLInputElement>('.document-question input')!.value).toBe('这份文档的重点是什么？');
 expect(invoke.mock.calls.some(([command])=>command==='run_query')).toBe(false);
});
it('从已有会话打开文档后提问，新建会话并立即引用当前文件发送',async()=>{
 await start();document.querySelector<HTMLButtonElement>('[title="已有会话"]')!.click();await tick();
 await openDocument();await expand();await typeQuestion('  这份文档的重点是什么？  ');submit();
 expect(await request()).toMatchObject({kind:'ask',question:'这份文档的重点是什么？',conversation_id:null,scope:[paths[0]],references:[paths[0]],replace_from:null});
 expect(document.querySelector('.document-question')).toBeNull();
 expect(document.querySelector('.ask-content')?.textContent).toContain('这份文档的重点是什么？');
 expect(document.querySelector('.reference-chip')?.textContent).toContain('项目说明.md');
 expect(document.querySelector('.ask-content')?.textContent).not.toContain('原来的回答');
 expect(invoke.mock.calls.some(([command])=>command==='replace_messages'||command==='edit_conversation')).toBe(false);
});
it('单文件对话只在上方显示文件，答完和追问时保留，移除后解除检索限制',async()=>{
 const fallback=invoke.getMockImplementation()!;
 let complete!:()=>void;
 invoke.mockImplementation(async(command,args)=>{
  if(command!=='run_query')return fallback(command,args);
  const message={...previous.messages[0],...args.query,answer:'这是当前文档的回答'};
  return new Promise(resolve=>{complete=()=>resolve({conversation:{...previous,id:'single',messages:[message]}})});
 });
 await start();await openDocument();await expand();await typeQuestion();submit();
 await request();
 const expectFile=()=>{
  const chips=document.querySelectorAll('.composer .reference-chip');
  expect(chips).toHaveLength(1);
  expect(chips[0].textContent).toContain('项目说明.md');
  const scope=document.querySelector('.composer .scope-button')!;
  expect(scope.getAttribute('aria-label')).toBe('选择查询范围');
  expect(scope.textContent?.trim()).toBe('');
  expect(scope.querySelectorAll('svg')).toHaveLength(1);
  expect(scope.querySelector('.lucide-folder')).not.toBeNull();
 };
 expectFile();
 complete();
 await vi.waitFor(()=>expect(document.querySelector('.answer-text')?.textContent).toContain('这是当前文档的回答'));
 expectFile();
 const send=async(text:string,count:number)=>{
  const input=document.querySelector<HTMLTextAreaElement>('.composer textarea')!;
  input.value=text;input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
  input.form!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
  const runs=()=>invoke.mock.calls.filter(([c])=>c==='run_query');
  await vi.waitFor(()=>expect(runs()).toHaveLength(count));
  return runs().at(-1)![1].query;
 };
 expect(await send('继续说明',2)).toMatchObject({scope:[paths[0]]});
 expectFile();
 complete();
 await vi.waitFor(()=>expect(document.querySelector('.new-chat-entry')?.hasAttribute('disabled')).toBe(false));
 document.querySelector<HTMLButtonElement>('.composer .reference-chip button')!.click();await tick();
 expect(document.querySelector('.composer .reference-chip')).toBeNull();
 expect(document.querySelector('.composer .scope-button')?.textContent).toContain('全部文件');
 expect(await send('其他资料呢',3)).toMatchObject({scope:[],references:[]});
});
it('单文件提问中可直接改选另一个文件夹，取消保留文件，应用后追问只使用新范围',async()=>{
 const base=invoke.getMockImplementation()!;
 let complete!:()=>void;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='list_roots')return [...await base(command,args),{path:'/work',name:'Work',status:'ready',count:1,error:null}];
  if(command==='run_query')return new Promise(resolve=>{complete=()=>resolve({conversation:{...previous,id:'single',messages:[{...previous.messages[0],...args.query,answer:'当前文档的内容'}]}})});
  return base(command,args);
 });
 await start();await openDocument();await expand();await typeQuestion();submit();await request();
 const trigger=()=>document.querySelector<HTMLButtonElement>('.composer .scope-button')!;
 const choose=async()=>{
  trigger().click();
  await vi.waitFor(()=>expect(document.querySelector('.scope-dialog')).not.toBeNull());
  document.querySelector<HTMLButtonElement>('.scope-dialog [role=checkbox][aria-label="Work"]')!.click();await tick();
 };
 await choose();
 document.querySelector<HTMLButtonElement>('.scope-dialog .dialog-footer button')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.scope-dialog')).toBeNull());
 expect(document.querySelector('.reference-chip')?.textContent).toContain('项目说明.md');
 await choose();
 document.querySelector<HTMLButtonElement>('.scope-dialog .dialog-footer .primary')!.click();
 await vi.waitFor(()=>expect(trigger().textContent).toContain('work'));
 expect(document.querySelector('.composer .reference-chip')).toBeNull();
 expect(invoke.mock.calls.some(([cmd])=>cmd==='cancel_query')).toBe(false);
 complete();
 await vi.waitFor(()=>expect(document.querySelector('.answer-text')?.textContent).toContain('当前文档的内容'));
 const input=document.querySelector<HTMLTextAreaElement>('.composer textarea')!;
 input.value='看看这个文件夹';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 input.form!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(invoke.mock.calls.filter(([c])=>c==='run_query')).toHaveLength(2));
 expect(invoke.mock.calls.filter(([c])=>c==='run_query')[1][1].query).toMatchObject({scope:['/work'],references:[]});
});
it('只读文档同样可以直接引用并提问',async()=>{
 await start();await openDocument('文本.txt');await expand();await typeQuestion();submit();
 expect(await request()).toMatchObject({references:[paths[2]],scope:[paths[2]],conversation_id:null});
});
it('切换文档关闭输入框，不携带上一份文档的问题',async()=>{
 await start();await openDocument();await expand();await typeQuestion();await openDocument('其他文档.md');await expand();
 expect(document.querySelector<HTMLInputElement>('.document-question input')!.value).toBe('');
 expect(document.querySelector('.document-question-form')?.getAttribute('aria-label')).toContain('其他文档.md');
 await typeQuestion();submit();expect((await request()).references).toEqual([paths[1]]);
});
it('中文输入确认和 Shift+Enter 不发送，普通 Enter 发送',async()=>{
 await start();await openDocument();await expand();const input=await typeQuestion();
 input.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));
 input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true}));
 input.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));
 input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));await tick();
 expect(invoke.mock.calls.some(([command])=>command==='run_query')).toBe(false);
 input.dispatchEvent(new KeyboardEvent('keyup',{key:'Enter',bubbles:true}));
 input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',shiftKey:true,bubbles:true}));await tick();
 expect(invoke.mock.calls.some(([command])=>command==='run_query')).toBe(false);
 input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));expect((await request()).references).toEqual([paths[0]]);
});
it('存在未保存修改时取消离开，保留文档和问题；保存后才发送',async()=>{
 await start();await openDocument();
 document.querySelector<HTMLButtonElement>('.edit-document')!.click();await tick();
 const paste=new Event('paste',{bubbles:true,cancelable:true});Object.defineProperty(paste,'clipboardData',{value:{getData:(format:string)=>format==='text/plain'?'新补充内容':''}});
 await vi.waitFor(()=>expect(document.querySelector('.tiptap')).not.toBeNull());document.querySelector('.tiptap')!.dispatchEvent(paste);await tick();
 await expand();await typeQuestion();submit();await tick();
 const cancel=[...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')].find(button=>button.textContent==='取消')!;cancel.click();await tick();
 expect(document.querySelector('.tiptap')?.textContent).toContain('新补充内容');
 expect(document.querySelector<HTMLInputElement>('.document-question input')!.value).toBe('这份文档的重点是什么？');
 expect(invoke.mock.calls.some(([command])=>command==='run_query')).toBe(false);
 await vi.waitFor(()=>expect(document.querySelector<HTMLButtonElement>('.document-question [type="submit"]')!.disabled).toBe(false));
 submit();await vi.waitFor(()=>expect(document.querySelector('[role="dialog"]')).not.toBeNull());
 [...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')].find(button=>button.textContent==='保存')!.click();
 expect((await request()).references).toEqual([paths[0]]);
 expect(invoke.mock.calls.findIndex(([command])=>command==='save_document')).toBeLessThan(invoke.mock.calls.findIndex(([command])=>command==='run_query'));
});
it('新文档先选择名称和保存位置，再引用真实文件路径',async()=>{
 await start();document.querySelector<HTMLButtonElement>('.workspace-switch [title="文件"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.new-document-action')).not.toBeNull());document.querySelector<HTMLButtonElement>('.new-document-action')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.document-question-toggle')).not.toBeNull());await expand();await typeQuestion();submit();
 await vi.waitFor(()=>expect(document.querySelector('.new-document-dialog')).not.toBeNull());
 const name=document.querySelector<HTMLInputElement>('.new-document-dialog [aria-label="文件名"]')!;name.value='新项目说明.md';name.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 document.querySelector<HTMLButtonElement>('.new-document-dialog .primary')!.click();
 expect((await request()).references).toEqual(['/notes/新项目说明.md']);
 expect(invoke.mock.calls.some(([command])=>command==='save_document')).toBe(true);
});
it('英文界面使用对应的问答提示',async()=>{
 await start();await openDocument();setLanguage('en');await tick();await expand();
 expect(document.querySelector<HTMLInputElement>('.document-question input')!.placeholder).toBe('What would you like to ask about this document?');
});
