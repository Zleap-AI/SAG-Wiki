<script lang="ts">
 import Modal from './ui/Modal.svelte';
 import {entrySize,entryTime,entryType} from '../lib/file-details';
 import {displayPath} from '../lib/domain';
 import {icon} from '../lib/icons';
 import {t} from '../lib/i18n';
 import type {Entry} from '../lib/types';
 export let entry:Entry;
 export let onClose:()=>void;
</script>
<Modal label={$t('属性')} class="new-document-dialog" {onClose}>
 <div class="dialog-head"><h2>{$t('属性')}</h2><button class="icon-button" aria-label={$t('关闭')} on:click={onClose}>{@html icon('close')}</button></div>
 <div class="dialog-body">
  <strong>{entry.name}</strong>
  <dl>
   <dt>{$t('类型')}</dt><dd>{entryType(entry,$t)}</dd>
   {#if entry.size!==undefined}<dt>{$t('大小')}</dt><dd>{entrySize(entry.size)}{#if entry.size>=1024}<span>({entry.size.toLocaleString()} B)</span>{/if}</dd>{/if}
   <dt>{$t('修改时间')}</dt><dd>{entryTime(entry.modified_ms)}</dd>
   <dt>{$t('路径')}</dt><dd>{displayPath(entry.path)}</dd>
  </dl>
 </div>
</Modal>
<style>
 .dialog-body{user-select:text;-webkit-user-select:text;overflow-wrap:anywhere}
 dl{display:grid;grid-template-columns:auto minmax(0,1fr);gap:12px 20px;margin:18px 0 0}
 dt{color:var(--color-secondary)}
 dd{margin:0}
 dd span{margin-left:6px;color:var(--color-secondary)}
</style>
