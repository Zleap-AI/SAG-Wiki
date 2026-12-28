// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import {api} from '../src/lib/api';
import {copyText} from '../src/lib/web-connection';
import PublishDialog from '../src/components/PublishDialog.svelte';
import type {PublicationSettings} from '../src/lib/domain';
import type {PublishFeedback} from '../src/lib/channel-client';

vi.mock('../src/lib/api',()=>({api:vi.fn(async()=>[{name:'清晨.md'},{name:'海湾.md'},{name:'封面.png'}])}));
const client=vi.hoisted(()=>({connected:false}));
vi.mock('../src/lib/channel-client',()=>client);
vi.mock('../src/lib/web-connection',()=>({copyText:vi.fn()}));
const button=(label:string)=>[...document.querySelectorAll('button')].find(b=>b.textContent?.trim()===label)!;
let dialog:ReturnType<typeof mount>;
afterEach(async()=>{client.connected=false;vi.unstubAllGlobals();await unmount(dialog);document.body.innerHTML=''});

it('shows upload progress, waits for confirmation and notifies after closing',async()=>{
 client.connected=true;
 const onNotify=vi.fn(),onClose=vi.fn();
 let feedback:PublishFeedback;
 let complete:(code:string)=>void;
 dialog=mount(PublishDialog,{target:document.body,props:{
  path:'/Notes/手记',onNotify,onClose,onUnpublish:vi.fn(),onDone:vi.fn(),
  onPublish:(_path,_settings,_passwords,info)=>new Promise<string>(resolve=>{feedback=info!;complete=resolve})
 }});
 await vi.waitFor(()=>expect(button('确认发布').disabled).toBe(false));
 const help=document.querySelectorAll<HTMLButtonElement>('.setting-help');
 expect(help).toHaveLength(2);
 help[0].click();
 await vi.waitFor(()=>expect(document.querySelector('.setting-tip')).not.toBeNull());
 button('确认发布').focus();
 button('确认发布').click();
 await tick();
 for(const trigger of help) expect(trigger.disabled).toBe(true);
 await vi.waitFor(()=>expect(document.querySelector('.setting-tip')).toBeNull());
 expect(document.querySelector('.transfer')?.textContent).toContain('0 / 2');
 feedback!.report({phase:'uploading',percent:47});
 await tick();
 expect(document.querySelector('.transfer')?.textContent).toContain('47%');
 expect(document.querySelector('progress')?.value).toBe(47);
 feedback!.report({phase:'confirming'});
 await tick();
 expect(document.querySelector('.transfer')?.textContent).toContain('等待服务器确认');
 expect(button('取消')).toBeUndefined();
 button('后台运行').click();
 expect(onClose).toHaveBeenCalledOnce();
 await unmount(dialog);
 complete!('ABCD1234EFGH');
 await vi.waitFor(()=>expect(onNotify).toHaveBeenCalledWith('手记 · 发布完成'));
});

it.each([['简洁列表','list'],['图文博客','blog'],['知识库','docs'],['仅 RSS',null]])('previews and confirms %s',async(label,theme)=>{
 const onPublish=vi.fn(()=>'ABCD1234EFGH');
 dialog=mount(PublishDialog,{target:document.body,props:{onUnpublish:vi.fn(),path:'/Notes/手记',onPublish,onClose:vi.fn(),onDone:vi.fn()}});
 await vi.waitFor(()=>expect(button('确认发布').disabled).toBe(false));
 expect(button('简洁列表').getAttribute('aria-pressed')).toBe('true');
 const changeIcon=document.querySelector<HTMLButtonElement>('[aria-label="更换图标"]')!;
 expect(button('上传图片')).toBeUndefined();
 changeIcon.click();
 await tick();
 expect(button('上传图片')).toBeDefined();
 expect(button('恢复默认')).toBeUndefined();
 button('📚').click();
 await vi.waitFor(()=>expect(button('上传图片')).toBeUndefined());
 changeIcon.click();
 await tick();
 button('恢复默认').click();
 await vi.waitFor(()=>expect(button('上传图片')).toBeUndefined());
 expect(changeIcon.textContent).not.toContain('📚');
 expect(changeIcon.querySelector('svg')).not.toBeNull();
 changeIcon.click();
 await tick();
 button('🌊').click();
 await tick();
 button(label!).click();
 await tick();
 const preview=document.querySelector('[role="img"][aria-label*="手记"]');
 if(theme){
  expect(preview?.textContent).toContain('🌊');
  expect(preview?.textContent).toContain('清晨');
  expect(preview?.textContent).not.toContain('封面');
 }else expect(preview).toBeNull();
 expect(onPublish).not.toHaveBeenCalled();
 button('确认发布').click();
 await vi.waitFor(()=>expect(onPublish).toHaveBeenCalledWith('/Notes/手记',{title:'手记',subtitle:'',theme,protectedSite:false,recommend:false,avatar:'🌊',access:[]}),{timeout:2500});
 const links=[...document.querySelectorAll('code')].map(e=>e.textContent);
 expect(links).toHaveLength(theme?2:1);
 expect(links.includes('https://sag.wiki/ABCD1234EFGH')).toBe(!!theme);
 expect(links).toContain('https://sag.wiki/ABCD1234EFGH.xml');
 const siteUses=document.querySelector<HTMLButtonElement>('button[aria-label="网站链接用途"]');
 const rssUses=document.querySelector<HTMLButtonElement>('button[aria-label="RSS 链接用途"]')!;
 expect(!!siteUses).toBe(!!theme);
 expect(document.querySelector('.publish-uses-detail')).toBeNull();
 if(siteUses){
  expect(siteUses.querySelectorAll('svg,img')).toHaveLength(3);
  siteUses.click();
  await tick();
  const help=document.querySelector('.publish-uses-detail')!.textContent;
  expect(help).toContain('发给朋友');
  expect(help).toContain('浏览器');
  expect(help).toContain('SAG Wiki');
  expect(help).not.toContain('密码');
  siteUses.click();
  await vi.waitFor(()=>expect(document.querySelector('.publish-uses-detail')).toBeNull());
 }
 expect(rssUses.querySelectorAll('svg,img')).toHaveLength(2);
 rssUses.click();
 await tick();
 const help=document.querySelector('.publish-uses-detail')!.textContent;
 expect(help).toContain('RSS 阅读器');
 expect(help).toContain('SAG Wiki');
 expect(help).not.toContain('发给朋友');
 rssUses.click();
 await vi.waitFor(()=>expect(document.querySelector('.publish-uses-detail')).toBeNull());
 const open=document.querySelector<HTMLButtonElement>('.publish-value [aria-label="在默认浏览器中打开"]');
 expect(!!open).toBe(!!theme);
 if(open){
  const url='https://sag.wiki/ABCD1234EFGH';
  document.querySelector<HTMLButtonElement>('[aria-label="复制网站链接"]')!.click();
  await vi.waitFor(()=>expect(document.querySelector('[aria-label="已复制"]')).not.toBeNull());
  expect(copyText).toHaveBeenCalledWith(url);
  expect(open.getAttribute('aria-label')).toBe('在默认浏览器中打开');
  open.click();
  expect(api).toHaveBeenLastCalledWith('open_external_link',{url});
  expect(button('完成')).toBeDefined();
 }

});

it('explains password sharing and private feed access only on click',async()=>{
 dialog=mount(PublishDialog,{target:document.body,props:{onUnpublish:vi.fn(),path:'/Notes/手记',onPublish:()=>'ABCD1234EFGH',onClose:vi.fn(),onDone:vi.fn()}});
 await vi.waitFor(()=>expect(button('确认发布').disabled).toBe(false));
 document.querySelector<HTMLButtonElement>('[aria-label="密码保护"]')!.click();
 await tick();
 const input=document.querySelector<HTMLInputElement>('[aria-label="访问密码 1"]')!;
 input.value='example';
 input.dispatchEvent(new Event('input'));
 await tick();
 button('确认发布').click();
 await vi.waitFor(()=>expect(button('完成')).toBeDefined(),{timeout:2500});
 expect(document.body.textContent).not.toContain('请勿公开转发');
 const site=document.querySelector<HTMLButtonElement>('button[aria-label="网站链接用途"]')!;
 site.click();
 await tick();
 expect(document.querySelector('.publish-uses-detail')?.textContent).toContain('网站链接和密码');
 site.click();
 await vi.waitFor(()=>expect(document.querySelector('.publish-uses-detail')).toBeNull());
 document.querySelector<HTMLButtonElement>('button[aria-label="RSS 链接用途"]')!.click();
 await tick();
 expect(document.querySelector('.publish-uses-detail')?.textContent).toContain('请勿公开转发');
});

it('switches emoji categories and previews a selection beyond the first rows',async()=>{
 dialog=mount(PublishDialog,{target:document.body,props:{onUnpublish:vi.fn(),path:'/Notes/手记',onPublish:vi.fn(),onClose:vi.fn(),onDone:vi.fn()}});
 await vi.waitFor(()=>expect(button('确认发布').disabled).toBe(false));
 document.querySelector<HTMLButtonElement>('[aria-label="更换图标"]')!.click();
 await tick();
 expect(button('🐬')).toBeUndefined();
 document.querySelector<HTMLButtonElement>('button[aria-label="动物与自然"]')!.click();
 await tick();
 button('🐬').click();
 await tick();
 expect(document.querySelector('[role="img"][aria-label*="手记"]')?.textContent).toContain('🐬');
});

it('describes hourly checks without exposing the scheduled minute',async()=>{
 dialog=mount(PublishDialog,{target:document.body,props:{onUnpublish:vi.fn(),path:'/Notes/手记',onPublish:vi.fn(),onClose:vi.fn(),onDone:vi.fn()}});
 await vi.waitFor(()=>expect(document.body.textContent).toContain('发布网站'));
 const note='每小时自动同步 Markdown 文件的新增、修改和删除。';
 expect(document.body.textContent).toContain(note);
 button('仅 RSS').click();
 await tick();
 expect(document.body.textContent).toContain(note);
});

it.each(['网站 + RSS','仅 RSS'])('explains %s without enabling password protection',async mode=>{
 dialog=mount(PublishDialog,{target:document.body,props:{onUnpublish:vi.fn(),path:'/Notes/手记',onPublish:vi.fn(),onClose:vi.fn(),onDone:vi.fn()}});
 await vi.waitFor(()=>expect(button('确认发布').disabled).toBe(false));
 button(mode).click();
 await tick();
 expect(document.body.textContent).not.toContain('专属 RSS 链接');
 document.querySelector<HTMLButtonElement>('[aria-label="如何使用密码保护"]')!.click();
 await vi.waitFor(()=>expect(document.body.textContent).toContain('专属 RSS 链接'));
 expect(document.querySelector('.setting-tip code')?.textContent).toBe('https://sag.wiki/ABCD2345EFGH.xml?token=<随机只读令牌>');
 expect(document.body.textContent?.includes('网站链接和密码')).toBe(mode==='网站 + RSS');
 expect(button('添加密码')).toBeUndefined();
});

const publication={
 id:'channel-id',path:'/Notes/手记',code:'ABCD1234EFGH',title:'向海手记',subtitle:'海湾',avatar:'🌊',
 theme:'blog' as const,protectedSite:true,recommend:false,access:[{note:'读者',token:'original'},{note:'朋友',token:'second'}]
};

it('shows the local folder path and asks before discarding edits on navigation',async()=>{
 const onOpenFolder=vi.fn(),onPublish=vi.fn();
 dialog=mount(PublishDialog,{target:document.body,props:{publication,path:publication.path,onOpenFolder,onPublish,onClose:vi.fn(),onUnpublish:vi.fn(),onDone:vi.fn()}});
 await tick();
 const folder=()=>document.querySelector<HTMLButtonElement>('.source-folder')!;
 folder().dispatchEvent(new PointerEvent('pointerenter',{pointerType:'mouse'}));
 await vi.waitFor(()=>expect(document.querySelector('.folder-tip')?.textContent).toContain(publication.path));
 const title=document.querySelector<HTMLInputElement>('#publish-title')!;
 title.value='新名称';
 title.dispatchEvent(new Event('input',{bubbles:true}));
 folder().click();
 await vi.waitFor(()=>expect(button('返回')).toBeDefined());
 expect(onOpenFolder).not.toHaveBeenCalled();
 button('返回').click();
 await vi.waitFor(()=>expect(document.querySelector<HTMLInputElement>('#publish-title')?.value).toBe('新名称'));
 folder().click();
 await vi.waitFor(()=>expect(button('打开源文件夹')).toBeDefined());
 button('打开源文件夹').click();
 expect(onOpenFolder).toHaveBeenCalledWith(publication.path);
 expect(onPublish).not.toHaveBeenCalled();
});

it('shows the copy action immediately on hover in publish management',async()=>{
 dialog=mount(PublishDialog,{target:document.body,props:{publication:{...publication,protectedSite:false,access:[]},path:publication.path,onPublish:vi.fn(),onClose:vi.fn(),onUnpublish:vi.fn(),onDone:vi.fn()}});
 await tick();
 expect(document.querySelector('[aria-label="复制分享码"]')).toBeNull();
 for(const label of ['复制网站链接','在默认浏览器中打开','复制 RSS 链接']){
  const trigger=document.querySelector<HTMLButtonElement>(`.published-links [aria-label="${label}"]`)!;
  expect(trigger.hasAttribute('title')).toBe(false);
  trigger.dispatchEvent(new PointerEvent('pointerenter',{pointerType:'mouse'}));
  await tick();
  expect(trigger.getAttribute('data-state')).toBe('instant-open');
  await vi.waitFor(()=>expect(document.querySelector('.publish-copy-tip')?.textContent).toBe(label));
  trigger.dispatchEvent(new PointerEvent('pointerleave',{pointerType:'mouse'}));
  await tick();
  expect(trigger.getAttribute('data-state')).toBe('closed');
 }
});

it('edits a publication without storing passwords and only replaces the changed RSS link',async()=>{
 const onPublish=vi.fn<(path:string,settings:PublicationSettings)=>string>(()=>publication.code),onClose=vi.fn();
 dialog=mount(PublishDialog,{target:document.body,props:{publication,path:publication.path,onPublish,onClose,onUnpublish:vi.fn(),onDone:vi.fn()}});
 await vi.waitFor(()=>expect(button('保存修改').disabled).toBe(false));
 expect(button('图文博客').getAttribute('aria-pressed')).toBe('true');
 const title=document.querySelector<HTMLInputElement>('#publish-title')!;
 expect(title.value).toBe(publication.title);
 title.value='新标题';
 title.dispatchEvent(new Event('input'));
 const input=document.querySelector<HTMLInputElement>('[aria-label="访问密码 2"]')!;
 expect(input.value).toBe('');
 input.value='demo-only-secret';
 input.dispatchEvent(new Event('input'));
 await tick();
 button('保存修改').click();
 await tick();
 expect(onClose).toHaveBeenCalledOnce();
 const saved=onPublish.mock.calls[0];
 expect(saved[0]).toBe(publication.path);
 expect(saved[1].title).toBe('新标题');
 expect(saved[1].access[0]).toEqual(publication.access[0]);
 expect(saved[1].access[1].token).not.toBe('second');
 expect(JSON.stringify(saved)).not.toContain('demo-only-secret');
});

it.each(['blog',null] as const)('shows the published links for theme %s despite unsaved changes',async theme=>{
 dialog=mount(PublishDialog,{target:document.body,props:{publication:{...publication,theme},path:publication.path,onPublish:vi.fn(),onClose:vi.fn(),onUnpublish:vi.fn(),onDone:vi.fn()}});
 await vi.waitFor(()=>expect(button('取消发布')).toBeDefined());
 button(theme?'仅 RSS':'网站 + RSS').click();
 await tick();
 const open=document.querySelector<HTMLButtonElement>('.published-links [aria-label="在默认浏览器中打开"]');
 expect(!!open).toBe(!!theme);
 if(open){
  open.click();
  expect(api).toHaveBeenLastCalledWith('open_external_link',{url:'https://sag.wiki/ABCD1234EFGH'});
 }
 button('取消发布').click();
 await vi.waitFor(()=>expect(button('返回')).toBeDefined());
 const links=[...document.querySelectorAll('code')].map(el=>el.textContent);
 expect(links).toHaveLength(theme?2:1);
 expect(links.includes('https://sag.wiki/ABCD1234EFGH')).toBe(theme!==null);
 expect(document.body.textContent?.includes('网站链接')).toBe(theme!==null);
 expect(links).toContain('https://sag.wiki/ABCD1234EFGH.xml');
});

it('keeps the draft on return and unpublishes only on confirmation',async()=>{
 const onUnpublish=vi.fn(),onPublish=vi.fn();
 dialog=mount(PublishDialog,{target:document.body,props:{publication,path:publication.path,onPublish,onClose:vi.fn(),onUnpublish,onDone:vi.fn()}});
 await vi.waitFor(()=>expect(button('取消发布')).toBeDefined());
 const title=document.querySelector<HTMLInputElement>('#publish-title')!;
 title.value='草稿';
 title.dispatchEvent(new Event('input'));
 await tick();
 button('取消发布').click();
 await vi.waitFor(()=>expect(button('返回')).toBeDefined());
 expect(document.body.textContent).not.toContain('分享码');
 expect(document.body.textContent).toContain('所有链接将永久失效');
 expect(document.body.textContent).toContain('重新发布会生成新链接，原链接无法恢复');
 button('返回').click();
 await vi.waitFor(()=>expect(document.querySelector<HTMLInputElement>('#publish-title')?.value).toBe('草稿'));
 expect(onUnpublish).not.toHaveBeenCalled();
 button('取消发布').click();
 await vi.waitFor(()=>expect(button('确认取消')).toBeDefined());
 button('确认取消').click();
 expect(onUnpublish).toHaveBeenCalledWith(publication.id);
 expect(onPublish).not.toHaveBeenCalled();
});


it('shows the review notice only in the recommendation tooltip',async()=>{
 dialog=mount(PublishDialog,{target:document.body,props:{path:publication.path,onPublish:vi.fn(),onClose:vi.fn(),onUnpublish:vi.fn(),onDone:vi.fn()}});
 await vi.waitFor(()=>expect(button('确认发布').disabled).toBe(false));
 const notice='通过 AI 审核后，所有人都能查看和订阅。';
 expect(document.body.textContent).not.toContain(notice);
 document.querySelector<HTMLButtonElement>('[aria-label="推荐到首页说明"]')!.click();
 await vi.waitFor(()=>expect(document.body.textContent).toContain(notice));
 expect(document.querySelector('[aria-label="推荐到首页"]')?.getAttribute('aria-checked')).toBe('false');
});

function mockCategories(){
 const fetch=vi.fn(async()=>Response.json({tech:'科技与编程',life:'生活与旅行'}));
 vi.stubGlobal('fetch',fetch);
 return fetch;
}

it('keeps homepage recommendation opt-in and clears it when protection is enabled',async()=>{
 const onPublish=vi.fn(()=>'ABCD1234EFGH');
 dialog=mount(PublishDialog,{target:document.body,props:{path:publication.path,onPublish,onClose:vi.fn(),onUnpublish:vi.fn(),onDone:vi.fn()}});
 await vi.waitFor(()=>expect(button('确认发布').disabled).toBe(false));
 const fetch=mockCategories();
 expect(document.querySelector('[aria-label="网站分类"]')).toBeNull();
 const recommend=document.querySelector<HTMLButtonElement>('[aria-label="推荐到首页"]')!;
 const protect=document.querySelector<HTMLButtonElement>('[aria-label="密码保护"]')!;
 expect(recommend.getAttribute('aria-checked')).toBe('false');
 recommend.click();
 await tick();
 expect(recommend.getAttribute('aria-checked')).toBe('true');
 protect.click();
 await tick();
 expect(recommend.disabled).toBe(true);
 expect(document.querySelector('[aria-label="网站分类"]')).toBeNull();
 expect(recommend.getAttribute('aria-checked')).toBe('false');
 const help=document.querySelector<HTMLButtonElement>('[aria-label="推荐到首页说明"]')!;
 expect(document.body.textContent).not.toContain('已开启密码保护，无法推荐');
 help.click();
 await vi.waitFor(()=>expect(document.body.textContent).toContain('已开启密码保护，无法推荐'));
 protect.click();
 await tick();
 expect(recommend.disabled).toBe(false);
 expect(recommend.getAttribute('aria-checked')).toBe('false');
 button('仅 RSS').click();
 recommend.click();
 await tick();
 expect(onPublish).not.toHaveBeenCalled();
 expect(button('确认发布').disabled).toBe(true);
 const picker=document.querySelector<HTMLButtonElement>('[aria-label="网站分类"]')!;
 await vi.waitFor(()=>expect(picker.disabled).toBe(false));
 expect(fetch).toHaveBeenCalledTimes(1);
 picker.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowDown',bubbles:true}));
 const option=()=>document.querySelector('[role="option"][data-value="tech"]');
 await vi.waitFor(()=>expect(option()).not.toBeNull());
 option()!.dispatchEvent(new PointerEvent('pointerup',{bubbles:true,pointerType:'mouse'}));
 await tick();
 expect(button('确认发布').disabled).toBe(false);
 button('确认发布').click();
 await vi.waitFor(()=>expect(onPublish).toHaveBeenCalledWith(publication.path,expect.objectContaining({recommend:true,category:'tech',protectedSite:false,theme:null})),{timeout:2500});
});

it('restores the recommendation in management and allows withdrawing without unpublishing',async()=>{
 mockCategories();
 const onPublish=vi.fn(()=>publication.code),onUnpublish=vi.fn();
 dialog=mount(PublishDialog,{target:document.body,props:{path:publication.path,publication:{...publication,protectedSite:false,access:[],recommend:true,category:'life'},onPublish,onClose:vi.fn(),onUnpublish,onDone:vi.fn()}});
 await tick();
 const recommend=document.querySelector<HTMLButtonElement>('[aria-label="推荐到首页"]')!;
 expect(recommend.getAttribute('aria-checked')).toBe('true');
 await vi.waitFor(()=>expect(document.querySelector('[aria-label="网站分类"]')?.textContent).toContain('生活与旅行'));
 recommend.click();
 await tick();
 button('保存修改').click();
 await tick();
 expect(onPublish).toHaveBeenCalledWith(publication.path,expect.objectContaining({recommend:false,category:undefined}));
 expect(onUnpublish).not.toHaveBeenCalled();
});

it('同步目录直接发布需单独确认，范围只存于本地设置',async()=>{
 const {spaces}=await import('../src/lib/folder-sync');
 const space={sid:'only-here',manager:true,name:'日记',path:'/Notes/日记'};
 spaces.set([space as any]);
 client.connected=true;
 const onPublish=vi.fn(async()=>'demo');
 dialog=mount(PublishDialog,{target:document.body,props:{path:space.path,onPublish,onClose:vi.fn(),onDone:vi.fn(),onUnpublish:vi.fn()}});
 try{
  await vi.waitFor(()=>expect(document.querySelector('.publish-count')).not.toBeNull());
  expect(button('确认发布').disabled).toBe(true);
  const allow=document.querySelector<HTMLButtonElement>('button[aria-label="允许发布同步文件夹「日记」"]')!;
  expect(allow.getAttribute('aria-checked')).toBe('false');
  allow.click();await tick();
  expect(button('确认发布').disabled).toBe(false);
  button('确认发布').click();
  await vi.waitFor(()=>expect(onPublish).toHaveBeenCalledWith(space.path,expect.objectContaining({syncFolders:[space.sid]}),expect.any(Array),expect.anything()));
 }finally{spaces.set([])}
});
