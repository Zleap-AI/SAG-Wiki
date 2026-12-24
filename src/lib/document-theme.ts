import {api} from './api';
import {presets} from './document-presets';

export const themeKey='sag.documentTheme';
export type ThemeDraft={name:string;custom:string};
export type ThemeFile={name:string;css:string;missing:number};
const formalDocument=`
 body{background:#fff;color:#161616;font-family:FangSong,STFangsong,"Songti SC",SimSun,serif;line-height:2}
 h1,h2,h3{color:inherit;line-height:1.5}
 h1{font-family:"FZXiaoBiaoSong-B05S","Songti SC",SimSun,serif;text-align:center;font-size:1.65em;letter-spacing:.04em;margin:.8em 0}
 h2{font-family:SimHei,"PingFang SC",sans-serif;font-size:1.1em;margin:.75em 0 .25em}
 h3{font-family:KaiTi,STKaiti,serif;font-size:1.05em;margin:.5em 0 .25em}
 p{margin:0;text-indent:2em;text-align:justify;line-height:2}
 li p,td p,th p,blockquote p{text-indent:0;text-align:inherit}
 blockquote{border:0;background:transparent;color:inherit;padding:0 2em 0 0;margin:1em 0;text-align:right;font-style:normal}
 th,td{border-color:#999}`;

export const builtins: Record<string,string>={
 ...presets,
 default:'',
 academic:`
 body{background:#fff;color:#222;font-family:"Times New Roman","Songti SC",serif;line-height:1.75}
 h1{text-align:center;font-size:2em} h2{font-size:1.45em} h3{font-style:italic}
 p{text-align:justify} blockquote{margin-inline:2em;padding:0;border:none;color:#555;font-style:italic}
 a{color:#214a80} th,td{border:0;border-bottom:1px solid #bbb} th{border-block:2px solid #333;background:transparent}`,
 thesis:`
 body{background:#fff;color:#191919;font-family:"Times New Roman","Songti SC",SimSun,serif;line-height:1.8}
 h1{text-align:center;font-size:1.65em;line-height:1.45;letter-spacing:.04em;margin:1em 0}
 h2,h3{font-family:SimHei,"PingFang SC",sans-serif;font-weight:600;line-height:1.5;margin:1.2em 0 .4em}
 h2{font-size:1.22em} h3{font-size:1.08em}
 p{text-indent:2em;text-align:justify;line-height:1.8;margin:.25em 0}
 li p,th p,td p,blockquote p{text-indent:0;text-align:inherit}
 blockquote{margin:1em 2em;padding:0;border:none;color:#444;font-size:.95em}
 td,th{background:transparent;border:0} th{border-top:2px solid #222;border-bottom:1px solid #555}
 tbody tr:last-child td{border-bottom:2px solid #222}`,
 journal:`
 body{background:#fff;color:#202020;font-family:"Times New Roman",Times,"Songti SC",serif;line-height:1.55}
 h1{text-align:center;font-size:1.85em;line-height:1.25;margin:1em 0 .75em}
 h2{font-size:1.05em;text-align:center;text-transform:uppercase;letter-spacing:.08em;margin:1.3em 0 .45em}
 h3{font-weight:normal;font-style:italic;font-size:1.1em}
 p{text-align:justify;line-height:1.55;margin:.5em 0}
 blockquote{color:#333;border:0;padding:0;font-size:.95em;margin:.8em 2em;font-style:italic}
 a{color:#234971} th,td{border:0;border-bottom:1px solid #aaa} th{background:transparent;border-top:1px solid #222}`,
 notice:formalDocument,
 letterhead:formalDocument+`
 h1{color:#b21d21;font-size:1.85em;letter-spacing:.1em;border-bottom:2px solid currentColor;padding-bottom:.34em;margin:1em 0 .65em}
 h2{font-family:"Songti SC",SimSun,serif;text-align:center;font-size:1.32em;margin:.6em 0}`,
 report:`
 body{background:#fff;color:#222;font-family:system-ui,sans-serif;line-height:1.8}
 h1{color:#193754;font-size:1.75em;line-height:1.4;border-bottom:2px solid #214c74;padding-bottom:.35em;margin:1em 0}
 h2{font-size:1.2em;color:#214c74;margin:1em 0 .35em} h3{font-size:1.05em}
 p{line-height:1.8;margin:.45em 0;text-align:justify}
 blockquote{color:#193754;background:#f1f5f9;border-left:3px solid #37658f;padding:.45em 1em;margin:1em 0}
 th{color:#fff;background:#214c74} td,th{border-color:#d7e0e8}`,
 paper:`
 body{background:#faf7ee;color:#423c32;font-family:Georgia,"Songti SC","Noto Serif CJK SC",serif;line-height:1.95}
 h1,h2,h3{color:#693f2c;font-weight:700} h2{border-bottom:1px solid #ded4c1;padding-bottom:.32em}
 a{color:#986044} blockquote{color:#77624c;border-left:3px solid #b5a081;padding:.2em 1em;background:#f3eddf}
 code,pre,th{background:#efe8d9;border-color:#ded4c1} td,th{border-color:#ded4c1}`,
 forest:`
 body{background:#fff;color:#263f3a;line-height:1.85}
 h1,h2,h3,a{color:#146456} h2{border-left:4px solid #2d8878;padding-left:.55em}
 blockquote{color:#385951;border-left:3px solid #509687;padding:.25em 1em;background:#eff7f4}
 code,pre,th{background:#eff7f4;border-color:#cfe4dd} td,th{border-color:#cfe4dd}`,
 night:`
 body{background:#21252e;color:#dbe1ee;line-height:1.85}
 h1,h2,h3{color:#f1f4fc} a{color:#a1c2fa}
 blockquote{color:#b4c4dd;border-left:3px solid #879fce;background:#2a303d;padding:.25em 1em}
 code,pre,th{color:#dbe6ff;background:#303749;border-color:#47516a} td,th,hr{border-color:#47516a}`
};

export const documentSizes=[14,15,16,18];
export function themeOptions(t:(label:string)=>string,files:string[]){
 return [
  {value:'default',label:t('默认')},
  {value:'paper',label:t('书页')},
  {value:'forest',label:t('青松')},
  {value:'night',label:t('夜读')},
  {value:'academic',label:t('学术')},
  {value:'thesis',label:t('中文论文')},
  {value:'journal',label:t('英文论文')},
  {value:'notice',label:t('公文通知')},
  {value:'letterhead',label:t('红头文件')},
  {value:'report',label:t('工作报告')},
  ...Object.keys(presets).map(value=>({value,label:value})),
  ...files.map(value=>({value,label:value}))
 ];
}

export function currentTheme():ThemeDraft {
 const saved=localStorage.getItem(themeKey);
 return saved?JSON.parse(saved):{name:'default',custom:''};
}

export async function loadTheme(name:string):Promise<ThemeFile>{
 if(Object.hasOwn(builtins,name))return {name,css:builtins[name],missing:0};
 return api('read_document_theme',{name});
}

// Only match document elements. Never pass through an unscoped selector or a sibling of the root.
export function themeSelector(input:string,root:string){
 const selector=input.trim().replace(/^(?:(?:html|body|:root|#write)(?=$|[ >])\s*)+/i,'')
  .replace(/\.md-fences\b|\.CodeMirror\b/g,'pre').replace(/\.md-inline-code\b/g,'code')
  .replace(/\.md-header\b/g,'').replace(/\.md-image\b/g,'img');
 if(!selector)return /^(?:html|body|:root|#write)/i.test(input.trim())?root:'';
 if(!/^(?:\s|>|(?:h[1-6]|p|a|span|strong|b|i|em|u|del|s|mark|sub|sup|hr|br|img|figure|figcaption|ul|ol|li|table|thead|tbody|tr|td|th|blockquote|pre|code|kbd|small|div)\b|:(?:hover|first-child|last-child|first-of-type|last-of-type|nth-child\((?:odd|even|2n|2n\s*\+\s*1|\d+)\)))+$/i.test(selector))return '';
 return root+' '+selector;
}

const formatting=/^(?:color|background|background-(?:color|image|size|position(?:-[xy])?|repeat|attachment)|font(?:-(?:family|size|style|weight|variant|stretch))?|line-height|letter-spacing|word-spacing|text-(?:align|indent|shadow|transform|decoration[\w-]*)|border(?:-[\w-]+)?|padding(?:-[\w-]+)?|margin(?:-[\w-]+)?|list-style-type|box-shadow|vertical-align|tab-size)$/;
const asset=/url\(["']?data:(?:font\/(?:woff2?|otf|ttf)|image\/(?:png|jpeg|webp|gif));base64,[a-z0-9+/=]+["']?\)/gi;
function safeValue(value:string){
 return !/[{};\\@]|(?:url|src|image|image-set|cross-fade|paint|attr|element)\s*\(/i.test(value.replace(asset,''));
}

export function compileTheme(css:string,preview=false){
 if(!css.trim())return '';
 const root=preview?'.tiptap.theme-sample':':is(#rich-editor .tiptap,.search-preview-body.tiptap)';
 const paper='.rich-document-sheet:has(#rich-editor:not([hidden]) .tiptap)';
 const sheet=new CSSStyleSheet();
 sheet.replaceSync(css);
 const rules=Array.from(sheet.cssRules);
 const families=new Map<string,string>();
 const output:string[]=[];
 for(const rule of rules){
  if(!(rule instanceof CSSFontFaceRule))continue;
  const family=rule.style.getPropertyValue('font-family').replace(/["']/g,'');
  const src=rule.style.getPropertyValue('src').match(asset)?.[0];
  if(!src||!/^[\w -]+$/.test(family))continue;
  const id='sag-'+(preview?'sample':'doc')+'-'+family.replace(/ /g,'-');
  families.set(family,id);
  const face=new CSSStyleSheet();
  face.insertRule('@font-face{}');
  const style=(face.cssRules[0] as CSSFontFaceRule).style;
  style.setProperty('font-family',id);
  style.setProperty('src',src);
  for(const prop of ['font-style','font-weight','unicode-range'])style.setProperty(prop,rule.style.getPropertyValue(prop));
  output.push(face.cssRules[0].cssText);
 }
 const base=output.length;
 for(const rule of rules){
  if(!(rule instanceof CSSStyleRule))continue;
  for(const selector of rule.selectorText.split(',')){
   const target=themeSelector(selector,root);
   if(!target)continue;
   const declarations:string[]=[];
   // CSSOM leaves longhands empty when a shorthand depends on a variable.
   const properties=new Set(Array.from(rule.style));
   for(const shorthand of ['background','border','border-left','border-bottom','border-top','border-right','padding','margin']){
    if(rule.style.getPropertyValue(shorthand).includes('var('))properties.add(shorthand);
   }
   for(const prop of properties){
    if(!formatting.test(prop)&&!/^--[\w-]+$/.test(prop))continue;
    if(target===root&&/^(padding|margin|font-size$)/.test(prop))continue;
    let value=rule.style.getPropertyValue(prop);
    if(!value||!safeValue(value))continue;
    if(prop==='font-family'||prop.startsWith('--')){
     for(const [family,id] of families)value=value.replace(new RegExp(`(["']?)\\b${family}\\b\\1`,'g'),id);
    }
    declarations.push(prop+':'+value+(rule.style.getPropertyPriority(prop)?' !important':''));
   }
   if(!declarations.length)continue;
   output.push(target+'{'+declarations.join(';')+'}');
   if(!preview&&target===root){
    const background=declarations.filter(d=>d.startsWith('background')||d.startsWith('--'));
    if(background.length)output.push(paper+'{'+background.join(';')+'}');
   }
  }
 }
 if(output.length===base)return '';
 const surface=preview?root:root+','+paper;
 const defaults=`${surface}{background-color:var(--bg-color,#fff)}
 ${root}{color:var(--text-color,#333);caret-color:currentColor;font-size:var(--editor-font-size,15px)}
 ${root} blockquote{color:inherit}
 ${root} th,${root} pre,${root} code{background-color:color-mix(in srgb,currentColor 6%,transparent);color:inherit}
 ${root} pre code{background-color:transparent}`;
 return defaults+output.join('\n');
}

export function applyDocumentTheme(css:string){
 let node=document.querySelector<HTMLStyleElement>('style[data-document-theme]');
 if(!node){
  node=document.createElement('style');
  node.dataset.documentTheme='';
  document.head.append(node);
 }
 node.textContent=css;
}

export function saveDocumentTheme(draft:ThemeDraft,source:string){
 const css=compileTheme(source+'\n'+draft.custom);
 if(draft.name!=='default'&&!css)throw new Error('没有可用的正文样式');
 localStorage.setItem(themeKey,JSON.stringify(draft));
 applyDocumentTheme(css);
}

export async function restoreDocumentTheme(){
 const draft=currentTheme();
 const file=await loadTheme(draft.name);
 const latest=currentTheme();
 if(latest.name===draft.name&&latest.custom===draft.custom)applyDocumentTheme(compileTheme(file.css+'\n'+draft.custom));
}
