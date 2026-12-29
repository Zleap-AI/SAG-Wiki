<script lang="ts">
 import {Popover} from 'bits-ui';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 export let share=false;
</script>

<Popover.Root>
 <Popover.Trigger type="button" class="sync-encryption">{@html icon('lock')}{$t('端到端加密')}</Popover.Trigger>
 <Popover.Portal>
  <Popover.Content class="sync-encryption-note" aria-label={$t('端到端加密')} sideOffset={7} collisionPadding={12}>
   {$t(share?'文件名和内容在本机加密。密钥包含在完整链接中，分享服务器无法读取原文。':'文件内容、文件名和路径在本机加密。只有已授权的设备能解密，同步服务器无法读取原文。')}
  </Popover.Content>
 </Popover.Portal>
</Popover.Root>

<style>
 :global(button.sync-encryption){display:inline-flex;align-items:center;gap:4px;white-space:nowrap;border:0;border-radius:6px;padding:3px 7px;font-size:12px;line-height:17px;font-weight:500;cursor:pointer;color:var(--color-success);background:color-mix(in srgb,var(--color-success) 9%,transparent)}
 :global(button.sync-encryption svg){width:13px;height:13px;stroke-width:1.9}
 :global(button.sync-encryption:is(:hover,[aria-expanded=true])){background:color-mix(in srgb,var(--color-success) 16%,transparent)}
 :global(.sync-encryption-note){z-index:100;width:min(274px,calc(100vw - 24px));padding:12px 14px;border:1px solid var(--color-rule);border-radius:10px;box-shadow:0 6px 24px #0002;background:var(--color-paper);color:var(--color-ink);font-size:13px;line-height:1.6}
</style>
