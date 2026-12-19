// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import DataTransfer from '../src/components/DataTransfer.svelte';
import {setLanguage} from '../src/lib/i18n';
const {invoke,open,save}=vi.hoisted(()=>({invoke:vi.fn(),open:vi.fn(),save:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open,save}));
let app:ReturnType<typeof mount>;
const button=(label:string)=>[...document.querySelectorAll<HTMLButtonElement>('button')].find(b=>b.textContent?.trim()===label);
const toggle=(label:string)=>document.querySelector<HTMLButtonElement>(`[role=switch][aria-label="${label}"]`)!;
const exportResult={output:'D:/backup.zip',roots:2,files:3,secrets:0,archive_bytes:2048,includes_files:true,includes_converted:false,warnings:[]};
const importResult={data_dir:'D:/new-data',roots:1,files:2,files_dir:'D:/restore',restored_secrets:false,skipped_secrets:false,warnings:[]};
const archiveWithFiles={roots:[{name:'docs',source:'C:/old/docs',archive:'docs',files:2}],files:2,secrets:1,conversions:0,includes_files:true,includes_converted:false,created_at:0,archive_bytes:4096};
const archiveWithoutFiles={roots:[{name:'docs',source:'C:/old/docs',archive:'',files:0}],files:0,secrets:0,conversions:0,includes_files:false,includes_converted:false,created_at:0,archive_bytes:1024};
beforeEach(()=>{
 setLanguage('zh-CN');
 invoke.mockResolvedValue(undefined);
});
afterEach(async()=>{if(app)await unmount(app);document.body.innerHTML='';vi.resetAllMocks()});
async function show(props:Record<string,unknown>={}){
 app=mount(DataTransfer,{target:document.body,props});
 await vi.waitFor(()=>expect(document.body.textContent).toContain('跨电脑迁移'));
}
async function openExport(){
 button('导出迁移包')!.click();
 await tick();
 expect(button('导出')).toBeDefined();
}

it('exports with the default options and shows the summary',async()=>{
 invoke.mockImplementation(async command=>command==='export_knowledge_base'?exportResult:undefined);
 save.mockResolvedValue('D:/backup');
 await show();
 await openExport();
 expect(toggle('附带原文件').getAttribute('aria-checked')).toBe('true');
 expect(toggle('附带转换缓存').getAttribute('aria-checked')).toBe('false');
 expect(toggle('附带 API 密钥').getAttribute('aria-checked')).toBe('false');
 button('导出')!.click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('export_knowledge_base',{output:'D:/backup.zip',includeFiles:true,includeConverted:false,includeSecrets:false}));
 await vi.waitFor(()=>expect(document.body.textContent).toContain('已导出 2 个文件夹 · 3 个原文件'));
 expect(document.body.textContent).toContain('D:/backup.zip');
 button('完成')!.click();await tick();
 expect(button('导出')).toBeUndefined();
});

it('passes toggled export options and does nothing when the save dialog is cancelled',async()=>{
 invoke.mockImplementation(async command=>command==='export_knowledge_base'?exportResult:undefined);
 await show();
 await openExport();
 toggle('附带原文件').click();toggle('附带转换缓存').click();toggle('附带 API 密钥').click();await tick();
 save.mockResolvedValueOnce(null);
 button('导出')!.click();await tick();
 expect(invoke).not.toHaveBeenCalled();
 expect(button('导出')).toBeDefined();
 save.mockResolvedValueOnce('E:/full.zip');
 button('导出')!.click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('export_knowledge_base',{output:'E:/full.zip',includeFiles:false,includeConverted:true,includeSecrets:true}));
});

it('imports an archive with files and secrets after collecting both folders',async()=>{
 const protect=vi.fn(async()=>true);
 invoke.mockImplementation(async command=>command==='inspect_archive'?archiveWithFiles:importResult);
 open.mockResolvedValueOnce('D:/backup.zip').mockResolvedValueOnce('D:/restore').mockResolvedValueOnce('D:/new-data');
 await show({onBeforeRestart:protect});
 button('导入迁移包')!.click();
 await vi.waitFor(()=>expect(button('导入并重启')).toBeDefined());
 expect(invoke).toHaveBeenCalledWith('inspect_archive',{archive:'D:/backup.zip'});
 expect(document.body.textContent).toContain('文件夹 1 个 · 原文件 2 个 · 归档大小 4.0 KB');
 expect(document.body.textContent).toContain('docs');
 expect(button('导入并重启')!.disabled).toBe(true);
 button('选择原文件位置')!.click();
 await vi.waitFor(()=>expect(document.body.textContent).toContain('D:/restore'));
 expect(button('导入并重启')!.disabled).toBe(true);
 button('选择数据目录')!.click();
 await vi.waitFor(()=>expect(document.body.textContent).toContain('D:/new-data'));
 toggle('恢复 API 密钥').click();await tick();
 expect(button('导入并重启')!.disabled).toBe(false);
 button('导入并重启')!.click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('import_knowledge_base',{archive:'D:/backup.zip',dataDir:'D:/new-data',filesDir:'D:/restore',includeSecrets:true}));
 expect(protect).toHaveBeenCalledOnce();
 expect(button('导入并重启')).toBeUndefined();
 expect(button('正在导入，请稍候…')!.disabled).toBe(true);
 expect(button('取消')!.disabled).toBe(true);
});

it('imports an archive without original files without asking for a files folder',async()=>{
 const protect=vi.fn(async()=>false);
 invoke.mockImplementation(async command=>command==='inspect_archive'?archiveWithoutFiles:importResult);
 open.mockResolvedValueOnce('D:/light.zip').mockResolvedValueOnce('D:/empty-data');
 await show({onBeforeRestart:protect});
 button('导入迁移包')!.click();
 await vi.waitFor(()=>expect(button('导入并重启')).toBeDefined());
 expect(button('选择原文件位置')).toBeUndefined();
 expect(toggle('恢复 API 密钥')).toBeNull();
 expect(document.body.textContent).toContain('归档不包含原文件');
 button('选择数据目录')!.click();
 await vi.waitFor(()=>expect(document.body.textContent).toContain('D:/empty-data'));
 button('导入并重启')!.click();
 await vi.waitFor(()=>expect(protect).toHaveBeenCalledOnce());
 await tick();
 expect(button('导入并重启')!.disabled).toBe(false);
 expect(invoke.mock.calls.some(([name])=>name==='import_knowledge_base')).toBe(false);
 invoke.mockImplementation(async command=>command==='import_knowledge_base'?importResult:archiveWithoutFiles);
 protect.mockImplementationOnce(async()=>true);
 button('导入并重启')!.click();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('import_knowledge_base',{archive:'D:/light.zip',dataDir:'D:/empty-data',filesDir:null,includeSecrets:false}));
});

it('shows import errors and allows retrying or cancelling',async()=>{
 invoke.mockImplementation(async command=>{
  if(command==='inspect_archive')return archiveWithoutFiles;
  if(command==='import_knowledge_base')throw '目标数据目录必须为空文件夹：D:/busy';
  return undefined;
 });
 open.mockResolvedValueOnce('D:/light.zip').mockResolvedValueOnce('D:/busy');
 await show();
 button('导入迁移包')!.click();
 await vi.waitFor(()=>expect(button('导入并重启')).toBeDefined());
 button('选择数据目录')!.click();
 await vi.waitFor(()=>expect(document.body.textContent).toContain('D:/busy'));
 button('导入并重启')!.click();
 await vi.waitFor(()=>expect(document.querySelector('[role=alert]')?.textContent).toContain('必须为空文件夹'));
 expect(button('导入并重启')!.disabled).toBe(false);
 expect(button('取消')!.disabled).toBe(false);
 button('取消')!.click();await tick();
 expect(button('导入并重启')).toBeUndefined();
});

it('reports archive inspection failures without opening the import dialog',async()=>{
 invoke.mockRejectedValue('不是有效的 ZIP 归档');
 open.mockResolvedValueOnce('D:/broken.zip');
 await show();
 button('导入迁移包')!.click();
 await vi.waitFor(()=>expect(document.querySelector('[role=alert]')?.textContent).toContain('不是有效的 ZIP 归档'));
 expect(button('导入并重启')).toBeUndefined();
});
