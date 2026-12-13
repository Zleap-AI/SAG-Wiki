import {Table,TableCell,TableHeader,TableRow} from '@tiptap/extension-table';
import {TaskItem,TaskList} from '@tiptap/extension-list';
import type {AnyExtension,MarkdownTokenizer} from '@tiptap/core';
import {Extension,Mark} from '@tiptap/core';
import {findUnescaped,hasUnescapedAt} from './markdown-chunks';

// Converted PDFs keep superscripts and subscripts as inline HTML. Register them
// as marks so the reading view keeps the runs instead of dropping the tags.
// The editor path protects the same tags as raw HTML, so only readers use these.
export const Subscript=Mark.create({name:'subscript',parseHTML:()=>[{tag:'sub'}],renderHTML:()=>['sub',0]});
export const Superscript=Mark.create({name:'superscript',parseHTML:()=>[{tag:'sup'}],renderHTML:()=>['sup',0]});

// Reading keeps the alignment used by README HTML without accepting arbitrary styles.
export const ReadHtmlAlignment=Extension.create({
 name:'readHtmlAlignment',
 addGlobalAttributes(){return [{types:['paragraph','heading'],attributes:{textAlign:{
  default:null,
  parseHTML:element=>{const align=element.getAttribute('align')||element.style.textAlign;return /^(left|center|right|justify)$/.test(align)?align:null},
  renderHTML:attributes=>attributes.textAlign?{style:`text-align: ${attributes.textAlign}`}:{},
 }}}]},
});

// The upstream Table and TaskList Markdown tokenizers split the whole remaining
// source on every block, which makes parsing quadratic: a 1 MB document took
// seconds and 5 MB took minutes. These wrappers give them only the text they
// can inspect, so results are identical and parsing stays linear.
type Tokenizer=MarkdownTokenizer&{start:(src:string)=>number};

function firstLines(src:string,count:number){
 let end=-1;
 for(let line=0;line<count;line++){end=src.indexOf('\n',end+1);if(end<0)return src}
 return src.slice(0,end);
}

// Shortest prefix that still holds the first `count` non-space characters plus the
// whitespace run after them, so an anchored pattern with `\s` runs sees the same text.
function leadingTokens(src:string,count:number){
 let seen=0,index=0;
 while(index<src.length&&seen<count){if(!/\s/.test(src[index]))seen++;index++}
 while(index<src.length&&/\s/.test(src[index]))index++;
 return src.slice(0,index);
}

function firstContentLine(src:string){
 let start=0;
 for(;;){
  const end=src.indexOf('\n',start),line=end<0?src.slice(start):src.slice(start,end);
  if(line.trim()!==''||end<0)return line;
  start=end+1;
 }
}

function escapeUnescapedPipes(text:string):string{
 let result='';
 for(let i=0;i<text.length;i++){
  if(text[i]==='|'&&hasUnescapedAt(text,i))result+='\\';
  result+=text[i];
 }
 return result;
}

function escapeMathPipesInRow(line:string):string{
 let out='',i=0;
 while(i<line.length){
  if(line[i]==='\\'&&i+1<line.length){
   const next=line[i+1];
   if(next==='('||next==='['){
    const close=next==='('?'\\)':'\\]';
    const end=findUnescaped(line,close,i+2);
    if(end>=0){
     out+=line.slice(i,i+2)+escapeUnescapedPipes(line.slice(i+2,end))+close;
     i=end+2;
     continue;
    }
   }
   out+=line[i]+next;
   i+=2;
   continue;
  }
  if(line[i]==='`'){
   let run=0;while(i+run<line.length&&line[i+run]==='`')run++;
   const end=line.indexOf('`'.repeat(run),i+run);
   if(end>=0){out+=line.slice(i,end+run);i=end+run;continue;}
   out+=line.slice(i,i+run);i+=run;continue;
  }
  if(line[i]==='$'){
   const dbl=line[i+1]==='$',delim=dbl?'$$':'$',start=i+delim.length;
   const end=findUnescaped(line,delim,start);
   if(end>start){
    const rawInner=line.slice(start,end);
    // Single-dollar spans obey the same symmetry/currency guard as inlineDollar
    // so multi-column price rows (`| Widget | $5 | $10 |`) keep their column pipes.
    const validSingle=dbl||(rawInner.trim()!==''&&(/^[ \t]/.test(rawInner)===/[ \t]$/.test(rawInner))&&!/\d/.test(line[end+1]??''));
    if(validSingle){
     out+=delim+escapeUnescapedPipes(rawInner)+delim;
     i=end+delim.length;
     continue;
    }
   }
  }
  out+=line[i++];
 }
 return out;
}

function sliceConsumedLines(source:string,raw:string):string{
 const trailing=raw.endsWith('\n');
 const count=(trailing?raw.slice(0,-1):raw).split('\n').length;
 let pos=0;
 for(let seen=0;seen<count;seen++){
  const next=source.indexOf('\n',pos);
  if(next<0)return source;
  pos=next+1;
 }
 return trailing?source.slice(0,pos):source.slice(0,pos-1);
}

function preprocessTableMathPipes(src:string):string{
 const lines=src.split('\n');
 if(lines.length<2)return src;
 const sep=lines[1];
 if(!/^[ \t|:]*-[ \t|:-]*$/.test(sep)||!sep.includes('|'))return src;
 let changed=false;
 const next=lines.map((line,index)=>{
  if(index===1||!line.includes('|')||(!line.includes('$')&&!line.includes('\\(')&&!line.includes('\\[')))return line;
  const escaped=escapeMathPipesInRow(line);
  if(escaped!==line)changed=true;
  return escaped;
 });
 return changed?next.join('\n'):src;
}

const tableTokenizer=Table.config.markdownTokenizer as Tokenizer;
// Only lines 0 and 1 matter to start(); tokenize() never reads past the first blank line.
export const BoundedTable=Table.extend({markdownTokenizer:{
 ...tableTokenizer,
 start:src=>tableTokenizer.start(firstLines(src,2)),
 tokenize:(src,tokens,lexer)=>{
  const blank=src.indexOf('\n\n');
  const candidate=blank<0?src:src.slice(0,blank);
  const mathProtected=preprocessTableMathPipes(candidate);
  const token=tableTokenizer.tokenize(mathProtected,tokens,lexer)
   ??(mathProtected!==candidate?lexer.blockTokens(mathProtected)[0]:undefined);
  if(!token||token.type!=='table')return undefined;
  if(mathProtected!==candidate&&typeof token.raw==='string'){
   return {...token,raw:sliceConsumedLines(candidate,token.raw)};
  }
  return token;
 },
}});

// Same members and order as TableKit.
export const BoundedTableKit:AnyExtension[]=[BoundedTable,TableCell,TableHeader,TableRow];

const taskItemPattern=/^(\s*)([-+*])\s+\[([ xX])\]\s+(.*)$/;
const taskTokenizer=TaskList.config.markdownTokenizer as Tokenizer;
// start() is anchored and spans at most four non-space characters; tokenize() bails
// unless the first non-blank line is a task item.
export const BoundedTaskList=TaskList.extend({markdownTokenizer:{
 ...taskTokenizer,
 start:src=>taskTokenizer.start(leadingTokens(src,4)),
 tokenize:(src,tokens,lexer)=>taskItemPattern.test(firstContentLine(src))?taskTokenizer.tokenize(src,tokens,lexer):undefined,
}});

export {TaskItem};
