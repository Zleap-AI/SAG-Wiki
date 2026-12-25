// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import OtherFormats from './helpers/OtherFormatsHarness.svelte';
import {doclingStatus,doclingDownloadOpen} from '../src/lib/docling';
import {setLanguage} from '../src/lib/i18n';
import type {DoclingStatus} from '../src/lib/types';
const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
let app:ReturnType<typeof mount>;
const initial:DoclingStatus={installed:false,running:false,stage:'',message:'',downloaded:0,total:null,error:null,formats:[['电子书与邮件',['eml']],['Word',['dotx','dot']],['音频',['mp3','wav']]]};
const find=(label:string)=>document.querySelector<HTMLButtonElement>(`[aria-label="${label}"]`)!;
afterEach(async()=>{await unmount(app);document.body.innerHTML='';vi.clearAllMocks();vi.useRealTimers();setLanguage('zh-CN');doclingStatus.set(null);doclingDownloadOpen.set(false)});

it.each([
 {document_parser:'docling',photo_vision:true},
 {document_parser:'vision',photo_vision:false},
])('saves HEIC and HEIF without installing Docling for $document_parser with photo_vision=$photo_vision',async settings=>{
 const status:DoclingStatus={...initial,formats:[['图片',['png']]],profiles:[{id:'documents',installed:false,extensions:['png']}]};
 invoke.mockImplementation(async command=>command==='get_settings'?settings:status);
 app=mount(OtherFormats,{target:document.body,props:{folderContext:true}});
 await vi.waitFor(()=>expect(find('选择更多文件格式')?.disabled).toBe(false));
 find('选择更多文件格式').click();
 await vi.waitFor(()=>expect(find('转换 .heif')).not.toBeNull());
 document.querySelector<HTMLButtonElement>('.format-selection-actions button')!.click();
 await tick();
 for(const extension of ['heic','heif','png'])expect(find('转换 .'+extension).getAttribute('aria-checked')).toBe('true');
 const apply=document.querySelector<HTMLButtonElement>('.formats-footer-actions .primary')!;
 expect(apply.textContent).toBe('应用');apply.click();
 await vi.waitFor(()=>expect(JSON.parse(document.querySelector('output')!.textContent!)).toEqual({enabled:true,formats:['png','heic','heif']}));
 expect(invoke.mock.calls.some(([command])=>String(command).startsWith('install_docling'))).toBe(false);
});

it('选择额外格式后确认安装',async()=>{
 invoke.mockResolvedValue(initial);
 app=mount(OtherFormats,{target:document.body});
 await vi.waitFor(()=>expect(find('选择更多文件格式').disabled).toBe(false));
 expect(find('选择更多文件格式').textContent).toBe('选择');
 expect(document.querySelector('.other-formats [role="checkbox"]')).toBeNull();
 expect(document.querySelector('.format-select')).toBeNull();
 expect(document.querySelector('.other-formats p')?.textContent).toBe('扫描 PDF、图片、音视频等可按需安装 Docling，普通文档无需下载。');
 find('选择更多文件格式').click();await tick();find('转换 .eml').click();await tick();
 await vi.waitFor(()=>expect(Array.from(document.querySelectorAll('button')).find(button=>button.textContent==='安装并应用')?.disabled).toBe(false));
 (Array.from(document.querySelectorAll('button')).find(button=>button.textContent==='安装并应用')!).click();await tick();
 expect(document.body.textContent).toContain('安装文件解析支持');
 expect(invoke.mock.calls.some(([command])=>command==='install_docling')).toBe(false);
 (Array.from(document.querySelectorAll<HTMLButtonElement>('.docling-dialog:not(.docling-formats-dialog) button')).find(button=>button.textContent==='取消')!).click();await tick();
 expect(find('选择更多文件格式').textContent).toBe('选择');
});

it('下载展示实际字节与阶段，成功后显示选择，失败可重试',async()=>{
 let current={...initial};
 invoke.mockImplementation(async command=>{
  if(command==='get_docling_status')return current;
  if(command==='install_docling_from_resource'){current={...initial,running:true,stage:'runtime',downloaded:1048576,total:2097152,message:'download'};return current;}
 });
 app=mount(OtherFormats,{target:document.body});
 await vi.waitFor(()=>expect(find('选择更多文件格式').disabled).toBe(false));
 find('选择更多文件格式').click();await tick();find('转换 .eml').click();await tick();
 await vi.waitFor(()=>expect(Array.from(document.querySelectorAll('button')).find(button=>button.textContent==='安装并应用')?.disabled).toBe(false));
 (Array.from(document.querySelectorAll('button')).find(button=>button.textContent==='安装并应用')!).click();await tick();
 (Array.from(document.querySelectorAll<HTMLButtonElement>('.docling-dialog:not(.docling-formats-dialog) button')).find(button=>button.textContent==='安装')!).click();
 await vi.waitFor(()=>expect(document.querySelector('progress')?.value).toBe(1048576));
 expect(document.body.textContent).toContain('1.0 / 2.0 MB');
 expect(document.querySelector('.download-activity')?.textContent).toBe('download');
 expect([...document.querySelectorAll('button')].some(node=>node.textContent==='打开安装日志')).toBe(true);
 current={...initial,stage:'error',error:'network unavailable'};
 await vi.waitFor(()=>expect(document.body.textContent).toContain('network unavailable'),{timeout:1800});
 expect(find('选择更多文件格式').textContent).toBe('选择');
 (Array.from(document.querySelectorAll('button')).find(button=>button.textContent==='重试安装')!).click();
 await vi.waitFor(()=>expect(document.querySelector('progress')).not.toBeNull());
 current={...initial,stage:'done',installed:true,message:'Docling 已准备就绪'};
 await vi.waitFor(()=>expect(document.body.textContent).toContain('文件解析支持已就绪'),{timeout:1800});
 expect(find('选择更多文件格式')).not.toBeNull();
});

it('英文显示完整，已安装时无需重复下载',async()=>{
 setLanguage('en');invoke.mockResolvedValue({...initial,installed:true});
 app=mount(OtherFormats,{target:document.body});
 await vi.waitFor(()=>expect(find('Select more file formats').disabled).toBe(false));
 find('Select more file formats').click();await tick();
 expect(find('Select more file formats').textContent).toBe('Select');
 expect(document.querySelector('.other-formats [role="checkbox"]')).toBeNull();
 expect(document.body.textContent).not.toMatch(/[\u3400-\u9fff]/);
 expect(invoke.mock.calls.some(([command])=>command==='install_docling')).toBe(false);
});

it('状态连接中断一次后继续刷新，取消下载后退出运行状态',async()=>{
 let current={...initial,running:true,stage:'dependencies',message:'Downloading torch'};
 let reads=0;
 invoke.mockImplementation(async command=>{
  if(command==='get_docling_status'){
   if(++reads===2)throw new Error('Connection reset by peer (os error 54)');
   return current;
  }
  if(command==='cancel_docling_install'){current={...initial,stage:'cancelled'};return;}
 });
 app=mount(OtherFormats,{target:document.body});
 await vi.waitFor(()=>expect(find('查看 Docling 安装进度')).not.toBeNull());
 find('查看 Docling 安装进度').click();await tick();
 await vi.waitFor(()=>expect(document.body.textContent).toContain('取消下载'));
 await vi.waitFor(()=>expect(reads).toBeGreaterThan(2),{timeout:2500});
 (Array.from(document.querySelectorAll('button')).find(button=>button.textContent==='取消下载')!).click();
 await vi.waitFor(()=>expect(document.body.textContent).not.toContain('取消下载'),{timeout:1800});
 expect(find('选择更多文件格式').textContent).toBe('选择');
});

it('卸载失败保留格式选择，成功后直接提供安装和原在线入口',async()=>{
 let current={...initial,installed:true},fail=true;
 invoke.mockImplementation(async(command)=>{
  if(command==='get_docling_status')return current;
  if(command==='uninstall_docling'){
   if(fail)throw Error('Docling 正在使用');
   current={...initial,stage:'uninstalled'};return current;
  }
 });
 app=mount(OtherFormats,{target:document.body});
 await vi.waitFor(()=>expect(find('选择更多文件格式')?.disabled).toBe(false));
 find('选择更多文件格式').click();await tick();
 document.querySelector<HTMLAnchorElement>('.docling-component a')!.click();await tick();
 expect(invoke).toHaveBeenCalledWith('open_about_link',{target:'docling'});
 expect(find('转换 .dotx').getAttribute('aria-checked')).toBe('false');
 find('转换 .dotx').click();await tick();
 document.querySelector<HTMLButtonElement>('.uninstall-docling')!.click();await tick();
 expect(invoke.mock.calls.some(([command])=>command==='uninstall_docling')).toBe(false);
 expect(document.querySelector('.docling-uninstall-dialog')?.textContent).toContain('原文件、转换文件及已有索引都会保留');
 find('确认卸载 Docling').click();
 await vi.waitFor(()=>expect(document.querySelector('.docling-uninstall-dialog [role="alert"]')?.textContent).toContain('Docling 正在使用'));
 expect(find('转换 .dotx').getAttribute('aria-checked')).toBe('true');
 fail=false;find('确认卸载 Docling').click();
 await vi.waitFor(()=>expect(find('选择更多文件格式')?.textContent).toBe('选择'));
 await vi.waitFor(()=>expect(find('安装 Docling')?.disabled).toBe(false));
 expect(document.querySelector('.uninstall-docling')).toBeNull();
 const original=[...document.querySelectorAll<HTMLButtonElement>('.formats-footer button')].find(button=>button.textContent==='通过命令行安装')!;
 original.click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('install_docling',undefined));
 expect(invoke.mock.calls.some(([command])=>command==='install_docling_from_resource')).toBe(false);
});

it('未安装时直接从资源站安装文档组件，不要求选择格式',async()=>{
 let current=initial;
 invoke.mockImplementation(async command=>{
  if(command==='install_docling_from_resource')current={...initial,running:true,stage:'runtime'};
  return current;
 });
 app=mount(OtherFormats,{target:document.body});
 await vi.waitFor(()=>expect(find('选择更多文件格式')?.disabled).toBe(false));
 find('选择更多文件格式').click();await tick();find('安装 Docling').click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('install_docling_from_resource',{profiles:['documents']}));
 await vi.waitFor(()=>expect(document.querySelector('.download-indeterminate')).not.toBeNull());
 expect(document.querySelector('[aria-label="已应用转换设置"]')?.textContent).toBe('{"enabled":false}');
});

it('其他格式可保留并保存已配置的转换并行数，输入错误后可修正',async()=>{
 let workers=4;
 invoke.mockImplementation(async(command,args)=>{
  if(command==='get_docling_status')return {...initial,installed:true};
  if(command==='get_settings')return {conversion_workers:workers};
  if(command==='set_conversion_workers'){workers=args.workers;return;}
  throw Error(command);
 });
 app=mount(OtherFormats,{target:document.body,props:{globalWorkers:true}});
 await vi.waitFor(()=>expect(find('选择更多文件格式')?.disabled).toBe(false));
 find('选择更多文件格式').click();
 await vi.waitFor(()=>expect(document.querySelector<HTMLInputElement>('[aria-label="转换并行数"]')?.disabled).toBe(false));
 find('转换 .eml').click();await tick();
 const input=document.querySelector<HTMLInputElement>('[aria-label="转换并行数"]')!;
 expect(input.value).toBe('4');
 input.value='0';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 [...document.querySelectorAll<HTMLButtonElement>('button')].find(button=>button.textContent==='应用')!.click();
 await vi.waitFor(()=>expect(document.querySelector('[role="alert"]')?.textContent).toContain('1–16'));
 expect(invoke.mock.calls.some(([command])=>command==='set_conversion_workers')).toBe(false);
 input.value='2';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 [...document.querySelectorAll<HTMLButtonElement>('button')].find(button=>button.textContent==='应用')!.click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('set_conversion_workers',{workers:2}));
 await vi.waitFor(()=>expect(document.querySelector('.docling-formats-dialog')).toBeNull());
 find('选择更多文件格式').click();
 await vi.waitFor(()=>expect(document.querySelector<HTMLInputElement>('[aria-label="转换并行数"]')?.value).toBe('2'));
});

it('旧设置缺少转换并行数时默认使用 4，并说明实际并行受资源预算约束',async()=>{
 invoke.mockImplementation(async command=>{
  if(command==='get_docling_status')return {...initial,installed:true};
  if(command==='get_settings')return {};
  throw Error(command);
 });
 app=mount(OtherFormats,{target:document.body,props:{globalWorkers:true}});
 await vi.waitFor(()=>expect(find('选择更多文件格式')?.disabled).toBe(false));
 find('选择更多文件格式').click();
 await vi.waitFor(()=>expect(document.querySelector<HTMLInputElement>('[aria-label="转换并行数"]')?.disabled).toBe(false));
 expect(document.querySelector<HTMLInputElement>('[aria-label="转换并行数"]')?.value).toBe('4');
 expect(document.querySelector('.conversion-workers')?.textContent).toContain('资源预算');
});

it('MinerU 图片选择直接应用，不安装 Docling',async()=>{
 invoke.mockResolvedValue({...initial,formats:[['图片',['png']]]});
 app=mount(OtherFormats,{target:document.body,props:{remoteParsing:true}});
 await vi.waitFor(()=>expect(find('选择更多文件格式').disabled).toBe(false));find('选择更多文件格式').click();await tick();find('转换 .png').click();await tick();
 [...document.querySelectorAll<HTMLButtonElement>('.docling-formats-dialog button')].find(button=>button.textContent==='应用')!.click();await tick();
 expect(document.querySelector('[aria-label="已应用转换设置"]')?.textContent).toContain('"png"');
 expect(document.querySelector('.docling-dialog:not(.docling-formats-dialog)')).toBeNull();
 expect(invoke.mock.calls.some(([command])=>command==='install_docling_profiles'||command==='install_docling')).toBe(false);
});
it('文件夹格式选择读取全局 MinerU 配置并跳过图片组件安装',async()=>{
 invoke.mockImplementation(async command=>command==='get_settings'?{conversion_workers:1,mineru:{enabled:true}}:{...initial,formats:[['图片',['png']]]});
 app=mount(OtherFormats,{target:document.body,props:{folderContext:true,globalWorkers:true}});
 await vi.waitFor(()=>expect(find('选择更多文件格式').disabled).toBe(false));find('选择更多文件格式').click();
 await vi.waitFor(()=>expect(document.querySelector<HTMLInputElement>('[aria-label="转换并行数"]')?.disabled).toBe(false));find('转换 .png').click();await tick();
 const apply=[...document.querySelectorAll<HTMLButtonElement>('.docling-formats-dialog button')].find(button=>button.textContent==='应用');expect(apply).toBeDefined();apply!.click();await tick();
 expect(document.querySelector('[aria-label="已应用转换设置"]')?.textContent).toContain('"png"');
});

it.each([
 {provider:'official',enabled:true,expected:'应用'},
 {provider:'local',enabled:true,expected:'应用'},
 {provider:'302',enabled:true,expected:'安装并应用'},
 {provider:'official',enabled:false,expected:'安装并应用'},
])('组合解析按实际图片解析器检查 Docling，$provider $enabled',async({provider,enabled,expected})=>{
 const status:DoclingStatus={...initial,formats:[['图片',['png']]],profiles:[{id:'documents',installed:false,extensions:['png']}]};
 const settings={mineru:{provider,enabled},photo_vision:true,photo_with_parser:true};
 invoke.mockImplementation(async command=>command==='get_settings'?settings:status);
 app=mount(OtherFormats,{target:document.body,props:{folderContext:true}});
 await vi.waitFor(()=>expect(find('选择更多文件格式')?.disabled).toBe(false));
 find('选择更多文件格式').click();
 await vi.waitFor(()=>expect(find('转换 .heic')).not.toBeNull());
 find('转换 .heic').click();await tick();
 const apply=()=>document.querySelector<HTMLButtonElement>('.formats-footer-actions .primary')!.textContent;
 expect(apply()).toBe('应用');
 find('转换 .png').click();await tick();
 expect(apply()).toBe(expected);
});
