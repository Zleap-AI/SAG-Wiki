import type {SearchProgress} from './types';

export type SearchTranslator=(text:string,parameters?:Record<string,unknown>)=>string;

export const SLOW_SEARCH_HINT_MS=12_000;

export function searchStageLabel(stage:string,translate:SearchTranslator):string{
 if(stage==='SAG2 正在分析')return translate('正在准备搜索');
 if(stage==='正在检索原文')return translate('正在查找相关文件');
 if(stage==='正在扩展检索')return translate('正在扩展搜索范围');
 if(stage==='Jev 正在判断相关原文')return translate('正在按相关性排序');
 return translate(stage);
}

export function formatSearchElapsed(milliseconds:number,translate:SearchTranslator):string{
 const clamped=Math.max(0,milliseconds);
 const seconds=clamped/1000;
 if(seconds<60)return translate('{value0} 秒',{value0:seconds.toFixed(1)});
 const totalSeconds=Math.floor(seconds);
 return translate('{value0} 分 {value1} 秒',{value0:Math.floor(totalSeconds/60),value1:totalSeconds%60});
}

export function formatSearchProgressMeta(
 stage:string,
 count:number,
 progress:SearchProgress|null|undefined,
 elapsedMs:number|null,
 heartbeatCount:number,
 translate:SearchTranslator,
 compact=false,
):{summary:string;detail:string}{
 const parts:string[]=[];
 const scoring=stage==='Jev 正在判断相关原文';
 if(progress?.round&&progress?.total_rounds&&progress.total_rounds>1){
  parts.push(translate('第 {value0}/{value1} 轮',{value0:progress.round,value1:progress.total_rounds}));
 }
 if(!compact&&scoring&&count>0){
  parts.push(translate('{value0} 个候选片段',{value0:count}));
 }
 if(progress?.total&&progress.total>1&&progress.completed!=null){
  parts.push(translate('已完成 {value0}/{value1} 批',{value0:Math.min(progress.completed,progress.total),value1:progress.total}));
 }
 if(elapsedMs!=null&&elapsedMs>=1000){
  const elapsed=formatSearchElapsed(elapsedMs,translate);
  parts.push(compact?elapsed:translate('已耗时 {value0}',{value0:elapsed}));
 }
 if(!compact&&scoring&&heartbeatCount>0){
  parts.push(translate('后台运行中'));
 }
 let detail='';
 if(progress?.detail){
  detail=translate(progress.detail);
 }else if(scoring&&elapsedMs!=null&&elapsedMs>=SLOW_SEARCH_HINT_MS){
  detail=translate('决策模型仍在处理中，可随时停止');
 }
 return {summary:parts.join(' · '),detail};
}
