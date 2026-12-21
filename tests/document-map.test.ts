// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import RichEditor from '../src/components/RichEditor.svelte';

let app:ReturnType<typeof mount>;
const get=(selector:string)=>document.querySelector<HTMLElement>(selector)!;
const click=async(selector:string)=>{get(selector).click();await tick()};
const section=(name:string)=>'.node-label[title="'+name+'"]';
const key=async(target:HTMLElement,key:string)=>{target.dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true}));await tick()};
async function start(body:string,editable=true){
 const change=vi.fn();
 app=mount(RichEditor,{target:document.body,props:{body,editable,path:'/notes/release.md',onChange:change}});
 await vi.waitFor(()=>expect(get('.outline-toggle')).toBeTruthy());
 await click('.outline-toggle');
 await click('.outline-map');
 return change
}
afterEach(async()=>{await unmount(app);document.body.innerHTML=''});
async function heading(title:string){
 const field=get('.map-title .ProseMirror');
 field.firstChild!.textContent=title;
 await tick();
 await key(field,'Enter')
}
it('previews just one nonempty section, skips code headings and keeps view mode read only',async()=>{
 const change=await start('# Root\n\n## First\n\nBody A\n\n## Second\n\nBody B\n\n```md\n# not a heading\n```\n\n## Empty',false);
 expect(document.querySelectorAll('.node-label')).toHaveLength(4);
 expect(document.querySelector('.node-label svg')).toBeNull();
 await click(section('First'));
 expect(get('.body-content')).toBeNull();
 await click('.preview-body');
 expect(get('.body-content').textContent).toBe('Body A');
 await click(section('Second'));
 expect(get('.body-content')).toBeNull();
 await click('.preview-body');
 expect(document.querySelectorAll('.body-content')).toHaveLength(1);
 expect(get('.body-content').textContent).toContain('Body B');
 await click(section('Empty'));
 expect(get('.preview-body')).toBeNull();
 expect(get('.body-content')).toBeNull();
 expect(get('.map-actions')).toBeNull();
 expect(get('.quick-child')).toBeNull();
 expect(change).not.toHaveBeenCalled()
});
it('places drafts at their actual depth and cancels without changing the document',async()=>{
 const change=await start('# Root\n\n## One\n\n### A\n\nBody\n\n## Two');
 await click(section('One'));
 await click('.map-actions [aria-label="同级节点"]');
 expect(get('.chosen').dataset.depth).toBe('1');
 await key(get('.map-title .ProseMirror'),'Escape');
 expect(change).not.toHaveBeenCalled();
 await click('.quick-child');
 expect(get('.chosen').dataset.depth).toBe('2');
 await heading('B');
 expect(change.mock.lastCall![0]).toMatch(/Body\s+### B\s+## Two/);
 await key(get('.document-map'),'Enter');
 await heading('C');
 expect(change.mock.lastCall![0]).toMatch(/### B\s+### C\s+## Two/);
 await key(get('.document-map'),'Backspace');
 expect(change.mock.lastCall![0]).not.toContain('### C');
 await click('.map-top [aria-label="撤销"]');
 expect(change.mock.lastCall![0]).toContain('### C')
});
it('confirms deletion of a whole branch, including folded descendants, then restores it',async()=>{
 const change=await start('# Root\n\n## First\n\n### A\n\nBody\n\n## Next');
 await click('.branch-toggle');
 await click('.remove');
 expect(get('dialog[open]').textContent).toContain('First');
 await click('.map-confirm button:first-child');
 expect(change).not.toHaveBeenCalled();
 await click('.remove');
 await click('.map-confirm button:last-child');
 expect(change.mock.lastCall![0].trim()).toBe('# Root\n\n## Next');
 await click('.map-top [aria-label="撤销"]');
 expect(get(section('A'))).toBeTruthy()
});
it('edits a section in place without losing formatted content, subheadings or frontmatter',async()=>{
 const change=await start('---\ntags: [test]\n---\n# Guide\n\n## First\n\nBefore **bold** and [link](https://example.org)\n\n- Item\n\n![Photo](photo.png)\n\n| A | B |\n| --- | --- |\n| a | b |\n\n### Nested\n\nKeep\n\n## Last');
 await click(section('First'));
 await click('.map-actions [aria-label="编辑正文"]');
 expect(get('dialog .body-content').textContent).not.toContain('Nested');
 expect(get('dialog .body-content table')).toBeTruthy();
 const text=get('dialog .ProseMirror p').firstChild!;
 text.textContent='Changed ';
 await vi.waitFor(()=>expect(get('dialog .ProseMirror p').textContent).toContain('Changed'));
 await click('.body-actions .primary');
 const result=change.mock.lastCall![0];
 for(const part of ['tags: [test]','Changed **bold**','[link](https://example.org)','- Item','photo.png','### Nested','Keep','## Last'])expect(result).toContain(part);
 expect(result).toMatch(/\|\s*a\s*\|\s*b\s*\|/);
 expect(get('.document-map')).toBeTruthy();
 await click('.map-top [aria-label="撤销"]');
 expect(change.mock.lastCall![0]).toContain('Before **bold**')
});
it('can cancel, then add content to an empty parent before its first child',async()=>{
 const change=await start('# Root\n\n## One\n\n### A\n\nBody\n\n## Two');
 await click(section('One'));
 await click('.map-actions [aria-label="添加正文"]');
 await click('.body-actions button:first-child');
 expect(change).not.toHaveBeenCalled();
 await click('.map-actions [aria-label="添加正文"]');
 get('dialog .ProseMirror p').textContent='Introduction';
 await tick();
 await click('.body-actions .primary');
 expect(change.mock.lastCall![0]).toMatch(/## One\s+Introduction\s+### A\s+Body/);
});
it('updates a duplicate heading by position and edits its own content only',async()=>{
 const change=await start('# Guide\n\n## Same\n\nKeep\n\n## Same\n\nReplace');
 const duplicates=document.querySelectorAll<HTMLButtonElement>(section('Same'));
 duplicates[1].click();await tick();
 await click('.map-actions [aria-label="修改标题"]');
 await heading('Second');
 expect(change.mock.lastCall![0]).toMatch(/## Same\s+Keep\s+## Second\s+Replace/);
 expect(get('.body-content')).toBeNull();
 await click('.preview-body');
 await click('aside [aria-label="编辑正文"]');
 const paragraph=get('dialog .ProseMirror p');
 paragraph.textContent='Updated';
 await tick();
 await click('.body-actions .primary');
 expect(change.mock.lastCall![0]).toMatch(/## Same\s+Keep\s+## Second\s+Updated/);
 expect(get('.body-content')).toBeNull();
 await click('.preview-body');
 expect(get('.body-content').textContent).toBe('Updated');
 await click('aside [aria-label="编辑正文"]');
 get('dialog .ProseMirror p').textContent='Discard';
 await tick();
 await click('.body-actions button:first-child');
 expect(get('.body-content').textContent).toBe('Updated');
 expect(change).toHaveBeenCalledTimes(2)
});
it('keeps a synthetic root separate from the document and enforces the heading depth limit',async()=>{
 const change=await start('Intro\n\n## A\n\n###### Deep\n\nBody\n\n## B');
 await click(section('release'));
 expect(get('.map-actions [aria-label="删除节点"]').hasAttribute('disabled')).toBe(true);
 await click(section('Deep'));
 expect(get('.quick-child')).toBeNull();
 expect(get('.map-actions [aria-label="子节点"]').hasAttribute('disabled')).toBe(true);
 await click(section('A'));
 await click('.quick-child');
 await heading('Added');
 expect(change.mock.lastCall![0]).toMatch(/Intro\s+## A\s+###### Deep\s+Body\s+###### Added\s+## B/)
});

it('shows parent content only on request and leaves selection intact when closed',async()=>{
 const change=await start('# Root\n\n## Parent\n\nIntro\n\n### Child\n\nDetails');
 await click(section('Parent'));
 expect(get('.body-content')).toBeNull();
 await click('.preview-body');
 expect(get('.body-content').textContent).toBe('Intro');
 await click('.preview-body');
 expect(get('.body-content')).toBeNull();
 await click('.preview-body');
 await click('.body-controls [aria-label="关闭"]');
 expect(get('.body-content')).toBeNull();
 expect(get('.chosen .preview-body').getAttribute('aria-expanded')).toBe('false');
 expect(change).not.toHaveBeenCalled()
});

it('preserves rich headings, image paths and manual citations on rename and undo',async()=>{
 const source={id:1,path:'a.md',hash:'abc',text:'source',start_byte:0,end_byte:6,start_line:1,end_line:1,quote:'source',before:'',after:''};
 const manual=JSON.stringify({standalone:true,sources:[source]});
 const change=await start('---\nsag_note: 1\nsag_manual: '+manual+'\n---\n\n# Guide\n\n## **Old** [site](https://example.org) ![photo](media/a.png)[1]\n\nText');
 await click('.node-label[title^="Old"]');
 await click('.map-actions [aria-label="修改标题"]');
 get('.map-title strong').firstChild!.textContent='New';
 await tick();
 await key(get('.map-title .ProseMirror'),'Enter');
 const saved=change.mock.lastCall![0];
 expect(saved).toContain('## **New** [site](https://example.org) ![photo](media/a.png)[1]');
 expect(saved).toContain(manual);
 await click('.map-top [aria-label="撤销"]');
 expect(change.mock.lastCall![0]).toContain('## **Old**')
});
it('formats a heading and keeps document shortcuts out of the body editor',async()=>{
 const change=await start('# Root\n\n## One\n\nText');
 await click(section('One'));
 await click('.map-actions [aria-label="修改标题"]');
 await click('.map-format [aria-label="加粗"]');
 await key(get('.map-title .ProseMirror'),'Enter');
 expect(change.mock.lastCall![0]).toContain('## **One**');
 await click('.map-actions [aria-label="编辑正文"]');
 for(const key of ['k','n']){
  const event=new KeyboardEvent('keydown',{key,metaKey:true,bubbles:true,cancelable:true});
  get('.writing .ProseMirror').dispatchEvent(event);
  expect(event.defaultPrevented).toBe(true)
 }
 await click('.map-format [aria-label="无序列表"]');
 await click('.body-actions .primary');
 expect(change.mock.lastCall![0]).toContain('- Text')
});
it.each([['# Root','Root','###'],['Intro','release','##']])('keeps skipped heading levels under %s',async(prefix,root,level)=>{
 const change=await start(prefix+'\n\n'+level+' A\n\nBody');
 await click(section(root));
 await click('.quick-child');
 await heading('B');
 expect(change.mock.lastCall![0].trim().endsWith(level+' B')).toBe(true)
});
it('keeps headings in quotes in the section body, out of both navigation views',async()=>{
 await start('# Root\n\n> ## Quoted\n\n## Real');
 for(const selector of ['.outline-heading','.node-label'])
  expect(Array.from(document.querySelectorAll<HTMLElement>(selector),el=>el.title)).toEqual(['Root','Real']);
 await click(section('Root'));
 await click('.preview-body');
 expect(get('.body-content blockquote').textContent).toContain('Quoted')
});
