// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import {renderAnswer} from '../src/lib/markdown';
import {answerHtml} from '../src/lib/answer-html';
import {clearFigureCache} from '../src/lib/figures';
import type {Candidate,FigureRef} from '../src/lib/types';

const {invoke,listeners}=vi.hoisted(()=>({invoke:vi.fn(),listeners:new Map<string,(event:{payload:any})=>void>()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async(name:string,handler:(event:{payload:any})=>void)=>{listeners.set(name,handler);return()=>{listeners.delete(name)}})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{},minimize:vi.fn(),toggleMaximize:vi.fn(),isMaximized:vi.fn(async()=>false),close:vi.fn()})}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:vi.fn()}));

const figure=(id:string,caption=`图 ${id}`,page?:number):FigureRef=>({id,path:`/library/.sag-figures/${id}.png`,caption,...(page?{page}:{})});
const base:Candidate={id:1,document_id:1,path:'/library/a.md',title:'a.md',heading:'',content:'原文',start_line:1,end_line:1,source_ranges:[[1,1]],source_spans:[],bm25:0,score:1,order:0,hash:'a'};
const evidence:Candidate[]=[
 {...base,figures:[figure('one'),figure('two')]},
 {...base,id:2,path:'/library/b.md',hash:'b',figures:[figure('three')]},
 {...base,id:3,path:'/library/c.md',hash:'c',figures:[figure('unused')]},
 {...base,id:4,hash:'a',figures:[figure('one'),figure('four')]},
];

beforeEach(()=>{
 vi.stubGlobal('IntersectionObserver',class{
  constructor(private callback:(entries:{isIntersecting:boolean;target:Element}[])=>void){}
  observe(target:Element){this.callback([{isIntersecting:true,target}])}
  disconnect(){}
 });
 clearFigureCache();listeners.clear();localStorage.removeItem('sag.answer.figureDisplay');localStorage.setItem('sag.onboarding.seen','1');
});
afterEach(()=>{document.body.innerHTML='';listeners.clear();localStorage.removeItem('sag.answer.figureDisplay');vi.clearAllMocks();vi.unstubAllGlobals();});

it('loads inline figures near the chat viewport and keeps their source out of streaming patches',async()=>{
 const observers:{enter:()=>void;disconnect:ReturnType<typeof vi.fn>}[]=[];
 const chat=document.createElement('div');
 chat.className='chat-log';
 const host=document.createElement('div');
 chat.append(host);
 document.body.append(chat);
 vi.stubGlobal('IntersectionObserver',class{
  disconnect=vi.fn();
  constructor(callback:(entries:{isIntersecting:boolean}[])=>void,options:IntersectionObserverInit){
   expect(options.root).toBe(chat);
   observers.push({enter:()=>callback([{isIntersecting:true}]),disconnect:this.disconnect});
  }
  observe(){}
 });
 invoke.mockResolvedValue('data:image/png;base64,AAAA');
 const {html}=renderAnswer('参考 [1]。',evidence,[],[],'inline');
 const action=answerHtml(host,html);
 const images=host.querySelectorAll('img');
 expect(images).toHaveLength(2);
 expect(invoke).not.toHaveBeenCalled();
 observers[0].enter();
 await vi.waitFor(()=>expect(images[0].getAttribute('src')).toBe('data:image/png;base64,AAAA'));
 expect(images[1].hasAttribute('src')).toBe(false);
 const writes=vi.spyOn(Element.prototype,'setAttribute');
 try{
  action.update(html+'<p>更多内容</p>');
  expect(writes.mock.calls.some(([key])=>key==='src')).toBe(false);
 }finally{writes.mockRestore()}
 expect(host.querySelector('img')).toBe(images[0]);
 expect(observers).toHaveLength(2);
 expect(invoke).toHaveBeenCalledTimes(1);
 action.update('<p>无图</p>');
 expect(observers[1].disconnect).toHaveBeenCalledOnce();
 action.update(html);
 expect(host.querySelector('img[src]')).toBeNull();
 observers[2].enter();
 expect(host.querySelector('img[src]')).not.toBeNull();
 expect(invoke).toHaveBeenCalledTimes(1);
 action.destroy();
 expect(observers[3].disconnect).toHaveBeenCalledOnce();
});

it('keeps the reading position when an earlier picture resizes in a group spanning the viewport',()=>{
 const chat=document.createElement('div');
 chat.className='chat-log';
 const host=document.createElement('div');
 chat.append(host);
 document.body.append(chat);
 chat.scrollTop=600;
 invoke.mockResolvedValue('data:image/png;base64,AAAA');
 const action=answerHtml(host,renderAnswer('参考 [1]。',evidence,[],[],'inline').html);
 const group=host.querySelector('.inline-figures')!;
 const [above,visible]=group.querySelectorAll('img');
 above.getBoundingClientRect=()=>new DOMRect(0,-400,600,360);
 visible.getBoundingClientRect=()=>new DOMRect(0,-20,600,360);
 group.getBoundingClientRect=()=>new DOMRect(0,-400,600,500+group.querySelectorAll('[data-sizing]').length*120);
 above.dispatchEvent(new Event('load'));
 expect(chat.scrollTop).toBe(480);
 visible.dispatchEvent(new Event('load'));
 expect(chat.scrollTop).toBe(480);
 action.destroy();
});

it('lists the pictures of cited passages once, in citation order, with their source number',()=>{
 const result=renderAnswer('先看 [2]，再看 [1]，补充 [4]。',evidence);
 expect(result.figures.map(item=>[item.figure.id,item.number,item.index])).toEqual([['three',1,1],['one',2,0],['two',2,0],['four',2,3]]);
 expect(result.galleryFigures.map(item=>item.figure.id)).toEqual(['three','one','two','four']);
 expect(result.html).not.toContain('inline-figure');
});

it('ignores passages the answer does not cite, code spans and unknown labels',()=>{
 expect(renderAnswer('没有引用。',evidence).figures).toEqual([]);
 const result=renderAnswer('`[3]` 和 [9] 以及 [1]。\n\n```text\n[2]\n```',evidence);
 expect(result.figures.map(item=>item.figure.id)).toEqual(['one','two']);
});

it('keeps figures of passages cited before and after a tool call',()=>{
 const first='先查。';
 const result=renderAnswer(first+'发现 [2]。再看 [1]。',evidence,[{id:'search',query:'查询',source_count:2,answer_offset:first.length}]);
 expect(result.figures.map(item=>item.figure.id)).toEqual(['three','one','two']);
});

it('has nothing to show for evidence without figures',()=>{
 const plain:Candidate[]=[{...base}];
 expect(renderAnswer('依据 [1]。',plain).figures).toEqual([]);
});

it.each([true,false])('hides generated image names without losing citations or real captions (streaming: %s)',streaming=>{
 const hash='abcdef01'.repeat(8);
 const caption='图解：GPU 架构';
 const entry={...base,figures:[figure('snapshot',hash),figure('chart',caption)]};
 const answer=renderAnswer('发布会 [1]。\n\n',[entry],[],[],'inline',streaming);
 const container=document.createElement('div');
 container.innerHTML=answer.html;
 const pictures=container.querySelectorAll('.inline-figure');
 expect(pictures).toHaveLength(2);
 expect(pictures[0].querySelector('figcaption')).toBeNull();
 expect(pictures[0].querySelector('img')?.alt).toBe('图片');
 expect(pictures[0].querySelector('button')?.title).toContain('来源 1');
 expect(pictures[1].querySelector('.inline-figure-caption')?.textContent).toBe(caption);
 expect(pictures[1].querySelector('.inline-figure-meta')?.textContent).toBe('来源 1');
 expect(answer.sources).toHaveLength(1);
 expect(answer.figures[0].figure.caption).toBe(hash);
});

it('places cited figures inline after matching paragraphs in inline mode and keeps overflow in gallery',()=>{
 const numberedEvidence:Candidate[]=[
  {...base,id:1,path:'/library/arch.md',hash:'arch',figures:[figure('f1','Figure 1: Overview',1),figure('f2','Figure 2: Pipeline',2),figure('f3','Figure 3: Timing',3)]},
  {...base,id:2,path:'/library/chip.md',hash:'chip',figures:[figure('f4','图 4 引脚图',5)]},
 ];
 const result=renderAnswer('核心时序见 Figure 3 说明 [1]。\n\n引脚分布如 [2]。',numberedEvidence,[],[],'inline');
 const container=document.createElement('div');
 container.innerHTML=result.html;
 const inlineImages=[...container.querySelectorAll<HTMLImageElement>('img[data-figure-path]')].map(img=>img.dataset.figurePath);
 // First paragraph matches Figure 3 by number plus one more from [1] (cap 2/block); second places Figure 4 from [2].
 expect(inlineImages).toEqual(['/library/.sag-figures/f3.png','/library/.sag-figures/f1.png','/library/.sag-figures/f4.png']);
 // Remaining unplaced figure falls back to gallery so nothing is lost.
 expect(result.galleryFigures.map(item=>item.figure.id)).toEqual(['f2']);
});

it('distinguishes hyphenated figure numbers like Figure 15-1 vs Figure 15-2',()=>{
 const datasheet:Candidate[]=[
  {...base,id:1,path:'/library/pic.md',hash:'pic',figures:[
   figure('tx','FIGURE 15-1: EUSART TRANSMIT BLOCK DIAGRAM',169),
   figure('rx','FIGURE 15-2: EUSART RECEIVE BLOCK DIAGRAM',170),
  ]},
 ];
 const result=renderAnswer('接收框图见 Figure 15-2 [1]。\n\n发送框图见 Figure 15-1 [1]。',datasheet,[],[],'inline');
 const container=document.createElement('div');
 container.innerHTML=result.html;
 const inlineImages=[...container.querySelectorAll<HTMLImageElement>('img[data-figure-path]')].map(img=>img.dataset.figurePath);
 expect(inlineImages).toEqual(['/library/.sag-figures/rx.png','/library/.sag-figures/tx.png']);
});

it('places figures cited in tables right after the table and prevents pre-tool text from stealing named figures',()=>{
 const datasheet:Candidate[]=[
  {...base,id:1,path:'/library/pic.md',hash:'pic',figures:[
   figure('overview','Figure 1.2.3: Overview',1),
   figure('timing','Figure 15-5: Timing',5),
  ]},
 ];
 const intro='先查 [1]。';
 const body='| 模式 | 说明 |\n| --- | --- |\n| 异步 | 见 [1] |\n\n时序详见 Figure 15-5 [1]。';
 const result=renderAnswer(intro+body,datasheet,[{id:'search',query:'USART',source_count:1,answer_offset:intro.length}],[],'inline');
 // Figure 15-5 must be placed in the post-tool answer where it is explicitly named, not stolen by the pre-tool intro.
 expect(result.events[0].html).toContain('/library/.sag-figures/overview.png');
 expect(result.events[0].html).not.toContain('/library/.sag-figures/timing.png');
 expect(result.html).toContain('/library/.sag-figures/timing.png');
 // Table-only citation places the figure after the table, never inside it.
 const tableOnly=renderAnswer('| 项目 | 来源 |\n| --- | --- |\n| 概览 | [1] |',[{...base,id:1,figures:[figure('tbl','Figure 1.2.3: Overview',1)]}],[],[],'inline');
 const host=document.createElement('div');
 host.innerHTML=tableOnly.html;
 expect(host.querySelector('table .inline-figure')).toBeNull();
 expect(host.querySelector('.inline-figures img[data-figure-path="/library/.sag-figures/tbl.png"]')).not.toBeNull();
 expect(tableOnly.galleryFigures).toEqual([]);
});

it('prefers the cited source when multiple documents share a figure number and isolates nested list items',()=>{
 const multiDoc:Candidate[]=[
  {...base,id:1,path:'/library/a.md',hash:'a',figures:[figure('a1','Figure 1: Alpha')]},
  {...base,id:2,path:'/library/b.md',hash:'b',figures:[figure('b1','Figure 1: Beta')]},
 ];
 const disambiguated=renderAnswer('先看文档 A [1]。\n\n细节见 Figure 1 [2]。',multiDoc,[],[],'inline');
 const docHost=document.createElement('div');
 docHost.innerHTML=disambiguated.html;
 const placedImages=[...docHost.querySelectorAll<HTMLImageElement>('img[data-figure-path]')].map(img=>img.dataset.figurePath);
 expect(placedImages).toEqual(['/library/.sag-figures/a1.png','/library/.sag-figures/b1.png']);
 // Second paragraph explicitly naming Figure 1 with [2] gets b1, not a1.
 const secondParagraph=[...docHost.querySelectorAll('p')].find(p=>p.textContent?.includes('Figure 1'))!;
 expect(secondParagraph.nextElementSibling?.querySelector('img')?.getAttribute('data-figure-path')).toBe('/library/.sag-figures/b1.png');

 const nested=renderAnswer('列表如下：\n\n- 外层概述\n    - 子项详见 Figure 1 [2]\n- 其他 [1]',multiDoc,[],[],'inline');
 const listHost=document.createElement('div');
 listHost.innerHTML=nested.html;
 const outerLi=listHost.querySelector('ul > li')!;
 const nestedLi=listHost.querySelector('ul ul li')!;
 expect(nestedLi).not.toBeNull();
 expect(nestedLi.querySelector('img[data-figure-path="/library/.sag-figures/b1.png"]')).not.toBeNull();
 // Outer list item must not steal the child item's figure.
 expect(outerLi.querySelector(':scope > .inline-figures')).toBeNull();
});

it('defaults to inline figures and applies the gallery preference only after saving Chat settings',async()=>{
 const {default:App}=await import('../src/App.svelte');
 const conv={
  id:'c-fig',
  title:'电路结构',
  updated:1,
  deleted:false,
  messages:[{
   question:'画一下架构',
   answer:'架构见参考资料 [1]。',
   model:'test',
   evidence:[{...base,figures:[figure('arch','架构图',2)]}],
   scope:[],
   references:[],
   status:'complete',
   error:null,
   retrieval_question:'画一下架构',
  }],
 };
 invoke.mockImplementation(async(command)=>{
  if(command==='get_settings')return{
   language:'zh-CN',theme:'dark',start_page:'ask',editor_size:15,
   answer:{url:'https://example.com/v1',model:'test',models:['test'],has_key:false},
   jev:{url:'https://example.com/v1',model:'jev',models:[],has_key:false},
   retrieval:{candidate_k:50,seed_k:10,expansion_term_limit:20,max_hops:1,top_k:10,chunk_chars:2200},
  };
  if(command==='list_conversations')return[conv];
  if(command==='list_roots')return[{path:'/library',name:'Library',status:'ready',count:1,error:null}];
  if(command==='load_image')return'data:image/png;base64,iVBORw0KGgo=';
  return[];
 });
 const app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('.conversation-item')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.conversation-item')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.answer-text .inline-figure img')?.getAttribute('src')).toBe('data:image/png;base64,iVBORw0KGgo='));
 expect(document.querySelector('.figure-gallery')).toBeNull();
 expect(document.querySelector('.figure-mode-button')).toBeNull();
 document.querySelector<HTMLButtonElement>('.answer-text [data-figure-open]')!.click();await tick();
 await vi.waitFor(()=>expect(document.querySelector('.figure-viewer')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.figure-viewer [aria-label="关闭图片"]')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.figure-viewer')).toBeNull());

 async function chooseGallery(){
  document.querySelector<HTMLButtonElement>('.sidebar-settings')!.click();await tick();
  [...document.querySelectorAll<HTMLButtonElement>('.settings-nav button')].find(button=>button.textContent?.trim()==='问答设置')!.click();await tick();
  const control=document.querySelector<HTMLButtonElement>('[aria-label="插图显示"]')!;
  expect(control.textContent).toContain('内嵌');
  control.focus();
  control.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowDown',bubbles:true}));
  await vi.waitFor(()=>expect(document.querySelector('[role=option][data-value="gallery"]')).not.toBeNull());
  document.querySelector('[role=option][data-value="gallery"]')!.dispatchEvent(new PointerEvent('pointerup',{bubbles:true,pointerType:'mouse'}));
  await tick();
  expect(control.textContent).toContain('图库');
 }
 await chooseGallery();
 document.querySelector<HTMLButtonElement>('.settings-cancel')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.settings-window')).toBeNull());
 expect(localStorage.getItem('sag.answer.figureDisplay')).toBeNull();
 expect(document.querySelector('.answer-text .inline-figure')).not.toBeNull();

 await chooseGallery();
 document.querySelector<HTMLFormElement>('.settings-form')!.dispatchEvent(new SubmitEvent('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(document.querySelector('.figure-gallery')).not.toBeNull());
 expect(document.querySelector('.answer-text .inline-figure')).toBeNull();
 expect(localStorage.getItem('sag.answer.figureDisplay')).toBe('gallery');
 await unmount(app);
},15000);

it('places settled blocks inline live while streaming without partial-token mismatch or code-fence oscillation',()=>{
 const datasheet:Candidate[]=[
  {...base,id:1,path:'/library/pic.md',hash:'pic',figures:[
   figure('f1','FIGURE 1: PINOUT',1),
   figure('f15_1','FIGURE 15-1: EUSART TRANSMIT BLOCK DIAGRAM',169),
   figure('f15_2','FIGURE 15-2: EUSART RECEIVE BLOCK DIAGRAM',170),
  ]},
  {...base,id:2,path:'/library/arch.md',hash:'arch',figures:[figure('arch','Figure 2: Overview',2)]},
 ];
 // Unclosed active paragraph mentioning partial "Figure 1" must NOT match Figure 1 prematurely.
 const active=renderAnswer('接收框图见 [1] 中的 Figure 1',datasheet,[],[],'inline',true);
 expect(active.html).not.toContain('inline-figure');
 expect(active.galleryFigures.map(item=>item.figure.id)).toEqual(['f1','f15_1','f15_2']);

 // Once paragraph 1 settles, Figure 15-2 renders inline while other numbered figures from [1] stay in the gallery.
 const settledPara1=renderAnswer('接收框图见 [1] 中的 Figure 15-2。\n\n发送框图正在输出',datasheet,[],[],'inline',true);
 expect(settledPara1.html).toContain('data-figure-id="f15_2"');
 expect(settledPara1.html).not.toContain('data-figure-id="f15_1"');
 expect(settledPara1.galleryFigures.map(item=>item.figure.id)).toEqual(['f1','f15_1']);

 // A settled single-figure paragraph followed by a streaming fenced code block stays settled (never oscillates back).
 const beforeFence=renderAnswer('整体架构见 [2]。\n\n```ts\nconst x = 1',datasheet,[],[],'inline',true);
 expect(beforeFence.html).toContain('data-figure-id="arch"');
 expect(beforeFence.galleryFigures).toEqual([]);

 // In a streaming bullet list, completed items settle inline while the trailing active item waits.
 const listStream=renderAnswer('- 第一项见 [2]\n- 第二项见 [1]',datasheet,[],[],'inline',true);
 expect(listStream.html).toContain('data-figure-id="arch"');
 expect(listStream.html).not.toContain('data-figure-id="f1"');
 expect(listStream.galleryFigures.map(item=>item.figure.id)).toEqual(['f1','f15_1','f15_2']);
});

it('streams inline figures on settled blocks and keeps gallery and inline DOM nodes flicker-free across fresh text and snapshot rename',async()=>{
 localStorage.setItem('sag.answer.figureDisplay','inline');
 const {default:App}=await import('../src/App.svelte');
 let resolveQuery!:(value:any)=>void;
 let activeQueryId='';
 const liveEvidence:Candidate[]=[{
  ...base,
  figures:[
   figure('f15_1','FIGURE 15-1: TX DIAGRAM',169),
   figure('f15_2','FIGURE 15-2: RX DIAGRAM',170),
  ],
 }];
 const snapshotEvidence:Candidate[]=[{
  ...base,
  figures:[
   {id:'f15_1',path:'/data/figures/snap-f15_1.png',caption:'FIGURE 15-1: TX DIAGRAM',page:169},
   {id:'f15_2',path:'/data/figures/snap-f15_2.png',caption:'FIGURE 15-2: RX DIAGRAM',page:170},
  ],
 }];
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return{theme:'dark',start_page:'ask',editor_size:15,answer:{model:'test',models:['test'],has_key:true}};
  if(command==='list_conversations')return[];
  if(command==='list_roots')return[{path:'/library',name:'Library',status:'ready',count:1,error:null}];
  if(command==='load_image')return`data:image/png;base64,${args.path.includes('f15_2')?'RX':'TX'}`;
  if(command==='run_query'){
   activeQueryId=args.query.id;
   return new Promise(resolve=>{resolveQuery=resolve;});
  }
  return[];
 });
 const app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector<HTMLTextAreaElement>('[aria-label="向你的文件提问"]')).not.toBeNull());
 const textarea=document.querySelector<HTMLTextAreaElement>('[aria-label="向你的文件提问"]')!;
 textarea.value='解释收发框图';textarea.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 document.querySelector<HTMLFormElement>('form.composer')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(activeQueryId).not.toBe(''));
 const emitProgress=listeners.get('query-progress')!;
 expect(emitProgress).toBeTypeOf('function');

 // Tool finishes and streams evidence with figures; paragraph 1 starts streaming.
 emitProgress({payload:{id:activeQueryId,stage:'MCP 调用完成',delta:null,count:1,evidence:liveEvidence}});
 emitProgress({payload:{id:activeQueryId,stage:'正在生成回答',delta:'接收框图见 Figure 15-2 [1]',count:0}});
 await tick();

 // While paragraph 1 is still active: figures appear live in gallery and pre-warm cache.
 await vi.waitFor(()=>expect(document.querySelectorAll('.figure-gallery img')).toHaveLength(2));
 await vi.waitFor(()=>expect(document.querySelectorAll('.figure-gallery img')[0]?.getAttribute('src')).toBe('data:image/png;base64,TX'));
 await vi.waitFor(()=>expect(document.querySelectorAll('.figure-gallery img')[1]?.getAttribute('src')).toBe('data:image/png;base64,RX'));
 expect(document.querySelector('.answer-text .inline-figure')).toBeNull();
 const galleryTxImgBefore=document.querySelectorAll<HTMLImageElement>('.figure-gallery img')[0];

 // Fresh text tokens arriving in paragraph 1 must NOT recreate or flicker gallery images.
 emitProgress({payload:{id:activeQueryId,stage:'正在生成回答',delta:'，采用双缓冲结构',count:0}});
 await tick();
 expect(document.querySelectorAll<HTMLImageElement>('.figure-gallery img')[0]).toBe(galleryTxImgBefore);
 expect(galleryTxImgBefore.getAttribute('src')).toBe('data:image/png;base64,TX');

 // Paragraph 1 settles (\n\n + start of paragraph 2): Figure 15-2 promotes inline immediately on frame 0 from cache,
 // while Figure 15-1 stays mounted in the gallery as the exact same DOM node.
 emitProgress({payload:{id:activeQueryId,stage:'正在生成回答',delta:'。\n\n发送框图见 ',count:0}});
 await tick();
 const inlineRxImg=document.querySelector<HTMLImageElement>('.answer-text .inline-figure img[data-figure-id="f15_2"]')!;
 expect(inlineRxImg).not.toBeNull();
 expect(inlineRxImg.getAttribute('src')).toBe('data:image/png;base64,RX');
 expect(document.querySelectorAll('.figure-gallery img')).toHaveLength(1);
 expect(document.querySelector<HTMLImageElement>('.figure-gallery img')).toBe(galleryTxImgBefore);

 // More fresh text streaming into paragraph 2 must preserve the already-mounted inline image DOM node without flicker.
 emitProgress({payload:{id:activeQueryId,stage:'正在生成回答',delta:'Figure 15-1 [1]。',count:0}});
 await tick();
 expect(document.querySelector<HTMLImageElement>('.answer-text .inline-figure img[data-figure-id="f15_2"]')).toBe(inlineRxImg);
 expect(inlineRxImg.getAttribute('src')).toBe('data:image/png;base64,RX');
 expect(invoke.mock.calls.filter(([cmd])=>cmd==='load_image')).toHaveLength(2);

 // Completion returns snapshot paths; existing inline image updates path in place without recreating DOM or re-fetching.
 const finalAnswer='接收框图见 Figure 15-2 [1]，采用双缓冲结构。\n\n发送框图见 Figure 15-1 [1]。';
 resolveQuery({
  terms:['框图'],
  elapsed_ms:100,
  results:snapshotEvidence,
  trace:[],
  conversation:{
   id:activeQueryId,
   title:'解释收发框图',
   updated:2,
   deleted:false,
   messages:[{
    question:'解释收发框图',
    answer:finalAnswer,
    model:'test',
    evidence:snapshotEvidence,
    scope:[],
    references:[],
    status:'complete',
    error:null,
    retrieval_question:'解释收发框图',
   }],
  },
 });
 await vi.waitFor(()=>expect(document.querySelectorAll('.answer-text .inline-figure img')).toHaveLength(2));
 const finalRxImg=document.querySelector<HTMLImageElement>('.answer-text .inline-figure img[data-figure-id="f15_2"]')!;
 const finalTxImg=document.querySelector<HTMLImageElement>('.answer-text .inline-figure img[data-figure-id="f15_1"]')!;
 expect(finalRxImg).toBe(inlineRxImg);
 expect(finalRxImg.dataset.figurePath).toBe('/data/figures/snap-f15_2.png');
 expect(finalRxImg.getAttribute('src')).toBe('data:image/png;base64,RX');
 expect(finalTxImg.dataset.figurePath).toBe('/data/figures/snap-f15_1.png');
 expect(finalTxImg.getAttribute('src')).toBe('data:image/png;base64,TX');
 expect(document.querySelector('.figure-gallery')).toBeNull();
 expect(invoke.mock.calls.filter(([cmd])=>cmd==='load_image')).toHaveLength(2);
 await unmount(app);
},15000);

it('keeps live gallery images flicker-free across fresh text tokens and snapshot rename in gallery mode',async()=>{
 localStorage.setItem('sag.answer.figureDisplay','gallery');
 const {default:App}=await import('../src/App.svelte');
 let resolveQuery!:(value:any)=>void;
 let activeQueryId='';
 const liveEvidence:Candidate[]=[{...base,figures:[figure('g1','图 1 架构',1)]}];
 const snapshotEvidence:Candidate[]=[{...base,figures:[{id:'g1',path:'/data/figures/snap-g1.png',caption:'图 1 架构',page:1}]}];
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_settings')return{theme:'dark',start_page:'ask',editor_size:15,answer:{model:'test',models:['test'],has_key:true}};
  if(command==='list_conversations')return[];
  if(command==='list_roots')return[{path:'/library',name:'Library',status:'ready',count:1,error:null}];
  if(command==='load_image')return'data:image/png;base64,GALLERY';
  if(command==='run_query'){
   activeQueryId=args.query.id;
   return new Promise(resolve=>{resolveQuery=resolve;});
  }
  return[];
 });
 const app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector<HTMLTextAreaElement>('[aria-label="向你的文件提问"]')).not.toBeNull());
 const textarea=document.querySelector<HTMLTextAreaElement>('[aria-label="向你的文件提问"]')!;
 textarea.value='解释架构';textarea.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 document.querySelector<HTMLFormElement>('form.composer')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(activeQueryId).not.toBe(''));
 const emitProgress=listeners.get('query-progress')!;
 emitProgress({payload:{id:activeQueryId,stage:'MCP 调用完成',delta:null,count:1,evidence:liveEvidence}});
 emitProgress({payload:{id:activeQueryId,stage:'正在生成回答',delta:'架构见 [1]',count:0}});
 await tick();
 await vi.waitFor(()=>expect(document.querySelector('.figure-gallery img')?.getAttribute('src')).toBe('data:image/png;base64,GALLERY'));
 const imgBefore=document.querySelector<HTMLImageElement>('.figure-gallery img')!;

 // Subsequent streamed paragraphs must not recreate or reset the gallery img.
 emitProgress({payload:{id:activeQueryId,stage:'正在生成回答',delta:'。\n\n继续补充更多说明内容。',count:0}});
 await tick();
 expect(document.querySelector('.answer-text .inline-figure')).toBeNull();
 expect(document.querySelector<HTMLImageElement>('.figure-gallery img')).toBe(imgBefore);
 expect(imgBefore.getAttribute('src')).toBe('data:image/png;base64,GALLERY');

 // Completion with snapshot path keeps the exact same gallery img and does not re-fetch.
 resolveQuery({
  terms:['架构'],
  elapsed_ms:80,
  results:snapshotEvidence,
  trace:[],
  conversation:{
   id:activeQueryId,
   title:'解释架构',
   updated:2,
   deleted:false,
   messages:[{
    question:'解释架构',
    answer:'架构见 [1]。\n\n继续补充更多说明内容。',
    model:'test',
    evidence:snapshotEvidence,
    scope:[],
    references:[],
    status:'complete',
    error:null,
    retrieval_question:'解释架构',
   }],
  },
 });
 await vi.waitFor(()=>expect(document.querySelector('.answer-context')).not.toBeNull());
 expect(document.querySelector<HTMLImageElement>('.figure-gallery img')).toBe(imgBefore);
 expect(imgBefore.getAttribute('src')).toBe('data:image/png;base64,GALLERY');
 expect(invoke.mock.calls.filter(([cmd])=>cmd==='load_image')).toHaveLength(1);
 await unmount(app);
},15000);
