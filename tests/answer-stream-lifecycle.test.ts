// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import App from '../src/App.svelte';
import type {Conversation,Message} from '../src/lib/types';

const {invoke,listeners}=vi.hoisted(()=>({invoke:vi.fn(),listeners:new Map<string,(event:{payload:unknown})=>void>()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async(name,callback)=>{listeners.set(name,callback);return()=>listeners.delete(name)})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{}})}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:vi.fn()}));

let app:ReturnType<typeof mount>;
let resolveQuery:(value:unknown)=>void;
let currentHistory:Conversation[]=[];
const message:Message={question:'解释流式过程',answer:'',evidence:[],model:'test',scope:[],references:[],status:'running',error:null,retrieval_question:'解释流式过程'};
const answer=()=>document.querySelector('.answer > .answer-text')?.textContent;

beforeEach(async()=>{
 currentHistory=[];invoke.mockReset();listeners.clear();
 invoke.mockImplementation(async(command)=>{
  if(command==='get_settings')return {theme:'light',start_page:'ask',editor_size:15,answer:{model:'test',models:['test']}};
  if(command==='list_conversations')return currentHistory;
  if(command==='list_files')return [{id:1,path:'/docs/plan.md',name:'plan.md'}];
  if(command==='run_query')return new Promise(resolve=>resolveQuery=resolve);
  return [];
 });
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(listeners.has('query-progress')).toBe(true));
 const input=document.querySelector<HTMLTextAreaElement>('[aria-label="向你的文件提问"]')!;
 input.value=message.question;input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 input.closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(invoke.mock.calls.some(([name])=>name==='run_query')).toBe(true));
});
afterEach(async()=>{await unmount(app);document.body.innerHTML='';listeners.clear();vi.clearAllMocks()});

it('does not let a delayed running-history snapshot erase a completed streamed answer',async()=>{
 const id=invoke.mock.calls.find(([name])=>name==='run_query')![1].query.id;
 const stale:Conversation={id,title:message.question,messages:[message],updated:1,deleted:false};
 let resolveEarlierHistory:(value:Conversation[])=>void;
 invoke.mockImplementationOnce(()=>new Promise(resolve=>resolveEarlierHistory=resolve));
 // The backend emits history-changed after storing the running placeholder.
 listeners.get('history-changed')!({payload:null});
 listeners.get('query-progress')!({payload:{id,stage:'正在生成回答',delta:'保留完整回答。',count:0}});
 await vi.waitFor(()=>expect(answer()).toBe('保留完整回答。'));
 const completed={...stale,messages:[{...message,answer:'保留完整回答。',status:'complete'}],updated:2};
 currentHistory=[completed];
 resolveQuery({terms:[],results:[],trace:[],conversation:completed});
 await vi.waitFor(()=>expect(document.querySelector('.answer-progress')).toBeNull());
 expect(answer()).toBe('保留完整回答。');
 // Its older IPC response arrives after the completion-triggered refresh.
 resolveEarlierHistory!([stale]);await tick();await tick();
 expect(answer()).toBe('保留完整回答。');
});

async function cancelling(){
 const id=invoke.mock.calls.find(([name])=>name==='run_query')![1].query.id;
 let resolveCancellation:()=>void;
 const original=invoke.getMockImplementation()!;
 invoke.mockImplementation((command,...args)=>command==='cancel_query'?new Promise<void>(resolve=>resolveCancellation=resolve):original(command,...args));
 document.querySelector<HTMLButtonElement>('[aria-label="停止生成"]')!.click();
 await vi.waitFor(()=>expect(invoke.mock.calls.some(([command])=>command==='cancel_query')).toBe(true));
 return {id,finish:()=>resolveCancellation!()};
}

it('ignores query progress while a cancellation request is still pending',async()=>{
 const id=invoke.mock.calls.find(([name])=>name==='run_query')![1].query.id;
 listeners.get('query-progress')!({payload:{id,stage:'正在生成回答',delta:'停止前的内容。',count:0}});
 await vi.waitFor(()=>expect(answer()).toBe('停止前的内容。'));
 const cancellation=await cancelling();
 try{
  listeners.get('query-progress')!({payload:{id,stage:'正在生成回答',delta:'取消期间迟到的内容。',count:0}});
  await tick();await tick();
  expect(answer()).toBe('停止前的内容。');
 }finally{cancellation.finish();await tick()}
});

it.each([
 ['始终允许','always_allow_tool',{}],
 ['允许本次','resolve_tool_approval',{allow:true}],
 ['拒绝','resolve_tool_approval',{allow:false}],
] as const)('resolves the current MCP approval with %s',async(label,command,args)=>{
 const query_id=invoke.mock.calls.find(([name])=>name==='run_query')![1].query.id;
 listeners.get('tool-approval')!({payload:{id:'approval',query_id,server_name:'SAG Wiki News',tool_name:'search_news',arguments:{query:'Starship'}}});
 await tick();await tick();
 const dialog=document.querySelector('[aria-label="确认 MCP 工具调用"]')!;
 const button=Array.from(dialog.querySelectorAll('button')).find(b=>b.textContent?.trim()===label);
 expect(button).toBeDefined();
 button!.click();
 await tick();
 expect(invoke).toHaveBeenCalledWith(command,{id:'approval',...args});
 expect(document.querySelector('[aria-label="确认 MCP 工具调用"]')).toBeNull();
});

it('keeps the request available if saving Always allow fails',async()=>{
 const query_id=invoke.mock.calls.find(([name])=>name==='run_query')![1].query.id;
 listeners.get('tool-approval')!({payload:{id:'pending',query_id,server_name:'SAG Wiki News',tool_name:'search_news',arguments:{}}});
 await tick();await tick();
 const action=(label:string)=>Array.from(document.querySelectorAll<HTMLButtonElement>('.tool-approval-actions button')).find(b=>b.textContent?.trim()===label);
 invoke.mockRejectedValueOnce('MCP 服务连接已更改，请重新提问');
 action('始终允许')!.click();await tick();
 await vi.waitFor(()=>expect(action('拒绝')).toBeDefined());
 action('拒绝')!.click();
 expect(invoke).toHaveBeenCalledWith('resolve_tool_approval',{id:'pending',allow:false});
});

it('does not reopen a tool approval dialog while a cancellation request is still pending',async()=>{
 const cancellation=await cancelling();
 try{
  listeners.get('tool-approval')!({payload:{id:'late-approval',query_id:cancellation.id,server_name:'迟到工具',tool_name:'read',arguments:{path:'/docs/a.md'}}});
  await tick();await tick();
  expect(document.querySelector('[aria-label="确认 MCP 工具调用"]')).toBeNull();
 }finally{cancellation.finish();await tick()}
});

it('keeps the running reasoning block open when an empty content delta arrives',async()=>{
 const id=invoke.mock.calls.find(([name])=>name==='run_query')![1].query.id;
 const emit=(payload:Record<string,unknown>)=>listeners.get('query-progress')!({payload:{id,count:0,replace:false,tool:null,delta:null,reasoning_delta:null,reasoning_block:null,...payload}});
 const state=()=>document.querySelector('.reasoning-content')?.getAttribute('data-state');
 emit({stage:'思考中',reasoning_delta:'先核对资料。',reasoning_block:{answer_offset:0,tool_count:0,content:'先核对资料。'}});
 await vi.waitFor(()=>expect(state()).toBe('open'));
 emit({stage:'正在生成回答',delta:''});
 await tick();await tick();
 expect(state()).toBe('open');
});

const runs=()=>invoke.mock.calls.filter(([name])=>name==='run_query').map(([,args])=>args.query);
async function typeQuestion(text:string,send=true){
 const input=document.querySelector<HTMLTextAreaElement>('.composer textarea')!;
 input.value=text;input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 if(send)input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));
 await tick();
}
function finishTurn(){
 const query=runs().at(-1);
 const messages=runs().map(q=>({...message,question:q.question,answer:'完成',status:'complete' as const}));
 const c={id:query.conversation_id??query.id,title:'test',messages,updated:10,deleted:false};
 currentHistory=[c];
 resolveQuery({conversation:c,terms:[],results:[],trace:[]});
}
it('queues questions in order, keeps a new draft and never starts a second concurrent turn',async()=>{
 await typeQuestion('第一条');await typeQuestion('第二条');await typeQuestion('还没写完',false);
 expect(runs()).toHaveLength(1);
 expect(document.querySelectorAll('.follow-up')).toHaveLength(2);
 finishTurn();await vi.waitFor(()=>expect(runs()).toHaveLength(2));
 expect(runs()[1]).toMatchObject({conversation_id:runs()[0].id,question:'第一条'});
 expect(document.querySelector<HTMLTextAreaElement>('.composer textarea')!.value).toBe('还没写完');
 finishTurn();await vi.waitFor(()=>expect(runs()).toHaveLength(3));
 expect(runs()[2]).toMatchObject({conversation_id:runs()[0].id,question:'第二条'});
 expect(document.querySelector('.follow-up')).toBeNull();
});
async function editQueuedQuestion(){
 const more=document.querySelector<HTMLButtonElement>('.queue-more')!;
 more.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,button:0,pointerType:'mouse'}));
 const edit=()=>document.querySelector<HTMLElement>('.queue-menu [role=menuitem]');
 await vi.waitFor(()=>expect(edit()?.textContent?.trim()).toBe('编辑消息'));
 edit()!.click();await tick();
 const input=document.querySelector<HTMLTextAreaElement>('.composer textarea')!;
 await vi.waitFor(()=>expect(document.activeElement).toBe(input));
 expect(document.querySelector('.follow-up textarea')).toBeNull();
 return input;
}
it('moves the queued message back into the composer and never sends it automatically',async()=>{
 await typeQuestion('你存到哪里了');
 const input=await editQueuedQuestion();
 expect(input.value).toBe('你存到哪里了');
 expect(input.selectionStart).toBe(input.value.length);
 expect(document.querySelector('.follow-ups')).toBeNull();
 finishTurn();await vi.waitFor(()=>expect(document.querySelector('.composer [aria-label="发送问题"]')).not.toBeNull());
 expect(runs()).toHaveLength(1);
 expect(input.value).toBe('你存到哪里了');
});
it('keeps the other messages in order and queues the revision at the end on Enter',async()=>{
 await typeQuestion('第一条');await typeQuestion('第二条');
 const input=await editQueuedQuestion();
 expect(input.value).toBe('第一条');
 expect(document.querySelectorAll('.follow-up')).toHaveLength(1);
 expect(document.querySelector('.follow-up .question')?.textContent).toBe('第二条');
 await typeQuestion('修改后的消息');
 expect(input.value).toBe('');
 expect(runs()).toHaveLength(1);
 finishTurn();await vi.waitFor(()=>expect(runs()).toHaveLength(2));
 expect(runs()[1].question).toBe('第二条');
 finishTurn();await vi.waitFor(()=>expect(runs()).toHaveLength(3));
 expect(runs()[2].question).toBe('修改后的消息');
});
it('keeps an existing draft visible when returning a message to the composer',async()=>{
 await typeQuestion('排队的问题');await typeQuestion('草稿',false);
 const input=await editQueuedQuestion();
 expect(input.value).toBe('草稿\n\n排队的问题');
 expect(document.querySelector('.follow-ups')).toBeNull();
 expect(runs()).toHaveLength(1);
});
it('restores file references with the question and sends them only after resubmission',async()=>{
 const input=document.querySelector<HTMLTextAreaElement>('.composer textarea')!;
 input.value='@';input.setSelectionRange(1,1);input.dispatchEvent(new Event('input',{bubbles:true}));
 await vi.waitFor(()=>expect(document.querySelector('.mention-options [role=option]')).not.toBeNull());
 input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(document.querySelector('.reference-chip')?.textContent).toBe('plan.md'));
 await typeQuestion('概括一下');
 expect(document.querySelector('.reference-chip')).toBeNull();
 await editQueuedQuestion();
 expect(document.querySelector('.reference-chip')?.textContent).toBe('plan.md');
 expect(input.value).toBe('概括一下');
 await typeQuestion('列出三个要点');
 finishTurn();await vi.waitFor(()=>expect(runs()).toHaveLength(2));
 expect(runs()[1]).toMatchObject({question:'列出三个要点',references:['/docs/plan.md']});
});
it('steers with only the chosen question in the active turn and removes another without sending it',async()=>{
 await typeQuestion('保留');await typeQuestion('改为表格');await typeQuestion('移除');
 document.querySelectorAll<HTMLButtonElement>('.follow-up [title="引导当前回答"]')[1].click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('steer_query',{id:runs()[0].id,instruction:'改为表格'}));
 await vi.waitFor(()=>expect(document.querySelectorAll('.follow-up')).toHaveLength(2));
 expect(document.querySelector('.chat-messages')?.textContent).toContain('改为表格');
 document.querySelectorAll<HTMLButtonElement>('.follow-up .remove')[1].click();await tick();
 expect(document.querySelectorAll('.follow-up')).toHaveLength(1);
 finishTurn();await vi.waitFor(()=>expect(runs()).toHaveLength(2));
 expect(runs()[1].question).toBe('保留');
 finishTurn();await tick();await tick();
 expect(runs()).toHaveLength(2);
});
it('keeps the queued question on steering failure and pauses the queue on stop',async()=>{
 await typeQuestion('待处理');
 invoke.mockRejectedValueOnce(new Error('本轮回答已结束'));
 document.querySelector<HTMLButtonElement>('.follow-up [title="引导当前回答"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.follow-up .remove')).not.toBeNull());
 const cancel=await cancelling();cancel.finish();
 await vi.waitFor(()=>expect(document.querySelector('.follow-up')?.textContent).toContain('发送问题'));
 expect(runs()).toHaveLength(1);
 document.querySelector<HTMLButtonElement>('.follow-up button')!.click();
 await vi.waitFor(()=>expect(runs()).toHaveLength(2));
 expect(runs()[1].question).toBe('待处理');
});
