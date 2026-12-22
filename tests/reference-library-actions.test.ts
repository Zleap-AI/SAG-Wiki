// @vitest-environment happy-dom
import {afterEach,describe,expect,it,vi} from 'vitest';
import {flushSync,mount,unmount} from 'svelte';
import ReferenceLibrary from '../src/components/ReferenceLibrary.svelte';

const apiMock=vi.fn();
vi.mock('../src/lib/api',()=>({api:(...args:unknown[])=>apiMock(...args)}));

type Call=[string,Record<string,unknown>?];
let calls:Call[]=[];
const reference={id:'ref1',type:'article',title:'A Study of Things',authors:['Alice Smith'],year:2024,venue:'Journal of Tests',doi:'10.1000/abc',tags:['nlp'],collections:['收件箱/方法']};
const collections=[
 {id:'inbox',name:'收件箱',parent:null,sort:0},
 {id:'methods',name:'方法',parent:'inbox',sort:1},
 {id:'empty',name:'空集合',parent:null,sort:2},
];
let notes=[{id:'n1',item_id:'ref1',title:'想法',content:'第一条笔记内容',created_at:1}];
let annotations=[{id:'a1',item_id:'ref1',page:2,rect:'1,2,3,4',text:'高亮片段',comment:'批注',color:'yellow',created_at:1}];

function setup(){
 calls=[];
 const actionDefaults:Record<string,unknown>={
  saved_searches:[],tags_info:[],auto_tag_rules:[],feeds:[],group_libraries:[],
  sync_config:{url:'',username:'',password:'',enabled:false,last_sync:0},
  csl_styles:[{id:'apa',label:'APA (author-date)'},{id:'numeric',label:'IEEE (numeric)'}],
  trash:[],
 };
 apiMock.mockImplementation(async (command:string,args?:Record<string,unknown>)=>{
  calls.push([command,args]);
  if(command==='reference_action'){const action=args?.action as {action?:string};return actionDefaults[action?.action??'']??null}
  switch(command){
   case 'attachments':return [];
   case 'relations':return [];
   case 'list_references':return [reference];
   case 'list_collections':return collections;
   case 'item_notes':return notes;
   case 'list_annotations':return annotations;
   case 'attach_item_note':{const n={id:'n2',item_id:'ref1',title:String(args?.title),content:String(args?.content),created_at:2};notes=[...notes,n];return n}
   case 'render_csl':return {style:args?.style,entries:['Smith, A. (2024). A Study of Things.']};
   case 'export_references':return {format:args?.format,text:'TY  - JOUR\nTI  - A Study of Things\nER  - '};
   default:return null;
  }
 });
 return mount(ReferenceLibrary,{target:document.body,props:{onClose:vi.fn()}});
}
function button(text:string){return [...document.querySelectorAll<HTMLButtonElement>('button')].find(b=>b.textContent?.trim()===text)!;}
let app:ReturnType<typeof mount>|undefined;
afterEach(async()=>{if(app)await unmount(app);app=undefined;document.body.innerHTML='';localStorage.clear();vi.clearAllMocks()});

async function settle(){for(let i=0;i<5;i++){await new Promise(r=>setTimeout(r,0));flushSync()}}

describe('文献库新能力',()=>{
 it('列出集合树（含空集合与嵌套）并能按路径筛选',async()=>{
  app=setup();await settle();
  const rows=[...document.querySelectorAll('.ref-collection-row')].map(r=>({text:r.querySelector('button')?.textContent?.trim(),pad:r.getAttribute('style')}));
  expect(rows.map(r=>r.text)).toEqual(['收件箱','方法','空集合']);
  expect(rows[1].pad).toContain('--depth: 1');
 });
 it('详情面板展示并新增条目笔记与 PDF 标注',async()=>{
  app=setup();await settle();
  button('详情').click();await settle();
  expect(document.querySelector('.ref-detail')?.textContent).toContain('第一条笔记内容');
  expect(document.querySelector('.ref-detail')?.textContent).toContain('高亮片段');
  const noteTitle=document.querySelector<HTMLInputElement>('input[placeholder="笔记标题"]')!;
  noteTitle.value='新笔记';noteTitle.dispatchEvent(new Event('input',{bubbles:true}));
  const noteContent=document.querySelector<HTMLTextAreaElement>('textarea[placeholder="笔记内容"]')!;
  noteContent.value='正文内容';noteContent.dispatchEvent(new Event('input',{bubbles:true}));
  await settle();
  button('添加笔记').click();await settle();
  const attach=calls.find(c=>c[0]==='attach_item_note');
  expect(attach?.[1]).toMatchObject({itemId:'ref1',title:'新笔记',content:'正文内容'});
  expect(document.querySelector('.ref-detail')?.textContent).toContain('正文内容');
 });
 it('渲染 CSL 参考文献并导出所选格式',async()=>{
  app=setup();await settle();
  button('生成参考文献').click();await settle();
  expect(calls.find(c=>c[0]==='render_csl')?.[1]).toEqual({ids:['ref1'],style:'apa'});
  expect(document.querySelector('.ref-citation-list')?.textContent).toContain('Smith, A. (2024)');
  const select=document.querySelector<HTMLSelectElement>('select[aria-label="导出格式"]')!;
  expect([...select.options].map(o=>o.value)).toEqual(['biblatex','zotero','endnote','ris']);
  button('导出所选格式').click();await settle();
  expect(calls.find(c=>c[0]==='export_references')?.[1]).toEqual({format:'biblatex',ids:['ref1']});
 });
});
