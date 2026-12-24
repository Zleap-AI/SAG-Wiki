<script lang="ts">
 import {t} from '../lib/i18n';
 export let label:string;
 export let value:string;
 export let onChange:(value:string)=>void;
</script>

<div class="reading-options widths" role="group" aria-label={label}>
 {#each [['narrow','窄'],['standard','标准'],['wide','宽']] as [width,name]}
  <button type="button" aria-pressed={value===width} on:click={()=>onChange(width)}>{$t(name)}</button>
 {/each}
</div>
