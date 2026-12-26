// @vitest-environment happy-dom
import {afterEach, describe, expect, it, vi} from 'vitest';
import {mount, unmount, tick} from 'svelte';
import App from '../src/App.svelte';
const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async()=>()=>{})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{}})}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:vi.fn()}));
let app: ReturnType<typeof mount>;
afterEach(async()=>{if(app)await unmount(app);document.body.innerHTML='';vi.clearAllMocks();vi.restoreAllMocks()});
async function composer(files:{id:number;path:string;name:string}[]=[],localTools?:string[],writing?:boolean,enabled:string[]=[]){
 invoke.mockImplementation(async(command:string)=>command==='get_settings'?{theme:'light',start_page:'ask',editor_size:15,answer:{model:'test',models:['test']},custom_skills:enabled.map(name=>({name,description:'test-'+name})),model_profiles:{test:{enabled_skills:enabled,markdown_writing_enabled:writing,mcp_tools:{'builtin:local':localTools}}}}:command==='list_files'?files:command==='run_query'?new Promise(()=>{}):[]);
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('textarea')).not.toBeNull());
 const input=document.querySelector('textarea')!;
 input.value='中文测试';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 return input;
}
const requests=()=>invoke.mock.calls.filter(([command])=>command==='run_query');
describe('输入法回车',()=>{
 it('候选确认事件中 isComposing 为 false、keyCode 为 229 时不发送',async()=>{const input=await composer();input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',keyCode:229,bubbles:true,cancelable:true}));expect(requests()).toHaveLength(0)});
 it('compositionend 与确认回车相邻时不发送，下一次正常回车才发送',async()=>{const input=await composer();input.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));input.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));expect(requests()).toHaveLength(0);input.dispatchEvent(new KeyboardEvent('keyup',{key:'Enter',bubbles:true}));input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));expect(requests()).toHaveLength(1)});
 it('搜索框确认拼音时阻止表单提交',async()=>{const input=await composer();const searchButton=[...document.querySelectorAll('nav button')].find(b=>b.textContent?.includes('搜索'))! as HTMLButtonElement;searchButton.click();await vi.waitFor(()=>expect(document.querySelector('input[aria-label="搜索关键词"]')).not.toBeNull());const search=document.querySelector('input[aria-label="搜索关键词"]')!;search.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));search.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));const event=new KeyboardEvent('keydown',{key:'Enter',keyCode:229,bubbles:true,cancelable:true});search.dispatchEvent(event);expect(event.defaultPrevented).toBe(true);expect(requests()).toHaveLength(0)});
 it('组合输入期间保留输入法默认行为，同时阻止提交',async()=>{const input=await composer();input.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));const event=new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true,cancelable:true});input.dispatchEvent(event);expect(event.defaultPrevented).toBe(false);input.closest('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));expect(requests()).toHaveLength(0)});
 it('输入 @ 后没有匹配文件时，回车关闭引用候选并发送问题',async()=>{const input=await composer([{id:1,path:'/docs/first.pdf',name:'first.pdf'}]);input.focus();input.value='@78度的智慧 这本书讲了什么';input.setSelectionRange(input.value.length,input.value.length);input.dispatchEvent(new Event('input',{bubbles:true}));await tick();input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));await vi.waitFor(()=>expect(requests()).toHaveLength(1));expect(requests()[0][1].query.question).toBe('@78度的智慧 这本书讲了什么')});
 it('生成时只显示一个按钮，输入后可按回车或点箭头排队，清空后恢复停止',async()=>{
  const input=await composer();
  const enter=()=>input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));
  const fill=async(text:string)=>{input.value=text;input.dispatchEvent(new Event('input',{bubbles:true}));await tick()};
  const button=(label:string)=>{
   const buttons=input.form!.querySelectorAll<HTMLButtonElement>('.composer-model-controls button.send');
   expect(buttons).toHaveLength(1);
   expect(buttons[0].getAttribute('aria-label')).toBe(label);
   expect(input.form!.textContent).not.toContain('排队');
   return buttons[0];
  };
  enter();await vi.waitFor(()=>expect(requests()).toHaveLength(1));await tick();
  expect(input.disabled).toBe(false);
  expect(input.placeholder).toBe('输入问题，按回车排队…');
  button('停止生成');
  await fill('下一个问题');button('排队');
  await fill('  ');button('停止生成');
  await fill('下一个问题');enter();await tick();
  expect(input.value).toBe('');button('停止生成');
  await fill('第三个问题');button('排队').click();await tick();
  expect(input.value).toBe('');button('停止生成');
  expect([...document.querySelectorAll('.follow-up .question')].map(q=>q.textContent)).toEqual(['下一个问题','第三个问题']);
  expect(requests()).toHaveLength(1);
  expect(invoke.mock.calls.some(([name])=>name==='cancel_query')).toBe(false);
 });
 it('正常回车发送，Shift+Enter 换行',async()=>{const input=await composer();input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',shiftKey:true,bubbles:true,cancelable:true}));expect(requests()).toHaveLength(0);input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));expect(requests()).toHaveLength(1)});
});

const mentionFiles=[{id:1,path:'D:\\docs\\first.pdf',name:'first.pdf'},{id:2,path:'D:\\docs\\second.pdf',name:'second.pdf'}];
async function openMentions(input:HTMLTextAreaElement){
 input.focus();input.value='@';input.setSelectionRange(1,1);input.dispatchEvent(new Event('input',{bubbles:true}));
 await vi.waitFor(()=>expect(document.querySelectorAll('.mention-options [role="option"]')).toHaveLength(2));
}
describe('document mentions',()=>{
 it('shows an actionable empty state when the library has no files',async()=>{
  const input=await composer();input.focus();input.value='@';input.setSelectionRange(1,1);input.dispatchEvent(new Event('input',{bubbles:true}));
  await vi.waitFor(()=>expect(document.querySelector('.mention-empty strong')?.textContent).toBe('知识库还没有可引用的文件'));
  expect(document.querySelector('.mention-empty p')?.textContent).toContain('添加文件夹并完成索引');
  expect(document.querySelector('.mention-add-folder')?.textContent).toContain('添加文件夹');
  expect(document.querySelector('.mention-options')).toBeNull();
 });
 it('explains when the search term has no matching files',async()=>{
  const input=await composer(mentionFiles);input.focus();input.value='@not-found';input.setSelectionRange(input.value.length,input.value.length);input.dispatchEvent(new Event('input',{bubbles:true}));
  await vi.waitFor(()=>expect(document.querySelector('.mention-empty strong')?.textContent).toBe('没有匹配的文件'));
  expect(document.querySelector('.mention-empty p')?.textContent).toContain('试试其他文件名');
  expect(document.querySelector('.mention-add-folder')).toBeNull();
 });
 it('keeps the selected file visible without moving input focus or submitting',async()=>{
  const scroll=vi.spyOn(HTMLElement.prototype,'scrollIntoView');
  const input=await composer(mentionFiles);await openMentions(input);
  expect(document.activeElement).toBe(input);
  input.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowDown',bubbles:true,cancelable:true}));
  await vi.waitFor(()=>expect(scroll).toHaveBeenCalledWith({block:'nearest',inline:'nearest',behavior:'instant'}));
  expect(scroll.mock.instances[0]).toBe(document.querySelector('.mention-options [aria-selected="true"]'));
  expect((scroll.mock.instances[0] as HTMLElement).textContent).toContain('second.pdf');
  expect(document.activeElement).toBe(input);
  input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));
  await vi.waitFor(()=>expect(document.querySelector('.reference-chip')?.textContent).toBe('second.pdf'));
  expect(document.querySelector('.mention-picker')).toBeNull();expect(document.activeElement).toBe(input);expect(requests()).toHaveLength(0);
 });
 it('selects with the pointer and closes with Escape',async()=>{
  const input=await composer(mentionFiles);await openMentions(input);
  input.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await tick();
  await vi.waitFor(()=>expect(document.querySelector('.mention-picker')).toBeNull());expect(input.value).toBe('@');
  await openMentions(input);
  document.querySelector('.mention-options [role="option"]')!.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,cancelable:true}));
  await vi.waitFor(()=>expect(document.querySelector('.reference-chip')?.textContent).toBe('first.pdf'));
  expect(document.querySelector('.mention-picker')).toBeNull();expect(document.activeElement).toBe(input);expect(requests()).toHaveLength(0);
 });
});

describe('Markdown 写作技能',()=>{
 it('输入 / 选择技能只补全指令，输入需求后再提交',async()=>{
  const input=await composer();
  const fill=async(value:string)=>{input.value=value;input.setSelectionRange(value.length,value.length);input.dispatchEvent(new Event('input',{bubbles:true}));await tick()};
  const key=(key:string)=>input.dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true}));
  await fill('/');
  await vi.waitFor(()=>expect(document.querySelector('.mention-options [role=option]')?.textContent).toContain('Markdown 写作'));
  key('Enter');await tick();
  expect(input.value).toBe('/skill:markdown-writing ');
  expect(document.querySelector('.mention-picker')).toBeNull();
  expect(requests()).toHaveLength(0);
  await fill(input.value+'保存为周报');key('Enter');
  await vi.waitFor(()=>expect(requests()).toHaveLength(1));
  expect(requests()[0][1].query.question).toBe('/skill:markdown-writing 保存为周报');
  expect(document.querySelector('.mention-picker')).toBeNull();
 });
 it('点击选择技能后，继续输入不会弹出引用文件列表',async()=>{
  const input=await composer(mentionFiles);
  input.value='/';input.dispatchEvent(new Event('input',{bubbles:true}));
  await vi.waitFor(()=>expect(document.querySelector('.mention-options [role=option]')).toBeTruthy());
  document.querySelector<HTMLElement>('.mention-options [role=option]')!.click();
  await tick();
  expect(input.value).toBe('/skill:markdown-writing ');
  expect(document.querySelector('.mention-picker')).toBeNull();
  input.value+='生成报告';input.dispatchEvent(new Event('input',{bubbles:true}));
  await tick();
  expect(document.querySelector('.mention-picker')).toBeNull();
 });
 it('多项技能可按方向键选择，筛选后只显示匹配项',async()=>{
  const input=await composer([],[],true,['minutes','weekly-report']);
  const fill=async(value:string)=>{input.value=value;input.setSelectionRange(value.length,value.length);input.dispatchEvent(new Event('input',{bubbles:true}));await tick()};
  const key=(key:string)=>input.dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true}));
  await fill('/');
  const options=()=>document.querySelectorAll('.mention-options [role=option]');
  await vi.waitFor(()=>expect(options()).toHaveLength(3));
  key('ArrowDown');await tick();key('Tab');await tick();
  expect(input.value).toBe('/skill:minutes ');
  expect(requests()).toHaveLength(0);
  await fill('/wee');
  await vi.waitFor(()=>expect(options()).toHaveLength(1));
  expect(options()[0].textContent).toContain('weekly-report');
  key('Enter');await tick();
  expect(input.value).toBe('/skill:weekly-report ');
 });
 it('关闭内置写作技能不影响自定义技能',async()=>{
  const input=await composer([],[],false,['minutes']);
  input.value='/';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
  await vi.waitFor(()=>expect(document.querySelector('.mention-options [role=option]')?.textContent).toContain('minutes'));
 });
 it('关闭 write 仍能选择写作技能',async()=>{
  const input=await composer([],['edit']);
  input.value='/';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
  await vi.waitFor(()=>expect(document.querySelector('.mention-options [role=option]')?.textContent).toContain('Markdown 写作'));
 });
 it('关闭写作技能后即使启用 write 也不显示入口',async()=>{
  const input=await composer([],['write'],false);
  input.value='/';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
  expect(document.querySelector('.mention-picker')).toBeNull();
 });
 it('普通文件路径和正文中的 / 不触发技能',async()=>{
  const input=await composer();
  for(const text of ['/Users/docs','foo /']){
   input.value=text;input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
   expect(document.querySelector('.mention-picker')).toBeNull();
  }
 });
});
