<script lang="ts">
 import {Button} from 'bits-ui';
 import {onDestroy} from 'svelte';
 import OpenOriginal from './OpenOriginal.svelte';
 import Modal from './ui/Modal.svelte';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {figureCaption,loadFigure} from '../lib/figures';
 import type {AnswerFigure} from '../lib/types';
 export let figures:AnswerFigure[];
 export let index:number;
 export let onClose:()=>void;
 export let onNavigate:(index:number)=>void;
 export let onConverted:(()=>void)|undefined=undefined;
 // Set when the picture belongs to a cited source the reader may want to open.
 export let onOpenSource:((index:number)=>void)|null=null;
 let error='',stage:HTMLDivElement,canvas:HTMLDivElement,image:HTMLImageElement|null=null;
 let track:HTMLDivElement,previous:HTMLDivElement,following:HTMLDivElement,slideFrame=0;
 let scale=1,x=0,y=0,swipe=0,pageWidth=0,slideTarget=0;
 let finishSlide:(()=>void)|null=null;
 let bounds:{cx:number;cy:number;width:number;height:number;dpr:number}|null=null;
 let drag:{id:number;left:number;top:number;x:number;y:number}|null=null;
 let request=0,preload:ReturnType<typeof setTimeout>;
 const pictures=new Map<string,ReturnType<typeof decode>>();
 $:item=figures[index];
 $:caption=figureCaption(item.figure,$t('图片'));
 $:place=[item.number>0?$t('来源 {value0}',{value0:item.number}):'',item.figure.page?$t('第 {value0} 页',{value0:item.figure.page}):''].filter(Boolean).join(' · ');
 $:show(item.figure.path);
 // Keep decoded image nodes only for the current picture and its two neighbours.
 async function decode(path:string){
  try{
   const src=await loadFigure(path);
   const img=new Image();
   img.draggable=false;img.decoding='async';img.src=src;
   await img.decode();
   return img;
  }catch(failure){
   return failure instanceof DOMException&&failure.name==='EncodingError'?'图片不可用':String(failure);
  }
 }
 function prepare(path:string){
  if(!pictures.has(path))pictures.set(path,decode(path));
  return pictures.get(path)!;
 }
 async function fillSide(slot:HTMLDivElement,position:number,current:number){
  const neighbour=figures[position];
  if(!neighbour)return;
  const img=await prepare(neighbour.figure.path);
  if(current!==request||typeof img==='string'||img===image)return;
  img.style.transform='';
  slot.replaceChildren(img);
 }
 function loadSides(){
  clearTimeout(preload);
  if(!previous.firstChild)void fillSide(previous,index-1,request);
  if(!following.firstChild)void fillSide(following,index+1,request);
 }
 function cancelPending(){
  clearTimeout(preload);cancelAnimationFrame(slideFrame);
  finishSlide=null;drag=null;
 }
 onDestroy(()=>{request++;cancelPending();pictures.clear()});
 async function show(path:string){
  const current=++request,target=slideTarget;
  slideTarget=0;
  cancelPending();
  error='';
  const neighbours=[figures[index-1],figures[index+1]].filter(Boolean).map(f=>f.figure.path);
  for(const key of pictures.keys())if(key!==path&&!neighbours.includes(key))pictures.delete(key);
  const next=await prepare(path);
  if(current!==request)return;
  cancelPending();
  function display(){
   resetZoom();swipe=0;bounds=null;
   track.style.transform='';track.style.removeProperty('--edge');
   previous.replaceChildren();following.replaceChildren();
   if(typeof next==='string'){
    error=next;image=null;canvas.replaceChildren();pictures.delete(path);return;
   }
   next.alt=caption;next.style.transform='';
   image=next;canvas.replaceChildren(next);
   preload=setTimeout(loadSides,80);
  }
  if(target&&typeof next!=='string')settle(target,display);
  else display();
 }
 function step(delta:number){const next=index+delta;if(next>=0&&next<figures.length)onNavigate(next)}
 // Keep the fit-to-window dimensions as the reference for the pointer and pan limits.
 function measure(){
  const box=stage.getBoundingClientRect();
  return {cx:box.left+box.width/2,cy:box.top+box.height/2,width:image!.offsetWidth,height:image!.offsetHeight,dpr:window.devicePixelRatio};
 }
 function pan(left:number,top:number){
  const limit=(scale-1)/2;
  x=Math.max(-limit,Math.min(limit,left));
  y=Math.max(-limit,Math.min(limit,top));
  const {width,height,dpr}=bounds!;
  image!.style.transform=`translate3d(${Math.round(x*width*dpr)/dpr}px,${Math.round(y*height*dpr)/dpr}px,0)`;
 }
 function drawZoom(){
  // Size the original image before compositing. Scaling the fitted layer can blur text in WebKit.
  const {width,dpr}=bounds!;
  const pixels=Math.round(width*scale*dpr);
  image!.classList.add('zoomed');
  image!.style.width=`${pixels/dpr}px`;
  image!.style.imageRendering=pixels>image!.naturalWidth&&!/\.svg$/i.test(item.figure.path)?'pixelated':'';
 }
 function resetZoom(){
  if(scale===1)return;
  scale=1;x=y=0;
  image!.classList.remove('zoomed');
  image!.style.width=image!.style.transform=image!.style.imageRendering='';
 }
 function resize(){
  bounds=null;
  if(scale===1)return;
  image!.classList.remove('zoomed');
  image!.style.width='';
  bounds=measure();
  drawZoom();pan(x,y);
 }
 function wheel(event:WheelEvent){
  event.preventDefault();
  if(drag||!image||!event.deltaY)return;
  finishSlide?.();
  const unit=event.deltaMode===1?16:event.deltaMode===2?stage.clientHeight:1;
  const next=Math.min(8,scale*Math.exp(-event.deltaY*unit*.002));
  const zoom=next<1.001?1:next;
  if(zoom===scale)return;
  if(zoom===1){resetZoom();return}
  const {cx,cy,width,height}=bounds??=measure();
  const px=(event.clientX-cx)/width,py=(event.clientY-cy)/height;
  const ratio=zoom/scale;
  scale=zoom;drawZoom();
  pan(px+(x-px)*ratio,py+(y-py)*ratio);
 }
 function startDrag(event:PointerEvent){
  if(event.button!==0||drag||!image)return;
  finishSlide?.();
  if(scale===1&&figures.length===1)return;
  if(scale===1){pageWidth=stage.clientWidth;loadSides()}
  else bounds??=measure();
  stage.setPointerCapture(event.pointerId);
  drag={id:event.pointerId,left:event.clientX,top:event.clientY,x,y};
 }
 function translateTrack(offset:number){
  swipe=offset;
  track.style.transform=offset?`translate3d(${offset}px,0,0)`:'';
  track.style.setProperty('--edge',String(offset?1-Math.abs(offset)/pageWidth:1));
 }
 function move(event:PointerEvent){
  if(drag?.id!==event.pointerId)return;
  const dx=event.clientX-drag.left,dy=event.clientY-drag.top;
  if(scale>1){
   const {width,height}=bounds??=measure();
   pan(drag.x+dx/width,drag.y+dy/height);
  }else{
   const side=dx<0?following:previous;
   const limit=side.firstChild?pageWidth:Math.min(32,pageWidth);
   translateTrack(Math.abs(dx)>Math.abs(dy)?Math.max(-limit,Math.min(limit,dx)):0);
  }
 }
 // Only the release animation waits for a frame. New input can finish it immediately.
 function settle(to:number,done:()=>void){
  const from=swipe;
  if(from===to||window.matchMedia('(prefers-reduced-motion: reduce)').matches){done();return}
  const start=performance.now();
  finishSlide=()=>{
   cancelAnimationFrame(slideFrame);
   finishSlide=null;done();
  };
  function animate(now:number){
   const progress=Math.max(0,(now-start)/150);
   if(progress>=1){finishSlide!();return}
   translateTrack(to+(from-to)*(1-progress)**3);
   slideFrame=requestAnimationFrame(animate);
  }
  slideFrame=requestAnimationFrame(animate);
 }
 function endDrag(event:PointerEvent){
  if(drag?.id!==event.pointerId)return;
  const dx=event.clientX-drag.left,dy=event.clientY-drag.top;
  drag=null;
  if(scale>1)return;
  const direction=dx<0?1:-1;
  if(event.type==='pointerup'&&Math.abs(dx)>=48&&Math.abs(dx)>Math.abs(dy)&&figures[index+direction]){
   if((direction>0?following:previous).firstChild)slideTarget=-direction*pageWidth;
   else translateTrack(0);
   step(direction);
  }else settle(0,()=>translateTrack(0));
 }
 function keys(event:KeyboardEvent){
  if(event.key==='ArrowLeft'){event.preventDefault();step(-1)}
  else if(event.key==='ArrowRight'){event.preventDefault();step(1)}
 }
</script>

<svelte:window on:keydown={keys} on:resize={resize}/>
<Modal label={$t('查看图片')} {onClose} class="figure-viewer" overlayClass="figure-viewer-backdrop">
 <div class="figure-viewer-top">
  <div class="figure-viewer-heading"><strong>{caption}</strong>{#if place}<span>{place}</span>{/if}</div>
  {#if onConverted}<Button.Root class="outline small" onclick={onConverted}>{$t('查看转换稿')}</Button.Root>{/if}
  <OpenOriginal path={item.figure.path} onError={message=>error=message}/>
  <Button.Root class="icon-button" aria-label={$t('关闭图片')} title={$t('关闭图片')} onclick={onClose}>{@html icon('close')}</Button.Root>
 </div>
 <div class="figure-viewer-stage" role="group" aria-label={caption} bind:this={stage}
  class:movable={image&&(scale>1||figures.length>1)} class:dragging={!!drag}
  on:dblclick={resetZoom} on:wheel|nonpassive={wheel} on:pointerdown={startDrag} on:pointermove={move}
  on:pointerup={endDrag} on:pointercancel={endDrag} on:lostpointercapture={endDrag}>
  <div class="picture-track" bind:this={track} hidden={!image}>
   <div class="picture" bind:this={canvas}></div>
   <div class="picture previous" aria-hidden="true" bind:this={previous}></div>
   <div class="picture following" aria-hidden="true" bind:this={following}></div>
  </div>
  {#if error}<p class="form-error">{$t(error)}</p>
  {:else if !image}<p role="status">{$t('正在读取文件…')}</p>{/if}
 </div>
 <div class="figure-viewer-bar">
  <Button.Root class="icon-button" aria-label={$t('上一张')} title={$t('上一张')} disabled={index===0} onclick={()=>step(-1)}>{@html icon('back')}</Button.Root>
  <span>{index+1} / {figures.length}</span>
  <Button.Root class="icon-button" aria-label={$t('下一张')} title={$t('下一张')} disabled={index===figures.length-1} onclick={()=>step(1)}>{@html icon('forward')}</Button.Root>
  <span class="figure-viewer-spacer"></span>
  {#if onOpenSource&&item.index>=0}<Button.Root class="outline figure-viewer-source" onclick={()=>onOpenSource?.(item.index)}>{$t('查看引用原文')}</Button.Root>{/if}
 </div>
</Modal>

<style>
 /* Opened from a citation drawer too, so it must sit above every panel. */
 :global(.modal-backdrop.figure-viewer-backdrop){position:fixed;inset:0;z-index:80;display:flex;align-items:center;justify-content:center;background:var(--color-overlay);backdrop-filter:blur(3px);-webkit-backdrop-filter:blur(3px)}
 :global(.dialog-panel.figure-viewer){display:flex;flex-direction:column;width:min(980px,calc(100vw - 48px));max-width:none;max-height:calc(100dvh - 64px);padding:0;overflow:hidden}
 .figure-viewer-top{display:flex;align-items:center;gap:12px;padding:14px 16px 12px 20px;border-bottom:1px solid var(--color-rule)}
 .figure-viewer-heading{flex:1;min-width:0;display:flex;flex-direction:column;gap:2px}
 .figure-viewer-heading strong{font-weight:550;line-height:1.5;overflow-wrap:anywhere}
 .figure-viewer-heading span{font-size:var(--text-caption);color:var(--color-secondary)}
 .figure-viewer-stage{flex:1 1 auto;height:calc(100dvh - 208px);min-height:220px;display:flex;align-items:center;justify-content:center;overflow:hidden;background:var(--color-panel);touch-action:none;user-select:none}
 .figure-viewer-stage.movable{cursor:grab}
 .figure-viewer-stage.dragging{cursor:grabbing}
 .picture-track{position:relative;width:100%;height:100%;will-change:transform}
 .picture{position:absolute;inset:0;display:flex;align-items:center;justify-content:center;padding:16px;overflow:hidden}
 .previous,.following{container-type:inline-size}
 .previous{transform:translateX(-100%)}
 .previous :global(img){transform:translateX(calc((50cqw - 50%)*var(--edge,1)))}
 .following :global(img){transform:translateX(calc((50% - 50cqw)*var(--edge,1)))}
 .following{transform:translateX(100%)}
 .picture :global(img){max-width:100%;max-height:100%;object-fit:contain}
 .picture :global(img.zoomed){max-width:none;max-height:none;flex:none}
 .figure-viewer-bar{display:flex;align-items:center;gap:10px;padding:10px 16px;border-top:1px solid var(--color-rule);font-size:var(--text-caption);color:var(--color-secondary)}
 .figure-viewer-spacer{flex:1}
 .figure-viewer-bar :global(.figure-viewer-source){padding:6px 12px;font-size:var(--text-caption);border-radius:9px}
</style>
