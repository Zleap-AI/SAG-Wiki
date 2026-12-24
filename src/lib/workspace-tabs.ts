import type {Settings} from './types';
import {web} from './web-connection';

export const workspaceTabs=[
 {id:'board',label:'督办',icon:'tasks'},
 {id:'assistant',label:'助理',icon:'bot'},
 {id:'ask',label:'问答',icon:'chat'},
 {id:'search',label:'搜索',icon:'search'},
 {id:'tasks',label:'任务',icon:'tasks'},
 {id:'files',label:'文件',icon:'folder'},
 {id:'discover',label:'发现',icon:'compass'},
];
export type TabPreferences={start:string;hidden:string[];order:string[]};

export function orderedTabs(tabs:typeof workspaceTabs,order:string[]){
 const rank=(id:string)=>order.includes(id)?order.indexOf(id):order.length;
 return [...tabs].sort((a,b)=>rank(a.id)-rank(b.id));
}

export function readTabs(settings:Settings,tabs:typeof workspaceTabs,canManage=true):TabPreferences{
 let start=settings.start_page,hidden=settings.hidden_tabs,order=settings.tab_order??[];
 if(web){
  // Browsers have their own start page. Anonymous readers have no settings panel.
  start='files';hidden=[];order=[];
  if(canManage){
   order=localStorage.getItem('sag.web.tabOrder')?.split(',')??[];
   start=localStorage.getItem('sag.web.start')??start;
   hidden=localStorage.getItem('sag.web.hiddenTabs')?.split(',').filter(Boolean)??[];
  }
 }else{
  // Older installations and backups stored Discover separately.
  if(!hidden)hidden=localStorage.getItem('sag.discover.visible')==='0'?['discover']:[];
  if(!hidden?.length&&localStorage.getItem('sag.discover.start')==='1')start='discover';
  // 改版：桌面端默认首页固定为「督办」看板（旧默认『问答』视为未设置）。
  if(!start||start==='ask')start='board';
 }
 tabs=orderedTabs(tabs,order);
 order=tabs.map(tab=>tab.id);
 const visible=tabs.filter(tab=>!hidden.includes(tab.id));
 if(!visible.length)return {start:tabs[0].id,hidden:[],order};
 return {start:visible.some(tab=>tab.id===start)?start:visible[0].id,hidden,order};
}
