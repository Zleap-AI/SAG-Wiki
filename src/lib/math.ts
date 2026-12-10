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
import {displayEnvironment} from './markdown-chunks';
import './math.css';

// One answer can stream hundreds of distinct formulas; cap the cache so a long
// session cannot keep every rendered formula alive.
const RENDER_CACHE_LIMIT=256;
const rendered=new Map<string,string>();

const DISPLAY_ONLY_ENV=/\\begin\{(?:equation|align|alignat|gather|flalign|multline|eqnarray|subequations)\*?\}/;
const INLINE_ENVIRONMENT=/^\\begin\{((?:equation|align|aligned|alignat|gather|gathered|multline|eqnarray|flalign|split|cases|dcases|rcases|matrix|pmatrix|bmatrix|Bmatrix|vmatrix|Vmatrix|smallmatrix|array|CD)\*?)\}/;

// Map common LaTeX environments that KaTeX does not implement natively onto
// equivalent KaTeX environments while preserving the original TeX on `data-tex`.
function normalizeTeX(tex:string):string{
 let normalized=tex;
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
 return normalized;
}

export function renderMathHtml(tex:string,display:boolean):string{
 const key=(display?'b':'i')+tex;
 const cached=rendered.get(key);
 if(cached!==undefined)return cached;
 const html=katex.renderToString(normalizeTeX(tex),{displayMode:display,output:'htmlAndMathml',throwOnError:false,strict:'ignore',trust:false});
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

function hasUnescapedAt(src:string,index:number):boolean{
 let slashes=0;
 for(let i=index-1;i>=0&&src[i]==='\\';i--)slashes++;
 return (slashes&1)===0;
}

function findUnescaped(src:string,target:string,from:number):number{
 let pos=from;
 while(pos<src.length){
  const found=src.indexOf(target,pos);
  if(found<0)return -1;
  if(hasUnescapedAt(src,found))return found;
  pos=found+1;
 }
 return -1;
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
   if(/^\n[ \t]*\n/.test(src.slice(index)))return;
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

const inlineMath:MarkdownTokenizer={
 name:'inlineMath',
 level:'inline',
 start(src){
  const candidates:number[]=[];
  const dollar=src.indexOf('$');if(dollar>=0)candidates.push(dollar);
  const paren=src.indexOf('\\(');if(paren>=0)candidates.push(paren);
  const bracket=src.indexOf('\\[');if(bracket>=0)candidates.push(bracket);
  const env=src.indexOf('\\begin{');if(env>=0)candidates.push(env);
  return candidates.length?Math.min(...candidates):-1;
 },
 tokenize(src){
  if(src.startsWith('\\(')){
   const end=findUnescaped(src,'\\)',2);
   if(end>2){
    const rawInner=src.slice(2,end);
    const tex=rawInner.trim();
    if(tex&&!rawInner.includes('\n\n'))return mathToken('inlineMath',src.slice(0,end+2),tex,'\\(',DISPLAY_ONLY_ENV.test(tex));
   }
   return;
  }
  if(src.startsWith('\\[')){
   const end=findUnescaped(src,'\\]',2);
   if(end>2){
    const rawInner=src.slice(2,end);
    const tex=rawInner.trim();
    if(tex&&!rawInner.includes('\n\n')&&bracketMath(rawInner)){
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
    if(tex&&!rawInner.includes('\n\n')){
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
     if(!raw.includes('\n\n'))return mathToken('inlineMath',raw,raw.trim(),'env',raw.includes('\n')||DISPLAY_ONLY_ENV.test(raw));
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
   const tail=/^[ \t]*(?:\n+|$)/.exec(src.slice(end+2));
   if(!tail)return;
   const tex=src.slice(dollarOpen[0].length,end).trim();
   if(!tex)return;
   return mathToken('blockMath',src.slice(0,end+2+tail[0].length),tex,'$$',true);
  }
  const bracketOpen=/^ {0,3}\\\[/ .exec(src);
  if(bracketOpen){
   const end=findUnescaped(src,'\\]',bracketOpen[0].length);
   if(end<0)return;
   const tail=/^[ \t]*(?:\n+|$)/.exec(src.slice(end+2));
   if(!tail)return;
   const body=src.slice(bracketOpen[0].length,end);
   if(!bracketMath(body))return;
   return mathToken('blockMath',src.slice(0,end+2+tail[0].length),body.trim(),'\\[',true);
  }
  const environment=displayEnvironment.exec(src);
  if(environment){
   const afterEnd=findMatchingEnvironmentEnd(src,environment[1],environment[0].length);
   if(afterEnd<0)return;
   const tail=/^[ \t]*(?:\n+|$)/.exec(src.slice(afterEnd));
   if(!tail)return;
   return mathToken('blockMath',src.slice(0,afterEnd+tail[0].length),src.slice(0,afterEnd).trim(),'env',true);
  }
  return;
 },
};

function serializeMath(tex:string,delim:string,block:boolean):string{
 if(delim==='env')return tex;
 if(delim==='\\(')return `\\(${tex}\\)`;
 if(delim==='\\[')return block?`\\[\n${tex}\n\\]`:`\\[${tex}\\]`;
 if(delim==='$$')return block?`$$\n${tex}\n$$`:`$$${tex}$$`;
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

    const closeEditor=(commit:boolean)=>{
     if(!editing)return;
     const nextValue=input?.value??currentTex;
     editing=false;
     input?.remove();input=null;
     output.hidden=false;
     dom.classList.remove('is-editing');
     const pos=typeof getPos==='function'?getPos():undefined;
     if(commit&&nextValue!==currentTex&&pos!==undefined&&editor.isEditable){
      const trimmed=nextValue.trim();
      if(trimmed){
       editor.view.dispatch(editor.state.tr.setNodeMarkup(pos,undefined,{...node.attrs,tex:trimmed}));
      }
     }
     editor.commands.focus();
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
      if(keyEvent.key==='Escape'){keyEvent.preventDefault();closeEditor(false);}
      else if(keyEvent.key==='Enter'&&(!block||keyEvent.metaKey||keyEvent.ctrlKey)){keyEvent.preventDefault();closeEditor(true);}
     });
     field.addEventListener('blur',()=>closeEditor(true));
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

export const InlineMath=mathNode('inlineMath',false);
export const BlockMath=mathNode('blockMath',true);
export const mathExtensions=[InlineMath,BlockMath];
