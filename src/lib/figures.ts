import {api} from './api';
import type {Candidate,FigureRef} from './types';

// Figures load through the same authorized path as document images. Recent ones stay in
// memory so reopening an answer or paging through the viewer does not read the files again.
const cache=new Map<string,Promise<string>>();
const resolved=new Map<string,string>();
const LIMIT=48;

function trimCache(){
 while(cache.size>LIMIT){const oldest=cache.keys().next().value;if(oldest===undefined)break;cache.delete(oldest);resolved.delete(oldest)}
}

export function cachedFigureUrl(path:string):string|undefined{return resolved.get(path)}

export function loadFigure(path:string):Promise<string>{
 const hit=cache.get(path);
 if(hit){cache.delete(path);cache.set(path,hit);return hit}
 const request=api<string>('load_image',{path}).then(url=>{
  if(cache.get(path)===request)resolved.set(path,url);
  return url;
 });
 cache.set(path,request);
 request.catch(()=>{if(cache.get(path)===request){cache.delete(path);resolved.delete(path)}});
 trimCache();
 return request;
}
/** Maps live streamed figure paths onto their saved snapshot paths so finishing a stream never blinks or re-reads the same image. */
export function aliasFigureCache(from:string,to:string){
 if(!from||!to||from===to)return;
 const hit=cache.get(from);
 if(!hit||cache.has(to))return;
 cache.set(to,hit);
 const url=resolved.get(from);
 if(url!==undefined)resolved.set(to,url);
 else void hit.then(loaded=>{if(cache.get(to)===hit)resolved.set(to,loaded)}).catch(()=>{if(cache.get(to)===hit){cache.delete(to);resolved.delete(to)}});
 trimCache();
}
export function aliasStreamedFigures(live?:Candidate[],final?:Candidate[]){
 if(!live?.length||!final?.length)return;
 const byId=new Map<string,string>();
 for(const candidate of live){
  for(const figure of candidate.figures??[]){
   if(figure.id&&figure.path&&!byId.has(figure.id))byId.set(figure.id,figure.path);
  }
 }
 if(!byId.size)return;
 for(const candidate of final){
  for(const figure of candidate.figures??[]){
   const prevPath=figure.id?byId.get(figure.id):undefined;
   if(prevPath&&figure.path&&prevPath!==figure.path)aliasFigureCache(prevPath,figure.path);
  }
 }
}
export function clearFigureCache(){cache.clear();resolved.clear()}
export function figureCaption(figure:FigureRef,fallback:string){
 const caption=figure.caption.trim();
 // Subscription images without descriptions can have a SHA-256 filename as their saved caption.
 return /^[a-f0-9]{64}(?:\.(?:png|jpe?g|webp|gif|avif|svg))?$/i.test(caption)?fallback:caption||fallback;
}

// Loads the picture once its element is near the viewport.
export function lazyFigure(node:HTMLImageElement,options:{path:string;id?:string;failed:string}){
 let current=options,observer:IntersectionObserver|undefined,gone=false;
 const applySrc=(url:string)=>{
  node.removeAttribute('data-failed');
  if(node.getAttribute('src')!==url)node.src=url;
 };
 const load=()=>{
  const requested=current.path,requestedId=current.id;
  node.removeAttribute('data-failed');
  const ready=resolved.get(requested);
  if(ready!==undefined){applySrc(ready);return}
  loadFigure(requested).then(url=>{
   if(!gone&&(current.path===requested||(!!requestedId&&current.id===requestedId&&!node.getAttribute('src'))))applySrc(url);
  }).catch(()=>{
   if(gone||current.path!==requested)return;
   node.removeAttribute('src');node.dataset.failed='1';node.alt=current.failed;
  });
 };
 const watch=()=>{
  observer?.disconnect();observer=undefined;
  if(cache.has(current.path)||typeof IntersectionObserver==='undefined'){load();return}
  observer=new IntersectionObserver(entries=>{if(entries.some(entry=>entry.isIntersecting)){observer?.disconnect();observer=undefined;load()}},{rootMargin:'240px'});
  observer.observe(node);
 };
 watch();
 return {
  update(next:{path:string;id?:string;failed:string}){
   const prev=current;
   const changed=next.path!==prev.path;
   current=next;
   if(!changed)return;
   const ready=resolved.get(next.path);
   if(ready!==undefined){observer?.disconnect();observer=undefined;applySrc(ready);return}
   const sameFigure=Boolean(prev.id&&prev.id===next.id);
   if(sameFigure&&node.getAttribute('src')){
    if(cache.get(next.path)&&cache.get(next.path)===cache.get(prev.path))return;
    observer?.disconnect();observer=undefined;
    const requested=next.path;
    loadFigure(requested).then(url=>{if(!gone&&current.path===requested)applySrc(url)}).catch(()=>{});
    return;
   }
   if(cache.get(next.path)&&cache.get(next.path)===cache.get(prev.path)){watch();return}
   node.removeAttribute('src');
   watch();
  },
  destroy(){gone=true;observer?.disconnect()},
 };
}
