// @vitest-environment happy-dom
import {afterEach,expect,it} from 'vitest';
import {Editor} from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import {Markdown} from '@tiptap/markdown';
import {closeHistory} from '@tiptap/pm/history';
import {activeReferences,loadReferences,referenceExtension,referenceNode,referenceStatuses} from '../src/lib/editor-references';
import {manual,editorMarkdown,passage} from '../src/lib/excerpts';
import {splitFrontmatter} from '../src/lib/markdown-source';

const file='/kb/notes/result.md';
const first=passage({body:'alpha\nbeta',path:'/kb/a/doc.md',hash:'aa'},0,5,'alpha');
const second=passage({body:'alpha\nbeta',path:'/kb/a/doc.md',hash:'aa'},6,10,'beta');
const third=passage({body:'third',path:'/kb/b/doc.md',hash:'bb'},0,5,'third');
const editors:Editor[]=[];
afterEach(()=>{for(const e of editors.splice(0))e.destroy()});
function open(md:string,reserved:number[]=[]){
 const {body,prefix}=splitFrontmatter(md);
 const e=new Editor({extensions:[StarterKit,Markdown,referenceExtension(new Set(reserved))],content:body,contentType:'markdown'});
 editors.push(e);
 loadReferences(e,file,manual(md).sources);
 const live=()=>activeReferences(e.state.doc);
 const save=()=>editorMarkdown(prefix,e.getMarkdown(),file,live());
 const buttons=()=>Array.from(e.view.dom.querySelectorAll('button'),b=>b.textContent);
 const remove=(index:number)=>{
  const positions:number[]=[];
  e.state.doc.descendants((n,pos)=>{if(n.type.name==='sagReference')positions.push(pos)});
  e.view.dispatch(closeHistory(e.state.tr).delete(positions[index],positions[index]+1));
 };
 return {e,live,save,buttons,remove};
}
it('reuses 1 after clearing, including after a saved note is reopened',()=>{
 const a=open('Start');
 a.e.commands.insertContentAt('Start'.length+1,referenceNode(first));
 expect(a.buttons()).toEqual(['[1]']);
 const b=open(a.save());
 expect(b.live()[0]).toEqual({...first,id:1});
 b.remove(0);
 expect(b.save()).toBe('Start');
 b.e.commands.insertContent(referenceNode(third));
 expect(b.buttons()).toEqual(['[1]']);
 expect(manual(b.save()).sources.map(s=>[s.id,s.path,s.text])).toEqual([[1,'../b/doc.md','third']]);
});
it('preserves the source through insert before, middle removal, undo, redo and reload',()=>{
 const a=open('Start');
 a.e.commands.insertContent([referenceNode(first),referenceNode(second)]);
 a.e.commands.insertContentAt(1,referenceNode(third));
 expect(a.buttons()).toEqual(['[1]','[2]','[3]']);
 expect(a.live().map(s=>s.text)).toEqual(['third','alpha','beta']);
 const stale=a.live().map(source=>({source,state:'moved' as const,current_text:'now '+source.text}));
 a.remove(1);
 expect(a.buttons()).toEqual(['[1]','[2]']);
 expect(referenceStatuses(a.live(),stale).map(s=>[s.source.id,s.current_text])).toEqual([[1,'now third'],[2,'now beta']]);
 expect(a.e.commands.undo()).toBe(true);
 expect(a.live().map(s=>s.text)).toEqual(['third','alpha','beta']);
 expect(a.e.commands.redo()).toBe(true);
 const restored=open(a.save());
 expect(restored.buttons()).toEqual(['[1]','[2]']);
 expect(restored.live()).toEqual([{...third,id:1},{...second,id:2}]);
});
it('keeps a repeated source until the last occurrence is removed and skips ordinary numbers',()=>{
 const a=open('Unrelated [1].');
 const repeat=referenceNode(first);
 a.e.commands.insertContent([repeat,referenceNode(second),repeat]);
 expect(a.buttons()).toEqual(['[2]','[3]','[2]']);
 const b=open(a.save());
 expect(b.buttons()).toEqual(a.buttons());
 b.remove(0);
 expect(b.live().map(s=>[s.id,s.text])).toEqual([[2,'beta'],[3,'alpha']]);
 b.remove(1);
 expect(manual(b.save()).sources.map(s=>s.text)).toEqual(['beta']);
 expect(b.e.getText()).toContain('Unrelated [1].');
});
it.each([':解释','(补充说明)',': https://example.org'])('preserves a citation followed by %s across two saves',suffix=>{
 const a=open('');
 a.e.commands.insertContent([referenceNode(first),{type:'text',text:suffix}]);
 const b=open(a.save());
 expect(b.buttons()).toEqual(['[1]']);
 expect(b.e.getText()).toBe('[1]'+suffix);
 b.e.commands.insertContentAt(1,'测试');
 const c=open(b.save());
 expect(c.live()).toEqual([{...first,id:1}]);
 expect(c.e.getText()).toBe('测试[1]'+suffix);
});
it('recovers a legacy citation before a colon without changing actual links',()=>{
 const a=open(editorMarkdown('','测试[1]:解释 [1](https://example.org)',file,[{...first,id:1}]));
 expect(a.buttons()).toEqual(['[1]']);
 expect(a.e.view.dom.querySelector('a')?.getAttribute('href')).toBe('https://example.org');
});
it('uses one number for separate insertions of the same passage, keeping file and other ranges distinct',()=>{
 const a=open('');
 a.e.commands.insertContent([referenceNode(first),referenceNode(second),referenceNode({...first}),referenceNode({...first,file:true})]);
 expect(a.buttons()).toEqual(['[1]','[2]','[1]','[3]']);
 const b=open(a.save());
 b.remove(0);
 expect(b.live().map(s=>[s.text,!!s.file])).toEqual([['beta',false],['alpha',false],['alpha',true]]);
 b.remove(1);
 expect(open(b.save()).live().map(s=>[s.text,!!s.file])).toEqual([['beta',false],['alpha',true]]);
});
it('moves a cut reference and keeps the source after its old number is reused',()=>{
 const a=open('');
 a.e.commands.insertContent([referenceNode(first),referenceNode(second),referenceNode(third)]);
 const slice=a.e.state.doc.slice(1,2);
 const clip=a.e.view.serializeForClipboard(slice);
 a.remove(0);
 a.e.commands.setTextSelection(a.e.state.doc.content.size-1);
 a.e.view.pasteHTML(clip.dom.innerHTML);
 expect(a.live().map(s=>[s.id,s.text])).toEqual([[1,'beta'],[2,'third'],[3,'alpha']]);
 expect(open(a.save()).live()).toEqual(a.live());
});
it('clears a whole reference on backspace without leaving stale digits or metadata',()=>{
 const a=open('Before');
 a.e.commands.setTextSelection(a.e.state.doc.content.size-1);
 a.e.commands.insertContent(referenceNode(first));
 const event=new KeyboardEvent('keydown',{key:'Backspace',bubbles:true,cancelable:true});
 Object.defineProperty(event,'keyCode',{value:8});
 a.e.view.dispatchEvent(event);
 expect(a.save()).toBe('Before');
});
it('keeps two-digit numbers and paths paired after removing the first of twelve',()=>{
 const a=open('');
 a.e.commands.insertContent(Array.from({length:12},(_,i)=>referenceNode({...first,path:'/kb/'+i+'/same.md'})));
 a.remove(0);
 expect(open(a.save()).live().map(s=>[s.id,s.path])).toEqual(Array.from({length:11},(_,i)=>[i+1,'/kb/'+(i+1)+'/same.md']));
});
it('preserves existing source ids in answer notes, code and links',()=>{
 const md='---\nsag_note: 1\nquestion: "test"\nsources:\n  - id: 1\n---\n\n[1] `[2]` [2](https://example.org)';
 const a=open(md,[1]);
 a.e.commands.insertContent(referenceNode(second));
 expect(a.buttons()).toEqual(['[2]']);
 const b=open(a.save(),[1]);
 expect(b.live()).toEqual([{...second,id:2}]);
 expect(b.buttons()).toEqual(['[2]']);
 b.remove(0);
 expect(b.save()).toContain('sources:\n  - id: 1');
 expect(b.save()).not.toContain('sag_manual');
});
