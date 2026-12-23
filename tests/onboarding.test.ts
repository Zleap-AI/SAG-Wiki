// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import App from '../src/App.svelte';
import Onboarding from '../src/components/Onboarding.svelte';
import {languageOptions,setLanguage} from '../src/lib/i18n';

const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async()=>()=>{})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{}})}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:vi.fn()}));
const settings={language:'zh-CN',theme:'light',start_page:'ask',editor_size:15,answer:{url:'',model:'test',models:['test']},jev:{url:'',model:'jev'},retrieval:{candidate_k:50,seed_k:10,expansion_term_limit:20,max_hops:2,top_k:10,chunk_chars:2200},excluded:[],show_hidden:false,watch:true};
let app:ReturnType<typeof mount>;
beforeEach(()=>{
 invoke.mockImplementation(async(command)=>command==='get_settings'?settings:[]);
});
afterEach(async()=>{await unmount(app);document.body.innerHTML='';vi.restoreAllMocks();vi.clearAllMocks()});
function click(label:string){const button=[...document.querySelectorAll<HTMLButtonElement>('button')].find(b=>b.getAttribute('aria-label')===label||b.textContent?.trim()===label);expect(button,label).toBeDefined();button!.click()}
function track(){
 const node=document.querySelector<HTMLDivElement>('.onboarding-track')!;
 Object.defineProperty(node,'clientWidth',{value:640,configurable:true});
 node.scrollTo=vi.fn((options)=>{if(typeof options==='object')node.scrollLeft=options.left??0;node.dispatchEvent(new Event('scroll'))});
 node.setPointerCapture=vi.fn();
 return node;
}
function current(){return document.querySelector('.onboarding-slide[data-current=true] h2')?.textContent}

it('remembers dismissal and closes settings when reopening the guide',async()=>{
 localStorage.removeItem('sag.onboarding.seen');
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('.onboarding-dialog')).not.toBeNull());
 expect(current()).toBe('从一个文件夹开始');
 click('关闭教程');await tick();
 expect(localStorage.getItem('sag.onboarding.seen')).toBe('1');
 await unmount(app);document.body.innerHTML='';
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('.welcome')).not.toBeNull());
 expect(document.querySelector('.onboarding-dialog')).toBeNull();
 click('设置');await tick();click('查看教程');await tick();
 expect(current()).toBe('从一个文件夹开始');
 expect(document.querySelector('.settings-dialog')).toBeNull();
 click('关闭教程');await tick();
 expect(document.querySelector('.settings-dialog')).toBeNull();
 expect(document.querySelector('.welcome')).not.toBeNull();
 expect(invoke.mock.calls.some(([name])=>['save_settings','add_root','run_query','save_document'].includes(name))).toBe(false);
});

it('shows the first-run guide on Windows while workspace loading is pending and keeps dismissal after loading',async()=>{
 vi.spyOn(navigator,'userAgent','get').mockReturnValue('Mozilla/5.0 (Windows NT 10.0; Win64; x64)');
 localStorage.removeItem('sag.onboarding.seen');
 let finishSettings!:(value:typeof settings)=>void;
 const pendingSettings=new Promise<typeof settings>(resolve=>finishSettings=resolve);
 invoke.mockImplementation(async(command)=>command==='get_settings'?pendingSettings:[]);
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('.onboarding-dialog')).not.toBeNull());
 expect(localStorage.getItem('sag.onboarding.seen')).toBeNull();
 click('关闭教程');await tick();
 finishSettings(settings);
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('list_drafts',undefined));
 await tick();
 expect(document.querySelector('.onboarding-dialog')).toBeNull();
 expect(localStorage.getItem('sag.onboarding.seen')).toBe('1');
});

it.each(['quick_search_main_ready','list_drafts'])('shows the Windows first-run guide even if %s fails',async(failedCommand)=>{
 vi.spyOn(navigator,'userAgent','get').mockReturnValue('Mozilla/5.0 (Windows NT 10.0; Win64; x64)');
 localStorage.removeItem('sag.onboarding.seen');
 invoke.mockImplementation(async(command)=>{
  if(command===failedCommand)throw new Error('启动步骤失败');
  return command==='get_settings'?settings:[];
 });
 app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('.startup-error')?.textContent).toContain('启动步骤失败'));
 expect(document.querySelector('.onboarding-dialog')).not.toBeNull();
 expect(localStorage.getItem('sag.onboarding.seen')).toBeNull();
 click('关闭教程');await tick();
 expect(localStorage.getItem('sag.onboarding.seen')).toBe('1');
});

it.each([false,true])('preserves Windows quick-search guide behavior (previously seen: %s)',async(previouslySeen)=>{
 vi.spyOn(navigator,'userAgent','get').mockReturnValue('Mozilla/5.0 (Windows NT 10.0; Win64; x64)');
 if(!previouslySeen)localStorage.removeItem('sag.onboarding.seen');
 let openSearch!:()=>void;
 const {listen}=await import('@tauri-apps/api/event');
 vi.mocked(listen).mockImplementation(async(name,callback)=>{
  if(name==='quick-search-open')openSearch=()=>callback({event:name,id:0,payload:undefined});
  return ()=>{};
 });
 invoke.mockImplementation(async(command)=>{
  if(command==='get_settings')return settings;
  if(command==='take_quick_search_request')return{query:'',candidate:null,deep:false};
  if(command==='get_quick_search')return{preferences:{enabled:false,shortcut:'Control+Shift+Space'},error:null};
  return [];
 });
 app=mount(App,{target:document.body});
 if(previouslySeen){
  await vi.waitFor(()=>expect(document.querySelector('.welcome')).not.toBeNull());
  click('设置');await tick();click('查看教程');await tick();
 }
 await vi.waitFor(()=>expect(document.querySelector('.onboarding-dialog')).not.toBeNull());
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('list_drafts',undefined));
 openSearch();
 await vi.waitFor(()=>expect(document.querySelector('.search-page')).not.toBeNull());
 if(previouslySeen)expect(document.querySelector('.onboarding-dialog')).toBeNull();
 else expect(document.querySelector('.onboarding-dialog')).not.toBeNull();
 expect(localStorage.getItem('sag.onboarding.seen')).toBe(previouslySeen?'1':null);
});

it('supports navigation, keyboard boundaries, native swiping, and mouse dragging',async()=>{
 app=mount(Onboarding,{target:document.body,props:{onClose:vi.fn()}});await tick();
 const node=track();
 click('下一步');await tick();expect(current()).toBe('把不同来源的资料存到本地');
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}));await tick();expect(current()).toBe('订阅网站，自动保存新文章');
 click('上一步');await tick();expect(current()).toBe('把不同来源的资料存到本地');
 node.scrollLeft=5*640;node.dispatchEvent(new Event('scroll'));await tick();expect(current()).toBe('向文件提问，核对原文');
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}));await tick();expect(current()).toBe('SAG Wiki，你的本地知识管理平台');
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}));await tick();expect(current()).toBe('SAG Wiki，你的本地知识管理平台');
 click('教程第 1 页');await tick();
 node.dispatchEvent(new PointerEvent('pointerdown',{pointerType:'mouse',button:0,clientX:500,pointerId:1,bubbles:true}));
 node.dispatchEvent(new PointerEvent('pointermove',{pointerType:'mouse',clientX:350,pointerId:1,bubbles:true}));
 node.dispatchEvent(new PointerEvent('pointerup',{pointerType:'mouse',clientX:350,pointerId:1,bubbles:true}));await tick();
 expect(current()).toBe('把不同来源的资料存到本地');
 expect(document.querySelectorAll('.onboarding-slide:not([inert])')).toHaveLength(1);
 expect(node.scrollTo).toHaveBeenLastCalledWith({left:640,behavior:'instant'});
});

it('explains offline search before optional model setup',async()=>{
 const onQuickSetup=vi.fn();
 app=mount(Onboarding,{target:document.body,props:{onClose:vi.fn(),onQuickSetup}});await tick();track();
 const copy=()=>document.querySelector('.onboarding-slide[data-current=true] .onboarding-copy')!.textContent;
 expect(copy()).toContain('模型费用为 0');
 click('下一步');await tick();expect(copy()).toContain('Agent');
 click('下一步');await tick();expect(copy()).toContain('RSS');
 click('下一步');await tick();expect(copy()).toContain('新建文档');
 click('下一步');await tick();expect(copy()).toContain('无需 API Key');
 click('下一步');await tick();expect(onQuickSetup).not.toHaveBeenCalled();
 click('下一步');await tick();
 expect(copy()).toContain('轻量易用，极速索引，精准检索。');
 expect(copy()).not.toContain('快速配置回答模型');
 click('上一步');await tick();click('快速配置回答模型');await tick();expect(onQuickSetup).toHaveBeenCalledOnce();
});

it('highlights the search phrase in both example files in every language',async()=>{
 app=mount(Onboarding,{target:document.body,props:{onClose:vi.fn()}});
 for(const {value} of languageOptions){
  setLanguage(value);await tick();
  expect(document.querySelectorAll('.tour-result mark'),value).toHaveLength(2);
 }
 setLanguage('zh-CN');
});

it('finishes without making requests and translates all slides to English',async()=>{
 setLanguage('en');const onClose=vi.fn();
 app=mount(Onboarding,{target:document.body,props:{onClose}});await tick();track();
 expect(document.querySelector('.onboarding-dialog')!.textContent).not.toMatch(/[\u3400-\u9fff]/);
 click('Tutorial page 6');await tick();click('Next');await tick();
 expect(current()).toBe('SAG Wiki, your local knowledge management platform');
 click('Get started');
 expect(onClose).toHaveBeenCalledOnce();expect(invoke).not.toHaveBeenCalled();
});

it.each([
 [1,'查看建库速度依据','208 毫秒','把不同来源的资料存到本地'],
 [5,'SAG2 检索评测','HotpotQA','向文件提问，核对原文'],
])('keeps benchmark details collapsed on slide %s and closes them on navigation',async(page,trigger,detail,nextTitle)=>{
 app=mount(Onboarding,{target:document.body,props:{onClose:vi.fn()}});await tick();track();
 click(`教程第 ${page} 页`);await tick();
 expect(document.querySelector('.onboarding-benchmark-popover')).toBeNull();
 if(page===1){
  document.querySelector('[aria-label="查看建库速度依据"]')!.dispatchEvent(new PointerEvent('pointerenter',{pointerType:'mouse'}));
 }else click(trigger);
 await vi.waitFor(()=>expect(document.querySelector('.onboarding-benchmark-popover')?.textContent).toContain(detail));
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}));await tick();
 expect(current()).toBe(nextTitle);
 expect(document.querySelector('.onboarding-benchmark-popover')).toBeNull();
});

it('opens indexing details on click and closes them with Escape',async()=>{
 app=mount(Onboarding,{target:document.body,props:{onClose:vi.fn()}});await tick();track();
 const trigger=document.querySelector<HTMLButtonElement>('[aria-label="查看建库速度依据"]')!;
 trigger.dispatchEvent(new PointerEvent('pointerdown',{pointerType:'mouse',button:0,bubbles:true}));
 trigger.dispatchEvent(new PointerEvent('pointerup',{pointerType:'mouse',button:0,bubbles:true}));
 trigger.click();
 await vi.waitFor(()=>expect(document.querySelector('.onboarding-benchmark-popover')?.textContent).toContain('208 毫秒'));
 expect(trigger.textContent).toBe('建库约 200 毫秒 / 百万字');
 trigger.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));
 await vi.waitFor(()=>expect(document.querySelector('.onboarding-benchmark-popover')).toBeNull());
});
