<script lang="ts">
 import MapFormat from './MapFormat.svelte';
 import {onMount} from 'svelte';
 import type {Editor} from '@tiptap/core';
 import {EditorState} from '@tiptap/pm/state';
 import {EditorView} from '@tiptap/pm/view';
 import {baseKeymap,toggleMark} from '@tiptap/pm/commands';
 import {history,undo,redo} from '@tiptap/pm/history';
 import {keymap} from '@tiptap/pm/keymap';
 import {Slice,Fragment} from '@tiptap/pm/model';
 import {hydrateImages} from '../lib/markdown';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import type {Section} from '../lib/document-map';

 export let editor:Editor;
 export let section:Section;
 export let path:string;
 export let writing:boolean;
 export let editable:boolean;
 export let edit:()=>void;
 export let close:()=>void;
 export let apply:(body:Fragment)=>void;
 export let x:number;
 export let y:number;
 export let color:string;
 export let panelWidth:number;
 export let panelHeight:number;
 let host:HTMLDivElement,dialog:HTMLDialogElement;
 let view:EditorView,state:EditorState;
 const {doc,schema}=editor.state;
 const body=doc.content.cut(section.from,section.to);
 const initial=body.size?doc.copy(body):schema.topNodeType.createAndFill()!;

 function finish(){
  const next=view.state.doc;
  if(next.eq(initial))close();
  else apply(next.content);
 }
 onMount(()=>{
  const modal=dialog,container=host;
  if(writing)modal.showModal();
  state=EditorState.create({doc:initial,plugins:writing?[
    history(),keymap({'Mod-z':undo,'Mod-Shift-z':redo,'Mod-y':redo,
     'Mod-b':toggleMark(schema.marks.bold),'Mod-i':toggleMark(schema.marks.italic)}),keymap(baseKeymap)
   ]:[]});
  view=new EditorView(host,{
   state,
   dispatchTransaction(tr){
    state=view.state.apply(tr);view.updateState(state);
    if(tr.docChanged&&host.querySelector('img[data-source][src=""]'))void hydrateImages(container,path,()=>container.isConnected)
   },
   attributes:{role:writing?'textbox':'region','aria-label':$t('正文')},
   editable:()=>writing,
   // Keep pasted headings in this section as text, never as new map nodes.
   handlePaste:(target,event)=>{
    const text=event.clipboardData?.getData('text/plain');
    if(!text)return true;
    const paragraphs=text.split(/\r?\n/).map(line=>schema.nodes.paragraph.create(null,line?schema.text(line):null));
    target.dispatch(target.state.tr.replaceSelection(new Slice(Fragment.fromArray(paragraphs),1,1)));
    return true
   },
   handleDrop:()=>true,
   handleDOMEvents:{click:(_,e)=>{
    if((e.target as Element).closest('a')){e.preventDefault();return true}
    return false
   }},
   handleKeyDown:(_,event)=>{
    if(event.isComposing)return false;
    if((event.metaKey||event.ctrlKey)&&event.key==='Enter'){finish();return true}
    return false
   }
  });
  void hydrateImages(container,path,()=>container.isConnected);
  if(writing)view.focus();
  return ()=>{view.destroy();modal?.close()};
 });
 function handleKey(event:KeyboardEvent){
  if(event.key==='Escape'&&!event.isComposing){
   event.preventDefault();event.stopPropagation();close();return
  }
  if((event.metaKey||event.ctrlKey)&&event.key.toLowerCase()==='s'&&!event.isComposing){
   event.preventDefault();finish()
  }
 }
</script>

{#if writing}
 <dialog bind:this={dialog} class="body-panel writing" bind:offsetHeight={panelHeight} style:width={panelWidth+'px'} style:left={x+'px'} style:top={y+'px'} style:--branch={color}
  aria-label={section.title} oncancel={close} onkeydown={handleKey}>
  {#if view}<MapFormat {view} {state} {path}/>{/if}
  <div class="body-content" bind:this={host}></div>
  <div class="body-actions">
   <button type="button" onclick={close}>{$t('取消')}</button>
   <button type="button" class="primary small" onclick={finish}>{$t('完成')}</button>
  </div>
 </dialog>
{:else}
 <aside class="body-panel" bind:offsetHeight={panelHeight} style:width={panelWidth+'px'} style:left={x+'px'} style:top={y+'px'} style:--branch={color} aria-label={section.title}>
  <div class="body-content" bind:this={host}></div>
  <div class="body-controls">
   {#if editable}<button type="button" title={$t('编辑正文')} aria-label={$t('编辑正文')} onclick={edit}>{@html icon('edit')}</button>{/if}
   <button type="button" title={$t('关闭')} aria-label={$t('关闭')} onclick={close}>{@html icon('close')}</button>
  </div>
 </aside>
{/if}

<style>
 .body-panel{position:absolute;z-index:2;background:var(--color-paper);border:1px solid color-mix(in srgb,var(--branch) 45%,var(--color-rule));border-radius:10px;box-shadow:0 3px 12px #1313200a;cursor:auto;padding:12px 30px 12px 14px;color:var(--color-ink);font-size:var(--text-ui);line-height:1.65;user-select:text;margin:0}
 .writing{position:fixed;inset:auto;padding:12px;box-shadow:0 8px 32px #1112}
 .writing::backdrop{background:#14142114}
 .body-content{max-height:min(220px,32vh);overflow:auto;overscroll-behavior:contain;overflow-wrap:anywhere}
 .body-content :global(.ProseMirror){outline:none;white-space:pre-wrap}
 .writing :global(.ProseMirror){min-height:95px;cursor:text}
 .body-content :global(:is(p,ul,ol,blockquote,pre)){margin:0 0 .65em}
 .body-content :global(:last-child){margin-bottom:0}
 .body-content :global(blockquote){padding-left:10px;border-left:3px solid var(--color-rule);color:var(--color-secondary)}
 .body-content :global(pre){white-space:pre-wrap;padding:7px;border-radius:5px;background:var(--color-hover)}
 .body-content :global(ul){list-style:disc}
 .body-content :global(ol){list-style:decimal}
 .body-content :global(img){max-width:100%;height:auto}
 .body-content :global(:is(ul,ol)){padding-left:20px}
 .body-content :global(:is(td,th)){border:1px solid var(--color-rule);padding:3px 6px}
 .body-content :global(a){color:var(--color-accent);text-decoration:underline}
 .body-controls{position:absolute;top:5px;right:4px;display:grid;gap:2px}
 .body-controls button{display:grid;place-items:center;width:22px;height:22px;min-height:0;padding:0;color:var(--color-secondary);border-radius:5px}
 .body-controls button:hover{background:var(--color-hover);color:var(--color-ink)}
 .body-controls :global(.icon){width:14px;height:14px}
 .body-actions{display:flex;justify-content:flex-end;gap:8px;margin-top:10px}
 .body-actions button{padding:5px 12px;font-size:var(--text-ui);min-height:28px;border-radius:6px}
</style>
