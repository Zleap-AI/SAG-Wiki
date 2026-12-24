// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import FigureGallery from '../src/components/FigureGallery.svelte';
import {clearFigureCache} from '../src/lib/figures';
import type {AnswerFigure} from '../src/lib/types';

const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
let app:ReturnType<typeof mount>;
const items=(count:number):AnswerFigure[]=>Array.from({length:count},(_,i)=>({figure:{id:`f${i}`,path:`/kb/figs/f${i}.png`,caption:`图 ${i+1}`,page:i===0?3:null},number:i<2?1:2,index:i+10}));
const thumbs=()=>[...document.querySelectorAll<HTMLButtonElement>('.figure-thumb')];

type Callback=(entries:{isIntersecting:boolean;target?:Element}[])=>void;
// Thumbnails wait for the viewport in the app; most tests want them loaded straight away.
class Immediate{callback:Callback;constructor(callback:Callback){this.callback=callback}observe(target:Element){this.callback([{isIntersecting:true,target}])}disconnect(){}}

beforeEach(()=>{
 vi.stubGlobal('IntersectionObserver',Immediate);
 clearFigureCache();
 invoke.mockImplementation(async(command:string,args?:{path:string})=>command==='load_image'?`data:image/png;base64,${btoa(args!.path)}`:null);
});
afterEach(async()=>{await unmount(app);document.body.innerHTML='';vi.clearAllMocks();vi.unstubAllGlobals()});

it('shows captions, source numbers and pages, and loads each picture once',async()=>{
 app=mount(FigureGallery,{target:document.body,props:{figures:items(3)}});
 await vi.waitFor(()=>expect(document.querySelectorAll('.figure-thumb img[src]')).toHaveLength(3));
 expect(document.querySelector('.figure-gallery-title')?.textContent).toContain('相关图片');
 expect(thumbs().map(button=>button.querySelector('.figure-caption')?.textContent)).toEqual(['图 1','图 2','图 3']);
 expect(thumbs()[0].querySelector('.figure-meta')?.textContent).toBe('来源 1 · 第 3 页');
 expect(thumbs()[2].querySelector('.figure-meta')?.textContent).toBe('来源 2');
 expect(invoke.mock.calls.filter(([command])=>command==='load_image')).toHaveLength(3);
});

it('omits hash filenames from thumbnails and the viewer, retaining source and page',async()=>{
 const figures=items(2);
 const hash='0123ABCD'.repeat(8);
 figures[0].figure.caption=hash+'.png';
 figures[1].figure.caption='校验值 '+hash;
 app=mount(FigureGallery,{target:document.body,props:{figures}});
 await tick();
 expect(thumbs()[0].querySelector('.figure-caption')).toBeNull();
 expect(thumbs()[0].title).toBe('图片');
 expect(thumbs()[1].title).toBe('校验值 '+hash);
 thumbs()[0].click();await tick();
 const heading=document.querySelector('.figure-viewer-heading');
 expect(heading?.querySelector('strong')?.textContent).toBe('图片');
 expect(heading?.textContent).toContain('来源 1 · 第 3 页');
});

it('shows the first six pictures and the rest on request',async()=>{
 app=mount(FigureGallery,{target:document.body,props:{figures:items(8)}});
 await tick();
 expect(thumbs()).toHaveLength(6);
 const more=document.querySelector<HTMLButtonElement>('.figure-more')!;
 expect(more.textContent).toBe('显示全部 8 张');
 more.click();await tick();
 expect(thumbs()).toHaveLength(8);
 expect(document.querySelector('.figure-more')?.textContent).toBe('收起图片');
});

it('opens a viewer that pages through the pictures and jumps to the cited source',async()=>{
 const onOpenSource=vi.fn();
 app=mount(FigureGallery,{target:document.body,props:{figures:items(3),onOpenSource}});
 await tick();
 thumbs()[0].click();await tick();
 const viewer=()=>document.querySelector('.figure-viewer')!;
 await vi.waitFor(()=>expect(viewer().querySelector('.figure-viewer-stage img')?.getAttribute('src')).toContain('data:image/png'));
 expect(viewer().querySelector('.figure-viewer-heading strong')?.textContent).toBe('图 1');
 expect(viewer().querySelector<HTMLButtonElement>('[aria-label="上一张"]')!.disabled).toBe(true);
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight'}));await tick();
 expect(viewer().querySelector('.figure-viewer-heading strong')?.textContent).toBe('图 2');
 expect(viewer().textContent).toContain('2 / 3');
 viewer().querySelector<HTMLButtonElement>('.figure-viewer-top .open-original')!.click();
 expect(invoke).toHaveBeenCalledWith('open_source_file',{path:'/kb/figs/f1.png'});
 viewer().querySelector<HTMLButtonElement>('.figure-viewer-source')!.click();await tick();
 expect(onOpenSource).toHaveBeenCalledWith(11);
 await vi.waitFor(()=>expect(document.querySelector('.figure-viewer')).toBeNull());
});

it('keeps compact lists terse: no title, no show-all, no source jump',async()=>{
 app=mount(FigureGallery,{target:document.body,props:{figures:items(8).map(item=>({...item,number:0,index:-1})),compact:true}});
 await tick();
 expect(document.querySelector('.figure-gallery-title')).toBeNull();
 expect(thumbs()).toHaveLength(8);
 expect(document.querySelector('.figure-more')).toBeNull();
 expect(thumbs()[0].querySelector('.figure-meta')?.textContent).toBe('第 3 页');
 expect(thumbs()[1].querySelector('.figure-meta')).toBeNull();
 thumbs()[0].click();await tick();
 expect(document.querySelector('.figure-viewer')).not.toBeNull();
 expect(document.querySelector('.figure-viewer-source')).toBeNull();
});

it('marks pictures that cannot be read instead of leaving a broken image',async()=>{
 invoke.mockRejectedValue('图片不可用：x');
 app=mount(FigureGallery,{target:document.body,props:{figures:items(1)}});
 await vi.waitFor(()=>expect(document.querySelector('.figure-thumb img[data-failed]')).not.toBeNull());
 const image=document.querySelector('.figure-thumb img')!;
 expect(image.getAttribute('alt')).toBe('图片不可用');
 expect(image.hasAttribute('src')).toBe(false);
});

it('waits until a thumbnail approaches the viewport before reading the file',async()=>{
 const observers:{callback:Callback}[]=[];
 vi.stubGlobal('IntersectionObserver',class{callback:Callback;constructor(callback:Callback){this.callback=callback;observers.push(this)}observe(){}disconnect(){}});
 app=mount(FigureGallery,{target:document.body,props:{figures:items(1)}});
 await tick();
 expect(invoke).not.toHaveBeenCalled();
 observers[0].callback([{isIntersecting:true}]);
 await vi.waitFor(()=>expect(document.querySelector('.figure-thumb img[src]')).not.toBeNull());
 expect(invoke).toHaveBeenCalledTimes(1);
});

it('只在初始大小横向拖动切图，放大后拖动平移，换图重置缩放',async()=>{
 app=mount(FigureGallery,{target:document.body,props:{figures:items(3)}});
 await tick();thumbs()[1].click();
 await tick();
 const stage=document.querySelector<HTMLElement>('.figure-viewer-stage')!;
 const image=()=>stage.querySelector('img');
 async function ready(caption:string){
  await vi.waitFor(()=>expect(image()?.alt).toBe(caption));
  Object.defineProperties(image()!,{offsetWidth:{value:600,configurable:true},offsetHeight:{value:400,configurable:true}});
 }
 await ready('图 2');
 vi.stubGlobal('devicePixelRatio',2);
 Object.defineProperty(image()!,'naturalWidth',{value:2400});
 const sampling=()=>image()!.style.imageRendering;
 stage.setPointerCapture=vi.fn();
 const wheel=async(deltaY:number)=>{
  const event=new WheelEvent('wheel',{deltaY,cancelable:true});
  // happy-dom's WheelEvent does not inherit MouseEvent coordinates.
  Object.defineProperties(event,{clientX:{value:0},clientY:{value:0}});
  stage.dispatchEvent(event);await tick();expect(event.defaultPrevented).toBe(true);
 };
 const drag=async(dx:number,dy=0,end='pointerup')=>{
  for(const type of ['pointerdown','pointermove',end]){
   stage.dispatchEvent(new PointerEvent(type,{pointerId:1,button:0,clientX:type==='pointerdown'?0:dx,clientY:type==='pointerdown'?0:dy}));
   await tick();
  }
 };
 await drag(-20);await drag(-70,120);await drag(80,0,'pointercancel');
 expect(image()?.alt).toBe('图 2');
 await wheel(-200);
 expect(image()?.style.width).toBe('895px');
 expect(sampling()).toBe('');
 await wheel(-300);
 expect(image()?.style.width).toBe('1631px');
 expect(image()?.style.transform).not.toContain('scale');
 expect(sampling()).toBe('pixelated');
 vi.stubGlobal('devicePixelRatio',1);
 window.dispatchEvent(new Event('resize'));
 expect(sampling()).toBe('');
 vi.stubGlobal('devicePixelRatio',2);
 window.dispatchEvent(new Event('resize'));
 expect(sampling()).toBe('pixelated');
 await drag(-100,60);
 expect(image()?.alt).toBe('图 2');
 expect(image()?.style.transform).toMatch(/^translate3d\(-100px,\s*60px,\s*0(?:px)?\)$/);
 expect(image()?.style.width).toBe('1631px');
 image()!.dispatchEvent(new MouseEvent('dblclick',{bubbles:true}));
 expect(image()?.style.transform).toBe('');
 expect(image()?.style.width).toBe('');
 expect(sampling()).toBe('');
 await wheel(-500);expect(sampling()).toBe('pixelated');
 await wheel(300);expect(sampling()).toBe('');
 await wheel(700);
 expect(image()?.style.transform).toBe('');
 await drag(-80);await ready('图 3');
 await drag(-80);expect(image()?.alt).toBe('图 3');
 await drag(80);await ready('图 2');
 await wheel(-600);
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowLeft'}));
 await ready('图 1');expect(image()?.style.transform).toBe('');expect(sampling()).toBe('');
});

it('切图前保留当前图片，复用已解码的相邻图片，忽略较晚完成的旧请求',async()=>{
 let resolveSecond!:()=>void;
 const second=new Promise<void>(resolve=>resolveSecond=resolve);
 const decode=vi.spyOn(HTMLImageElement.prototype,'decode').mockImplementation(function(this:HTMLImageElement){
  return this.src.endsWith(btoa('/kb/figs/f1.png'))?second:Promise.resolve();
 });
 try{
  app=mount(FigureGallery,{target:document.body,props:{figures:items(4)}});
  await tick();thumbs()[0].click();
  const picture=()=>document.querySelector<HTMLImageElement>('.figure-viewer-stage img');
  await vi.waitFor(()=>expect(picture()?.alt).toBe('图 1'));
  const first=picture();
  await vi.waitFor(()=>expect(decode).toHaveBeenCalledTimes(2));
  const step=async(key:string)=>{window.dispatchEvent(new KeyboardEvent('keydown',{key}));await tick()};
  await step('ArrowRight');expect(picture()).toBe(first);
  await step('ArrowLeft');await tick();expect(picture()).toBe(first);
  expect(decode).toHaveBeenCalledTimes(2);
  await step('ArrowRight');await step('ArrowRight');
  await vi.waitFor(()=>expect(picture()?.alt).toBe('图 3'));
  resolveSecond();await tick();await tick();
  expect(picture()?.alt).toBe('图 3');
 }finally{decode.mockRestore()}
});

it('左右拖动时相邻图片跟随移动，短拖回弹，松开后完成切换',async()=>{
 app=mount(FigureGallery,{target:document.body,props:{figures:items(3)}});
 await tick();thumbs()[1].click();await tick();
 const stage=document.querySelector<HTMLElement>('.figure-viewer-stage')!;
 const track=stage.querySelector<HTMLElement>('.picture-track')!;
 const current=()=>track.querySelector<HTMLImageElement>('.picture:not([aria-hidden]) img')?.alt;
 stage.setPointerCapture=vi.fn();
 Object.defineProperty(stage,'clientWidth',{value:900});
 const pointer=(type:string,clientX:number)=>stage.dispatchEvent(new PointerEvent(type,{pointerId:2,clientX,button:0}));
 await vi.waitFor(()=>expect(track.querySelectorAll('img')).toHaveLength(3));
 for(const dx of [30,-250]){
  pointer('pointerdown',300);pointer('pointermove',300+dx);
  expect(track.style.transform).toContain(dx+'px');
  expect(current()).toBe('图 2');
  pointer('pointerup',300+dx);
  await vi.waitFor(()=>{
   expect(track.style.transform).toBe('');
   expect(current()).toBe(dx>0?'图 2':'图 3');
  });
 }
});

it('不等待回弹即可反向拖动，切图动画中可立即放大新图',async()=>{
 app=mount(FigureGallery,{target:document.body,props:{figures:items(3)}});
 await tick();thumbs()[1].click();await tick();
 const stage=document.querySelector<HTMLElement>('.figure-viewer-stage')!;
 const track=stage.querySelector<HTMLElement>('.picture-track')!;
 stage.setPointerCapture=vi.fn();
 Object.defineProperty(stage,'clientWidth',{value:900});
 const pointer=(type:string,clientX:number)=>stage.dispatchEvent(new PointerEvent(type,{pointerId:1,clientX,button:0}));
 await vi.waitFor(()=>expect(track.querySelectorAll('img')).toHaveLength(3));
 const next=track.querySelector<HTMLImageElement>('.following img')!;
 Object.defineProperties(next,{offsetWidth:{value:600},offsetHeight:{value:400}});
 pointer('pointerdown',300);pointer('pointermove',330);pointer('pointerup',330);
 pointer('pointerdown',330);pointer('pointermove',210);
 expect(track.style.transform).toContain('-120px');
 pointer('pointerup',210);await tick();await tick();
 const wheel=new WheelEvent('wheel',{deltaY:-300,cancelable:true});
 Object.defineProperties(wheel,{clientX:{value:0},clientY:{value:0}});
 stage.dispatchEvent(wheel);
 expect(track.querySelector('.picture:not([aria-hidden]) img')).toBe(next);
 expect(next.style.width).toBe('1093px');
 expect(track.style.transform).toBe('');
});
