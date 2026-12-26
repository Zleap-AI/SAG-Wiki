import morphdom from 'morphdom';
import {get} from 'svelte/store';
import {lazyFigure} from './figures';
import {t} from './i18n';

/** Update sanitized answer HTML without replacing unchanged paragraphs, code blocks, or loaded figures. */
export function answerHtml(node:HTMLElement,html:string){
 let current:string|undefined;
 const figures=new Map<HTMLImageElement,ReturnType<typeof lazyFigure>>();
 const update=(next:string)=>{
  if(next===current)return;
  const target=document.createElement('div');
  target.innerHTML=next;
  morphdom(node,target,{
   childrenOnly:true,
   getNodeKey:el=>el instanceof HTMLElement?(el.dataset.figureKey||el.id||undefined):undefined,
   onNodeAdded:el=>{
    if(el instanceof HTMLImageElement&&el.dataset.figurePath){
     // Reserve space until the image has dimensions. When scrolling up, keep the
     // text below an offscreen image in place, accounting for native scroll anchoring.
     const chat=el.closest('.chat-log');
     const group=el.closest('.inline-figures');
     if(chat&&group){
      el.dataset.sizing='1';
      el.onload=el.onerror=()=>{
       el.onload=el.onerror=null;
       const above=el.getBoundingClientRect().bottom<=chat.getBoundingClientRect().top;
       const bottom=above?group.getBoundingClientRect().bottom:0;
       delete el.dataset.sizing;
       if(above){
        const shift=group.getBoundingClientRect().bottom-bottom;
        if(shift)chat.scrollTop+=shift;
       }
      };
     }
     figures.set(el,lazyFigure(el,{path:el.dataset.figurePath,id:el.dataset.figureId,failed:get(t)('图片不可用')}));
    }
   },
   onNodeDiscarded:el=>{
    if(el instanceof HTMLImageElement){
     figures.get(el)?.destroy();
     figures.delete(el);
    }
   },
   onBeforeElUpdated:(from,to)=>{
    // Keep the live image and its decoded source. Streaming text never needs a copy of the data URL.
    if(from instanceof HTMLImageElement&&to instanceof HTMLImageElement&&to.dataset.figurePath){
     const figure=figures.get(from);
     if(figure){
      if(from.dataset.figurePath!==to.dataset.figurePath){
       from.dataset.figurePath=to.dataset.figurePath;
       figure.update({path:to.dataset.figurePath,id:to.dataset.figureId,failed:get(t)('图片不可用')});
      }
      if(!from.dataset.failed&&from.alt!==to.alt)from.alt=to.alt;
      return false;
     }
    }
    return !from.isEqualNode(to);
   },
  });
  current=next;
 };
 update(html);
 return {update,destroy(){for(const figure of figures.values())figure.destroy();figures.clear()}};
}
