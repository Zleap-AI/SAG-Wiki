// @vitest-environment happy-dom
import {describe,expect,it} from 'vitest';
import {renderAnswer} from '../src/lib/markdown';
import type {ToolCallRecord} from '../src/lib/types';

const file='/library/notes/新闻 12月.md';
const saved=(path:string):ToolCallRecord=>({id:path,query:'{}',source_count:0,tool_name:'write',server_name:'SAG Wiki',result:{isError:false,content:[{type:'text',text:'已保存 '+path}]}});
function links(text:string,tools:ToolCallRecord[],streaming=false){
 const doc=document.createElement('div');
 doc.innerHTML=renderAnswer(text,[],tools,[],'gallery',streaming).html;
 return Array.from(doc.querySelectorAll<HTMLButtonElement>('button[data-saved-file]')).map(el=>[el.textContent,el.title,el.dataset.savedFile,el.dataset.folder]);
}
describe('对话写作结果',()=>{
 it('历史消息中分开的文件名和位置分别可打开',()=>{
  expect(links('已保存为 `新闻 12月.md`，位置是 `/library/notes/`。',[saved(file)])).toEqual([
   ['新闻 12月.md',file,'0',undefined],['/library/notes/','/library/notes','0','1']
  ]);
 });
 it('只链接已成功保存的本地文件',()=>{
  const record=saved(file);
  expect(links(file,[{...record,is_error:true},{...record,server_name:'other'},{...record,tool_name:'bash'},{...record,result:{isError:true,saved_path:file}}])).toEqual([]);
  expect(links('已保存。',[{...record,tool_name:'edit',result:{isError:false,saved_path:file}}])).toEqual([['新闻 12月.md',file,'0',undefined]]);
 });
 it('同名文件显示完整路径，代码块与相似文件名不参与匹配',()=>{
  const other='/library/other/新闻 12月.md';
  expect(links('新闻 12月.md',[saved(file),saved(other)])).toEqual([[file,file,'0',undefined],[other,other,'1',undefined]]);
  expect(links('新闻 12月.md.bak\n\n```\n'+file+'\n```',[saved(file)],true)).toEqual([]);
 });
});
