import {expect,it,vi} from 'vitest';
import * as client from '../src/lib/channel-client';
import {publicationOrigin,localPublicationOrigin,publicationRssUrl,publicationSiteUrl,type Publication} from '../src/lib/domain';

let privateRoots:{sid:string;path:string}[]=[];
const files=new Map([['清晨.md','清晨'],['日落.md','日落'],['湖畔.md','湖畔']]);
const copies=new Map<string,string>();
const rows=new Map<string,string>();
const prepareImages=vi.fn();
const saveDocument=vi.fn((args:any)=>({name:args.name,localSha256:'localized',missingImages:0}));
vi.mock('../src/lib/api',()=>({api:async(command:string,args:any)=>{
 switch(command){
  case 'folder_sync':return privateRoots;
  case 'list_entries':{
   const prefix=args.path.slice(6).replace(/^\//,'');
   const children=Array.from(files.keys()).filter(name=>name.split('/').slice(0,-1).join('/')===prefix).map(name=>({name:name.split('/').at(-1),path:'/demo/'+name,directory:false}));
   if(!prefix&&privateRoots.length)children.push({name:'private',path:'/demo/private',directory:true});
   return children;
  }
  case 'prepare_publish_images':return prepareImages(args);
  case 'read_document':return {path:args.path,body:files.get(args.path.slice(6))};
  case 'list_sites':return [...rows.values()].map(row=>JSON.parse(row));
  case 'save_site':return rows.set(args.record.id,JSON.stringify(args.record));
  case 'delete_site':return rows.delete(args.id);
  case 'channel_folder':return '/Documents/sag-wiki/subscriptions/'+args.folder;
  case 'save_discover_article':return {path:'/Documents/sag-wiki/clippings/'+args.name,missingImages:0};
  case 'save_channel_document':copies.set(args.name,args.body);return saveDocument(args);
  default:throw new Error(command);
 }
}}));

it('only loads records for the selected publishing service',async()=>{
 const other=publicationOrigin===localPublicationOrigin?'https://sag.wiki':localPublicationOrigin;
 for(const origin of [publicationOrigin,other]){
  rows.set(origin,JSON.stringify({kind:'published',id:origin,settings:{origin},progress:{revision:1}}));
  rows.set(origin+'/feed',JSON.stringify({kind:'subscribed',id:origin,rssUrl:origin+'/ABC123ABC123.xml',progress:{checkMinute:23,checked:new Date(2026,9,1,10,23,31).getTime()}}));
 }
 try{
  const records=await client.loadSites();
  expect(records.published.map(p=>p.id)).toEqual([publicationOrigin]);
  expect(records.subscribed.map(s=>s.id)).toEqual([publicationOrigin]);
  expect(records.subscribed[0]).toMatchObject({checkMinute:23,checkSecond:31});
 }finally{rows.clear()}
});

it.runIf(import.meta.env.VITE_SAG_DISCOVER_PREVIEW==='1'&&publicationOrigin!==localPublicationOrigin)('looks up the pasted website on sag.wiki',async()=>{
 const fetch=vi.spyOn(globalThis,'fetch').mockResolvedValue(Response.json({title:'测试网站',mode:'site_rss',protected:false}));
 try{
  expect(client.connected).toBe(true);
  expect(await client.lookup('ABC123ABC123')).toMatchObject({title:'测试网站',hasSite:true});
  expect(fetch).toHaveBeenCalledWith('https://sag.wiki/api/subscription',expect.objectContaining({body:JSON.stringify({action:'info',code:'ABC123ABC123'})}));
 }finally{fetch.mockRestore()}
});

const draft:Publication={id:'upload-test',code:'ABC123ABC123',path:'/demo',title:'海边',theme:'list',subtitle:'',avatar:'',protectedSite:false,access:[],recommend:false};

it('keeps restored publications paused until an explicit sync succeeds',async()=>{
 const restored:Publication={...draft,awaitingSync:true,owner:'test-owner',revision:1};
 const fetch=vi.spyOn(globalThis,'fetch').mockResolvedValueOnce(Response.json({code:draft.code,revision:2}));
 let current=restored;
 const save=(p:Publication)=>{current=p};
 try{
  await client.publish(restored,restored,[],save);
  expect(fetch).toHaveBeenCalledTimes(1);
  expect((await client.loadSites()).published[0].awaitingSync).toBe(true);
  fetch.mockResolvedValueOnce(Response.json({code:draft.code,revision:3}));
  await client.publish(current,current,[],save,true);
  expect(current.awaitingSync).toBeUndefined();
  expect((await client.loadSites()).published[0].awaitingSync).toBeUndefined();
 }finally{fetch.mockRestore();rows.clear()}
});

it('backfills images, deduplicates attachments and syncs an image-only edit',async()=>{
 const fetch=vi.spyOn(globalThis,'fetch').mockImplementation(async(_,options)=>{
  const meta=JSON.parse((options!.body as FormData).get('meta') as string);
  return Response.json({code:draft.code,revision:meta.baseRevision+1});
 });
 let current=draft;
 const save=(v:Publication)=>{current=v};
 const local='![图](assets/one.png)';
 let key='a'.repeat(64);
 try{
  files.set('清晨.md',local);files.set('日落.md',local);
  prepareImages.mockImplementation(()=>({body:local,images:{},remote:{}}));
  await client.publish(current,undefined,[],save);
  prepareImages.mockImplementation(({body})=>({body:body.replace('assets/one.png','https://sag.wiki/'+draft.code+'/media/'+key),images:{[key]:btoa(key)},remote:{}}));
  await client.publish(current,current,[],save,true);
  const batch=fetch.mock.calls[1][1]!.body as FormData;
  const meta=JSON.parse(batch.get('meta') as string);
  expect(meta.files).toHaveLength(2);
  expect(batch.getAll('img_'+key)).toHaveLength(1);
  expect(await (batch.get(meta.files[0].id) as Blob).text()).toContain('/media/'+key);
  await client.publish(current,current,[],save,true);
  expect(fetch).toHaveBeenCalledTimes(2);
  key='b'.repeat(64);
  await client.publish(current,current,[],save,true);
  expect((fetch.mock.calls[2][1]!.body as FormData).has('img_'+key)).toBe(true);
  expect(files.get('清晨.md')).toBe(local);
 }finally{fetch.mockRestore();prepareImages.mockReset();files.set('清晨.md','清晨');files.set('日落.md','日落');rows.clear()}
});

it('saves confirmed removals before uploading other changes and resumes after failure',async()=>{
 const fetch=vi.spyOn(globalThis,'fetch')
  .mockResolvedValueOnce(Response.json({code:draft.code,revision:2}))
  .mockResolvedValueOnce(Response.json({error:'upload_rate_limit'},{status:429}))
  .mockResolvedValueOnce(Response.json({code:draft.code,revision:3}));
 const site={...draft,owner:client.newSecret(),revision:1,checked:1,manifest:{gone:{name:'旧文.md',sha256:'old'}}};
 try{
  await expect(client.publish(site,site,[],vi.fn(),true)).rejects.toThrow('下一分钟重试');
  expect(JSON.parse(fetch.mock.calls[0][1]?.body as string)).toMatchObject({action:'delete',ids:['gone'],baseRevision:1});
  const [saved]=(await client.loadSites()).published;
  expect(saved).toMatchObject({revision:2,manifest:{},checked:1});
  expect(Object.keys(saved.manifest!)).toHaveLength(0);
  await client.publish(saved,saved,[],vi.fn(),true);
  expect(fetch).toHaveBeenCalledTimes(3);
  expect(JSON.parse((fetch.mock.calls[2][1]?.body as FormData).get('meta') as string)).toMatchObject({action:'upload',baseRevision:2});
 }finally{fetch.mockRestore();rows.clear()}
});

it('does not send removals if the folder scan fails',async()=>{
 const fetch=vi.spyOn(globalThis,'fetch').mockRejectedValue(new Error('unexpected request'));
 const site={...draft,owner:client.newSecret(),revision:1,manifest:{gone:{name:'旧文.md',sha256:'old'}}};
 try{
  files.set('清晨.MD','重名');
  await expect(client.publish(site,site,[],vi.fn(),true)).rejects.toThrow('存在同名文档');
  expect(fetch).not.toHaveBeenCalled();
 }finally{fetch.mockRestore();files.delete('清晨.MD')}
});

it('publishes and syncs API keys only for protected sites without a confirmation step',async()=>{
 const fetch=vi.spyOn(globalThis,'fetch')
  .mockResolvedValueOnce(Response.json({code:draft.code,revision:1}))
  .mockResolvedValueOnce(Response.json({code:draft.code,revision:2}))
  .mockResolvedValueOnce(Response.json({error:'credential_requires_password'},{status:422}));
 let site:Publication={...draft,protectedSite:true,access:[{note:'',token:client.newSecret()}]};
 const save=(item:Publication)=>{site=item};
 try{
  files.set('config.md','api_key: example-test-value');
  await expect(client.publish(draft,undefined,[],save)).rejects.toThrow('可能包含密钥');
  expect(fetch).not.toHaveBeenCalled();
  await client.publish(site,undefined,['test-only'],save);
  expect(site.revision).toBe(1);
  files.set('config.md','access_token: example-token-value');
  await client.publish(site,site,[],save,true);
  expect(site.revision).toBe(2);
  await expect(client.publish({...site,protectedSite:false,access:[]},site,[],save)).rejects.toThrow('请先移除密钥并同步');
  expect(site.protectedSite).toBe(true);
  files.set('config.md','-----BEGIN PRIVATE KEY-----');
  await expect(client.publish(site,site,[],save,true)).rejects.toThrow('可能包含密钥');
  expect(fetch).toHaveBeenCalledTimes(3);
 }finally{fetch.mockRestore();files.delete('config.md');rows.clear()}
});

it('rejects more than 1,000 documents before sending the first batch',async()=>{
 const fetch=vi.spyOn(globalThis,'fetch').mockRejectedValue(new Error('unexpected upload'));
 const extras=Array.from({length:1001-files.size},(_,i)=>i+'.md');
 try{
  for(const name of extras)files.set(name,'test');
  await expect(client.publish(draft,undefined,[],vi.fn())).rejects.toThrow('每个网站最多发布 1,000 篇文档。');
  expect(rows.size).toBe(0);
  expect(fetch).not.toHaveBeenCalled();
 }finally{for(const name of extras)files.delete(name);fetch.mockRestore()}
});

it.each([
 [422,'unsafe_link','危险链接'],[422,'unsafe_content','安全检查'],[423,'site_paused','暂停访问'],
 [507,'storage_limit','服务器空间不足'],[403,'publish_blocked','禁止发布']
] as const)('shows %s %s without retrying or advancing the publication',async(status,error,message)=>{
 const fetch=vi.spyOn(globalThis,'fetch').mockResolvedValue(Response.json({error},{status}));
 const save=vi.fn();
 try{
  await expect(client.publish(draft,undefined,[],save)).rejects.toThrow(message);
  expect(fetch).toHaveBeenCalledOnce();
  expect(save).not.toHaveBeenCalled();
 }finally{fetch.mockRestore();rows.clear()}
});

it('shows the per-minute upload limit without retrying or saving a new revision',async()=>{
 const fetch=vi.spyOn(globalThis,'fetch').mockResolvedValue(Response.json({error:'upload_rate_limit'},{status:429}));
 const save=vi.fn();
 try{
  await expect(client.publish(draft,undefined,[],save)).rejects.toThrow('下一分钟重试');
  expect(fetch).toHaveBeenCalledOnce();
  expect(save).not.toHaveBeenCalled();
 }finally{fetch.mockRestore();rows.clear()}
});

it('cancels document checks before storing or sending the publication',async()=>{
 const controller=new AbortController();
 const fetch=vi.spyOn(globalThis,'fetch').mockRejectedValue(new Error('unexpected upload'));
 try{
  await expect(client.publish(draft,undefined,[],vi.fn(),false,{
   signal:controller.signal,report:state=>{if(state.phase==='checking')controller.abort()}
  })).rejects.toMatchObject({name:'AbortError'});
  expect(fetch).not.toHaveBeenCalled();
  expect(rows.size).toBe(0);
 }finally{fetch.mockRestore()}
});

it('gives each upload five minutes and retries the same batch after a timeout',async()=>{
 const states:client.PublishProgress[]=[],requests:Array<{timeout:number;nonce:string}>=[];
 vi.stubGlobal('XMLHttpRequest',class {
  upload:any={};
  status=200;
  timeout=0;
  nonce='';
  responseText=JSON.stringify({code:draft.code,revision:1});
  open(method:string,url:string){expect([method,url]).toEqual(['POST',publicationOrigin+'/api/publish'])}
  setRequestHeader(name:string,value:string){if(name==='idempotency-key')this.nonce=value}
  send(){
   requests.push({timeout:this.timeout,nonce:this.nonce});
   if(requests.length===1)return (this as any).ontimeout();
   this.upload.onprogress({lengthComputable:true,loaded:1,total:2});
   this.upload.onload();
   (this as any).onload();
  }
 });
 const save=vi.fn();
 try{
  await client.publish(draft,undefined,[],save,false,{signal:new AbortController().signal,report:s=>states.push(s)});
  expect(requests).toEqual(Array(2).fill({timeout:300000,nonce:requests[0].nonce}));
  expect(requests[0].nonce).toHaveLength(64);
  expect(states).toContainEqual({phase:'retrying',attempt:1});
  expect(states.slice(-3)).toEqual([{phase:'uploading',percent:50},{phase:'confirming'},{phase:'saving'}]);
  expect(save).toHaveBeenCalledOnce();
 }finally{vi.unstubAllGlobals();rows.clear()}
});

it.runIf(publicationOrigin===localPublicationOrigin)('publishes, previews, updates, syncs and revokes an isolated local site',async()=>{
 const code=client.newSecret().slice(0,12).toUpperCase();
 let item:Publication={code,id:crypto.randomUUID(),path:'/demo',title:'海边',theme:'list',subtitle:'海边手记',avatar:'🌊',protectedSite:false,access:[],recommend:true,category:'culture'};
 const save=(p:Publication)=>{item=p};
 await client.publish(item,undefined,[],save);
 try{
  const restored=await client.loadSites();
  expect(restored.published[0]).toMatchObject({code,path:'/demo',revision:1,category:'culture',owner:expect.any(String)});
  item=restored.published[0];
  const found=await client.lookup(code);
  expect(found?.title).toBe('海边');
  const articles=await client.preview(found!);
  expect(articles).toHaveLength(3);
  const article=articles.find((a:{title:string})=>a.title==='清晨');
  expect(await client.downloadArticle(found!,article.id)).toEqual({path:'/Documents/sag-wiki/clippings/清晨.md',missingImages:0});
  expect((await client.loadSites()).subscribed).toHaveLength(0);
  expect(copies.size).toBe(0);
  expect(await (await fetch(publicationSiteUrl(code))).text()).toContain('清晨');
  const subscription=await client.subscribe(found!);
  expect(copies.size).toEqual(3);
  files.set('清晨.md','新的清晨');files.set('日记.md','日记');
  await client.publish(item,item,[],save,true);
  const loaded=(await client.loadSites()).subscribed[0];
  expect(loaded).toMatchObject({rssUrl:publicationRssUrl(code),localPath:'/Documents/sag-wiki/subscriptions/海边',revision:1});
  await client.sync(loaded);
  expect((await client.loadSites()).subscribed[0].revision).toBe(2);
  files.delete('日记.md');
  files.set('湖畔.md','湖畔修订版');
  await client.publish(item,item,[],save,true);
  const updated=await client.sync((await client.loadSites()).subscribed[0]);
  expect(Object.keys(updated.manifest)).toHaveLength(3);
  expect(copies.get('日记.md')).toBe('日记');
  expect(copies.get('湖畔.md')).toBe('湖畔修订版');
  for(const url of [publicationSiteUrl(code),publicationRssUrl(code)]){
   const result=await fetch(url);
   expect(result.status).toBe(200);
   const text=await result.text();
   expect(text).not.toContain('日记');
   expect(text).toContain('湖畔修订版');
  }
  await client.deleteRecord(subscription.id,false);
  expect((await client.loadSites()).subscribed).toHaveLength(0);
  expect(copies).toEqual(new Map([...files,['日记.md','日记']]));
  const token=client.newSecret();
  await client.publish({...item,recommend:false,category:undefined,protectedSite:true,access:[{note:'测试',token}]},item,['test-only'],save);
  expect(await client.lookup(code)).toBeNull();
  await client.subscribe((await client.lookup(code,token))!);
  const reloaded=await client.loadSites();
  item=reloaded.published[0];
  expect(item.category).toBeUndefined();
  expect(item.access[0].token).toBe(token);
  const reader=reloaded.subscribed[0];
  expect(reader).toMatchObject({rssUrl:publicationRssUrl(code)+'?token='+token,credential:expect.any(String)});
  expect(reader).not.toHaveProperty('owner');
  expect([...rows.values()].join('')).not.toContain('test-only');
  const restricted=await client.preview(reader);
  expect(restricted).toHaveLength(3);
  await expect(client.downloadArticle({code},restricted[0].id)).rejects.toThrow();
  expect((await client.downloadArticle(reader,restricted[0].id)).path).toContain('/clippings/');
  await client.sync(reader);
  expect(await client.lookup(code,token)).toMatchObject({title:'海边'});
  expect(await client.lookup(code,undefined,'test-only')).toMatchObject({title:'海边'});
  expect((await fetch(publicationRssUrl(code))).status).toBe(401);
  expect((await fetch(publicationRssUrl(code)+'?token='+token)).status).toBe(200);
  files.clear();
  await client.publish(item,item,[],save,true);
  expect(item.manifest).toEqual({});
  const emptyFeed=await fetch(publicationRssUrl(code)+'?token='+token);
  expect(emptyFeed.status).toBe(200);
  expect(await emptyFeed.text()).not.toContain('<item>');
  const empty=await client.sync(reader);
  expect(empty.manifest).toEqual({});
  expect(copies.size).toBe(4);
  await client.deleteRecord(reader.id,false);
 }finally{
  files.clear();
  for(const name of ['清晨','日落','湖畔'])files.set(name+'.md',name);
  copies.clear();
  await client.remove(item);
 }
 expect((await fetch(publicationRssUrl(code))).status).toBe(404);
 expect(await client.loadSites()).toEqual({published:[],subscribed:[]});
});

it('stores website subscriptions locally and downloads only changed Markdown',async()=>{
 const code='0A1B2C3D4E5F';
 const meta={title:'文章示例',mode:'site_rss',subtitle:''};
 const text='# 示例\n\n内容';
 const sha256=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(text))),b=>b.toString(16).padStart(2,'0')).join('');
 const url='/content/'+code+'/article/1';
 const fetch=vi.spyOn(globalThis,'fetch').mockImplementation(async(input,init)=>{
  if(input===publicationOrigin+url)return new Response(text);
  const query=JSON.parse(String(init?.body));
  expect(input).toBe(publicationOrigin+'/api/subscription'+(query.action==='sync'?'?inline=1':''));
  expect(query.code).toBe(code);
  if(query.action==='info')return Response.json({...meta,protected:false});
  expect(query.action).toBe('sync');
  return Response.json({...meta,targetRevision:1,removed:[],files:query.revision?[]:[{id:'article',name:'文章.md',url,sha256}]});
 });
 try{
  const site=await client.lookup(code);
  vi.useFakeTimers({toFake:['Date']});
  vi.setSystemTime(new Date(2026,9,1,10,23,37,928));
  const subscribed=await client.subscribe(site!);
  expect(subscribed.localPath).toBe('/Documents/sag-wiki/subscriptions/'+meta.title);
  expect(copies.get('文章.md')).toBe(text);
  const saved=(await client.loadSites()).subscribed[0];
  expect(saved).toMatchObject({code,revision:1,rssUrl:publicationRssUrl(code),checkMinute:23,checkSecond:37});
  vi.setSystemTime(new Date(2026,9,1,10,46,11));
  await client.sync(saved);
  expect((await client.loadSites()).subscribed[0]).toMatchObject({checkMinute:23,checkSecond:37,checked:Date.now()});
  expect(fetch).toHaveBeenCalledTimes(4);
  await client.deleteRecord(saved.id,false);
  expect((await client.loadSites()).subscribed).toEqual([]);
  expect(copies.get('文章.md')).toBe(text);
 }finally{vi.useRealTimers();fetch.mockRestore();copies.clear();rows.clear()}
});

it('uses the subscription second across hourly boundaries and missed checks',()=>{
 const at=(hour:number,minute:number,second:number,ms=0)=>new Date(2026,9,1,hour,minute,second,ms).getTime();
 const site={checkMinute:23,checkSecond:37};
 expect(client.hourlySlot(site,at(11,23,36,999))).toBe(at(10,23,37));
 expect(client.hourlySlot(site,at(11,23,37))).toBe(at(11,23,37));
 expect(client.hourlySlot(site,at(18,25,1))).toBe(at(18,23,37));
 expect(client.hourlySlot(site,at(24,0,0))).toBe(at(23,23,37));
 expect(client.hourlySlot({checkMinute:0,checkSecond:0},at(24,0,0))).toBe(at(24,0,0));
});

it('retries missing images even with no remote changes and compares against the localized copy',async()=>{
 const code='0123456789AB';
 const original='![封面](https://example.org/cover.png)';
 const sha256=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(original))),b=>b.toString(16).padStart(2,'0')).join('');
 const fetch=vi.spyOn(globalThis,'fetch').mockImplementation(async input=>{
  if(input===publicationOrigin+'/api/subscription?inline=1')return Response.json({title:'图文',targetRevision:2,removed:[],files:[]});
  expect(input).toBe(publicationOrigin+'/content/'+code+'/article/2');
  return new Response(original);
 });
 try{
  saveDocument.mockClear();
  const manifest={article:{name:'图文.md',sha256,localSha256:'partial',missingImages:1}};
  const updated=await client.sync({id:code,code,title:'图文',subtitle:'',localPath:'/demo',rssUrl:publicationRssUrl(code),revision:1,manifest});
  expect(saveDocument).toHaveBeenCalledWith(expect.objectContaining({previous:'partial',body:original}));
  expect(updated.manifest.article).toMatchObject({sha256,localSha256:'localized',missingImages:0});
  await client.sync(updated);
  expect(saveDocument).toHaveBeenCalledTimes(1);
  expect(fetch).toHaveBeenCalledTimes(3);
 }finally{fetch.mockRestore();copies.clear();rows.clear()}
});

it('仅标记发布服务明确确认不存在的网站，保留本地密钥、文件夹和同站订阅',async()=>{
 const site={...draft,owner:'local-key',revision:3,checkMinute:20,manifest:{}};
 const fetch=vi.spyOn(globalThis,'fetch').mockResolvedValue(Response.json({error:'not_found'},{status:404}));
 rows.set('reader',JSON.stringify({kind:'subscribed',id:'reader',code:site.code,rssUrl:publicationRssUrl(site.code),settings:{},progress:{checkSecond:1}}));
 try{
  expect(await client.checkRemoved(site)).toBe(true);
  expect(fetch).toHaveBeenCalledOnce();
  const [url,init]=fetch.mock.calls[0];
  expect(url).toBe(publicationOrigin+'/api/subscription');
  expect(JSON.parse(String(init?.body))).toEqual({action:'info',code:site.code});
  expect(new Headers(init?.headers).has('Authorization')).toBe(false);
  expect(JSON.parse(rows.get(site.id)!)).toMatchObject({path:site.path,owner:site.owner,progress:{remoteRemoved:true}});
  const records=await client.loadSites();
  expect(records.published[0]).toMatchObject({id:site.id,remoteRemoved:true});
  await client.deleteRecord(site.id,true);
  expect((await client.loadSites()).published).toHaveLength(0);
  expect(records.subscribed.map(x=>x.id)).toEqual(['reader']);
 }finally{fetch.mockRestore();rows.clear()}
});

it('未加密、密码保护、暂停访问、代理错误和断网都不标记失效',async()=>{
 const site={...draft,owner:'local-key',revision:3};
 const fetch=vi.spyOn(globalThis,'fetch')
  .mockResolvedValueOnce(Response.json({protected:false,title:'活动网站',mode:'site_rss'}))
  .mockResolvedValueOnce(Response.json({protected:true}))
  .mockResolvedValueOnce(Response.json({error:'paused'},{status:423}))
  .mockResolvedValueOnce(new Response('Not found',{status:404}))
  .mockResolvedValueOnce(Response.json({error:'not_found'},{status:502}))
  .mockResolvedValueOnce(Response.json({error:'missing_route'},{status:404}))
  .mockRejectedValueOnce(new TypeError('offline'))
  .mockRejectedValueOnce(new DOMException('timeout','TimeoutError'));
 try{
  expect(await client.checkRemoved(site)).toBe(false);
  expect(await client.checkRemoved(site)).toBe(false);
  for(let i=0;i<6;i++)await expect(client.checkRemoved(site)).rejects.toThrow();
  expect(rows.size).toBe(0);
 }finally{fetch.mockRestore();rows.clear()}
});

it('订阅失效后重启仍能看到记录，手动删除时保留文章',async()=>{
 const code='ZYX765ZYX765',id='expired-reader';
 const site={code,id,title:'图文博客',localPath:'/demo',folder:'demo',subtitle:'',credential:'reader-key',revision:2,rssUrl:publicationRssUrl(code),manifest:{abc:{name:'清晨.md',sha256:'old',localSha256:'my-local-edit'}}};
 copies.set('清晨.md','本地修改');
 const fetch=vi.spyOn(globalThis,'fetch').mockResolvedValue(Response.json({error:'not_found'},{status:404}));
 try{
  expect(await client.checkRemoved(site)).toBe(true);
  const saved=(await client.loadSites()).subscribed[0];
  expect(saved).toMatchObject({...site,remoteRemoved:true});
  await client.deleteRecord(id,false);
  expect((await client.loadSites()).subscribed).toEqual([]);
  expect(copies.get('清晨.md')).toBe('本地修改');
 }finally{fetch.mockRestore();rows.clear();copies.clear()}
});

it('keeps the completed files when inline sync is interrupted and resumes without overwriting them',async()=>{
 const code='ABCDE1234567';
 const sha256='ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad';
 const file=(id:string)=>({id,sha256,name:id+'.md',body:'abc',url:'/content/'+code+'/'+id+'/3'});
 const page={title:'Example',mode:'site_rss',files:[file('a'),file('b')],removed:[],targetRevision:3};
 const fetch=vi.spyOn(globalThis,'fetch')
  .mockResolvedValueOnce(Response.json({...page,nextCursor:'b'}))
  .mockRejectedValueOnce(new TypeError('offline'))
  .mockResolvedValueOnce(Response.json({...page,files:[...page.files,file('c')]}));
 rows.clear();copies.clear();saveDocument.mockClear();
 try{
  await expect(client.subscribe({code,id:'local',title:'Example',subtitle:''})).rejects.toThrow('offline');
  const [partial]=(await client.loadSites()).subscribed;
  expect(partial.revision).toBeUndefined();
  expect(Object.keys(partial.manifest!)).toEqual(['a','b']);
  copies.set('a.md','edited');
  const completed=await client.sync(partial);
  expect(completed.revision).toBe(3);
  expect(copies.get('a.md')).toBe('edited');
  expect(saveDocument).toHaveBeenCalledTimes(3);
  expect(fetch).toHaveBeenCalledTimes(3);
  expect(fetch.mock.calls.every(([url])=>url===publicationOrigin+'/api/subscription?inline=1')).toBe(true);
 }finally{fetch.mockRestore();rows.clear();copies.clear()}
});

it('uses the RSS token for the entered password without keeping the password',async()=>{
 const code='ABCDE1234567';
 const fetch=vi.spyOn(globalThis,'fetch')
  .mockResolvedValueOnce(Response.json({protected:true,credential:'reader',rssToken:'dedicated',title:'Private',mode:'rss_only'}))
  .mockResolvedValueOnce(Response.json({files:[],removed:[],targetRevision:1,title:'Private',mode:'rss_only'}));
 rows.clear();
 try{
  const reader=await client.lookup(code,undefined,'test-password');
  await client.subscribe(reader!);
  const [saved]=(await client.loadSites()).subscribed;
  expect(saved.rssUrl).toBe(publicationRssUrl(code)+'?token=dedicated');
  expect(saved.credential).toBe('reader');
  expect(rows.get(saved.id)).not.toContain('test-password');
 }finally{fetch.mockRestore();rows.clear()}
});

it('发布目录默认排除私密同步子目录及配图，仅接受明确选中的空间',async()=>{
 const server=vi.spyOn(globalThis,'fetch').mockImplementation(async(_,options)=>{
  const meta=JSON.parse((options!.body as FormData).get('meta') as string);
  return Response.json({code:draft.code,revision:meta.baseRevision+1});
 });
 try{
  privateRoots=[{sid:'private-space',path:'/demo/private'}];
  files.set('private/内部.md','仅限成员');
  files.set('清晨.md','![样图](private/照片.png)');
  prepareImages.mockImplementation(({body})=>({body,images:{},remote:{}}));
  await client.publish(draft,undefined,[],vi.fn());
  const meta=(i:number)=>(server.mock.calls[i][1]!.body as FormData).get('meta') as string;
  expect(meta(0)).not.toContain('内部.md');
  expect(prepareImages).toHaveBeenLastCalledWith(expect.objectContaining({excluded:['/demo/private']}));
  await client.publish({...draft,syncFolders:['private-space']},undefined,[],vi.fn());
  expect(meta(1)).toContain('内部.md');
  expect(meta(1)).not.toContain('private-space');
  expect(prepareImages.mock.lastCall![0].excluded).toEqual([]);
 }finally{server.mockRestore();privateRoots=[];files.delete('private/内部.md');files.set('清晨.md','清晨');rows.clear()}
});
