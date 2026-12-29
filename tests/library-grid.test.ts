// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import LibraryWorkspace from '../src/components/LibraryWorkspace.svelte';
import {createLibrarySession} from '../src/lib/explore';

const browse=vi.fn(),menu=vi.fn();
let app:ReturnType<typeof mount>;
function openFolder(scope:string,empty=false){
 const entries=[
  {name:'notes',path:scope+'/notes',directory:true,symlink:false},
  {name:'readme.md',path:scope+'/readme.md',directory:false,symlink:false},
 ];
 app=mount(LibraryWorkspace,{target:document.body,props:{
  scope,session:createLibrarySession(),entries:empty?[]:entries,reading:false,revision:0,
  indexedFiles:[{id:1,name:entries[1].name,path:entries[1].path}],
  onbrowse:browse,onmenu:menu,onopen:vi.fn(),
 }});
}
afterEach(async()=>{await unmount(app);localStorage.clear();vi.clearAllMocks()});
const button=(selector:string)=>document.querySelector<HTMLButtonElement>(selector)!;

it('shares the last chosen layout across folders, empty subfolders and the overview',async()=>{
 openFolder('/a');
 expect(button('.file-layout button:last-child').getAttribute('aria-pressed')).toBe('true');
 expect(document.querySelector('.file-grid > .library-parent:first-child .parent-icon .icon')).not.toBeNull();
 expect(document.querySelectorAll('.file-grid .simple-file-entry .tile-visual')).toHaveLength(2);
 await unmount(app);openFolder('/a/notes',true);
 expect(document.querySelector('.file-grid .library-parent')).not.toBeNull();
 expect(document.querySelector('.file-grid .simple-file-entry')).toBeNull();
 await unmount(app);openFolder('');
 expect(document.querySelector('.file-grid')).not.toBeNull();
 await unmount(app);openFolder('/b');
 expect(button('.file-layout button:last-child').getAttribute('aria-pressed')).toBe('true');
 button('.file-layout button').click();await tick();
 expect(document.querySelector('.library-parent .tile-visual')).toBeNull();
 await unmount(app);openFolder('/a');
 expect(document.querySelector('.file-grid')).toBeNull();
});
it('keeps navigation, menus and the index filter in grid view',async()=>{
 openFolder('/a');
 button('.file-layout button:last-child').click();await tick();
 button('.file-grid .simple-file-entry button').click();
 expect(browse).toHaveBeenCalledWith('/a/notes');
 const file=button('.file-grid .simple-file-entry:last-child button');
 file.click();
 expect(browse).toHaveBeenCalledWith('/a/readme.md');
 file.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true}));
 expect(menu).toHaveBeenCalledWith(expect.any(MouseEvent),'/a/readme.md',false,true,[expect.objectContaining({path:'/a/readme.md'})]);
 button('.library-file-filter').click();await tick();
 button('.library-file-filter').click();await tick();
 expect(document.querySelectorAll('.file-grid .simple-file-entry')).toHaveLength(1);
 button('.library-parent').click();
 expect(browse).toHaveBeenCalledWith('');
});
it('keeps the grid overview free of a parent tile',async()=>{
 openFolder('');
 button('.file-layout button:last-child').click();await tick();
 expect(document.querySelector('.file-grid > .simple-file-entry:first-child')).not.toBeNull();
 expect(document.querySelector('.library-parent')).toBeNull();
 expect(document.querySelector('.library-multiselect')).toBeNull();
});

it('多选模式下单击切换选择，列表和网格共用选区，退出后单击打开',async()=>{
 openFolder('/a');
 const toggle=button('.library-explore + button[aria-label="多选"]');
 const folder=()=>button('.simple-file-entry button');
 const file=()=>button('.simple-file-entry:last-child button');
 const count=()=>document.querySelector('.folder-count')?.textContent;
 expect(document.querySelector('.simple-file-list .ui-checkbox')).toBeNull();
 expect(document.querySelector('.select-all')).toBeNull();
 toggle.click();await tick();
 expect(toggle.getAttribute('aria-pressed')).toBe('true');
 expect(toggle.textContent).toBe('退出多选模式');
 expect(toggle.getAttribute('aria-label')).toBe('退出多选模式');
 expect(count()).toBe('已选 0 项');
 expect(document.querySelector('.library-parent .ui-checkbox')).toBeNull();
 expect(document.querySelectorAll('.file-grid .ui-checkbox[data-state=unchecked]')).toHaveLength(2);
 folder().querySelector<HTMLElement>('.ui-checkbox')!.click();file().click();await tick();
 expect(count()).toBe('已选 2 项');
 expect(document.querySelectorAll('.file-grid .ui-checkbox[data-state=checked] svg')).toHaveLength(2);
 file().dispatchEvent(new MouseEvent('contextmenu',{bubbles:true}));
 expect(menu.mock.calls[0][4].map((entry:{path:string})=>entry.path)).toEqual(['/a/notes','/a/readme.md']);
 const list=button('.file-layout button');
 list.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,button:0}));
 list.click();await tick();
 expect(document.querySelectorAll('.simple-file-entry.marked')).toHaveLength(2);
 folder().querySelector<HTMLElement>('.ui-checkbox')!.click();await tick();
 expect(count()).toBe('已选 1 项');
 expect(folder().querySelector('.ui-checkbox svg')).toBeNull();
 expect(file().querySelector('.ui-checkbox svg')).not.toBeNull();
 expect(folder().getAttribute('aria-pressed')).toBe('false');
 expect(file().getAttribute('aria-pressed')).toBe('true');
 expect(browse).not.toHaveBeenCalled();
 toggle.click();await tick();
 expect(document.querySelector('.marked')).toBeNull();
 expect(document.querySelector('.select-all')).toBeNull();
 expect(toggle.getAttribute('aria-label')).toBe('多选');
 expect(document.querySelector('.find-toggle')).not.toBeNull();
 expect(document.querySelector('.simple-file-list .ui-checkbox')).toBeNull();
 file().click();
 expect(browse).toHaveBeenCalledWith('/a/readme.md');
});

it('全选只包含筛选后的可选项，再次点击清空选区并保留多选模式',async()=>{
 const entries=['one.md','two.md','removed.md','adding.md','link.md','other.txt'].map(name=>({
  name,path:'/a/'+name,directory:false,symlink:name==='link.md',
 }));
 app=mount(LibraryWorkspace,{target:document.body,props:{
  scope:'/a',session:createLibrarySession(),entries,reading:false,revision:0,
  removedPaths:new Set(['/a/removed.md']),addingPaths:new Set(['/a/adding.md']),
  onbrowse:browse,onmenu:menu,onopen:vi.fn(),
 }});
 button('.find-toggle').click();await tick();
 const input=document.querySelector<HTMLInputElement>('.find-box')!;
 input.value='.md';input.dispatchEvent(new Event('input'));await tick();
 button('.library-multiselect').click();await tick();
 const action=button('.folder-search .select-all');
 const clickAll=async()=>{
  action.dispatchEvent(new PointerEvent('pointerdown',{button:0,bubbles:true}));
  await tick();action.click();await tick();
 };
 button('.simple-file-entry button').click();await tick();
 expect(action.textContent).toBe('全选');
 await clickAll();
 expect(Array.from(document.querySelectorAll('.marked .entry-name'),el=>el.textContent)).toEqual(['one.md','two.md']);
 expect(action.textContent).toBe('取消全选');
 await clickAll();
 expect(action.textContent).toBe('全选');
 expect(document.querySelector('.marked')).toBeNull();
 expect(button('.library-multiselect').getAttribute('aria-pressed')).toBe('true');
 input.value='missing';input.dispatchEvent(new Event('input'));await tick();
 expect(action.disabled).toBe(true);
 expect(browse).not.toHaveBeenCalled();
});

it('多选模式支持 Shift 连选，点击空白清空，Esc 退出',async()=>{
 openFolder('/a');
 const toggle=button('.library-multiselect');
 toggle.click();await tick();
 const folder=button('.simple-file-entry button');
 folder.click();
 button('.simple-file-entry:last-child button').dispatchEvent(new MouseEvent('click',{bubbles:true,shiftKey:true}));
 await tick();
 expect(document.querySelectorAll('.marked')).toHaveLength(2);
 document.querySelector('.folder-browser')!.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,button:0}));
 await tick();
 expect(document.querySelector('.marked')).toBeNull();
 folder.click();await tick();
 expect(browse).not.toHaveBeenCalled();
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}));await tick();
 expect(toggle.getAttribute('aria-pressed')).toBe('false');
 expect(document.querySelector('.marked')).toBeNull();
 folder.click();
 expect(browse).toHaveBeenCalledWith('/a/notes');
});

it.each([false,true])('大目录按可见行显示，保留全量筛选、排序和末尾文件操作，grid=%s',async grid=>{
 localStorage.setItem('sag.files.grid',grid?'1':'0');
 const entries=Array.from({length:15223},(_,i)=>({
  name:`${i}.md`,path:`/a/${i}.md`,directory:false,symlink:false,modified_ms:i,
 }));
 const last=entries.at(-1)!;
 app=mount(LibraryWorkspace,{target:document.body,props:{
  scope:'/a',session:createLibrarySession(),entries,reading:false,revision:0,
  indexedFiles:[{id:1,name:last.name,path:last.path}],onbrowse:browse,onmenu:menu,onopen:vi.fn(),
 }});
 await tick();
 const pane=document.querySelector<HTMLElement>('.library-files')!;
 const scroll=async(top:number)=>{pane.scrollTop=top;pane.dispatchEvent(new Event('scroll'));await tick()};
 expect(document.querySelector('.folder-count')?.textContent).toContain('15223');
 expect(document.querySelectorAll('.simple-file-entry').length).toBeLessThan(250);
 button('.library-multiselect').click();await tick();
 button('.select-all').click();await tick();
 expect(document.querySelector('.folder-count')?.textContent).toBe('已选 15223 项');
 expect(button('.select-all').textContent).toBe('取消全选');
 button('.library-multiselect').click();await tick();
 expect(document.querySelector('.simple-file-entry .entry-name')?.textContent).toBe('0.md');
 await scroll(5000);
 expect(button('.library-parent')).toBeNull();
 expect(document.querySelector('.simple-file-entry .entry-name')?.textContent).not.toBe('0.md');
 await scroll(3000000);
 const end=button('.simple-file-entry:last-child button');
 expect(end.querySelector('.entry-name')?.textContent).toBe(last.name);
 end.click();
 expect(browse).toHaveBeenCalledWith(last.path);
 end.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true}));
 expect(menu).toHaveBeenCalledWith(expect.any(MouseEvent),last.path,false,true,[last]);
 await scroll(0);
 expect(button('.library-parent')).toBeTruthy();
 button('.library-file-sort').click();await tick();
 expect(document.querySelector('.simple-file-entry .entry-name')?.textContent).toBe(last.name);
 button('.library-file-sort').click();await tick();
 button('.library-file-filter').click();await tick();
 expect(document.querySelectorAll('.simple-file-entry')).toHaveLength(1);
 expect(document.querySelector('.simple-file-entry .entry-name')?.textContent).toBe(last.name);
});

it('filters names only in the open directory and displays file properties in list view',async()=>{
 const entries=[
  {name:'Folder',path:'/a/Folder',directory:true,symlink:false},
  {name:'Report.md',path:'/a/Report.md',directory:false,symlink:false,size:1536,modified_ms:new Date(2026,2,12,9,30).getTime()},
 ];
 const onaction=vi.fn(),onpreview=vi.fn();
 app=mount(LibraryWorkspace,{target:document.body,props:{
  scope:'/a',session:createLibrarySession(),entries,reading:false,revision:0,onaction,onpreview,
  onbrowse:browse,onmenu:menu,onopen:vi.fn(),
 }});
 const key=async(key:string,options:KeyboardEventInit={})=>{
  document.activeElement!.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,cancelable:true,key,...options}));
  await tick();
 };
 button('.file-layout button').click();await tick();
 const details=document.querySelectorAll('.simple-file-entry .entry-details')[1];
 expect([...details.children].map(el=>el.textContent)).toEqual(['2026-03-12 09:30','1.5 KB','MD']);
 expect(document.querySelector('.find-box')).toBeNull();
 const count=document.querySelector('.folder-count')!.textContent;
 expect(document.querySelector('.file-tools .find-toggle')).toBeNull();
 button('.folder-search .find-toggle').click();await tick();
 await vi.waitFor(()=>expect(document.activeElement).toBe(document.querySelector('.folder-search .find-box')));
 expect(document.querySelector('.folder-count')).toBeNull();
 button('.find-close').click();await tick();
 expect(document.querySelector('.folder-count')?.textContent).toBe(count);
 await key('f',{metaKey:true});
 const input=document.querySelector<HTMLInputElement>('.find-box')!;
 expect(document.activeElement).toBe(input);
 input.value='rePORT';input.dispatchEvent(new Event('input',{bubbles:true}));await tick();
 expect(document.querySelectorAll('.simple-file-entry')).toHaveLength(1);
 await key('a',{ctrlKey:true});await key('Delete');
 expect(onaction).not.toHaveBeenCalled();
 await key('Escape');
 expect(document.querySelector('.folder-count')?.textContent).toBe(count);
 expect(document.querySelectorAll('.simple-file-entry')).toHaveLength(2);
 await key('ArrowDown');await key('ArrowDown');
 await key(' ');
 expect(onpreview).toHaveBeenCalledWith(entries[1],true);
 await key('F2');expect(onaction).toHaveBeenLastCalledWith('rename',[entries[1]]);
 await key('i',{ctrlKey:true});expect(onaction).toHaveBeenLastCalledWith('properties',[entries[1]]);
 await key('ArrowUp',{shiftKey:true});await key('c',{metaKey:true});
 expect(onaction).toHaveBeenLastCalledWith('copy',entries);
 await key('Escape');expect(document.querySelector('.marked')).toBeNull();
});

it.each([false,true])('粘贴中的文件按当前顺序排在文件夹后，保留滚动位置，grid=%s',async grid=>{
 localStorage.setItem('sag.files.grid',grid?'1':'0');
 const entry=(name:string,modified_ms:number,directory=false)=>({name,path:'/a/'+name,directory,modified_ms,symlink:false});
 const session=createLibrarySession();
 session.fileScroll=120;
 app=mount(LibraryWorkspace,{target:document.body,props:{
  scope:'/a',session,entries:[entry('tests',2,true),entry('a.md',10),entry('z.md',20)],
  pasteRows:[entry('Brief.md',5),entry('docs',1,true)],reading:false,revision:0,
  onbrowse:browse,onmenu:menu,onopen:vi.fn(),
 }});
 await tick();
 const names=()=>Array.from(document.querySelectorAll('.simple-file-entry .entry-name'),el=>el.textContent);
 expect(names()).toEqual(['docs','tests','a.md','Brief.md','z.md']);
 expect(document.querySelector('.folder-browser')!.scrollTop).toBe(120);
 button('.sort-direction').click();await tick();
 expect(names()).toEqual(['tests','docs','z.md','Brief.md','a.md']);
 button('.library-file-sort').click();await tick();
 expect(names()).toEqual(['tests','docs','z.md','a.md','Brief.md']);
 button('.sort-direction').click();await tick();
 expect(names()).toEqual(['docs','tests','Brief.md','a.md','z.md']);
});
