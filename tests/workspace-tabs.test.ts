// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {readTabs,workspaceTabs} from '../src/lib/workspace-tabs';
import type {Settings} from '../src/lib/types';

const connection=vi.hoisted(()=>({web:false}));
vi.mock('../src/lib/web-connection',()=>connection);
afterEach(()=>{connection.web=false;localStorage.clear()});

it('uses legacy Discover settings only until tab preferences are saved',()=>{
 const settings={start_page:'search'} as Settings;
 localStorage.setItem('sag.discover.start','1');
 expect(readTabs(settings,workspaceTabs)).toEqual({start:'discover',hidden:[]});
 localStorage.setItem('sag.discover.visible','0');
 expect(readTabs(settings,workspaceTabs)).toEqual({start:'search',hidden:['discover']});
 settings.hidden_tabs=['search'];
 expect(readTabs(settings,workspaceTabs)).toEqual({start:'ask',hidden:['search']});
});

it('keeps a usable tab if the only configured page is unavailable',()=>{
 const settings={start_page:'discover',hidden_tabs:['ask','search','tasks','files']} as Settings;
 expect(readTabs(settings,workspaceTabs.filter(tab=>tab.id!=='discover'))).toEqual({start:'ask',hidden:[]});
});

it('keeps browser preferences separate from desktop and anonymous sessions',()=>{
 connection.web=true;
 const settings={start_page:'discover',hidden_tabs:['files']} as Settings;
 const browser=workspaceTabs.filter(tab=>tab.id!=='discover');
 expect(readTabs(settings,browser)).toEqual({start:'files',hidden:[]});
 localStorage.setItem('sag.web.start','tasks');
 localStorage.setItem('sag.web.hiddenTabs','ask,files');
 expect(readTabs(settings,browser)).toEqual({start:'tasks',hidden:['ask','files']});
 expect(readTabs(settings,browser.filter(tab=>tab.id!=='tasks'),false)).toEqual({start:'files',hidden:[]});
});
