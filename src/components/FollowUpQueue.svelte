<script lang="ts" context="module">
 export type FollowUp={
  id:string; chat:string; question:string; scope:string[]; references:string[]; model:string; steering:boolean;
 };
</script>

<script lang="ts">
 import {DropdownMenu} from 'bits-ui';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import type {Message} from '../lib/types';
 export let items:FollowUp[];
 export let running:boolean;
 export let pending:Message|null;
 export let onSteer:(item:FollowUp)=>void;
 export let onSend:(item:FollowUp)=>void;
 export let onRemove:(item:FollowUp)=>void;
 export let onEdit:(item:FollowUp)=>void;
 const same=(a:string[],b:string[])=>a.length===b.length&&a.every((value,i)=>value===b[i]);
</script>

{#if items.length}
 <div class="follow-ups" aria-label={$t('排队的问题')} role="list">
  <div class="rows" role="presentation">
  {#each items as item (item.id)}
   <div class="follow-up" role="listitem">
    {@html icon('queue')}
    <span class="question" title={item.question}>{item.question}</span>
    {#if item.steering}
     <span role="status">{$t('正在引导…')}</span>
    {:else}
     {#if !running}
      <button type="button" class="action" on:click={()=>onSend(item)}>{$t('发送问题')}</button>
     {:else if pending&&!pending.help&&same(item.scope,pending.scope)&&item.references.every(path=>pending!.references.includes(path))}
      <button type="button" class="action" title={$t('引导当前回答')} on:click={()=>onSteer(item)}>{@html icon('steer')}{$t('引导')}</button>
     {/if}
     <button type="button" class="remove" aria-label={$t('移出队列')} title={$t('移出队列')} on:click={()=>onRemove(item)}>{@html icon('delete')}</button>
     <DropdownMenu.Root>
      <DropdownMenu.Trigger class="queue-more" aria-label={$t('更多')}>{@html icon('more')}</DropdownMenu.Trigger>
      <DropdownMenu.Portal>
       <DropdownMenu.Content class="ui-select-menu queue-menu" align="end" sideOffset={4}>
        <DropdownMenu.Item class="ui-select-option" onSelect={()=>onEdit(item)}>{@html icon('edit')}{$t('编辑消息')}</DropdownMenu.Item>
       </DropdownMenu.Content>
      </DropdownMenu.Portal>
     </DropdownMenu.Root>
    {/if}
   </div>
  {/each}
  </div>
 </div>
{/if}

<style>
 .follow-ups{margin:0 1px -18px;padding:3px 0 21px;border:1px solid var(--color-rule);border-radius:18px 18px 0 0;background:color-mix(in srgb,var(--color-panel),var(--color-paper) 45%);color:var(--color-muted);font-size:var(--text-ui)}
 .rows{max-height:min(156px,22vh);overflow:auto;overscroll-behavior:contain}
 .follow-up{display:flex;align-items:center;gap:4px;padding:3px 10px 3px 14px;min-height:36px}
 .follow-up> :global(.icon){margin-right:6px;opacity:.7;transform:scaleX(-1)}
 .follow-up :global(.icon),:global(.queue-menu .icon){width:16px;height:16px;flex-shrink:0}
 .question{flex:1;min-width:0;color:var(--color-ink);font-size:var(--text-body);line-height:1.5;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 button,.follow-up :global(.queue-more){display:inline-flex;align-items:center;justify-content:center;height:28px;min-width:28px;gap:5px;padding:0;border-radius:50%;font-size:inherit;color:inherit}
 .action{padding:0 8px;border-radius:8px;white-space:nowrap}
 button:is(:hover,:focus-visible),.follow-up :global(.queue-more:is(:hover,:focus-visible,[data-state=open])){color:var(--color-ink);background:var(--color-hover)}
 :global(.ui-select-menu.queue-menu){border-radius:14px}
 :global(.queue-menu .ui-select-option){justify-content:flex-start;gap:8px;border-radius:9px}
</style>
