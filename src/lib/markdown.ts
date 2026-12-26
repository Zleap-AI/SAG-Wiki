import {linkSavedFiles} from './saved-files';
import {figureCaption} from './figures';
import {answerEvents} from './answer-events';
import {mermaidPreview} from './mermaid';
import {get} from 'svelte/store';
import {t} from './i18n';
import type {AnswerFigure,Candidate,ToolCallRecord,ReasoningBlock} from './types';
import {getHTMLFromFragment,getSchema,type JSONContent} from '@tiptap/core';import {Node as ProseMirrorNode} from '@tiptap/pm/model';import StarterKit from '@tiptap/starter-kit';import {MarkdownManager}from '@tiptap/markdown';import {BoundedTableKit,BoundedTaskList,TaskItem,ReadHtmlAlignment,Subscript,Superscript} from './markdown-extensions';import {splitMarkdown} from './markdown-chunks';import Image from '@tiptap/extension-image';import DOMPurify from 'dompurify';import{api}from './api';import{dirname}from './domain';import{hydrateHtmlTableMath,mathExtensions}from './math';
export const LocalImage=Image.extend({renderHTML({node,HTMLAttributes}){return['img',{...HTMLAttributes,src:'',alt:node.attrs.alt||get(t)('图片'),'data-source':node.attrs.src}]}});
const extensions=[StarterKit,...BoundedTableKit,LocalImage.configure({inline:true}),ReadHtmlAlignment,Subscript,Superscript,BoundedTaskList,TaskItem.configure({nested:true}),...mathExtensions];const parser=new MarkdownManager({extensions});
// generateHTML rebuilds the schema on every call; documents render in many pieces.
const schema=getSchema(extensions);
type Links=Record<string,{href:string;title:string|null}>;
// `offset` is the original content offset of the containing top-level block.
// Pieces never split that block, so it determines which definitions precede a
// piece without pretending stripped blockquote/list prefixes have exact offsets.
export type LinkDefinition={tag:string;href:string;title:string|null;offset:number};
type Lexer={tokenizer:{rules:{inline:{reflinkSearch:RegExp}}};blockTokens(src:string,tokens:unknown[]):unknown[];inlineTokens(src:string,tokens:unknown[]):unknown[];inlineQueue:{src:string;tokens:unknown[]}[];tokens:unknown[]&{links:Links}};
type ParserInternals={createLexer():Lexer;parseTokens(tokens:unknown[],top:boolean):JSONContent[];activeParseLexer:unknown};
const internals=parser as unknown as ParserInternals;
import {splitFrontmatter,protectHtml} from './markdown-source';
import {isHelpDocument} from './domain';
export {splitFrontmatter,protectHtml,restoreHtml} from './markdown-source';
// Link reference definitions in document order, including nested containers.
export function markdownLinks(body:string):LinkDefinition[]{
 const content=splitFrontmatter(body).body;
 return content.includes(']:')?collectMarkdownLinks(content,splitMarkdown(content)):[];
}

export function collectMarkdownLinks(content:string,pieces:{from:number;to:number;source?:boolean}[]):LinkDefinition[]{
 const links:LinkDefinition[]=[];
 for(const piece of pieces){
  if(piece.source)continue;
  const text=content.slice(piece.from,piece.to);
  if(!/\]:/.test(text))continue;
  const normalized=text.replace(/\r\n|\r/g,'\n');
  let cursor=0,original=0,normalizedPosition=0;
  for(const token of parser.instance.lexer(normalized)){
   // Marked omits repeated definitions from its token array; summing raw.length
   // would put later blocks before their real positions. Locate each raw block.
   const start=normalized.indexOf(token.raw,cursor);
   while(normalizedPosition<start){
    if(text[original]==='\r'&&text[original+1]==='\n')original++;
    original++;normalizedPosition++;
   }
   const offset=piece.from+original;
   const visit:Parameters<typeof parser.instance.walkTokens>[1]=nested=>{
    if(nested.type==='def')links.push({tag:nested.tag,href:nested.href,title:nested.title??null,offset});
    // Tiptap's custom task-list tokenizer keeps child blocks outside `tokens`.
    if(nested.type==='taskList')for(const item of nested.items)parser.instance.walkTokens(item.nestedTokens??[],visit);
   };
   // Rendering protects raw HTML before lexing. Apply that same transformation
   // inside the original block: any revealed definitions still belong to this
   // block's source offset, independent of the inserted protection fences.
   const protectedBlock=protectHtml(token.raw,true);
   parser.instance.walkTokens(protectedBlock===token.raw?[token]:parser.instance.lexer(protectedBlock),visit);
   cursor=start+token.raw.length;
  }
 }
 return links;
}
type DefinitionIndex=ReadonlyMap<string,LinkDefinition>;
function indexDefinitions(links:LinkDefinition[]){
 const index=new Map<string,LinkDefinition>();
 for(const link of links)if(!index.has(link.tag))index.set(link.tag,link);
 return index;
}

// Marked looks up duplicate definitions during block lexing and uses a document-wide
// lookup for inline references. Its emphasis masker additionally enumerates keys.
// Keep only this piece's local definitions and mask candidates enumerable.
function useDefinitions(lexer:Lexer,index:DefinitionIndex,source:string,priorOffset:number){
 const local:Links=Object.create(null);
 let inline=false;
 const lookup=(tag:string)=>{
  const def=index.get(tag);
  return def&&(inline||def.offset<priorOffset)?def:undefined;
 };
 lexer.tokens.links=new Proxy(local,{get:(obj,key)=>typeof key==='string'?obj[key]??lookup(key):undefined});
 const mask=new RegExp(lexer.tokenizer.rules.inline.reflinkSearch);
 const addMaskKeys=(text:string)=>{
  mask.lastIndex=0;
  for(let match=mask.exec(text);match;match=mask.exec(text)){
   const raw=match[0],key=raw.slice(raw.lastIndexOf('[')+1,-1);
   const found=lookup(key);if(found&&!local[key])local[key]=found;
  }
 };
 addMaskKeys(source);
 return ()=>{
  inline=true;
  for(const item of lexer.inlineQueue)addMaskKeys(item.src);
 };
}
// Renders one piece of a document so that the pieces, concatenated, equal the
// whole render. While lexing blocks, marked only knows definitions seen so far
// (a repeated definition is dropped, which changes the token list), and inline
// links resolve against all of them; both are reproduced here. Pieces from
// splitMarkdown end in one empty line, which tiptap would turn into a trailing
// empty paragraph unless the piece ends the document.
export function renderMarkdownPiece(text:string,links:LinkDefinition[]|DefinitionIndex=[],{offset=0,last=true,prior=true}:{offset?:number;last?:boolean;prior?:boolean}={}):string{
 const source=protectHtml(last?text:text.replace(/\r?\n$/,''),true).replace(/\r\n|\r/g,'\n');
 const lexer=internals.createLexer();
 const definitions=Array.isArray(links)?(links.length&&source.includes('[')?indexDefinitions(links):null):links;
 const enableInline=definitions?.size&&source.includes('[')?useDefinitions(lexer,definitions,source,prior?offset:-Infinity):null;
 const previous=internals.activeParseLexer;internals.activeParseLexer=lexer;
 try{
  lexer.blockTokens(source,lexer.tokens);
  // Marked ends an HTML block at a blank line. Parse each table as one HTML
  // fragment so Tiptap retains its rows and merged cells across blank lines.
  for(let index=0;index<lexer.tokens.length;index++){
   const token=lexer.tokens[index] as {type:string;raw:string};
   if(token.type!=='html'||!/^ {0,3}<table(?:\s|>)/i.test(token.raw))continue;
   const parts=[token.raw];let end=index+1;
   while(!/<\/table\s*>/i.test(parts[parts.length-1])&&end<lexer.tokens.length)parts.push((lexer.tokens[end++] as {raw:string}).raw);
   const raw=parts.join('');
   const hydrated=hydrateHtmlTableMath(raw);
   lexer.tokens.splice(index,end-index,{type:'html',raw,text:hydrated,block:true});
  }
  enableInline?.();
  for(const item of lexer.inlineQueue)lexer.inlineTokens(item.src,item.tokens);
  lexer.inlineQueue=[];
  // Tiptap supplies an empty paragraph when a document contains only definitions.
  // A definitions-only prefix is not an empty document of its own.
  if(!last&&lexer.tokens.every(token=>(token as {type:string}).type==='def'))return '';
  const content=internals.parseTokens(lexer.tokens,true);
  return getHTMLFromFragment(ProseMirrorNode.fromJSON(schema,{type:'doc',content}).content,schema);
 }finally{internals.activeParseLexer=previous}
}
export function markdownTokens(text:string){return parser.instance.lexer(text)}
export function finishHtml(html:string):string{
 html=DOMPurify.sanitize(html,{ADD_TAGS:['semantics','annotation'],ADD_ATTR:['data-source','data-tex','encoding']});
 if(!/class="language-mermaid"/i.test(html))return html;
 const doc=new DOMParser().parseFromString(html,'text/html');
 for(const code of doc.querySelectorAll('pre > code')){
  if(!/^language-mermaid$/i.test(code.className))continue;
  const preview=mermaidPreview(code.textContent!);
  if(preview.classList.contains('mermaid-error'))code.parentElement!.after(preview);
  else code.parentElement!.replaceWith(preview);
 }
 return doc.body.innerHTML;
}
export function renderMarkdown(text:string,referenceBody?:string):string{
 const content=splitFrontmatter(text).body,pieces=splitMarkdown(content);
 // A reference body's definitions resolve links but, like appended text, come after every block.
 const links=indexDefinitions(referenceBody?markdownLinks(referenceBody):pieces.length>1&&content.includes(']:')?collectMarkdownLinks(content,pieces):[]);
 return finishHtml(pieces.map((piece,index)=>renderMarkdownPiece(content.slice(piece.from,piece.to),links,{offset:piece.from,last:index===pieces.length-1,prior:!referenceBody})).join(''));
}
export function markdownCitation(body:string,ranges:{from:number;to:number}[]):string{
 const normalized=body.replace(/\r\n?/g,'\n');
 const positions=ranges.map(({from,to})=>({from:body.slice(0,from).replace(/\r\n?/g,'\n').length,to:body.slice(0,to).replace(/\r\n?/g,'\n').length}));
 const {prefix,body:content}=splitFrontmatter(normalized);
 const kept:string[]=[];
 for(const piece of splitMarkdown(content)){
  const from=prefix.length+piece.from,to=prefix.length+piece.to,text=content.slice(piece.from,piece.to);
  const cited=positions.some(range=>from<range.to&&to>range.from);
  if(!cited&&!/\]:/.test(text))continue;
  let offset=from;
  for(const token of parser.instance.lexer(text)){
   const start=offset;offset+=token.raw.length;
   if(token.type==='def'||(cited&&positions.some(range=>start<range.to&&offset>range.from)))kept.push(token.raw);
  }
 }
 return kept.join('\n\n');
}
export async function hydrateImages(host:HTMLElement,path:string,current:()=>boolean=()=>true):Promise<void>{
 const normalized=path.replace(/\\/g,'/').replace(/^\/\/\?\/UNC\//i,'//').replace(/^\/\/\?\//,'');
 const base=dirname(normalized);
 for(const image of host.querySelectorAll<HTMLImageElement>('img[data-source]')){
  if(!current())return;
  const src=image.dataset.source!;
  if(/^(?:https?:|data:|javascript:)/i.test(src)){image.alt=get(t)('外部图片（未自动加载）');continue;}
  try{
   const url=new URL(src,'file://'+(base.startsWith('/')?'':'/')+base+'/');
   let absolute=(url.hostname?'//'+url.hostname:'')+decodeURIComponent(url.pathname);
   if(/^[A-Za-z]:/.test(base))absolute=absolute.replace(/^\//,'');
   const data=await api<string>('load_image',{path:absolute});
   if(current()&&host.contains(image))image.src=data;
  }catch(error){
   if(current()&&host.contains(image))image.alt=get(t)('图片不可用：{value0}',{value0:get(t)(String(error))});
  }
 }
}
export type FigureDisplayMode='gallery'|'inline';
const MAX_INLINE_PER_BLOCK=2;
const MAX_INLINE_PER_ANSWER=8;
const FIGURE_LABEL=/(?:图|figure|fig\.?)\s*(\d{1,4}(?:[-.]\d{1,4}){0,2})/gi;

function labelNumbers(text:string):string[]{
 const found:string[]=[];
 for(const match of text.matchAll(FIGURE_LABEL)){if(match[1]&&!found.includes(match[1]))found.push(match[1]);}
 return found;
}

function buildInlineFigure(doc:Document,item:AnswerFigure,globalIndex:number):HTMLElement{
 const translate=get(t);
 const caption=figureCaption(item.figure,'');
 const fallback=translate('图片');
 const label=caption||fallback;
 const figureKey=item.figure.id||item.figure.path;
 const meta=[item.number>0?translate('来源 {value0}',{value0:item.number}):'',item.figure.page?translate('第 {value0} 页',{value0:item.figure.page}):''].filter(Boolean).join(' · ');
 const figure=doc.createElement('figure');
 figure.className='inline-figure';
 figure.dataset.figureIndex=String(globalIndex);
 figure.dataset.figureKey=`fig:${figureKey}`;
 const button=doc.createElement('button');
 button.type='button';
 button.className='inline-figure-button';
 button.dataset.figureOpen=String(globalIndex);
 button.setAttribute('aria-label',`${translate('查看图片')}：${label}`);
 button.title=caption||meta||fallback;
 const image=doc.createElement('img');
 image.dataset.figurePath=item.figure.path;
 if(item.figure.id)image.dataset.figureId=item.figure.id;
 image.dataset.figureKey=`img:${figureKey}`;
 image.alt=label;
 button.append(image);
 figure.append(button);
 if(caption||item.figure.page){
  const figcaption=doc.createElement('figcaption');
  if(caption){const span=doc.createElement('span');span.className='inline-figure-caption';span.textContent=caption;figcaption.append(span);}
  if(meta){const small=doc.createElement('small');small.className='inline-figure-meta';small.textContent=meta;figcaption.append(small);}
  figure.append(figcaption);
 }
 return figure;
}

const BLOCK_TAGS=new Set(['P','DIV','UL','OL','LI','BLOCKQUOTE','PRE','TABLE','H1','H2','H3','H4','H5','H6','HR','FIGURE','SECTION','ARTICLE']);

function placeInlineFigures(docs:Document[],figures:AnswerFigure[],placed:Set<string>,streaming=false,tailClosed=true){
 if(!figures.length||placed.size>=MAX_INLINE_PER_ANSWER)return;
 type Unit={doc:Document;text:string;cited:Set<number>;settled:boolean;insert:(group:HTMLElement)=>void};
 const units:Unit[]=[];
 const collectCitations=(nodes:Node[])=>{
  const cited=new Set<number>();
  let text='';
  for(const node of nodes){
   text+=node.textContent||'';
   if(node instanceof HTMLElement){
    if(node.matches('[data-citation]'))cited.add(Number(node.dataset.citation));
    for(const el of node.querySelectorAll<HTMLElement>('[data-citation]'))cited.add(Number(el.dataset.citation));
   }
  }
  return {text,cited};
 };
 for(let docIndex=0;docIndex<docs.length;docIndex++){
  const doc=docs[docIndex];
  const isTailDoc=streaming&&docIndex===docs.length-1;
  // Group bare top-level inline runs (e.g. an unwrapped first paragraph) alongside block elements
  // so settled-block detection checks actual following siblings (including <pre>/<hr>) rather than
  // only figure-eligible units.
  type TopItem={kind:'block';el:HTMLElement}|{kind:'run';nodes:Node[]};
  const topItems:TopItem[]=[];
  let inlineRun:Node[]=[];
  const flushTopRun=()=>{
   if(!inlineRun.length)return;
   const run=inlineRun;inlineRun=[];
   const {text,cited}=collectCitations(run);
   if(text.trim()||cited.size)topItems.push({kind:'run',nodes:run});
  };
  for(const child of Array.from(doc.body.childNodes)){
   if(child instanceof HTMLElement&&BLOCK_TAGS.has(child.tagName)){
    flushTopRun();
    topItems.push({kind:'block',el:child});
   }else{
    inlineRun.push(child);
   }
  }
  flushTopRun();
  for(let topIndex=0;topIndex<topItems.length;topIndex++){
   const item=topItems[topIndex];
   const itemSettled=!isTailDoc||topIndex<topItems.length-1||tailClosed;
   if(item.kind==='run'){
    const {text,cited}=collectCitations(item.nodes);
    const anchor=item.nodes[item.nodes.length-1];
    units.push({doc,text,cited,settled:itemSettled,insert:group=>anchor.parentNode?.insertBefore(group,anchor.nextSibling)});
    continue;
   }
   const child=item.el;
   if(child.matches('pre,svg,.mermaid-diagram,.inline-figure,.inline-figures'))continue;
   if(child.tagName==='UL'||child.tagName==='OL'||child.tagName==='LI'){
    const listItems=child.tagName==='LI'?[child,...Array.from(child.querySelectorAll<HTMLElement>('li'))]:Array.from(child.querySelectorAll<HTMLElement>('li'));
    for(let liIndex=0;liIndex<listItems.length;liIndex++){
     const li=listItems[liIndex];
     if(li.closest('pre,code,table,svg,.mermaid-diagram,.inline-figure'))continue;
     // Only inspect this list item's own content (excluding nested UL/OL sublists)
     // so parent items never steal figures belonging to child items.
     const ownNodes=Array.from(li.childNodes).filter(node=>!(node instanceof HTMLElement&&(node.tagName==='UL'||node.tagName==='OL')));
     const firstSublist=Array.from(li.children).find(el=>el.tagName==='UL'||el.tagName==='OL')??null;
     const {text,cited}=collectCitations(ownNodes);
     const liSettled=itemSettled||liIndex<listItems.length-1;
     units.push({doc,text,cited,settled:liSettled,insert:group=>firstSublist?li.insertBefore(group,firstSublist):li.append(group)});
    }
   }else{
    // Includes paragraphs, headings, blockquotes, and tables (figures insert right after the table, never inside it).
    const {text,cited}=collectCitations([child]);
    units.push({doc,text,cited,settled:itemSettled,insert:group=>child.parentNode?.insertBefore(group,child.nextSibling)});
   }
  }
 }
 const figureLabels=figures.map(item=>labelNumbers(item.figure.caption));
 const passageFigureCount=new Map<number,number>();
 for(const item of figures)passageFigureCount.set(item.index,(passageFigureCount.get(item.index)??0)+1);
 const buckets:number[][]=units.map(()=>[]);
 const explicitMatched:boolean[]=units.map(()=>false);
 let total=placed.size;
 // Pass 1: claim figures explicitly referenced by number ("Figure 15-2", "图 4") across settled blocks first.
 // When multiple documents share a figure number (e.g. "Figure 1"), prefer the figure from a passage cited in this block.
 for(let u=0;u<units.length&&total<MAX_INLINE_PER_ANSWER;u++){
  if(!units[u].settled)continue;
  const labels=labelNumbers(units[u].text);
  if(!labels.length)continue;
  const chosen=buckets[u];
  for(const num of labels){
   let matched=false;
   for(const requireCited of [true,false]){
    if(requireCited&&!units[u].cited.size)continue;
    for(let i=0;i<figures.length&&chosen.length<MAX_INLINE_PER_BLOCK&&total<MAX_INLINE_PER_ANSWER;i++){
     const item=figures[i];
     if(placed.has(item.figure.path))continue;
     if(requireCited&&!units[u].cited.has(item.index))continue;
     if(figureLabels[i].includes(num)){
      placed.add(item.figure.path);
      chosen.push(i);
      explicitMatched[u]=true;
      total++;
      matched=true;
     }
    }
    if(matched)break;
   }
  }
 }
 // Pass 2: attach remaining cited figures to the first settled block citing their passage.
 // While streaming, avoid dumping extra unmentioned numbered figures from multi-figure passages
 // onto earlier blocks so figures stay smooth in the gallery until named or stream completion.
 for(let u=0;u<units.length&&total<MAX_INLINE_PER_ANSWER;u++){
  if(!units[u].settled||!units[u].cited.size)continue;
  if(streaming&&explicitMatched[u])continue;
  const chosen=buckets[u];
  for(let i=0;i<figures.length&&chosen.length<MAX_INLINE_PER_BLOCK&&total<MAX_INLINE_PER_ANSWER;i++){
   const item=figures[i];
   if(placed.has(item.figure.path))continue;
   if(!units[u].cited.has(item.index))continue;
   if(streaming&&figureLabels[i].length>0&&(passageFigureCount.get(item.index)??0)>1)continue;
   placed.add(item.figure.path);
   chosen.push(i);
   total++;
  }
 }
 for(let u=0;u<units.length;u++){
  const chosen=buckets[u];
  if(!chosen.length)continue;
  const group=units[u].doc.createElement('div');
  group.className='inline-figures';
  group.dataset.figureKey=`group:${chosen.map(i=>figures[i].figure.id||figures[i].figure.path).join('|')}`;
  for(const i of chosen)group.append(buildInlineFigure(units[u].doc,figures[i],i));
  units[u].insert(group);
 }
}

// Pictures of the passages an answer cites, in citation order, each shown once.
function citedFigures(evidence:Candidate[],cited:number[],numbers:Map<string,number>):AnswerFigure[]{
 const seen=new Set<string>(),result:AnswerFigure[]=[];
 for(const index of cited){const candidate=evidence[index];const number=numbers.get(candidate.hash||candidate.path)??0;for(const figure of candidate.figures??[]){if(seen.has(figure.path))continue;seen.add(figure.path);result.push({figure,number,index})}}
 return result;
}
export function renderCitations(content:string,text:string,count:number,label:(index:number)=>number){
 const html=renderMarkdown(content,text);const doc=new DOMParser().parseFromString(html,'text/html');const walker=doc.createTreeWalker(doc.body,NodeFilter.SHOW_TEXT);const nodes:Text[]=[];while(walker.nextNode())nodes.push(walker.currentNode as Text);
 for(const node of nodes){
  if(node.parentElement?.closest('code,pre,a,svg,.mermaid-diagram,.math-inline,.math-block'))continue;
  const value=node.textContent||'';
  const matches=[...value.matchAll(/\[(\d+)\]/g)].filter(m=>Number(m[1])>0&&Number(m[1])<=count);
  if(!matches.length)continue;
  const fragment=doc.createDocumentFragment();let end=0;
  for(const match of matches){
   const index=Number(match[1])-1;
   const number=label(index);
   fragment.append(value.slice(end,match.index));
   const button=doc.createElement('button');button.type='button';button.className='citation';button.dataset.citation=String(index);button.textContent=String(number);fragment.append(button);
   end=match.index!+match[0].length;
  }
  fragment.append(value.slice(end));node.replaceWith(fragment);
 }
 return doc;
}
export function renderAnswer(text:string,evidence:Candidate[],tools:ToolCallRecord[]=[],reasoning:ReasoningBlock[]=[],figureMode:FigureDisplayMode='gallery',streaming=false){
 const sources:{first:Candidate;number:number}[]=[];
 const numbers=new Map<string,number>();
 const cited:number[]=[];
 function parsePart(content:string){
  return renderCitations(content,text,evidence.length,index=>{
   if(!cited.includes(index))cited.push(index);
   const candidate=evidence[index];
   const key=isHelpDocument(candidate.path)?candidate.path+'#'+candidate.heading:(candidate.hash||candidate.path);
   let number=numbers.get(key);
   if(number===undefined){number=sources.length+1;numbers.set(key,number);sources.push({first:candidate,number});}
   return number;
  });
 }
 let offset=0;
 const parsedEvents=answerEvents(tools,reasoning).map(marker=>{const doc=parsePart(text.slice(marker.from,marker.offset));offset=marker.offset;return {...marker,doc}});
 const tailText=text.slice(offset);
 const tailDoc=parsePart(tailText);
 linkSavedFiles(tailDoc,tools,streaming);
 const figures=citedFigures(evidence,cited,numbers);
 const placed=new Set<string>();
 if(figureMode==='inline'&&figures.length){
  const tailClosed=!streaming||/\n[ \t]*\n[ \t]*$/.test(tailText);
  placeInlineFigures([...parsedEvents.map(item=>item.doc),tailDoc],figures,placed,streaming,tailClosed);
 }
 const events=parsedEvents.map(({doc,...marker})=>({...marker,html:doc.body.innerHTML}));
 const html=tailDoc.body.innerHTML;
 const galleryFigures=figureMode==='inline'?figures.filter(item=>!placed.has(item.figure.path)):figures;
 return {html,events,sources,figures,galleryFigures};
}
