// @vitest-environment happy-dom
import {expect,it} from 'vitest';
import {appendExcerpt,changeExcerpt,editorMarkdown,entriesOf,excerptRanges,formatExcerptBody,insertSource,localizeDraft,manual,nextId,passage,searchPassage,selectedPassage} from '../src/lib/excerpts';
import {splitFrontmatter} from '../src/lib/markdown-source';

const source={path:'/kb/a/report.md',body:'---\ntags: [项目]\n---\n\n标题\n\n甲：重复文字。\n乙：重复文字。\n\n知识**管理**方法。',hash:'hash'};
const file={id:0,path:'/kb/clippings/摘录 - report.md',body:'',name:'摘录 - report.md',hash:''};
const visible='标题甲：重复文字。乙：重复文字。知识管理方法。';
const selected=selectedPassage(source,visible,visible.lastIndexOf('重复文字'),4,'重复文字');

it('preserves source bytes, repeated passages and placement after preceding edits',()=>{
 expect(selected.start_byte).toBe(new TextEncoder().encode(source.body.slice(0,source.body.lastIndexOf('重复文字'))).length);
 expect(selected.start_line).toBe(8);
 const first=appendExcerpt(file,selected);
 const moved='新段落'+visible;
 expect(excerptRanges(moved,entriesOf(first.body))[0].from).toBe(moved.lastIndexOf('重复文字'));
 const rich=selectedPassage(source,visible,visible.indexOf('知识'),6,'知识管理方法');
 expect(rich.text).toBe('知识**管理**方法');
 expect(rich.quote).toBe('知识管理方法');
});
it('appends multiple excerpts, preserves handwritten notes and removes only the chosen passage',()=>{
 const first=appendExcerpt(file,selected);
 const thought=changeExcerpt(first.body,first.entry,'重要数据');
 const second=appendExcerpt({...file,body:thought+'\n手写内容\n'},passage(source,0,2,'--'));
 expect(entriesOf(second.body)).toHaveLength(2);
 expect(manual(second.body).excerpt_of).toBe('../a/report.md');
 const text=splitFrontmatter(second.body).body;
 expect(text).toContain('> 重复文字 [1]\n\n重要数据\n\n'+first.entry.created.slice(0,16).replace('T',' '));
 expect(text).toMatch(/> -- \[2\]\n\n\d{4}-\d\d-\d\d \d\d:\d\d\n$/);
 expect(text).not.toMatch(/查看原文|我的想法|View source|My thoughts/);
 const after=changeExcerpt(second.body,entriesOf(second.body)[0],null);
 expect(entriesOf(after).map(s=>[s.id,s.quote])).toEqual([[1,'--']]);
 expect(after).toContain('> -- [1]');
 expect(changeExcerpt(after,entriesOf(after)[0],'保留第二条')).toContain('> -- [1]\n\n保留第二条');
 expect(after).not.toContain('重要数据');
 expect(after).toContain('手写内容');
 expect(()=>changeExcerpt(second.body.replace('> 重复文字','> edited'),first.entry,null)).toThrow('手动修改');
});
it('keeps existing YAML, avoids bracket conflicts, and resolves unsaved drafts on first save',()=>{
 const original='---\ntags:\n  - personal\n---\n已有编号 [1]';
 const ref={...selected,id:nextId(original)};
 expect(ref.id).toBe(2);
 const out=insertSource(original,'/kb/tmp/.draft-1',ref);
 expect(out).toContain('tags:\n  - personal\n');
 expect(manual(localizeDraft(out,'/kb/test/doc.md')).sources[0].path).toBe('../a/report.md');
 const {prefix,body}=splitFrontmatter(out);
 expect(editorMarkdown(prefix,body,'/kb/test/doc.md',[])).toBe(original);
 expect(editorMarkdown(prefix,body+' [2]','/kb/tmp/.draft-1',[ref])).toBe(out+' [2]');
});
it('retains previous question sources and their numbering',()=>{
 const md='---\nsag_note: 1\nquestion: "why"\nsources:\n  - id: 7\n---\n\n[7]';
 const next=insertSource(md,'/kb/report.md',{...selected,id:nextId(md)});
 expect(manual(next).sources[0].id).toBe(8);
 expect(next).toContain('question: "why"\nsources:\n  - id: 7');
});
it('uses a portable relative path for converted material on Windows',()=>{
 const saved=appendExcerpt({...file,path:'C:\\lib\\clippings\\Excerpts - Report.md'},
  {...selected,path:'C:\\lib\\converted\\doc.md',display_path:'C:\\lib\\reports\\Report.pdf'});
 expect(manual(saved.body).excerpt_of).toBe('../reports/Report.pdf');
 expect(manual(saved.body).sources[0].path).toBe('../converted/doc.md');
});

it.each([true,false])('displays old excerpts without labels and keeps manual edits intact (English %s)',english=>{
 const entry={...selected,id:1,created:'2026-12-22T03:06:45.123',thought:'补充',english};
 const text='> 重复文字\n\n**'+(english?'My thoughts':'我的想法')+'**\n\n补充\n\n'+(english?'View source':'查看原文')+' [1] · 2026-12-22\n';
 const body=insertSource(text,file.path,entry);
 expect(formatExcerptBody(text,entriesOf(body))).toBe('> 重复文字 [1]\n\n补充\n\n2026-12-22 03:06\n');
 const edited=text.replace('补充','手写');
 expect(formatExcerptBody(edited,[entry])).toBe(edited);
 expect(changeExcerpt(body,entry,'新想法')).toContain('> 重复文字 [1]\n\n新想法\n\n2026-12-22 03:06');
 expect(changeExcerpt(body,entry,null)).not.toContain('重复文字');
});
it('puts the source number after the last line and keeps the original time after editing',()=>{
 const {body,entry}=appendExcerpt(file,{...selected,quote:'第一段\n\n第二段'});
 const updated=changeExcerpt(body,entry,'修改');
 expect(updated).toContain('> 第一段\n> \n> 第二段 [1]\n\n修改\n\n'+entry.created.slice(0,16).replace('T',' '));
 expect(changeExcerpt(updated,entriesOf(updated)[0],'')).toBe(body);
});
it('reads search hits using byte spans and legacy one-based line ranges',()=>{
 const doc={...source,body:'😀\n标题\n原文'};
 const hit={source_ranges:[[2,2]],source_spans:[{start_byte:12,end_byte:18}]} as import('../src/lib/types').Candidate;
 expect(searchPassage(doc,hit).text).toBe('原文');
 expect(searchPassage(doc,{...hit,source_spans:[]}).text).toBe('标题');
});
