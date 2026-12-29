<script lang="ts">
 import {t} from '../lib/i18n';
 import type {JevMapping,JevSample} from '../lib/types';
 import Select from './ui/Select.svelte';

 export let sample:JevSample;
 export let busy:boolean;
 export let mapping:JevMapping|undefined;

 // Keep JSON pointers for the server so a key containing dots or slashes stays unambiguous.
 function fields(row:Record<string,unknown>,base=''):Array<[string,unknown]>{
  return Object.entries(row).flatMap(([key,v])=>{
   const path=base+'/'+key.replaceAll('~','~0').replaceAll('/','~1');
   return typeof v==='object'&&v!==null&&!Array.isArray(v)
    ?fields(v as Record<string,unknown>,path):[[path,v] as [string,unknown]];
  });
 }
 function label(path:string){
  return path.slice(1).split('/').map(key=>key.replaceAll('~1','/').replaceAll('~0','~')).join(' › ');
 }
 function paths(names:string[]){return names.map(value=>({value,label:label(value)}))}
 const lists=Object.keys(sample);
 let list=lists[0],id='',mode='',value='',keys='',target='';
 $: row=sample[list];
 $: entries=fields(row);
 $: ids=paths(entries.filter(([,v])=>v==='test').map(([k])=>k));
 $: numbers=paths(entries.filter(([,v])=>typeof v==='number').map(([k])=>k));
 $: flags=paths(entries.filter(([,v])=>typeof v==='boolean').map(([k])=>k));
 $: arrays=entries.filter((item):item is [string,(boolean|string|number)[]]=>Array.isArray(item[1]));
 $: probabilities=arrays.filter(([,v])=>v.every(n=>typeof n==='number'&&n>=0&&n<=1));
 $: options=paths(arrays.filter(([k,v])=>new Set(v).size===v.length&&probabilities.some(([p,a])=>p!==k&&v.length===a.length)).map(([k])=>k));
 $: modes=[
  ...(numbers.length?[{value:'score',label:$t('直接评分')}]:[]),
  ...(options.length?[{value:'options',label:$t('选项概率')}]:[]),
  ...(flags.length?[{value:'boolean',label:$t('布尔判断')}]:[]),
 ];
 $: id=ids[0]?.value??'';
 $: mode=modes[0]?.value??'';
 $: keys=options[0]?.value??'';
 $: labels=arrays.find(([k])=>k===keys)?.[1]??[];
 $: targets=labels.map((item,i)=>({value:String(i),label:String(item)}));
 $: target=targets.find(item=>item.label.toLowerCase()==='true')?.value??'';
 $: values=mode==='score'?numbers:mode==='boolean'?flags:paths(probabilities.filter(([k,v])=>k!==keys&&v.length===labels.length).map(([k])=>k));
 $: value=values.length===1?values[0].value:'';
 $: field=mode==='options'?$t('概率列表'):$t('评分字段');
 $: raw=entries.find(([k])=>k===value)?.[1];
 $: score=mode==='options'?(target&&Array.isArray(raw)?raw[Number(target)]:undefined):mode==='boolean'?Number(raw):raw;
 $: mapping=!id||!value||typeof score!=='number'||!Number.isFinite(score)?undefined:
  mode==='options'?{list,id,mode,value,keys,target:labels[Number(target)]}:
  {list,id,mode:mode==='boolean'?'boolean':'score',value};
</script>

<section class="jev-mapping" aria-label={$t('自定义返回格式')}>
 <header><strong>{$t('自定义返回格式')}</strong>
  <output>{#if mapping}{$t('评分预览')} <b>{score}</b>{/if}</output>
 </header>
 <div class="mapping-fields">
  <label>{$t('结果列表')}<Select label={$t('结果列表')} disabled={busy} value={'$'+list} items={lists.map(path=>({value:'$'+path,label:path?label(path):$t('根数组')}))} onValueChange={v=>list=v.slice(1)}/></label>
  <label>{$t('问题编号')}<Select label={$t('问题编号')} disabled={busy} items={ids} bind:value={id}/></label>
  <label>{$t('评分方式')}<Select label={$t('评分方式')} disabled={busy} items={modes} bind:value={mode}/></label>
  {#if mode==='options'}
   <label>{$t('选项列表')}<Select label={$t('选项列表')} disabled={busy} items={options} bind:value={keys}/></label>
  {/if}
  <label>{field}<Select label={field} disabled={busy} items={values} bind:value placeholder={$t('请选择')}/></label>
  {#if mode==='options'}
   <label>{$t('目标选项')}<Select label={$t('目标选项')} disabled={busy} items={targets} bind:value={target} placeholder={$t('请选择')}/></label>
  {/if}
 </div>
 <details><summary>{$t('查看返回字段')}</summary><pre>{JSON.stringify(row,null,2)}</pre></details>
</section>

<style>
 .jev-mapping{border-top:1px solid var(--color-rule);margin-top:16px;padding-top:16px;font-size:var(--text-ui)}
 header{display:flex;align-items:center;justify-content:space-between;gap:8px}
 output,summary{font-size:var(--text-caption);color:var(--color-secondary)}
 output b{margin-left:5px;font-variant-numeric:tabular-nums;color:var(--color-ink)}
 .mapping-fields{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,180px),1fr));gap:13px 16px;margin:14px 0}
 label{display:grid;gap:6px;min-width:0}
 label :global(.ui-select){width:100%;min-width:0}
 summary{cursor:pointer;width:fit-content}
 pre{max-height:150px;overflow:auto;font-size:var(--text-caption);background:var(--color-panel);border:1px solid var(--color-rule);border-radius:7px;padding:10px;margin:8px 0 0}
</style>
