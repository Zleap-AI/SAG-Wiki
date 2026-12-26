import {basename,dirname} from './domain';
import type {ToolCallRecord} from './types';

export function savedPath(call:ToolCallRecord){
 if(call.server_name!=='SAG Wiki'||!['write','edit'].includes(call.tool_name??'')||call.is_error||call.skipped||call.denied)return;
 const result=call.result as {isError?:boolean;saved_path?:string;content?:{text?:string}[]}|undefined;
 if(result?.isError!==false)return;
 // Older desktop conversations only stored the local tool's success message.
 const text=result.content?.[0]?.text;
 const path=result.saved_path??(typeof text==='string'&&text.startsWith('已保存 ')?text.slice(4):'');
 if(typeof path==='string'&&/^(?:\/|[A-Za-z]:[\\/]|\\\\)/.test(path))return path;
}

// Use an index into the actual tool results. Never use an arbitrary path from the answer as a target.
export function linkSavedFiles(doc:Document,tools:ToolCallRecord[],streaming:boolean){
 const files=new Map<string,number>();
 tools.forEach((call,index)=>{const path=savedPath(call);if(path)files.set(path,index)});
 if(!files.size)return;
 const labels=new Map<string,{index:number;folder:boolean}|null>();
 for(const [path,index] of files){
  labels.set(path,{index,folder:false});
  const name=basename(path),dir=dirname(path);
  labels.set(name,labels.has(name)?null:{index,folder:false});
  if(dir){
   labels.set(dir,{index,folder:true});
   labels.set(dir+(dir.includes('\\')?'\\':'/'),{index,folder:true});
  }
 }
 const matched=new Set<number>();
 function link(index:number,folder:boolean,label:string){
  const el=doc.createElement('button');
  el.type='button';el.className='answer-saved-file';
  el.dataset.savedFile=String(index);
  if(folder)el.dataset.folder='1';else matched.add(index);
  el.title=folder?dirname(savedPath(tools[index])!):savedPath(tools[index])!;
  el.textContent=label;
  return el;
 }
 const walker=doc.createTreeWalker(doc.body,NodeFilter.SHOW_TEXT),nodes:Text[]=[];
 while(walker.nextNode())nodes.push(walker.currentNode as Text);
 const sorted=[...labels.keys()].sort((a,b)=>b.length-a.length);
 for(const node of nodes){
  if(node.parentElement?.closest('pre,a,button,svg,.mermaid-diagram,.math-inline,.math-block'))continue;
  const text=node.data;
  let start=0;
  const fragment=doc.createDocumentFragment();
  while(start<text.length){
   let first=-1,label='';
   for(const key of sorted){
    const pos=text.indexOf(key,start);
    if(pos!==-1&&(first===-1||pos<first)){first=pos;label=key}
   }
   if(first===-1)break;
   const target=labels.get(label);
   const end=first+label.length;
   fragment.append(text.slice(start,first));
   if(target&&!/[a-zA-Z0-9_./\\-]/.test(text[first-1]??'')&&!/^(?:[a-zA-Z0-9_/\\-]|\.\w)/.test(text.slice(end))){
    fragment.append(link(target.index,target.folder,label));
   }else fragment.append(label);
   start=end;
  }
  if(start){fragment.append(text.slice(start));node.replaceWith(fragment)}
 }
 if(!streaming)for(const [path,index] of files){
  if(matched.has(index))continue;
  const row=doc.createElement('p');
  row.append(link(index,false,labels.get(basename(path))?basename(path):path));
  doc.body.append(row);
 }
}
