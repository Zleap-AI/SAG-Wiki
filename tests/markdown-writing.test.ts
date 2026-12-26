// @vitest-environment happy-dom
import {expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import SavedFile from '../src/components/SavedFile.svelte';
import {savedFiles} from '../src/lib/saved-files';
import type {ToolCallRecord} from '../src/lib/types';

const file='/library/notes/新闻 12月.md';
const saved=(path:string):ToolCallRecord=>({id:path,query:'{}',source_count:0,tool_name:'write',server_name:'SAG Wiki',result:{isError:false,saved_path:path}});

it('保留旧版工具结果，只显示成功的本地文件',()=>{
 const record=saved(file);
 expect(savedFiles([{...record,tool_name:'fetch'}])).toEqual([{path:file,created:true,changes:[]}]);
 expect(savedFiles([{...record,tool_name:'fetch',result:{isError:false,content:[{text:'已保存 '+file}]}}])).toEqual([]);
 expect(savedFiles([{...record,tool_name:'download'}])).toEqual([{path:file,created:true,changes:[]}]);
 expect(savedFiles([{...record,result:{isError:false,content:[{text:'已保存 '+file}]}}])).toEqual([{path:file,created:true,changes:[]}]);
 expect(savedFiles([{...record,is_error:true},{...record,skipped:true},{...record,denied:true},{...record,server_name:'other'},{...record,tool_name:'bash'},{...record,result:{isError:true,saved_path:file}},saved('not/an/absolute/path')])).toEqual([]);
});

it('按真实路径合并结果，同名文件、文件夹和修改记录各自对应',async()=>{
 const other='/library/other/新闻 12月.md';
 const changes=[{before:'原文',after:'<b>新内容</b>\n第二行\n'}];
 const files=savedFiles([saved(file),saved(other),saved(file),{...saved(file),tool_name:'edit',result:{isError:false,saved_path:file,changes}}]);
 expect(files.map(f=>f.path)).toEqual([file,other]);
 const onOpen=vi.fn(),onFolder=vi.fn();
 const target=document.createElement('div');
 const app=mount(SavedFile,{target,props:{file:files[0],onOpen,onFolder}});
 const buttons=target.querySelectorAll('button');
 expect(buttons).toHaveLength(3);
 buttons[0].click();buttons[2].click();
 expect(onOpen).toHaveBeenCalledWith(file);
 expect(onFolder).toHaveBeenCalledWith(file);
 expect(buttons[2].title).toBe('/library/notes');
 const summary=buttons[1];
 expect(summary.textContent).toContain('+2');
 expect(summary.textContent).toContain('−1');
 summary.click();await tick();
 expect(target.querySelector('del')?.textContent).toBe('原文');
 expect(target.querySelector('ins')?.textContent).toBe(changes[0].after);
 expect(target.querySelector('b')).toBeNull();
 await unmount(app);
});
