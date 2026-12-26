<script lang="ts">
 import {onMount} from 'svelte';
 import {t,language} from '../lib/i18n';
 import {api} from '../lib/api';

 export let id:string;
 export let model:string;
 export let title='';
 type Progress={
  stage:'scanning'|'reading'|'summarizing'|'tools'|'writing'|'saving';
  model:string;elapsed:number;read:number;total:number;batch:number;batches:number;characters:number;
 };
 let progress:Progress|null=null;
 let error='';
 $:stage=progress?.stage??'scanning';
 $:name=progress?.model||model;
 $:label=stage==='reading'?$t('正在读取资料'):
  stage==='summarizing'?$t('正在归纳资料，已完成 {value0}/{value1} 批',{value0:progress?.batch,value1:progress?.batches}):
  stage==='tools'?$t('正在调用工具'):
  stage==='writing'?(progress?.characters?$t('正在撰写正文'):$t('正在等待模型响应')):
  stage==='saving'?$t('正在保存…'):$t('正在扫描文件');
 $:seconds=progress?.elapsed??0;
 $:elapsed=String(Math.floor(seconds/60)).padStart(2,'0')+':'+String(seconds%60).padStart(2,'0');
 onMount(()=>{
  let timer:ReturnType<typeof setTimeout>,alive=true;
  async function poll(){
   try{
    const next=await api<Progress|null>('scheduled_tasks',{action:{kind:'progress',id}});
    if(!alive)return;
    if(next)progress=next;
    error='';
   }catch(e){error=$t(String(e))}
   if(alive)timer=setTimeout(poll,1000);
  }
  void poll();
  return ()=>{alive=false;clearTimeout(timer)};
 });
</script>

<div class="progress">
 <div class="line">
  <span class="spinner" aria-hidden="true"></span>
  {#if title}<strong>{title}</strong>{/if}
  <span role="status">{label}</span>
  {#if progress?.characters&&(stage==='summarizing'||stage==='writing')}
   <span class="dim">{$t('已生成 {value0} 个字符',{value0:progress.characters.toLocaleString($language)})}</span>
  {/if}
  <span class="elapsed dim">{elapsed}</span>
 </div>
 <div class="details dim">
  {#if name}<span>{name}</span>{/if}
  {#if progress?.total}<span>{$t('已读取 {value0}/{value1} 份资料',{value0:progress.read,value1:progress.total})}</span>{/if}
 </div>
 {#if stage==='reading'&&progress}
  <progress value={progress.read} max={progress.total} aria-label={label}></progress>
 {/if}
 {#if error}<div class="error" role="alert">{error}</div>{/if}
</div>

<style>
 .progress{font-size:13px;line-height:1.6;min-width:0;font-variant-numeric:tabular-nums;overflow-wrap:anywhere}
 .line,.details{display:flex;align-items:center;flex-wrap:wrap;gap:3px 10px}
 .spinner{width:13px;height:13px;border:1.5px solid var(--color-rule);border-top-color:var(--color-ink);border-right-color:var(--color-ink);border-radius:50%;animation:rotate .9s linear infinite}
 @keyframes rotate{to{transform:rotate(360deg)}}
 @media(prefers-reduced-motion:reduce){.spinner{animation:none}}
 .elapsed{margin-left:auto}
 .dim{color:var(--color-secondary);font-size:12px}
 .details{margin:4px 0 0 23px}
 .details span+span::before{content:'·';margin-right:10px}
 progress{display:block;width:calc(100% - 23px);margin:9px 0 0 23px;height:4px;accent-color:var(--color-ink)}
 .error{color:var(--color-danger)}
</style>
