<script lang="ts">
 import type {SiteTheme} from '../lib/domain';
 import {icon} from '../lib/icons';
 import {t} from '../lib/i18n';

 export let title:string;
 export let subtitle:string;
 export let articles:string[];
 export let theme:SiteTheme;
 export let avatar:string;
</script>

{#snippet artwork(i:number)}
 <svg class="art" viewBox="0 0 180 100" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
  {#if i===0}
   <rect width="180" height="100" fill="#a7d6e3"/>
   <circle cx="130" cy="28" r="14" fill="#fff6d3"/>
   <path d="M0 30L37 39 61 35 88 48 127 43 158 49 180 44V68H0" fill="#76a5b1"/>
   <path d="M0 53H180V100H0" fill="#488fa1"/>
   <path d="M0 80Q60 55 113 63T180 61V100H0" fill="#60b9bd"/>
   <path d="M0 19L32 33 36 50 58 55 76 73 101 85 0 96" fill="#2d6265"/>
   <path d="M0 51L35 66 64 69 101 85 132 100H0" fill="#769462"/>
   <path d="M0 78L30 72 72 83 105 100H0" fill="#214d49"/>
   <path d="M26 41L29 13H34L37 44Z" fill="#fff9e9"/>
   <path d="M26 15L31 9 37 15V18H26Z" fill="#bd5436"/>
   <path d="M124 78L135 61V78ZM137 67L144 78H137Z" fill="#fff"/>
   <path d="M123 80H145L141 83H127Z" fill="#285369"/>
   <path d="M107 60h28m-5 4h15m-48 8h16m42 17h13" stroke="#d8f3ea" stroke-width="1.5"/>
  {:else if i===1}
   <rect width="180" height="100" fill="#efb091"/>
   <circle cx="75" cy="40" r="21" fill="#fff0b0"/>
   <path d="M0 34L31 45 56 52 85 55 141 32 180 41V72H0" fill="#b47f7e"/>
   <path d="M0 55H180V100H0" fill="#747da1"/>
   <path d="M51 59h49M60 65h29M69 71h14M62 78h25M66 85h18" stroke="#f5c08d" stroke-width="3"/>
   <path d="M180 14L148 25 141 45 111 53 108 65 180 69M0 40L43 53 52 64 0 62" fill="#45476c"/>
   <path d="M180 55L155 68 131 72 90 100H180M0 68L17 81 43 86 66 100H0" fill="#243450"/>
  {:else}
   <rect width="180" height="100" fill="#e3e7dc"/>
   <path d="M0 54L47 18 64 30 98 6 165 57 180 53V100H0" fill="#96acb0"/>
   <path d="M71 25L98 6 122 25 103 19 96 29 88 19Z" fill="#fff"/>
   <path d="M0 35L40 57 92 60 127 51 180 25V100H0" fill="#537d79"/>
   <path d="M0 63H180V100H0" fill="#91bdb4"/>
   <path d="M0 78L49 66 37 57 29 68 17 40 6 61 0 55M180 34L170 50 161 29 144 65 131 47 118 77 180 94V100H130L0 89V100H180" fill="#28575a"/>
  {/if}
 </svg>
{/snippet}

<div class="browser" role="img" aria-label={$t('预览')+' · '+title}>
 <div class="bar"><i></i><i></i><i></i><span>sag.wiki</span></div>
 {#key theme}
  <div class="site" class:docs={theme==='docs'} class:blog={theme==='blog'}>
   <div class="mast">
    <span class="brand">
     {#if avatar.startsWith('data:image/')}<img src={avatar} alt=""/>
     {:else if avatar}{avatar}
     {:else}{@html icon('folder')}{/if}
    </span>
    <div class="site-title">
     <strong>{title}</strong>
     {#if subtitle}<small>{subtitle}</small>{/if}
    </div>
    {@html icon('rss')}
   </div>
   {#if theme==='docs'}
    <div class="reader">
     <div class="tree">
      {#each articles as article}
       <div>{@html icon('file')}<b>{article}</b></div>
      {/each}
     </div>
     <div class="paper">
      <strong>{articles[0] || title}</strong>
      <div class="lines"></div>
      {@render artwork(0)}
      <div class="lines"></div>
     </div>
    </div>
   {:else}
    <div class="posts">
     {#each articles as article,i}
      <div class="post">
       {@render artwork(i)}
       <div><b>{article}</b><div class="lines"></div></div>
      </div>
     {/each}
    </div>
   {/if}
  </div>
 {/key}
</div>

<style>
 .browser{background:var(--color-paper);border:1px solid var(--color-rule);border-radius:10px;overflow:hidden;box-shadow:0 3px 10px #00000007;min-width:0}
 .bar{display:flex;align-items:center;gap:4px;height:27px;background:var(--color-panel);padding:0 10px;position:relative;border-bottom:1px solid var(--color-rule)}
 .bar i{background:var(--color-muted);opacity:.46;border-radius:50%;width:6px;height:6px}
 .bar span{position:absolute;inset-inline:0;text-align:center;font-size:10px;color:var(--color-secondary)}
 .site{height:252px;overflow:hidden;animation:appear .18s ease-out}
 .mast{display:flex;align-items:center;gap:9px;padding:14px 20px 12px}
 .site-title{min-width:0;flex:1}
 .mast :global(svg){width:13px;height:13px;flex:none;color:var(--color-secondary)}
 .brand{display:grid;place-items:center;width:32px;height:32px;flex:none;border-radius:8px;font-size:23px;background:var(--color-panel);overflow:hidden}
 .brand img{width:100%;height:100%;object-fit:cover}
 .brand :global(svg){width:17px;height:17px}
 strong,b,small{display:block;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 strong{font-size:16px;font-weight:650;line-height:1.35}
 small{font-size:10px;color:var(--color-secondary);margin-top:2px}
 b{font-weight:600;font-size:11px;line-height:1.5}
 .posts{margin:0 20px}
 .post{display:flex;align-items:center;flex-direction:row-reverse;gap:16px;padding:9px 0;border-top:1px solid var(--color-rule)}
 .post>div{min-width:0;flex:1}
 .art{display:block;width:100%;height:84px;border-radius:4px}
 .post .art{width:68px;height:38px}
 .lines{height:10px;background:linear-gradient(var(--color-rule) 0 0) left top/94% 3px no-repeat,linear-gradient(var(--color-rule) 0 0) left bottom/65% 3px no-repeat;margin-top:6px}
 .blog .posts{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px 12px}
 .blog .post{display:block;border:none;padding:0}
 .blog .art{width:100%;height:56px;margin-bottom:4px}
 .blog .post:first-child{display:grid;grid-template-columns:1.2fr 1fr;gap:12px;grid-column:1/-1}
 .blog .post:first-child .art{height:74px;margin:0}
 .blog .post:first-child b{font-size:13px}
 .blog .post:not(:first-child) .lines{display:none}
 .docs .mast{border-bottom:1px solid var(--color-rule);padding-left:14px}
 .docs strong{font-size:13px}
 .reader{display:grid;grid-template-columns:34% minmax(0,1fr)}
 .tree{background:var(--color-panel);padding:12px 6px;border-right:1px solid var(--color-rule);min-height:210px}
 .tree div{display:flex;align-items:center;gap:5px;padding:5px 6px;color:var(--color-secondary)}
 .tree :global(svg){flex:none;width:11px;height:11px}
 .tree b{font-weight:500;font-size:10px}
 .tree div:first-child{background:var(--color-selected);color:var(--color-ink);border-radius:4px}
 .paper{padding:16px}
 .paper .art{margin:12px 0}
 @keyframes appear{from{opacity:.4;transform:translateY(3px)}}
 @media(prefers-reduced-motion:reduce){.site{animation:none}}
</style>
