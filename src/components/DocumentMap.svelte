<script lang="ts">
 import {onMount,tick} from 'svelte';
 import type {Editor} from '@tiptap/core';
 import type {Transaction} from '@tiptap/pm/state';
 import type {Fragment,Node as DocNode} from '@tiptap/pm/model';
 import {closeHistory} from '@tiptap/pm/history';
 import {draftPosition,layout,sections,type MapNode,type NewHeading} from '../lib/document-map';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {basename} from '../lib/domain';
 import MapTitle from './MapTitle.svelte';
 import MapBody from './MapBody.svelte';

 export let editor:Editor;
 export let editable:boolean;
 export let path:string;
 export let onClose:()=>void;
 const colors=['#8b72d7','#4487de','#269c87','#e19738'];
 let canvas:HTMLDivElement,confirm:HTMLDialogElement;
 let width=0,height=0,scale=1,x=0,y=0,fitted=true;
 let dragging:{left:number;top:number;startX:number;startY:number}|null=null;
 let collapsed=new Set<number>();
 let current:number|null=null;
 let preview=false,panelHeight=0;
 let draft:NewHeading|undefined;
 let renaming=false,writing=false,help=false;
 let returnTo:number,expandForDraft=false;
 let doc=editor.state.doc;
 let canUndo=editor.can().undo(),canRedo=editor.can().redo();
 $: map=layout(sections(doc,basename(path).replace(/\.md$/i,''),draft),expandForDraft?new Set([...collapsed].filter(id=>id!==returnTo)):collapsed,width<1060);
 $: selected=map.nodes.find(node=>node.pos===current);
 $: typing=!!draft||renaming;
 $: if(fitted&&width&&height)fit(map,width,height);
 $: if(!editable)writing=false;

 function fit(graph:typeof map,w:number,h:number){
  scale=Math.max(.001,Math.min(1.25,(w-36)/(graph.width+60),(h-126)/(graph.height+12)));
  x=Math.round(Math.min((w-graph.width*scale)/2,w-(graph.width+60)*scale-6));
  y=Math.round((h-22-graph.height*scale)/2);
 }
 function zoom(factor:number,px=width/2,py=height/2){
  fitted=false;
  const next=Math.max(Math.min(scale,.2),Math.min(2.8,scale*factor));
  x=px-(px-x)*next/scale;y=py-(py-y)*next/scale;scale=next
 }
 function wheel(event:WheelEvent){
  if((event.target as Element).closest('aside,dialog,input,.map-title'))return;
  event.preventDefault();
  const box=canvas.getBoundingClientRect();
  zoom(Math.exp(-event.deltaY*.0014),event.clientX-box.left,event.clientY-box.top)
 }
 function startDrag(event:PointerEvent){
  if(event.button!==0||(event.target as Element).closest('button,input,aside,dialog,.map-tools,.map-title'))return;
  dragging={left:event.clientX-x,top:event.clientY-y,startX:event.clientX,startY:event.clientY};
  canvas.setPointerCapture(event.pointerId)
 }
 function drag(event:PointerEvent){
  if(!dragging)return;
  fitted=false;x=event.clientX-dragging.left;y=event.clientY-dragging.top
 }
 function stopDrag(event:PointerEvent){
  if(dragging&&Math.hypot(event.clientX-dragging.startX,event.clientY-dragging.startY)<4)select(null);
  dragging=null
 }
 function select(pos:number|null){
  preview=false;
  current=pos;help=false;
  canvas.focus({preventScroll:true})
 }
 function fold(pos:number){
  if(collapsed.has(pos))collapsed.delete(pos);else collapsed.add(pos);
  collapsed=collapsed;
  select(pos)
 }
 function drawPath(parent:MapNode,node:MapNode,from:number,to:number){
  const start=parent.x+parent.width,mid=(start+node.x)/2;
  return 'M'+start+' '+from+' C'+mid+' '+from+' '+mid+' '+to+' '+node.x+' '+to;
 }
 function commit(tr:Transaction,pos:number|null){
  collapsed=new Set([...collapsed].flatMap(id=>{
   const mapped=tr.mapping.mapResult(id);
   return mapped.deleted?[]:[mapped.pos]
  }));
  editor.view.dispatch(closeHistory(tr));
  select(pos)
 }
 function history(redo:boolean){
  collapsed=new Set();
  if(redo)editor.commands.redo();else editor.commands.undo();
  select(null)
 }
 onMount(()=>{
  function sync(){
   doc=editor.state.doc;
   canUndo=editor.can().undo();canRedo=editor.can().redo()
  }
  editor.on('update',sync);
  const resize=new ResizeObserver(()=>{
   width=canvas.clientWidth;height=canvas.clientHeight;
  });
  resize.observe(canvas);
  canvas.focus({preventScroll:true});
  return ()=>{resize.disconnect();editor.off('update',sync)}
 });

 async function begin(node:MapNode,mode:'child'|'peer'|'rename'){
  if(!editable||typing)return;
  preview=false;returnTo=node.pos;
  if(scale<.95)zoom(1/scale,x+(node.x+node.width/2)*scale,y+node.y*scale);
  help=false;
  if(mode==='rename'){
   renaming=true;current=node.pos;
  }else{
   const child=mode==='child';
   expandForDraft=child&&collapsed.has(node.pos);
   draft={at:node.end,level:child?(node.children.at(-1)?.level??node.level+1):node.level,title:child?$t('新子标题'):$t('新同级标题')};
   current=draftPosition;
  }
  await tick();
  const field=canvas.querySelector('.map-title')!.getBoundingClientRect(),box=canvas.getBoundingClientRect();
  const center=(field.left+field.right)/2;
  const margin=Math.min(174,box.width/2);
  if(center>box.right-margin)x-=center-box.right+margin;
  if(center<box.left+margin)x+=box.left+margin-center;
  if(field.bottom>box.bottom-68)y-=field.bottom-box.bottom+68;
  if(field.top<box.top+118)y+=box.top+118-field.top;
 }
 function finishTitle(heading?:DocNode){
  const adding=draft,expand=expandForDraft;
  draft=undefined;renaming=false;expandForDraft=false;
  if(!heading||!editable){select(returnTo);return}
  const {tr}=editor.state;
  if(adding){
   if(expand)collapsed.delete(returnTo);
   commit(tr.insert(adding.at,heading),adding.at)
  }else{
   commit(tr.replaceWith(returnTo+1,selected!.from-1,heading.content),returnTo)
  }
 }
 function remove(){
  const node=selected!;
  if(node.hasBody||node.children.length)confirm.showModal();
  else deleteSection()
 }
 function deleteSection(){
  const node=selected!;
  commit(editor.state.tr.delete(node.pos,node.end),null)
 }
 function applyBody(fragment:Fragment){
  const {pos,from,to}=selected!;
  writing=false;
  commit(editor.state.tr.replaceWith(from,to,fragment),pos)
 }
 function keys(event:KeyboardEvent){
  const mod=event.metaKey||event.ctrlKey;
  if((typing||writing||confirm.open)&&mod&&['k','n'].includes(event.key.toLowerCase())){
   event.preventDefault();event.stopPropagation();return
  }
  if(event.isComposing||typing||writing||confirm.open||event.defaultPrevented)return;
  if(event.key==='Escape'){
   if(help)help=false;else if(preview)preview=false;else if(selected)select(null);else onClose()
  }else if(editable&&mod&&event.key.toLowerCase()==='z')history(event.shiftKey);
  else if(editable&&selected){
   if(event.key==='Tab'&&!event.shiftKey&&selected.level<6)void begin(selected,'child');
   else if(event.key==='Enter'&&mod&&selected.pos>=0)writing=true;
   else if(event.key==='Enter'&&selected.depth&&event.target===canvas)void begin(selected,'peer');
   else if((event.key==='Delete'||event.key==='Backspace')&&selected.depth&&!event.repeat)remove();
   else return
  }else return;
  event.preventDefault();event.stopPropagation()
 }

 $: panelNode=preview||writing?selected:undefined;
 $: panelWidth=Math.min(writing?380:300,width-24);
 $: panelX=selected?Math.max(12,Math.min(width-panelWidth-12,x+(selected.x+selected.width/2)*scale-panelWidth/2)):0;
 $: panelY=selected?y+(selected.y+selected.height/2)*scale+17:0;
 $: lift=panelNode?Math.max(0,panelY+panelHeight-height+(width<600?116:70)):0;

 // Nodes at each depth are in reading order. Use the next gap in that column first.
 $: rowY=(()=>{
  const moved=new Map<MapNode,number>();
  const nextTop:number[]=[];
  if(panelNode)for(const node of map.nodes){
   if(node.y<=panelNode.y)continue;
   const top=node.y-node.height/2;
   let target=Math.max(top,nextTop[node.depth]??top);
   if(x+node.x*scale<panelX+panelWidth+8&&x+(node.x+node.width+30)*scale>panelX-8
      &&y+(target+node.height)*scale>panelY-8){
    target=Math.max(target,(panelY+panelHeight+12-y)/scale)
   }
   if(target>top){
    moved.set(node,target+node.height/2);
    nextTop[node.depth]=target+node.height+12
   }
  }
  return (node:MapNode)=>moved.get(node)??node.y
 })();
</script>
<!-- The interactive canvas owns keyboard navigation and pointer panning. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex a11y_no_noninteractive_element_interactions -->
<div class="document-map" role="application" aria-label={$t('文档结构导图')} tabindex="0" bind:this={canvas}
 onkeydown={keys} onwheel={wheel} onpointerdown={startDrag} onpointermove={drag} onpointerup={stopDrag} onpointercancel={()=>dragging=null} class:dragging={!!dragging}>
 <div class="map-top map-tools">
  <button type="button" onclick={onClose}>{@html icon('back')}{$t('返回文档')}</button>
  {#if editable}
   <button type="button" title={$t('撤销')} aria-label={$t('撤销')} disabled={!canUndo} onclick={()=>history(false)}>{@html icon('undo')}</button>
   <button type="button" title={$t('重做')} aria-label={$t('重做')} disabled={!canRedo} onclick={()=>history(true)}>{@html icon('redo')}</button>
  {/if}
 </div>
 <div class="map-world" style:transform={'translate('+x+'px,'+(y-lift)+'px) scale('+scale+')'}>
  <svg class="map-lines" aria-hidden="true">
   {#each map.nodes as node}
    {#if node.parent}
     <path d={drawPath(node.parent,node,rowY(node.parent),rowY(node))} stroke={colors[node.branch]} stroke-width={node.depth===1?2.5:1.7} stroke-opacity=".8" fill="none" />
    {/if}
   {/each}
  </svg>
  {#each map.nodes as node (node.pos)}
   <div class="map-node" class:chosen={current===node.pos} class:typing={typing&&current===node.pos} data-depth={node.depth} style:--branch={colors[node.branch]}
    style:left={node.x+'px'} style:top={rowY(node)+'px'} style:width={node.width+'px'} style:height={node.height+'px'}>
    {#if typing&&current===node.pos}
     <MapTitle {path} heading={draft?editor.schema.nodes.heading.create({level:draft.level}):node.heading!}
      placeholder={draft?.title??''} finish={finishTitle}/>
    {:else}
     <button type="button" class="node-label" title={node.title} aria-pressed={current===node.pos}
      onclick={e=>{if(e.detail<2)select(current===node.pos?null:node.pos)}}
      ondblclick={()=>{if(node.pos>=0)void begin(node,'rename')}}>
      <span>{#if !node.heading}{node.title}{:else if node.title}{#each node.heading.children as part}{#if part.isText}<span
       class:bold={!!editor.schema.marks.bold.isInSet(part.marks)} class:italic={!!editor.schema.marks.italic.isInSet(part.marks)}
       class:strike={!!editor.schema.marks.strike.isInSet(part.marks)} class:link={!!editor.schema.marks.link.isInSet(part.marks)}>{part.text}</span>{/if}{/each}{:else}{$t('未命名')}{/if}</span>
     </button>
     <div class="node-controls">
      {#if node.depth&&node.children.length}
       <button type="button" class="branch-toggle" aria-label={$t(collapsed.has(node.pos)?'展开':'折叠')} aria-expanded={!collapsed.has(node.pos)} onclick={()=>fold(node.pos)}>{@html icon(collapsed.has(node.pos)?'chevron':'minimize')}</button>
      {/if}
      {#if editable&&current===node.pos&&node.level<6}
       <button type="button" class="quick-child" title={$t('添加子节点')} aria-label={$t('添加子节点')} onclick={()=>begin(node,'child')}>{@html icon('plus')}</button>
      {/if}
     </div>
     {#if current===node.pos&&node.pos>=0&&node.hasBody}
      <button type="button" class="preview-body" title={$t('正文预览')} aria-label={$t('正文预览')} aria-expanded={preview} onclick={()=>preview=!preview}>{@html icon('file')}</button>
     {/if}
    {/if}
   </div>
  {/each}
 </div>
 {#if selected&&(preview||writing)}
  {#key selected.pos+':'+writing}
   <MapBody {editor} section={selected} {path} {writing} {editable}
    color={colors[selected.branch]} {panelWidth} bind:panelHeight
    x={panelX+(writing?canvas.getBoundingClientRect().left:0)} y={panelY-lift+(writing?canvas.getBoundingClientRect().top:0)}
    edit={()=>writing=true} apply={applyBody} close={()=>{if(writing)writing=false;else preview=false}}/>
  {/key}
 {/if}
 <div class="map-zoom map-tools">
  <button type="button" title={$t('缩小')} aria-label={$t('缩小')} onclick={()=>zoom(.86)}>{@html icon('minimize')}</button>
  <button type="button" class="percentage" onclick={()=>zoom(1/scale)}>{Math.round(scale*100)}%</button>
  <button type="button" title={$t('放大')} aria-label={$t('放大')} onclick={()=>zoom(1/.86)}>{@html icon('plus')}</button>
  <button type="button" title={$t('适应画布')} aria-label={$t('适应画布')} onclick={()=>{fitted=true;fit(map,width,height)}}>{@html icon('maximize')}</button>
 </div>
 {#if selected&&editable&&!typing}
  <div class="map-actions map-tools">
   <button type="button" disabled={selected.level===6} title={$t('添加子节点')+' (Tab)'} aria-label={$t('子节点')} onclick={()=>begin(selected!,'child')}>{@html icon('plus')}<span>{$t('子节点')}</span></button>
   <button type="button" disabled={!selected.depth} title={$t('同级节点')+' (Enter)'} aria-label={$t('同级节点')} onclick={()=>begin(selected!,'peer')}>{@html icon('bulletList')}<span>{$t('同级节点')}</span></button>
   <button type="button" disabled={selected.pos<0} title={$t('修改标题')} aria-label={$t('修改标题')} onclick={()=>begin(selected!,'rename')}>{@html icon('edit')}<span>{$t('改名')}</span></button>
   <button type="button" disabled={selected.pos<0} title={$t(selected.hasBody?'编辑正文':'添加正文')} aria-label={$t(selected.hasBody?'编辑正文':'添加正文')} onclick={()=>writing=true}>{@html icon('file')}<span>{$t(selected.hasBody?'编辑正文':'添加正文')}</span></button>
   <button type="button" class="remove" disabled={!selected.depth} title={$t('删除节点')} aria-label={$t('删除节点')} onclick={remove}>{@html icon('delete')}<span>{$t('删除')}</span></button>
  </div>
 {/if}
 {#if editable}
  <button type="button" class="map-help" aria-label={$t('快捷键')} aria-expanded={help} onclick={()=>help=!help}>{@html icon('help')}<span>{$t('快捷键')}</span></button>
  {#if help}
   <div class="map-shortcuts map-tools">
    {$t('子节点')}<span>Tab</span>{$t('同级节点')}<span>Enter</span>
    {$t('编辑正文')}<span>Ctrl / ⌘ Enter</span>{$t('删除节点')}<span>Delete / ⌫</span>
    {$t('返回文档')}<span>Esc</span>
   </div>
  {/if}
 {/if}
 <dialog class="map-confirm" bind:this={confirm} aria-label={$t('删除节点')}>
  <h3>{$t('删除节点')}</h3>
  <p>{$t(selected?.children.length?'将删除「{value0}」及其所有子节点和正文。':'将删除「{value0}」及其正文。',{value0:selected?.title})}</p>
  <div><button type="button" onclick={()=>confirm.close()}>{$t('取消')}</button><button type="button" onclick={()=>{confirm.close();deleteSection()}}>{$t('删除')}</button></div>
 </dialog>
</div>
<style>
 :global(.wysiwyg-editor:has(.document-map)>.document-question),:global(.wysiwyg-editor:has(.document-map)>.editor-footer){display:none}
 .document-map{position:relative;flex:1;overflow:hidden;min-height:0;container-type:inline-size;background:radial-gradient(circle,color-mix(in srgb,var(--color-ink) 11%,transparent) .65px,transparent 1px) 0 0/20px 20px,var(--color-paper);cursor:grab;user-select:none;touch-action:none;outline:none}
 .dragging{cursor:grabbing}
 .map-world{z-index:1;position:absolute;transform-origin:0 0}
 .map-lines{position:absolute;overflow:visible;width:1px;height:1px;pointer-events:none}
 .map-node{display:flex;align-items:center;position:absolute;transform:translateY(-50%);font-size:15px;font-weight:500;line-height:1.35;color:var(--color-ink);background:var(--color-paper);border:1px solid var(--color-window-border);border-radius:9px;box-shadow:0 1px 3px #13132006}
 .map-node[data-depth="0"]{font-weight:600;font-size:20px;background:var(--color-ink);color:var(--color-paper);border-color:transparent;border-radius:13px;box-shadow:0 2px 6px #12121d17}
 .map-node[data-depth="1"]{font-weight:600;font-size:16px;background:color-mix(in srgb,var(--branch) 13%,var(--color-paper));border-color:color-mix(in srgb,var(--branch) 35%,var(--color-paper));color:color-mix(in srgb,var(--branch) 57%,var(--color-ink));border-radius:11px}
 .map-node:not([data-depth="0"],[data-depth="1"],[data-depth="2"]){font-size:14px;border-radius:7px;background:color-mix(in srgb,var(--branch) 6%,var(--color-paper));border-color:color-mix(in srgb,var(--branch) 24%,var(--color-paper))}
 .map-node:hover{box-shadow:0 0 0 3px color-mix(in srgb,var(--branch) 13%,transparent)}
 .chosen{outline:2px solid var(--branch);outline-offset:3px}
 .map-node .node-label{display:flex;align-items:center;justify-content:center;white-space:nowrap;width:100%;height:100%;color:inherit;font:inherit;min-width:0;padding:0 10px}
 .node-label>span{overflow:hidden;text-overflow:ellipsis}
 .node-label .bold{font-weight:800}
 .node-label .italic{font-style:italic}
 .node-label .strike{text-decoration:line-through}
 .node-label .link{text-decoration:underline;text-underline-offset:3px}
 .node-label .strike.link{text-decoration:underline line-through}
 .map-node.typing{z-index:2}
 .node-controls{position:absolute;top:50%;left:calc(100% + 9px);transform:translateY(-50%);display:flex;align-items:center;gap:4px}
 .map-node .node-controls button{background:var(--color-paper);color:var(--branch);border:1.5px solid var(--branch);border-radius:50%;width:18px;height:18px;min-height:0;display:grid;place-items:center;position:relative;flex:none;padding:0}
 .branch-toggle :global(.icon){width:12px;height:12px;stroke-width:2.2}
 .node-controls .branch-toggle:hover,.map-node .node-controls .quick-child{background:var(--branch);color:white}
 .node-controls button.quick-child{width:21px;height:21px;box-shadow:0 0 0 1px var(--color-paper)}
 .map-node:has(.preview-body) .node-label{padding-right:32px}
 .map-node .preview-body{position:absolute;right:4px;display:grid;place-items:center;width:24px;height:24px;min-height:0;padding:0;border-radius:5px;color:inherit;opacity:.72}
 .preview-body:is(:hover,[aria-expanded=true]){opacity:1}
 .preview-body:hover{background:color-mix(in srgb,currentColor 9%,transparent)}
 .preview-body :global(.icon){width:15px;height:15px}
 .node-controls button:first-child:before{content:"";position:absolute;width:9px;right:100%;top:calc(50% - .75px);border-top:1.5px solid var(--branch)}
 .quick-child :global(.icon){width:15px;height:15px;stroke-width:2.5}
 .quick-child:hover{filter:brightness(.92)}
 .map-tools,.map-help{position:absolute;z-index:3;background:var(--color-paper);border:1px solid var(--color-rule);box-shadow:0 2px 10px #1b1b290d;border-radius:10px;padding:4px;cursor:default;font-size:var(--text-ui);display:flex;align-items:center;gap:2px;white-space:nowrap}
 .map-tools button,.map-help{display:flex;align-items:center;justify-content:center;padding:0 8px;min-height:30px;gap:5px;color:var(--color-ink);border-radius:6px}
 .map-tools button:hover,.map-help:hover{background:var(--color-hover)}
 .map-tools :global(.icon),.map-help :global(.icon){width:16px;height:16px}
 .map-tools button:disabled{opacity:.3;background:none;cursor:default}
 .map-top{left:16px;top:14px}
 .map-zoom{bottom:18px;left:16px}
 .percentage{min-width:52px}
 .map-actions{bottom:18px;left:50%;transform:translateX(-50%);box-shadow:0 3px 16px #1b1b2912}
 .map-actions .remove:enabled{color:#cf3939}
 .map-actions .remove:enabled:hover{background:#dc393912}
 .map-help{bottom:22px;right:16px;color:var(--color-secondary);cursor:pointer}
 .map-shortcuts{display:grid;grid-template-columns:auto auto;bottom:64px;right:16px;gap:8px 24px;padding:15px}
 .map-shortcuts span{text-align:right;color:var(--color-secondary)}
 .map-confirm{width:min(380px,90vw);padding:22px 22px 16px;margin:auto;background:var(--color-paper);color:var(--color-ink);border:1px solid var(--color-rule);border-radius:14px;box-shadow:0 12px 50px #12121c1c;cursor:default}
 .map-confirm::backdrop{background:#10101840}
 .map-confirm h3{margin:0;font-size:16px;font-weight:600}
 .map-confirm p{margin:12px 0 24px;font-size:14px;line-height:1.6;overflow-wrap:anywhere;color:var(--color-secondary)}
 .map-confirm>div{display:flex;justify-content:flex-end;gap:9px}
 .map-confirm button{padding:0 16px;height:32px;border:1px solid var(--color-rule);border-radius:7px;background:var(--color-paper);font-size:var(--text-ui);color:var(--color-ink)}
 .map-confirm button:last-child{background:#ca3737;border-color:#ca3737;color:white}
 @container(max-width:880px){.map-actions span,.map-help span{display:none}}
 @container(max-width:600px){.map-zoom{bottom:66px;left:8px}.map-help{right:8px;bottom:70px}.map-shortcuts{bottom:110px}}
</style>
