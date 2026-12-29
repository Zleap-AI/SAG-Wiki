// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import FolderPicker from '../src/components/FolderPicker.svelte';
import {syncError} from '../src/lib/folder-sync';
const {invoke,open}=vi.hoisted(()=>({invoke:vi.fn(),open:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open}));
vi.mock('@tauri-apps/api/event',()=>({listen:vi.fn(async()=>()=>{})}));
vi.mock('@tauri-apps/api/window',()=>({getCurrentWindow:()=>({onCloseRequested:async()=>()=>{}})}));
const sid='AAAAAAAAAAAAAAAAAAAAAA',link='https://sag.wiki/s/'+sid,code='ABCDE-FGHJK-LMNPQ-RSTUV-WXYZ23';
const space={name:'项目资料',manager:false,sid,mode:'one',path:null};
const plan={recovery_due:false,paused:false,manual:false,queue:[],waiting:false,report:null,error:null,last:null,next:null};
const active={...space,path:'/工作/项目资料',files:3,bytes:129000,missing:false,plan,conflicts:0};
const owner={...active,manager:true,mode:'two' as const};
let app:ReturnType<typeof mount>|undefined;
const onClose=vi.fn(),onJoined=vi.fn();
function mockSync(actions:Record<string,unknown>){
 invoke.mockImplementation(async(command,{request}={})=>{
   if(command==='browse_folders')return {path:'/工作',parent:'/',home:'/工作',folders:[]};
   if(command!=='folder_sync')throw Error(command);
   if(!(request.op in actions))throw Error('Unexpected '+request.op);
   const result=actions[request.op];
   return structuredClone(typeof result==='function'?await result(request):result);
 });
}
function ops(){return invoke.mock.calls.filter(c=>c[0]==='folder_sync').map(c=>c[1].request)}
const all=(selector:string)=>Array.from(document.querySelectorAll<HTMLElement>(selector));
const button=(text:string)=>all('button').find(b=>b.textContent?.trim()===text||b.getAttribute('aria-label')===text) as HTMLButtonElement;
async function click(text:string){await vi.waitFor(()=>expect(button(text)?.disabled,'Button '+text).toBe(false));button(text).click();await tick()}
async function type(label:string,value:string){const input=Array.from(document.querySelectorAll<HTMLInputElement>('input[aria-label="'+label+'"]')).find(el=>!el.closest('[hidden]'))!;input.value=value;input.dispatchEvent(new Event('input',{bubbles:true}));await tick()}
const text=()=>document.body.textContent||'';
it('区分旧版同步密钥迁移和本机密钥文件异常',()=>{
 expect(syncError('key_store_unavailable')).toBe('无法读取旧版同步密钥，请检查系统钥匙串权限。');
 expect(syncError(new Error('local_key_unavailable'))).toBe('本机同步密钥不可用，请检查文件权限或恢复原密钥文件。');
});
beforeEach(()=>{vi.clearAllMocks();document.body.innerHTML=''});
afterEach(async()=>{if(app)await unmount(app);app=undefined;document.body.innerHTML=''});
it('新建文件夹第四个标签支持键盘和完整邀请粘贴，确认后才兑换，建议不重名位置',async()=>{
 const path='/工作/项目资料 (2)';
 mockSync({join:space,suggest:{name:'项目资料 (2)',cloud:true},bind:{...space,path},list:[{...active,path}],sync:{sent:0,received:1}});
 app=mount(FolderPicker,{target:document.body,props:{onClose,onJoined,initialDirectory:'/工作',roots:[],onAdd:vi.fn()}});
 await tick();
 const tabs=all('[role=tab]');
 expect(tabs.map(t=>t.textContent?.trim())).toEqual(['新建文件夹','导入数据','接收分享','加入同步']);
 tabs[0].dispatchEvent(new KeyboardEvent('keydown',{key:'End',bubbles:true,cancelable:true}));await tick();
 expect(button('端到端加密')).toBeTruthy();
 const input=document.querySelector('[aria-label="同步链接"]')!;
 const paste=new Event('paste',{bubbles:true,cancelable:true});
 Object.defineProperty(paste,'clipboardData',{value:{getData:()=>link+'\n'+code}});
 input.dispatchEvent(paste);await tick();
 expect(ops()).toEqual([]);
 await click('验证并加入');
 await vi.waitFor(()=>expect(document.querySelector<HTMLInputElement>('.join-sync input[aria-label="文件夹名称"]')?.value).toBe('项目资料 (2)'));
 expect(ops()[0]).toEqual({op:'join',link,code,directory:'/工作'});
 expect(button('端到端加密')).toBeTruthy();
 expect(text()).toContain('此目录位于云盘内');
 expect(ops()).toContainEqual({op:'suggest',sid,directory:'/工作'});
 expect(text()).toContain('单向同步');
 expect(ops().some(x=>x.op==='bind')).toBe(false);
 await click('开始同步');
 await vi.waitFor(()=>expect(onJoined).toHaveBeenCalledWith(path));
 expect(ops()).toContainEqual({op:'bind',sid,directory:'/工作',name:'项目资料 (2)'});
 expect(ops()).toContainEqual({op:'sync',sid});
 expect(onClose).toHaveBeenCalled();
});

import FolderSyncDialog from '../src/components/FolderSyncDialog.svelte';
import {refreshSpaces} from '../src/lib/folder-sync';
const service={manager:true,mode:'two',devices:[{device:'DEVICE1',manager:true,note:'',seen:100}],invites:[],epoch:1,bytes:300,files:3};
async function manage(actions:Record<string,unknown>={},props:Record<string,unknown>={}){
 mockSync({list:[owner],status:service,...actions});
 await refreshSpaces();
 app=mount(FolderSyncDialog,{target:document.body,props:{path:active.path,sid,onClose,...props}});
 await vi.waitFor(()=>expect(ops().some(x=>x.op==='status')).toBe(true));
 await tick();
}
it('管理首页突出文件夹和同步状态，展开后再显示设备、恢复和关闭操作',async()=>{
 await manage({list:[{...owner,plan:{...plan,last:1920000000,next:1920003600}}]});
 expect(document.querySelector('.sync-dialog h2')?.textContent).toBe('管理同步');
 expect(button('端到端加密')).toBeTruthy();
 expect(document.querySelector('.sync-dialog .folder-title')?.textContent).toContain('项目资料');
 expect(document.querySelector('.sync-activity [role=status]')?.textContent).toBe('已同步');
 expect(button('立即同步')?.disabled).toBe(false);
 expect(text()).not.toContain(link);
 expect(text()).not.toContain('创建者 · 本机');
 expect(button('导出恢复凭据')).toBeUndefined();
 expect(button('关闭同步')).toBeUndefined();
 await click('已加入的设备');
 expect(text()).toContain('创建者 · 本机');
 await click('更多选项');
 expect(button('导出恢复凭据')).toBeTruthy();
 await click('关闭同步');
 expect(text()).toContain('链接和授权码立即失效');
 expect(ops().some(o=>o.op==='close')).toBe(false);
});
it('19 台设备和 19 个待使用授权码仍可邀请，两个限额分别计算',async()=>{
 const devices=Array.from({length:19},(_,i)=>({...service.devices[0],device:'device'+i,manager:i===0}));
 const expires=Math.floor(Date.now()/1000)+3600;
 const invites=Array.from({length:19},(_,i)=>({iid:'code'+i,expires}));
 await manage({status:{...service,devices,invites}});
 expect(button('邀请设备').disabled).toBe(false);
 await click('已加入的设备');
 expect(text()).toContain('19 / 20');
});
it('展开设备显示容量，满额时可以管理现有设备并解释邀请限制',async()=>{
 const devices=Array.from({length:20},(_,i)=>({...service.devices[0],device:'device'+i,manager:i===0}));
 await manage({status:{...service,devices}});
 expect(button('邀请设备').disabled).toBe(true);
 expect(text()).toContain('设备数量已达上限');
 await click('已加入的设备');
 expect(text()).toContain('20 / 20');
 expect(button('移除')).toBeTruthy();
});
it('未使用的授权码满额时单独提示，过期后恢复邀请',async()=>{
 vi.useFakeTimers({toFake:['Date','setInterval','clearInterval']});
 try{
  const expires=Math.floor(Date.now()/1000)+2;
  const invites=Array.from({length:20},(_,i)=>({iid:'code'+i,expires}));
  await manage({status:{...service,invites}});
  expect(button('邀请设备').disabled).toBe(true);
  expect(text()).toContain('请先作废未使用的授权码');
  expect(text()).not.toContain('设备数量已达上限');
  await vi.advanceTimersByTimeAsync(3000);await tick();
  expect(button('邀请设备').disabled).toBe(false);
 }finally{vi.useRealTimers()}
});
it('创建者按需发码，指定备注和期限，复制完整邀请后关闭不再显示授权码',async()=>{
 const clipboard=vi.spyOn(navigator.clipboard,'writeText').mockResolvedValue(undefined);
 const expires=Math.floor(Date.now()/1000)+3600;
 let grants:any[]=[];
 await manage({status:()=>({...service,invites:grants}),invite:()=>{grants=[{iid:'invite',expires,note:'书房'}];return {iid:'invite',link,code,expires}},cancel_invite:()=>{grants=[]}});
 await click('邀请设备');
 expect(button('端到端加密')).toBeTruthy();
 expect(text()).toContain(link);
 await type('设备备注','书房');await click('1 小时');
 expect(ops().every(op=>op.op!=='invite')).toBe(true);
 await click('生成授权码');
 await vi.waitFor(()=>expect(text()).toContain(code));
 expect(ops()).toContainEqual({op:'invite',sid,note:'书房',ttl:3600});
 await click('复制邀请信息');
 expect(clipboard).toHaveBeenCalledWith(link+'\n'+code);
 await click('完成');
 await vi.waitFor(()=>expect(text()).toContain('书房'));
 expect(text()).not.toContain(code);
 await click('作废');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'cancel_invite',sid,iid:'invite'}));
 await vi.waitFor(()=>expect(text()).not.toContain('书房'));
 clipboard.mockRestore();
});

it('同名设备能区分，备注留在本机，撤权收到服务确认后才移除',async()=>{
 const device={manager:false,device:'JKd7FEwQ',note:'书房',seen:100};
 const extra={...device,device:'zyZWRvTW'};
 let current={...service,devices:[...service.devices,device,extra]};
 let confirm!:(value:unknown)=>void;
 await manage({status:()=>current,update_note:({note}:{note:string})=>{device.note=note},revoke:()=>new Promise(r=>confirm=r)});
 await click('已加入的设备');
 expect(text()).toContain('JKd7FE');
 expect(text()).toContain('zyZWRv');
 await click('备注');await type('设备备注','工作室');await click('保存备注');
 await vi.waitFor(()=>expect(text()).toContain('工作室'));
 expect(ops()).toContainEqual({op:'update_note',sid,note:'工作室',device:device.device});
 await click('移除');expect(text()).toContain('工作室');
 expect(ops().some(x=>x.op==='revoke')).toBe(false);
 await click('确认移除');
 expect(ops()).toContainEqual({op:'revoke',device:device.device,sid});
 expect(text()).toContain('等待服务器确认');
 current={...current,devices:[...service.devices,extra]};confirm(current);
 await vi.waitFor(()=>expect(text()).not.toContain('工作室'));
 expect(text()).toContain('zyZWRv');
 expect(text()).not.toContain('JKd7FE');
});

it('单向接收端只能调整本机计划、查看待办和退出，不出现管理授权入口',async()=>{
 let row={...active,plan:{...plan,manual:false,queue:['会议.md'],waiting:true}};
 let activeRows=[row];
 await manage({list:()=>activeRows,status:{...service,manager:false,mode:'one',devices:[]},
 configure:({manual,paused}:{manual:boolean;paused:boolean})=>{row.plan={...row.plan,manual,paused};return row.plan},
 leave:()=>{activeRows=[]},sync:{received:0,sent:0}});
 expect(text()).not.toContain('邀请设备');expect(text()).not.toContain('关闭同步');expect(text()).not.toContain('恢复凭据');
 expect(text()).toContain('会议.md');
 await click('仅手动');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'configure',sid,paused:false,manual:true}));
 await click('暂停本机');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'configure',sid,paused:true,manual:true}));
 await vi.waitFor(()=>expect(button('立即同步')).toBeUndefined());
 await click('恢复同步');
 await click('立即同步');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'sync',sid}));
 await click('更多选项');
 await click('退出同步');
 expect(ops().every(x=>x.op!=='leave')).toBe(true);
 await click('确认退出');
 await vi.waitFor(()=>expect(onClose).toHaveBeenCalled());
 expect(ops()).toContainEqual({op:'leave',sid});
});

import SettingsPanel from '../src/components/Settings.svelte';
import type {Settings} from '../src/lib/types';
const value:Settings={answer:{url:'http://localhost',model:'test',models:['test'],has_key:false},jev:{url:'http://localhost',model:'jev',models:[],has_key:false},retrieval:{candidate_k:50,seed_k:10,expansion_term_limit:20,max_hops:1,top_k:10,chunk_chars:1000},theme:'light',start_page:'ask',editor_size:15,show_hidden:true,watch:true,excluded:[],timeout_secs:120,answer_context_tokens:65536,answer_output_tokens:2048};
it('同步设置按创建与加入分组，全部同步跳过暂停或不可用目录，点名称定位',async()=>{
 const rows=[{...owner,plan:{...plan,last:1000,next:4600}}, {...active,name:'接收资料',sid:'receiver',path:'/收件',plan:{...plan,paused:true}},{...active,name:'旧位置',sid:'missing',path:'/旧位置',missing:true}];
 mockSync({list:rows,available:[sid],sync:{sent:0,received:0}});
 const onOpenImportedFolder=vi.fn(async()=>{});
 app=mount(SettingsPanel,{target:document.body,props:{value,initial:'files',onClose,onSave:vi.fn(),onOpenImportedFolder}});
 await tick();
 await click('同步设置');
 await vi.waitFor(()=>expect(text()).toContain('我创建的'));
 expect(button('端到端加密')).toBeTruthy();
 expect(text()).toContain('我加入的');expect(text()).toContain('接收资料');expect(text()).toContain('已暂停');
 expect(text()).toContain('目录不可用');expect(text()).toContain('下次同步');
 await click('全部同步');
 await vi.waitFor(()=>expect(ops().filter(x=>x.op==='sync')).toEqual([{op:'sync',sid}]));
 await click('项目资料');
 expect(onOpenImportedFolder).toHaveBeenCalledWith(owner.path);
});

const version={id:'old',current_version:2,current_modified:1820980000,path:'文档/周报.md',source:'abcdef1234',version:1,size:998,time:1820880000,eid:'doc'};
it('本地历史能预览、另存和确认恢复，正文按文本显示',async()=>{
 await manage({history:{history:[version],conflicts:[]},preview:{text:'<b>上次成功的内容</b>'},export_copy:'/备份/周报.md',restore:null});
 await click('本地历史版本');
 await vi.waitFor(()=>expect(text()).toContain('文档/周报.md'));
 expect(text()).toContain('998 B');
 await click('预览');
 await vi.waitFor(()=>expect(text()).toContain('<b>上次成功的内容</b>'));
 expect(ops()).toContainEqual({op:'preview',sid,cid:'old'});
 await click('另存为');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'export_copy',sid,cid:'old'}));
 await click('恢复并替换');
 expect(ops().some(x=>x.op==='restore')).toBe(false);
 await click('确认恢复');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'restore',sid,cid:'old',expected:2}));
});

it('冲突详情对比本机和收到的版本，确认后才提交处理结果',async()=>{
 const conflict={...version,id:'mine'};
 let conflicts=[conflict];
 await manage({list:()=>[{...owner,conflicts:conflicts.length}],history:()=>({history:[],conflicts}),
 preview:{text:'本机稿'},compare:{text:'共享稿'},resolve:()=>{conflicts=[]}});
 await click('处理冲突');
 await click('对比');
 await vi.waitFor(()=>expect(text()).toContain('本机稿'));
 expect(text()).toContain('共享稿');
 expect(text()).toContain('第 2 版');
 await click('两份都保留');
 expect(ops().every(o=>o.op!=='resolve')).toBe(true);
 await click('确认处理');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'resolve',sid,cid:'mine',choice:'both',expected:2}));
 await vi.waitFor(()=>expect(text()).not.toContain('本机稿'));
});

it('管理员导出口令保护的恢复文件，不把口令写进设置或邀请',async()=>{
 const pass='offline example pass';
 await manage({export_recovery:'/安全位置/备份.sagrecovery',list:[{...owner,plan:{...plan,recovery_due:true}}]});
 await click('导出恢复凭据');
 await type('保护口令',pass);
 expect(button('导出').disabled).toBe(true);
 await type('再次输入口令',pass);
 await click('导出');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'export_recovery',sid,pass}));
 await vi.waitFor(()=>expect(text()).toContain('已导出恢复凭据'));
 expect(document.querySelector('input[type=password]')).toBeNull();
 expect(ops().filter(x=>x.op!=='export_recovery').every(x=>!JSON.stringify(x).includes(pass))).toBe(true);
});

it('新机恢复前确认旧管理设备失效，恢复后选择一个新位置接收文件',async()=>{
 const pass='offline example pass',recovered={...owner,path:null};
 open.mockResolvedValueOnce('/凭据/管理.sagrecovery').mockResolvedValueOnce('/工作');
 let rows:unknown[]=[];
 mockSync({list:()=>rows,recover:()=>{rows=[recovered];return recovered},suggest:{name:'项目资料'},bind:()=>{rows=[owner];return owner},sync:{sent:0,received:3}});
 app=mount(SettingsPanel,{target:document.body,props:{value,initial:'folderSync',onSave:vi.fn(),onClose,onSyncJoined:onJoined}});
 await click('恢复管理权限');
 await click('选择恢复凭据');
 expect(ops().every(x=>x.op!=='recover')).toBe(true);
 expect(text()).toContain('原管理设备');
 await type('保护口令',pass);
 await click('确认接管');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'recover',path:'/凭据/管理.sagrecovery',pass}));
 await click('选择保存位置');
 await click('开始同步');
 await vi.waitFor(()=>expect(onJoined).toHaveBeenCalledWith('/工作/项目资料'));
 expect(ops()).toContainEqual({op:'bind',sid,directory:'/工作',name:'项目资料'});
 expect(ops().every(x=>x.op!=='join')).toBe(true);
});

it('共享批量删除只在核对清单后提交本次凭据',async()=>{
 const review={incoming:true,uncertain:false,token:'test-review',paths:['周报.md','配图.png']};
 const report={review,skipped:[],references:{},received:0,sent:0};
 const rows=[{...owner,plan:{...plan,report}}];
 await manage({list:rows,confirm_deletions:()=>{Object.assign(report,{review:null});return report}});
 await click('核对删除');
 expect(text()).toContain('周报.md');expect(text()).toContain('配图.png');expect(text()).toContain('系统回收站');
 await click('取消');
 expect(ops().every(x=>x.op!=='confirm_deletions')).toBe(true);
 await click('核对删除');await click('确认删除');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'confirm_deletions',sid,token:'test-review'}));
 await vi.waitFor(()=>expect(button('核对删除')).toBeUndefined());
});
it('撤权后仅保留历史查看和解除本机绑定，不发送关闭或退出',async()=>{
 const denied={...owner,plan:{...plan,error:'access_required'}};
 await manage({list:[denied],status:()=>{throw Error('access_required')},forget_revoked:null});
 await vi.waitFor(()=>expect(text()).toContain('解除本机绑定'));
 expect(button('立即同步')).toBeUndefined();
 expect(button('关闭同步')).toBeUndefined();
 expect(button('本地历史版本')).toBeTruthy();
 await click('解除本机绑定');
 expect(ops().some(i=>i.op==='forget_revoked')).toBe(false);
 await click('确认解绑');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'forget_revoked',sid}));
 expect(ops().some(i=>i.op==='leave'||i.op==='close')).toBe(false);
});
it('长期离线后可保留本机新副本，确认前共享目录有变化需重新核对',async()=>{
 const review={incoming:true,uncertain:true,token:'earlier',paths:['计划.md']};
 const report={review,skipped:[],references:{},received:0,sent:0};
 const rows=[{...owner,plan:{...plan,report}}];
 await manage({list:rows,keep_missing:()=>{Object.assign(report,{review:null});return report},confirm_deletions:()=>{review.token='changed';review.paths=['内容更新.md'];return report}});
 await click('核对删除');
 expect(text()).toContain('删除记录已过期');
 await click('确认删除');
 await vi.waitFor(()=>expect(text()).toContain('内容更新.md'));
 expect(text()).toContain('请重新核对');
 await click('保留并重新同步');
 await vi.waitFor(()=>expect(ops()).toContainEqual({op:'keep_missing',sid,token:'changed'}));
});
it('同一轮双向删除分开列出本机和其他设备的影响',async()=>{
 const review={incoming:true,uncertain:false,token:'mixed',paths:['已移出.md','本地保留.md'],outgoing:['已移出.md']};
 await manage({list:[{...owner,plan:{...plan,report:{review,skipped:[],references:{},received:0,sent:0}}}]});
 await click('核对删除');
 expect(text()).toContain('本机的删除将同步到其他设备。');
 const lists=[...document.querySelectorAll('.sync-review ul')].map(ul=>ul.textContent?.trim());
 expect(lists.sort()).toEqual(['已移出.md','本地保留.md']);
});
it('按当前文件名打开历史版本可找到改名前的记录',async()=>{
 const {default:History}=await import('../src/components/FolderSyncHistory.svelte');
 mockSync({history:{history:[{...version,current_path:'新名称.md'},{...version,id:'other',path:'无关.md'}],conflicts:[]}});
 app=mount(History,{target:document.body,props:{row:owner,filter:'新名称.md',onClose}});
 await vi.waitFor(()=>expect(text()).toContain('文档/周报.md'));
 expect(text()).not.toContain('无关.md');
});
it('一次性授权码显示剩余时间，到期自动隐藏且不能继续复制',async()=>{
 vi.useFakeTimers({toFake:['Date','setInterval','clearInterval']});
 vi.setSystemTime(2000000000000);
 try{
  const expires=Math.floor(Date.now()/1000)+600;
  const pending={iid:'expiring',code,expires};
  await manage({status:()=>({...service,invites:[pending]}),invite:pending});
  await click('邀请设备');await click('生成授权码');
  await vi.waitFor(()=>expect(text()).toContain(code));
  expect(text()).toContain('10:00');
  await vi.advanceTimersByTimeAsync(601000);await tick();
  expect(text()).not.toContain(code);expect(text()).toContain('授权码已过期');
  expect(text()).not.toContain('复制邀请信息');
 }finally{vi.useRealTimers()}
});
it('新设备兑换后管理页及时收起授权码并更新设备和用量',async()=>{
 vi.useFakeTimers({toFake:['Date','setInterval','clearInterval']});vi.setSystemTime(2000000000000);
 try{
  const expires=Math.floor(Date.now()/1000)+600;
  let redeemed=false;
  const pending={iid:'active',code,expires};
  await manage({status:()=>redeemed?{...service,devices:[...service.devices,{manager:false,device:'SECOND2',note:'出差电脑',seen:1900000000}],bytes:1250000,files:100}:service,invite:pending});
  await click('邀请设备');await click('生成授权码');
  await vi.waitFor(()=>expect(text()).toContain(code));redeemed=true;
  await vi.advanceTimersByTimeAsync(16000);await tick();
  expect(text()).not.toContain(code);
  expect(text()).toContain('出差电脑');
  expect(text()).toContain('1.25 MB');
  expect(text()).toContain('100 / 10,000');
 }finally{vi.useRealTimers()}
});
it('提示额度的恢复时间和跳过文件的原因，并附引用文档',async()=>{
 const report={sent:0,received:0,references:{'甲.png':['周报.md']},skipped:[{path:'甲.png',reason:'image_limit'},{path:'坏.md',reason:'invalid_markdown'}]};
 await manage({list:[{...owner,plan:{...plan,last:1920000000,error:'upload_budget',report}}]});
 expect(text()).toContain('UTC 00:00');
 expect(text()).toContain('20 MB');expect(text()).toContain('UTF-8');
 expect(text()).toContain('周报.md');expect(text()).not.toContain('image_limit');
});
it.each([
 ['zh-CN','加入同步','管理同步'],
 ['zh-TW','加入同步','管理同步'],
 ['en','Join sync','Manage sync'],
 ['ja','同期に参加','同期の管理'],
 ['ko','동기화 참여','동기화 관리'],
 ['es','Unirse a la sincronización','Gestionar sincronización']
] as const)('界面语言 %s 的邀请和管理操作',async(locale,join,management)=>{
 const {translate}=await import('../src/lib/i18n');
 expect(translate('加入同步',locale)).toBe(join);
 expect(translate('管理同步',locale)).toBe(management);
 for(const key of ['授权码已过期，请重新生成。','本机的修改和删除也会同步给其他设备。','本机已无访问权限，请联系创建者。']){
  if(!locale.startsWith('zh'))expect(translate(key,locale)).not.toBe(key);
 }
});

it('已撤权的设备不能立即或全部同步，仍可在详情中查看本地历史',async()=>{
 const rows=[{...active,plan:{...plan,error:'access_required'}}];
 mockSync({list:rows,status:async()=>{throw 'access_required'}});
 app=mount(SettingsPanel,{target:document.body,props:{value,initial:'files',onClose,onSave:vi.fn()}});
 await tick();await click('同步设置');
 await vi.waitFor(()=>expect(text()).toContain('授权已失效'));
 expect(button('立即同步')?.disabled).toBe(true);
 expect(button('全部同步')?.disabled).toBe(true);
 await click('详情');
 await vi.waitFor(()=>expect(button('本地历史版本')).toBeTruthy());
});
it('加入时可修改本机子文件夹名，只能在所选目录内新建，重名后可直接改名重试',async()=>{
 const path='/工作/我收到的资料';
 const bind=vi.fn().mockRejectedValueOnce('name_collision').mockResolvedValueOnce({...space,path});
 mockSync({join:space,suggest:{name:'项目资料 (2)',cloud:false},bind,list:[active],sync:{sent:0,received:1}});
 app=mount(FolderPicker,{target:document.body,props:{onClose,onJoined,initialDirectory:'/工作',roots:[],onAdd:vi.fn()}});
 await tick();await click('加入同步');await type('同步链接',link);await type('一次性授权码',code);await click('验证并加入');
 await vi.waitFor(()=>expect(document.querySelector<HTMLInputElement>('.join-sync input[aria-label="文件夹名称"]')?.value).toBe('项目资料 (2)'));
 for(const invalid of ['../笔记','..','临时/子目录','A\\B','   ']){
  await type('文件夹名称',invalid);expect(button('开始同步').disabled,invalid).toBe(true);
 }
 await type('文件夹名称','项目资料');await click('开始同步');await vi.waitFor(()=>expect(text()).toContain('存在同名文件'));
 await type('文件夹名称','我收到的资料');await click('开始同步');
 await vi.waitFor(()=>expect(onJoined).toHaveBeenCalledWith(path));
 expect(ops().filter(r=>r.op==='join')).toHaveLength(1);
 expect(ops()).toContainEqual({op:'bind',sid,directory:'/工作',name:'我收到的资料'});
});
it('命令待响应时禁用立即和全部同步，响应后恢复',async()=>{
 let done!:()=>void;
 mockSync({list:[owner],sync:()=>new Promise<void>(resolve=>done=resolve)});
 app=mount(SettingsPanel,{target:document.body,props:{value,initial:'folderSync',onClose,onSave:vi.fn()}});
 await click('立即同步');
 try{
  expect(button('立即同步').disabled).toBe(true);
  expect(button('全部同步').disabled).toBe(true);
 }finally{done()}
 await vi.waitFor(()=>expect(button('立即同步').disabled).toBe(false));
 expect(button('全部同步').disabled).toBe(false);
});
it('同步完成后，管理页用新的文件数和用量替换打开时的统计',async()=>{
 let complete=false;
 await manage({list:()=>[complete?{...owner,plan:{...plan,last:200},bytes:2600000,files:42}:owner],sync:()=>{complete=true;return{sent:39,received:0}}});
 await click('立即同步');
 await vi.waitFor(()=>expect(text()).toContain('42 / 10,000'));
 expect(text()).toContain('2.6 MB');
});
it('主动暂停传输只显示暂停状态，不重复显示错误或安排失败重试',async()=>{
 let paused=false;
 await manage({list:()=>[{...owner,plan:{...plan,paused}}],sync:()=>{paused=true;throw 'paused'}});
 await click('立即同步');
 await vi.waitFor(()=>expect(text()).toContain('已暂停'));
 expect(document.querySelector('.sync-activity [role=alert]')).toBeNull();
 expect(text().match(/已暂停/g)).toHaveLength(1);
});
it('预估超限时显示用量并允许重新检查，达标后才能创建',async()=>{
 let bytes=533117742;
 mockSync({inspect:()=>({files:1111,bytes,skipped:[],references:{},cloud:false})});
 app=mount(FolderSyncDialog,{target:document.body,props:{path:'/工作/图片资料',onClose}});
 await vi.waitFor(()=>expect(text()).toContain('≈ 533.12 MB / 100 MB'));
 expect(text()).toContain('请至少减少 433.12 MB');
 expect(button('创建同步')).toBeUndefined();
 bytes=100000000;
 await click('重新检查');
 await vi.waitFor(()=>expect(button('创建同步')?.disabled).toBe(false));
 expect(text()).not.toContain('≈');
 expect(ops().map(o=>o.op)).toEqual(['inspect','inspect']);
});
it.each(['取消','关闭','Esc'])('预检中可以用 %s 立即关闭并停止本次扫描',async action=>{
 let finish!:(value:unknown)=>void;
 mockSync({inspect:()=>new Promise(resolve=>finish=resolve),cancel_inspect:null});
 app=mount(FolderSyncDialog,{target:document.body,props:{path:'/工作/图片资料',onClose}});
 await vi.waitFor(()=>expect(text()).toContain('正在检查文件'));
 try{
  expect(button('创建同步').disabled).toBe(true);
  expect(button('取消').disabled).toBe(false);
  expect(button('关闭').disabled).toBe(false);
  if(action==='Esc')document.querySelector('.sync-dialog')!.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));
  else await click(action);
  await vi.waitFor(()=>expect(onClose).toHaveBeenCalledOnce());
  expect(ops()[0].id).toBeTruthy();
  expect(ops()[1]).toEqual({op:'cancel_inspect',id:ops()[0].id});
 }finally{finish(null)}
 await tick();
 expect(ops().map(o=>o.op)).toEqual(['inspect','cancel_inspect']);
});
it('创建同步时可以查看端到端加密说明，不会提交创建请求',async()=>{
 mockSync({inspect:{files:1,bytes:20,skipped:[],references:{},cloud:false}});
 app=mount(FolderSyncDialog,{target:document.body,props:{path:'/工作/临时项目',onClose}});
 await tick();
 expect(button('端到端加密')).toBeTruthy();
 await click('端到端加密');
 await vi.waitFor(()=>expect(text()).toContain('同步服务器无法读取原文'));
 expect(ops().map(o=>o.op)).toEqual(['inspect']);
});
it('创建正在等待时明确显示状态并锁定已提交的方向，错误后允许重试',async()=>{
 let reject!:(e:string)=>void;
 mockSync({inspect:{files:1,bytes:20,skipped:[],references:{},cloud:false},create:()=>new Promise((_,no)=>reject=no)});
 app=mount(FolderSyncDialog,{target:document.body,props:{path:'/工作/临时项目',onClose}});
 await click('创建同步');
 try{
  expect(document.querySelector('[role=status]')?.textContent).toContain('等待服务器确认');
  expect(button('双向同步').disabled).toBe(true);
 }finally{reject('rate_limited')}
 await vi.waitFor(()=>expect(button('创建同步')?.disabled).toBe(false));
 expect(button('双向同步').disabled).toBe(false);
 expect(text()).not.toContain('等待服务器确认');
});
