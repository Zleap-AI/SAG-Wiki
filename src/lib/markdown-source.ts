import {closesDisplayMath,displayEnvironment} from './markdown-chunks';

export function splitFrontmatter(body:string):{prefix:string;body:string}{const match=body.match(/^(---\r?\n[\s\S]*?\r?\n(?:---|\.\.\.)(?:\r?\n|$))/);return match?{prefix:match[0],body:body.slice(match[0].length)}:{prefix:'',body};}

export function stripDocsScreenshots(body:string):string {
 return body.replace(/^!\[[^\]\r\n]*\]\(\/images\/[^)\r\n]+\)[ \t]*\r?$/gm,'');
}
export function protectHtml(body:string,renderContent=false):string{
 const lines=body.split('\n'),out:string[]=[];let fence='',math='';
 for(let i=0;i<lines.length;i++){
  const line=lines[i],cleanLine=line.endsWith('\r')?line.slice(0,-1):line;
  const match=!math?cleanLine.match(/^\s{0,3}(`{3,}|~{3,})/):null;
  if(match){if(!fence)fence=match[1];else if(match[1][0]===fence[0]&&match[1].length>=fence.length)fence='';out.push(line);continue;}
  if(math){
   if(closesDisplayMath(cleanLine,math))math='';
   out.push(line);continue;
  }
  if(!fence){
   const open=/^ {0,3}(\$\$|\\\[)/.exec(cleanLine)||displayEnvironment.exec(cleanLine);
   if(open){
    const rest=cleanLine.slice(open[0].length);
    const close=open[1]==='$$'?'$$':open[1]==='\\['?'\\]':`\\end{${open[1]}}`;
    if(!rest.includes(close))math=close;
    out.push(line);continue;
   }
  }
  const content=!fence&&renderContent?cleanLine.match(/^ {0,3}<(table|p|h[1-6]|a|img)(?:\s|>)/i):null;
  if(content){
   out.push(line);
   const closing=new RegExp(`</${content[1]}\\s*>`,'i');
   if(content[1].toLowerCase()!=='img')while(!closing.test(lines[i])&&i+1<lines.length)out.push(lines[++i]);
   continue;
  }
  // Reading must not turn an inline script into a raw HTML code block: converted
  // PDFs put `<sup>`/`<sub>` at the start of formula lines. Editing still fences
  // them so saving cannot drop tags the editor schema does not own.
  const inlineScript=renderContent&&/^ {0,3}<\/?(?:sub|sup|u|s|b|i|em|strong)\b/i.test(cleanLine);
  if(!fence&&!inlineScript&&/^\s*<[^>]+>/.test(cleanLine)){const raw=[line];while(i+1<lines.length&&/^\s*</.test(lines[i+1]))raw.push(lines[++i]);out.push('````sag-raw',...raw,'````');}
  else out.push(line);
 }
 return out.join('\n');
}
export function restoreHtml(body:string):string{return body.replace(/^(`{3,})sag-raw\n([\s\S]*?)\n\1[ \t]*$/gm,'$2');}
