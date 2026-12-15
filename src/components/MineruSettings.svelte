<script lang="ts">
 import {onMount} from 'svelte';
 import {Button} from 'bits-ui';
 import {t} from '../lib/i18n';
 import {api} from '../lib/api';
 import type {MineruConfig,ModelProxy} from '../lib/types';
 import Input from './ui/Input.svelte';
 import Select from './ui/Select.svelte';
 import Switch from './ui/Switch.svelte';
 export let value:MineruConfig|undefined=undefined;
 export let apiKey='';
 export let modelProxy:ModelProxy|undefined=undefined;
 let error='',status='',busy=false,revision=0;
 let saved:Record<string,boolean>={};
 let endpoints:Record<string,string>={};
 onMount(()=>{let active=true;
  if(value)saved={[value.provider]:value.has_key};
  Promise.resolve(api<string>('mineru_schema')).then(raw=>{if(!active)return;const schema=JSON.parse(raw);value={...schema.defaults,...value};saved=schema.keys;endpoints=schema.endpoints??{};}).catch(reason=>{if(active&&!value)error=String(reason)});
  return()=>{active=false;revision++};
 });
 function provider(nextValue:string){if(!value||nextValue===value.provider)return;revision++;const next=nextValue as MineruConfig['provider'];apiKey='';value={...value,provider:next,base_url:'',has_key:saved[next]??false};error='';status='';busy=false;}
 const local=()=>value?.provider==='local';
 async function test(){if(!value)return;error='';status='';if(!local()&&!apiKey.trim()&&!value.has_key){error=$t('请填写当前服务商的 API Key');return;}const current=++revision;busy=true;
  try{const result=await api<string>('test_mineru',{config:structuredClone(value),key:apiKey.trim(),...(modelProxy&&{modelProxy:structuredClone(modelProxy)})});if(current===revision)status=$t(result);}
  catch(reason){if(current===revision)error=$t(String(reason));}finally{if(current===revision)busy=false;}
 }
 async function clear(){if(!value)return;const config=structuredClone(value);busy=true;error='';try{await api('clear_mineru_key',{config});saved={...saved,[config.provider]:false};value={...value,has_key:false};apiKey='';status=$t('已移除保存的密钥');}catch(reason){error=String(reason)}finally{busy=false}}
</script>
<section class="settings-group settings-fields model-settings-card mineru-settings-card">
 {#if value}
  <p class="settings-help">{local()?$t('本地 MinerU 在本机解析文档，不上传文件，也不需要密钥；失败后依次尝试内置解析和 Docling。'):$t('使用 MinerU 时，支持的文档会发送到所选服务商；失败后尝试本地解析。测试连接不上传文件。')}</p>
  <div class="field-label provider-field">{$t('供应商')}<Select label={$t('MinerU 服务商')} value={value.provider} onValueChange={provider} disabled={busy} items={[{value:'302',label:'302.AI'},{value:'official',label:$t('MinerU 官方')},{value:'local',label:$t('本地 MinerU')}]}/></div>
  {#if local()}
  <label class="field-label">{$t('MinerU 命令')}<Input type="text" value={value.local_command??''} placeholder="mineru-kit" spellcheck="false" disabled={busy} oninput={event=>{if(value)value={...value,local_command:event.currentTarget.value};error='';status='';}}/></label>
  <p class="settings-help">{$t('默认使用 MinerU 4（mineru-kit），也支持 MinerU 2–3。可填写命令名或完整路径；测试会运行该命令并返回版本。')}</p>
  {:else}
  <label class="field-label">{$t('接口地址')}<Input type="url" value={value.base_url??''} placeholder={endpoints[value.provider]} spellcheck="false" disabled={busy} oninput={event=>{if(value)value={...value,base_url:event.currentTarget.value};error='';status='';}}/></label>
  <label class="field-label">{value.provider==='official'?$t('官方 API Token'):'API Key'}<Input aria-label="MinerU API Key" type="password" bind:value={apiKey} autocomplete="off" placeholder={value.has_key?$t('已保存，留空保留原密钥'):$t('填写当前服务商的 API Key')}/></label>
  {/if}
  <div class="mineru-test-area">
   <div class="mineru-test-result" aria-live="polite" aria-atomic="true">{#if error}<p role="alert" class="form-error">{error}</p>{:else if status}<p role="status" class="settings-help">{status}</p>{/if}</div>
   <div class="settings-card-actions">{#if !local()}<Button.Root type="button" class="settings-text-button" onclick={clear} disabled={busy||!value.has_key}>{$t('移除保存的密钥')}</Button.Root>{/if}<Button.Root type="button" class="outline settings-model-test" onclick={test} disabled={busy}>{busy?$t('正在测试…'):$t('测试连接')}</Button.Root></div>
  </div>
  <details class="mineru-advanced"><summary>{$t('高级解析参数')}</summary>
   {#each (local()?[{key:'task_timeout_secs',label:'MinerU 任务时限',min:10,max:86400,unit:'秒'},{key:'concurrency',label:'MinerU 并行数',min:1,max:16,unit:''}]:[{key:'task_timeout_secs',label:'MinerU 任务时限',min:10,max:86400,unit:'秒'},{key:'request_timeout_secs',label:'MinerU 请求超时',min:5,max:3600,unit:'秒'},{key:'poll_interval_secs',label:'MinerU 查询间隔',min:1,max:60,unit:'秒'},{key:'concurrency',label:'MinerU 并行数',min:1,max:16,unit:''}]) as field}
    <label class="field-label">{$t(field.label)}{field.unit?' · '+$t(field.unit):''}<Input aria-label={$t(field.label)} type="number" min={field.min} max={field.max} step="1" required value={Number(value[field.key as keyof MineruConfig])} oninput={event=>{if(value)value={...value,[field.key]:event.currentTarget.valueAsNumber}}}/></label>
   {/each}
   {#if local()}
   <label class="field-label">{$t('命令代际')}<Select label={$t('本地 MinerU 命令代际')} value={value.local_flavor??'auto'} onValueChange={v=>{if(value)value={...value,local_flavor:v as NonNullable<MineruConfig['local_flavor']>}}} items={[{value:'auto',label:$t('自动识别')},{value:'v4',label:'MinerU 4'},{value:'legacy',label:$t('MinerU 2–3')}]}/></label>
   <label class="field-label">{$t('解析档位')}<Select label={$t('本地解析档位')} value={value.local_tier??'standard'} onValueChange={v=>{if(value)value={...value,local_tier:v as NonNullable<MineruConfig['local_tier']>}}} items={[{value:'flash',label:'flash'},{value:'basic',label:'basic'},{value:'standard',label:'standard'},{value:'advanced',label:'advanced'}]}/></label>
   <label class="field-label">{$t('解析方式')}<Select label={$t('解析方式')} value={value.parse_method??'auto'} onValueChange={v=>{if(value)value={...value,parse_method:v as 'auto'|'txt'|'ocr'}}} items={[{value:'auto',label:$t('自动识别')},{value:'txt',label:$t('文本提取')},{value:'ocr',label:'OCR'}]}/></label>
   <p class="settings-help">{$t('本地解析整份文档，不拆分长 PDF；提取的图片保存在转换目录，可在回答中显示。')}</p>
   {:else if value.provider==='302'}
   <label class="field-label">{$t('MinerU 版本')}<Select label={$t('MinerU 版本')} value={value.version??'2.5'} onValueChange={v=>{if(value)value={...value,version:v as '2.0'|'2.5'}}} items={[{value:'2.5',label:'2.5'},{value:'2.0',label:'2.0'}]}/></label>
   <label class="field-label">{$t('解析方式')}<Select label={$t('解析方式')} value={value.parse_method??'auto'} onValueChange={v=>{if(value)value={...value,parse_method:v as 'auto'|'txt'|'ocr'}}} items={[{value:'auto',label:$t('自动识别')},{value:'txt',label:$t('文本提取')},{value:'ocr',label:'OCR'}]}/></label>
   <p class="settings-help">{$t('开源部署版仅发送 PDF；请求超时和任务时限由客户端控制。')}</p>
   {:else}
   <label class="field-label">{$t('解析模型')}<Select label={$t('MinerU 解析模型')} bind:value={value.model_version} items={[{value:'vlm',label:'VLM'},{value:'pipeline',label:'Pipeline'}]}/></label>
   <p class="settings-help">{$t('识别选项按所选模型支持的能力执行。')}</p>
   {#each [{key:'ocr',label:'OCR 识别'},{key:'table',label:'表格识别'},{key:'formula',label:'公式识别'}] as field}<div class="field-label mineru-switch">{$t(field.label)}<Switch checked={Boolean(value[field.key as keyof MineruConfig])} label={'MinerU '+$t(field.label)} onCheckedChange={checked=>{if(value)value={...value,[field.key]:checked}}}/></div>{/each}
   {/if}
  </details>
 {:else if !error}<p class="settings-help">{$t('正在读取解析设置…')}</p>{/if}
 {#if !value&&error}<p role="alert" class="form-error">{error}</p>{/if}
</section>

<style>
 .mineru-settings-card > .settings-help{margin-bottom:16px}
 .mineru-test-result{overflow-wrap:anywhere}
 .mineru-advanced{border-top:1px solid var(--color-rule);margin-top:17px;padding-top:16px}
 summary{cursor:pointer;font-weight:500;padding:4px 0}
 .mineru-advanced>.field-label{margin:16px 0}
 .mineru-switch{display:flex;align-items:center;justify-content:space-between;gap:12px}
</style>
