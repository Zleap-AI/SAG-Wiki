// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import {renderAnswer} from '../src/lib/markdown';
import {clearFigureCache} from '../src/lib/figures';
import type {Candidate,FigureRef} from '../src/lib/types';

const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async()=>()=>{})}));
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

beforeEach(()=>{clearFigureCache();localStorage.removeItem('sag.answer.figureDisplay');localStorage.setItem('sag.onboarding.seen','1');});
afterEach(()=>{document.body.innerHTML='';localStorage.removeItem('sag.answer.figureDisplay');vi.clearAllMocks();});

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

it('lets the user switch between gallery and inline figure display in the Ask composer and opens lightbox',async()=>{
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
  if(command==='get_settings')return{theme:'dark',start_page:'ask',editor_size:15,answer:{model:'test',models:['test']}};
  if(command==='list_conversations')return[conv];
  if(command==='list_roots')return[{path:'/library',name:'Library',status:'ready',count:1,error:null}];
  if(command==='load_image')return'data:image/png;base64,iVBORw0KGgo=';
  return[];
 });
 const app=mount(App,{target:document.body});
 await vi.waitFor(()=>expect(document.querySelector('.conversation-item')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.conversation-item')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.figure-gallery')).not.toBeNull());
 // Default mode is gallery: no inline figure yet.
 expect(document.querySelector('.answer-text .inline-figure')).toBeNull();
 const toggle=document.querySelector<HTMLButtonElement>('.figure-mode-button')!;
 expect(toggle.getAttribute('aria-pressed')).toBe('false');
 toggle.click();await tick();
 expect(localStorage.getItem('sag.answer.figureDisplay')).toBe('inline');
 expect(toggle.getAttribute('aria-pressed')).toBe('true');
 await vi.waitFor(()=>expect(document.querySelector('.answer-text .inline-figure img')?.getAttribute('src')).toBe('data:image/png;base64,iVBORw0KGgo='));
 // All cited figures were placed inline, so no redundant gallery below.
 expect(document.querySelector('.figure-gallery')).toBeNull();
 // Clicking the inline figure opens upstream's FigureViewer lightbox.
 document.querySelector<HTMLButtonElement>('.answer-text [data-figure-open]')!.click();await tick();
 await vi.waitFor(()=>expect(document.querySelector('.figure-viewer')).not.toBeNull());
 await unmount(app);
},15000);
