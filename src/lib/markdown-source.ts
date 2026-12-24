import {closesDisplayMath,displayMathCloser} from './markdown-chunks';

export function splitFrontmatter(body:string):{prefix:string;body:string}{const match=body.match(/^(\ufeff?---\r?\n[\s\S]*?\r?\n(?:---|\.\.\.)(?:\r?\n|$))/);return match?{prefix:match[0],body:body.slice(match[0].length)}:{prefix:'',body};}

export function stripDocsScreenshots(body:string):string {
 return body.replace(/^!\[[^\]\r\n]*\]\(\/images\/[^)\r\n]+\)[ \t]*\r?$/gm,'');
}
export function protectHtml(body:string,mode:boolean|'converted-preview'|'converted-source'=false):string{
 const renderContent=mode===true;
 const tableStart=typeof mode==='string'?/^[ \t]*<table(?:\s|>)/i:null;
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
   const close=displayMathCloser(cleanLine);
   if(close){math=close;out.push(line);continue;}
  }
  // A converted table can contain plain text on the next line of a cell.
  // Keep it together in source mode and let the preview parse it as one block.
  if(!fence&&tableStart?.test(cleanLine)){
   let end=i;
   while(end+1<lines.length&&!/<\/table\s*>/i.test(lines[end])){
    if(/^[ \t]*(?:<table(?:\s|>)|`{3,}|~{3,})/i.test(lines[end+1]))break;
    end++;
   }
   if(/<\/table\s*>\s*$/i.test(lines[end])){
    const table=lines.slice(i,end+1);
    // A fully indented block is still a Markdown code example.
    if(table.some(row=>/^ {0,3}\S/.test(row))){
     const html=table.join('\n');
     if(mode==='converted-source')out.push('````sag-raw',html,'````');
     else{
      // Markdown ends HTML at a blank line, even inside a cell.
      out.push(html.trimStart().replace(/\n(?:[ \t]*\r?\n)+/g,'\n'));
      if(lines[end+1]?.trim())out.push('');
     }
     i=end;continue;
    }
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
  if(!fence&&!inlineScript&&/^\s*<[^>]+>/.test(cleanLine)){
   const raw=[line];
   while(i+1<lines.length&&/^\s*</.test(lines[i+1])&&!tableStart?.test(lines[i+1]))raw.push(lines[++i]);
   out.push('````sag-raw',...raw,'````');
  }
  else out.push(line);
 }
 return out.join('\n');
}
export function restoreHtml(body:string):string{return body.replace(/^(`{3,})sag-raw\n([\s\S]*?)\n\1[ \t]*$/gm,'$2');}
