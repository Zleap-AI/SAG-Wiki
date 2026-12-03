<script lang="ts">
 import {api} from '../lib/api';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import type {ChatImage} from '../lib/types';
 export let images:ChatImage[]=[];
 let sources:Record<string,string>={},failed:Record<string,boolean>={},loading=new Set<string>();
 $:ids=images.map(image=>image.id).join('|');
 $:if(ids)void hydrate();
 async function hydrate(){
  for(const image of images){
   if(!image.path||sources[image.id]||failed[image.id]||loading.has(image.id))continue;
   loading.add(image.id);
   try{const source=await api<string>('load_image',{path:image.path});sources={...sources,[image.id]:source};}
   catch{failed={...failed,[image.id]:true};}
   finally{loading.delete(image.id);}
  }
 }
</script>

{#if images.length}
<div class="chat-image-grid" aria-label={$t('照片附件')}>
 {#each images as image (image.id)}
  {#if sources[image.id]}<img src={sources[image.id]} alt={image.name} title={image.name} loading="lazy"/>
  {:else if failed[image.id]}<span class="chat-image-missing" title={$t('无法加载照片')}>{@html icon('image')}</span>
  {:else}<span class="chat-image-pending" aria-label={$t('正在加载照片')}></span>{/if}
 {/each}
</div>
{/if}

<style>
 .chat-image-grid{display:flex;flex-wrap:wrap;gap:8px;margin:8px 0}
 .chat-image-grid img{display:block;width:auto;max-width:min(220px,100%);max-height:160px;border-radius:10px;border:1px solid var(--color-rule);object-fit:cover;background:var(--color-panel)}
 .chat-image-pending,.chat-image-missing{display:grid;place-items:center;width:120px;height:90px;border-radius:10px;border:1px solid var(--color-rule);background:var(--color-panel);color:var(--color-secondary)}
 .chat-image-pending::after{content:'';width:15px;height:15px;border:2px solid var(--color-rule);border-top-color:var(--color-secondary);border-radius:50%;animation:chat-image-spin .8s linear infinite}
 @keyframes chat-image-spin{to{transform:rotate(360deg)}}
 @media(prefers-reduced-motion:reduce){.chat-image-pending::after{animation:none}}
</style>
