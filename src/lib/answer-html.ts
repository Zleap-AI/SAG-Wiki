import morphdom from 'morphdom';
import {get} from 'svelte/store';
import {loadFigure} from './figures';
import {t} from './i18n';

/** Update sanitized answer HTML without replacing unchanged paragraphs or code blocks. */
export function answerHtml(node:HTMLElement,html:string){
 let current:string|undefined,disposed=false;
 const hydrate=()=>{
  for(const image of node.querySelectorAll<HTMLImageElement>('img[data-figure-path]')){
   const path=image.dataset.figurePath!;
   if(image.dataset.loadedPath===path&&(image.getAttribute('src')||image.dataset.failed))continue;
   image.dataset.loadedPath=path;
   image.removeAttribute('data-failed');
   void loadFigure(path).then(url=>{
    if(!disposed&&node.contains(image)&&image.dataset.figurePath===path)image.src=url;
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
  morphdom(node,target,{
   childrenOnly:true,
   onBeforeElUpdated:(from,to)=>{
    if(from instanceof HTMLImageElement&&to instanceof HTMLImageElement&&from.dataset.figurePath&&from.dataset.figurePath===to.dataset.figurePath){
     if(from.getAttribute('src'))to.setAttribute('src',from.getAttribute('src')!);
     if(from.dataset.loadedPath)to.dataset.loadedPath=from.dataset.loadedPath;
     if(from.dataset.failed)to.dataset.failed=from.dataset.failed;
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
