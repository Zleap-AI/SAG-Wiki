<script lang="ts">
 import {onMount} from 'svelte';
 import {Tooltip} from 'bits-ui';
 import {t} from '../lib/i18n';
 import {api} from '../lib/api';
 import {web} from '../lib/web-connection';
 import {icon} from '../lib/icons';
 import {compileTheme,loadTheme,themeOptions,documentSizes,type ThemeDraft,type ThemeFile} from '../lib/document-theme';
 import PreviewWidth from './PreviewWidth.svelte';
 import Select from './ui/Select.svelte';
 import Textarea from './ui/Textarea.svelte';
 export let draft:ThemeDraft;
 export let size:number;
 export let previewWidth:string;
 export let source:string;
 export let pending:boolean;
 let helpOpen=false;
 let files:string[]=[],error='',missing=0;
 $: items=themeOptions($t,files);
 async function refresh(){
  if(web)return;
  try{files=await api<string[]>('list_document_themes')}
  catch(e){error=$t(String(e))}
 }
 async function choose(name?:string){
  pending=true;error='';
  try{
   const file=name?await loadTheme(name):await api<ThemeFile|null>('import_document_theme');
   if(!file)return;
   if(file.name!=='default'&&!compileTheme(file.css,true))throw new Error('没有可用的正文样式');
   if(!name)await refresh();
   source=file.css;missing=file.missing;draft={...draft,name:file.name};
  }catch(e){error=$t(String(e))}
  finally{pending=false}
 }
 async function showFolder(){
  try{await api('open_document_themes')}
  catch(e){error=$t(String(e))}
 }
 function sample(node:HTMLElement,css:string){
  const style=document.createElement('style');
  document.head.append(style);
  style.textContent=css;
  return {update(next:string){style.textContent=next},destroy(){style.remove()}};
 }
 onMount(()=>{void refresh();void choose(draft.name)});
</script>

<svelte:window on:focus={refresh}/>
<div class="doc-theme-heading">
 <h3 class="settings-section-title">{$t('文档主题')}</h3>
 {#if !web}
  <Tooltip.Provider delayDuration={200}>
   <Tooltip.Root bind:open={helpOpen} disableCloseOnTriggerClick>
    <Tooltip.Trigger type="button" class="doc-theme-help" aria-label={$t('支持导入哪些主题？')} onclick={()=>helpOpen=true}>{@html icon('help')}</Tooltip.Trigger>
    <Tooltip.Portal>
     <Tooltip.Content class="doc-theme-tip" side="top" align="start" alignOffset={-10} sideOffset={6} collisionPadding={12}>
      {$t('支持导入 Typora 主题的 .css 文件。解压后请保留配套字体和图片的原有目录结构。')}
     </Tooltip.Content>
    </Tooltip.Portal>
   </Tooltip.Root>
  </Tooltip.Provider>
  <button type="button" disabled={pending} on:click={()=>choose()}>{@html icon('plus')}{$t('导入主题')}</button>
  <button type="button" title={$t('打开主题文件夹')} aria-label={$t('打开主题文件夹')} on:click={showFolder}>{@html icon('folder')}</button>
 {/if}
</div>
<section class="doc-theme-card">
 <div class="doc-theme-controls">
  <Select label={$t('文档主题')} value={draft.name} {items} disabled={pending} onValueChange={name=>choose(name)}/>
  <span>{$t('文档字号')}</span>
  <Select label={$t('文档字号')} value={String(size)} onValueChange={value=>size=Number(value)} items={documentSizes.map(n=>({value:String(n),label:`${n} px`}))}/>
 </div>
 <div class="doc-preview-width">
  <span>{$t('预览宽度')}</span>
  <PreviewWidth label={$t('预览宽度')} value={previewWidth} onChange={value=>previewWidth=value}/>
 </div>
 {#if error}<p role="alert">{error}</p>
 {:else if missing}<p role="status">{$t('部分字体或图片未加载')}</p>{/if}
 <div class="tiptap theme-sample" aria-label={$t('正文预览')} style:--editor-font-size={size+'px'} use:sample={compileTheme(source+'\n'+draft.custom,true)}>
  {#if draft.name==='thesis'||draft.name==='academic'}
   <h1>{$t('城市绿地与居民步行行为研究')}</h1>
   <h2>{$t('1 研究方法')}</h2>
   <p>{$t('结合六个社区的步行轨迹和访谈记录，分析绿地分布与步行时长的关系。')}</p>
  {:else if draft.name==='journal'}
   <h1>Urban Green Space and Walking</h1>
   <h2>Abstract</h2>
   <p>We combined walking routes and interviews from six neighborhoods to study how access to green space relates to time spent walking.</p>
  {:else if draft.name==='notice'||draft.name==='letterhead'}
   {#if draft.name==='letterhead'}
    <h1>{$t('市图书馆文件')}</h1>
    <h2>{$t('关于延长阅览室开放时间的通知')}</h2>
   {:else}
    <h1>{$t('关于延长阅览室开放时间的通知')}</h1>
   {/if}
   <p>{$t('自 9 月 1 日起，二楼阅览室每周一至周五的开放时间延长至晚上九点。')}</p>
   <blockquote>{$t('市图书馆办公室')}</blockquote>
  {:else if draft.name==='report'}
   <h1>{$t('图书馆上半年工作报告')}</h1>
   <h2>{$t('一、读者服务')}</h2>
   <p>{$t('上半年新增阅览座位 120 个，周末开放时间延长两小时。')}</p>
  {:else}
   <h2>{$t('阅读笔记')}</h2>
   <p>{$t('一篇好的笔记，既保留原文的重点，也记录自己的思考。')}</p>
   <blockquote>{$t('先用自己的话，写下最重要的一点。')}</blockquote>
  {/if}
 </div>
</section>
<details class="doc-theme-css" open={!!draft.custom}>
 <summary>{$t('自定义 CSS')}</summary>
 <Textarea aria-label={$t('自定义 CSS')} bind:value={draft.custom} rows={4} spellcheck={false} placeholder={"#write h2 { color: #237765; }"}/>
</details>

<style>
 .doc-theme-heading,.doc-theme-controls,.doc-theme-heading button{display:flex;align-items:center}
 .doc-theme-heading{gap:6px;margin:20px 0 9px}
 .doc-theme-heading h3.settings-section-title{margin:0}
 .doc-theme-heading :global(.doc-theme-help){display:grid;place-items:center;width:22px;height:22px;margin:0 auto 0 -3px;padding:0;border:0;border-radius:5px;background:transparent;color:var(--color-secondary);cursor:help}
 .doc-theme-heading :global(.doc-theme-help:is(:hover,:focus-visible)){background:var(--color-hover);color:var(--color-ink)}
 :global(.doc-theme-tip){z-index:90;max-width:min(300px,calc(100vw - 24px));padding:9px 12px;border:1px solid var(--color-rule);border-radius:9px;background:var(--color-paper);color:var(--color-ink);font-size:13px;line-height:1.55;box-shadow:0 4px 18px #0002}
 .doc-theme-heading button{background:none;border:none;gap:5px;color:var(--color-secondary);padding:5px 7px;font-size:var(--text-caption);border-radius:6px}
 .doc-theme-heading button:hover{background:var(--color-selected);color:var(--color-ink)}
 .doc-theme-heading :global(svg){width:15px;height:15px}
 .doc-theme-card{background:var(--color-paper);border:1px solid var(--color-rule);border-radius:11px;overflow:hidden}
 .doc-theme-controls,.doc-preview-width{padding:12px 16px;gap:10px;border-bottom:1px solid var(--color-rule)}
 .doc-preview-width{display:flex;align-items:center;justify-content:space-between;font-size:var(--text-ui)}
 .doc-preview-width :global(.widths){width:190px;max-width:67%}
 .doc-theme-controls span{font-size:var(--text-caption);color:var(--color-secondary);margin-left:auto}
 .doc-theme-controls :global(.ui-select:first-child){width:min(40%,190px);min-width:0}
 .doc-theme-controls :global(.ui-select span){white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
 .doc-theme-controls :global(.ui-select:last-child){min-width:88px;width:88px}
 .theme-sample{font-size:var(--editor-font-size);min-height:0;padding:18px 22px;max-height:265px;overflow:auto;line-height:1.8}
 .doc-theme-card .theme-sample>:first-child{margin-top:0}
 .doc-theme-card .theme-sample>:last-child{margin-bottom:0}
 .doc-theme-card>p{padding:10px 16px;font-size:var(--text-caption);color:var(--color-secondary)}
 .doc-theme-css{margin:14px 0;color:var(--color-secondary);font-size:var(--text-caption)}
 .doc-theme-css summary{cursor:pointer;width:fit-content}
 .doc-theme-css :global(textarea){margin-top:10px;min-height:96px;width:100%;font:13px/1.5 var(--font-mono)}
 @media(max-width:540px){.doc-theme-controls span{display:none}.doc-theme-controls{justify-content:space-between}.doc-theme-controls :global(.ui-select:first-child){flex:1}}
</style>
