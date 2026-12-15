<script lang="ts">
 import {Button} from 'bits-ui';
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
 let url='',error='';
 $:item=figures[index];
 $:caption=figureCaption(item.figure,$t('图片'));
 $:place=[item.number>0?$t('来源 {value0}',{value0:item.number}):'',item.figure.page?$t('第 {value0} 页',{value0:item.figure.page}):''].filter(Boolean).join(' · ');
 $:show(item.figure.path);
 async function show(path:string){
  url='';error='';
  try{const loaded=await loadFigure(path);if(item.figure.path===path)url=loaded}
  catch(failure){if(item.figure.path===path)error=String(failure)}
 }
 function step(delta:number){const next=index+delta;if(next>=0&&next<figures.length)onNavigate(next)}
 function keys(event:KeyboardEvent){
  if(event.key==='ArrowLeft'){event.preventDefault();step(-1)}
  else if(event.key==='ArrowRight'){event.preventDefault();step(1)}
 }
</script>

<svelte:window on:keydown={keys}/>
<Modal label={$t('查看图片')} {onClose} class="figure-viewer" overlayClass="figure-viewer-backdrop">
 <div class="figure-viewer-top">
  <div class="figure-viewer-heading"><strong>{caption}</strong>{#if place}<span>{place}</span>{/if}</div>
  {#if onConverted}<Button.Root class="outline small" onclick={onConverted}>{$t('查看转换稿')}</Button.Root>{/if}
  <Button.Root class="icon-button" aria-label={$t('关闭图片')} title={$t('关闭图片')} onclick={onClose}>{@html icon('close')}</Button.Root>
 </div>
 <div class="figure-viewer-stage">
  {#if error}<p class="form-error">{$t(error)}</p>
  {:else if url}<img src={url} alt={caption} on:error={()=>error='图片不可用'}/>
  {:else}<p role="status">{$t('正在读取文件…')}</p>{/if}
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
 .figure-viewer-stage{flex:1;min-height:220px;display:flex;align-items:center;justify-content:center;padding:16px;overflow:auto;background:var(--color-panel)}
 .figure-viewer-stage img{max-width:100%;max-height:calc(100dvh - 240px);object-fit:contain}
 .figure-viewer-bar{display:flex;align-items:center;gap:10px;padding:10px 16px;border-top:1px solid var(--color-rule);font-size:var(--text-caption);color:var(--color-secondary)}
 .figure-viewer-spacer{flex:1}
 .figure-viewer-bar :global(.figure-viewer-source){padding:6px 12px;font-size:var(--text-caption);border-radius:9px}
</style>
