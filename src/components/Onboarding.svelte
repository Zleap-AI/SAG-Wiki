<script lang="ts">
 import {Button,Popover,Tooltip,IsUsingKeyboard} from 'bits-ui';
 import {t} from '../lib/i18n';
 import {icon,logo} from '../lib/icons';
 import {surface} from '../lib/motion';
 import Modal from './ui/Modal.svelte';
 import './onboarding.css';

 export let onClose:()=>void;
 export let onQuickSetup:(()=>void)|undefined=undefined;
 let page=0,track:HTMLDivElement,targetPage:number|null=null;
 let dragging=false,dragX=0,dragPage=0;
 let benchmarkOpen=false,indexBenchmarkOpen=false;
 const keyboard=new IsUsingKeyboard();
 $:if(slides[page].type!=='search')benchmarkOpen=false;
 $:if(page!==0)indexBenchmarkOpen=false;
 const slides=[
  {type:'folder',title:'从一个文件夹开始',description:'点击侧栏「文件夹管理」旁的 +，选择文件夹。原文件留在原处。'},
  {type:'import',title:'把不同来源的资料存到本地',description:'在「设置 → 数据源」导入在线文档、笔记、AI 对话和 Agent 生成的文件。'},
  {type:'feed',title:'订阅网站，自动保存新文章',description:'在「数据源」添加 RSS 或 Atom 地址，开启定时同步。文章保存为 Markdown，保留原文链接。'},
  {type:'write',title:'用 Markdown 写笔记',description:'进入文件夹，点击「新建文档」。写下要点、插入图片，保存后就能在当前文件夹找到笔记。'},
  {type:'search',title:'搜文件，也搜正文',description:'快速搜索可离线使用，无需 API Key。配置 Jev 后，用深入搜索跨文件查找线索。'},
  {type:'ask',title:'向文件提问，核对原文',description:'配置回答模型后，用 @ 指定文件，点击回答中的引用查看原文。'},
  {type:'summary',title:'SAG Wiki，你的本地知识管理平台',description:'在自己的电脑上统一管理文件、订阅文章和 AI 对话。用 Markdown 整理笔记，随时通过搜索或提问找到原文。'},
 ];
 function go(next:number,instant=false){
  page=Math.max(0,Math.min(slides.length-1,next));
  targetPage=page;
  track.scrollTo({left:page*track.clientWidth,behavior:instant||matchMedia('(prefers-reduced-motion: reduce)').matches?'instant':'smooth'});
 }
 function scroll(){
  if(dragging||!track.clientWidth)return;
  if(targetPage!==null){if(Math.abs(track.scrollLeft-targetPage*track.clientWidth)<1)targetPage=null;return;}
  page=Math.round(track.scrollLeft/track.clientWidth);
 }
 function dragStart(event:PointerEvent){
  if(event.pointerType!=='mouse'||event.button!==0||(event.target as Element).closest('button'))return;
  targetPage=null;dragging=true;dragX=event.clientX;dragPage=page;track.setPointerCapture(event.pointerId);
 }
 function dragMove(event:PointerEvent){if(dragging)track.scrollLeft=dragPage*track.clientWidth+dragX-event.clientX}
 function dragEnd(event:PointerEvent){
  if(!dragging)return;
  const delta=dragX-event.clientX;
  dragging=false;go(dragPage+(Math.abs(delta)>50?Math.sign(delta):0));
 }
 function key(event:KeyboardEvent){
  if(event.key==='ArrowRight'||event.key==='ArrowLeft'){
   event.preventDefault();event.stopPropagation();go(page+(event.key==='ArrowRight'?1:-1),true);
  }
 }
</script>

<svelte:window on:keydown={key}/>
<Modal label={$t('欢迎使用 SAG Wiki')} class="onboarding-dialog" overlayClass="onboarding-backdrop" {onClose}>
 <header class="onboarding-header"><span>{@html logo}<b>SAG Wiki</b><span>{$t('快速入门')}</span></span><Button.Root class="icon-button" aria-label={$t('关闭教程')} onclick={onClose}>{@html icon('close')}</Button.Root></header>
 <div role="region" aria-label={$t('快速入门')} class="onboarding-track" class:dragging bind:this={track} on:scroll={scroll} on:wheel={()=>targetPage=null} on:touchstart={()=>targetPage=null} on:pointerdown={dragStart} on:pointermove={dragMove} on:pointerup={dragEnd} on:pointercancel={()=>{dragging=false;go(dragPage)}}>
  {#each slides as slide,index}
   <section class="onboarding-slide" data-current={page===index} inert={page!==index} aria-label={$t('教程第 {value0} 页',{value0:index+1})}>
    <div class="onboarding-visual" aria-hidden="true">
     {#if slide.type==='folder'}
      <div class="tour-folder onboarding-piece">
       {#each ['PDF','MD','TXT'] as type,i}
        <div class="tour-paper" style={`--tilt:${(i-1)*17}deg;--offset:${(i-1)*58}px`}>
         <b>{type}</b><i></i><i></i><i></i>
        </div>
       {/each}
       <div class="tour-cover">{@html logo}</div>
       <span class="tour-check onboarding-piece" style="--delay:380ms">{@html icon('check')}</span>
      </div>
     {:else if slide.type==='import'}
      <div class="tour-window onboarding-piece">
       <div class="tour-heading">{@html icon('folder')}{$t('我的知识库')}</div>
       {#each [['globe','Notion','发布流程.md'],['edit','Keep','会议纪要.md'],['codeBlock','Codex','项目笔记.md']] as [glyph,source,file],i}
        <div class="tour-import onboarding-piece" style={`--delay:${100+i*110}ms`}>
         <span>{@html icon(glyph)}{source}</span>{@html icon('forward')}<span>{@html icon('file')}{$t(file)}</span>
        </div>
       {/each}
      </div>
     {:else if slide.type==='feed'}
      <div class="tour-window tour-feed onboarding-piece">
       <div class="tour-heading"><span>{@html icon('rss')}</span>{$t('行业周刊')}<small>{@html icon('refresh')}{$t('定时同步')}</small></div>
       {#each [42,41] as issue,i}
        <div class="tour-result onboarding-piece" style={`--delay:${140+i*150}ms`}>
         {@html icon('file')}<div><strong>{$t('行业周刊')} #{issue}.md</strong><p>{$t('原文链接')} {@html icon('externalLink')}</p></div>
        </div>
       {/each}
      </div>
     {:else if slide.type==='write'}
      <div class="tour-window tour-note onboarding-piece">
       <div class="tour-heading">{@html icon('edit')}{$t('项目笔记.md')}<small>{#each ['bold','italic','bulletList','image'] as tool}{@html icon(tool)}{/each}</small></div>
       <div class="tour-note-body">
        <strong>{$t('发布清单')}</strong>
        <div class="onboarding-piece" style="--delay:140ms">{@html icon('check')}{$t('完成测试')}</div>
        <div class="onboarding-piece" style="--delay:290ms">{@html icon('bulletList')}{$t('更新发布清单，补充测试结果。')}</div>
       </div>
      </div>
     {:else if slide.type==='search'}
      <div class="tour-window onboarding-piece">
       <div class="tour-heading">{@html icon('search')}{$t('发布清单')}<small>{$t('快速')}</small></div>
       {#each [['发布流程.md','发布前，完成测试并逐项检查发布清单。'],['项目笔记.md','更新发布清单，补充测试结果。']] as [file,snippet],i}
        <div class="tour-result onboarding-piece" style={`--delay:${140+i*150}ms`}>
         {@html icon('file')}<div><strong>{$t(file)}</strong><p>{#each $t(snippet).split($t('发布清单')) as part,j}{#if j}<mark>{$t('发布清单')}</mark>{/if}{part}{/each}</p></div>
        </div>
       {/each}
      </div>
     {:else if slide.type==='ask'}
      <div class="onboarding-answer-demo">
       <div class="onboarding-demo-question onboarding-piece">{$t('新项目的发布流程是什么？')}</div>
       <div class="onboarding-demo-answer onboarding-piece" style="--delay:140ms"><span>{@html logo}<b>SAG Wiki</b></span><p>{$t('先完成测试，再检查发布清单。')}<sup>1</sup></p></div>
       <div class="onboarding-source onboarding-piece" style="--delay:360ms"><div><sup>1</sup>{@html icon('file')}<strong>{$t('发布流程.md')}</strong><span>{$t('原文')}</span></div><p><span class="onboarding-source-line">12</span><mark>{$t('发布前，完成测试并逐项检查发布清单。')}</mark></p><span class="onboarding-source-rule"></span></div>
      </div>
     {:else}
      <div class="tour-summary">
       <svg viewBox="0 0 400 186" preserveAspectRatio="none" fill="none" stroke="currentColor" stroke-width="1.5">
        <path d="M60 23 C130 23 116 93 166 93 H234 C284 93 270 23 340 23 M24 93 H376 M60 163 C130 163 116 93 166 93 H234 C284 93 270 163 340 163"/>
       </svg>
       {#each ['folder','rss','codeBlock','edit','search','chat'] as glyph,i}
        <span class="onboarding-piece" style={`--delay:${i*55}ms`}>{@html icon(glyph)}</span>
       {/each}
       <div class="onboarding-piece" style="--delay:150ms">{@html logo}</div>
      </div>
     {/if}
    </div>
    <div class="onboarding-copy">
     <h2>{$t(slide.title)}</h2>
     <p>{$t(slide.description)}</p>
     {#if slide.type==='summary'}<strong class="tour-motto">{$t('轻量易用，极速索引，精准检索。')}</strong>{/if}
     {#if slide.type==='ask'&&onQuickSetup}<Button.Root class="onboarding-benchmark onboarding-quick-setup" onclick={()=>onQuickSetup?.()}>{$t('快速配置回答模型')}{@html icon('chevron')}</Button.Root>{/if}
     {#if slide.type==='folder'}
      <p>{$t('本地全文索引无需向量化，不调用大模型，模型费用为 0。')}</p>
      <Tooltip.Provider delayDuration={220}><Tooltip.Root bind:open={indexBenchmarkOpen} disabled={page!==0} disableCloseOnTriggerClick>
       <Tooltip.Trigger class="onboarding-benchmark onboarding-index-speed" aria-label={$t('查看建库速度依据')} onclick={()=>indexBenchmarkOpen=true}>{$t('建库约 200 毫秒 / 百万字')}{@html icon('info')}</Tooltip.Trigger>
       <Tooltip.Portal><Tooltip.Content side="top" sideOffset={10} collisionPadding={16} forceMount>
        {#snippet child({props,wrapperProps,open})}
         {#if open}<div {...wrapperProps}><div {...props} class="onboarding-benchmark-popover" aria-label={$t('建库速度依据')} transition:surface|global={{keyboard:keyboard.current}}><strong>{$t('SAG2 历史建库基准')}</strong><p>{$t('约 24.65 亿字符 · 511,962 份文档')}</p><p>{$t('完整流程 8 分 32 秒，包含文件清点、建库和完整性检查。全量平均每百万字符约 208 毫秒。')}</p><p>{$t('“字”按字符统计。历史本地基准采用 8 并发，并非当前客户端百万字单独计时；实际耗时随设备、文件数量和格式变化。')}</p></div></div>{/if}
        {/snippet}
       </Tooltip.Content></Tooltip.Portal>
      </Tooltip.Root></Tooltip.Provider>
     {:else if slide.type==='search'}
      <Popover.Root bind:open={benchmarkOpen}>
       <Popover.Trigger class="onboarding-benchmark">{$t('SAG2 检索评测')}{@html icon('info')}</Popover.Trigger>
       <Popover.Portal><Popover.Content side="top" sideOffset={10} collisionPadding={16} forceMount>
        {#snippet child({props,wrapperProps,open})}
         {#if open}<div {...wrapperProps}><div {...props} class="onboarding-benchmark-popover" aria-label={$t('SAG2 检索评测')} transition:surface|global={{keyboard:keyboard.current}}><strong>{$t('SAG2 检索评测')}</strong><p>{$t('Zleap 团队研发的 SAG2 在 HotpotQA、2WikiMultiHopQA 和 MuSiQue 三项评测中，前 10 条结果的证据召回率均位列论文对比方法第一。')}</p></div></div>{/if}
        {/snippet}
       </Popover.Content></Popover.Portal>
      </Popover.Root>
     {/if}
    </div>
   </section>
  {/each}
 </div>
 <footer class="onboarding-footer">
  <div class="onboarding-pagination" aria-label={$t('教程分页')}>{#each slides as _,index}<Button.Root aria-label={$t('教程第 {value0} 页',{value0:index+1})} aria-current={page===index?'step':undefined} onclick={(event:MouseEvent)=>go(index,event.detail===0)}><span></span></Button.Root>{/each}</div>
  {#if page<slides.length-1}<span class="onboarding-swipe-hint">{$t('左右滑动，了解更多')}</span>{/if}
  <div class="onboarding-actions">{#if page>0}<Button.Root class="onboarding-previous" onclick={(event:MouseEvent)=>go(page-1,event.detail===0)}>{$t('上一步')}</Button.Root>{/if}<Button.Root class="primary onboarding-next" onclick={(event:MouseEvent)=>page===slides.length-1?onClose():go(page+1,event.detail===0)}>{page===slides.length-1?$t('开始使用'):$t('下一步')}{@html icon(page===slides.length-1?'check':'chevron')}</Button.Root></div>
 </footer>
</Modal>
