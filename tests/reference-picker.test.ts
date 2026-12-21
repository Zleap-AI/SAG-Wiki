// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import type {Editor} from '@tiptap/core';
import RichEditor from '../src/components/RichEditor.svelte';
import {manual} from '../src/lib/excerpts';

const {api}=vi.hoisted(()=>({api:vi.fn()}));
vi.mock('../src/lib/api',()=>({api}));
const files=['/kb/a/report.md','/kb/b/report.md','/kb/other.md'].map((path,id)=>({path,id,name:path.split('/').at(-1)!}));
let app:ReturnType<typeof mount>;
let output='';
async function start(path='/kb/note.md',library=files,body='测试'){
 api.mockImplementation(async (cmd,args)=>cmd==='read_document'?{path:args.path,body:'Hello world',hash:'1'}:{hits:[]});
 app=mount(RichEditor,{target:document.body,props:{body,path,files:library,recentDocuments:[files[1].path],onChange:(md:string)=>output=md}});
 await tick();
 const dom=document.querySelector('.tiptap') as HTMLElement&{editor:Editor};
 const editor=dom.editor;
 editor.commands.setTextSelection(3);
 editor.view.focus();
 const at=(text='@')=>{
  const {from,to}=editor.state.selection;
  editor.view.someProp('handleTextInput',fn=>fn(editor.view,from,to,text,()=>editor.state.tr.insertText(text)));
 };
 const key=async(key:string,isComposing=false)=>{
  const event=new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true,isComposing});
  (editor.view.hasFocus()?editor.view.dom:field()).dispatchEvent(event);
  await tick();
 };
 return {editor,at,key};
}
const menu=()=>document.querySelector<HTMLElement>('.reference-picker');
const field=()=>menu()!.querySelector('input')!;
async function search(term:string){
 field().focus();
 field().value=term;
 field().dispatchEvent(new InputEvent('input',{bubbles:true}));
 await tick();
}
afterEach(async()=>{await unmount(app);document.body.innerHTML='';vi.clearAllMocks()});
it('正文 @ 按最近使用排序，重名显示所属目录，使用方向键选择准确的来源',async()=>{
 const {editor,at,key}=await start();
 vi.spyOn(editor.view,'coordsAtPos').mockReturnValue({top:innerHeight-66,bottom:innerHeight-44,left:180,right:180});
 at();await tick();
 expect(menu()!.style.bottom).toBe('72px');
 expect(menu()!.textContent).not.toContain('/kb');
 expect(menu()!.querySelector('[aria-selected=true]')!.textContent).toContain('report.md b');
 await key('ArrowDown');
 expect(menu()!.querySelector('[aria-selected=true]')!.textContent).toContain('report.md a');
 await key('Enter');
 await vi.waitFor(()=>expect(menu()).toBeNull());
 expect(manual(output).sources[0].path).toBe('a/report.md');
 expect(editor.getText()).toBe('测试[1]');
});
it.each([':注释','(补充说明)'])('弹框插入引用后追加 %s，重开编辑器并继续编辑仍保留原来源',async suffix=>{
 const {editor,at,key}=await start();
 at();await tick();await key('Enter');
 await vi.waitFor(()=>expect(menu()).toBeNull());
 editor.commands.insertContent(suffix);
 const draft=output;
 await unmount(app);
 const {editor:reopened}=await start('/kb/note.md',files,draft);
 expect(reopened.getText()).toBe('测试[1]'+suffix);
 expect(reopened.view.dom.querySelector('.citation')?.textContent).toBe('[1]');
 reopened.commands.insertContent('修改');
 expect(manual(output).sources.map(s=>s.path)).toEqual(['b/report.md']);
});
it('工具栏直接聚焦搜索框，选词回车不插入，Esc 返回正文且不写入搜索词',async()=>{
 const {editor,at,key}=await start();
 document.querySelector<HTMLButtonElement>('button[aria-label="插入引用"]')!.click();await tick();
 expect(document.activeElement).toBe(field());
 await search('other');
 expect(menu()!.querySelectorAll('button')).toHaveLength(1);
 await key('Enter',true);
 expect(menu()).not.toBeNull();
 await key('Escape');
 expect(menu()).toBeNull();
 expect(editor.getText()).toBe('测试');
 expect(editor.view.hasFocus()).toBe(true);
 editor.commands.insertContent(' ');at();await tick();
 editor.commands.deleteRange({from:editor.state.selection.from-1,to:editor.state.selection.from});await tick();
 expect(menu()).toBeNull();
});
it('正文手打 @ 保留焦点和字符，Esc 只关闭候选，可以接着输入',async()=>{
 const {editor,at,key}=await start();
 at();await tick();
 expect(editor.view.hasFocus()).toBe(true);
 expect(output).toBe('测试@');
 editor.commands.insertContent('小明');await tick();
 expect(field().value).toBe('小明');
 await key('Escape');
 expect(menu()).toBeNull();
 editor.commands.insertContent('，请查收。');await tick();
 expect(output).toBe('测试@小明，请查收。');
 expect(menu()).toBeNull();
});
it('正文中输入查询并选择只替换 @ 和关键词，保留前后文',async()=>{
 const {editor,at,key}=await start('/kb/note.md',files,'测试后文');
 at();await tick();
 editor.commands.insertContent('oth');await tick();
 expect(field().value).toBe('oth');
 expect(menu()!.querySelectorAll('button')).toHaveLength(1);
 await key('Enter');
 await vi.waitFor(()=>expect(menu()).toBeNull());
 expect(editor.getText()).toBe('测试[1]后文');
 expect(manual(output).sources[0].path).toBe('other.md');
});
it('正文拼音选词结束后保留 @ 和汉字，首次确认不误插，按回车再替换',async()=>{
 const library=[{path:'/kb/周报.md',name:'周报.md',id:1}];
 const {editor,at,key}=await start('/kb/note.md',library);
 at();await tick();
 const dom=editor.view.dom;
 dom.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));
 editor.view.dispatch(editor.state.tr.insertText('zhou bao'));await tick();
 expect(field().value).toBe('');
 editor.view.dispatch(editor.state.tr.insertText('周报',4,12));
 dom.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true,data:'周报'}));
 await tick();await key('Enter');
 expect(editor.view.hasFocus()).toBe(true);
 expect(editor.getText()).toBe('测试@周报');
 expect(field().value).toBe('周报');
 expect(api).not.toHaveBeenCalledWith('read_document',expect.anything());
 dom.dispatchEvent(new KeyboardEvent('keyup',{key:'Enter',bubbles:true}));
 await key('Enter');
 await vi.waitFor(()=>expect(menu()).toBeNull());
 expect(editor.getText()).toBe('测试[1]');
 expect(manual(output).sources[0].path).toBe('周报.md');
});
it('正文中的空格结束搜索，移动光标后不再替换文字',async()=>{
 const {editor,at}=await start();
 at();await tick();
 editor.commands.insertContent('someone ');await tick();
 expect(menu()).toBeNull();
 expect(output).toBe('测试@someone ');
 at();await tick();
 editor.commands.setTextSelection(1);await tick();
 expect(menu()).toBeNull();
 expect(editor.getText()).toBe('测试@someone @');
});
it('搜索中文关键词后在光标处引用匹配段落，保留原段落',async()=>{
 const {editor,at,key}=await start();
 api.mockImplementation(async cmd=>cmd==='read_document'?{path:files[2].path,body:'标题\n试点计划',hash:'2'}:
  {hits:[{candidate:{path:files[2].path,hash:'2',content:'试点计划',source_ranges:[[2,2]]}}]});
 at();await tick();
 await search('试点');
 expect(editor.getText()).toBe('测试@');
 await vi.waitFor(()=>expect(menu()?.textContent).toContain('试点计划'));
 await key('Enter');
 await vi.waitFor(()=>expect(menu()).toBeNull());
 expect(editor.getText()).toBe('测试[1]');
 expect(manual(output).sources[0].text).toBe('试点计划');
});
it('关闭菜单后，延迟返回的文件不会插入正文',async()=>{
 const {editor,at,key}=await start();
 let complete!:(doc:object)=>void;const pending=new Promise(resolve=>complete=resolve);
 api.mockReturnValueOnce(pending);
 at();await tick();
 await key('Enter');await key('Escape');
 complete({path:files[1].path,body:'内容',hash:'2'});
 await tick();
 expect(editor.getText()).toBe('测试@');
});
it('排除当前文件与其段落，保留其他文件夹的同名文档',async()=>{
 const {editor,at,key}=await start(files[1].path);
 api.mockResolvedValueOnce({hits:[
  {candidate:{path:files[1].path,content:'自己的段落'}},
  {candidate:{path:'/converted/file.md',source_path:files[1].path,content:'转换的段落'}},
  {candidate:{path:files[0].path,content:'另一篇的段落'}}
 ]});
 at();await tick();
 expect(menu()!.querySelectorAll('button')).toHaveLength(2);
 expect(field().placeholder).toBe('搜索文件或段落');
 await search('report');
 await vi.waitFor(()=>expect(menu()?.textContent).toContain('另一篇的段落'));
 expect(menu()!.textContent).not.toMatch(/自己的段落|转换的段落/);
 expect(menu()!.querySelectorAll('button')).toHaveLength(2);
 await key('Enter');
 await vi.waitFor(()=>expect(menu()).toBeNull());
 expect(manual(output).sources[0].path).toBe('../a/report.md');
});
it('拼音选词时保留菜单，确认汉字后搜索段落，支持全角 @',async()=>{
 const {editor,at}=await start();
 at('＠');await tick();
 const input=field();
 input.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));
 await search('tushuguan');
 expect(menu()!.querySelectorAll('button')).toHaveLength(3);
 await search('图书馆');
 input.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true,data:'图书馆'}));
 expect(editor.getText()).toBe('测试＠');
 await vi.waitFor(()=>expect(api).toHaveBeenCalledWith('search_quick',expect.objectContaining({query:'图书馆'})));
 expect(api.mock.calls.filter(([cmd])=>cmd==='search_quick')).toHaveLength(1);
});
it('路径暂缺时，普通 Markdown 文件仍在候选列表中',async()=>{
 const {at}=await start('');
 at();await tick();
 expect(menu()!.querySelectorAll('button')).toHaveLength(3);
 expect(menu()!.textContent).not.toContain('未找到匹配项');
});
it('清空中文搜索后不再显示之前匹配的段落',async()=>{
 const {at}=await start(files[1].path);
 api.mockResolvedValueOnce({hits:[{candidate:{path:files[0].path,content:'图书馆开放时间'}}]});
 at();await tick();
 await search('图书馆');
 await vi.waitFor(()=>expect(menu()?.textContent).toContain('图书馆开放时间'));
 await search('');
 expect(menu()!.querySelectorAll('button')).toHaveLength(2);
 expect(menu()!.textContent).not.toContain('图书馆开放时间');
});
it('只有当前文件时空搜索不报错，真正无匹配时才显示提示，清空后恢复',async()=>{
 const {at}=await start(files[0].path,[files[0]]);
 at();await tick();
 expect(menu()!.querySelectorAll('button')).toHaveLength(0);
 expect(menu()!.textContent).not.toContain('未找到匹配项');
 await search('没有匹配的词');
 await vi.waitFor(()=>expect(menu()!.textContent).toContain('未找到匹配项'));
 await search('');
 expect(menu()!.textContent).not.toContain('未找到匹配项');
});

it('取消引用保留选中的文字，随后点工具栏插入和撤销都没有残留 @',async()=>{
 const {editor,at,key}=await start();
 editor.commands.setTextSelection({from:1,to:3});
 at();await tick();
 await key('Escape');
 expect(editor.getText()).toBe('测试');
 expect(editor.state.selection).toMatchObject({from:1,to:3});
 editor.commands.setTextSelection(3);
 document.querySelector<HTMLButtonElement>('[aria-label="插入引用"]')!.click();await tick();
 await key('Enter');
 await vi.waitFor(()=>expect(menu()).toBeNull());
 expect(editor.getText()).toBe('测试[1]');
 editor.commands.undo();
 expect(editor.getText()).toBe('测试');
});
it('选词结束时补发的回车不插入文件，松开后可以正常插入',async()=>{
 const {editor,at,key}=await start();
 at();await tick();
 field().dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));
 await search('report');
 field().dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));
 await key('Enter');
 expect(api).not.toHaveBeenCalledWith('read_document',expect.anything());
 expect(editor.getText()).toBe('测试@');
 field().dispatchEvent(new KeyboardEvent('keyup',{key:'Enter',bubbles:true}));
 await key('Enter');
 await vi.waitFor(()=>expect(menu()).toBeNull());
 expect(editor.getText()).toBe('测试[1]');
});
const library=Array.from({length:26},(_,id)=>({path:'/kb/project'+id+'/notes/report.md',id,name:'report.md'}));
it('同名同父目录的文件显示上级目录，支持目录名和路径筛选',async()=>{
 const {at,key}=await start('/kb/mine.md',library);
 at();await tick();await search('report');
 expect(menu()!.textContent).toContain('project8/notes');
 expect(menu()!.textContent).not.toContain('/kb/');
 await search('PROJECT24\\notes');
 expect(menu()!.querySelectorAll('[role=option]')).toHaveLength(1);
 await key('Enter');
 await vi.waitFor(()=>expect(menu()).toBeNull());
 expect(manual(output).sources[0].path).toBe('project24/notes/report.md');
});
it('可以用按钮和方向键选择第一页之后的文件',async()=>{
 const {at,key}=await start('/kb/mine.md',library);
 at();await tick();await search('report');
 const more=[...menu()!.querySelectorAll('button')].find(button=>button.textContent==='加载更多')!;
 expect(more.textContent).toBe('加载更多');
 more.click();await tick();
 expect(menu()!.textContent).toContain('project25/notes');
 await search('notes');
 for(let i=0;i<21;i++)await key('ArrowDown');
 await key('Enter');
 await vi.waitFor(()=>expect(menu()).toBeNull());
 expect(manual(output).sources[0].path).toBe('project21/notes/report.md');
});
