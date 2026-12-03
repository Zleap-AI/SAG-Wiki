<script lang="ts">
 import {onMount} from 'svelte';
 import {subscribeDataChanges} from '../lib/data-changes';
 import {Button} from 'bits-ui';
 import {api} from '../lib/api';
 import {t} from '../lib/i18n';
 import {displayPath} from '../lib/domain';
 import {web} from '../lib/web-connection';
 const listCommand=web?'removed_files':'list_removed_directories';
 const label=web?'已移除的文件':'已移除的文件和文件夹';
 let paths:string[]=[],loading=true,pending='',error='',notice='';
 onMount(()=>{
  let active=true,unlisten:(()=>void)|undefined;
  async function load(){const next=await api<string[]>(listCommand);if(active)paths=next;}
  void subscribeDataChanges(()=>{void load().catch(e=>error=String(e))}).then(stop=>{if(active)unlisten=stop;else stop()}).catch(e=>error=String(e));
  void load().catch(e=>error=String(e)).finally(()=>loading=false);
  return()=>{active=false;unlisten?.();};
 });
 async function restore(path:string){
  pending=path;error='';notice='';
  try{await api(web?'restore_removed_file':'add_root',{path});paths=await api<string[]>(listCommand);notice=$t('已恢复，正在重新索引。');}
  catch(e){error=String(e);}finally{pending='';}
 }
</script>
<section class="removed-directories" aria-label={$t(label)}>
 <header class="settings-group-heading"><div><h3>{$t(label)}</h3><p class="settings-help">{$t(web?'这些文件已从知识库中移除，原文件仍保留。':'这些文件和文件夹不显示在知识库中，也不参与搜索。本地原文件始终保留。')}</p></div></header>
 <div class="settings-group">
 {#if loading}<p class="settings-help">{$t('正在读取…')}</p>
 {:else if !paths.length}<p class="settings-help removed-empty">{$t(web?'暂无已移除的文件。':'暂无已移除的文件和文件夹。')}</p>
 {:else}{#each paths as path(path)}<div class="setting-row"><code>{displayPath(path)}</code><Button.Root type="button" class="outline" disabled={!!pending} onclick={()=>restore(path)}>{$t(pending===path?'正在恢复…':web?'恢复文件':'恢复')}</Button.Root></div>{/each}{/if}
 {#if notice}<p class="settings-help" role="status">{notice}</p>{/if}
 {#if error}<p class="form-error" role="alert">{$t(error)}</p>{/if}
 </div>
</section>
<style>
 .settings-group>p{margin:0;padding:15px 17px}.removed-directories .setting-row{gap:16px}.setting-row code{overflow-wrap:anywhere;min-width:0;font:11px/1.6 var(--font-mono);color:var(--color-secondary)}
 .setting-row :global(button){flex-shrink:0}
</style>
