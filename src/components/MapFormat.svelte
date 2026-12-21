<script lang="ts">
 import {tick} from 'svelte';
 import type {EditorView} from '@tiptap/pm/view';
 import type {EditorState,Command} from '@tiptap/pm/state';
 import {toggleMark,wrapIn,lift,setBlockType} from '@tiptap/pm/commands';
 import {wrapInList,liftListItem} from '@tiptap/pm/schema-list';
 import {getMarkRange} from '@tiptap/core';
 import {isAllowedUri} from '@tiptap/extension-link';
 import {open} from '@tauri-apps/plugin-dialog';
 import {web} from '../lib/web-connection';
 import {relative} from '../lib/excerpts';
 import {icon} from '../lib/icons';
 import {t} from '../lib/i18n';

 export let view:EditorView;
 export let state:EditorState;
 export let path:string;
 export let heading=false;
 export let addressOpen=false;
 $: addressOpen=!!mode;
 let mode:'link'|'image'|null=null;
 let address='',error='';
 let field:HTMLInputElement;
 $: tools=[
  {name:'bold',label:$t('加粗')},{name:'italic',label:$t('斜体')},{name:'strike',label:$t('删除线')},{name:'link',label:$t('链接')},
  ...(heading?[]:[{name:'bulletList',label:$t('无序列表')},{name:'orderedList',label:$t('有序列表')},
   {name:'blockquote',label:$t('引用')},{name:'codeBlock',label:$t('代码块')},{name:'image',label:$t('插入图片')}])
 ];
 function active(s:EditorState,name:string){
  const {from,to,empty,$from}=s.selection;
  const mark=s.schema.marks[name];
  if(mark)return empty?!!mark.isInSet(s.storedMarks||$from.marks()):s.doc.rangeHasMark(from,to,mark);
  for(let i=$from.depth;i>0;i--)if($from.node(i).type.name===name)return true;
  return false
 }
 function command(s:EditorState,name:string):Command{
  const {marks,nodes}=s.schema;
  if(marks[name])return toggleMark(marks[name]);
  const enabled=active(s,name);
  if(name==='codeBlock'){
   const {from,to}=s.selection;
   let hasObject=false;
   s.doc.nodesBetween(from,to,node=>{if(node.isTextblock&&node.children.some(child=>!child.isText))hasObject=true});
   if(hasObject)return ()=>false;
   return setBlockType(enabled?nodes.paragraph:nodes.codeBlock)
  }
  if(name==='blockquote')return enabled?lift:wrapIn(nodes.blockquote);
  const {$from}=s.selection;
  for(let d=$from.depth;d>0;d--){
   if(['bulletList','orderedList'].includes($from.node(d).type.name)){
    if(enabled)return liftListItem(nodes.listItem);
    return (s,dispatch)=>{dispatch?.(s.tr.setNodeMarkup($from.before(d),nodes[name]));return true}
   }
  }
  return wrapInList(nodes[name])
 }
 function range(){
  const {selection,schema}=view.state;
  return selection.empty?getMarkRange(selection.$from,schema.marks.link)??selection:selection
 }
 async function format(name:string){
  if(name==='link'||name==='image'){
   mode=name;error='';address='';
   if(name==='link'){
    const {from,to}=range();
    view.state.doc.nodesBetween(from,to,node=>{
     const link=view.state.schema.marks.link.isInSet(node.marks);
     if(link)address=link.attrs.href
    });
   }
   await tick();field.focus();field.select();
  }else{
   command(view.state,name)(view.state,view.dispatch);
   view.focus()
  }
 }
 function dismiss(){mode=null;view.focus()}
 function apply(remove=false){
  const {tr,schema}=view.state;
  const url=address.trim();
  if(!remove&&!url)return;
  if(mode==='link'){
   if(!remove&&!isAllowedUri(url)){error=$t('链接地址无效');return}
   const {from,to}=range();
   const mark=schema.marks.link;
   tr.removeMark(from,to,mark);
   if(!remove){
    const link=mark.create({href:url});
    if(from===to)tr.replaceSelectionWith(schema.text(url,[link]),false);
    else tr.addMark(from,to,link)
   }
   tr.removeStoredMark(mark)
  }else{
   const src=url.replaceAll('\\','/').replace(/[% #()?]/g,c=>c==='('? '%28':c===')'?'%29':encodeURIComponent(c));
   tr.replaceSelectionWith(schema.nodes.image.create({src,alt:''}))
  }
  view.dispatch(tr.scrollIntoView());dismiss()
 }
 async function choose(){
  try{
   const file=await open({multiple:false,filters:[{name:$t('图片'),extensions:['png','jpg','jpeg','webp','gif','svg','avif','bmp','tif','tiff','heic','heif']}]});
   if(file){address=relative(path,file);apply()}
  }catch(e){error=String(e)}
 }
</script>
<div class="map-format" class:heading role="group" aria-label={$t('文档格式')}>
 {#if mode}
  {#if mode==='image'&&!web}
   <button type="button" title={$t('选择文件')} aria-label={$t('选择文件')} onclick={choose}>{@html icon('folder')}</button>
  {/if}
  <input bind:this={field} bind:value={address} aria-label={mode==='link'?$t('链接地址'):$t('图片路径')} placeholder={mode==='link'?$t('链接地址'):$t('图片路径')}
   oninput={()=>error=''} onkeydown={event=>{
    if(event.isComposing)return;
    if(event.key==='Escape'||event.key==='Enter'){
     event.preventDefault();event.stopPropagation();
     if(event.key==='Escape')dismiss();else apply()
    }
   }}/>
  {#if mode==='link'&&active(state,'link')}
   <button type="button" title={$t('移除')} aria-label={$t('移除')} onclick={()=>apply(true)}>{@html icon('delete')}</button>
  {/if}
  <button type="button" title={$t('应用')} aria-label={$t('应用')} disabled={!address.trim()} onclick={()=>apply()}>{@html icon('check')}</button>
  <button type="button" title={$t('取消')} aria-label={$t('取消')} onclick={dismiss}>{@html icon('close')}</button>
  {#if error}<span role="alert">{error}</span>{/if}
 {:else}
  {#each tools as tool}
   {#if tool.name==='bulletList'||tool.name==='image'}<i></i>{/if}
   <button type="button" title={tool.label} aria-label={tool.label} aria-pressed={active(state,tool.name)}
    disabled={['link','image'].includes(tool.name)?!!state.selection.$from.parent.type.spec.code:!command(state,tool.name)(state)}
    onmousedown={event=>event.preventDefault()} onclick={()=>format(tool.name)}>{@html icon(tool.name)}</button>
  {/each}
 {/if}
</div>
<style>
 .map-format{display:flex;align-items:center;flex-wrap:wrap;gap:2px;border-bottom:1px solid var(--color-rule);padding:0 0 7px;margin:0 0 10px;color:var(--color-secondary);font-size:var(--text-ui);font-weight:400;line-height:1.4}
 .map-format.heading{position:absolute;bottom:calc(100% + 10px);left:50%;transform:translateX(-50%);border:1px solid var(--color-rule);background:var(--color-paper);border-radius:9px;padding:4px;box-shadow:0 3px 14px #15172012;margin:0;width:max-content;max-width:300px}
 .map-format button{display:grid;place-items:center;min-height:0;width:29px;height:28px;border-radius:5px;padding:0;color:inherit}
 .map-format button:hover:not(:disabled),.map-format button[aria-pressed=true]{color:var(--color-ink);background:var(--color-hover)}
 .map-format button:disabled{opacity:.4;cursor:default}
 .map-format button :global(.icon){width:16px;height:16px}
 i{width:1px;background:var(--color-rule);height:16px;margin:0 4px}
 input{flex:1;min-width:0;width:172px;height:28px;font-size:var(--text-ui);padding:0 6px;color:var(--color-ink)}
 span{width:100%;font-size:12px;overflow-wrap:anywhere;color:var(--color-ink)}
</style>
