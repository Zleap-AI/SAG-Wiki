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
 expect(button('.file-layout button').getAttribute('aria-pressed')).toBe('true');
 button('.file-layout button:last-child').click();await tick();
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
 expect(menu).toHaveBeenCalledWith(expect.any(MouseEvent),'/a/readme.md',false,true);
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
});
