export function dropFolder(x:number,y:number,external:boolean){
 const element=document.elementFromPoint(x,y);
 const row=element?.closest<HTMLElement>('[data-drop-folder]');
 if(row)return row.dataset.dropFolder?row:null;
 if(external)return element?.closest<HTMLElement>('.folder-browser[data-import-folder]')??null;
 return null;
}

export function highlightFolder(previous:HTMLElement|null,next:HTMLElement|null){
 if(previous!==next){
  previous?.classList.remove('drop-target');
  next?.classList.add('drop-target');
 }
 return next;
}
