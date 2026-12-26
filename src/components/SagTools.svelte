<script lang="ts">
 import {Collapsible} from 'bits-ui';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import catalog from '../lib/sag-tools.json';
 import local from '../lib/local-tools.json';
 import type {ModelProfile} from '../lib/types';
 import Switch from './ui/Switch.svelte';
 export let desktop=false;
 export let profile:ModelProfile|null=null;
 export let onChange:(value:ModelProfile)=>void=()=>{};
 const id='builtin:sag', localId='builtin:local';
 $:tools=[...catalog,...(desktop?local:[])].map(tool=>{
  const plainWrite=tool.name==='write' && profile?.markdown_writing_enabled===false;
  return {...tool,required:new Set<string>(plainWrite?['path','content']:tool.inputSchema.required),
   parameters:Object.entries(tool.inputSchema.properties).filter(([name])=>!plainWrite||name==='path'||name==='content')};
 });
 $:readTools=profile?.mcp_tools?.[id]??catalog.map(tool=>tool.name);
 $:localTools=profile?.mcp_tools?.[localId]??local.filter(tool=>tool.name!=='bash').map(tool=>tool.name);
 $:selected=desktop?[...readTools,...localTools]:readTools;
 $:enabled=profile?.sag2_enabled??true;
 function select(name:string,checked:boolean){
  if(!profile)return;
  const isLocal=local.some(tool=>tool.name===name);
  const current=isLocal?localTools:readTools;
  onChange({...profile,mcp_tools:{...profile.mcp_tools,[isLocal?localId:id]:checked?[...current,name]:current.filter(tool=>tool!==name)}});
 }
</script>
<div class="model-mcp-server sag-tools">
 <div class="setting-row"><div><strong>{$t("SAG（内置 MCP）")}</strong><p>{desktop?$t("文件和命令工具直接执行。更改或运行定时任务需确认。"):$t("本地文件检索、当前时间与计算，无需配置连接。")}</p></div>{#if profile}<Switch label={$t("启用 SAG 内置工具")} checked={enabled} onCheckedChange={checked=>onChange({...profile!,sag2_enabled:checked})}/>{/if}</div>
 {#if enabled||!profile}<Collapsible.Root class="model-tool-disclosure">
  <div class="model-tool-toolbar"><Collapsible.Trigger class="model-tool-toggle" aria-label={$t("SAG 的工具列表")}><span class="model-tool-chevron" aria-hidden="true">{@html icon('chevron')}</span><span>{$t("工具列表")}</span><small>{#if profile}{$t("共 {value0} 个工具 · 已启用 {value1} 个",{value0:tools.length,value1:selected.length})}{:else}{$t("共 {value0} 个工具",{value0:tools.length})}{/if}</small></Collapsible.Trigger></div>
  <Collapsible.Content class="model-tool-content"><div class="model-mcp-tools">
   {#each tools as tool(tool.name)}<div class="setting-row"><div><strong>{tool.name}</strong><p>{tool.name==='search'?$t("按问题搜索知识库，返回相关原文。"):tool.name==='tasks'?$t('查询和管理定时写作任务，查看运行记录。'):$t(tool.description)}</p><p class="settings-help">{$t("参数")}: {tool.parameters.map(([name,definition])=>`${name}${tool.required.has(name)?'*':''}${'default' in definition?`=${definition.default}`:''}`).join(' · ')}</p></div>{#if profile}<Switch label={$t("启用 SAG / {value0}",{value0:tool.name})} checked={selected.includes(tool.name)} onCheckedChange={checked=>select(tool.name,checked)}/>{/if}</div>{/each}
  </div></Collapsible.Content>
 </Collapsible.Root>{/if}
</div>
