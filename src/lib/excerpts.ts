import {requestId} from './web-connection';
import {basename,dirname,isNote} from './domain';
import {splitFrontmatter} from './markdown-source';
import type {Candidate,Document,Message,NoteSource} from './types';

// ReadingActions saves the selection as a Markdown quote scoped to one file.
export function questionQuote({question,scope,references}:Pick<Message,'question'|'scope'|'references'>){
 if(!question.startsWith('> ')||references.length!==1||scope.length!==1||references[0]!==scope[0])return null;
 const end=question.indexOf('\n\n');
 if(end<0||end+2===question.length)return null;
 const lines=question.slice(0,end).split('\n');
 if(!lines.every(line=>line.startsWith('> ')))return null;
 const quote=lines.map(line=>line.slice(2)).join('\n');
 return {path:references[0],quote,question:question.slice(end+2)};
}

type SourceDoc=Pick<Document,'path'|'source_path'|'body'|'hash'>;
export type Passage=NoteSource & {file?:boolean;quote:string;before:string;after:string};
export type Excerpt=Passage & {created:string;thought:string;english?:boolean};
type Manual={standalone:boolean;excerpt_of?:string;sources:(Passage|Excerpt)[]};
const record=/^sag_manual: (.+)\r?$/m;
const encoder=new TextEncoder();
const bytes=(text:string)=>encoder.encode(text).byteLength;
export function manual(body:string):Manual{
 const prefix=splitFrontmatter(body).prefix;
 const data=isNote(prefix)&&prefix.match(record);
 return data?JSON.parse(data[1]):{standalone:!isNote(prefix),sources:[]};
}
export function relative(file:string,path:string){
 const from=dirname(file).replaceAll('\\','/').split('/'), to=path.replaceAll('\\','/').split('/');
 if(file.split(/[\\/]/).at(-1)?.startsWith('.draft-')||from[0]!==to[0])return path;
 while(from.length&&from[0]===to[0]){from.shift();to.shift()}
 return [...from.map(()=>'..'),...to].join('/');
}
function header(prefix:string,data:Manual){
 const line='sag_manual: '+JSON.stringify(data);
 if(isNote(prefix)&&record.test(prefix))return prefix.replace(record,()=>line);
 if(isNote(prefix))return prefix.replace(/sag_note: .+\r?\n/,s=>s+line+'\n');
 const start='---\nsag_note: 1\n'+line+'\n';
 return prefix?start+prefix.replace(/^\ufeff?---\r?\n/,''):start+'---\n\n';
}
export function nextId(body:string){
 const {prefix,body:text}=splitFrontmatter(body);
 let max=0;
 for(const s of manual(body).sources)max=Math.max(max,s.id);
 for(const m of prefix.matchAll(/^  - id: (\d+)/gm))max=Math.max(max,Number(m[1]));
 // Do not turn unrelated bracketed numbers into citations.
 while(text.includes('['+(max+1)+']'))max++;
 return max+1;
}
function storedSource(path:string,entry:Passage){
 return {...entry,path:relative(path,entry.path),display_path:entry.display_path?relative(path,entry.display_path):undefined};
}
export function editorMarkdown(prefix:string,body:string,path:string,entries:Passage[]){
 if(!entries.length&&!record.test(prefix))return prefix+body;
 const data=manual(prefix);
 data.sources=entries.map(entry=>storedSource(path,entry));
 if(!data.sources.length&&!data.excerpt_of){
  const clean=prefix.replace(/^sag_manual: .+\r?\n/m,'');
  if(!data.standalone)return clean+body;
  const previous=clean.replace(/^sag_note: .+\r?\n/m,'');
  return (/^---\r?\n---\s*$/.test(previous)?'':previous)+body;
 }
 return header(prefix,data)+body;
}
export function insertSource(body:string,path:string,entry:Passage|Excerpt){
 const {prefix,body:text}=splitFrontmatter(body),data=manual(body);
 const source=storedSource(path,entry);
 if('created' in source)data.excerpt_of=source.display_path||source.path;
 data.sources.push(source);
 return header(prefix,data)+text;
}
export function passage(doc:SourceDoc,start:number,end:number,quote:string):Passage{
 const before=doc.body.slice(0,start),text=doc.body.slice(start,end);
 const start_byte=bytes(before),start_line=before.split('\n').length;
 return {id:0,path:doc.path,display_path:doc.source_path,hash:doc.hash,start_byte,end_byte:start_byte+bytes(text),
  start_line,end_line:start_line+text.split('\n').length-1,text,quote,before:before.slice(-48).replace(/^[\uDC00-\uDFFF]/,''),after:doc.body.slice(end,end+48).replace(/[\uD800-\uDBFF]$/,'')};
}

export function searchPassage(doc:SourceDoc,item:Candidate){
 let start:number,end:number;
 if(item.source_spans?.length){
  const raw=encoder.encode(doc.body),decoder=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true});
  start=decoder.decode(raw.subarray(0,item.source_spans[0].start_byte)).length;
  end=start+decoder.decode(raw.subarray(item.source_spans[0].start_byte,item.source_spans.at(-1)!.end_byte)).length;
 }else{
  // Older indexes store one-based line ranges, not byte offsets.
  const lines=doc.body.split('\n');
  const first=item.source_ranges[0][0],last=item.source_ranges.at(-1)![1];
  start=first===1?0:lines.slice(0,first-1).join('\n').length+1;
  end=start+lines.slice(first-1,last).join('\n').length;
 }
 return passage(doc,start,end,doc.body.slice(start,end));
}

// Match text across Markdown marks, links and line wraps while retaining source offsets.
function flattened(text:string){
 const positions:number[]=[];
 const value=text.replace(/\]\([^)\n]*\)|[\s*_~\x60#>|[\]\\]|./g,(token,index)=>{
  if(token.length>1||/[\s*_~\x60#>|[\]\\]/.test(token))return '';
  positions.push(index);return token;
 });
 return {value,positions};
}
function locate(text:string,needle:string,near:number,before:string,after:string){
 if(!needle)return -1;
 let best=-1,score=-Infinity;
 for(let at=text.indexOf(needle);at>=0;at=text.indexOf(needle,at+1)){
  let context=0;
  while(context<before.length&&text[at-context-1]===before[before.length-context-1])context++;
  let tail=0;
  while(tail<after.length&&text[at+needle.length+tail]===after[tail])tail++;
  const rank=context+tail-Math.abs(at-near)/(text.length+1);
  if(rank>score){score=rank;best=at}
 }
 return best;
}
export function selectedPassage(doc:SourceDoc,visible:string,offset:number,length:number,quote:string,windowStart?:number,windowEnd?:number){
 const base=windowStart??splitFrontmatter(doc.body).prefix.length;
 const body=doc.body.slice(base,windowEnd);
 const source=flattened(body),needle=flattened(visible.slice(offset,offset+length)).value;
 const left=flattened(visible.slice(0,offset)).value,right=flattened(visible.slice(offset+length,offset+length+100)).value;
 const at=locate(source.value,needle,left.length,left.slice(-48),right.slice(0,48));
 if(at<0)throw new Error('无法定位选中文字，请重新选择。');
 let start=source.positions[at],end=source.positions[at+needle.length-1]+1;
 const clean=quote.trim();
 const pad=clean.indexOf(body[start]);
 if(pad>=0&&body.slice(start-pad,start-pad+clean.length)===clean){start-=pad;end=start+clean.length}
 return passage(doc,base+start,base+end,clean);
}
export function excerptRanges(visible:string,entries:Excerpt[]){
 const {value,positions}=flattened(visible);
 return entries.flatMap(entry=>{
  const needle=flattened(entry.quote).value;
  const at=locate(value,needle,entry.start_byte,flattened(entry.before).value,flattened(entry.after).value);
  return at<0?[]:[{entry,from:positions[at],to:positions[at+needle.length-1]+1}];
 });
}
export function entriesOf(body:string){
 return manual(body).sources.filter((s):s is Excerpt=>'created' in s);
}
const escapeText=(text:string)=>text.replace(/([\\\x60*_[\]<>~|#])/g,'\\$1');
export function excerptTime(entry:Excerpt){
 return entry.created.slice(0,16).replace('T',' ');
}
function block(entry:Excerpt,legacy=false){
 const quote='> '+escapeText(entry.quote).replace(/\r?\n/g,'\n> ');
 const citation=' ['+entry.id+']';
 const thought=entry.thought?'\n\n'+escapeText(entry.thought):'';
 if(legacy){
  const label=thought?'\n\n**'+(entry.english?'My thoughts':'我的想法')+'**':'';
  return quote+label+thought+'\n\n'+(entry.english?'View source':'查看原文')+citation+' · '+entry.created.slice(0,10);
 }
 return quote+citation+thought+'\n\n'+excerptTime(entry);
}
// Only replace intact blocks generated by the previous layout. Reading does not save the file.
export function formatExcerptBody(text:string,entries:Excerpt[]){
 if(!entries.some(entry=>entry.english!==undefined))return text;
 text=text.replace(/\r\n/g,'\n');
 for(const entry of entries){
  if(entry.english===undefined)continue;
  const old=block(entry,true),at=text.indexOf(old);
  if(at<0||at!==text.lastIndexOf(old))continue;
  const end=at+old.length;
  if((at===0||text[at-1]==='\n')&&(end===text.length||text[end]==='\n')){
   text=text.slice(0,at)+block(entry)+text.slice(end);
  }
 }
 return text;
}
export function appendExcerpt(doc:Document,source:Passage){
 const now=new Date();
 const created=new Date(now.getTime()-now.getTimezoneOffset()*60000).toISOString().slice(0,-1);
 const entry:Excerpt={...source,id:nextId(doc.body),created,thought:''};
 const body=insertSource(doc.body||'# '+escapeText(basename(source.display_path||source.path)),doc.path,entry);
 const separator=entriesOf(doc.body).length?'\n\n---\n\n':'\n\n';
 return {entry,body:body+separator+block(entry)+'\n'};
}
export function changeExcerpt(body:string,entry:Excerpt,thought:string|null){
 const {prefix,body:text}=splitFrontmatter(body),data=manual(body);
 const old=block(entry),updated={...entry,thought:thought?.trim()??''};
 const normalized=formatExcerptBody(text,[entry]).replace(/\r\n/g,'\n');
 const at=normalized.indexOf(old);
 if(at<0||at!==normalized.lastIndexOf(old)||!/^\s*$/.test(normalized.slice(at+old.length).split('\n',1)[0]))throw new Error('这条摘录已手动修改，请在摘录文件中编辑。');
 const left=normalized.slice(0,at),right=normalized.slice(at+old.length);
 if(thought===null){
  data.sources=data.sources.filter(s=>s.id!==entry.id);
  const remaining=left.endsWith('\n\n---\n\n')?left.slice(0,-7)+right:left+right.replace(/^\n+---\n\n/,'');
  // Cancelling a highlight bypasses the editor. Only renumber intact excerpt
  // blocks here, never replace bracketed numbers in handwritten Markdown.
  const entries=data.sources.filter((s):s is Excerpt=>'created' in s);
  const text=formatExcerptBody(remaining,entries);
  const blocks=entries.map(source=>{
   const raw=block(source);
   return {source,raw,at:text.indexOf(raw)};
  }).sort((a,b)=>a.at-b.at);
  if(entries.length!==data.sources.length||text.match(/\[\d+\]/g)?.length!==entries.length||blocks.some(b=>b.at<0))return header(prefix,data)+remaining;
  let result='',cursor=0;
  const sources:Excerpt[]=[];
  for(const {at,raw,source} of blocks){
   const id=sources.length+1;
   const updated={...source,id};
   sources.push(updated);
   result+=text.slice(cursor,at)+block(updated);
   cursor=at+raw.length;
  }
  return header(prefix,{...data,sources})+result+text.slice(cursor);
 }
 const item=data.sources.find(s=>s.id===entry.id) as Excerpt;
 item.thought=updated.thought;
 return header(prefix,data)+left+block(updated)+right;
}


// Keep source paths and surrounding text out of the system clipboard.
let clipboard:{token:string;source:Passage}|undefined;
export function copyReference(source:Passage){
 const token=requestId();
 function copy(e:ClipboardEvent){
  if(!e.clipboardData)return;
  e.preventDefault();
  const span=document.createElement('span');
  span.dataset.sagReference=token;span.textContent=source.quote;
  e.clipboardData.setData('text/plain',source.quote);
  e.clipboardData.setData('text/html',span.outerHTML);
  e.clipboardData.setData('application/x-sag-reference',token);
  clipboard={token,source};
 }
 document.addEventListener('copy',copy,{once:true});
 try{if(!document.execCommand('copy')||clipboard?.token!==token)throw new Error('浏览器不允许复制')}
 finally{document.removeEventListener('copy',copy)}
}
export function pastedReference(data:DataTransfer|null){
 if(!clipboard||!data)return;
 const {token,source}=clipboard;
 if(data.getData('application/x-sag-reference')===token||data.getData('text/html').includes('data-sag-reference="'+token+'"'))return source;
}
export function localizeDraft(body:string,path:string){
 if(!isNote(body))return body;
 const {prefix,body:text}=splitFrontmatter(body);
 if(!record.test(prefix))return body;
 const data=manual(body);
 for(const source of data.sources){
  source.path=relative(path,source.path);
  if(source.display_path)source.display_path=relative(path,source.display_path);
 }
 return header(prefix,data)+text;
}
