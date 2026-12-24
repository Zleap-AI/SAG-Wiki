<script lang="ts">
 import {Popover} from 'bits-ui';
 import {tick} from 'svelte';
 import {t} from '../lib/i18n';
 import {api} from '../lib/api';
 import {web} from '../lib/web-connection';
 import {icon} from '../lib/icons';
 import {currentTheme,documentSizes,loadTheme,saveDocumentTheme,themeOptions} from '../lib/document-theme';
 import PreviewWidth from './PreviewWidth.svelte';
 import Select from './ui/Select.svelte';

 export let width:string;
 export let onWidth:(value:string)=>void;
 export let size:number;
 export let onSize:(size:number)=>Promise<void>;
 export let onManage:()=>void;
 export let onError:(message:string)=>void;

 let open=false,pending=false,files:string[]=[],theme=currentTheme().name;
 $: items=themeOptions($t,files);
 async function opened(value:boolean){
  if(!value)return;
  theme=currentTheme().name;
  if(!web)try{files=await api<string[]>('list_document_themes')}
  catch(e){onError($t(String(e)))}
 }
 async function change(value:string|number){
  pending=true;
  try{
   if(typeof value==='number')await onSize(value);
   else{
    const file=await loadTheme(value);
    saveDocumentTheme({...currentTheme(),name:value},file.css);
   }
  }catch(e){theme=currentTheme().name;onError($t(String(e)))}
  finally{pending=false}
 }
 async function manage(){
  open=false;
  await tick();
  onManage();
 }
</script>

<Popover.Root bind:open onOpenChange={opened}>
 <Popover.Trigger type="button" class="icon-button reading-style-trigger" title={$t('阅读样式')} aria-label={$t('阅读样式')}>Aa</Popover.Trigger>
 <Popover.Portal>
  <Popover.Content class="reading-style-menu" align="end" sideOffset={8} collisionPadding={12} aria-label={$t('阅读样式')}>
   <div class="theme-row">
    <span>{$t('主题')}</span>
    <Select label={$t('主题')} {items} bind:value={theme} disabled={pending} onValueChange={change}/>
   </div>
   <div class="size-row">
    <span>{$t('字号')}</span>
    <div class="reading-options" role="group" aria-label={$t('字号')}>
     {#each documentSizes as n}
      <button type="button" disabled={pending} aria-label={n+' px'} aria-pressed={size===n} on:click={()=>change(n)}>{n}</button>
     {/each}
    </div>
   </div>
   <div class="size-row">
    <span>{$t('宽度')}</span>
    <PreviewWidth label={$t('宽度')} value={width} onChange={onWidth}/>
   </div>
   <div class="manage-row">
    <button type="button" disabled={pending} on:click={manage}><span>{$t('管理主题')}</span>{@html icon('chevron')}</button>
   </div>
  </Popover.Content>
 </Popover.Portal>
</Popover.Root>

<style>
 :global(.preview-head .reading-style-trigger){font-size:15px;font-weight:500;letter-spacing:-.03em}
 :global(.preview-head .reading-style-trigger[data-state=open]){color:var(--color-ink);background:var(--color-selected)}
 :global(.reading-style-menu){z-index:65;width:min(312px,calc(100vw - 24px));padding:14px 14px 6px;border:1px solid var(--color-rule);border-radius:12px;background:var(--color-paper);color:var(--color-ink);box-shadow:0 6px 24px #0002;font-size:var(--text-ui)}
 .theme-row,.size-row,.manage-row button{display:flex;align-items:center;justify-content:space-between;gap:10px}
 .theme-row :global(.ui-select),.size-row :global(.reading-options){width:67%;min-width:0}
 .theme-row :global(.ui-select span){white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
 .size-row{margin:12px 0}
 .manage-row{margin:0 -8px;padding-top:5px;border-top:1px solid var(--color-rule)}
 .manage-row button{width:100%;padding:8px;background:none;border:0;color:inherit;font-size:inherit;border-radius:6px}
 .manage-row button:hover{background:var(--color-hover)}
 .manage-row :global(svg){width:15px;height:15px;color:var(--color-secondary)}
</style>
