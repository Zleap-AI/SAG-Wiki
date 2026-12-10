import morphdom from 'morphdom';
import {get} from 'svelte/store';
import {cachedFigureUrl,loadFigure} from './figures';
import {t} from './i18n';

/** Update sanitized answer HTML without replacing unchanged paragraphs, code blocks, or loaded figures. */
export function answerHtml(node:HTMLElement,html:string){
 let current:string|undefined,disposed=false;
 const prefillCached=(root:ParentNode)=>{
  for(const image of root.querySelectorAll<HTMLImageElement>('img[data-figure-path]')){
   const path=image.dataset.figurePath!;
   const ready=cachedFigureUrl(path);
   if(ready!==undefined){
    image.setAttribute('src',ready);
    image.dataset.loadedPath=path;
   }
  }
 };
 const hydrate=()=>{
  for(const image of node.querySelectorAll<HTMLImageElement>('img[data-figure-path]')){
   const path=image.dataset.figurePath!;
   const figureId=image.dataset.figureId||'';
   if(image.dataset.loadedPath===path)continue;
   image.dataset.loadedPath=path;
   image.removeAttribute('data-failed');
   const ready=cachedFigureUrl(path);
   if(ready!==undefined){
    if(image.getAttribute('src')!==ready)image.src=ready;
    continue;
   }
   void loadFigure(path).then(url=>{
    if(disposed||!node.contains(image))return;
    if(image.dataset.figurePath===path||(figureId&&image.dataset.figureId===figureId)){
     if(image.getAttribute('src')!==url)image.src=url;
     image.dataset.loadedPath=image.dataset.figurePath!;
    }
   }).catch(()=>{
    if(disposed||!node.contains(image)||image.dataset.figurePath!==path)return;
    image.removeAttribute('src');
    image.dataset.failed='1';
    image.alt=get(t)('图片不可用');
   });
  }
 };
 const update=(next:string)=>{
  if(next===current)return;
  const target=document.createElement('div');
  target.innerHTML=next;
  prefillCached(target);
  morphdom(node,target,{
   childrenOnly:true,
   getNodeKey:el=>el instanceof HTMLElement?(el.dataset.figureKey||el.id||undefined):undefined,
   onBeforeElUpdated:(from,to)=>{
    if(from instanceof HTMLImageElement&&to instanceof HTMLImageElement&&from.dataset.figurePath){
     const samePath=from.dataset.figurePath===to.dataset.figurePath;
     const sameId=Boolean(from.dataset.figureId&&from.dataset.figureId===to.dataset.figureId);
     if(samePath||sameId){
      const fromSrc=from.getAttribute('src');
      if(fromSrc&&!to.getAttribute('src'))to.setAttribute('src',fromSrc);
      if(to.getAttribute('src')&&to.dataset.figurePath){
       to.dataset.loadedPath=to.dataset.figurePath;
      }else if(samePath){
       if(from.dataset.loadedPath)to.dataset.loadedPath=from.dataset.loadedPath;
       if(from.dataset.failed)to.dataset.failed=from.dataset.failed;
      }
      // Live -> snapshot path rename with identical data URL: update metadata in place without rewriting src.
      if(!samePath&&fromSrc&&fromSrc===to.getAttribute('src')){
       from.dataset.figurePath=to.dataset.figurePath!;
       from.dataset.loadedPath=to.dataset.figurePath!;
       if(from.alt!==to.alt)from.alt=to.alt;
       return false;
      }
     }
    }
    return !from.isEqualNode(to);
   },
  });
  current=next;
  hydrate();
 };
 update(html);
 return {update,destroy(){disposed=true;}};
}
