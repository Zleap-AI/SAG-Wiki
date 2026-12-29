import {expect,vi} from 'vitest';
import {get} from 'svelte/store';
import {t} from '../src/lib/i18n';

export async function chooseDocumentAction(label:string){
 const trigger=document.querySelector<HTMLButtonElement>('.new-document-action')!;
 trigger.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,button:0,pointerType:'mouse'}));
 const items=()=>[...document.querySelectorAll<HTMLElement>('.new-document-menu [role=menuitem]')];
 await vi.waitFor(()=>expect(items().map(item=>item.textContent?.trim())).toEqual(['空白文档','导入链接','接收分享'].map(name=>get(t)(name))));
 items().find(item=>item.textContent?.trim()===get(t)(label))!.click();
}
