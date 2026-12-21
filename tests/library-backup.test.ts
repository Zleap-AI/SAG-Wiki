// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import ConfigTransfer from '../src/components/ConfigTransfer.svelte';
import {setLanguage} from '../src/lib/i18n';
const {api,open}=vi.hoisted(()=>({api:vi.fn(),open:vi.fn()}));
vi.mock('../src/lib/api',()=>({api}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open}));
let app:ReturnType<typeof mount>;
const buttons=(name:string)=>Array.from(document.querySelectorAll<HTMLButtonElement>('button')).filter(b=>b.textContent?.trim()===name);
const button=(name:string)=>buttons(name).at(-1)!;
const toggle=(label:string)=>document.querySelector<HTMLButtonElement>('button[aria-label="'+label+'"]')!;
const sample={digest:'snapshot',documents:15,conversations:3,tasks:2,keys:true,originals:false,cache:false,bytes:100,folders:[{path:'/old',available:false}]};
beforeEach(()=>{
 setLanguage('zh-CN');
 app=mount(ConfigTransfer,{target:document.body,props:{disabled:false,gallery:false,discover:true,discoverFirst:false,onBeforeImport:undefined}});
});
afterEach(async()=>{await unmount(app);document.body.innerHTML='';vi.resetAllMocks()});

it('keeps the original settings format and detects older configuration backups',async()=>{
 open.mockResolvedValue('/home/old.sagconfig');
 api.mockResolvedValue({digest:'old',published:0,subscriptions:0,mcp:0,folders:[]});
 button('导入备份').click();
 await vi.waitFor(()=>expect(button('确认导入并重新加载')).toBeTruthy());
 expect(api).toHaveBeenCalledWith('import_config',{path:'/home/old.sagconfig',password:''});
});
it('defaults to indexed files with no credentials, forces a password for keys',async()=>{
 button('导出备份').click();await tick();
 button('知识库').click();await tick();
 expect(toggle('附带已索引的原文件').getAttribute('aria-checked')).toBe('true');
 expect(toggle('附带模型密钥').getAttribute('aria-checked')).toBe('false');
 toggle('附带模型密钥').click();await tick();
 expect(toggle('密码保护').disabled).toBe(true);
 expect(button('导出备份').disabled).toBe(true);
 expect(document.querySelectorAll('input[type=password]')).toHaveLength(2);
});
it('exports an index without originals and handles a cancelled save',async()=>{
 api.mockResolvedValue(null);
 button('导出备份').click();await tick();button('知识库').click();await tick();
 toggle('附带已索引的原文件').click();await tick();
 button('导出备份').click();
 await vi.waitFor(()=>expect(api).toHaveBeenCalledWith('library_backup',{request:{action:'export',password:'',keys:false,originals:false,cache:false}}));
 expect(document.body.textContent).not.toContain('备份已导出');
});
it('requires the destination and the source mapping and keeps keys off on import',async()=>{
 open.mockResolvedValueOnce('/backup.sagbackup').mockResolvedValueOnce('/target').mockResolvedValueOnce('/notes');
 api.mockResolvedValueOnce(sample).mockRejectedValueOnce(new Error('恢复失败'));
 button('导入备份').click();
 await vi.waitFor(()=>expect(button('恢复并重启')).toBeTruthy());
 expect(button('恢复并重启').disabled).toBe(true);
 buttons('选择文件夹')[0].click();await tick();await tick();
 expect(button('恢复并重启').disabled).toBe(true);
 buttons('选择文件夹')[1].click();
 await vi.waitFor(()=>expect(button('恢复并重启').disabled).toBe(false));
 button('恢复并重启').click();
 await vi.waitFor(()=>expect(document.body.textContent).toContain('恢复失败'));
 expect(api).toHaveBeenLastCalledWith('library_backup',{request:{action:'restore',path:'/backup.sagbackup',password:'',selection:{destination:'/target',paths:{'/old':'/notes'},digest:'snapshot',keys:false}}});
 expect(button('恢复并重启').disabled).toBe(false);
});
