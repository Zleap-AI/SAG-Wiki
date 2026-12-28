import {api} from './api';
import {syncRequest,publicationFolders,publicationPath,type SyncRow} from './folder-sync';
import {basename,inside,localPublicationOrigin,publicationOrigin,publicationRssUrl,type Publication} from './domain';
import type {Entry,Document} from './types';

type SavedArticle={name:string;localSha256:string;missingImages:number};
type PreparedImages={body:string;images:Record<string,string>;remote:Record<string,string>};
type Manifest=Record<string,{name:string;sha256:string;remote?:Record<string,string>;localSha256?:string;missingImages?:number}>;
export type Progress={awaitingSync?:boolean;remoteRemoved?:boolean;revision?:number;manifest?:Manifest;checkMinute?:number;checkSecond?:number;checked?:number};
export type Subscription=Progress&{folder?:string;localPath?:string;credential?:string;id:string;code:string;title:string;subtitle:string;avatar?:string;rssUrl?:string;hasSite?:boolean};
export type Lookup=Subscription&{token?:string};
export const connected=import.meta.env.PROD||publicationOrigin===localPublicationOrigin||import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1';
const encode=new TextEncoder();
const hex=(bytes:Uint8Array)=>Array.from(bytes,b=>b.toString(16).padStart(2,'0')).join('');
const digest=async(value:string)=>hex(new Uint8Array(await crypto.subtle.digest('SHA-256',encode.encode(value))));
export const newSecret=()=>hex(crypto.getRandomValues(new Uint8Array(32)));

type Row={id:string;code:string;progress:Progress}&(
 | {kind:'published';path:string;owner:string;settings:Omit<Publication,keyof Progress|'id'|'code'|'path'|'owner'>&{origin?:string}}
 | {kind:'subscribed';localPath:string;rssUrl:string;credential?:string;settings:Omit<Subscription,keyof Progress|'id'|'code'|'localPath'|'rssUrl'|'credential'>}
);

export async function loadSites(){
 const published:Publication[]=[],subscribed:Subscription[]=[];
 for(const row of await api<Row[]>('list_sites')){
  if(row.kind==='published'){
   // An interrupted first upload must not be treated as a live publication.
   if(!row.progress.revision||(row.settings.origin??localPublicationOrigin)!==publicationOrigin)continue;
   published.push({id:row.id,code:row.code,path:row.path,owner:row.owner,...row.settings,...row.progress});
  }else{
   if(new URL(row.rssUrl).origin!==publicationOrigin)continue;
   // Older subscriptions stored the minute and the last successful sync only.
   const checkSecond=row.progress.checkSecond??new Date(row.progress.checked!).getSeconds();
   subscribed.push({id:row.id,code:row.code,localPath:row.localPath,rssUrl:row.rssUrl,credential:row.credential,...row.settings,...row.progress,checkSecond});
  }
 }
 return {published,subscribed};
}

async function storePublication(p:Publication){
 const {id,code,path,owner,revision,manifest,checkMinute,checked,remoteRemoved,awaitingSync,...settings}=p;
 if(!owner)throw new Error('网站管理密钥不可用。');
 const record:Row={kind:'published',id,code,path,owner,settings:{...settings,origin:publicationOrigin},progress:{revision,manifest,checkMinute,checked,remoteRemoved,awaitingSync}};
 await api('save_site',{record});
}

export const deleteRecord=(id:string,published:boolean)=>api('delete_site',{id,published});

export type PublishProgress=
 | {phase:'checking';count:number}
 | {phase:'uploading';percent?:number}
 | {phase:'retrying';attempt:number}
 | {phase:'confirming'|'saving'};
export type PublishFeedback={signal:AbortSignal;report:(progress:PublishProgress)=>void};
const uploadTimeout=5*60_000;
const documentLimitMessage='每个网站最多发布 1,000 篇文档。';

// Fetch has no upload progress events in the desktop webview.
function upload(url:string,headers:Headers,data:FormData,report:PublishFeedback['report']){
 return new Promise<Response>((resolve,reject)=>{
  const xhr=new XMLHttpRequest();
  xhr.upload.onprogress=e=>{
   if(e.lengthComputable&&e.total)report({phase:'uploading',percent:Math.floor(e.loaded*100/e.total)});
  };
  xhr.upload.onload=()=>report({phase:'confirming'});
  xhr.open('POST',url);
  xhr.timeout=uploadTimeout;
  headers.forEach((value,name)=>xhr.setRequestHeader(name,value));
  xhr.onerror=()=>reject(new Error('上传失败，请检查网络后重试'));
  xhr.ontimeout=()=>reject(new Error('上传超时，请检查网络后重试。'));
  xhr.onload=()=>{
   const headers=new Headers();
   if(xhr.status===403||xhr.status===429||xhr.status>=500){
    for(const name of ['Content-Type','Retry-After']){
     const value=xhr.getResponseHeader(name);
     if(value)headers.set(name,value);
    }
   }
   resolve(new Response(xhr.status===204?null:xhr.responseText,{status:xhr.status,headers}));
  };
  report({phase:'uploading',percent:0});
  xhr.send(data);
 });
}

export class SiteNotFound extends Error {}

async function request(path:string,body?:FormData|string,key?:string,nonce?:string,report?:PublishFeedback['report']){
 const headers=new Headers();
 if(key)headers.set('Authorization','Bearer '+key);
 if(nonce)headers.set('Idempotency-Key',nonce);
 if(typeof body==='string')headers.set('Content-Type','application/json');
 for(let attempt=0;;attempt++){
  let response:Response;
  try{
   response=body instanceof FormData&&report
    ?await upload(publicationOrigin+path,headers,body,report)
    :await fetch(publicationOrigin+path,{method:body?'POST':'GET',headers,body,redirect:'error',credentials:'omit',cache:'no-store',signal:AbortSignal.timeout(body instanceof FormData?uploadTimeout:40000)});
  }catch(error){
   if(!nonce||attempt>=2)throw error;
   report?.({phase:'retrying',attempt:attempt+1});
   await new Promise(resolve=>setTimeout(resolve,500*2**attempt));continue;
  }
  if(response.ok)return response;
  if(response.status===429&&attempt<2&&(path==='/api/subscription?inline=1'||path.startsWith('/content/'))){
   const wait=Number(response.headers.get('Retry-After'));
   if(wait>0&&wait<=60){
    await new Promise(resolve=>setTimeout(resolve,wait*1000));continue;
   }
  }
  if(path.startsWith('/api/subscription')&&response.status===404&&response.headers.get('Content-Type')?.includes('application/json')&&(await response.json()).error==='not_found'){
   throw new SiteNotFound('网站不存在或已取消发布。');
  }
  if(response.status===507)throw new Error('服务器空间不足，已暂停上传。');
  if(response.status===423)throw new Error('此网站已暂停访问。');
  if(response.status===403&&nonce&&response.headers.get('Content-Type')?.includes('application/json')&&(await response.json()).error==='publish_blocked')throw new Error('当前 IP 已被禁止发布。');
  if(response.status===429&&response.headers.get('Content-Type')?.includes('application/json')&&(await response.json()).error==='upload_rate_limit'){
   throw new Error('当前 IP 上传过于频繁，请在下一分钟重试。');
  }
  if(nonce&&attempt<2&&(response.status===429||response.status>=500)){
   const retry=Number(response.headers.get('Retry-After'));
   if(retry<=5){
    report?.({phase:'retrying',attempt:attempt+1});
    await new Promise(resolve=>setTimeout(resolve,(retry||2**attempt)*1000));continue;
   }
  }
  const messages:Record<number,string>={401:'访问凭证无效或已撤销。',404:'网站不存在或已取消发布。',409:'网站版本已变化，请重新检查后再试。',413:'文件超出发布大小限制。',422:'请检查文件、标题和访问设置。',429:'请求过于频繁，请稍后重试。'};
  if(response.status===422){
   const reason=(await response.json()).error;
   if(reason==='unsafe_link')throw new Error('检测到危险链接，请检查文档后重试。');
   if(reason==='unsafe_content')throw new Error('内容未通过安全检查，请检查标题和文档。');
   if(reason==='document_limit')throw new Error(documentLimitMessage);
   if(reason==='credential_requires_password')throw new Error('网站中仍有疑似密钥。请先移除密钥并同步，再关闭密码保护。');
   if(reason==='possible_secret')throw new Error('文件可能包含密钥，已停止发布。');
   if(reason==='invalid_category')throw new Error('分类已变更，请重新打开发布窗口选择分类。');
   if(reason==='duplicate_name')throw new Error('存在同名文档，请先重命名。');
  }
  throw new Error(messages[response.status]??'网站服务暂时不可用。');
 }
}

async function push(p:Publication,owner:string,action:string,extra:Record<string,unknown>,data?:FormData,report?:PublishFeedback['report']){
 const meta=JSON.stringify({action,code:p.code,baseRevision:p.revision??0,...extra});
 data?.set('meta',meta);
 const nonce=await digest(owner+meta+p.avatar);
 const response=await request('/api/publish',data??meta,owner,nonce,report);
 const result=await response.json();
 if(result.code!==p.code||result.revision!==(p.revision??0)+1)throw new Error('网站版本不匹配。');
 return result.revision as number;
}

async function collect(p:Publication,feedback?:PublishFeedback){
 const excluded=publicationFolders(p.path,await syncRequest<SyncRow[]>('list'))
  .filter(s=>!p.syncFolders?.includes(s.sid)).map(s=>s.path);
 const privatePaths=excluded.map(publicationPath);
 const isPrivate=(path:string)=>privatePaths.some(parent=>inside(publicationPath(path),parent));
 if(isPrivate(p.path))throw new Error('请先确认是否发布同步文件夹。');
 const dirs=[p.path],missing={...p.manifest},changes=[];
 const names=new Set<string>();
 let imageBytes=0;
 for(const path of dirs){
  feedback?.signal.throwIfAborted();
  for(const entry of await api<Entry[]>('list_entries',{path})){
   feedback?.signal.throwIfAborted();
   if(entry.symlink||entry.name.startsWith('.')||!inside(entry.path,p.path)||isPrivate(entry.path))continue;
   if(entry.directory){dirs.push(entry.path);continue;}
   if(!/\.md$/i.test(entry.name))continue;
   const name=entry.name;
   if(names.has(name.toLowerCase()))throw new Error('存在同名文档，请先重命名。');
   names.add(name.toLowerCase());
   if(names.size>1000)throw new Error(documentLimitMessage);
   const id=await digest(entry.path.slice(p.path.length));
   delete missing[id];
   const doc=await api<Document>('read_document',{path:entry.path});
   if(doc.path!==entry.path||doc.source_path&&doc.source_path!==entry.path)throw new Error('无法确认原始文件。');
   let body=doc.body;
   feedback?.report({phase:'checking',count:names.size});

   if(encode.encode(body).length>5242880)throw new Error(name+' 超过 5 MiB');
   if(/-----BEGIN [A-Z ]*PRIVATE KEY-----/i.test(body)||!p.protectedSite&&/(?:gh[pousr]_|sk-[a-z]*-?)[a-z0-9_-]{24,}|(?:api[_-]?key|access[_-]?token)\s*[:=]\s*\S{12,}/i.test(body))throw new Error(name+' 可能包含密钥，已停止发布。');
   const previous=p.manifest?.[id];
   let prepared:PreparedImages|undefined;
   if(body.includes('![')){
    try{
     prepared=await api<PreparedImages>('prepare_publish_images',{root:p.path,path:entry.path,code:p.code,body,excluded,known:previous?.remote??{}});
    }catch(e){throw new Error(name+' · '+String(e))}
    feedback?.signal.throwIfAborted();
    body=prepared.body;
   }
   const sha256=await digest(body);
   if(previous?.sha256===sha256)continue;
   const article=new Blob([body]);
   if(article.size>5242880)throw new Error(name+' 超过 5 MiB');
   const images=new Map<string,Blob>();
   let bytes=article.size;
   for(const [key,value] of Object.entries(prepared?.images??{})){
    const blob=new Blob([Uint8Array.from(atob(value),c=>c.charCodeAt(0))]);
    bytes+=blob.size;
    imageBytes+=blob.size;
    images.set(key,blob);
   }
   if(bytes>16*1024*1024)throw new Error(name+' · 文档和图片合计超过 16 MiB');
   if(imageBytes>500*1024*1024)throw new Error('图片合计超过 500 MiB');
   changes.push({id,name,sha256,body:article,images,bytes,remote:prepared?.remote});
  }
 }
 return {changes:changes.sort((a,b)=>a.id.localeCompare(b.id)),removed:Object.keys(missing).sort()};
}
export async function publish(p:Publication,old:Publication|undefined,passwords:string[],save:(p:Publication)=>void,automatic=false,feedback?:PublishFeedback){
 const owner=old?old.owner:newSecret();
 p={...p,owner};
 if(!owner)throw new Error('网站管理密钥不可用。');
 const {changes,removed}=automatic||(!old?.checked&&!old?.awaitingSync)?await collect(p,feedback):{changes:[],removed:[]};
 feedback?.signal.throwIfAborted();
 if(!old&&!changes.length)throw new Error('此文件夹没有可发布的 Markdown 文件。');
 let settings:Record<string,unknown>={};
 let data=new FormData();
 if(!automatic){
  const tokens=p.access.map(a=>a.token);
  const accessChanges=[];
  if(p.protectedSite){
   for(const item of old?.access??[])if(!tokens.includes(item.token))accessChanges.push({id:await digest(item.token),delete:true});
   for(const [index,token] of tokens.entries())if(passwords[index])accessChanges.push({id:await digest(token),password:passwords[index],token});
  }
  settings={title:p.title,subtitle:p.subtitle,theme:p.theme==='docs'?'wiki':p.theme??'',mode:p.theme?'site_rss':'rss_only',protected:p.protectedSite,recommend:p.recommend,category:p.recommend?p.category:undefined,accessChanges};
  if(p.avatar.startsWith('data:image/')){
   const raw=atob(p.avatar.split(',')[1]);data.append('icon',new Blob([Uint8Array.from(raw,c=>c.charCodeAt(0))]),'icon.webp');
  }else settings.icon=p.avatar;
  feedback?.signal.throwIfAborted();
  feedback?.report({phase:'saving'});
  if(!old)await storePublication(p);
  if(old){
   p={...p,revision:await push(p,owner,'update',settings,data,feedback?.report)};
   await storePublication(p);
   save(p);
   if(!changes.length&&!removed.length)return;
   settings={};data=new FormData();
  }
 }
 // Only a completed scan can identify deletions. Free names before uploading moved files.
 if(removed.length){
  const revision=await push(p,owner,'delete',{ids:removed});
  const manifest={...p.manifest};
  for(const id of removed)delete manifest[id];
  p={...p,revision,manifest};
  if(changes.length){await storePublication(p);save(p)}
 }
 const total=changes.reduce((sum,file)=>sum+file.bytes,0);
 let sent=0;
 while(changes.length){
  const files=[],attached=new Set<string>();let bytes=0;const manifest={...p.manifest};
  while(changes.length&&files.length<500&&attached.size+changes[0].images.size<=500&&bytes+changes[0].bytes<=16*1024*1024){
   const {body,id,name,sha256,images,bytes:size,remote}=changes.shift()!;
   bytes+=size;files.push({id,name,sha256});data.append(id,body,name);manifest[id]={name,sha256,remote};
   for(const [key,blob] of images)if(!attached.has(key)){
    data.append('img_'+key,blob,key);
    attached.add(key);
   }
  }
  const revision=await push(p,owner,p.revision?'upload':'create',{...settings,files},data,feedback&&((state)=>{
   if(state.phase==='uploading'&&state.percent!==undefined&&total){
    feedback.report({phase:'uploading',percent:Math.floor((sent*100+bytes*state.percent)/total)});
   }else feedback.report(state);
  }));
  sent+=bytes;
  feedback?.report({phase:'saving'});
  p={...p,revision,manifest};
  if(changes.length){
   await storePublication(p);save(p);settings={};data=new FormData();
  }
 }
 if(automatic)delete p.awaitingSync;
 p={...p,checked:Date.now()};
 await storePublication(p);save(p);
}
export async function remove(p:Publication){
 const {owner}=p;
 if(!owner)throw new Error('网站管理密钥不可用。');
 await push(p,owner,'remove',{});
 await deleteRecord(p.id,true);
}

// An article can disappear independently of its site. Only site-level not_found counts.
export async function checkRemoved(site:Publication|Subscription){
 try{
  await lookup(site.code);
  return false;
 }catch(error){
  if(!(error instanceof SiteNotFound))throw error;
  if('path' in site)await storePublication({...site,remoteRemoved:true});
  else await storeSubscription({...site,remoteRemoved:true});
  return true;
 }
}

export async function lookup(code:string,token?:string,password?:string):Promise<Lookup|null>{
 if(!/^[A-Z0-9]{12}$/.test(code))throw new Error('网站链接无效。');
 const response=await request('/api/subscription',JSON.stringify({action:token||password?'access':'info',code,token,password}));
 const {title,subtitle,avatar,mode,credential,rssToken,protected:locked}=await response.json();
 if(locked&&!credential)return null;
 return {id:crypto.randomUUID(),code,title,subtitle,avatar,credential,token:token||rssToken,hasSite:mode==='site_rss'};
}
// Last scheduled check at or before now, even after sleeping through several hours.
export function hourlySlot(site:Progress,now:number){
 const hour=now-now%60000-new Date(now).getMinutes()*60000;
 const slot=hour+site.checkMinute!*60000+(site.checkSecond??0)*1000;
 return slot>now?slot-3600000:slot;
}

export async function sync(s:Subscription,onInterrupted?:(partial:Subscription)=>void){
 const {credential,localPath,rssUrl}=s;
 if(!localPath||!rssUrl)throw new Error('订阅记录缺少本地路径或订阅链接。');
 const manifest={...s.manifest};
 const retry=new Set(Object.keys(manifest).filter(id=>!manifest[id].localSha256||manifest[id].missingImages));
 let changed=false;
 const download=async(id:string,filename:string,sha256:string,revision:number,inline?:string)=>{
  const prev=manifest[id];
  if(!/^[A-Za-z0-9_-]{1,80}$/.test(id)||!/^[^./\\][^/\\]*\.md$/i.test(filename))throw new Error('无效的网站文档。');
  if(prev?.sha256===sha256&&prev.localSha256&&!prev.missingImages)return;
  const body=inline??await (await request('/content/'+s.code+'/'+id+'/'+revision,undefined,credential)).text();
  if(await digest(body)!==sha256)throw new Error('文件校验失败。');
  // Remote hashes verify the download. Only the localized hash identifies untouched copies.
  const saved=await api<SavedArticle>('save_channel_document',{channel:s.code,origin:publicationOrigin,credential,folder:s.folder,localPath,name:prev?.name??filename,body,previous:prev?.localSha256??prev?.sha256});
  manifest[id]={...saved,sha256};
  changed=true;
 };
 let targetRevision:number|undefined,cursor:string|undefined;
 try{
  do{
   const response=await request('/api/subscription?inline=1',JSON.stringify({action:'sync',code:s.code,revision:s.revision??0,targetRevision,cursor}),credential);
   const page=await response.json();
   targetRevision=page.targetRevision;cursor=page.nextCursor;
   s={...s,title:page.title,subtitle:page.subtitle,hasSite:page.mode==='site_rss'};
   for(const id of page.removed){delete manifest[id];retry.delete(id)}
   for(const f of page.files){
    if(f.url!=='/content/'+s.code+'/'+f.id+'/'+targetRevision)throw new Error('无效的网站文档。');
    retry.delete(f.id);
    await download(f.id,f.name,f.sha256,page.targetRevision,f.body);
   }
  }while(cursor);
  for(const id of retry)await download(id,manifest[id].name,manifest[id].sha256,targetRevision!);
 }catch(error){
  // Keep the last complete revision. Replaying the delta skips already saved hashes.
  if(changed){
   const partial={...s,manifest};
   await storeSubscription(partial);
   onInterrupted?.(partial);
  }
  throw error;
 }
 const synced={...s,localPath,manifest,revision:targetRevision,checked:Date.now()};
 await storeSubscription(synced);
 return synced;
}

async function storeSubscription(s:Subscription){
 const {id,code,credential,localPath,rssUrl,title,subtitle,avatar,hasSite,folder,manifest,revision,checked,checkMinute,checkSecond,remoteRemoved}=s;
 if(!localPath||!rssUrl)throw new Error('订阅记录缺少本地路径或订阅链接。');
 const progress={manifest,revision,checked,checkMinute,checkSecond,remoteRemoved};
 const record:Row={kind:'subscribed',id,code,credential,localPath,rssUrl,progress,settings:{title,subtitle,avatar,hasSite,folder}};
 await api('save_site',{record});
}
export async function updateAccess(saved:Subscription,credential:string,token:string){
 const site={...saved,credential,rssUrl:publicationRssUrl(saved.code)+'?token='+encodeURIComponent(token)};
 await storeSubscription(site);
 return site;
}
export async function subscribe(found:Lookup,onInterrupted?:(partial:Subscription)=>void,onFolder?:(path:string)=>Promise<void>){
 const started=new Date();
 const {token,...record}=found;
 const folder=Array.from(record.title.replace(/[\\/:]/g,'-').trim().replace(/^\.+/,'')).slice(0,50).join('')||'文章';
 const localPath=await api<string>('channel_folder',{channel:record.code,folder});
 await onFolder?.(localPath);
 const rssUrl=publicationRssUrl(record.code)+(token?'?token='+encodeURIComponent(token):'');
 return sync({...record,folder:basename(localPath),localPath,rssUrl,checkMinute:started.getMinutes(),checkSecond:started.getSeconds()},onInterrupted);
}
async function publicationReader(site:Publication){
 const reader=await lookup(site.code,site.protectedSite?site.access[0].token:undefined);
 if(!reader)throw new Error('访问凭证无效或已撤销。');
 return reader;
}
export async function downloadArticle(site:Pick<Lookup,'code'|'credential'>|Publication,article:string){
 if('path' in site&&site.protectedSite)site=await publicationReader(site);
 const {code}=site;
 const credential='path' in site?undefined:site.credential;
 const response=await request('/api/subscription',JSON.stringify({action:'article',code,article}),credential);
 const {name,body,sha256}=await response.json();
 if(typeof name!=='string'||!/^[^./\\][^/\\]*\.md$/i.test(name)||typeof body!=='string'||await digest(body)!==sha256)throw new Error('文件校验失败。');
 return api<{path:string;missingImages:number}>('save_discover_article',{channel:code,origin:publicationOrigin,credential,name,body});
}

export async function preview(found:Lookup|Publication){
 if('path' in found&&found.protectedSite)found=await publicationReader(found);
 const response=await request('/api/subscription',JSON.stringify({action:'preview',code:found.code}),'path' in found?undefined:found.credential);
 return (await response.json()).articles;
}
