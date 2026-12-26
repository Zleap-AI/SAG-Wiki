<script lang="ts">
 import {Button} from 'bits-ui';
 import Modal from './ui/Modal.svelte';
 import {language,t} from '../lib/i18n';
 import TaskFields from './TaskFields.svelte';
 import {icon} from '../lib/icons';
 import {displayPath,inside} from '../lib/domain';
 import type {Settings,Root,Entry} from '../lib/types';
 import {taskTools,type WritingTask} from '../lib/scheduled-tasks';
 import type {TaskRequest} from '../lib/types';

 export let request:TaskRequest;
 export let model:string;
 export let answer:(allow:boolean)=>void;
 export let roots:Root[];
 export let cache:Record<string,Entry[]>;
 export let settings:Settings|null;
 export let scope:string[];
 export let draft:WritingTask|null=null;
 export let sending=false;
 $:inline=request.action==='create'||request.action==='update';
 $:shown=draft??request.task;
 $:outOfScope=scope.length>0&&[...shown.sources,shown.output].some(path=>!scope.some(root=>inside(path,root)));
 $:valid=shown.name.trim()&&shown.prompt.trim()&&shown.output&&shown.time&&(shown.sources.length||taskTools(shown).length)&&!outOfScope;
 $:tools=Object.entries(shown.tools??{}).flatMap(([id,names])=>id==='builtin:local'?[$t('读取网页')]:names.map(name=>(settings?.mcp_servers?.find(s=>s.id===id)?.name??id)+' / '+name));
 $:({action,previous}=request);
 $:task=shown;
 $:label=$t(({create:'创建任务',update:'保存修改',run:'立即运行',delete:'删除任务'})[action]);
 $:days=[$t('每天'),$t('每周一'),$t('每周二'),$t('每周三'),$t('每周四'),$t('每周五'),$t('每周六'),$t('每周日')];
 $:ranges={changes:$t('上次运行后新增或修改的文件'),week:$t('最近 7 天更新的文件'),all:$t('全部文件')};
</script>
{#if inline}
 <section class="task-approval" aria-label={label}>
  <div class="task-head">
   <span class="stamp">{@html icon('clock')}</span>
   {#if draft}
    <input aria-label={$t('任务名称')} maxlength="60" bind:value={draft.name}/>
   {:else}
    <strong>{#if previous && previous.name!==task.name}{previous.name} → {/if}{task.name}</strong>
    <button class="outline" disabled={sending} on:click={()=>draft={...task,frequency:task.frequency??(task.day?'weekly':'daily')}}>{@html icon('edit')}{$t('编辑')}</button>
   {/if}
  </div>
  {#if draft}
   <textarea aria-label={$t('任务指令')} bind:value={draft.prompt} rows="3"></textarea>
   <div class="fields"><TaskFields inline bind:task={draft} {roots} {cache} {settings}/></div>
  {:else}
   <p class="prompt">{task.prompt}</p>
   <div class="fields">
    {#if task.sources.length}
     <div>{@html icon('folder')}{$t('资料文件夹')}<span>{task.sources.map(displayPath).join('、')}</span></div>
     <div>{@html icon('bulletList')}{$t('文件范围')}<span>{ranges[task.range]}</span></div>
    {/if}
    {#if tools.length}<div>{@html icon('plug')}{$t('可用工具')}<span>{tools.join('、')}</span></div>{/if}
    <div>{@html icon('clock')}{$t('执行时间')}<span>{@render schedule()}</span></div>
    <div>{@html icon('folder')}{$t('保存到')}<span>{displayPath(task.output)}</span></div>
    {#if task.model}<div>{@html icon('settings')}{$t('任务模型')}<span>{task.model}</span></div>{/if}
   </div>
  {/if}
  {#if draft&&!draft.enabled}<small>{$t('已暂停')}</small>{/if}
  {#if outOfScope}<small role="alert">{$t('任务超出本轮文件范围')}</small>{/if}
  <div class="task-actions">
   <button disabled={sending} on:click={()=>{if(draft)draft=null;else answer(false)}}>{$t(draft?'取消编辑':'取消')}</button>
   <button class="primary" disabled={sending||!valid} on:click={()=>answer(true)}>{action==='create'?$t('确认创建'):label}</button>
  </div>
 </section>
{:else}
<Modal {label} onClose={()=>answer(false)}>
 <div class="dialog-head"><h2>{action==='update'?$t('编辑任务'):label}</h2></div>
 <div class="dialog-body">
  {#if action==='delete'}
   <p>{$t('确定删除「{value0}」？已生成的文件会保留。',{value0:task.name})}</p>
  {:else}
   <strong>{#if previous && previous.name!==task.name}{previous.name} → {/if}{task.name}</strong>
  {/if}
  <dl>
   <dt>{$t('执行时间')}</dt>
   <dd>
    {@render schedule()}
   </dd>
   {#if tools.length}<dt>{$t('可用工具')}</dt><dd>{tools.join('、')}</dd>{/if}
   {#if task.sources.length}<dt>{$t('资料文件夹')}</dt><dd>{#each task.sources as path}<div>{path}</div>{/each}</dd>
   <dt>{$t('文件范围')}</dt><dd>{ranges[task.range]}</dd>{/if}
   <dt>{$t('保存到')}</dt><dd>{task.output}</dd>
   {#if action!=='delete'}
    <dt>{$t('任务模型')}</dt><dd>{task.model||model}</dd>
    <dt>{$t('任务指令')}</dt><dd class="prompt">{task.prompt}</dd>
   {/if}
  </dl>
 </div>
 <div class="dialog-footer">
  <Button.Root data-autofocus onclick={()=>answer(false)}>{$t('取消')}</Button.Root>
  <Button.Root class={action==='delete'?'trash-confirm':'primary'} onclick={()=>answer(true)}>{label}</Button.Root>
 </div>
</Modal>
{/if}
{#snippet schedule()}
    {#if task.frequency==='hourly'}{$t('每小时 {value0} 分',{value0:task.time.slice(3)})}
    {:else if task.frequency==='monthly'}{$t('每月 {value0} 日',{value0:task.day})} {task.time}
    {:else if task.frequency==='yearly'}{$t('每年')} {new Date(2000,Number(task.month)-1,task.day).toLocaleDateString($language,{month:'short',day:'numeric'})} {task.time}
    {:else}{days[task.day]} {task.time}{/if}
    {#if !task.enabled} · {$t('已暂停')}{:else if previous && !previous.enabled} · {$t('恢复定时运行')}{/if}
{/snippet}
<style>
 .task-approval{container-type:inline-size;padding:16px 19px 13px;margin:12px 0;border:1px solid var(--color-window-border);border-radius:15px;background:var(--color-paper);font-size:14px;line-height:1.65;overflow-wrap:anywhere}
 .task-head,.stamp,.task-actions,button{display:flex;gap:8px;align-items:center}
 .task-head strong,.task-head input{flex:1;min-width:0;font-size:16px;font-weight:600}
 .stamp{background:var(--color-hover);border-radius:9px;justify-content:center;width:33px;height:33px}
 .task-actions{justify-content:flex-end;padding-top:12px}
 button{height:33px;border-radius:7px;padding:0 12px;font-size:13px}
 button:disabled{opacity:.5}
 .task-head button{gap:5px;padding:0 8px}
 .task-head button :global(.icon){width:14px}
 .fields{border-block:1px solid var(--color-rule);padding:12px 0;font-size:13px}
 .fields>div{display:grid;align-items:center;grid-template-columns:16px 110px 1fr;gap:8px;color:var(--color-secondary);min-height:33px}
 .fields span{color:var(--color-ink);min-width:0}
 input,textarea{font:inherit;color:inherit;background:var(--color-paper);border:1px solid var(--color-window-border);padding:6px 10px;border-radius:8px}
 .task-approval p,textarea{margin:12px 0 14px}
 textarea{box-sizing:border-box;display:block;width:100%;resize:vertical}
 @container(max-width:450px){.fields>div{grid-template-columns:16px 1fr;gap:3px 7px;padding:4px 0}.fields span{grid-column:2}}

 .dialog-body{overflow:auto;overflow-wrap:anywhere}
 strong{font-size:16px}
 dl{display:grid;grid-template-columns:fit-content(34%) minmax(0,1fr);gap:10px 18px;margin:14px 0 0;line-height:1.55}
 dt{color:var(--color-muted)}
 dd{margin:0}
 .prompt{white-space:pre-wrap}
</style>
