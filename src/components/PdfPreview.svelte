<script lang="ts">
 import {onMount} from 'svelte';
 import {api} from '../lib/api';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';

 export let path:string;
 export let openOriginal:()=>Promise<void>;
 export let onConverted:(()=>void)|undefined;
 let page=1,pages=0,zoom=100,src='',error='',loading=false;
 let stage:HTMLDivElement;
 async function show(number:number){
  if(loading)return;
  loading=true;
  error='';
  try{
   const result=await api<{pages:number;src:string}>('preview_pdf_page',{path,index:number-1});
   pages=result.pages;
   page=number;
   src=result.src;
   stage.scrollTop=stage.scrollLeft=0;
  }catch(failure){error=String(failure)}
  finally{loading=false}
 }
 function jump(input:HTMLInputElement){
  const number=Number(input.value);
  input.value=String(page);
  if(Number.isInteger(number)&&number>=1&&number<=pages&&number!==page)void show(number);
 }
 onMount(()=>{void show(1)});
</script>

<div class="pdf-preview">
 <div class="controls">
  {#if pages}
   <button class="icon-button" aria-label={$t('上一页')} disabled={loading||page===1} on:click={()=>show(page-1)}>{@html icon('back')}</button>
   <input aria-label={$t('页码')} inputmode="numeric" value={page} disabled={loading} on:change={e=>jump(e.currentTarget)} on:keydown={e=>{if(e.key==='Enter')e.currentTarget.blur()}}/>
   <span>/ {pages}</span>
   <button class="icon-button" aria-label={$t('下一页')} disabled={loading||page===pages} on:click={()=>show(page+1)}>{@html icon('forward')}</button>
   <button class="icon-button" aria-label={$t('缩小')} disabled={zoom<=50} on:click={()=>zoom-=25}>{@html icon('minimize')}</button>
   <button class="scale" title={$t('重置视图')} on:click={()=>zoom=100}>{zoom}%</button>
   <button class="icon-button" aria-label={$t('放大')} disabled={zoom>=300} on:click={()=>zoom+=25}>{@html icon('plus')}</button>
  {/if}
  <div class="actions">
   {#if onConverted}<button class="outline" on:click={onConverted}>{$t('查看转换稿')}</button>{/if}
   <button class="icon-button" aria-label={$t('打开原文件')} title={$t('打开原文件')} on:click={openOriginal}>{@html icon('externalLink')}</button>
  </div>
 </div>
 <div class="stage" bind:this={stage}>
  {#if loading}<p role="status">{$t('正在生成预览…')}</p>
  {:else if error}<p role="alert">{$t(error)}</p>
  {:else if src}<img {src} alt={$t('第 {value0} 页',{value0:page})} style:width={zoom+'%'}/>{/if}
 </div>
</div>

<style>
 :global(.dialog-panel.named-preview-dialog:has(.pdf-preview)){width:min(960px,94vw);height:min(920px,90dvh)}
 .pdf-preview{display:flex;flex-direction:column;flex:1;min-height:0}
 .controls,.actions{display:flex;align-items:center;gap:4px}
 .controls{flex-wrap:wrap;padding:6px 14px;font-size:13px;color:var(--color-secondary);font-variant-numeric:tabular-nums}
 .actions{margin-left:auto}
 .controls input{width:48px;text-align:center;border:1px solid var(--color-rule);border-radius:5px;padding:4px}
 .controls .scale{min-width:48px}
 .controls .outline{padding:5px 10px}
 .stage{overflow:auto;flex:1;padding:14px;background:var(--color-panel);border-top:1px solid var(--color-rule)}
 .stage p{text-align:center;color:var(--color-secondary)}
 img{display:block;margin:auto;max-width:none;box-shadow:0 1px 5px #0002}
</style>
