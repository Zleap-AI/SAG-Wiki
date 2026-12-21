<script lang="ts">
 import {onMount} from 'svelte';
 import {EditorState,TextSelection} from '@tiptap/pm/state';
 import {EditorView} from '@tiptap/pm/view';
 import type {Node as DocNode} from '@tiptap/pm/model';
 import {history,undo,redo} from '@tiptap/pm/history';
 import {keymap} from '@tiptap/pm/keymap';
 import {toggleMark} from '@tiptap/pm/commands';
 import MapFormat from './MapFormat.svelte';
 import {t} from '../lib/i18n';

 export let heading:DocNode;
 export let path:string;
 export let placeholder:string;
 export let finish:(heading?:DocNode)=>void;
 let host:HTMLDivElement,view:EditorView,state:EditorState;
 let warning=false,done=false,addressOpen=false;
 function accept(cancel=false){
  if(done)return;
  done=true;
  const next=view.state.doc.firstChild!;
  finish(cancel||heading.eq(next)||!next.textContent.trim()?undefined:next)
 }
 function keys(event:KeyboardEvent){
  if(event.isComposing)return;
  if(event.key==='Enter'||event.key==='Escape'){
   event.preventDefault();event.stopPropagation();accept(event.key==='Escape')
  }else if((event.metaKey||event.ctrlKey)&&event.key.toLowerCase()==='s')accept()
 }
 onMount(()=>{
  const schema=heading.type.schema;
  const doc=schema.topNodeType.create(null,heading);
  const simple=heading.childCount===1&&heading.firstChild!.isText&&!heading.firstChild!.marks.length;
  state=EditorState.create({doc,selection:TextSelection.create(doc, simple?1:heading.content.size+1,heading.content.size+1),plugins:[
   history(),keymap({'Mod-z':undo,'Mod-Shift-z':redo,'Mod-y':redo,'Mod-b':toggleMark(schema.marks.bold),'Mod-i':toggleMark(schema.marks.italic)})
  ]});
  view=new EditorView(host,{
   state,
   attributes:{role:'textbox','aria-label':$t('修改标题')},
   dispatchTransaction(tr){
    // A title is one inline sequence. Never flatten references, images or a mixed-format selection.
    warning=false;
    if(tr.docChanged){
     if(tr.doc.childCount!==1||tr.doc.firstChild!.type!==heading.type)warning=true;
     tr.mapping.maps.forEach((map,i)=>map.forEach((from,to)=>{
      if(from===to)return;
      const removed=tr.docs[i].slice(from,to).content;
      if(removed.childCount>1||!removed.firstChild?.isText)warning=true
     }));
     if(warning){view.updateState(view.state);return}
    }
    state=view.state.apply(tr);view.updateState(state)
   },
   handlePaste:(target,event)=>{
    const text=event.clipboardData?.getData('text/plain');
    if(text)target.dispatch(target.state.tr.insertText(text.replace(/[\r\n]+/g,' ')));
    return true
   },
   handleDrop:()=>true,
   handleDOMEvents:{click:(_,event)=>{if((event.target as Element).closest('a')){event.preventDefault();return true}return false}}
  });
  view.focus();
  return ()=>view.destroy()
 });
</script>
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="map-title" onkeydown={keys} onfocusout={event=>{
 if(!event.currentTarget.contains(event.relatedTarget as Node))accept()
}}>
 <div class="title-field" class:empty={state&&!state.doc.textContent} data-placeholder={placeholder} bind:this={host}></div>
 {#if view&&(!state.selection.empty||state.selection.$from.marks().some(m=>m.type.name==='link')||addressOpen)}
  <MapFormat {view} {state} {path} heading bind:addressOpen/>
 {/if}
 {#if warning}<div class="warning" role="alert">{$t('请分段修改标题，图片和引用请在文档中编辑。')}</div>{/if}
</div>
<style>
 .map-title{width:100%;min-width:0;position:relative;user-select:text;cursor:text;height:100%;display:flex;align-items:center}
 .title-field{position:relative;width:100%;overflow:auto;scrollbar-width:none;padding:0 8px}
 .title-field :global(.ProseMirror),.title-field :global(.ProseMirror > *){font:inherit;line-height:1.5;white-space:pre;margin:0;padding:0;border:0;outline:0;text-align:center;min-width:max-content}
 .title-field :global(strong){font-weight:800}
 .title-field :global(a){color:inherit;text-decoration:underline}
 .title-field :global(img){max-height:1em;max-width:2em}
 .title-field :global(.citation){font-size:.8em;padding:0 3px;color:inherit;pointer-events:none}
 .empty::before{content:attr(data-placeholder);position:absolute;inset:0;opacity:.55;text-align:center;pointer-events:none}
 .warning{position:absolute;top:calc(100% + 12px);left:50%;transform:translateX(-50%);width:245px;padding:8px 12px;font-size:12px;font-weight:400;border-radius:8px;background:var(--color-paper);border:1px solid var(--color-rule);color:var(--color-ink)}
</style>
