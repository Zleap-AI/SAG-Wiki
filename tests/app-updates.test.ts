// @vitest-environment happy-dom
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {mount,unmount,tick} from 'svelte';
import {fromStore,get,writable} from 'svelte/store';
import AppUpdates from '../src/components/AppUpdates.svelte';
import SettingsPanel from '../src/components/Settings.svelte';
import UpdateNotification from '../src/components/UpdateNotification.svelte';
import {checkUpdates,defaultUpdateSettings,updateSettingsForLanguage,updateState,updateDownload} from '../src/lib/updates';
import {setLanguage} from '../src/lib/i18n';
import type {Settings,UpdateInfo} from '../src/lib/types';

const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke,Channel:class{onmessage:((value:unknown)=>void)|undefined}}));
const latest:UpdateInfo={current_version:'0.1.5',latest_version:'0.1.6',available:true,notes:'修复与改进',download_url:'https://example.com/SAG-Wiki-0.1.6-macOS-arm64.dmg'};
const settings:Settings={answer:{url:'https://example.com/v1',model:'test',models:['test'],has_key:false},jev:{url:'https://example.com/v1',model:'jev',models:[],has_key:false},retrieval:{candidate_k:50,seed_k:10,expansion_term_limit:20,max_hops:1,top_k:10,chunk_chars:2200},theme:'light',start_page:'ask',editor_size:15,show_hidden:true,watch:true,excluded:['.git'],timeout_secs:120,answer_context_tokens:65536,answer_output_tokens:2048};
const apps:ReturnType<typeof mount>[]=[];
const click=(text:string)=>{
 const button=[...document.querySelectorAll<HTMLButtonElement>('button')].find(button=>button.textContent?.trim()===text);
 expect(button, text).toBeDefined();button!.click();
};
beforeEach(()=>{setLanguage('zh-CN');updateDownload.set({version:'',stage:'idle',downloaded:0,total:null,error:''});updateState.set({key:'',checking:false,info:null,error:''});invoke.mockReset();invoke.mockResolvedValue(latest)});
afterEach(async()=>{for(const app of apps.splice(0))await unmount(app);vi.useRealTimers();document.body.innerHTML=''});

it('updates directly from the sidebar, showing real download progress until verification',async()=>{
 const onBeforeInstall=vi.fn().mockResolvedValue(true);
 apps.push(mount(UpdateNotification,{target:document.body,props:{onBeforeInstall}}));
 await vi.waitFor(()=>expect(document.querySelector('.sidebar-update')?.getAttribute('title')).toContain('下载更新并重启（0.1.6）'));
 expect(document.querySelector('.update-notification')).toBeNull();
 expect(invoke).toHaveBeenCalledExactlyOnceWith('check_app_update',{config:defaultUpdateSettings});
 let finish!:()=>void;
 invoke.mockImplementationOnce(()=>new Promise<void>(resolve=>finish=resolve));
 const button=document.querySelector<HTMLButtonElement>('.sidebar-update')!;
 button.click();button.click();await tick();
 expect(invoke).toHaveBeenCalledTimes(2);
 expect(invoke).toHaveBeenLastCalledWith('download_app_update',{config:defaultUpdateSettings,version:'0.1.6',onProgress:expect.anything()});
 const channel=invoke.mock.calls[1][1].onProgress;
 const ring=document.querySelector('[role="progressbar"]')!;
 expect(ring.hasAttribute('aria-valuenow')).toBe(false);
 channel.onmessage({stage:'downloading',downloaded:120,total:300});await tick();
 expect(ring.getAttribute('aria-valuenow')).toBe('40');
 expect(ring.querySelector('circle:last-child')?.getAttribute('stroke-dasharray')).toBe('40 100');
 channel.onmessage({stage:'verifying',downloaded:0,total:null});await tick();
 expect(ring.getAttribute('aria-label')).toBe('正在校验更新…');
 expect(onBeforeInstall).not.toHaveBeenCalled();
 finish();
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('install_app_update',{version:latest.latest_version}));
 expect(onBeforeInstall).toHaveBeenCalledOnce();
});

it('keeps the verified download after cancelling restart and retries without downloading again',async()=>{
 const onBeforeInstall=vi.fn().mockResolvedValueOnce(false).mockResolvedValue(true);
 apps.push(mount(UpdateNotification,{target:document.body,props:{onBeforeInstall}}));
 const button=()=>document.querySelector<HTMLButtonElement>('button.sidebar-update')!;
 await vi.waitFor(()=>expect(button()).toBeTruthy());
 button().click();
 await vi.waitFor(()=>expect(button()?.title).toBe('重启并更新'));
 expect(invoke).toHaveBeenCalledTimes(2);
 button().click();
 await vi.waitFor(()=>expect(invoke.mock.calls.map(call=>call[0])).toEqual(['check_app_update','download_app_update','install_app_update']));
});

it('does not install after failed verification and hides the shortcut when already up to date',async()=>{
 const onBeforeInstall=vi.fn().mockResolvedValue(true);
 apps.push(mount(UpdateNotification,{target:document.body,props:{onBeforeInstall}}));
 await vi.waitFor(()=>expect(document.querySelector('.sidebar-update')).not.toBeNull());
 invoke.mockRejectedValueOnce('Signature verification failed');
 document.querySelector<HTMLButtonElement>('.sidebar-update')!.click();
 await vi.waitFor(()=>expect(document.querySelector('.sidebar-update')?.getAttribute('title')).toContain('Signature verification failed'));
 expect(onBeforeInstall).not.toHaveBeenCalled();
 expect(invoke).toHaveBeenCalledTimes(2);
 invoke.mockResolvedValueOnce({...latest,available:false});
 await checkUpdates(defaultUpdateSettings);await tick();
 expect(document.querySelector('.sidebar-update')).toBeNull();
});

it.each([['zh-CN','website'],['en','github']] as const)('uses the saved %s language for official update checks and downloads',async(language,source)=>{
 const config=updateSettingsForLanguage(defaultUpdateSettings,language);
 apps.push(mount(UpdateNotification,{target:document.body,props:{config,onBeforeInstall:vi.fn()}}));
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledExactlyOnceWith('check_app_update',{config:{...defaultUpdateSettings,source}}));
 apps.push(mount(SettingsPanel,{target:document.body,props:{value:{...settings,language,updates:defaultUpdateSettings},initial:'about',onSave:vi.fn(),onClose:vi.fn()}}));
 await vi.waitFor(()=>expect(document.querySelector('.app-updates .setting-row button')?.textContent).toBe('下载更新'));
 click('下载更新');
 await vi.waitFor(()=>expect(invoke).toHaveBeenLastCalledWith('download_app_update',{config:{...defaultUpdateSettings,source},version:'0.1.6',onProgress:expect.anything()}));
});

it('checks every eight hours while mounted and stops checking after unmount',async()=>{
 vi.useFakeTimers({toFake:['setInterval','clearInterval']});
 const interval=8*60*60*1000;
 apps.push(mount(UpdateNotification,{target:document.body,props:{config:{...defaultUpdateSettings},onBeforeInstall:vi.fn()}}));
 await tick();expect(invoke).toHaveBeenCalledOnce();
 await vi.advanceTimersByTimeAsync(interval-1);
 expect(invoke).toHaveBeenCalledOnce();
 await vi.advanceTimersByTimeAsync(1);
 expect(invoke).toHaveBeenCalledTimes(2);
 await vi.advanceTimersByTimeAsync(interval);
 expect(invoke).toHaveBeenCalledTimes(3);
 await unmount(apps.pop()!);
 await vi.advanceTimersByTimeAsync(interval);
 expect(invoke).toHaveBeenCalledTimes(3);
});

it('skips scheduled checks while a request is pending and retries on a later interval',async()=>{
 vi.useFakeTimers({toFake:['setInterval','clearInterval']});
 let resolve!:(info:UpdateInfo)=>void;
 invoke.mockImplementationOnce(()=>new Promise<UpdateInfo>(done=>resolve=done));
 apps.push(mount(UpdateNotification,{target:document.body,props:{config:{...defaultUpdateSettings},onBeforeInstall:vi.fn()}}));
 await tick();expect(invoke).toHaveBeenCalledOnce();
 await vi.advanceTimersByTimeAsync(8*60*60*1000);
 expect(invoke).toHaveBeenCalledOnce();
 resolve(latest);await tick();
 await vi.advanceTimersByTimeAsync(8*60*60*1000);
 expect(invoke).toHaveBeenCalledTimes(2);
});

it('downloads in app, keeps progress across settings navigation, and only installs on request',async()=>{
 apps.push(mount(AppUpdates,{target:document.body,props:{config:{...defaultUpdateSettings}}}));
 expect(invoke).not.toHaveBeenCalled();
 click('检查更新');
 await vi.waitFor(()=>expect(document.body.textContent).toContain('发现新版本 0.1.6'));
 expect(document.querySelectorAll('.app-updates button')).toHaveLength(1);
 expect(document.querySelector('.app-updates .setting-row button')?.textContent).toBe('下载更新');
 await vi.waitFor(()=>expect(document.body.textContent).toContain('修复与改进'));
 let finish!:()=>void;
 invoke.mockImplementationOnce((_command,args)=>new Promise<void>(resolve=>{
  finish=resolve;
  args.onProgress.onmessage({stage:'downloading',downloaded:50,total:100});
 }));
 click('下载更新');
 await vi.waitFor(()=>expect(document.body.textContent).toContain('50%'));
 expect(invoke).toHaveBeenLastCalledWith('download_app_update',{config:defaultUpdateSettings,version:'0.1.6',onProgress:expect.anything()});
 expect(document.querySelector<HTMLButtonElement>('.setting-row button')!.disabled).toBe(true);
 await unmount(apps.pop()!);
 apps.push(mount(AppUpdates,{target:document.body,props:{config:{...defaultUpdateSettings}}}));
 await tick();
 expect(document.body.textContent).toContain('50%');
 finish();
 await vi.waitFor(()=>expect(document.body.textContent).toContain('重启并更新'));
 expect(invoke).not.toHaveBeenCalledWith('install_app_update',expect.anything());
 click('重启并更新');
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('install_app_update',{version:'0.1.6'}));
 expect(invoke.mock.calls.map(call=>call[0])).not.toContain('open_update_download');
});

it('reports up-to-date versions and surfaces check and download failures',async()=>{
 invoke.mockResolvedValueOnce({...latest,available:false,download_url:null});
 apps.push(mount(AppUpdates,{target:document.body,props:{config:{...defaultUpdateSettings}}}));
 click('检查更新');
 await vi.waitFor(()=>expect(document.body.textContent).toContain('当前已是最新版本（0.1.5）'));
 expect([...document.querySelectorAll('button')].some(button=>button.textContent?.trim()==='下载更新')).toBe(false);
 for(const failure of ['更新检查失败（HTTP 503）','Network connection failed']){
  invoke.mockRejectedValueOnce(failure);click('检查更新');
  await vi.waitFor(()=>expect(document.querySelector('[role=alert]')?.textContent).toContain(failure));
 }
 invoke.mockResolvedValueOnce(latest);click('检查更新');
 await vi.waitFor(()=>expect(document.body.textContent).toContain('发现新版本 0.1.6'));
 invoke.mockRejectedValueOnce('Signature verification failed');click('下载更新');
 await vi.waitFor(()=>expect(document.querySelector('[role=alert]')?.textContent).toContain('Signature verification failed'));
});

it('prevents duplicate checks while a request is pending',async()=>{
 let resolve!:(info:UpdateInfo)=>void;
 invoke.mockImplementationOnce(()=>new Promise<UpdateInfo>(done=>resolve=done));
 const first=checkUpdates(defaultUpdateSettings);
 await checkUpdates(defaultUpdateSettings);
 expect(invoke).toHaveBeenCalledOnce();expect(get(updateState).checking).toBe(true);
 resolve(latest);await first;
 expect(get(updateState).checking).toBe(false);
});

it('keeps update addresses hidden and preserves configured sources when saving settings',async()=>{
 const onSave=vi.fn();
 const configured={...settings,updates:{...defaultUpdateSettings,source:'github' as const,github_url:'https://github.com/customer/wiki',follow_language:false}};
 apps.push(mount(SettingsPanel,{target:document.body,props:{value:configured,initial:'about',onSave,onClose:vi.fn()}}));
 await tick();
 expect(document.querySelector('[aria-label="GitHub 项目地址"]')).toBeNull();
 expect(document.querySelector('[aria-label="更新地址"]')).toBeNull();
 expect(document.body.textContent).not.toContain('修改地址后');
 expect(document.body.textContent).not.toContain('官网');
 expect(document.querySelector('[aria-label="更新来源"]')).toBeNull();
 document.querySelector('form')!.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
 await vi.waitFor(()=>expect(onSave).toHaveBeenCalled());
 expect(onSave.mock.calls[0][0].updates).toEqual(configured.updates);
 expect(updateSettingsForLanguage(configured.updates,'zh-CN')).toEqual(configured.updates);
 const website={...defaultUpdateSettings,website_url:'https://example.com/custom.json'};
 expect(updateSettingsForLanguage(website,'en')).toEqual(website);
 expect(settings.updates).toBeUndefined();
});

it('does not let a draft repository check trigger another startup check',async()=>{
 apps.push(mount(UpdateNotification,{target:document.body,props:{config:{...defaultUpdateSettings},onBeforeInstall:vi.fn()}}));
 await vi.waitFor(()=>expect(get(updateState).checking).toBe(false));
 const draft={...defaultUpdateSettings,github_url:'https://github.com/customer/wiki'};
 await checkUpdates(draft);await tick();
 expect(invoke).toHaveBeenCalledTimes(2);
 expect(get(updateState).key).toContain('customer/wiki');
});

it('renders update controls in English',async()=>{
 setLanguage('en');
 apps.push(mount(AppUpdates,{target:document.body,props:{config:{...defaultUpdateSettings}}}));
 expect(document.body.textContent).toContain('Check for updates');
 expect(document.body.textContent).not.toMatch(/[\u3400-\u9fff]/);
});

it('keeps an already verified update available after the official source changes with language',async()=>{
 await checkUpdates(defaultUpdateSettings);
 await import('../src/lib/updates').then(module=>module.downloadUpdate(defaultUpdateSettings,latest));
 const config=updateSettingsForLanguage(defaultUpdateSettings,'en');
 apps.push(mount(AppUpdates,{target:document.body,props:{config}}));
 await tick();click('重启并更新');
 await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('install_app_update',{version:latest.latest_version}));
});

it('keeps a failed download visible and checks the new source after a saved language change',async()=>{
 const configStore=writable(defaultUpdateSettings);
 const config=fromStore(configStore);
 const sourceProps={get config(){return config.current}};
 apps.push(mount(UpdateNotification,{target:document.body,props:{onBeforeInstall:vi.fn(),get config(){return config.current}}}));
 apps.push(mount(AppUpdates,{target:document.body,props:sourceProps}));
 await vi.waitFor(()=>expect(document.querySelector('.app-updates')?.textContent).toContain('发现新版本'));
 let failDownload!:(error:Error)=>void;
 invoke.mockImplementationOnce(()=>new Promise((_resolve,reject)=>{failDownload=reject}));
 click('下载更新');
 await vi.waitFor(()=>expect(get(updateDownload).stage).toBe('downloading'));

 const github=updateSettingsForLanguage(defaultUpdateSettings,'en');
 configStore.set(github);
 await tick();
 expect(invoke).toHaveBeenCalledTimes(2);
 failDownload(new Error('Download failed'));

 await vi.waitFor(()=>expect(document.querySelector('.app-updates [role=alert]')?.textContent??'').toContain('Download failed'));
 await vi.waitFor(()=>expect(invoke).toHaveBeenLastCalledWith('check_app_update',{config:github}));
 expect(invoke).toHaveBeenCalledTimes(3);
 expect(document.querySelector('.app-updates .update-recheck')).not.toBeNull();
 click('重新检查更新');
 await vi.waitFor(()=>expect(document.querySelector('.app-updates [role=alert]')).toBeNull());
 expect(invoke).toHaveBeenCalledTimes(4);
 expect(invoke).toHaveBeenLastCalledWith('check_app_update',{config:github});
});


it('requires saved-document approval and retains a verified update after installation failure',async()=>{
 await checkUpdates(defaultUpdateSettings);
 await import('../src/lib/updates').then(module=>module.downloadUpdate(defaultUpdateSettings,latest));
 const onBeforeInstall=vi.fn().mockResolvedValueOnce(false).mockResolvedValue(true);
 apps.push(mount(AppUpdates,{target:document.body,props:{config:{...defaultUpdateSettings},onBeforeInstall}}));
 await tick();click('重启并更新');await tick();
 expect(invoke).not.toHaveBeenCalledWith('install_app_update',expect.anything());
 await vi.waitFor(()=>expect(document.querySelector<HTMLButtonElement>('.setting-row button')!.disabled).toBe(false));
 invoke.mockRejectedValueOnce('Permission denied');click('重启并更新');
 await vi.waitFor(()=>expect(document.querySelector('[role=alert]')?.textContent).toContain('Permission denied'));
 expect(get(updateDownload).stage).toBe('ready');
 expect(document.querySelector('.setting-row button')?.textContent).toBe('重启并更新');
});

it('does not offer installation after signature verification fails and allows a download retry',async()=>{
 await checkUpdates(defaultUpdateSettings);
 invoke.mockRejectedValueOnce('Invalid signature');
 apps.push(mount(AppUpdates,{target:document.body,props:{config:{...defaultUpdateSettings}}}));
 await tick();click('下载更新');
 await vi.waitFor(()=>expect(document.querySelector('[role=alert]')?.textContent).toContain('Invalid signature'));
 expect(get(updateDownload).stage).toBe('idle');
 expect(document.querySelector('.setting-row button')?.textContent).toBe('下载更新');
 invoke.mockResolvedValueOnce(undefined);click('下载更新');
 await vi.waitFor(()=>expect(get(updateDownload).stage).toBe('ready'));
 expect(document.querySelector('[role=alert]')).toBeNull();
});
