import {expect,vi} from 'vitest';
import {get} from 'svelte/store';
import {t} from '../src/lib/i18n';

export async function chooseDocumentAction(label:string){
 const trigger=document.querySelector<HTMLButtonElement>('.new-document-action')!;
 trigger.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,button:0,pointerType:'mouse'}));
 const items=()=>[...document.querySelectorAll<HTMLElement>('.new-document-menu [role=menuitem]')];
 await vi.waitFor(()=>expect(items()).toHaveLength(2));
 items().find(item=>item.textContent?.trim()===get(t)(label))!.click();
}
