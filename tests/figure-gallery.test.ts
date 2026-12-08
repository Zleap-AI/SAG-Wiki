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
