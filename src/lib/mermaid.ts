import {PeleError, render} from 'pele';
import DOMPurify from 'dompurify';
import CodeBlock from '@tiptap/extension-code-block';
import {get} from 'svelte/store';
import {t} from './i18n';
import './mermaid.css';

let diagramId=0;

// pele lexes `mindmap` as a keyword at any depth, so a node labelled `mindmap…` fails to parse; rewrite it as an explicit quoted node.
// Its mindmap lexer also reads unquoted parentheses in node text as shape tokens, so labels like `Y = (r₁X+1)/(r₂+X)` fail; the fallback pass quotes those labels and only runs after a parse failure, leaving valid diagrams untouched.
function repairMindmap(source:string,fallback=false){
 const lines=source.split(/\r?\n/);
 let header=-1,start=0;
 if(lines[0]?.trim()==='---'){const end=lines.findIndex((line,index)=>index>0&&line.trim()==='---');if(end>0)start=end+1;}
 for(let index=start;index<lines.length;index++){
  const text=lines[index].trim();
  if(!text||text.startsWith('%%'))continue;
  if(/^mindmap$/i.test(text))header=index;
  break;
 }
 if(header<0)return source;
 for(let index=header+1;index<lines.length;index++){
  const match=lines[index].match(/^(\s*)(\S.*?)\s*$/);
  if(!match)continue;
  const [,indent,body]=match;
  if(/^mindmap(?=\s|:|$)/i.test(body)){
   const label=('mindmap'+body.slice(7).trim()).replace(/"/g,"'");
   lines[index]=`${indent}mindmapNode${index}["${label}"]`;
   continue;
  }
  if(!fallback)continue;
  const node=body.match(/^([^\s\[\](){}]+)\s*\[([^\[\]]*)\]$/);
  const shape=body.match(/^([^\s\[\](){}]+)\((.*)\)$/);
  const quoted=body.match(/^"(.*)"$/);
  if(node&&!/^".*"$/.test(node[2].trim())&&/[()]/.test(node[2]))
   lines[index]=`${indent}${node[1]}["${node[2].replace(/"/g,"'")}"]`;
  else if(shape&&!/^\(.*\)$/.test(shape[2])&&/[()]/.test(shape[2]))
   lines[index]=`${indent}${shape[1]}["${shape[2].replace(/"/g,"'")}"]`;
  else if(quoted||(!/^[^\s\[\](){}]+\s*[\[(]/.test(body)&&/[()]/.test(body)))
   lines[index]=`${indent}mindmapNode${index}["${(quoted?quoted[1]:body).replace(/"/g,"'")}"]`;
 }
 return lines.join('\n');
}

export function mermaidPreview(source:string,idPrefix=`sag-mermaid-${++diagramId}`):HTMLDivElement{
 const preview=document.createElement('div');
 preview.className='mermaid-diagram';
 const attempt=(candidate:string)=>{
  const {svg}=render(candidate,{idPrefix,images:false,links:false});
  preview.append(DOMPurify.sanitize(svg,{USE_PROFILES:{svg:true,svgFilters:true},RETURN_DOM_FRAGMENT:true}));
 };
 try{
  attempt(repairMindmap(source));
 }catch(error){
  if(!(error instanceof PeleError))throw error;
  let rendered=false;
  try{attempt(repairMindmap(source,true));rendered=true;}catch{/* keep the original parse error */}
  if(!rendered){
   preview.classList.add('mermaid-error');
   preview.setAttribute('role','status');
   preview.textContent=get(t)('Mermaid 图表无法渲染：{value0}',{value0:error.message});
  }
 }
 return preview;
}

// Keep the editable code in the document model; the preview is only a node view.
export const MermaidCodeBlock=CodeBlock.extend({addNodeView(){return ({node,editor,getPos})=>{
 const isMermaid=node.attrs.language?.toLowerCase()==='mermaid';
 const pre=document.createElement('pre'),code=pre.appendChild(document.createElement('code'));
 if(node.attrs.language)code.className=`language-${node.attrs.language}`;
 const dom=isMermaid?document.createElement('div'):pre;
 let source=node.textContent;
 const idPrefix=`sag-mermaid-${++diagramId}`;
 let preview:HTMLDivElement;
 let editing=false;
 const button=document.createElement('button');
 const showSource=(value:boolean)=>{
  editing=value;
  pre.hidden=!value;preview.hidden=value;
  dom.setAttribute('contenteditable',String(value));
  dom.classList.toggle('is-editing',value);
  button.textContent=get(t)(value?'预览':'编辑');
  button.setAttribute('aria-label',get(t)(value?'预览 Mermaid 图表':'编辑 Mermaid 源码'));
  button.setAttribute('aria-expanded',String(value));
 };
 let unsubscribe=()=>{};
 if(isMermaid){
  dom.className='mermaid-code-block';
  preview=mermaidPreview(source,idPrefix);
  preview.setAttribute('contenteditable','false');
  button.type='button';button.setAttribute('contenteditable','false');
  button.addEventListener('click',()=>{
   if(!editor.isEditable)return;
   showSource(!editing);
   if(editing)editor.chain().focus().setTextSelection(getPos()!+1).run();
   else{editor.commands.setNodeSelection(getPos()!);button.focus();}
  });
  dom.append(button,pre,preview);
  unsubscribe=t.subscribe(()=>showSource(editing));
 }
 return {
  dom,contentDOM:code,
  update(next){
   if(next.type!==node.type||(next.attrs.language?.toLowerCase()==='mermaid')!==isMermaid)return false;
   node=next;
   code.className=next.attrs.language?`language-${next.attrs.language}`:'';
   if(isMermaid&&next.textContent!==source){
    source=next.textContent;
    const updated=mermaidPreview(source,idPrefix);
    updated.setAttribute('contenteditable','false');updated.hidden=editing;
    preview.replaceWith(updated);preview=updated;
   }
   return true;
  },
  ignoreMutation:mutation=>isMermaid&&mutation.type!=='selection'&&!code.contains(mutation.target),
  stopEvent:event=>isMermaid&&(button.contains(event.target as Node)||preview.contains(event.target as Node)),
  destroy(){unsubscribe()},
 };
};}});
