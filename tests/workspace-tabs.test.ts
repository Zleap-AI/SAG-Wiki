// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {readTabs,workspaceTabs} from '../src/lib/workspace-tabs';
import type {Settings} from '../src/lib/types';

const order=workspaceTabs.map(tab=>tab.id);
const connection=vi.hoisted(()=>({web:false}));
vi.mock('../src/lib/web-connection',()=>connection);
afterEach(()=>{connection.web=false;localStorage.clear()});

it('uses legacy Discover settings only until tab preferences are saved',()=>{
 const settings={start_page:'search'} as Settings;
 localStorage.setItem('sag.discover.start','1');
 expect(readTabs(settings,workspaceTabs)).toEqual({start:'discover',hidden:[],order});
 localStorage.setItem('sag.discover.visible','0');
 expect(readTabs(settings,workspaceTabs)).toEqual({start:'search',hidden:['discover'],order});
 settings.hidden_tabs=['search'];
 expect(readTabs(settings,workspaceTabs)).toEqual({start:'ask',hidden:['search'],order});
});

it('keeps a usable tab if the only configured page is unavailable',()=>{
 const settings={start_page:'discover',hidden_tabs:['ask','search','tasks','files']} as Settings;
 expect(readTabs(settings,workspaceTabs.filter(tab=>tab.id!=='discover'))).toEqual({start:'ask',hidden:[],order:['ask','search','tasks','files']});
});

it('keeps browser preferences separate from desktop and anonymous sessions',()=>{
 connection.web=true;
 const settings={start_page:'discover',hidden_tabs:['files'],tab_order:['tasks','ask']} as Settings;
 const browser=workspaceTabs.filter(tab=>tab.id!=='discover');
 expect(readTabs(settings,browser)).toEqual({start:'files',hidden:[],order:['ask','search','tasks','files']});
 localStorage.setItem('sag.web.tabOrder','tasks,search,files,ask');
 localStorage.setItem('sag.web.start','tasks');
 localStorage.setItem('sag.web.hiddenTabs','ask,files');
 expect(readTabs(settings,browser)).toEqual({start:'tasks',hidden:['ask','files'],order:['tasks','search','files','ask']});
 expect(readTabs(settings,browser.filter(tab=>tab.id!=='tasks'),false)).toEqual({start:'files',hidden:[],order:['ask','search','files']});
});

it('keeps hidden positions, ignores stale or duplicate ids and appends new tabs',()=>{
 const settings={start_page:'ask',hidden_tabs:['ask'],tab_order:['files','ask','files','old','search']} as Settings;
 const {start,order}=readTabs(settings,workspaceTabs);
 expect(order).toEqual(['files','ask','search','tasks','discover']);
 expect(start).toBe('files');
 settings.hidden_tabs=[];
 expect(readTabs(settings,workspaceTabs)).toEqual({start:'ask',hidden:[],order});
});
