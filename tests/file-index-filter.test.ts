// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import LibraryWorkspace from '../src/components/LibraryWorkspace.svelte';
import {createLibrarySession} from '../src/lib/explore';
import {setLanguage} from '../src/lib/i18n';
let app:ReturnType<typeof mount>;
afterEach(async()=>{await unmount(app);document.body.innerHTML='';setLanguage('zh-CN')});
const entry=(name:string,directory=false)=>({path:'/notes/'+name,name,directory,symlink:false});
const names=()=>[...document.querySelectorAll('.simple-file-entry .entry-name')].map(row=>row.textContent);
async function next(label='按索引状态筛选'){
 document.querySelector<HTMLButtonElement>(`[aria-label="${label}"]`)!.click();await tick();
 expect(document.querySelector('[role=listbox]')).toBeNull();
}
it('在名称和时间之间切换，保留筛选条件和置顶的子文件夹',async()=>{
 const entries=[entry('assets',true),entry('notes',true),...['a.md','b.md','c.md'].map((name,i)=>({...entry(name),modified_ms:i+1}))];
 app=mount(LibraryWorkspace,{target:document.body,props:{scope:'/notes',session:createLibrarySession(),entries,
  indexedFiles:[{id:1,path:'/notes/b.md',name:'b.md'}],reading:false,revision:0,onbrowse:vi.fn(),onopen:vi.fn(),onmenu:vi.fn()}});
 expect(document.querySelector('.library-file-sort')?.textContent).toBe('名称');
 await next('按时间排序');
 expect(names()).toEqual(['assets','notes','c.md','b.md','a.md']);
 await next();
 await next();
 expect(names()).toEqual(['assets','notes','c.md','a.md']);
 expect(document.querySelector('.library-file-sort')?.textContent).toBe('时间');
 await next('按名称排序');
 expect(names()).toEqual(['assets','notes','a.md','c.md']);
});
it('名称和时间可分别切换方向，切换视图保留方向，文件夹始终在前',async()=>{
 const entries=[entry('a',true),entry('b',true),...['a.md','b.md','c.md'].map((name,i)=>({...entry(name),modified_ms:[30,10,20][i]}))];
 app=mount(LibraryWorkspace,{target:document.body,props:{scope:'/notes',session:createLibrarySession(),entries,
  reading:false,revision:0,onbrowse:vi.fn(),onopen:vi.fn(),onmenu:vi.fn()}});
 await next('切换为倒序');
 expect(names()).toEqual(['b','a','c.md','b.md','a.md']);
 await next('按时间排序');
 expect(names()).toEqual(['a','b','a.md','c.md','b.md']);
 await next('切换为正序');
 expect(names()).toEqual(['a','b','b.md','c.md','a.md']);
 await next('列表视图');
 expect(names()).toEqual(['a','b','b.md','c.md','a.md']);
 await next('按名称排序');
 expect(names()).toEqual(['b','a','c.md','b.md','a.md']);
 await next('切换为正序');
 expect(names()).toEqual(['a','b','a.md','b.md','c.md']);
 await next('按时间排序');
 expect(names()).toEqual(['a','b','b.md','c.md','a.md']);
});
it('点击列表表头排序，再次点击反向，工具栏和网格沿用同一排序',async()=>{
 const entries=[entry('folder',true),...['a.txt','b.md','c.MD','d.csv'].map((name,i)=>({
  ...entry(name),size:[0,1024,77,undefined][i],modified_ms:[4,1,2,3][i]
 }))];
 app=mount(LibraryWorkspace,{target:document.body,props:{scope:'/notes',session:createLibrarySession(),entries,
  reading:false,revision:0,onbrowse:vi.fn(),onopen:vi.fn(),onmenu:vi.fn()}});
 await next('列表视图');
 const click=async(label:string,order:string[])=>{
  const button=Array.from(document.querySelectorAll<HTMLButtonElement>('.list-head button')).find(el=>el.textContent?.trim()===label)!;
  button.click();await tick();
  expect(names()).toEqual(['folder',...order]);
  expect(button.getAttribute('aria-pressed')).toBe('true');
  expect(document.querySelectorAll('.list-head .icon')).toHaveLength(1);
  expect(document.querySelector('.library-file-sort')?.textContent).toBe(label==='修改时间'?'时间':label);
  expect(document.querySelector('.sort-direction')?.getAttribute('title')).toBe(button.title);
 };
 await click('名称',['d.csv','c.MD','b.md','a.txt']);
 await click('名称',['a.txt','b.md','c.MD','d.csv']);
 await click('修改时间',['a.txt','d.csv','c.MD','b.md']);
 await click('修改时间',['b.md','c.MD','d.csv','a.txt']);
 await click('大小',['b.md','c.MD','a.txt','d.csv']);
 await click('大小',['a.txt','c.MD','b.md','d.csv']);
 await click('类型',['d.csv','b.md','c.MD','a.txt']);
 await click('类型',['a.txt','b.md','c.MD','d.csv']);
 await next('网格视图');
 expect(names()).toEqual(['folder','a.txt','b.md','c.MD','d.csv']);
 await next('切换为正序');
 expect(names()).toEqual(['folder','d.csv','b.md','c.MD','a.txt']);
 await next('列表视图');
 expect(document.querySelector('.list-head [aria-pressed=true]')?.textContent?.trim()).toBe('类型');
});
it('切到时间后才读取子文件夹时间，先显示列表，空目录排在文件之前',async()=>{
 const entries=[entry('a',true),entry('b',true),entry('c',true),{...entry('d.md'),modified_ms:50}];
 let finish!:(rows:typeof entries)=>void;
 const loadFolderTimes=vi.fn(()=>new Promise<typeof entries>(resolve=>{finish=resolve}));
 app=mount(LibraryWorkspace,{target:document.body,props:{scope:'/notes',session:createLibrarySession(),entries,loadFolderTimes,
  reading:false,revision:0,onbrowse:vi.fn(),onopen:vi.fn(),onmenu:vi.fn()}});
 expect(loadFolderTimes).not.toHaveBeenCalled();
 await next('按时间排序');
 expect(names()).toEqual(['a','b','c','d.md']);
 finish([{...entries[0],modified_ms:10},{...entries[2],modified_ms:20}]);
 await vi.waitFor(()=>expect(names()).toEqual(['c','a','b','d.md']));
 await next();
 expect(names()).toEqual(['c','a','b']);
 await next('切换为正序');
 expect(names()).toEqual(['a','c','b']);
 await next('按名称排序');
 expect(names()).toEqual(['a','b','c']);
 expect(loadFolderTimes).toHaveBeenCalledTimes(1);
});
it.each(['zh-CN','en'] as const)('%s 筛选索引状态，文件夹保持可进入，文件数量随筛选更新',async(locale)=>{
 setLanguage(locale);const browse=vi.fn();
 app=mount(LibraryWorkspace,{target:document.body,props:{scope:'/notes',session:createLibrarySession(),entries:[entry('图片',true),entry('正文.md'),entry('cover.png')],indexedFiles:[{id:1,path:'/notes/正文.md',name:'正文.md'}],reading:false,revision:0,onbrowse:browse,onopen:vi.fn(),onmenu:vi.fn()}});
 const label=locale==='en'?'Filter by index status':'按索引状态筛选';
 expect(names()).toEqual(['图片','正文.md','cover.png']);
 expect(document.querySelector(`[aria-label="${label}"]`)?.textContent).toBe(locale==='en'?'All':'全部');
 await next(label);
 expect(names()).toEqual(['图片','正文.md']);
 expect(document.querySelector('.folder-count')?.textContent).toBe(locale==='en'?'1 folders · 1 files':'1 个文件夹 · 1 个文件');
 await next(label);
 expect(names()).toEqual(['图片','cover.png']);
 expect(document.querySelector('.simple-file-entry.unindexed .entry-name')?.textContent).toBe('cover.png');
 document.querySelector<HTMLButtonElement>('.simple-file-entry .simple-file-row')!.click();
 expect(browse).toHaveBeenCalledWith('/notes/图片');
 await next(label);
 expect(names()).toEqual(['图片','正文.md','cover.png']);
});
it('筛选无匹配文件时显示提示，切回全部后恢复列表',async()=>{
 app=mount(LibraryWorkspace,{target:document.body,props:{scope:'/notes',session:createLibrarySession(),entries:[entry('正文.md')],indexedFiles:[{id:1,path:'/notes/正文.md',name:'正文.md'}],reading:false,revision:0,onbrowse:vi.fn(),onopen:vi.fn(),onmenu:vi.fn()}});
 await next();await next();
 expect(names()).toEqual([]);expect(document.querySelector('.empty')?.textContent).toBe('没有符合条件的文件');
 expect(document.querySelector('[aria-label="返回上层"]')).not.toBeNull();
 await next();expect(names()).toEqual(['正文.md']);expect(document.querySelector('.empty')).toBeNull();
});

it('转换后的文档原文件显示为已索引并可直接打开',async()=>{
 const browse=vi.fn();
 app=mount(LibraryWorkspace,{target:document.body,props:{scope:'/notes',session:createLibrarySession(),entries:[entry('report.docx')],indexedFiles:[{id:1,path:'/notes/.sag-converted/report.docx.md',name:'report.docx.md'}],reading:false,revision:0,onbrowse:browse,onopen:vi.fn(),onmenu:vi.fn()}});
 expect(document.querySelector('.simple-file-entry.unindexed')).toBeNull();
 await next();
 expect(names()).toEqual(['report.docx']);
 document.querySelector<HTMLButtonElement>('.simple-file-entry .simple-file-row')!.click();
 expect(browse).toHaveBeenCalledWith('/notes/report.docx');
 expect(document.querySelector('[role=dialog]')).toBeNull();
});

it('shows selected folder conversion stage and waiting state persistently',async()=>{
 const details=vi.fn();app=mount(LibraryWorkspace,{target:document.body,props:{scope:'/notes',showIndexDetails:true,session:createLibrarySession(),entries:[entry('a.pdf')],roots:[{path:'/notes',name:'Notes',status:'pending',count:0,error:null}],indexTasks:[{path:'/other',stage:'converting',completed:18,total:20,files:['/other/old.pdf']}],reading:false,revision:0,onbrowse:vi.fn(),onopen:vi.fn(),onmenu:vi.fn(),onIndexDetails:details}});
 expect(document.querySelector('.folder-index-status')?.textContent).toContain('等待后台处理');expect(document.querySelector('.folder-index-status')?.textContent).toContain('其他文件夹');
 document.querySelector<HTMLButtonElement>('.folder-index-status button')!.click();expect(details).toHaveBeenCalled();
});
it('shows active conversion counts and filename without requiring a dialog',async()=>{
 app=mount(LibraryWorkspace,{target:document.body,props:{scope:'/notes',showIndexDetails:true,session:createLibrarySession(),entries:[entry('a.pdf')],roots:[{path:'/notes',name:'Notes',status:'indexing',count:0,error:null}],indexTasks:[{path:'/notes',stage:'converting',completed:2,total:4,files:['/notes/a.pdf']}],reading:false,revision:0,onbrowse:vi.fn(),onopen:vi.fn(),onmenu:vi.fn()}});
 expect(document.querySelector('.folder-index-status')?.textContent).toContain('正在检查文件转换');expect(document.querySelector('.folder-index-status')?.textContent).toContain('2 / 4');expect(document.querySelector('.folder-index-status')?.textContent).toContain('a.pdf');
 document.querySelector<HTMLButtonElement>('.simple-file-entry button')!.click();await tick();expect(document.querySelector('[role=dialog]')?.textContent).toContain('文件正在处理中');expect(document.querySelector('[role=dialog]')?.textContent).not.toContain('去设置');
});
