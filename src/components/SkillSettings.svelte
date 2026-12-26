<script lang="ts">
 import {DropdownMenu} from 'bits-ui';
 import {t} from '../lib/i18n';
 import {icon} from '../lib/icons';
 import {importSkill} from '../lib/skill-import';
 import type {CustomSkill,ModelProfile} from '../lib/types';
 import Switch from './ui/Switch.svelte';

 export let skills:CustomSkill[]=[];
 export let profiles:Record<string,ModelProfile>;
 export let model:string;
 export let importing=false;
 let file:HTMLInputElement,folder:HTMLInputElement,error='';
 function toggle(target:string,name:string,on:boolean){
  const enabled=profiles[target].enabled_skills??[];
  profiles[target].enabled_skills=on?[...enabled,name]:enabled.filter(id=>id!==name);
 }
 async function pick(input:HTMLInputElement){
  const files=Array.from(input.files!);
  input.value='';
  if(!files.length)return;
  const target=model;
  importing=true;
  error='';
  try{
   const skill=await importSkill(files,input===folder);
   if(skill.name==='markdown-writing'||skills.some(item=>item.name===skill.name)){
    error=$t('已存在同名技能，请先移除或修改名称');
    return;
   }
   skills=[...skills,skill];
   toggle(target,skill.name,true);
  }catch(e){error=$t(e instanceof Error?e.message:String(e))}
  finally{importing=false}
 }
 function remove(name:string){
  error='';
  skills=skills.filter(item=>item.name!==name);
  for(const id in profiles)if(profiles[id].enabled_skills?.includes(name))toggle(id,name,false);
 }
</script>
<div class="skill-heading">
 <h3 class="settings-section-title">{$t('技能设置')}</h3>
 <input bind:this={file} type="file" hidden accept=".md" aria-label="SKILL.md" on:change={()=>pick(file)}/>
 <input bind:this={folder} type="file" hidden webkitdirectory aria-label={$t('技能文件夹')} on:change={()=>pick(folder)}/>
 <DropdownMenu.Root>
  <DropdownMenu.Trigger disabled={importing} class="outline skill-import">{@html icon('plus')}{$t('导入技能')}{@html icon('down')}</DropdownMenu.Trigger>
  <DropdownMenu.Portal>
   <DropdownMenu.Content class="ui-select-menu skill-import-menu" align="end" sideOffset={4}>
    <DropdownMenu.Item class="ui-select-option" onSelect={()=>file.click()}>{@html icon('file')}SKILL.md</DropdownMenu.Item>
    <DropdownMenu.Item class="ui-select-option" onSelect={()=>folder.click()}>{@html icon('folder')}{$t('技能文件夹')}</DropdownMenu.Item>
   </DropdownMenu.Content>
  </DropdownMenu.Portal>
 </DropdownMenu.Root>
</div>
{#if error}<p class="form-error" role="alert">{error}</p>{/if}
<section class="settings-group model-skill-settings">
 <div class="setting-row">
  <div><strong>{$t('Markdown 写作')}</strong><p>{$t('自动匹配写作请求，也可输入 / 手动选择。')}</p></div>
  <Switch label={$t('Markdown 写作')} checked={profiles[model].markdown_writing_enabled??true} onCheckedChange={enabled=>profiles[model].markdown_writing_enabled=enabled}/>
 </div>
 {#each skills as skill (skill.name)}
  <div class="setting-row">
   <div><strong>{skill.name}</strong><p>{skill.description}</p></div>
   <div class="skill-actions">
    <button type="button" class="icon-button" title={$t('移除技能 {value0}',{value0:skill.name})} aria-label={$t('移除技能 {value0}',{value0:skill.name})} on:click={()=>remove(skill.name)}>{@html icon('delete')}</button>
    <Switch label={skill.name} checked={profiles[model].enabled_skills?.includes(skill.name)??false} onCheckedChange={enabled=>toggle(model,skill.name,enabled)}/>
   </div>
  </div>
 {/each}
</section>
<style>
 .skill-heading,.skill-actions{display:flex;align-items:center;gap:10px}
 .skill-heading{justify-content:space-between;margin-bottom:10px}
 .skill-heading .settings-section-title{margin:0}
 .skill-heading :global(.skill-import){display:inline-flex;align-items:center;gap:5px;min-height:30px}
 .skill-actions{flex-shrink:0}
 .skill-actions button:hover{color:var(--color-danger)}
 .setting-row>div:first-child{overflow-wrap:anywhere}
 .setting-row p{display:-webkit-box;-webkit-line-clamp:3;line-clamp:3;-webkit-box-orient:vertical;overflow:hidden}
 .form-error{margin:0 0 10px}
 :global(.ui-select-menu.skill-import-menu){z-index:95;min-width:160px}
 :global(.skill-import-menu .ui-select-option){justify-content:flex-start;gap:8px}
</style>
