<script lang="ts">
 import {afterDocumentPaint,type DocumentTrace} from '../lib/document-performance';
 import DocumentFold from './DocumentFold.svelte';
 import {t} from '../lib/i18n';
 import {basename} from '../lib/domain';
 import ReferencePicker from './ReferencePicker.svelte';
 import {editorMarkdown,entriesOf,excerptTime,formatExcerptBody,manual,pastedReference,type Passage} from '../lib/excerpts';
 import {activeReferences,citationMatches,loadReferences,referenceExtension,referenceNode,referenceStatuses} from '../lib/editor-references';
 import type {FileInfo,NoteSourceStatus} from '../lib/types';
 import type {Node as ProseMirrorNode} from '@tiptap/pm/model';
 import Select from "./ui/Select.svelte";
 import DocumentMap from './DocumentMap.svelte';
 import DocumentOutline from './DocumentOutline.svelte';
 import{Button}from 'bits-ui';
 import './editor.css';
 import{icon}from '../lib/icons';
 import{MermaidCodeBlock}from '../lib/mermaid';
 import Paragraph from '@tiptap/extension-paragraph';
 // Inline images must stay inside their paragraph, even when there is no other text.
 const EditorParagraph=Paragraph.extend({
  parseMarkdown(token,helpers){
   if(token.tokens?.length===1&&token.tokens[0].type==='image')
    return helpers.createNode('paragraph',undefined,helpers.parseInline(token.tokens));
   return this.parent!(token,helpers)
  }
 });
 import{mathExtensions}from '../lib/math';
 import{BoundedTableKit,BoundedTaskList,TaskItem}from '../lib/markdown-extensions';
 import{onMount,onDestroy}from 'svelte';import{Editor,Extension}from '@tiptap/core';import{Plugin,PluginKey}from '@tiptap/pm/state';import{Decoration,DecorationSet}from '@tiptap/pm/view';import{editorMatches}from '../lib/search-highlights';import type{TextMatch}from '../lib/search-highlights';import MatchNavigation from './MatchNavigation.svelte';import StarterKit from '@tiptap/starter-kit';import{Markdown}from '@tiptap/markdown';import Placeholder from '@tiptap/extension-placeholder';import{LocalImage,splitFrontmatter,protectHtml,restoreHtml,hydrateImages}from '../lib/markdown';
 export let performanceTrace:DocumentTrace|undefined=undefined;
 export let editable=true;
 export let converted=false;
 export let files:FileInfo[]=[];
 export let recentDocuments:string[]=[];
 export let onReference:((path:string)=>void)|undefined=undefined;
 let trigger:{from:number;to:number;query?:string}|null=null;
 let picker:ReferencePicker;
 function syncInlineQuery(){
  if(trigger?.query===undefined||editor.view.composing)return;
  const {from}=trigger;
  const {selection,doc}=editor.state;
  const to=selection.from;
  if(!selection.empty||from<selection.$from.start()||to<=from){trigger=null;return}
  const text=doc.textBetween(from,to,'\n','\uFFFC');
  trigger=/^[@＠][^\s@＠\uFFFC]*$/.test(text)?{from,to,query:text.slice(1)}:null;
 }
 let activeSources:Passage[]=[];
 function openPicker(){
  const {from,to}=editor.state.selection;
  trigger={from,to};
 }
 function closePicker(restoreFocus:boolean){
  trigger=null;
  if(restoreFocus)editor.view.focus();
 }
 function insertReference(p:Passage){
  const {from,to}=trigger??editor.state.selection;
  trigger=null;
  editor.chain().focus().insertContentAt({from,to},referenceNode(p)).run();
  onReference?.(p.path);
 }
 export let noteSources:NoteSourceStatus[]=[];
 export let onCitation:((source:NoteSourceStatus)=>void)|undefined=undefined;
 let disposed=false;
 export let searchTerms:string[]=[];export let body='';export let path='';export let initialMatch=0;export let onChange:(body:string)=>void=()=>{};
 let folded=false,mapOpen=false;
 let host:HTMLDivElement;let editor:Editor;let style='paragraph';let active:string[]=[];let canUndo=false,canRedo=false;
 const modelReady=performanceTrace?.stage('model');const original=splitFrontmatter(body);
 const initialSources=manual(original.prefix).sources;
 const fixedIds=new Set([...original.prefix.matchAll(/^  - id: (\d+)/gm)].map(m=>Number(m[1])));
 const references=referenceExtension(fixedIds);
 $:byId=new Map(noteSources.filter(s=>fixedIds.has(s.source.id)||(!initialSources.length&&!activeSources.length)).map(s=>[s.source.id,s]));
 $:manualById=new Map(referenceStatuses(activeSources,noteSources).map(s=>[s.source.id,s]));
 const excerpts=entriesOf(original.prefix);
 const excerptTimes=new Set(excerpts.map(excerptTime));
 original.body=formatExcerptBody(original.body,excerpts);
 modelReady?.();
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
 function citationDecorations(doc:ProseMirrorNode,editing:boolean){
  const marks:Decoration[]=[];
  doc.descendants((node,pos,parent)=>{
   if(node.type.spec.code||node.type.name==='codeBlock')return false;
   if(!editing&&excerptTimes.size&&parent===doc&&node.type.name==='paragraph'&&excerptTimes.has(node.textContent)){
    marks.push(Decoration.node(pos,pos+node.nodeSize,{class:'excerpt-time'}));
    return false;
   }
   if(node.type.name==='sagReference'){
    const status=manualById.get(node.attrs.number);
    if(status){
     const {source,state}=status,name=basename(source.display_path||source.path);
     marks.push(Decoration.node(pos,pos+node.nodeSize,{'data-state':state,
      title:name+'\n'+(status.current_text||source.text).trim().slice(0,180),'aria-label':source.id+' · '+name}));
    }
    return false;
   }
   for(const match of citationMatches(node)){
    const status=byId.get(Number(match[1]));
    if(!status)continue;
    const {source,state}=status;
    const name=basename(source.display_path||source.path);
    const text=(status.current_text||source.text).trim().slice(0,180);
    const from=pos+match.index!,to=from+match[0].length;
    const attrs={nodeName:'button',type:'button',class:'citation','data-note-citation':match[1],
     'data-state':state,title:name+'\n'+text,'aria-label':match[1]+' · '+name};
    // Leave the whole Markdown token visible to the caret while editing.
    if(editing)marks.push(Decoration.inline(from,to,attrs));
    else marks.push(Decoration.inline(from,from+1,{hidden:'hidden'}),
     Decoration.inline(from+1,to-1,attrs),Decoration.inline(to-1,to,{hidden:'hidden'}));
   }
  });
  return DecorationSet.create(doc,marks);
 }
 function clickCitation(_:unknown,event:MouseEvent){
  const button=(event.target as Element).closest<HTMLElement>('[data-note-citation]');
  if(!button)return false;
  const status=(button.hasAttribute('data-sag-ref')?manualById:byId).get(Number(button.dataset.noteCitation));
  if(!status)return false;
  event.preventDefault();
  if(event.type==='mousedown')return true;
  onCitation?.(status);
  return true;
 }
 onMount(()=>{const initialized=performanceTrace?.stage('editor-init');editor=new Editor({element:host,editable,extensions:[highlights,references,StarterKit.configure({paragraph:false,codeBlock:false,link:{openOnClick:false}}),EditorParagraph,MermaidCodeBlock,Markdown,...BoundedTableKit,LocalImage.configure({inline:true}),BoundedTaskList,TaskItem.configure({nested:true}),...mathExtensions,Placeholder.configure({placeholder:()=>$t("开始写作，也可以直接粘贴 Markdown…")})],content:protectHtml(original.body,converted?(editable?'converted-source':'converted-preview'):false),contentType:'markdown',editorProps:{attributes:attributes(editable,$t("文档正文")),handleTextInput:(view,from,to,text)=>{
  if(!editable||!/^[@＠]$/.test(text)||view.composing||editor.isActive('code')||editor.isActive('codeBlock')||/[A-Za-z0-9._%+-]/.test(view.state.doc.textBetween(Math.max(0,from-1),from)))return false;
  if(from!==to){trigger={from,to};return true}
  view.dispatch(view.state.tr.insertText(text,from,to).scrollIntoView());
  trigger={from,to:from+1,query:''};
  return true;
 },handleKeyDown:(_,event)=>trigger?.query!==undefined&&picker?.handleKey(event),
 handlePaste:(view,event)=>{if(!editable)return false;
 const source=pastedReference(event.clipboardData);
 if(source){event.preventDefault();insertReference(source);return true}
 const text=event.clipboardData?.getData('text/plain');
 if(!text)return false;
 if(event.clipboardData?.getData('text/html'))return false;
 if(trigger?.query!==undefined&&!/[\r\n]/.test(text)){
  view.dispatch(view.state.tr.insertText(text));return true;
 }
 event.preventDefault();editor.chain().focus().insertContent(text,{contentType:'markdown'}).run();return true;}},onUpdate:()=>{if(!editable)return;activeSources=activeReferences(editor.state.doc);onChange(editorMarkdown(original.prefix,restoreHtml(editor.getMarkdown()),path,activeSources));update();loadImages(path)},onSelectionUpdate:update,onTransaction:({editor:current,transaction})=>{
  if(trigger&&transaction.docChanged){
   if(trigger.query===undefined)trigger=null;
   else syncInlineQuery();
  }else if(trigger?.query!==undefined&&transaction.selectionSet&&current.state.selection.from!==trigger.to&&!current.view.composing)trigger=null;
  const value=matchKey.getState(current.state)!;matchCount=value.matches.length;matchIndex=value.index;}});
 // Complete editor normalization (including its trailing paragraph) without treating it as a user edit.
 loadReferences(editor,path,initialSources);
 activeSources=activeReferences(editor.state.doc);
 update();const value=matchKey.getState(editor.state)!;matchCount=value.matches.length;matchIndex=value.index;selectMatch(Math.min(initialMatch,Math.max(0,matchCount-1)));initialized?.();});
 $:if(editor){
  let lastDoc:ProseMirrorNode,citations:DecorationSet;
  editor.setOptions({editable,editorProps:{...editor.options.editorProps,attributes:attributes(editable,$t('文档正文')),
   decorations:byId.size||manualById.size?({doc})=>{
    if(doc!==lastDoc){citations=citationDecorations(doc,editable);lastDoc=doc;}
    return citations;
   }:undefined,handleDOMEvents:{mousedown:clickCitation,click:clickCitation,
    compositionend:()=>{if(trigger?.query!==undefined){picker?.compositionEnded();queueMicrotask(syncInlineQuery)}return false},
    keyup:(_,event)=>{if(event.key==='Enter')picker?.releaseEnter();return false}
   }}});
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
  <div class="native-format-group"><Button.Root type="button" aria-label={$t('插入引用')} title={$t('插入引用')} onmousedown={(e:MouseEvent)=>e.preventDefault()} onclick={openPicker}>@</Button.Root></div>
  <div class="native-format-group history-controls">
   <Button.Root type="button" title={$t("撤销")} aria-label={$t("撤销")} disabled={!canUndo} onmousedown={(e:MouseEvent)=>e.preventDefault()} onclick={()=>format('undo')}>{@html icon('undo')}</Button.Root>
   <Button.Root type="button" title={$t("重做")} aria-label={$t("重做")} disabled={!canRedo} onmousedown={(e:MouseEvent)=>e.preventDefault()} onclick={()=>format('redo')}>{@html icon('redo')}</Button.Root>
  </div>
 </div>
</div>{/if}
<div hidden={folded||mapOpen}><MatchNavigation count={matchCount} index={matchIndex} onMove={step=>selectMatch(matchIndex+step)}/></div>
{#if mapOpen}<DocumentMap {editor} {path} {editable} onClose={()=>mapOpen=false}/>{/if}
<DocumentOutline hidden={mapOpen} onMap={editor&&!folded?()=>mapOpen=true:undefined}><div bind:this={host} id="rich-editor" hidden={folded} style:display={folded?'none':undefined}></div>{#if editor}<DocumentFold editor={editor.view.dom} {path} bind:active={folded}/>{/if}</DocumentOutline>

{#if editable&&trigger}
 <ReferencePicker bind:this={picker} inlineQuery={trigger.query} {files} currentPath={path} {recentDocuments} anchor={()=>editor.view.coordsAtPos(editor.state.selection.head)}
  onPick={insertReference} onClose={closePicker}/>
{/if}
