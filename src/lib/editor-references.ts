import {Node, type Editor} from '@tiptap/core';
import type {Node as PMNode} from '@tiptap/pm/model';
import {Plugin} from '@tiptap/pm/state';
import {requestId} from './web-connection';
import {dirname} from './domain';
import type {NoteSource,NoteSourceStatus} from './types';
import type {Passage} from './excerpts';

// An editor node carries its source through moves, deletion and undo. Only the
// number is derived from the current document and written into Markdown.
export function referenceNode(source:Passage){
 return {type:'sagReference',attrs:{key:requestId(),source,number:source.id}};
}

export function referenceExtension(reserved:Set<number>){
 const copied=new Map<string,PMNode>();
 return Node.create({
  name:'sagReference',group:'inline',inline:true,atom:true,selectable:false,
  addAttributes:()=>({source:{rendered:false},key:{rendered:false},number:{rendered:false},escape:{default:false,rendered:false}}),
  renderHTML({node}){
   const {key,number}=node.attrs;
   return ['button',{type:'button',class:'citation','data-note-citation':number,'data-sag-ref':key},
    ['span',{class:'ref-bracket'},'['],String(number),['span',{class:'ref-bracket'},']']];
  },
  // Only accept references copied from this editor. Never take a source path from pasted HTML.
  parseHTML:()=>[{tag:'button[data-sag-ref]',getAttrs:el=>copied.get(el.dataset.sagRef!)?.attrs??false}],
  renderText:({node})=>'['+node.attrs.number+']',
  renderMarkdown:node=>(node.attrs!.escape?'\\':'')+'['+node.attrs!.number+']',
  addProseMirrorPlugins(){
   return [new Plugin({
    props:{transformCopied(slice){
     copied.clear();
     slice.content.descendants(node=>{if(node.type.name==='sagReference')copied.set(node.attrs.key,node)});
     return slice;
    }},
    appendTransaction(transactions,_,state){
     if(!transactions.some(t=>t.docChanged))return null;
     const refs:{node:PMNode;pos:number;escape:boolean}[]=[],taken=new Set(reserved);
     state.doc.descendants((node,pos,parent,index)=>{
      // Prevent Markdown from parsing the citation as a link or link definition.
      if(node.type.name==='sagReference')refs.push({node,pos,escape:/^[(:]/.test(parent!.maybeChild(index+1)?.text??'')});
      else if(node.text?.includes('['))for(const m of citationMatches(node))taken.add(Number(m[1]));
     });
     const numbers=new Map<string,number>(),tr=state.tr;
     let next=1;
     for(const {node,pos,escape} of refs){
      const {source,number}=node.attrs;
      const key='created' in source?node.attrs.key:JSON.stringify([source.path,source.hash,source.start_byte,source.end_byte,!!source.file]);
      if(!numbers.has(key)){
       while(taken.has(next))next++;
       numbers.set(key,next++);
      }
      const id=numbers.get(key)!;
      if(number!==id)tr.setNodeAttribute(pos,'number',id);
      if(node.attrs.escape!==escape)tr.setNodeAttribute(pos,'escape',escape);
     }
     return tr.docChanged?tr.setMeta('addToHistory',false):null;
    },
   })];
  },
 });
}

export function* citationMatches(node:PMNode){
 if(!node.text?.includes('[')||node.marks.some(m=>m.type.name==='link'||m.type.spec.code))return;
 for(const match of node.text.matchAll(/\$\$[\s\S]*?\$\$|\$[^$\n]+\$|\[([1-9]\d*)\]/g)){
  if(match[1])yield match;
 }
}

export function loadReferences(editor:Editor,path:string,entries:Passage[]){
 const tr=editor.state.tr.setMeta('preventUpdate',true).setMeta('addToHistory',false);
 if(entries.length){
  const absolute=(value:string)=>{
   if(/^(?:[\\/]|[A-Za-z]:[\\/])/.test(value))return value;
   const separator=path.includes('\\')?'\\':'/';
   const parts=dirname(path).split(/[\\/]/);
   for(const part of value.split(/[\\/]/)){
    if(part==='..')parts.pop();
    else if(part!=='.')parts.push(part);
   }
   return parts.join(separator);
  };
  const nodes=new Map(entries.map(entry=>[entry.id,referenceNode({...entry,path:absolute(entry.path),
   display_path:entry.display_path?absolute(entry.display_path):undefined})]));
  editor.state.doc.descendants((node,pos,parent)=>{
   if(node.type.spec.code||parent?.type.spec.code)return false;
   for(const match of citationMatches(node)){
    const ref=nodes.get(Number(match[1]));
    if(!ref)continue;
    const from=tr.mapping.map(pos+match.index!);
    tr.replaceWith(from,from+match[0].length,editor.schema.nodes.sagReference.create(ref.attrs,null,node.marks));
   }
  });
 }
 editor.view.dispatch(tr);
}

export function activeReferences(doc:PMNode){
 const entries=new Map<number,Passage>();
 doc.descendants(node=>{
  if(node.type.name==='sagReference'){
   const {source,number}=node.attrs;
   entries.set(number,{...source,id:number});
  }
 });
 return [...entries.values()];
}

// Saved verification results may arrive after a renumber. Match the actual
// passage rather than using the old number as its identity.
export function referenceStatuses(entries:Passage[],saved:NoteSourceStatus[]){
 const key=(s:NoteSource)=>JSON.stringify([s.path,s.hash,s.start_byte,s.end_byte]);
 const bySource=new Map(saved.map(status=>[key(status.source),status]));
 return entries.map(source=>({state:'intact' as const,...bySource.get(key(source)),source}));
}
