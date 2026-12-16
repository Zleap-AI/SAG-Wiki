<script lang="ts">
 import {t} from '../lib/i18n';
 import {dollars,requestCost,trialCost,type PriceList} from '../lib/model-prices';
 import type {TrialEstimate} from '../lib/scheduled-tasks';
 import type {AnswerContext} from '../lib/types';

 export let prices:PriceList|undefined;
 export let model='';
 export let context:AnswerContext|null=null;
 export let trial:TrialEstimate|null=null;
 $:cost=!prices?null:trial?trialCost(prices,trial):context&&context.output_tokens!=null
  ?requestCost(prices,model,context.input_tokens??context.estimated_input,context.output_tokens):null;
</script>

{#if trial}
 {#if cost!==null}
  <div class="trial-cost"><span>{$t('预估费用')}</span><strong>{dollars(cost)}</strong></div>
  <small>{$t('按每次用满输出预留估算，包含摘要再次输入的费用。实际费用以服务商账单为准。')}</small>
 {:else}
  <small>{$t('输入估算包含资料和提示词，不含模型生成的摘要和正文。')}</small>
 {/if}
{:else if cost!==null}
  <span class="model-cost" title={model}>{' · '}{$t('预估费用')} {dollars(cost)}</span>
{/if}

<style>
 .model-cost{white-space:nowrap;font-variant-numeric:tabular-nums}
 .trial-cost{display:flex;justify-content:space-between;gap:16px;border-top:1px solid var(--color-rule);padding-top:13px;color:var(--color-ink)}
 .trial-cost strong{font-weight:600;font-variant-numeric:tabular-nums}
 small{line-height:1.6}
</style>
