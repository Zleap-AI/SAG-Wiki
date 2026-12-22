import {describe,it,expect} from 'vitest';
import {buildBatchAction,buildAdvancedQuery,annotationFromSelection,selectPageRange,renderNoteMarkdown,relatedLabel,syncSummary,tagColorStyle} from '../src/lib/reference-features';

describe('文献库扩展能力',()=>{
 it('批量操作请求',()=>{
  const ids=['a','b'];
  expect(buildBatchAction('delete',ids)).toEqual({action:'batch_delete',ids:['a','b']});
  expect(buildBatchAction('restore',ids).action).toBe('batch_restore');
  expect(buildBatchAction('purge',ids).action).toBe('batch_purge');
 });
 it('高级搜索条件构建',()=>{
  const q=buildAdvancedQuery({text:' graph ',title:'GNN',author:'Smith',yearFrom:'2020',yearTo:'x',kind:'article',tag:'nlp',collection:'Lab',doi:'10.1',hasAttachment:true});
  expect(q).toEqual({text:'graph',title:'GNN',author:'Smith',year_from:2020,year_to:null,kind:'article',tag:'nlp',collection:'Lab',doi:'10.1',has_attachment:true,include_trash:false});
 });
 it('阅读器选区转标注与分页',()=>{
  expect(annotationFromSelection({item_id:'r1',page:3,text:'片段',color:'green'})).toEqual({item_id:'r1',page:3,rect:'selection',text:'片段',comment:'',color:'green'});
  expect(selectPageRange([3,1,3,0,-1])).toEqual([1,3]);
 });
 it('笔记 Markdown 预览安全转义',()=>{
  const html=renderNoteMarkdown('# 标题\n- **重点** <script>alert(1)</script>\n\n普通');
  expect(html).toContain('<h2>标题</h2>');
  expect(html).toContain('<li><strong>重点</strong> &lt;script&gt;alert(1)&lt;/script&gt;</li>');
  expect(html).not.toContain('<script>');
  expect(html).toContain('<p>普通</p>');
 });
 it('关联条目/同步/标签颜色显示助手',()=>{
  expect(relatedLabel('r2',[{id:'r1',title:'A'},{id:'r2',title:'B'}])).toBe('B');
  expect(relatedLabel('x',[])).toBe('x');
  expect(syncSummary({url:' ',last_sync:0})).toBe('未配置 WebDAV');
  expect(syncSummary({url:'https://dav.x/refs',last_sync:1})).toBe('https://dav.x/refs');
  expect(tagColorStyle('#4b86c5')).toBe('#4b86c5');
  expect(tagColorStyle('red;evil')).toBe('var(--color-muted)');
 });
});
