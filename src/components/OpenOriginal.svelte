<script lang="ts">
 import {Button} from 'bits-ui';
 import {api} from '../lib/api';
 import {isHelpDocument} from '../lib/domain';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {web} from '../lib/web-connection';

 export let path:string;
 export let onError:(message:string)=>void;
 async function open(){
  try{await api('open_source_file',{path})}
  catch(error){onError($t(String(error)))}
 }
</script>

{#if !web&&!isHelpDocument(path)}
 <Button.Root type="button" class="icon-button open-original" aria-label={$t('打开原文件')} title={$t('打开原文件')} onclick={open}>{@html icon('externalLink')}</Button.Root>
{/if}
