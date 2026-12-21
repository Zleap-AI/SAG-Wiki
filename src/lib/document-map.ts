import type {Node as DocNode} from '@tiptap/pm/model';

export interface Section {
 heading?:DocNode;
 pos:number;
 level:number;
 title:string;
 from:number;
 to:number;
 end:number;
 hasBody:boolean;
 children:Section[];
}
export const draftPosition=-2;
export type NewHeading={at:number;level:number;title:string};

// The body stops at the next heading. The whole section includes its descendants.
export function sections(doc:DocNode,name:string,draft?:NewHeading){
 const end=doc.content.size;
 const root:Section={pos:-1,level:0,title:name,from:0,to:0,end,hasBody:false,children:[]};
 const stack=[root];
 function heading(pos:number,level:number,title:string,from:number,start=pos,block?:DocNode){
  while(stack.length>1&&stack.at(-1)!.level>=level)stack.pop()!.end=start;
  const section:Section={heading:block,pos,level,title,from,to:from,end,hasBody:false,children:[]};
  stack.at(-1)!.children.push(section);
  stack.push(section);
 }
 function insertDraft({level,title,at}:NewHeading){
  heading(draftPosition,level,title,at,at);
 }
 doc.forEach((block,pos)=>{
  if(draft?.at===pos)insertDraft(draft);
  if(block.type.name==='heading'){
   heading(pos,block.attrs.level,block.textContent,pos+block.nodeSize,pos,block);
  }else{
   const section=stack.at(-1)!;
   section.to=pos+block.nodeSize;
   if(block.type.name!=='paragraph'||block.content.size)section.hasBody=true;
  }
 });
 if(draft?.at===end)insertDraft(draft);
 return root.children.length===1&&root.children[0].level===1?root.children[0]:root;
}

export type MapNode=Section&{
 x:number;y:number;width:number;height:number;depth:number;branch:number;
 parent?:MapNode;
};

export function layout(root:Section,collapsed:Set<number>,compact:boolean){
 const nodes:MapNode[]=[];
 let width=0;
 function visit(section:Section,depth:number,branch:number,top:number,parent?:MapNode):number{
  const scale=Math.min(3,depth);
  const unit=[20,16,15,14][scale];
  const textWidth=Array.from(section.title).reduce((w,c)=>w+(c.charCodeAt(0)>255?1:.59)*unit,0);
  const x=parent?parent.x+parent.width+(compact?[89,86,86]:[128,110,94])[scale-1]:0;
  const node:MapNode={...section,depth,branch,parent,x,y:0,
   width:Math.min(245,Math.max([178,138,124,118][scale],Math.ceil(textWidth)+(section.hasBody?46:36))),
   height:[58,44,36,33][scale]};
  nodes.push(node);
  width=Math.max(width,x+node.width);
  let size=0;
  if(!collapsed.has(node.pos)){
   section.children.forEach((child,i)=>{
    if(i)size+=depth===0?28:depth===1?5:0;
    size+=visit(child,depth+1,depth?branch:i%4,top+size,node);
   });
  }
  size=Math.max(47,size);
  node.y=top+size/2;
  return size;
 }
 const height=visit(root,0,1,0);
 return {nodes,width,height};
}
