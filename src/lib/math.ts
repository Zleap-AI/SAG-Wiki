// Math rendering for answers, reader previews, editor and search summaries.
//
// Formulas are kept as TeX on the node (`data-tex`) and rendered with KaTeX at
// render time. `htmlAndMathml` output keeps the visual layer identical across
// WebViews and gives screen readers the MathML layer. Invalid TeX never throws:
// KaTeX renders its own `.katex-error` box, and the source stays selectable.
import katex from 'katex';
import {Node} from '@tiptap/core';
import type {MarkdownToken, MarkdownTokenizer} from '@tiptap/core';
import type {DOMOutputSpec} from '@tiptap/pm/model';
import 'katex/dist/katex.min.css';
import {MATH_ENVIRONMENTS,displayEnvironment,findUnescaped,hasUnescapedAt} from './markdown-chunks';
import './math.css';

// One answer can stream hundreds of distinct formulas; cap the cache so a long
// session cannot keep every rendered formula alive.
const RENDER_CACHE_LIMIT=256;
const rendered=new Map<string,string>();

const DISPLAY_ONLY_ENV=/\\begin\{(?:equation|align|alignat|gather|flalign|multline|eqnarray|subequations)\*?\}/;
const INLINE_ENVIRONMENT=new RegExp(`^\\\\begin\\{(${MATH_ENVIRONMENTS})\\}`);
const BLANK_LINE=/\n[ \t]*\n/;
const BLOCK_TAIL=/[ \t]*(?:\n+|$)/y;

function matchBlockTail(src:string,offset:number):number{
 BLOCK_TAIL.lastIndex=offset;
 const match=BLOCK_TAIL.exec(src);
 return match?match[0].length:-1;
}

type TagSpan={start:number;end:number;star:boolean;arg:string;envDepth:number};

const EQUATION_SEPARATOR=/^(?:[\s,;]|(?:\.(?=\s|\\|$))|\\(?:q?quad|,|;|:|!| |\\(?:\[[^\]]*\])?|enspace|thinspace|medspace|thickspace|hspace\*?\{[^{}]*\}))+/;

// MinerU occasionally emits `\tag{\( ... \}` (escaped `}` instead of `\)}`) for
// symbolic tags like `(*)`, leaving both `\(` and `{` unclosed.
function repairTruncatedTagMath(tex:string):string{
 if(!/\\tag\*?\s*\{\s*\\\(/.test(tex))return tex;
 return tex.replace(/(\\tag\*?\s*\{\s*\\\((?:(?!\\\)|\\tag\b)[\s\S])*?)\\\}([ \t]*)$/g,(match,prefix,trail)=>{
  // Only repair when the backslash before `}` is unescaped (odd backslash count).
  let slashes=1;
  for(let i=prefix.length-1;i>=0&&prefix[i]==='\\';i--)slashes++;
  return (slashes&1)===1?`${prefix}\\)}`.concat(trail):match;
 });
}

function parseTagSpans(tex:string):TagSpan[]{
 const spans:TagSpan[]=[];
 let envDepth=0;
 for(let i=0;i<tex.length;){
  if(tex[i]!=='\\'){i++;continue;}
  if(tex[i+1]==='\\'){i+=2;continue;}
  if(tex.startsWith('\\begin{',i)){
   const close=tex.indexOf('}',i+7);
   if(close>0){envDepth++;i=close+1;continue;}
  }
  if(tex.startsWith('\\end{',i)){
   const close=tex.indexOf('}',i+5);
   if(close>0){envDepth=Math.max(0,envDepth-1);i=close+1;continue;}
  }
  if(tex.startsWith('\\tag',i)&&!/[A-Za-z]/.test(tex[i+4]??'')){
   let j=i+4;
   const star=tex[j]==='*';
   if(star)j++;
   while(j<tex.length&&/[ \t\r\n]/.test(tex[j]))j++;
   if(tex[j]==='{'){
    let depth=1,k=j+1;
    while(k<tex.length&&depth>0){
     if(tex[k]==='\\'){k+=2;continue;}
     if(tex[k]==='{')depth++;
     else if(tex[k]==='}')depth--;
     if(depth>0)k++;
    }
    if(depth===0){
     spans.push({start:i,end:k+1,star,arg:tex.slice(j+1,k),envDepth});
     i=k+1;
     continue;
    }
   }
  }
  i++;
  if(/[A-Za-z]/.test(tex[i]??'')){while(i<tex.length&&/[A-Za-z]/.test(tex[i]))i++;}
  else if(i<tex.length)i++;
 }
 return spans;
}

function hasTopLevelAmpersand(tex:string):boolean{
 let envDepth=0;
 for(let i=0;i<tex.length;){
  if(tex[i]==='\\'){
   if(tex[i+1]==='\\'){i+=2;continue;}
   if(tex.startsWith('\\begin{',i)){const close=tex.indexOf('}',i+7);if(close>0){envDepth++;i=close+1;continue;}}
   if(tex.startsWith('\\end{',i)){const close=tex.indexOf('}',i+5);if(close>0){envDepth=Math.max(0,envDepth-1);i=close+1;continue;}}
   i+=2;continue;
  }
  if(tex[i]==='&'&&envDepth===0)return true;
  i++;
 }
 return false;
}

function promoteOuterTaggedSubEnv(tex:string):string{
 const trimmed=tex.trim();
 for(const [from,to] of [['aligned','align*'],['gathered','gather*']] as const){
  const open=`\\begin{${from}}`,close=`\\end{${from}}`;
  if(!trimmed.startsWith(open)||!trimmed.endsWith(close))continue;
  const end=findMatchingEnvironmentEnd(trimmed,from,open.length);
  if(end===trimmed.length)return `\\begin{${to}}${trimmed.slice(open.length,trimmed.length-close.length)}\\end{${to}}`;
 }
 return tex;
}

function normalizeTags(tex:string,display:boolean):string{
 if(!tex.includes('\\tag'))return tex;
 let normalized=repairTruncatedTagMath(tex);
 let spans=parseTagSpans(normalized);
 if(!spans.length)return normalized;

 // Collapse consecutive duplicate/partial OCR tags (e.g. `\tag{30}\tag{30.84}`),
 // keeping the final tag in each consecutive run.
 const dropped=new Set<number>();
 for(let i=0;i+1<spans.length;i++){
  if(normalized.slice(spans[i].end,spans[i+1].start).trim()==='')dropped.add(i);
 }
 if(dropped.size){
  let rebuilt='',cursor=0;
  for(let i=0;i<spans.length;i++){
   if(!dropped.has(i))continue;
   rebuilt+=normalized.slice(cursor,spans[i].start);
   cursor=spans[i].end;
  }
  rebuilt+=normalized.slice(cursor);
  normalized=rebuilt;
  spans=parseTagSpans(normalized);
 }

 // KaTeX rejects `\tag` in inline math; render the tag cleanly inline instead of failing.
 if(!display){
  let rebuilt='',cursor=0;
  for(const span of spans){
   rebuilt+=normalized.slice(cursor,span.start);
   rebuilt+=span.star?`\\quad\\text{${span.arg}}`:`\\quad(\\text{${span.arg}})`;
   cursor=span.end;
  }
  return rebuilt+normalized.slice(cursor);
 }

 // If an outer `equation`/`equation*` wraps multiple `\tag`s, unwrap it so the
 // multi-tag splitter below can promote it into `gather*`/`align*`.
 const depth1Tags=spans.filter(span=>span.envDepth===1);
 if(depth1Tags.length>=2){
  const trimmed=normalized.trim();
  const eqOpen=/^\\begin\{(equation\*?)\}/.exec(trimmed);
  if(eqOpen){
   const close=`\\end{${eqOpen[1]}}`;
   if(trimmed.endsWith(close)&&findMatchingEnvironmentEnd(trimmed,eqOpen[1],eqOpen[0].length)===trimmed.length){
    normalized=trimmed.slice(eqOpen[0].length,trimmed.length-close.length).trim();
    spans=parseTagSpans(normalized);
   }
  }
 }

 // Promote top-level `aligned`/`gathered` wrappers that contain `\tag` into `align*`/`gather*`.
 if(spans.some(span=>span.envDepth===1)){
  normalized=promoteOuterTaggedSubEnv(normalized);
 }

 // KaTeX allows only one top-level `\tag` per display block. When a model or converter
 // puts multiple numbered equations in one block (e.g. `eq1 \tag{1}, \qquad eq2 \tag{2}`),
 // split them into rows of a `gather*` (or `align*` if top-level `&` is used).
 const topTags=spans.filter(span=>span.envDepth===0);
 if(topTags.length>=2){
  const rows:string[]=[];
  let cursor=0;
  for(let i=0;i<topTags.length;i++){
   let part=normalized.slice(cursor,topTags[i].end);
   if(i>0)part=part.replace(EQUATION_SEPARATOR,'');
   part=part.trim();
   if(part)rows.push(part);
   cursor=topTags[i].end;
  }
  const tail=normalized.slice(cursor).replace(EQUATION_SEPARATOR,'').trim();
  if(tail)rows.push(tail);
  if(rows.length>=2){
   const env=rows.some(hasTopLevelAmpersand)?'align*':'gather*';
   return `\\begin{${env}}\n${rows.join(' \\\\\n')}\n\\end{${env}}`;
  }
 }
 return normalized;
}

// Map common LaTeX environments and OCR/LLM tag patterns that KaTeX does not implement
// natively onto equivalent KaTeX forms while preserving the original TeX on `data-tex`.
function normalizeTeX(tex:string,display:boolean):string{
 let normalized=tex;
 if(normalized.includes('&lt;')||normalized.includes('&gt;')){
  normalized=normalized.replace(/&lt;/g,'<').replace(/&gt;/g,'>');
 }
 if(normalized.includes('\\begin{subequations}')){
  normalized=normalized.replace(/\\begin\{subequations\}\s*/g,'').replace(/\s*\\end\{subequations\}/g,'');
 }
 if(normalized.includes('\\begin{multline')){
  normalized=normalized.replace(/\\begin\{multline\*?\}/g,'\\begin{gathered}').replace(/\\end\{multline\*?\}/g,'\\end{gathered}');
 }
 if(normalized.includes('\\begin{flalign')){
  normalized=normalized.replace(/\\begin\{flalign(\*?)\}/g,'\\begin{align$1}').replace(/\\end\{flalign(\*?)\}/g,'\\end{align$1}');
 }
 if(normalized.includes('\\begin{eqnarray')){
  normalized=normalized.replace(/\\begin\{eqnarray\*?\}/g,'\\begin{array}{rcl}').replace(/\\end\{eqnarray\*?\}/g,'\\end{array}');
 }
 return normalizeTags(normalized,display);
}

export function renderMathHtml(tex:string,display:boolean):string{
 const key=(display?'b':'i')+tex;
 const cached=rendered.get(key);
 if(cached!==undefined){rendered.delete(key);rendered.set(key,cached);return cached;}
 const html=katex.renderToString(normalizeTeX(tex,display),{displayMode:display,output:'htmlAndMathml',throwOnError:false,strict:'ignore',trust:false});
 if(rendered.size>=RENDER_CACHE_LIMIT)rendered.delete(rendered.keys().next().value!);
 rendered.set(key,html);
 return html;
}

function mathElement(tex:string,display:boolean,block:boolean=display):HTMLElement{
 // A block wrapper keeps KaTeX's own display spacing instead of inheriting none.
 const element=document.createElement(block?'div':'span');
 element.className=block?'math-block':(display?'math-inline math-inline-display':'math-inline');
 element.dataset.tex=tex;
 element.setAttribute('role','math');
 const output=document.createElement('span');
 output.className='math-output';
 output.innerHTML=renderMathHtml(tex,display);
 element.append(output);
 return element;
}

type MathDelim='$'|'$$'|'\\('|'\\['|'env';
type MathToken=MarkdownToken&{delim?:MathDelim;display?:boolean};

function mathToken(type:string,raw:string,tex:string,delim:MathDelim,display?:boolean):MathToken{
 return {type,raw,text:tex,delim,display};
}

function findMatchingEnvironmentEnd(src:string,envName:string,bodyStart:number):number{
 const escapedName=envName.replace('*','\\*');
 const pattern=new RegExp(`\\\\(begin|end)\\{${escapedName}\\}`,'g');
 pattern.lastIndex=bodyStart;
 let depth=1;
 for(let match=pattern.exec(src);match;match=pattern.exec(src)){
  if(!hasUnescapedAt(src,match.index))continue;
  if(match[1]==='begin')depth++;
  else if(--depth===0)return match.index+match[0].length;
 }
 return -1;
}

// `$…$` stays prose when the closing `$` is followed by a digit (prices), when
// edge whitespace is asymmetric ("$5 and $10"), or when the body is a currency
// thousands amount (`$1,000$`), leading-dot footer (`$.04$`), or orphan script
// fragment (`V$_{0}$`). Standard numeric math (`$0$`, `$-1$`, `$3.14$`) renders.
function inlineMathBody(tex:string):boolean{
 // PDF extraction can split off a script-only fragment (e.g. `V$_{0}$`).
 // Require the whole body to be scripts: leading scripts may precede a base
 // (`_{2}^{3}He`), and escaped trailing markers (`x\_`) are valid TeX.
 if(/^(?:[_^](?:\{[^{}]*\}|\\[a-zA-Z]+|[^\s\\{}_^]))+$/.test(tex))return false;
 // Converted PDF page footers like `$.04$`.
 if(/^\.\d+$/.test(tex))return false;
 // Currency amounts with thousands separators like `$1,000$` or `$12,345.67$`.
 if(/^\d{1,3}(?:,\d{3})+(?:\.\d+)?$/.test(tex))return false;
 // Currency followed by CJK punctuation when adjacent to another `$` (e.g. `$50，$x > 50$`).
 if(/^\d+(?:\.\d+)?[，。；：、]+$/.test(tex))return false;
 // Pure punctuation/dashes with no digits or symbols.
 if(/^[\s.,:\u2013\u2014-]+$/.test(tex))return false;
 return true;
}

function inlineDollar(src:string):MathToken|undefined{
 if(src[0]!=='$'||src[1]==='$')return;
 for(let index=1;index<src.length;index++){
  const char=src[index];
  if(char==='\\'){index++;continue;}
  if(char==='\n'){
   let next=index+1;
   while(src[next]===' '||src[next]==='\t')next++;
   if(src[next]==='\n')return;
   continue;
  }
  if(char!=='$')continue;
  const rawInner=src.slice(1,index);
  const tex=rawInner.trim();
  if(!tex)return;
  // Require either no edge whitespace (`$x$`) or symmetric spaces (`$ x + y $`).
  // Asymmetric whitespace rejects currency prose such as `$5 and $10` or `$5, so $x=1$`.
  // Symmetric spaces also reject plain prose words (e.g. `$ or $` between a skipped
  // fragment like `V$_{0}$` and the next formula `$V_1$`).
  const leadSpace=/^[ \t\n]/.test(rawInner),trailSpace=/[ \t\n]$/.test(rawInner);
  if(leadSpace!==trailSpace)return;
  if(leadSpace&&(/^[a-zA-Z]{2,}(?:\s+[a-zA-Z]+)*$/.test(tex)||/^[\p{Script=Han}\s，。；：、]+$/u.test(tex)))return;
  if(/\d/.test(src[index+1]??''))return;
  if(!inlineMathBody(tex))return;
  return mathToken('inlineMath',src.slice(0,index+1),tex,'$',DISPLAY_ONLY_ENV.test(tex));
 }
 return;
}

// `\[…\]` also appears in prose as escaped citation brackets (`\[1\]`, `\[2,3\]`).
// Only a body that carries math syntax or a symbol becomes math.
function bracketMath(tex:string):boolean{
 return tex.trim()!==''&&!/^[0-9\s,.\u2013\u2014-]+$/.test(tex);
}

function findInlineMathStart(src:string):number{
 const candidates:number[]=[];
 const dollar=src.indexOf('$');if(dollar>=0)candidates.push(dollar);
 const paren=src.indexOf('\\(');if(paren>=0)candidates.push(paren);
 const bracket=src.indexOf('\\[');if(bracket>=0)candidates.push(bracket);
 const env=src.indexOf('\\begin{');if(env>=0)candidates.push(env);
 return candidates.length?Math.min(...candidates):-1;
}

const inlineMath:MarkdownTokenizer={
 name:'inlineMath',
 level:'inline',
 start:findInlineMathStart,
 tokenize(src){
  if(src.startsWith('\\(')){
   const end=findUnescaped(src,'\\)',2);
   if(end>2){
    const rawInner=src.slice(2,end);
    const tex=rawInner.trim();
    if(tex&&!BLANK_LINE.test(rawInner))return mathToken('inlineMath',src.slice(0,end+2),tex,'\\(',DISPLAY_ONLY_ENV.test(tex));
   }
   return;
  }
  if(src.startsWith('\\[')){
   const end=findUnescaped(src,'\\]',2);
   if(end>2){
    const rawInner=src.slice(2,end);
    const tex=rawInner.trim();
    if(tex&&!BLANK_LINE.test(rawInner)&&bracketMath(rawInner)){
     return mathToken('inlineMath',src.slice(0,end+2),tex,'\\[',rawInner.includes('\n')||DISPLAY_ONLY_ENV.test(tex));
    }
   }
   return;
  }
  if(src.startsWith('$$')){
   const end=findUnescaped(src,'$$',2);
   if(end>2){
    const rawInner=src.slice(2,end);
    const tex=rawInner.trim();
    if(tex&&!BLANK_LINE.test(rawInner)){
     return mathToken('inlineMath',src.slice(0,end+2),tex,'$$',rawInner.includes('\n')||DISPLAY_ONLY_ENV.test(tex));
    }
   }
   return;
  }
  if(src.startsWith('\\begin{')){
   const env=INLINE_ENVIRONMENT.exec(src);
   if(env){
    const afterEnd=findMatchingEnvironmentEnd(src,env[1],env[0].length);
    if(afterEnd>0){
     const raw=src.slice(0,afterEnd);
     if(!BLANK_LINE.test(raw))return mathToken('inlineMath',raw,raw.trim(),'env',raw.includes('\n')||DISPLAY_ONLY_ENV.test(raw));
    }
   }
   return;
  }
  return inlineDollar(src);
 },
};

// Display math owns whole blocks so blank lines inside `aligned`/`cases` stay
// inside one node instead of becoming separate paragraphs. Always match the
// first unescaped closing delimiter so trailing text (like `$$x = 1$$ (1)`)
// never swallows across subsequent paragraphs into a later `$$` block.
const displayEnvironmentStart=new RegExp(displayEnvironment.source,'m');
const blockMath:MarkdownTokenizer={
 name:'blockMath',
 level:'block',
 start(src){
  const candidates:number[]=[];
  if(src.includes('$$')){const i=src.search(/^ {0,3}\$\$/m);if(i>=0)candidates.push(i);}
  if(src.includes('\\[')){const i=src.search(/^ {0,3}\\\[/m);if(i>=0)candidates.push(i);}
  if(src.includes('\\begin{')){const i=src.search(displayEnvironmentStart);if(i>=0)candidates.push(i);}
  return candidates.length?Math.min(...candidates):-1;
 },
 tokenize(src){
  const dollarOpen=/^ {0,3}\$\$/.exec(src);
  if(dollarOpen){
   const end=findUnescaped(src,'$$',dollarOpen[0].length);
   if(end<0)return;
   const tailLen=matchBlockTail(src,end+2);
   if(tailLen<0)return;
   const tex=src.slice(dollarOpen[0].length,end).trim();
   if(!tex)return;
   return mathToken('blockMath',src.slice(0,end+2+tailLen),tex,'$$',true);
  }
  const bracketOpen=/^ {0,3}\\\[/ .exec(src);
  if(bracketOpen){
   const end=findUnescaped(src,'\\]',bracketOpen[0].length);
   if(end<0)return;
   const tailLen=matchBlockTail(src,end+2);
   if(tailLen<0)return;
   const body=src.slice(bracketOpen[0].length,end);
   if(!bracketMath(body))return;
   return mathToken('blockMath',src.slice(0,end+2+tailLen),body.trim(),'\\[',true);
  }
  const environment=displayEnvironment.exec(src);
  if(environment){
   const afterEnd=findMatchingEnvironmentEnd(src,environment[1],environment[0].length);
   if(afterEnd<0)return;
   const tailLen=matchBlockTail(src,afterEnd);
   if(tailLen<0)return;
   return mathToken('blockMath',src.slice(0,afterEnd+tailLen),src.slice(0,afterEnd).trim(),'env',true);
  }
  return;
 },
};

function serializeMath(tex:string,delim:string,block:boolean):string{
 if(delim==='env'&&/^\\begin\{/.test(tex))return tex;
 if(delim==='\\(')return `\\(${tex}\\)`;
 if(delim==='\\[')return block?`\\[\n${tex}\n\\]`:`\\[${tex}\\]`;
 if(delim==='$$'||delim==='env')return block?`$$\n${tex}\n$$`:`$$${tex}$$`;
 return `$${tex}$`;
}

function mathNode(name:string,block:boolean){
 return Node.create({
  name,
  group:block?'block':'inline',
  inline:!block,
  atom:true,
  selectable:true,
  draggable:false,
  addAttributes(){
   return {
    tex:{
     default:'',
     parseHTML:element=>element.getAttribute('data-tex')??'',
     renderHTML:attributes=>({'data-tex':attributes.tex}),
    },
    delim:{
     default:block?'$$':'$',
     parseHTML:()=>block?'$$':'$',
     renderHTML:()=>({}),
    },
    display:{
     default:block,
     parseHTML:element=>block||element.classList.contains('math-inline-display'),
     renderHTML:()=>({}),
    },
   };
  },
  parseHTML(){
   return [{tag:block?'div.math-block':'span.math-inline'}];
  },
  renderHTML({node}){
   const tex=String(node.attrs.tex??'');
   const display=block||Boolean(node.attrs.display);
   return mathElement(tex,display,block) as unknown as DOMOutputSpec;
  },
  parseMarkdown(this:{name:string},token,helpers){
   const mathTok=token as MathToken;
   return helpers.createNode(this.name,{
    tex:String(token.text??''),
    delim:mathTok.delim??(block?'$$':'$'),
    display:block||Boolean(mathTok.display),
   });
  },
  renderMarkdown(node){
   const tex=String(node.attrs?.tex??'');
   const delim=String(node.attrs?.delim??(block?'$$':'$'));
   return serializeMath(tex,delim,block);
  },
  addNodeView(){
   return ({node,editor,getPos})=>{
    const dom=document.createElement(block?'div':'span');
    const output=document.createElement('span');
    output.className='math-output';
    output.setAttribute('contenteditable','false');
    let currentTex=String(node.attrs.tex??'');
    let currentDisplay=block||Boolean(node.attrs.display);
    let editing=false;
    let input:HTMLInputElement|HTMLTextAreaElement|null=null;

    const sync=()=>{
     dom.className=block?'math-block':(currentDisplay?'math-inline math-inline-display':'math-inline');
     if(editing)dom.classList.add('is-editing');
     dom.dataset.tex=currentTex;
     dom.setAttribute('role','math');
     output.innerHTML=renderMathHtml(currentTex,currentDisplay);
    };

    const closeEditor=(commit:boolean,refocus:boolean)=>{
     if(!editing)return;
     const nextValue=input?.value??currentTex;
     editing=false;
     input?.remove();input=null;
     output.hidden=false;
     dom.classList.remove('is-editing');
     const pos=typeof getPos==='function'?getPos():undefined;
     if(commit&&nextValue!==currentTex&&pos!==undefined&&editor.isEditable){
      const trimmed=nextValue.trim();
      const target=editor.state.doc.nodeAt(pos);
      if(trimmed&&target&&target.type===node.type){
       const delim=String(target.attrs.delim??(block?'$$':'$'));
       const nextDisplay=block||DISPLAY_ONLY_ENV.test(trimmed)||((delim==='$$'||delim==='\\['||delim==='env')&&trimmed.includes('\n'));
       editor.view.dispatch(editor.state.tr.setNodeMarkup(pos,undefined,{...target.attrs,tex:trimmed,display:nextDisplay}));
      }
     }
     if(refocus)editor.commands.focus();
    };

    const openEditor=()=>{
     if(editing||!editor.isEditable)return;
     editing=true;
     dom.classList.add('is-editing');
     output.hidden=true;
     const field=document.createElement(block?'textarea':'input');
     field.className=block?'math-source-editor math-source-block':'math-source-editor math-source-inline';
     field.value=currentTex;
     field.setAttribute('aria-label','TeX');
     if(field instanceof HTMLTextAreaElement){
      field.rows=Math.min(12,Math.max(2,currentTex.split('\n').length+1));
     }else{
      field.size=Math.max(6,Math.min(60,currentTex.length+2));
      field.addEventListener('input',()=>{field.size=Math.max(6,Math.min(60,field.value.length+2));});
     }
     field.addEventListener('keydown',(event:Event)=>{
      const keyEvent=event as KeyboardEvent;
      if(keyEvent.isComposing||keyEvent.keyCode===229)return;
      if(keyEvent.key==='Escape'){keyEvent.preventDefault();closeEditor(false,true);}
      else if(keyEvent.key==='Enter'&&(!block||keyEvent.metaKey||keyEvent.ctrlKey)){keyEvent.preventDefault();closeEditor(true,true);}
     });
     field.addEventListener('blur',()=>closeEditor(true,false));
     input=field;
     dom.append(field);
     field.focus();
     field.select();
    };

    dom.addEventListener('dblclick',(event)=>{
     if(!editor.isEditable)return;
     event.preventDefault();
     event.stopPropagation();
     openEditor();
    });

    dom.append(output);
    sync();

    return {
     dom,
     update(next){
      if(next.type!==node.type)return false;
      node=next;
      const nextTex=String(next.attrs.tex??'');
      const nextDisplay=block||Boolean(next.attrs.display);
      if(nextTex!==currentTex||nextDisplay!==currentDisplay){
       currentTex=nextTex;
       currentDisplay=nextDisplay;
       sync();
      }
      return true;
     },
     ignoreMutation:()=>true,
     stopEvent:event=>editing||event.type==='dblclick',
     destroy(){input?.remove();input=null;},
    };
   };
  },
  markdownTokenizer:block?blockMath:inlineMath,
 });
}

export function hydrateHtmlTableMath(tableHtml:string):string{
 if(!tableHtml.includes('$')&&!tableHtml.includes('\\(')&&!tableHtml.includes('\\[')&&!tableHtml.includes('\\begin{'))return tableHtml;
 const doc=new DOMParser().parseFromString(tableHtml,'text/html');
 const walker=doc.createTreeWalker(doc.body,typeof NodeFilter==='undefined'?4:NodeFilter.SHOW_TEXT);
 const nodes:Text[]=[];
 while(walker.nextNode())nodes.push(walker.currentNode as Text);
 let changed=false;
 for(const node of nodes){
  const parent=node.parentElement;
  if(!parent||!parent.closest('td,th')||parent.closest('code,pre,script,style,svg,math,.math-inline,.math-block'))continue;
  const value=node.textContent??'';
  if(!value.includes('$')&&!value.includes('\\(')&&!value.includes('\\[')&&!value.includes('\\begin{'))continue;
  let cursor=0;
  let fragment:DocumentFragment|null=null;
  while(cursor<value.length){
   const rest=value.slice(cursor);
   const start=findInlineMathStart(rest);
   if(start<0)break;
   const token=inlineMath.tokenize(rest.slice(start),[],{} as never) as MathToken|undefined;
   if(token&&typeof token.raw==='string'&&token.raw.length>0){
    if(!fragment)fragment=doc.createDocumentFragment();
    if(start>0)fragment.append(rest.slice(0,start));
    const span=doc.createElement('span');
    span.className=token.display?'math-inline math-inline-display':'math-inline';
    span.setAttribute('data-tex',String(token.text??''));
    fragment.append(span);
    cursor+=start+token.raw.length;
    changed=true;
   }else{
    if(fragment)fragment.append(rest.slice(0,start+1));
    cursor+=start+1;
   }
  }
  if(fragment){
   if(cursor<value.length)fragment.append(value.slice(cursor));
   node.replaceWith(fragment);
  }
 }
 return changed?doc.body.innerHTML:tableHtml;
}

export const InlineMath=mathNode('inlineMath',false);
export const BlockMath=mathNode('blockMath',true);
export const mathExtensions=[InlineMath,BlockMath];
