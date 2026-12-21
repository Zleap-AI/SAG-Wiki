<script lang="ts">
 import {afterDocumentPaint,type DocumentTrace} from '../lib/document-performance';
 import DocumentFold from './DocumentFold.svelte';
 import {t} from '../lib/i18n';
 import {basename} from '../lib/domain';
 import type {NoteSourceStatus} from '../lib/types';
 import type {Node as ProseMirrorNode} from '@tiptap/pm/model';
 import Select from "./ui/Select.svelte";
 import DocumentMap from './DocumentMap.svelte';
 import DocumentOutline from './DocumentOutline.svelte';
 import{Button}from 'bits-ui';
 import './editor.css';
 import{icon}from '../lib/icons';
 import{MermaidCodeBlock}from '../lib/mermaid';
 import{mathExtensions}from '../lib/math';
 import{BoundedTableKit,BoundedTaskList,TaskItem}from '../lib/markdown-extensions';
 import{onMount,onDestroy}from 'svelte';import{Editor,Extension}from '@tiptap/core';import{Plugin,PluginKey}from '@tiptap/pm/state';import{Decoration,DecorationSet}from '@tiptap/pm/view';import{editorMatches}from '../lib/search-highlights';import type{TextMatch}from '../lib/search-highlights';import MatchNavigation from './MatchNavigation.svelte';import StarterKit from '@tiptap/starter-kit';import{Markdown}from '@tiptap/markdown';import Placeholder from '@tiptap/extension-placeholder';import{LocalImage,splitFrontmatter,protectHtml,restoreHtml,hydrateImages}from '../lib/markdown';
 export let performanceTrace:DocumentTrace|undefined=undefined;
 export let editable=true;
 export let noteSources:NoteSourceStatus[]=[];
 export let onCitation:((source:NoteSourceStatus)=>void)|undefined=undefined;
 let disposed=false;
 export let searchTerms:string[]=[];export let body='';export let path='';export let initialMatch=0;export let onChange:(body:string)=>void=()=>{};
 let folded=false,mapOpen=false;
 let host:HTMLDivElement;let editor:Editor;let style='paragraph';let active:string[]=[];let canUndo=false,canRedo=false;
 const modelReady=performanceTrace?.stage('model');const original=splitFrontmatter(body);modelReady?.();
 $:formatGroups=[
  [{name:'bold',label:$t("加粗")},{name:'italic',label:$t("斜体")},{name:'strike',label:$t("删除线")}],
  [{name:'bulletList',label:$t("无序列表")},{name:'orderedList',label:$t("有序列表")},{name:'blockquote',label:$t("引用")},{name:'codeBlock',label:$t("代码块")}]
 ];
 let matchCount=0,matchIndex=0;
 const matchKey=new PluginKey<{matches:TextMatch[];index:number}>('search-highlights');
 const highlights=Extension.create({name:'searchHighlights',addProseMirrorPlugins(){return [new Plugin({key:matchKey,
  state:{init:(_,state)=>({matches:editorMatches(state.doc,searchTerms),index:0}),apply(tr,value){const matches=tr.docChanged?editorMatches(tr.doc,searchTerms):value.matches;return {matches,index:tr.getMeta(matchKey)??Math.min(value.index,Math.max(0,matches.length-1))}}},
  props:{decorations(state){const {matches,index}=matchKey.getState(state)!;return DecorationSet.create(state.doc,matches.map((match,i)=>Decoration.inline(match.from,match.to,{class:'search-hit'+(i===index?' active':''),'data-search-match':String(i)})))}}
 })]}});
 function selectMatch(next:number){if(!matchCount)return;const index=(next+matchCount)%matchCount;editor.view.dispatch(editor.state.tr.setMeta(matchKey,index));const match=host.querySelector<HTMLElement>(`[data-search-match="${index}"]`)!;const diagram=match.closest('.mermaid-code-block');if(diagram&&diagram.querySelector('pre')!.hidden){
  if(!editable){diagram.scrollIntoView({block:'center'});return;}
  diagram.querySelector<HTMLButtonElement>('button')!.click();
 }match.scrollIntoView({block:'center'});}
 function update(){style=[1,2,3].find(level=>editor.isActive('heading',{level}))?.toString()||'paragraph';active=['bold','italic','strike','bulletList','orderedList','blockquote','codeBlock'].filter(name=>editor.isActive(name));canUndo=editor.can().undo();canRedo=editor.can().redo();}
 function format(name:string){const c=editor.chain().focus();switch(name){case'bold':c.toggleBold().run();break;case'italic':c.toggleItalic().run();break;case'strike':c.toggleStrike().run();break;case'bulletList':c.toggleBulletList().run();break;case'orderedList':c.toggleOrderedList().run();break;case'blockquote':c.toggleBlockquote().run();break;case'codeBlock':c.toggleCodeBlock().run();break;case'undo':c.undo().run();break;case'redo':c.redo().run();break;}update();}
 function attributes(allowEditing:boolean,label:string):Record<string,string>{
  return allowEditing?{role:'textbox','aria-label':label,'aria-multiline':'true'}:{role:'region','aria-label':label};
 }
 function loadImages(currentPath:string){void hydrateImages(host,currentPath,()=>!disposed&&path===currentPath);}
 function citationDecorations(doc:ProseMirrorNode,sources:NoteSourceStatus[]){
  const byId=new Map(sources.map(status=>[status.source.id,status]));
  const marks:Decoration[]=[];
  doc.descendants((node,pos,parent)=>{
   if(node.type.spec.code||node.type.name==='codeBlock')return false;
   if(!node.text||parent?.type.spec.code||node.marks.some(m=>m.type.name==='link'||m.type.spec.code))return;
   // Skip raw TeX in editors that have not converted it to math nodes.
   for(const match of node.text.matchAll(/\$\$[\s\S]*?\$\$|\$[^$\n]+\$|\[([1-9]\d*)\](?![(:])/g)){
    if(!match[1])continue;
    const status=byId.get(Number(match[1]));
    if(!status)continue;
    const {source,state}=status;
    const name=basename(source.display_path||source.path);
    const text=(status.current_text||source.text).trim().slice(0,180);
    const from=pos+match.index!,to=from+match[0].length;
    // Keep [n] in the document model and only style the digits in reading mode.
    marks.push(Decoration.inline(from,from+1,{hidden:'hidden'}),
     Decoration.inline(from+1,to-1,{nodeName:'button',type:'button',class:'citation','data-note-citation':match[1],
      'data-state':state,title:name+'\n'+text,'aria-label':match[1]+' · '+name}),
     Decoration.inline(to-1,to,{hidden:'hidden'}));
   }
  });
  return DecorationSet.create(doc,marks);
 }
 function clickCitation(_:unknown,event:MouseEvent){
  const button=(event.target as Element).closest<HTMLElement>('[data-note-citation]');
  if(!button)return false;
  const status=noteSources.find(s=>s.source.id===Number(button.dataset.noteCitation));
  if(!status)return false;
  onCitation?.(status);
  return true;
 }
 onMount(()=>{const initialized=performanceTrace?.stage('editor-init');editor=new Editor({element:host,editable,extensions:[highlights,StarterKit.configure({codeBlock:false,link:{openOnClick:false}}),MermaidCodeBlock,Markdown,...BoundedTableKit,LocalImage,BoundedTaskList,TaskItem.configure({nested:true}),...mathExtensions,Placeholder.configure({placeholder:()=>$t("开始写作，也可以直接粘贴 Markdown…")})],content:protectHtml(original.body),contentType:'markdown',editorProps:{attributes:attributes(editable,$t("文档正文")),handlePaste:(_view,event)=>{if(!editable)return false;const text=event.clipboardData?.getData('text/plain');if(!text||event.clipboardData?.getData('text/html'))return false;event.preventDefault();editor.chain().focus().insertContent(text,{contentType:'markdown'}).run();return true;}},onUpdate:()=>{if(!editable)return;onChange(original.prefix+restoreHtml(editor.getMarkdown()));update();loadImages(path)},onSelectionUpdate:update,onTransaction:({editor:current})=>{const value=matchKey.getState(current.state)!;matchCount=value.matches.length;matchIndex=value.index;}});
 // Complete editor normalization (including its trailing paragraph) without treating it as a user edit.
 editor.view.dispatch(editor.state.tr.setMeta('preventUpdate',true).setMeta('addToHistory',false));
 update();const value=matchKey.getState(editor.state)!;matchCount=value.matches.length;matchIndex=value.index;selectMatch(Math.min(initialMatch,Math.max(0,matchCount-1)));initialized?.();});
 $:if(editor){
  const citations=!editable&&noteSources.length?citationDecorations(editor.state.doc,noteSources):null;
  editor.setOptions({editable,editorProps:{...editor.options.editorProps,attributes:attributes(editable,$t('文档正文')),
   decorations:()=>citations,handleDOMEvents:{click:clickCitation}}});
  editor.view.dispatch(editor.state.tr.setMeta('editor-options',true));
 }
 $:if(editor)loadImages(path);
 $:if(editor&&performanceTrace?.enabled)void afterDocumentPaint(performanceTrace,()=>!disposed&&host.isConnected);
 onDestroy(()=>{disposed=true;performanceTrace?.cancel();editor?.destroy();});
</script>
{#if editable&&!mapOpen}<div style:display={folded?'none':undefined} class="editor-toolbar native-editor-toolbar" role="group" aria-label={$t("文档格式")}>
 <div class="format-controls">
  <div class="paragraph-control"><Select label={$t("段落样式")} bind:value={style} onValueChange={()=>{if(style==='paragraph')editor.chain().focus().setParagraph().run();else editor.chain().focus().toggleHeading({level:Number(style)as 1|2|3}).run();}} items={[{value:'paragraph',label:$t("正文")},{value:'1',label:$t("标题 1")},{value:'2',label:$t("标题 2")},{value:'3',label:$t("标题 3")}]}/></div>
  {#each formatGroups as group}
   <span class="toolbar-divider" aria-hidden="true"></span>
   <div class="native-format-group">
    {#each group as {name,label}}
     <Button.Root type="button" title={label} aria-label={label} aria-pressed={active.includes(name)} onmousedown={(e:MouseEvent)=>e.preventDefault()} onclick={()=>format(name)}>{@html icon(name)}</Button.Root>
    {/each}
   </div>
  {/each}
  <span class="toolbar-divider" aria-hidden="true"></span>
  <div class="native-format-group history-controls">
   <Button.Root type="button" title={$t("撤销")} aria-label={$t("撤销")} disabled={!canUndo} onmousedown={(e:MouseEvent)=>e.preventDefault()} onclick={()=>format('undo')}>{@html icon('undo')}</Button.Root>
   <Button.Root type="button" title={$t("重做")} aria-label={$t("重做")} disabled={!canRedo} onmousedown={(e:MouseEvent)=>e.preventDefault()} onclick={()=>format('redo')}>{@html icon('redo')}</Button.Root>
  </div>
 </div>
</div>{/if}
<div hidden={folded||mapOpen}><MatchNavigation count={matchCount} index={matchIndex} onMove={step=>selectMatch(matchIndex+step)}/></div>
{#if mapOpen}<DocumentMap {editor} {path} {editable} onClose={()=>mapOpen=false}/>{/if}
<DocumentOutline hidden={mapOpen} onMap={editor&&!folded?()=>mapOpen=true:undefined}><div bind:this={host} id="rich-editor" hidden={folded} style:display={folded?'none':undefined}></div>{#if editor}<DocumentFold editor={editor.view.dom} {path} bind:active={folded}/>{/if}</DocumentOutline>
