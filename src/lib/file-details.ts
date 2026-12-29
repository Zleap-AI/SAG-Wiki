import type {Entry} from './types';

export type FileAction='copy'|'cut'|'cancelCut'|'paste'|'rename'|'properties'|'delete';

export function entryType(entry:Entry,translate:(s:string)=>string){
 if(entry.directory)return translate('文件夹');
 return entry.name.match(/^.+\.([^.]+)$/)?.[1].toUpperCase()||translate('文件');
}

export function entrySize(size?:number,base=1024,digits=1){
 if(size===undefined)return '—';
 const units=['B','KB','MB','GB','TB'];
 let i=0;
 while(size>=base&&i<units.length-1){size/=base;i++}
 return Number(size.toFixed(digits))+' '+units[i];
}

export function entryTime(ms?:number){
 if(ms===undefined)return '—';
 const date=new Date(ms);
 const two=(n:number)=>String(n).padStart(2,'0');
 return date.getFullYear()+'-'+two(date.getMonth()+1)+'-'+two(date.getDate())+' '+two(date.getHours())+':'+two(date.getMinutes());
}

// Match unique_target while the file operation is in flight. The service returns the final names.
export function pastePreview(folder:string,current:Entry[],entries:Entry[],cut:boolean){
 const prefix=folder.replace(/[\\/]$/,'')+(folder.includes('\\')?'\\':'/');
 const names=new Set(current.map(entry=>entry.name));
 const preview:Entry[]=[];
 for(const entry of entries){
  let name=entry.name;
  if(cut&&names.has(name))continue;
  const dot=name.lastIndexOf('.');
  const end=!entry.directory&&dot>0?dot:name.length;
  for(let i=2;names.has(name);i++)name=entry.name.slice(0,end)+' ('+i+')'+entry.name.slice(end);
  names.add(name);
  preview.push({...entry,name,path:prefix+name});
 }
 return preview;
}
