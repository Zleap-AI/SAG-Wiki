import {api} from './api';
import type {Conversation} from './types';

export type HistoryItem=Pick<Conversation,'id'|'title'|'updated'> & {snippet?:string};
export const historyPageSize=30;

export function conversationPage(help:boolean,offset:number,limit:number|null,query=''){
 return api<HistoryItem[]>('list_conversations',{help,offset,limit,query});
}

export function historyGroup(updated:number,today:Date,month: Intl.DateTimeFormat){
 const day=(offset:number)=>new Date(today.getFullYear(),today.getMonth(),today.getDate()-offset).getTime();
 return updated>=day(0)?'今天':updated>=day(1)?'昨天':updated>=day(6)?'最近 7 天':updated>=day(29)?'最近 30 天':month.format(updated);
}

export function loadNextPage(node:HTMLElement,more:()=>void){
 const observer=new IntersectionObserver(entries=>{
  if(entries.some(entry=>entry.isIntersecting))more();
 },{root:node.closest('.ask-content,.history-search-results'),rootMargin:'0px 0px 120px'});
 observer.observe(node);
 return {destroy:()=>observer.disconnect()};
}
