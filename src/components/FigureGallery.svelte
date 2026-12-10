<script lang="ts">
 import {Button} from 'bits-ui';
 import {t} from '../lib/i18n';
 import {figureCaption,lazyFigure} from '../lib/figures';
 import type {AnswerFigure} from '../lib/types';
 import FigureViewer from './FigureViewer.svelte';
 // Pictures that belong to the passages an answer cites; `number` is the source label, 0 when it is implied.
 export let figures:AnswerFigure[];
 export let compact=false;
 export let onOpenSource:((index:number)=>void)|null=null;
 const LIMIT=6;
 let expanded=false,viewing:number|null=null;
 $:shown=expanded||compact?figures:figures.slice(0,LIMIT);
 $:if(viewing!==null&&viewing>=figures.length)viewing=null;
 function meta(item:AnswerFigure){return [item.number>0?$t('来源 {value0}',{value0:item.number}):'',item.figure.page?$t('第 {value0} 页',{value0:item.figure.page}):''].filter(Boolean).join(' · ')}
</script>

{#if figures.length}
 <section class="figure-gallery" class:compact aria-label={$t('相关图片')}>
  {#if !compact}<h4 class="figure-gallery-title">{$t('相关图片')}<span>{figures.length}</span></h4>{/if}
  <ul class="figure-grid">
   {#each shown as item(item.figure.id||item.figure.path)}
    {@const caption=figureCaption(item.figure,'')}
    <li>
     <button type="button" class="figure-thumb" title={caption||$t('图片')} aria-label={`${$t('查看图片')}：${caption||$t('图片')}`} on:click={()=>viewing=figures.indexOf(item)}>
      <span class="figure-frame"><img alt={caption||$t('图片')} use:lazyFigure={{path:item.figure.path,id:item.figure.id,failed:$t('图片不可用')}}/></span>
      {#if caption}<span class="figure-caption">{caption}</span>{/if}
      {#if meta(item)}<small class="figure-meta">{meta(item)}</small>{/if}
     </button>
    </li>
   {/each}
  </ul>
  {#if !compact&&figures.length>LIMIT}
   <Button.Root class="figure-more" onclick={()=>expanded=!expanded}>{expanded?$t('收起图片'):$t('显示全部 {value0} 张',{value0:figures.length})}</Button.Root>
  {/if}
 </section>
{/if}
{#if viewing!==null}
 <FigureViewer {figures} index={viewing} onClose={()=>viewing=null} onNavigate={next=>viewing=next} onOpenSource={onOpenSource?(index=>{viewing=null;onOpenSource?.(index)}):null}/>
{/if}

<style>
 .figure-gallery{margin:14px 0 8px}
 .figure-gallery-title{display:flex;align-items:center;gap:8px;margin:0 0 8px;font-size:var(--text-caption);font-weight:550;color:var(--color-secondary)}
 .figure-gallery-title span{font-weight:400;color:var(--color-muted)}
 .figure-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(148px,1fr));gap:10px;margin:0;padding:0;list-style:none}
 .compact .figure-grid{display:flex;gap:10px;overflow-x:auto;padding:10px 0 12px}
 .compact .figure-grid li{flex:0 0 148px}
 .figure-thumb{display:flex;flex-direction:column;gap:6px;width:100%;padding:6px;border:1px solid var(--color-rule);border-radius:10px;background:var(--color-paper);text-align:left;white-space:normal}
 .figure-thumb:hover{background:var(--color-hover)}
 .figure-frame{display:flex;align-items:center;justify-content:center;aspect-ratio:4/3;overflow:hidden;border-radius:6px;background:var(--color-panel)}
 .figure-frame img{max-width:100%;max-height:100%;object-fit:contain;opacity:1;transition:opacity 140ms ease}
 .figure-frame img:not([src]){opacity:0;visibility:hidden;transition:none}
 .figure-frame :global(img[data-failed]){opacity:1;visibility:visible;padding:6px;font-size:11px;line-height:1.4;text-align:center;color:var(--color-muted)}
 .figure-caption{display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;font-size:var(--text-caption);line-height:1.45;color:var(--color-ink);overflow-wrap:anywhere}
 .figure-meta{font-size:11px;color:var(--color-muted)}
 .figure-gallery :global(.figure-more){margin-top:8px;padding:4px 10px;font-size:var(--text-caption);color:var(--color-secondary);border:1px solid var(--color-rule);border-radius:8px}
</style>
