import {api} from './api';
import type {FigureRef} from './types';

// Figures load through the same authorized path as document images. Recent ones stay in
// memory so reopening an answer or paging through the viewer does not read the files again.
const cache=new Map<string,Promise<string>>();
const LIMIT=48;

export function loadFigure(path:string):Promise<string>{
 const hit=cache.get(path);
 if(hit){cache.delete(path);cache.set(path,hit);return hit}
 const request=api<string>('load_image',{path});
 cache.set(path,request);
 request.catch(()=>{if(cache.get(path)===request)cache.delete(path)});
 while(cache.size>LIMIT){const oldest=cache.keys().next().value;if(oldest===undefined)break;cache.delete(oldest)}
 return request;
}
export function clearFigureCache(){cache.clear()}
export function figureCaption(figure:FigureRef,fallback:string){return figure.caption.trim()||fallback}

// Loads the picture once its element is near the viewport.
export function lazyFigure(node:HTMLImageElement,options:{path:string;failed:string}){
 let current=options,observer:IntersectionObserver|undefined,gone=false;
 const load=()=>{
  const requested=current.path;
  node.removeAttribute('data-failed');
  loadFigure(requested).then(url=>{if(!gone&&current.path===requested)node.src=url}).catch(()=>{if(gone||current.path!==requested)return;node.removeAttribute('src');node.dataset.failed='1';node.alt=current.failed});
 };
 const watch=()=>{
  observer?.disconnect();observer=undefined;
  if(typeof IntersectionObserver==='undefined'){load();return}
  observer=new IntersectionObserver(entries=>{if(entries.some(entry=>entry.isIntersecting)){observer?.disconnect();observer=undefined;load()}},{rootMargin:'240px'});
  observer.observe(node);
 };
 watch();
 return {
  update(next:{path:string;failed:string}){const changed=next.path!==current.path;current=next;if(changed){node.removeAttribute('src');watch()}},
  destroy(){gone=true;observer?.disconnect()},
 };
}
