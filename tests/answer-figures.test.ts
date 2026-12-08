// @vitest-environment happy-dom
import {expect,it} from 'vitest';
import {renderAnswer} from '../src/lib/markdown';
import type {Candidate,FigureRef} from '../src/lib/types';

const figure=(id:string):FigureRef=>({id,path:`/library/.sag-figures/${id}.png`,caption:`图 ${id}`});
const base:Candidate={id:1,document_id:1,path:'/library/a.md',title:'a.md',heading:'',content:'原文',start_line:1,end_line:1,source_ranges:[[1,1]],source_spans:[],bm25:0,score:1,order:0,hash:'a'};
const evidence:Candidate[]=[
 {...base,figures:[figure('one'),figure('two')]},
 {...base,id:2,path:'/library/b.md',hash:'b',figures:[figure('three')]},
 {...base,id:3,path:'/library/c.md',hash:'c',figures:[figure('unused')]},
 {...base,id:4,hash:'a',figures:[figure('one'),figure('four')]},
];

it('lists the pictures of cited passages once, in citation order, with their source number',()=>{
 const result=renderAnswer('先看 [2]，再看 [1]，补充 [4]。',evidence);
 expect(result.figures.map(item=>[item.figure.id,item.number,item.index])).toEqual([['three',1,1],['one',2,0],['two',2,0],['four',2,3]]);
});

it('ignores passages the answer does not cite, code spans and unknown labels',()=>{
 expect(renderAnswer('没有引用。',evidence).figures).toEqual([]);
 const result=renderAnswer('`[3]` 和 [9] 以及 [1]。\n\n```text\n[2]\n```',evidence);
 expect(result.figures.map(item=>item.figure.id)).toEqual(['one','two']);
});

it('keeps figures of passages cited before and after a tool call',()=>{
 const first='先查。';
 const result=renderAnswer(first+'发现 [2]。再看 [1]。',evidence,[{id:'search',query:'查询',source_count:2,answer_offset:first.length}]);
 expect(result.figures.map(item=>item.figure.id)).toEqual(['three','one','two']);
});

it('has nothing to show for evidence without figures',()=>{
 const plain:Candidate[]=[{...base}];
 expect(renderAnswer('依据 [1]。',plain).figures).toEqual([]);
});
