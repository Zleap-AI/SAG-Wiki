<script lang="ts">
 import Modal from './ui/Modal.svelte';
 import {t,language} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {basename,durationLabel} from '../lib/domain';
 import {dollars,requestCost,type PriceList} from '../lib/model-prices';
 import {taskHistory,type Report,type TaskRun,type TaskRow} from '../lib/scheduled-tasks';

 export let row:TaskRow;
 $:task=row.task;
 $:running=row.status==='running';
 export let results:Report[];
 export let prices:PriceList|undefined;
 export let onOpen:(result:Report)=>void;
 export let onClose:()=>void;

 let request=taskHistory(row.task.id);
 let lastRun=row.last_run;
 $:if(lastRun!==row.last_run){
  lastRun=row.last_run;
  request=taskHistory(row.task.id);
 }
 $:date=new Intl.DateTimeFormat($language,{year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',second:'2-digit',hour12:false});

 function estimate(rates:PriceList|undefined,usage:TaskRun['usage']){
  if(!rates||!usage?.calls.length)return null;
  let total=0;
  for(const [input,output] of usage.calls){
   if(output===null)return null;
   const cost=requestCost(rates,usage.model,input,output);
   if(cost===null)return null;
   total+=cost;
  }
  return dollars(total);
 }

 function records(runs:TaskRun[],reports:Report[],id:string,rates:PriceList|undefined){
  const available=new Map(reports.filter(r=>r.task===id).map(r=>[r.created,r]));
  const rows=runs.map(run=>{
   const report=run.report_created===null?undefined:available.get(run.report_created);
   if(report)available.delete(report.created);
   return {time:run.started,status:run.status,error:run.error,duration:durationLabel(run.elapsed_ms),cost:estimate(rates,run.usage),report};
  });
  // Reports created before run tracking only have a publication time.
  for(const report of available.values()){
   rows.push({time:report.created,status:'complete',error:null,duration:'',cost:null,report});
  }
  return rows.sort((a,b)=>b.time-a.time);
 }
</script>

<Modal label={$t('运行记录')} class="scheduled-dialog task-history" {onClose}>
 <div class="dialog-head">
  <h2>{$t('运行记录')}</h2>
  <span title={task.name}>{task.name}</span>
  <button class="icon-button" aria-label={$t('关闭')} on:click={onClose}>{@html icon('close')}</button>
 </div>
 <div class="runs">
  {#if running}<p role="status">{$t('运行中')}</p>{/if}
  {#await request}
   <p>{$t('正在加载…')}</p>
  {:then runs}
   {@const rows=records(runs,results,task.id,prices)}
   {@const showCost=rows.some(row=>row.cost!==null)}
   {#if rows.length}
    <table>
     <thead><tr><th>{$t('运行时间')}</th><th>{$t('状态')}</th><th>{$t('耗时')}</th>{#if showCost}<th>{$t('预估费用')}</th>{/if}<th>{$t('结果')}</th></tr></thead>
     <tbody>
      {#each rows as row}
       <tr>
        <td>{date.format(row.time)}</td>
        <td class:failed={row.status==='failed'}>{$t(row.status==='complete'?'成功':row.status==='failed'?'失败':'已跳过')}</td>
        <td>{row.duration||'—'}</td>
        {#if showCost}<td>{row.cost??''}</td>{/if}
        <td>
         {#if row.report}
          {@const report=row.report}
          <button title={basename(report.path)} on:click={()=>onOpen(report)}>{$t('查看文档')}{@html icon('chevron')}</button>
         {:else if row.status==='unchanged'}{$t('没有更新的文件')}
         {:else if row.error}<details><summary>{$t('查看原因')}</summary>{$t(row.error)}</details>
         {:else}{$t('文档不可用')}{/if}
        </td>
       </tr>
      {/each}
     </tbody>
    </table>
   {:else if !running}<p>{$t('还没有运行记录')}</p>{/if}
  {:catch error}
   <p role="alert">{$t(String(error))}</p>
  {/await}
 </div>
</Modal>

<style>
 :global(.dialog-panel.scheduled-dialog.task-history){width:min(700px,calc(100vw - 32px))}
 .dialog-head h2{flex:none}
 .dialog-head span{flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:var(--color-secondary)}
 .runs{overflow:auto;padding:0 22px 12px;font-size:13px}
 p{color:var(--color-secondary);text-align:center;padding:20px 0}
 table{border-collapse:collapse;width:100%;text-align:left;font-variant-numeric:tabular-nums}
 th,td{padding:13px 12px 13px 0;white-space:nowrap}
 th{font-weight:400;color:var(--color-secondary);position:sticky;top:0;background:var(--color-paper)}
 td{border-top:1px solid var(--color-rule)}
 td:last-child{white-space:normal;overflow-wrap:anywhere;color:var(--color-secondary);padding-right:0;width:30%}
 td button,summary{cursor:pointer;color:var(--color-ink)}
 td button{display:flex;align-items:center;gap:3px;padding:0;font-size:inherit}
 td button :global(.icon){width:13px;height:13px}
 td button:hover,summary:hover{text-decoration:underline;text-underline-offset:3px}
 .failed,[role=alert]{color:var(--color-danger)}
 @media(max-width:660px){
  thead{display:none}
  tbody,tr{display:flex;flex-wrap:wrap;gap:8px 14px}
  tr{width:100%;border-top:1px solid var(--color-rule);padding:12px 0}
  td{padding:0;border:0}
  td:first-child{width:100%;color:var(--color-secondary)}
  td:last-child{width:100%}
 }
</style>
