<script lang="ts">
 import {onDestroy} from 'svelte';
 import {t} from '../lib/i18n';
 import {Popover,IsUsingKeyboard} from 'bits-ui';
 import type {AnswerContext} from '../lib/types';
 import {compactNumber} from '../lib/domain';
 import {surface} from '../lib/motion';
 let {context,limit,loading=false,compacting=false,onCompact}:{context?:AnswerContext|null;limit:number;loading?:boolean;compacting?:boolean;onCompact?:()=>void}=$props();
 const keyboard=new IsUsingKeyboard();
 const used=$derived(context?.estimated_input??0);
 const percent=$derived(limit?Math.min(100,Math.max(0,Math.round(used/limit*100))):0);
 const inputLabel=$derived($t("预计输入 {value0} tokens",{value0:compactNumber(used)}));
 const usageLabel=$derived(limit?$t("上下文占用约 {value0}%",{value0:percent}):context?inputLabel:$t("本地输入不限"));
 let open=$state(false);
 let timer:ReturnType<typeof setTimeout>;
 function hover(e:PointerEvent,show:boolean){
  if(e.pointerType!=='mouse')return;
  clearTimeout(timer);
  timer=setTimeout(()=>open=show,160);
 }
 onDestroy(()=>clearTimeout(timer));
</script>
<Popover.Root bind:open>
 <Popover.Trigger type="button" class="context-usage" aria-label={compacting?$t("正在压缩上下文"):loading?$t("上下文占用：正在计算"):usageLabel} title={open?'':compacting?$t("正在压缩上下文"):loading?$t("正在计算上下文占用"):usageLabel} onpointerenter={(e)=>hover(e,true)} onpointerleave={(e)=>hover(e,false)} onpointerdown={()=>clearTimeout(timer)}>
  <span class="context-ring" class:loading style={`--context-fill:${percent}%`} aria-hidden="true"></span>
 </Popover.Trigger>
 <Popover.Portal>
  <Popover.Content side="top" align="center" sideOffset={8} collisionPadding={12} forceMount onOpenAutoFocus={e=>{if(!keyboard.current)e.preventDefault()}} onCloseAutoFocus={e=>{if(!keyboard.current)e.preventDefault()}}>
   {#snippet child({props,wrapperProps,open:shown})}
    {#if shown}<div {...wrapperProps}><div {...props} class="context-popover" transition:surface|global={{keyboard:keyboard.current}} onpointerenter={()=>clearTimeout(timer)} onpointerleave={(e)=>hover(e,false)}>
     <strong>{$t("上下文窗口")}</strong>
     {#if compacting}<p>{$t("正在压缩上下文")}</p>
     {:else if loading}<p>{$t("正在计算本轮占用…")}</p>
     {:else if context}
      <p>{limit?$t("{value0} / {value1} tokens · 约 {value2}%",{value0:compactNumber(used),value1:compactNumber(limit),value2:percent}):inputLabel}</p>
     {:else}<p>{limit?$t("上限 {value0} tokens",{value0:compactNumber(limit)}):usageLabel}</p><small>{$t("发送消息后显示输入占用。")}</small>{/if}
     {#if onCompact&&!loading}
      <button type="button" onclick={()=>{clearTimeout(timer);open=false;onCompact?.()}}>{$t('立即压缩')}<span>/compact</span></button>
     {/if}
    </div></div>{/if}
   {/snippet}
  </Popover.Content>
 </Popover.Portal>
</Popover.Root>
<style>
 button span{font-size:var(--text-caption);color:var(--color-secondary)}
 button{display:flex;align-items:center;justify-content:space-between;gap:8px;margin-top:12px;width:100%;border:0;border-radius:0;border-top:1px solid var(--color-rule);padding:10px 0 0;background:none;cursor:pointer;font:inherit;color:inherit}
 button:hover{color:var(--color-accent)}
</style>
