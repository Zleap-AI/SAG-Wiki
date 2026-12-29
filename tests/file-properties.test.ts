// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import FileProperties from '../src/components/FileProperties.svelte';
import type {Entry} from '../src/lib/types';

const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
const folder={path:'/notes/assets',name:'assets',directory:true,symlink:false};
let app:ReturnType<typeof mount>;
const onClose=vi.fn();
function show(entry:Entry=folder){
 app=mount(FileProperties,{target:document.body,props:{entry,onClose}});
}
const text=()=>document.body.textContent;
afterEach(async()=>{await unmount(app);vi.resetAllMocks()});

it('文件夹属性显示统计进度、总大小和子项数',async()=>{
 let complete!:(value:unknown)=>void;
 invoke.mockReturnValueOnce(new Promise(resolve=>complete=resolve));
 show();
 await vi.waitFor(()=>expect(text()).toContain('正在计算…'));
 expect(invoke).toHaveBeenCalledWith('folder_properties',{path:folder.path,id:expect.any(String)});
 complete({bytes:529792700,files:875,folders:0});
 await vi.waitFor(()=>expect(text()).toContain('529.79 MB'));
 expect(text()).toContain('875 个文件，0 个文件夹');
 expect(text()).not.toContain('正在计算…');
});
it('空目录显示零，单个文件直接显示已有大小',async()=>{
 invoke.mockResolvedValueOnce({bytes:0,files:0,folders:0});
 show();
 await vi.waitFor(()=>expect(text()).toContain('0 个文件，0 个文件夹'));
 expect(text()).toContain('0 B');
 await unmount(app);
 show({...folder,directory:false,size:123});
 await tick();
 expect(text()).toContain('123 B');
 expect(text()).not.toContain('包含');
 expect(invoke).toHaveBeenCalledTimes(1);
});
it('关闭属性时取消未完成的统计',async()=>{
 invoke.mockReturnValueOnce(new Promise(()=>{})).mockResolvedValueOnce(null);
 show();
 await tick();
 document.querySelector<HTMLButtonElement>('[aria-label="关闭"]')!.click();
 expect(onClose).toHaveBeenCalledOnce();
 expect(invoke).toHaveBeenLastCalledWith('cancel_query',{id:invoke.mock.calls[0][1].id});
});
it('读取失败时保留路径，不显示为零',async()=>{
 invoke.mockRejectedValueOnce('无法读取目录');
 show();
 await vi.waitFor(()=>expect(text()).toContain('无法读取目录'));
 expect(text()).toContain(folder.path);
 expect(text()).not.toContain('0 B');
});
