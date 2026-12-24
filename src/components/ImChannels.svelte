<script lang="ts">
 import {onDestroy,onMount} from 'svelte';
 import {Button} from 'bits-ui';
 import Input from './ui/Input.svelte';
 import {t} from '../lib/i18n';
 import {
  imChannelsStatus,imChannelSave,imChannelStart,imChannelStop,onImMessage,onImReceiverStatus,
  type ImChannelId,type ImChannelDescribe,type ImChannelsStatus,type ImMessageEvent,type ImReceiverStatusEvent
 } from '../lib/im-channels';

 type FieldDef={key:string;label:string;secret?:boolean;placeholder?:string};
 type ChannelDef={id:ImChannelId;label:string;hint:string;fields:FieldDef[]};
 const channels:ChannelDef[]=[
  {id:'feishu',label:'飞书 / Lark',hint:'自建应用凭证；保存后「启动接收」即建立 WebSocket 长连接，无需回调地址与公网。',fields:[
   {key:'appId',label:'App ID',placeholder:'cli_xxxxxxxx'},
   {key:'appSecret',label:'App Secret',secret:true},
   {key:'baseUrl',label:'开放平台地址（可选）',placeholder:'https://open.feishu.cn（Lark 国际版可改）'},
  ]},
  {id:'wecom',label:'企业微信',hint:'应用凭证用于收发；回调 Token 与 EncodingAESKey 用于接收（平台需能访问本机回调地址）。',fields:[
   {key:'corpid',label:'企业 ID（corpid）'},
   {key:'corpsecret',label:'应用 Secret',secret:true},
   {key:'agentid',label:'应用 AgentId'},
   {key:'callbackToken',label:'回调 Token',secret:true},
   {key:'aesKey',label:'EncodingAESKey',secret:true},
  ]},
  {id:'dingtalk',label:'钉钉',hint:'群机器人 Webhook 用于发送；应用 AppSecret 与 EncodingAESKey 用于接收回调。',fields:[
   {key:'webhook',label:'机器人 Webhook',placeholder:'https://oapi.dingtalk.com/robot/send?access_token=…'},
   {key:'appSecret',label:'应用 AppSecret',secret:true},
   {key:'aesKey',label:'EncodingAESKey',secret:true},
  ]},
 ];
 let status:ImChannelsStatus|null=null;
 let loaded=false;
 let drafts:Record<string,string>={};
 let busyChannel:string|null=null;
 let error='',notice='';
 let messages:ImMessageEvent[]=[];
 let receivers:Record<string,ImReceiverStatusEvent>={};
 let unsubscribes:Array<()=>void>=[];

 $:describe=(status?.describe??{}) as Record<ImChannelId,ImChannelDescribe>;
 $:running=(status?.running??[]) as string[];
 function draftKey(channel:ImChannelId,field:string){return `${channel}|${field}`}
 function setDraft(key:string,value:string){drafts={...drafts,[key]:value}}
 async function refresh(){
  try{status=await imChannelsStatus();error='';}
  catch(reason){error=$t(String(reason));}
  finally{loaded=true;}
 }
 onMount(()=>{
  void refresh();
  void Promise.all([onImMessage(payload=>{messages=[payload,...messages].slice(0,20)}),onImReceiverStatus(payload=>{
   receivers={...receivers,[payload.channel]:payload};
   if(payload.listening&&payload.ok)void refresh();
   else if(!payload.ok&&payload.error)error=$t(payload.error);
  })]).then(unsubs=>{unsubscribes.push(...unsubs)});
 });
 onDestroy(()=>{for(const unsubscribe of unsubscribes)unsubscribe()});
 async function save(channel:ImChannelId){
  busyChannel=channel;error='';notice='';
  try{
   const def=channels.find(item=>item.id===channel)!;
   const config:Record<string,string>={};
   for(const field of def.fields){const value=drafts[draftKey(channel,field.key)]?.trim()??'';if(value)config[field.key]=value;}
   await imChannelSave(channel,config);
   notice=$t('{value0} 配置已保存',{value0:def.label});
   await refresh();
  }catch(reason){error=$t(String(reason));}
  finally{busyChannel=null;}
 }
 async function start(channel:ImChannelId){
  busyChannel=channel;error='';notice='';
  try{await imChannelStart(channel);notice=$t('{value0} 接收已启动',{value0:channel});await refresh();}
  catch(reason){error=$t(String(reason));await refresh();}
  finally{busyChannel=null;}
 }
 async function stop(channel:ImChannelId){
  busyChannel=channel;error='';notice='';
  try{await imChannelStop(channel);notice=$t('{value0} 接收已停止',{value0:channel});await refresh();}
  catch(reason){error=$t(String(reason));}
  finally{busyChannel=null;}
 }
 function formatTime(ts:number){try{return new Date(ts).toLocaleTimeString()}catch{return ''}}
</script>

<div class="im-channels">
 <p class="settings-help im-intro">{$t('三端接入均不需要扫码：在对应开放平台创建应用后，把凭证填入下方并保存，点击「启动接收」即可。飞书为长连接，直接可用；企微/钉钉依赖平台回调，回调地址需能被平台访问（本机 127.0.0.1 仅限本地自测，公网环境请自行暴露端口）。')}</p>
 {#if !loaded}
  <p class="settings-help">{$t('正在读取渠道状态…')}</p>
 {:else if status}
  {#if status.fileError}
   <div class="im-feedback im-error" role="alert"><strong>{$t('配置文件无法读取')}</strong><p>{status.fileError}</p></div>
  {/if}
  {#each channels as channel (channel.id)}
   {@const info=describe[channel.id]}
   {@const receiver=receivers[channel.id]}
   <section class="settings-group im-channel" data-configured={info?.configured??false} data-running={running.includes(channel.id)}>
    <header class="im-channel-head">
     <div>
      <h3>{channel.label}</h3>
      <p class="settings-help">{channel.hint}</p>
     </div>
     <span class="im-badge" data-on={running.includes(channel.id)}>
      {running.includes(channel.id)?$t('接收中'):(info?.configured?$t('已配置'):$t('未配置'))}
     </span>
    </header>
    {#each channel.fields as field (field.key)}
     <label class="field-label">{field.label}
      <Input
       type={field.secret?'password':'text'}
       value={drafts[draftKey(channel.id,field.key)]??''}
       oninput={event=>setDraft(draftKey(channel.id,field.key),event.currentTarget.value)}
       placeholder={field.secret?$t('留空＝清除该字段'):field.placeholder??''}
       autocomplete="off"
       spellcheck="false"
      />
     </label>
    {/each}
    <div class="im-actions">
     <Button.Root type="button" class="outline" disabled={busyChannel===channel.id} onclick={()=>save(channel.id)}>
      {busyChannel===channel.id?$t('处理中…'):$t('保存')}
     </Button.Root>
     {#if running.includes(channel.id)}
      <Button.Root type="button" class="outline" disabled={busyChannel===channel.id} onclick={()=>stop(channel.id)}>{$t('停止接收')}</Button.Root>
     {:else}
      <Button.Root type="button" class="primary" disabled={busyChannel===channel.id||!info?.configured} onclick={()=>start(channel.id)}>{$t('启动接收')}</Button.Root>
     {/if}
    </div>
    {#if receiver?.url}<p class="settings-help">{$t('回调地址')}：<code>{receiver.url}</code></p>{/if}
    {#if receiver?.hint}<p class="settings-help">{receiver.hint}</p>{/if}
   </section>
  {/each}
  <section class="settings-group im-messages">
   <h3>{$t('收到的消息')}</h3>
   {#if messages.length===0}
    <p class="settings-help">{$t('启动接收后，收到消息会显示在这里。')}</p>
   {:else}
    <ul class="im-message-list">
     {#each messages as message ((message.ts+'-'+message.messageId+'-'+message.text))}
      <li>
       <div class="im-message-meta"><span class="im-message-channel">{message.channel}</span><strong>{message.senderId}</strong><time>{formatTime(message.ts)}</time></div>
       <p>{message.text}</p>
      </li>
     {/each}
    </ul>
   {/if}
  </section>
 {/if}
 {#if error}<div class="im-feedback im-error" role="alert"><strong>{$t('操作未完成')}</strong><p>{error}</p></div>{/if}
 {#if notice}<div class="im-feedback im-notice" role="status">{notice}</div>{/if}
</div>

<style>
 .im-intro{margin:0 0 8px}
 .im-channel{display:flex;flex-direction:column;gap:10px}
 .im-channel-head{display:flex;justify-content:space-between;align-items:flex-start;gap:12px}
 .im-channel-head h3{margin:0}
 .im-channel-head .settings-help{margin:4px 0 0}
 .im-badge{flex:none;font-size:12px;padding:2px 10px;border-radius:999px;border:1px solid currentColor;opacity:.75}
 .im-badge[data-on="true"]{opacity:1;color:#2f9e6e;border-color:#2f9e6e}
 .im-actions{display:flex;gap:8px;flex-wrap:wrap}
 .im-feedback{border-radius:8px;padding:8px 12px;font-size:13px}
 .im-error{color:#c0392b;background:rgba(192,57,43,.08)}
 .im-error p{margin:4px 0 0}
 .im-notice{color:#2f9e6e;background:rgba(47,158,110,.1)}
 .im-messages ul{margin:0;padding:0;list-style:none;display:flex;flex-direction:column;gap:8px;max-height:280px;overflow:auto}
 .im-messages li{border:1px solid rgba(128,128,128,.25);border-radius:8px;padding:8px 10px}
 .im-messages li p{margin:4px 0 0;white-space:pre-wrap;word-break:break-word}
 .im-message-meta{display:flex;gap:8px;align-items:baseline;font-size:12px}
 .im-message-channel{padding:1px 6px;border-radius:4px;background:rgba(54,102,186,.12);color:#3666ba}
 .im-message-meta time{margin-left:auto;opacity:.6}
 code{word-break:break-all}
</style>
