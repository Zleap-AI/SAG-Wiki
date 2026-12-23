<script lang="ts">
 import {onMount} from 'svelte';
 import {convertFileSrc} from '@tauri-apps/api/core';
 import {api} from '../lib/api';
 import {requestId} from '../lib/web-connection';
 import {t} from '../lib/i18n';

 export let path:string;
 export let kind:'audio'|'video';
 let url='',error='';
 onMount(()=>{
  const id=requestId();
  let disposed=false;
  const close=()=>api('close_media_preview',{id}).catch(console.error);
  api<void>('open_media_preview',{path,id}).then(()=>{
   if(disposed)void close();
   else url=convertFileSrc(id,'sag-media');
  }).catch(failure=>error=String(failure));
  return ()=>{
   disposed=true;
   if(url)void close();
  };
 });
</script>
<div class="media-preview">
 {#if error}
  <p role="alert">{$t(error)}</p>
 {:else if !url}
  <p role="status">{$t('正在读取文件…')}</p>
 {:else if kind==='audio'}
  <audio controls src={url} on:error={()=>error='无法播放此媒体文件。'}></audio>
 {:else}
  <!-- svelte-ignore a11y_media_has_caption (local file preview without a separate subtitle file) -->
  <video controls playsinline src={url} on:error={()=>error='无法播放此媒体文件。'}></video>
 {/if}
</div>
<style>
 .media-preview{display:flex;align-items:center;justify-content:center;flex-direction:column;gap:12px;flex:auto;min-height:0;padding:0 18px 18px}
 audio{width:min(100%,540px)}
 video{width:100%;max-height:calc(85dvh - 90px);min-height:0;border-radius:8px}
</style>
