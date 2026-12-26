import {api} from './api';
import {web} from './web-connection';
import {basename} from './domain';
import type {Document,NoteSource} from './types';

export type Frequency='hourly'|'daily'|'weekly'|'monthly'|'yearly';
export type WritingTask={
 id:string;name:string;prompt:string;model?:string;sources:string[];tools?:Record<string,string[]>;output:string;
 range:'changes'|'week'|'all';frequency?:Frequency;month?:number;day:number;time:string;enabled:boolean;template:string;
};
export function taskTools(task:WritingTask,fetchLabel='fetch'){
 return Object.entries(task.tools??{}).flatMap(([id,names])=>id==='builtin:local'?names.map(()=>fetchLabel):names);
}
export type TaskRow={task:WritingTask;last_run:number|null;due:number|null;status:'ready'|'running'|'complete'|'unchanged'|'failed';error:string|null};
export type Report={path:string;title:string;task:string;created:number;excerpt:string};
export type TaskRun={
 started:number;elapsed_ms:number;status:'complete'|'unchanged'|'failed';error:string|null;
 report_created:number|null;usage:{model:string;calls:[number,number|null][]}|null;
};
export const taskHistory=(id:string)=>api<TaskRun[]>('scheduled_tasks',{action:{kind:'history',id}});
export type WritingTemplate={id:string;name:string;prompt:string};
export type Snapshot={tasks:TaskRow[];results:Report[];templates:WritingTemplate[]};
type Action={kind:'list'}|({kind:'remove_result'}&Pick<Report,'path'|'task'|'created'>)|({kind:'save_template'}&WritingTemplate)|{kind:'remove_template';id:string}|{kind:'save';task:WritingTask}|{kind:'enable';id:string;enabled:boolean}|{kind:'run'|'remove';id:string};
export type TrialEstimate={count:number;model:string;batches:number;request_inputs:number[];input_tokens:number;output_tokens:number};
export const estimateTask=(task:WritingTask)=>api<TrialEstimate>('scheduled_tasks',{action:{kind:'estimate',task}});
export const previewTask=(task:WritingTask,preview_id:string)=>api<{body:string;path:string;count:number;sources?:NoteSource[]}>('scheduled_tasks',{action:{kind:'preview',task,preview_id}});
export const requestTasks=(action:Action)=>api<Snapshot>('scheduled_tasks',{action});
export const createFolder=(parent:string,name:string)=>web?api<string>('create_web_folder',{parent,name}):api<string>('scheduled_tasks',{action:{kind:'create_folder',parent,name}});

// Keep portable relative links intact. Only bundle images already loaded by the
// authorized document renderer and belonging to this report's assets folder.
export async function exportReport(doc:Document,article:HTMLElement){
 let name=basename(doc.path);
 let bytes:Uint8Array=new TextEncoder().encode(doc.body);
 const assets=name.replace(/\.md$/i,'.assets');
 const files:Record<string,Uint8Array>={[name]:bytes};
 for(const img of article.querySelectorAll<HTMLImageElement>('img[data-source]')){
  const path=decodeURIComponent(img.dataset.source!);
  if(!path.startsWith(assets+'/')||!/^fig-[a-f0-9]{16}\.(png|jpg|gif|webp|svg)$/.test(path.slice(assets.length+1)))continue;
  if(!img.src.startsWith('data:image/'))throw Error('图片尚未加载完成或不可用');
  files[path]=Uint8Array.from(atob(img.src.split(',')[1]),c=>c.charCodeAt(0));
 }
 if(Object.keys(files).length>1){
  const {zipSync}=await import('fflate');
  bytes=zipSync(files,{level:0});name=name.replace(/\.md$/i,'.zip');
 }
 if(!web){
  const {invoke}=await import('@tauri-apps/api/core');
  await invoke('export_task_result',bytes,{headers:{'x-sag-name':btoa(String.fromCharCode(...new TextEncoder().encode(name)))}});
  return;
 }
 const a=document.createElement('a');
 a.download=name;a.href=URL.createObjectURL(new Blob([new Uint8Array(bytes)]));
 a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000);
}
