import {api} from './api';

export async function importLink(folder:string,url:string){
 const page=await api<{url:string;html:string}>('fetch_link_page',{url});
 const {extract}=await import('webxtract');
 const article=await extract(page.html,{url:page.url,formats:['markdown']});
 const markdown=article.markdown.trim();
 if(!markdown)throw new Error('未提取到正文，请使用浏览器剪藏');
 const title=article.title?.trim()||new URL(page.url).hostname;
 // Dates in article text (for example code samples) can be mistaken for publication dates.
 const published=article.publishedAt;
 const hasDate=published&&(
  article.metaTags.some(tag=>/published|^date$|^pubdate$/i.test(tag.name||tag.property||'')&&tag.content.includes(published))||
  article.schemaOrgData.some(item=>JSON.stringify(item).includes('"datePublished":"'+published))||
  Array.from(page.html.matchAll(/<time\b[^>]*\bdatetime=["']([^"']+)/gi)).some(match=>match[1].startsWith(published))
 );
 const header=[
  '---',
  'title: '+JSON.stringify(title),
  'source: '+JSON.stringify(url),
  ...(article.authors.length?['author: '+JSON.stringify(article.authors.join(', '))]:[]),
  ...(hasDate?['published: '+JSON.stringify(published)]:[]),
  'created: '+new Date().toISOString(),
  '---',
 ];
 const [content,missingImages]=markdown.includes('![')
  ?await api<[string,number]>('localize_link_images',{folder,markdown})
  :[markdown,0] as const;
 const body=header.join('\n')+'\n\n'+content+'\n';
 const clean=title.replace(/[<>:"/\\|?*\u0000-\u001f]/g,'_').replace(/^[. ]+|[. ]+$/g,'').replace(/\.md$/i,'');
 // Leave room for a numeric suffix on filesystems with a 255-byte name limit.
 const encoder=new TextEncoder();
 let stem='',bytes=0;
 for(const char of clean||new URL(page.url).hostname){
  bytes+=encoder.encode(char).length;
  if(bytes>220)break;
  stem+=char;
 }
 if(/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(stem))stem='_'+stem;
 for(let n=1;;n++){
  const name=stem+(n===1?'':' ('+n+')')+'.md';
  try{
   await api('save_document',{path:folder+'/'+name,body,expectedHash:null});
   return {name,missingImages};
  }catch(error){
   if(String(error)!=='同名文件已存在，请修改文件名')throw error;
  }
 }
}
