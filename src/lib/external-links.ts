export function externalLinkClick(event:MouseEvent):void{
 if(event.defaultPrevented)return;
 const link=(event.target as Element).closest<HTMLAnchorElement>('a[href]');
 if(!link||link.getAttribute('href')!.startsWith('#')||!/^(https?:|mailto:)/i.test(link.href))return;
 event.preventDefault();
 window.dispatchEvent(new CustomEvent('open-external-link',{detail:link.href}));
}

export function isShareLink(value:string):boolean{
 return /^https:\/\/sag\.wiki\/share\/[A-Za-z0-9_-]{22}#[A-Za-z0-9_-]{43}$/.test(value.trim());
}
