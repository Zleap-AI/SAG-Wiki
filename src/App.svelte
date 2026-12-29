<script lang="ts">
 import type {DragDropEvent} from '@tauri-apps/api/webview';
 import {dropFolder,highlightFolder} from './lib/file-drop';
 import {updateSettingsForLanguage} from './lib/updates';
 import ShareDialog from "./components/ShareDialog.svelte";
 import {isShareLink} from "./lib/external-links";
 import * as channels from './lib/channel-client';
 import PublishDialog from "./components/PublishDialog.svelte";
 import type {Publication,PublicationSettings} from "./lib/domain";
 let shareDialog:{path:string;code:string;directory?:string}|null=null;let lastShareCode="",checkingShareClipboard=false;
 export let publishPath='';
 async function checkShareClipboard(){if(web||loading||settingsOpen||shareDialog||publishPath||checkingShareClipboard)return;checkingShareClipboard=true;try{const code=await api<string|null>("share_clipboard");if(code&&isShareLink(code)&&code!==lastShareCode&&!publishPath&&!shareDialog){lastShareCode=code;shareDialog={path:"",code}}}catch(e){console.error(e)}finally{checkingShareClipboard=false}}
 async function sharedReceived(path:string){await api("add_root",{path});await refresh();await libraryBrowse(path)}
 import {isLargeMarkdown} from './lib/large-document-policy';
 import {beginDocumentTrace,cancelDocumentTrace,afterDocumentPaint,type DocumentTrace} from './lib/document-performance';
 import {displayPath,sourceName,sourceFolder,citedNumbers,isHelpDocument} from './lib/domain';
 import {t,setLanguage,language,languageOptions,interfaceLocales,translate} from './lib/i18n';
 import {externalLinkClick} from './lib/external-links';
 import {applyTheme,watchSystemTheme} from './lib/theme';
 import DesktopWindowControls from './components/DesktopWindowControls.svelte';
 import LibraryWorkspace from './components/LibraryWorkspace.svelte';
 import WelcomeMark from './components/WelcomeMark.svelte';
 import {createWelcomeMotionPicker,surface} from './lib/motion';
 const chooseWelcomeMotion=createWelcomeMotionPicker();
 import IndexDetails from './components/IndexDetails.svelte';
 import IndexStatusCard from './components/IndexStatusCard.svelte';
 import DoclingDownload from './components/DoclingDownload.svelte';
 import ReadingStyle from './components/ReadingStyle.svelte';
 import OpenOriginal from './components/OpenOriginal.svelte';
 import DocumentQuestion from './components/DocumentQuestion.svelte';
 import ScheduledTasks from './components/ScheduledTasks.svelte';
 import TaskApproval from './components/TaskApproval.svelte';
 import NewFolder from './components/NewFolder.svelte';
 import LinkImport from './components/LinkImport.svelte';
 let renamePath='',renameFile=false,linkImportFolder='';
 let properties:Entry|null=null;
 type FileClipboard={entries:Entry[];cut:boolean};
 let fileClipboard:FileClipboard|null=null;
 let pasting:{folder:string;entries:Entry[]}|null=null;
 let indexingPastes=new Set<string>();
 let scheduledTasks:ScheduledTasks|undefined;
 let libraryWorkspace:LibraryWorkspace|undefined;
 let taskResume:{tab:'recent'|'manage';filter:string;scroll:number;query?:string}|null=null;
 let taskDocument='';
 let taskEditing=false;
 async function createdDirectory(parent:string){
  folderPicker=null;
  try{cache={...cache,[parent]:await browserEntries(parent)};libraryRevision++}
  catch(e){notify($t(String(e)))}
 }
 import SaveNoteDialog from './components/SaveNoteDialog.svelte';
 import ReadingActions from './components/ReadingActions.svelte';
 import {localizeDraft,questionQuote} from './lib/excerpts';
 import NoteStatus from './components/NoteStatus.svelte';
 let noteStatus:NoteStatus;
 import type {NoteDetail,NoteSourceStatus,NoteSummary} from './lib/types';
 import {isImage,isNote} from './lib/domain';
 let saveNoteFor:{index:number}|null=null;let noteDetail:NoteDetail|null=null,noteChecking=false,noteRequest=0;let noteSummaries:NoteSummary[]=[];
 import type {IndexStatus,IndexProgress,IndexFailure} from './lib/types';
 import ModelCost from './components/ModelCost.svelte';
 import {modelPrices} from './lib/model-prices';
 import SearchSummary from './components/SearchSummary.svelte';
 import SearchResultItem from './components/SearchResultItem.svelte';
 import NameSearchResults from './components/NameSearchResults.svelte';
 import FileProperties from './components/FileProperties.svelte';
 import {pastePreview,type FileAction} from './lib/file-details';
 import NamedFilePreview from './components/NamedFilePreview.svelte';
 import SearchPassagePicker from './components/SearchPassagePicker.svelte';
 import {quietScroll} from './lib/quiet-scroll';
 import {createLibrarySession} from './lib/explore';
 import type {LibrarySession} from './lib/explore';
 import Input from "./components/ui/Input.svelte";
 import Textarea from "./components/ui/Textarea.svelte";
 import Select from "./components/ui/Select.svelte";
 import{Button,Dialog,IsUsingKeyboard,Pagination,Popover}from 'bits-ui';
 import type {QuickSearchHit,QuickSearchPage,SearchPagination} from './lib/types';
 import{onMount,tick}from 'svelte';import{listen}from './lib/app-events';
 import{web,requestId,copyText,uploadWebChatImage}from './lib/web-connection';
 import SettingsSiteList from './components/SettingsSiteList.svelte';
 const discoverAvailable=!web&&channels.connected;
 import {workspaceTabs,readTabs,orderedTabs,type TabPreferences} from './lib/workspace-tabs';
 export let webVerified=false;
 const canManage=!web||webVerified;
 const availableTabs=workspaceTabs.filter(tab=>tab.id==='discover'?discoverAvailable:tab.id!=='tasks'||canManage);
 let tabPreferences:TabPreferences={start:web?'files':'ask',hidden:[],order:[]};
 $:visibleTabs=orderedTabs(availableTabs,tabPreferences.order).filter(tab=>!tabPreferences.hidden.includes(tab.id));
 $:discoverEnabled=discoverAvailable&&!tabPreferences.hidden.includes('discover');
 function applyTabs(next:TabPreferences){
  if(web){
   localStorage.setItem('sag.web.tabOrder',next.order.join(','));
   localStorage.setItem('sag.web.start',next.start);
   localStorage.setItem('sag.web.hiddenTabs',next.hidden.join(','));
  }
  if(next.hidden.includes('discover')){
   discoverSrc='';
   discoverReady=discoverSlow=false;
  }
  if(next.hidden.includes(view)&&!tabPreferences.hidden.includes(view))void navigate(next.start);
  tabPreferences=next;
 }
 export let discoverUrl=discoveryUrl;
 const sharedPreviewStorageKey='sag.discover.sharing';
 const sharedPageKey='sag.discover.sharing-view';
 const publicationCodeLength=12;
 type SharedKnowledge=channels.Subscription;
 type LocalSharing={published:Publication[];subscribed:SharedKnowledge[]};
 const demoSharing:SharedKnowledge={id:'reading-notes',code:'K7MDQ4RVW9PX',title:'阅读笔记',subtitle:'读书摘录、阅读清单及写作笔记。'};
 const storedSharing=discoverAvailable&&!channels.connected?localStorage.getItem(sharedPreviewStorageKey):null;
 const savedSharing=storedSharing?JSON.parse(storedSharing):{published:[],subscribed:[]};
 let localSharing:LocalSharing={
  published:savedSharing.published,
  subscribed:typeof savedSharing.subscribed==='boolean'?(savedSharing.subscribed?[demoSharing]:[]):savedSharing.subscribed
 };
 if(typeof savedSharing.subscribed==='boolean'||localSharing.published.some(entry=>entry.code?.length!==publicationCodeLength||entry.title===undefined)){
  for(const entry of localSharing.published){
   if(entry.code?.length!==publicationCodeLength)entry.code=newPublicationCode();
   entry.title??=basename(entry.path);
   entry.subtitle??='';
  }
  saveLocalSharing(localSharing);
 }
 const previewFeed=discoverAvailable&&location.hash.startsWith('#feed/')?location.hash:'';
 let discoverSrc='';
 let discoverReady=false,discoverSlow=false,discoverAttempt=0;
 export let onWebSignOut: (()=>void)|undefined=undefined;
 import Modal from './components/ui/Modal.svelte';
 import {conversationPage,historyPageSize,type HistoryItem} from './lib/conversation-history';
 import FollowUpQueue,{type FollowUp} from './components/FollowUpQueue.svelte';
 import ConversationList from './components/ConversationList.svelte';
 import HistorySearch from './components/HistorySearch.svelte';
 import ToolGroup from './components/ToolGroup.svelte';
 import Timestamp from './components/Timestamp.svelte';
 import FolderSyncDialog from './components/FolderSyncDialog.svelte';
 import FolderSyncHistory from './components/FolderSyncHistory.svelte';
 import type {SyncRow} from './lib/folder-sync';
 let syncHistory:{row:SyncRow;filter:string}|null=null;
 import {spaces as syncSpaces,syncNotice,syncRequest,refreshSpaces,syncError,type Progress as SyncProgress} from './lib/folder-sync';
 let syncDialog:{path:string;sid?:string}|null=null;
 async function joinedSync(path:string){
  try{
   if(!roots.some(root=>inside(path,root.path)))await api('add_root',{path});
   await openLibraryFolder(path);
  }catch(e){notify($t('已加入同步，但索引更新失败。')+' '+$t(String(e)))}
 }
 onMount(()=>{
  if(web)return;
  const unsubscribe=syncNotice.subscribe(message=>{if(message){notify($t(message));syncNotice.set('')}});
  const changed=new Set<string>();
  let timer:ReturnType<typeof setTimeout>|undefined, stop:(()=>void)|undefined, disposed=false;
  async function apply(){
   if(disposed)return;
   const affected=new Set<string>();
   for(const sid of changed){
    const path=$syncSpaces.find(s=>s.sid===sid)?.path;
    if(!path||[...removedPaths].some(dir=>inside(path,dir)))continue;
    const root=roots.find(r=>inside(path,r.path));
    if(root)affected.add(root.path);
   }
   changed.clear();
   for(const path of affected){
    try{await api('refresh_root',{path})}
    catch(e){notify($t('文件已同步，但索引更新失败。')+' '+$t(String(e)))}
   }
   await refresh();
  }
  const syncFailed=(e:unknown)=>notify($t(syncError(e)));
  void listen<SyncProgress>('folder-sync-progress',({payload})=>{
   if(disposed)return;
   const {stage,sid}=payload;
   if(stage==='changed'||stage==='done'){
    void refreshSpaces().catch(syncFailed);
   }else if(stage==='applied'){
    changed.add(sid);
    clearTimeout(timer);
    timer=setTimeout(()=>{void apply().catch(syncFailed)},500);
   }else{
    syncSpaces.update(rows=>rows.map(row=>row.sid===sid?{...row,progress:payload}:row));
   }
  }).then(unlisten=>{if(disposed)unlisten();else stop=unlisten}).catch(syncFailed);
  if('__TAURI_INTERNALS__' in window)void refreshSpaces().catch(syncFailed);
  return ()=>{disposed=true;stop?.();clearTimeout(timer);unsubscribe()};
 });
 import FolderPicker from './components/FolderPicker.svelte';
 import FolderIndexSettings from './components/FolderIndexSettings.svelte';
 import type {FolderIndexOptions} from './lib/types';
 let folderIndexPath='';
 import {rememberScroll} from './lib/remember-scroll';
 import Onboarding from './components/Onboarding.svelte';
 import QuickSetup from './components/QuickSetup.svelte';
 import ActionMenu from './components/ui/ActionMenu.svelte';import type{MenuState}from './components/ui/ActionMenu.svelte';
 import ToolCall from './components/ToolCall.svelte';
 import CitationDocument from './components/CitationDocument.svelte';
 import FigureGallery from './components/FigureGallery.svelte';
 import FigureViewer from './components/FigureViewer.svelte';
 import {aliasStreamedFigures} from './lib/figures';
 import type {FigureDisplayMode} from './lib/markdown';
 import Reasoning from './components/Reasoning.svelte';
 import AnswerProcess from './components/AnswerProcess.svelte';
 import ReasoningControl from './components/ReasoningControl.svelte';
 import ContextUsage from './components/ContextUsage.svelte';
 import {modelCapability,type ReasoningEffort} from './lib/reasoning';
 import {followChat} from './lib/chat-scroll';
 import {answerHtml} from './lib/answer-html';
 import {savedFiles} from './lib/saved-files';
 import SavedFile from './components/SavedFile.svelte';
 import {answerEvents} from './lib/answer-events';
 import {shortcutLabel,type QuickSearchConfiguration} from './lib/quick-search';
 import {subscribeDataChanges} from './lib/data-changes';
 import {indexTaskKey,stableRows} from './lib/stable-snapshot';
 import HighlightedDocument from './components/HighlightedDocument.svelte';import HtmlDocument from './components/HtmlDocument.svelte';import{highlightedText,searchSnippet,searchText,documentMatchIndex}from './lib/search-highlights';import{legacyPreview}from './lib/preview-mode';import{formatSearchProgressMeta,searchStageLabel}from './lib/search-progress';
 import Tree from './components/Tree.svelte';import SettingsPanel from './components/Settings.svelte';import UpdateNotification from './components/UpdateNotification.svelte';import{api}from './lib/api';import ChatImageGrid from './components/ChatImageGrid.svelte';import{open}from '@tauri-apps/plugin-dialog';import{icon,logo,siteBadge}from './lib/icons';import{basename,dirname,normalizeScope,documentResults,escaped,fileName,inside,indexedSourcePath,isMarkdown,isRtf,isHtml,readonlyHtml,compactNumber,durationLabel,discoveryUrl,publicationOrigin,publicationRssUrl,publicationSiteUrl}from './lib/domain';import type{Root,Entry,FileInfo,Document,Draft,Settings,Conversation,Candidate,Progress,SearchProgress,QueryOutput,SearchSummaryResult,Message,McpCredentials,ToolApproval,ToolCallRecord,ChatImage,AnswerFigure}from './lib/types';
 let librarySessions:Record<string,LibrarySession>={'':createLibrarySession()};let libraryRevision=0;let exploreReturn='';let documentFromSearch=false,documentFromConversation=false,documentSearchScroll=0,documentConversationScroll=0,documentInitialMatch=0;let chatLog:HTMLDivElement;
 $:if(selected&&!librarySessions[selected])librarySessions={...librarySessions,[selected]:createLibrarySession()};
 let roots:Root[]=[],files:FileInfo[]=[],conversations:HistoryItem[]=[],settings:Settings|null=null,cache:Record<string,Entry[]>={},expanded=new Set<string>(JSON.parse(localStorage.getItem('sag.sidebar.expanded')??'[]'));
 let recentDocuments:string[]=[];
 function rememberDocument(path:string){
  recentDocuments=[path,...recentDocuments.filter(item=>item!==path)].slice(0,20);
 }
 let documentReadRequest=0;let documentTrace:DocumentTrace|undefined;
 let loadingDocument=0,editorMode:'view'|'edit'|'edit-from-view'='edit';
 $:editorViewing=editorMode==='view';
 const keyboard=new IsUsingKeyboard();
 function previewTransition(node:HTMLElement,kind:'overlay'|'dialog'){
  return surface(node,{kind,keyboard:keyboard.current||node.classList.contains('document-inline')});
 }
 let LargeReader:typeof import('./components/LargeDocumentReader.svelte').default;
 let previewTrace:DocumentTrace|undefined,suspendedPreview:Candidate|null=null;
 function nextDocumentReadRequest(){loadingDocument=0;cancelDocumentTrace();return ++documentReadRequest;}
 let readOnlyDoc:Document|null=null;let searchTerms:string[]=[],documentSearchTerms:string[]=[];
 // A large Markdown file opens in the progressive reader; the editor loads on demand.
 let largeDoc:Document|null=null,largeDocCandidate:Candidate|null=null,fileReader:typeof import('./components/LargeDocumentReader.svelte').default|null=null;
 let previewReader:{doc:Document;Reader:typeof import('./components/MarkdownReader.svelte').default;model:import('./lib/document-model').MarkdownModel;target:number;terms:string[]}|null=null;
let previewDocument:Document|null=null,previewInitialMatch=0,previewLoading=false,previewError='',previewRequest=0;
 let view='ask',selected='',readingFolder='',collapsed=false,conversation:Conversation|null=null,ask='',search='',searched=false,results:Candidate[]=[],focus:Candidate|null=null,preview='',source:Candidate|null=null;
 let helpMode=false,helpQuestion=-1;
 const isAssistantConversation=(conversation:Conversation)=>conversation.messages.some(message=>message.help===true);
 let historyHelp=false,historyMore=false,historyLoading=false;
 const historyDepth=[historyPageSize,historyPageSize];
 $: visibleConversations=historyHelp===helpMode?conversations:[];
 $: if(historyHelp!==helpMode)void history().catch(e=>notify($t(String(e))));
 const helpQuestions=['怎么添加文件夹？','怎么配置模型？','怎么在浏览器里访问？'];
 $:chatProfile=settings?.model_profiles?.[settings.answer.model];
 $:chatFileTools=chatProfile?.mcp_tools?.['builtin:local'];
 $:canDraftDocuments=!web&&chatProfile?.sag2_enabled!==false&&(!chatFileTools||chatFileTools.includes('write')&&chatFileTools.includes('edit'));
 $:helpSuggestion=helpMode&&!conversation&&!pending?$t(helpQuestions[helpQuestion]):'';
 let sidebarMotion=false,sidebarAnimations:Animation[]=[];
 let viewportWidth=window.innerWidth,mobileSidebarOpen=false;
 const defaultSidebarWidth=252,minSidebarWidth=200;
 let sidebarWidth=Number(localStorage.getItem('sag.sidebar.width'))||defaultSidebarWidth;
 $: maxSidebarWidth=Math.min(520,viewportWidth-428);
 $: visibleSidebarWidth=Math.max(minSidebarWidth,Math.min(maxSidebarWidth,sidebarWidth));
 function saveSidebarWidth(width:number){
  sidebarMotion=false;
  sidebarWidth=Math.max(minSidebarWidth,Math.min(maxSidebarWidth,width));
  localStorage.setItem('sag.sidebar.width',String(sidebarWidth));
 }
 function startSidebarResize(e:PointerEvent){
  if(e.button!==0||!e.isPrimary)return;
  sidebarMotion=false;
  const handle=e.currentTarget as HTMLElement,initial=sidebarWidth,offset=e.clientX-visibleSidebarWidth;
  handle.setPointerCapture(e.pointerId);
  const move=(event:PointerEvent)=>{
   if(event.pointerId===e.pointerId)sidebarWidth=Math.round(event.clientX-offset);
  };
  handle.addEventListener('pointermove',move);
  handle.addEventListener('lostpointercapture',()=>{
   handle.removeEventListener('pointermove',move);
   if(sidebarWidth!==initial)saveSidebarWidth(sidebarWidth);
  },{once:true});
 }
 function sidebarResizeKey(e:KeyboardEvent){
  if(e.key!=='ArrowLeft'&&e.key!=='ArrowRight')return;
  e.preventDefault();
  e.stopPropagation();
  saveSidebarWidth(visibleSidebarWidth+(e.key==='ArrowRight'?16:-16));
 }
 let sidebarToggle:HTMLElement|null=null,mobileSidebarToggle:HTMLElement|null=null;
 $: narrowLayout=viewportWidth<=680;
 $: if(!narrowLayout)mobileSidebarOpen=false;
 async function toggleMobileSidebar(open:boolean){
  mobileSidebarOpen=open;
  await tick();
  (open?sidebarToggle:mobileSidebarToggle)?.focus();
 }
 let composing=false,compositionEndedAt=-Infinity;
 let skillPicker=false;
 $:canCompact=!web&&!helpMode&&!askBusy&&!cancellingAsk&&!pending&&!!conversation?.messages.length
  &&conversation.messages.at(-1)?.context?.summary?.covered_turns!==conversation.messages.length;
 $:chatSkills=web||helpMode?[]:[
  ...(chatProfile?.markdown_writing_enabled!==false?[{name:'markdown-writing',label:$t('Markdown 写作'),description:$t('整理资料，保留引用和配图')}]:[]),
  ...(settings?.custom_skills??[]).filter(s=>chatProfile?.enabled_skills?.includes(s.name)).map(s=>({name:s.name,label:s.name,description:s.description})),
  ...(canCompact?[{name:'/compact',label:'/compact',description:$t('立即压缩')}]:[])
 ];
 function filterSkills(items:{name:string;label:string;description:string}[],term:string){
  return items.filter(s=>s.name==='/compact'?s.name.startsWith(term):['/skill:'+s.name,'/'+s.name,'/'+s.label].some(label=>label.toLowerCase().startsWith(term.toLowerCase())));
 }
 $:matchingSkills=skillPicker?filterSkills(chatSkills,mentionTerm):[];
 $:skillWithoutInput=chatSkills.some(s=>ask.trim()==='/skill:'+s.name);
 function chooseSkill(index:number){
  if(matchingSkills[index].name==='/compact'){void compactChat(true);return}
  const command='/skill:'+matchingSkills[index].name;
  ask=command+' '+askInput.value.slice(askInput.selectionStart).trimStart();
  closeMention();
  tick().then(()=>{askInput.focus();askInput.setSelectionRange(command.length+1,command.length+1)});
 }
 let fileScopePath='',references:string[]=[],mention=false,mentionTerm='',mentionIndex=0,mentionStart=0,mentionEnd=0,askInput:HTMLTextAreaElement;
 let composer:HTMLFormElement,workspaceHeader:HTMLDivElement,workspaceContent:HTMLDivElement,mentionSide:'top'|'bottom'='top';
 type SearchMode='search'|'deep_search'|'search_names';
 let searchMode:SearchMode=(localStorage.getItem('sag.search.mode') as SearchMode|null)??'deep_search';let searchModeChosen=localStorage.getItem('sag.search.mode')!==null;
 let nameMatches:Entry[]=[],nameSearchList:HTMLUListElement|null=null;
 let quickHits:QuickSearchHit[]|null=null;
 let namedPreview:(Entry & {unindexed?:boolean})|null=null,focusedEntry:Entry|null=null;
 $:if(settings&&!searchModeChosen&&!jevReady)searchMode='search';
 let searchHistory:string[]=[],searchInput:HTMLInputElement;
 let searchPagination:SearchPagination|null=null,searchPage=1,searchQuestion='',paging=false,searchList:HTMLDivElement;
 let summaryJob='',summaryText='',summaryError='',summaryBusy=false,summaryEvidence:Candidate[]=[];
 $:priceStore=settings?.show_cost_estimates?modelPrices:undefined;
 $:prices=$priceStore;
 let summaryModel='';
 let summaryContext:SearchSummaryResult['context']|null=null;
 let searchStopped=false,searchRanked=false,searchElapsed:number|null=null,searchJobKind:SearchMode='deep_search',searchError='';
 let pendingHistoryLength=0,chatScrollKey=0;
 let followUps:FollowUp[]=[];
 $:queuedQuestions=followUps.filter(item=>item.chat===conversation?.id);
 let askJob='',cancellingAsk='',searchJob='',askStage='',searchStage='',askBusy=false,searchBusy=false;
 let searchProgress:SearchProgress|null=null,searchProgressCount=0,searchHeartbeatCount=0,searchLiveElapsed:number|null=null,searchStartedAt:number|null=null;
 let searchElapsedTimer:ReturnType<typeof setInterval>|undefined;
 let askSearchProgress:SearchProgress|null=null,askSearchCount=0,askHeartbeatCount=0;
 function stopSearchElapsedTimer(){clearInterval(searchElapsedTimer);searchElapsedTimer=undefined;searchStartedAt=null;searchLiveElapsed=null;}
 function startSearchElapsedTimer(){
  stopSearchElapsedTimer();
  searchStartedAt=performance.now();searchLiveElapsed=0;
  searchElapsedTimer=setInterval(()=>{
   if(searchStartedAt!==null)searchLiveElapsed=Math.max(searchProgress?.elapsed_ms??0,Math.round(performance.now()-searchStartedAt));
  },200);
 }
 let askImages:ChatImage[]=[],imageInput:HTMLInputElement;
 let photoDraftGeneration=0,pendingPhotoUploads=0,browserPickerDraft:number|undefined;
 function resetDraftPhotos(){photoDraftGeneration++;pendingPhotoUploads=0;askImages=[];}
 let activeTools=new Map<string,string>(),pending:Message|null=null,toast='',undo:(()=>Promise<void>)|null=null;
 $:busy=view==='search'?searchBusy:askBusy||!!cancellingAsk;
 $:stage=view==='search'?searchStage:askStage;
 let noticeTimer:ReturnType<typeof setTimeout>;
 let draft:Draft|null=null,dirty=false,EditorComponent:any=null,draftTimer:ReturnType<typeof setTimeout>;
 let quitPending=false;
 let indexDetailsOpen=false,indexPaused=false;
 let failedIndexFiles=0,rebuildingFailedIndexes=false,failedIndexRetryError='';
 let failedIndexDocuments:IndexFailure[]=[],retryDocuments:IndexFailure[]=[],retryCycleActive=false;
 let recentIndexedFiles:string[]=[],workspaceSnapshotLoaded=false;
 let indexTasks:IndexStatus['tasks']=[];
 let conversionStates:NonNullable<IndexStatus['conversion_states']>=[];
 let indexProgress:IndexProgress|null=null;
 let dismissedIndexResult:string|null=null,activeIndexCardHidden=false;
 $:indexResultSignature=JSON.stringify([roots.map(({path,status,count,error})=>({path,status,count,error})),failedIndexDocuments,failedIndexFiles]);
 $:if(indexing||indexPaused||retryCycleActive||rebuildingFailedIndexes)dismissedIndexResult=null;
 $:if(!indexing&&!indexPaused&&!retryCycleActive&&!rebuildingFailedIndexes)activeIndexCardHidden=false;
 $:indexing=indexTasks.length>0||roots.some(r=>r.status!=='ready'&&r.status!=='error'&&r.status!=='partial');
 $:indexParserCandidates=indexTasks.filter(task=>!!indexProgress&&(!indexProgress.stage||task.stage===indexProgress.stage)&&(indexProgress.id?indexTaskKey(task)===indexProgress.id:task.path===indexProgress.path&&(!indexProgress.kind||task.kind===indexProgress.kind)));
 $:indexParserTask=indexParserCandidates.length===1?indexParserCandidates[0]:undefined;
 // First-run onboarding must not depend on service startup completing.
 let onboardingOpen=!web&&localStorage.getItem('sag.onboarding.seen')!=='1';
 let quickSetupOpen=false;
 let startupError='',retrying=false;
 // Treat a missing field as configured: older services omit `has_key`, and the backend still reports precise errors.
 $:answerReady=!settings||!settings.answer||(settings.answer.model??'').trim()!==''&&(settings.answer.auth_mode==='none'||settings.answer.has_key!==false);
 $:jevReady=!settings||!settings.jev||(settings.jev.model??'').trim()!==''&&(settings.jev.auth_mode==='none'||settings.jev.has_key!==false);
 async function loadWorkspace(){startupError='';settings=await api<Settings>('get_settings');
  if(discoverAvailable){
   localSharing=await channels.loadSites();
   void checkSites();
  }
  setLanguage(settings.language);if(settings.credential_error)notify(settings.credential_error);searchHistory=JSON.parse(localStorage.getItem('sag.search.history')??'[]');tabPreferences=readTabs(settings,availableTabs,canManage);view=tabPreferences.start;await Promise.all([refresh(),history(),web?api<string>('web_library').then(path=>webLibrary=path):undefined]);if(web&&view==='files'&&roots.length)await browse(roots[0].path,true);startupError='';}
 async function retryStartup(){if(retrying)return;retrying=true;loading=true;try{await loadWorkspace();}catch(e){startupError=String(e)}finally{retrying=false;loading=false}}
 function closeOnboarding(){localStorage.setItem('sag.onboarding.seen','1');onboardingOpen=false;}
 function openQuickSetup(){quickSetupOpen=true;}
 let historySearchOpen=false,historyRequest=0,newDocumentFolder='';
 let folderPicker:{initialTab:'folders'|'imports'|'sync';initialDirectory:string}|null=null;
 let webLibrary='',creatingWebFolder=false;
 let chooseSaveFolder:((folder:string|null)=>void)|null=null;
 let saveFolderExpanded=new Set<string>(),saveFolderError='',saveNameNeeded=false;
 let saving=false;
 $:if(chooseSaveFolder&&!newDocumentFolder&&roots.length)newDocumentFolder=roots[0].path;
 let settingsOpen=false,settingsPage='general',scopeOpen=false,scope:string[]=[],scopeDraft:string[]=[],scopeExpanded=new Set<string>();
 let quickSearchConfiguration:QuickSearchConfiguration|null=null;
 let quickSearchHintDismissed=localStorage.getItem('sag.quick-search-hint.dismissed')==='1';
 $:if(!web&&view==='search'&&!searched&&!settingsOpen&&!quickSearchHintDismissed)void api<QuickSearchConfiguration>('get_quick_search').then(value=>quickSearchConfiguration=value).catch(e=>notify($t(String(e))));
 let menu:(MenuState & {entryPath?:string})|null=null;let toolApproval:ToolApproval|null=null;
 type CleanupAction='delete_file'|'clear_folder'|'delete_folder';
 let removal:{path:string;file:boolean;action?:CleanupAction;pause?:boolean}|null=null,removing=false,removeError='';
 $:removingRoots=removal&&!web&&!removal.file?$syncSpaces.filter(row=>row.path&&!row.archived&&!row.plan.paused&&inside(row.path,removal!.path)):[];
 $:sharedDeletion=removal&&!web&&$syncSpaces.some(row=>!row.archived&&row.path&&row.path!==removal!.path&&inside(removal!.path,row.path)&&(row.manager||row.mode==='two'));
 let renderedAnswers:Record<string,ReturnType<typeof import('./lib/markdown').renderAnswer>>={};
 let answerRenderer:typeof import('./lib/markdown').renderAnswer|undefined;
 let answerRendererLoading:Promise<void>|undefined;
 function readFigureDisplay():FigureDisplayMode{try{return localStorage.getItem('sag.answer.figureDisplay')==='gallery'?'gallery':'inline'}catch{return 'inline'}}
 let figureDisplay:FigureDisplayMode=readFigureDisplay();
 let inlineFigureViewer:{figures:AnswerFigure[];index:number;evidence:Candidate[]}|null=null;
 function saveFigureDisplay(mode:FigureDisplayMode){
  if(mode===figureDisplay)return;
  localStorage.setItem('sag.answer.figureDisplay',mode);
  figureDisplay=mode;
 }
 function handleAnswerClick(event:MouseEvent,m:Message,rendered:ReturnType<typeof import('./lib/markdown').renderAnswer>|undefined){
  const figureButton=(event.target as HTMLElement).closest<HTMLElement>('[data-figure-open]');
  if(figureButton&&rendered?.figures.length){
   const idx=Number(figureButton.dataset.figureOpen);
   if(Number.isInteger(idx)&&idx>=0&&idx<rendered.figures.length){
    inlineFigureViewer={figures:rendered.figures,index:idx,evidence:m.evidence};
   }
   return;
  }
  const citation=(event.target as HTMLElement).closest<HTMLElement>('[data-citation]');
  if(citation)source=m.evidence[Number(citation.dataset.citation)];
 }
 let renameId='',renameTitle='',renameError='',renaming=false,leave:((value:boolean)=>void)|null=null,loading=true,error='';
 let editingMessage:number|null=null,editingText='',retryIndex:number|null=null,messageInput:HTMLTextAreaElement;
 const mac=/Mac/i.test(navigator.userAgent);
 $:scopeLabel=scope.length===0?$t("全部文件"):scope.length===1?(scope[0]===subscriptionPath?$t('订阅内容'):basename(scope[0])):$t("{value0} 个文件夹",{value0:scope.length});
 // Show subscriptions beside the library without adding another indexed root.
 $:activeCache=removedPaths.size?Object.fromEntries(Object.entries(cache).map(([path,entries])=>[path,entries.filter(entry=>!removedPaths.has(entry.path))])):cache;
 $:subscriptionEntry=libraryPath?activeCache[libraryPath]?.find(entry=>entry.name==='subscriptions'&&entry.directory&&!entry.symlink):undefined;
 $:subscriptionPath=subscriptionEntry?.path;
 let folderIcons:Map<string,string>;
 $:{
  const icons=new Map<string,string>();
  if(subscriptionPath)icons.set(subscriptionPath,'folder-rss');
  for(const site of localSharing.subscribed)if(site.localPath&&!site.remoteRemoved)icons.set(site.localPath,'folder-rss');
  for(const space of $syncSpaces)if(space.path&&!space.archived)icons.set(space.path,'folder-sync');
  for(const site of localSharing.published)if(!site.remoteRemoved)icons.set(site.path,'globe');
  folderIcons=icons;
 }
 // A locally retained subscription folder can later become a publication source.
 $:publishedRoots=subscriptionPath?(activeCache[subscriptionPath]??[]).filter(entry=>entry.directory&&!entry.symlink&&folderIcons.get(entry.path)==='globe'):[];
 $:navigationRoots=[...roots.filter(root=>!pendingRemovals.has(root.path)).map(root=>({...root,directory:true,symlink:false})),...publishedRoots,...(subscriptionEntry?[{...subscriptionEntry,name:$t('订阅内容')}]:[])];
 function groupSubscriptions(entries:Record<string,Entry[]>,subscription:Entry|undefined,published:Entry[]){
  return subscription?{
   ...entries,
   [libraryPath]:entries[libraryPath].filter(entry=>entry!==subscription),
   [subscription.path]:(entries[subscription.path]??[]).filter(entry=>!published.includes(entry))
  }:entries;
 }
 // Keep the original rows until the system accepts the move to Trash.
 $:visibleCache=pendingRemovals.size?Object.fromEntries(Object.entries(cache).map(([path,entries])=>
  [path,entries.filter(entry=>pendingRemovals.get(entry.path)!=='trash')])):cache;
 $:navigationCache=groupSubscriptions(visibleCache,subscriptionEntry,publishedRoots);
 $:pickerCache=groupSubscriptions(activeCache,subscriptionEntry,publishedRoots);
 $:currentEntries=navigationCache[selected]||[];
 $:newestFirst=!!selected&&(
  (!!subscriptionPath&&inside(selected,subscriptionPath))||
  localSharing.subscribed.some(site=>!site.remoteRemoved&&site.localPath&&inside(selected,site.localPath))||
  localSharing.published.some(site=>!site.remoteRemoved&&inside(selected,site.path))
 );
 $:directoryEntries=selected?currentEntries:navigationRoots;
 $:pasteRows=pasting?.folder===selected?pasting.entries:[];
 let indexedPaths:Map<string,FileInfo>;
 $:{
  const byPath=new Map<string,FileInfo>();
  for(const file of files){
   byPath.set(file.path,file);
   byPath.set(indexedSourcePath(file.path,file.source_path),file);
  }
  indexedPaths=byPath;
 }
 $:chatFile=!helpMode&&scope.length===1&&(scope[0]===fileScopePath||indexedPaths.has(scope[0]))?scope[0]:'';
 $:composerFiles=chatFile?[chatFile,...references.filter(path=>path!==chatFile)]:references;
 $:folderFiles=selected?directoryEntries.flatMap(entry=>indexedPaths.get(entry.path)??[]):files;
 $:sidebarFolders=Object.fromEntries(Object.entries(navigationCache).map(([path,entries])=>[path,entries.filter(entry=>entry.directory&&!entry.name.startsWith('.'))]));
 $:if(view!=='document'&&(readOnlyDoc||largeDoc)){readOnlyDoc=null;largeDoc=null;largeDocCandidate=null;fileReader=null;}
 $:if(!previewDocument&&previewReader)previewReader=null;
 // Keep only the candidate and versioned scroll anchor while a large preview is offscreen.
 $:if((view!=='search'||!focus)&&previewDocument&&isLargeMarkdown(previewDocument)){
  suspendedPreview=focus;previewDocument=null;previewTrace?.cancel();
 }
 $:if(view==='search'&&focus&&focus===suspendedPreview&&!previewDocument&&!previewLoading)void focusResult(focus,true,true);
 let previewWidth=localStorage.getItem('sag.markdownPreviewWidth')??'standard';
 function changePreviewWidth(value:string){
  previewWidth=value;
  localStorage.setItem('sag.markdownPreviewWidth',value);
 }
 $:previewDoc=view==='editor'&&editorViewing?draft:view==='document'?largeDoc??(documentFromSearch||documentFromConversation?null:readOnlyDoc):null;
 $:workspacePage=previewDoc?(taskDocument===previewDoc.path?'tasks':documentFromSearch?'search':documentFromConversation?'ask':'files'):view;
 $:fileView=workspacePage==='files'||workspacePage==='document'||workspacePage==='editor';
 $:activeTab=visibleTabs.findIndex(tab=>tab.id===(fileView?'files':workspacePage));
 $:welcomeMotionEnabled=!web&&!onboardingOpen&&!settingsOpen&&!scopeOpen&&!quickSetupOpen&&!historySearchOpen&&!mobileSidebarOpen;
 let slideWorkspaceTab=false;
 $:libraryAncestors=folderParents(selected,navigationRoots);
 function folderParents(path:string,folders:{name:string;path:string}[]){
  // Subscriptions and published folders can be separate sidebar roots inside sag-wiki.
  const root=folders.filter(entry=>inside(path,entry.path)).sort((a,b)=>b.path.length-a.path.length)[0];
  const parents:{name:string;path:string}[]=[];
  if(root&&root.path!==path){
   for(let parent=dirname(path);parent.length>root.path.length;parent=dirname(parent)){
    parents.unshift({path:parent,name:basename(parent)});
   }
   parents.unshift(root);
  }
  return parents;
 }
 $:shownMessages=pending?conversation?.messages.slice(0,pendingHistoryLength)||[]:conversation?.messages||[];
 $:displayedMessages=[...shownMessages,...(pending?[pending]:[])];
 $:answerHasError=view==='ask'&&displayedMessages.some(message=>message.error&&$t(message.error)===$t(error));
 $:if(displayedMessages.length){figureDisplay;$language;void renderAnswers(displayedMessages);}
 function sameAnswerFigures(a:AnswerFigure[],b:AnswerFigure[]){
  if(a.length!==b.length)return false;
  for(let i=0;i<a.length;i++){
   const x=a[i],y=b[i];
   if(x.number!==y.number||x.index!==y.index||x.figure.id!==y.figure.id||x.figure.path!==y.figure.path||x.figure.caption!==y.figure.caption||x.figure.page!==y.figure.page)return false;
  }
  return true;
 }
 function sameAnswerSources(a:ReturnType<NonNullable<typeof answerRenderer>>['sources'],b:ReturnType<NonNullable<typeof answerRenderer>>['sources']){
  if(a.length!==b.length)return false;
  for(let i=0;i<a.length;i++){
   if(a[i].number!==b[i].number||a[i].first.id!==b[i].first.id||a[i].first.path!==b[i].first.path||a[i].first.hash!==b[i].first.hash)return false;
  }
  return true;
 }
 let renderedBySlot:ReturnType<NonNullable<typeof answerRenderer>>[]=[];
 function answerKey(message:Message){return JSON.stringify([message===pending,figureDisplay,$language,message.question,message.answer,message.tool_calls?.map(call=>[call.id,call.answer_offset]),message.reasoning_blocks?.map(block=>[block.answer_offset,block.tool_count]),message.evidence.map((candidate)=>{const {id,path,hash,figures}=candidate;return[id,path,hash,figures?.map(figure=>figure?.path)]})]);}
 function loadAnswerRenderer(){return answerRendererLoading??=import('./lib/markdown').then(module=>{answerRenderer=module.renderAnswer;renderAnswers(displayedMessages)});}
 function renderAnswers(messages:Message[]){
  if(!answerRenderer){void loadAnswerRenderer();return;}
  const next:typeof renderedAnswers={};
  const nextSlots:typeof renderedBySlot=[];
  for(let index=0;index<messages.length;index++){
   const message=messages[index];
   const key=answerKey(message);
   let rendered=renderedAnswers[key];
   if(!rendered){
    rendered=renderAnswerSafely(message);
    const previous=renderedBySlot[index];
    if(previous){
     if(sameAnswerFigures(previous.galleryFigures,rendered.galleryFigures))rendered={...rendered,galleryFigures:previous.galleryFigures};
     if(sameAnswerSources(previous.sources,rendered.sources))rendered={...rendered,sources:previous.sources};
    }
   }
   next[key]=rendered;
   nextSlots[index]=rendered;
  }
  renderedBySlot=nextSlots;
  renderedAnswers=next;
 }
 // A renderer failure on one answer must not blank every answer: show that answer as plain text.
 function renderAnswerSafely(message:Message):ReturnType<NonNullable<typeof answerRenderer>>{
  const streaming=message===pending;
  try{
   return answerRenderer!(message.answer,message.evidence,message.tool_calls,message.reasoning_blocks,figureDisplay,streaming);
  }catch(error){console.error(error);const plain=(text:string)=>escaped(text).replace(/\n/g,'<br>');const events=answerEvents(message.tool_calls,message.reasoning_blocks).map(event=>({...event,html:plain(message.answer.slice(event.from,event.offset))}));return {html:plain(message.answer.slice(events.at(-1)?.offset??0)),events,sources:[],figures:[],galleryFigures:[]};}
 }
 $:rankedGroups=documentResults(results);
 $:groups=searchRanked?rankedGroups.slice((searchPage-1)*20,searchPage*20):rankedGroups;
 $:searchRows=quickHits?quickHits.map(hit=>'entry' in hit
  ?{path:hit.entry.path,entry:hit.entry,group:null}
  :{path:hit.candidate.path,entry:null,group:{first:hit.candidate,matches:[hit.candidate]}})
  :groups.map(group=>({path:group.first.path,entry:null,group}));
 $:searchStageText=searchStageLabel(stage,$t);
 $:searchMeta=formatSearchProgressMeta(searchStage,searchProgressCount,searchProgress,searchLiveElapsed,searchHeartbeatCount,$t,true);
 $:askToolMeta=formatSearchProgressMeta(askStage,askSearchCount,askSearchProgress,askSearchProgress?.elapsed_ms??null,askHeartbeatCount,$t);
 $:askToolDetail=[askToolMeta.summary,askToolMeta.detail].filter(Boolean).join(' · ');
 $:mentions=skillPicker?[]:files.filter(f=>!composerFiles.includes(f.path)&&(f.name.toLowerCase().includes(mentionTerm.toLowerCase())||f.path.toLowerCase().includes(mentionTerm.toLowerCase()))).slice(0,20);
 $:if(settings){applyTheme(settings.theme);document.documentElement.style.setProperty('--editor-font-size',`${settings.editor_size}px`)}
 onMount(watchSystemTheme);
 const siteSummary=(item:SharedKnowledge|Publication)=>{
  const hasSite='theme' in item?item.theme!==null:item.hasSite;
  const locked='protectedSite' in item?item.protectedSite:!!item.credential;
  return {id:item.id,name:item.title,expired:!!item.remoteRemoved,avatar:item.avatar||siteBadge(locked?'lock':hasSite===false?'rss':'globe'),hasSite};
 };
 function syncDiscoverPreview(frame:HTMLIFrameElement,initial:{records:LocalSharing;active:boolean}){
  let {records,active}=initial;
  const subscriptionsEnabled=channels.connected&&location.pathname!=='/bench/docs.html';
  const slowTimer=window.setTimeout(()=>discoverSlow=true,15000);
  function ready(){
   window.clearTimeout(slowTimer);
   discoverReady=true;
  }
  let visibleCodes=new Set<string>();
  const downloaded=new Map<string,string>();
  const downloading=new Map<string,Set<string>>();
  const root=document.documentElement,origin=new URL(discoverUrl).origin;
  let showingRecords:keyof LocalSharing|undefined;
  const sendTheme=()=>frame.contentWindow?.postMessage({subscriptionsEnabled,articleDownloads:subscriptionsEnabled,manualSync:subscriptionsEnabled,publicationActions:channels.connected,publishOrigin:channels.connected?publicationOrigin:undefined,type:'sag-wiki:theme',theme:root.dataset.theme,headerHeight:workspaceHeader.offsetHeight},origin);
  const sendRecords=()=>frame.contentWindow?.postMessage({type:'sag-wiki:sharing-preview',records:{
   published:records.published.map(item=>({...siteSummary(item),protectedSite:item.protectedSite,code:visibleCodes.has(item.code)?item.code:undefined})),
   subscribed:records.subscribed.map(item=>({...siteSummary(item),code:visibleCodes.has(item.code)?item.code:undefined}))
  }},origin);
  const onLoad=()=>{sendTheme();sendRecords()};
  let lookupResult:channels.Lookup|null=null,request=0;
  const receive=async(event:MessageEvent)=>{
   if(event.origin!==origin||event.source!==frame.contentWindow)return;
   const data=event.data;
   if(subscriptionsEnabled&&data?.type==='sag-wiki:site-ids'&&Array.isArray(data.codes)){
    ready();
    visibleCodes=new Set(data.codes);
    sendRecords();
   }else if(data?.type==='sag-wiki:lookup-publication'&&typeof data.code==='string'){
    if(channels.connected){
     const current=++request;
     lookupResult=null;
     if(data.origin!==publicationOrigin||typeof data.request!=='number')return;
     let found:channels.Lookup|null=null,message='';
     try{
      found=await channels.lookup(data.code,data.token||undefined,data.password||undefined);
      if(found&&!found.hasSite&&!data.rss){found=null;message='请输入 RSS 链接。'}
     }catch(e){message=String(e)}
     if(current!==request)return;
     if(found){
      const own=localSharing.published.find(p=>p.code===found.code&&!p.remoteRemoved);
      const saved=localSharing.subscribed.find(s=>s.code===found.code);
      found.id=own?.id??saved?.id??found.id;
      if(saved&&found.token&&found.credential&&!new URL(saved.rssUrl!).searchParams.has('token')){
       saveSubscription(await channels.updateAccess(saved,found.credential,found.token));
      }
     }
     lookupResult=found;
     frame.contentWindow?.postMessage({type:'sag-wiki:publication-result',request:data.request,
      result:found?{id:found.id,title:found.title,subtitle:found.subtitle,avatar:siteSummary(found).avatar}:null,needsPassword:!message&&!found,message:$t(message)},origin);
     return;
    }
    const published=localSharing.published.find(entry=>entry.code===data.code);
    const record=data.code===demoSharing.code?demoSharing:published;
    const validLink=data.rss||published?.theme!==null;
    const authorized=published?.protectedSite
     ? data.rss&&published.access?.some(entry=>entry.token===data.token)
     : !data.token;
    const result=record&&validLink&&authorized?{id:record.id,title:record.title,subtitle:record.subtitle,avatar:siteSummary(record).avatar}:null;
    frame.contentWindow?.postMessage({type:'sag-wiki:publication-result',request:data.request,result,
     needsLink:validLink&&published?.protectedSite&&!authorized},origin);
   }else if(channels.connected&&view==='discover'&&data?.type==='sag-wiki:preview-site'&&typeof data.id==='string'){
    const item=lookupResult?.id===data.id?lookupResult:localSharing.published.find(p=>p.id===data.id)??localSharing.subscribed.find(s=>s.id===data.id);
    if(!item||item.remoteRemoved)return;
    try{
     const articles=await channels.preview(item);
     frame.contentWindow?.postMessage({type:'sag-wiki:site-articles',id:item.id,articles},origin);
    }catch(error){
     frame.contentWindow?.postMessage({type:'sag-wiki:site-articles',id:item.id,message:$t(String(error))},origin);
    }
   }else if(subscriptionsEnabled&&data?.type==='sag-wiki:download-article'){
    const {article,code,id,key}=data;
    if(typeof article!=='string'||!/^[A-Za-z0-9_-]{1,80}$/.test(article)||typeof key!=='string')return;
    const site=typeof id==='string'
     ? lookupResult?.id===id?lookupResult:records.published.find(p=>p.id===id)??records.subscribed.find(s=>s.id===id)
     : typeof code==='string'&&visibleCodes.has(code)&&/^[A-Z0-9]{12}$/.test(code)?{code}:null;
    const token=site?.code+'/'+article;
    const pending=downloading.get(token);
    if(pending){pending.add(key);return}
    const keys=new Set<string>([key]);
    downloading.set(token,keys);
    try{
     if(!active||!site||('remoteRemoved' in site&&site.remoteRemoved))return;
     const local=downloaded.get(token);
     if(local){await browse(dirname(local),true,local);return}
     const saved=await channels.downloadArticle(site,article);
     const folder=dirname(saved.path);
     if(roots.some(root=>inside(folder,root.path))){
      await api('import_files',{root:folder,paths:[saved.path]});
     }else{
      await api('add_root',{path:folder});
     }
     downloaded.set(token,saved.path);
     await refresh();
     if(saved.missingImages)notify($t('文章已保存，部分图片未能下载。'));
    }catch(e){notify($t(String(e)))}
    finally{
     downloading.delete(token);
     for(const requestKey of keys)frame.contentWindow?.postMessage({type:'sag-wiki:article-downloaded',key:requestKey,saved:downloaded.has(token)},origin);
    }
   }else if(data?.type==='sag-wiki:preview-subscribe'&&typeof data.subscribed==='boolean'){
    if(channels.connected){
     try{
      if(!active)return;
      if(data.subscribed&&localSharing.published.some(p=>p.id===data.id||p.code===data.code))return;
      const existing=localSharing.subscribed.find(item=>item.id===data.id||item.code===data.code);
      if(!data.subscribed){
       if(existing&&!existing.remoteRemoved)await changeSubscription(existing,false);
      }else if(!existing){
       const site=typeof data.id==='string'&&lookupResult?.id===data.id?lookupResult
        :typeof data.code==='string'&&visibleCodes.has(data.code)?await channels.lookup(data.code):null;
       if(site&&active)await changeSubscription(site,true);
      }
     }finally{
      frame.contentWindow?.postMessage({type:'sag-wiki:subscription-finished',code:data.code},origin);
     }
     return;
    }
    if(typeof data.id!=='string')return;
    const subscribed=localSharing.subscribed.filter(entry=>entry.id!==data.id);
    if(data.subscribed){
     const published=localSharing.published.find(entry=>entry.id===data.id);
     const record=data.id===demoSharing.id?demoSharing:published;
     if(!record)return;
     const {id,code,title,subtitle,avatar}=record;
     const token=published?.protectedSite&&published.access?.find(entry=>entry.token===data.token)?.token;
     if(published?.protectedSite&&!token)return;
     const rssUrl=publicationRssUrl(code)+(token?'?token='+encodeURIComponent(token):'');
     subscribed.push({id,code,title,subtitle,avatar,rssUrl,hasSite:published?.theme!==null});
    }
    saveLocalSharing({...localSharing,subscribed});
   }else if(subscriptionsEnabled&&active&&data?.type==='sag-wiki:delete-expired'&&typeof data.id==='string'){
    const list=showingRecords;
    if(!list)return;
    await deleteExpired(list,data.id);
   }else if(channels.connected&&data?.type==='sag-wiki:open-publication'&&typeof data.id==='string'){
    const site=localSharing.published.find(item=>item.id===data.id);
    if(active&&showingRecords==='published'&&site&&!site.remoteRemoved&&site.theme!==null)
     await api('open_external_link',{url:publicationSiteUrl(site.code)});
   }else if(typeof data?.id==='string'&&((subscriptionsEnabled&&data.type==='sag-wiki:sync-subscription')||(channels.connected&&data.type==='sag-wiki:sync-publication'))){
    try{
     if(data.type==='sag-wiki:sync-publication'){
      if(active&&showingRecords==='published'&&!publishPath)await syncPublicationNow(data.id);
      return;
     }
     const site=localSharing.subscribed.find(item=>item.id===data.id);
     if(!active||!site||site.remoteRemoved)return;
     await syncSubscriptionNow(site);
    }finally{
     frame.contentWindow?.postMessage({type:'sag-wiki:sync-finished',id:data.id},origin);
    }
   }else if(data?.type==='sag-wiki:manage-publication'&&typeof data.id==='string'){
    const publication=localSharing.published.find(entry=>entry.id===data.id);
    if(publication&&!publication.remoteRemoved)managePublication(publication.path);
   }else if((data?.type==='sag-wiki:copy-rss-link'||data?.type==='sag-wiki:copy-site-link')&&typeof data.id==='string'){
    await copySubscriptionLink(data.id,data.type==='sag-wiki:copy-rss-link'?'rss':'site');
   }else if(active&&data?.type==='sag-wiki:open-external-link'&&typeof data.url==='string'){
    const link=new URL(data.url);
    if(['https:','http:'].includes(link.protocol)&&!link.username&&!link.password)await api('open_external_link',{url:link.href});
   }else if(data?.type==='sag-wiki:header-overlay'){
    frame.setAttribute('data-header-overlay','');
   }else if(data?.type==='sag-wiki:sharing-view'&&typeof data.active==='boolean'){
    // Sharing and the browser preview don't need the directory to be ready.
    if(data.active||!subscriptionsEnabled)ready();
    const list=data.active?(data.published?'published':'subscribed'):undefined;
    if(subscriptionsEnabled&&active&&list&&list!==showingRecords)void checkSites(list);
    showingRecords=list;
    sessionStorage.setItem(sharedPageKey,data.active?(data.published?'published':'channels'):'home');
   }
  };
  const onMessage=(event:MessageEvent)=>{void receive(event).catch(e=>notify(String(e)))};
  const observer=new MutationObserver(sendTheme);
  observer.observe(root,{attributes:true,attributeFilter:['data-theme']});
  frame.addEventListener('load',onLoad);
  window.addEventListener('message',onMessage);
  return {
   update(value:typeof initial){
    if(value.records!==records){records=value.records;sendRecords()}
    if(subscriptionsEnabled&&showingRecords&&!active&&value.active)void checkSites(showingRecords);
    active=value.active;
   },
   destroy(){window.clearTimeout(slowTimer);observer.disconnect();frame.removeEventListener('load',onLoad);window.removeEventListener('message',onMessage)}
  };
 }
 function saveLocalSharing(next:LocalSharing){
  if(!channels.connected)localStorage.setItem(sharedPreviewStorageKey,JSON.stringify(next));
  localSharing=next;
 }
 function newPublicationCode(){
  const alphabet='ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
  let code:string;
  do{
   code=Array.from(crypto.getRandomValues(new Uint8Array(publicationCodeLength)),byte=>alphabet[byte%alphabet.length]).join('');
  }while(!/[A-Z]/.test(code)||!/\d/.test(code)||code===demoSharing.code||localSharing.published.some(entry=>entry.code===code));
  return code;
 }
 type ChannelAction='subscribe'|'unsubscribe'|'delete';
 let channelApproval:{title:string;action:ChannelAction;answer:(ok:boolean)=>void}|null=null;
 async function changeSubscription(site:channels.Lookup,subscribe:boolean){
  if(subscribe&&localSharing.subscribed.some(item=>item.code===site.code))return;
  if(!await approveChannel(site.title,subscribe?'subscribe':'unsubscribe'))return;
  await exclusive(site.id,async()=>{
   if(!subscribe){
    await channels.deleteRecord(site.id,false);
    saveLocalSharing({...localSharing,subscribed:localSharing.subscribed.filter(entry=>entry.id!==site.id)});
    return;
   }
   const subscription=await channels.subscribe(site,saveSubscription,async localPath=>{
    const path=dirname(dirname(localPath));
    if(location.pathname!=='/bench/docs.html'&&!roots.some(root=>inside(path,root.path))){
     await api('add_root_with_options',{path,options:{extensions:['md'],file_types:{markdown:true,text:false,code:false,config:false},convert_other_formats:false}});
     await refresh();
    }
   });
   saveSubscription(subscription);
   hasMissingImages(subscription);
  });
 }
 function approveChannel(title:string,action:ChannelAction){
  if(channelApproval)return false;
  return new Promise<boolean>(resolve=>{channelApproval={title,action,answer:ok=>{channelApproval=null;resolve(ok)}}});
 }
 const inProgress=new Set<string>();
 async function exclusive(id:string,task:()=>Promise<void>){
  if(inProgress.has(id))throw new Error('网站正在同步，请稍后再试。');
  inProgress.add(id);
  try{await task()}finally{inProgress.delete(id)}
 }
 function savePublished(item:Publication){
  const published=[...localSharing.published];
  const index=published.findIndex(p=>p.id===item.id);
  published[index<0?published.length:index]=item;
  saveLocalSharing({...localSharing,published});
 }
 function managePublication(path:string){
  if(inProgress.has(path)){notify($t('正在后台发布…'));return}
  if(localSharing.published.some(item=>item.path===path&&inProgress.has(item.id))){notify($t('正在同步'));return}
  publishPath=path;
 }
 function hasMissingImages(item:SharedKnowledge){
  const missing=Object.values(item.manifest!).some(file=>file.missingImages);
  if(missing)notify($t('部分图片暂未保存，下次同步时重试。'));
  return missing;
 }
 async function markRemoved(item:Publication|SharedKnowledge){
  if(!await channels.checkRemoved(item))return false;
  const list='path' in item?'published':'subscribed';
  saveLocalSharing({...localSharing,[list]:localSharing[list].map(site=>site===item?{...site,remoteRemoved:true}:site)});
  return true;
 }
 function saveSubscription(site:SharedKnowledge){
  const subscribed=[...localSharing.subscribed];
  const index=subscribed.findIndex(s=>s.id===site.id);
  subscribed[index<0?subscribed.length:index]=site;
  saveLocalSharing({...localSharing,subscribed});
 }
 async function syncSubscription(item:SharedKnowledge){
  let synced;
  try{synced=await channels.sync(item,saveSubscription)}
  catch(error){
   if(error instanceof channels.SiteNotFound&&await markRemoved(item))return;
   throw error;
  }
  saveSubscription(synced);
  return synced;
 }
 function settingsSite(site:Publication|SharedKnowledge){
  const summary=siteSummary(site);
  return {...summary,visit:()=>summary.hasSite===false
   ?openLibraryFolder('path' in site?site.path:site.localPath!)
   :api<void>('open_external_link',{url:publicationSiteUrl(site.code)})};
 }
 async function copySubscriptionLink(id:string,kind:'site'|'rss'){
  const record=localSharing.subscribed.find(item=>item.id===id&&!item.remoteRemoved);
  if(!record)return;
  if(kind==='site'){
   if(record.hasSite)await copyMessage(publicationSiteUrl(record.code));
   return;
  }
  const url=record.rssUrl??publicationRssUrl(record.code);
  if(record.credential&&!new URL(url).searchParams.get('token')){
   notify($t('请在订阅信息中重新输入网站链接和密码，再复制专属 RSS 链接。'));
   return;
  }
  await copyMessage(url);
 }
 async function deleteExpired(list:keyof LocalSharing,id:string){
  const item=localSharing[list].find(site=>site.id===id&&site.remoteRemoved);
  if(!item||!await approveChannel(item.title,'delete'))return;
  await channels.deleteRecord(item.id,list==='published');
  saveLocalSharing({...localSharing,[list]:localSharing[list].filter(site=>site!==item)});
 }
 async function syncSubscriptionNow(site:SharedKnowledge){
  await exclusive(site.id,async()=>{
   const synced=await syncSubscription(site);
   if(!synced)return;
   const changed=Object.entries(synced.manifest).filter(([id,file])=>file.sha256!==site.manifest?.[id]?.sha256).length;
   if(!hasMissingImages(synced))notify(changed?$t('已同步 {value0} 篇文章',{value0:changed}):$t('已是最新内容'));
  });
 }
 async function syncPublicationNow(id:string){
  const site=localSharing.published.find(item=>item.id===id&&!item.remoteRemoved);
  if(!site)return;
  await exclusive(id,()=>syncPublication(site,'manual'));
 }
 async function syncPublication(item:Publication,mode:'manual'|'scheduled'|'verify'){
  if(mode==='scheduled'&&item.awaitingSync)return;
  if(!localSharing.published.includes(item)||mode!=='manual'&&publishPath===item.path)return;
  if(await markRemoved(item)){
   if(mode==='manual'){
    if(publishPath===item.path)publishPath='';
    notify(item.title+' · '+$t('已失效'));
   }
   return;
  }
  if(mode==='verify'||mode==='scheduled'&&publishPath===item.path)return;
  await channels.publish(item,item,[],savePublished,true);
  if(mode==='manual'){
   const current=localSharing.published.find(site=>site.id===item.id)!;
   notify(item.title+' · '+$t(current.revision===item.revision?'已是最新内容':'同步完成'));
  }
 }
 const lastFailure=new Map<string,number>();
 let siteTimer:number;
 async function checkSites(verifyOnly?:keyof LocalSharing){
   if(!verifyOnly){
    window.clearTimeout(siteTimer);
    const now=Date.now();
    // Check the local clock at least once per minute and wake at the next subscription's second.
    let delay=60000;
    for(const site of localSharing.subscribed){
     if(site.remoteRemoved)continue;
     delay=Math.min(delay,channels.hourlySlot(site,now)+3600000-now);
    }
    siteTimer=window.setTimeout(()=>void checkSites(),delay);
   }
   for(const item of verifyOnly?localSharing[verifyOnly]:[...localSharing.published,...localSharing.subscribed]){
    if(item.remoteRemoved||inProgress.has(item.id))continue;
    if(!verifyOnly&&Math.max(item.checked??0,lastFailure.get(item.id)??0)>=channels.hourlySlot(item,Date.now()))continue;
    try{
     await exclusive(item.id,async()=>{
      if('path' in item){
       await syncPublication(item,verifyOnly?'verify':'scheduled');
      }else if(localSharing.subscribed.includes(item)){
       if(verifyOnly){await markRemoved(item);return}
       const synced=await syncSubscription(item);
       if(synced)hasMissingImages(synced);
      }
     });
    }catch(e){
     if(!verifyOnly)lastFailure.set(item.id,Date.now());
     notify(item.title+' · '+String(e));
     if(verifyOnly&&e instanceof TypeError)break;
    }
   }
 }
 onMount(()=>()=>window.clearTimeout(siteTimer));
 async function publishFolder(path:string,settings:PublicationSettings,passwords:string[]=[],feedback?:channels.PublishFeedback){
  const current=localSharing.published.find(entry=>!entry.remoteRemoved&&entry.path===path);
  if(channels.connected){
   const created=roots.find(r=>r.path===path)?.created_at;
   const item:Publication={id:requestId(),code:newPublicationCode(),path,checkMinute:created?new Date(created).getMinutes():crypto.getRandomValues(new Uint8Array(1))[0]%60,...current,...settings};
   await exclusive(path,()=>exclusive(item.id,()=>channels.publish(item,current,passwords,savePublished,false,feedback)));
   return item.code;
  }
  if(current){
   const {title,subtitle,avatar}=settings;
   saveLocalSharing({
    published:localSharing.published.map(entry=>entry.id===current.id?{...entry,...settings}:entry),
    subscribed:localSharing.subscribed.map(entry=>entry.id===current.id?{...entry,title,subtitle,avatar,hasSite:settings.theme!==null,...(!settings.protectedSite?{rssUrl:publicationRssUrl(current.code)}:{})}:entry)
   });
   return current.code;
  }
  const code=newPublicationCode();
  const createdAt=roots.find(root=>root.path===path)?.created_at;
  const checkMinute=createdAt===undefined?undefined:new Date(createdAt).getMinutes();
  saveLocalSharing({...localSharing,published:[...localSharing.published,{id:requestId(),path,code,...settings,checkMinute}]});
  return code;
 }
 async function cancelPublication(id:string){
  if(channels.connected){
   const publication=localSharing.published.find(p=>p.id===id)!;
   await exclusive(id,()=>channels.remove(publication));
  }
  saveLocalSharing({...localSharing,published:localSharing.published.filter(entry=>entry.id!==id)});
  publishPath='';
 }
 async function finishPublishing(){
  publishPath='';
  if(!discoverEnabled)return;
  sessionStorage.setItem(sharedPageKey,'published');
  await navigate('discover');
  workspaceContent?.querySelector<HTMLIFrameElement>('iframe.discover-frame')?.contentWindow?.postMessage({type:'sag-wiki:open-sharing'},new URL(discoverUrl).origin);
 }
 let taskDraft:import('./lib/scheduled-tasks').WritingTask|null=null;
 let responding=false;
 function completedTasks(calls:ToolCallRecord[]){
  return calls.flatMap(call=>{
   const result=call.result as {action?:string;id?:string;name?:string;status?:string}|undefined;
   return call.server_name==='SAG Wiki'&&call.tool_name==='tasks'&&result?.status==='success'&&
    (result.action==='create'||result.action==='update')&&result.id&&result.name?
    [{id:result.id,name:result.name,created:result.action==='create'}]:[];
  });
 }
 async function showTask(id:string){
  await navigate('tasks');
  await scheduledTasks?.openTask(id);
 }
 async function reviseTask(instruction:string){
  if(!toolApproval?.scheduled_task||responding)return;
  const request=toolApproval;
  responding=true;
  try{
   await api('scheduled_tasks',{action:{kind:'revise_draft',id:request.id,draft:taskDraft??request.arguments.task,instruction}});
   if(request.query_id===askJob&&pending){
    pending={...pending,question:pending.question+'\n\n'+instruction};
    if(ask.trim()===instruction)ask='';
   }
   if(toolApproval?.id===request.id){toolApproval=null;taskDraft=null}
  }catch(e){notify($t(String(e)))}
  finally{responding=false}
 }
 async function answerTask(allow:boolean){
  if(!toolApproval?.scheduled_task||responding)return;
  const request=toolApproval;
  responding=true;
  try{
   if(allow&&taskDraft){
    await api('scheduled_tasks',{action:{kind:'confirm_draft',id:request.id,task:taskDraft}});
   }else await api('resolve_tool_approval',{id:request.id,allow});
   if(toolApproval?.id===request.id){toolApproval=null;taskDraft=null}
  }catch(e){notify($t(String(e)))}
  finally{responding=false}
 }
 async function answerApproval(decision:boolean|'always'){
  if(!toolApproval)return;
  const request=toolApproval;
  toolApproval=null;
  try{
   if(decision==='always')await api('always_allow_tool',{id:request.id});
   else await api('resolve_tool_approval',{id:request.id,allow:decision});
  }catch(e){
   if(decision==='always'&&request.query_id===askJob&&!cancellingAsk&&!toolApproval)toolApproval=request;
   notify($t(String(e)));
  }
 }
 function clearConversationState(){followUps=[];historyRequest++;historyLoading=false;historyMore=false;historyDepth.fill(historyPageSize);closeNotice();conversations=[];historySearchOpen=false;conversation=null;pending=null;renderedAnswers={};renderedBySlot=[];inlineFigureViewer=null;ask='';resetDraftPhotos();references=[];source=null;helpMode=false;editingMessage=null;retryIndex=null;askJob='';cancellingAsk='';askBusy=false;askStage='';askSearchProgress=null;askSearchCount=0;askHeartbeatCount=0;activeTools=new Map();error='';toolApproval=null;localStorage.removeItem('sag.history.scroll');localStorage.removeItem('sag.assistant.history.scroll');}
 function closeNotice(){clearTimeout(noticeTimer);toast='';undo=null;}
 function clearFoldersState(){nextDocumentReadRequest();refreshGeneration++;refreshPending=false;roots=[];files=[];savedRemovals=new Set();scope=[];references=[];expanded=new Set();scopeExpanded=new Set();cache={};selected='';indexProgress=null;indexTasks=[];conversionStates=[];failedIndexFiles=0;failedIndexRetryError='';failedIndexDocuments=[];retryDocuments=[];retryCycleActive=false;recentIndexedFiles=[];workspaceSnapshotLoaded=false;if(view==='files')view='ask';}
 function scheduleNotice(){clearTimeout(noticeTimer);if(!toast||document.hidden||document.querySelector('#notice:hover, #notice:focus-within'))return;noticeTimer=setTimeout(closeNotice,undo?8000:3000);}
 function notify(message:string,action:(()=>Promise<void>)|null=null){toast=message;undo=action;scheduleNotice();}
 let refreshGeneration=0,refreshPending=false,refreshRunning:Promise<void>|null=null,appDisposed=false;
 function refresh():Promise<void>{
  if(appDisposed)return Promise.resolve();
  refreshGeneration++;refreshPending=true;
  if(!refreshRunning)refreshRunning=refreshSnapshots().finally(()=>{refreshRunning=null;if(refreshPending&&!appDisposed)return refresh();});
  return refreshRunning;
 }
 function applyIndexStatus(status:IndexStatus){
  failedIndexFiles=status.failed_files??0;failedIndexDocuments=stableRows(failedIndexDocuments,status.failed_documents??[],file=>`${file.root}:${file.path}`);
  const wasActive=indexTasks.length>0;indexTasks=stableRows(indexTasks,status.tasks??[],indexTaskKey);indexPaused=status.paused;conversionStates=stableRows(conversionStates,status.conversion_states??[],state=>state.source);
  if(!wasActive&&indexTasks.length)recentIndexedFiles=[];
  if(indexTasks.length){const task=indexTasks.find(task=>task.kind!=='enhancement')??indexTasks[0];indexProgress={id:indexTaskKey(task),kind:task.kind,path:task.path,count:task.completed,total:task.total,stage:task.stage,summary:task.summary};}
  else if(wasActive)indexProgress=null;
 }
 function reconcileRetryCycle(status:IndexStatus,nextRoots:Root[]){
  if(retryCycleActive&&!rebuildingFailedIndexes&&!status.tasks?.length&&!nextRoots.some(root=>root.status==='pending'||root.status==='indexing')){retryCycleActive=false;retryDocuments=[];}
 }
 function pollIndexStatus(){let disposed=false,timer:ReturnType<typeof setTimeout>;
  const poll=async()=>{try{if(!loading&&!refreshRunning&&(indexing||indexPaused||retryCycleActive)){
   const generation=refreshGeneration;
   const [status,nextRoots]=await Promise.all([api<IndexStatus>('get_index_status'),api<Root[]>('list_roots')]);
   if(disposed||generation!==refreshGeneration)return;const wasRetrying=retryCycleActive;reconcileRetryCycle(status,nextRoots);const finished=(indexTasks.length>0&&!status.tasks?.length)||(wasRetrying&&!retryCycleActive);applyIndexStatus(status);roots=stableRows(roots,nextRoots,root=>root.path);
   if(finished)void refresh().catch(error=>notify($t(String(error))));
  }}catch{/* Events and the next snapshot recover a transient polling failure. */}finally{if(!disposed)timer=setTimeout(poll,1000)}};
  timer=setTimeout(poll,1000);return()=>{disposed=true;clearTimeout(timer)};
 }
 function indexPauseChanged(paused:boolean){if(indexPaused===paused)return;indexPaused=paused;void refresh().catch(e=>notify($t(String(e))));}
 async function toggleIndexPause(){
  try{applyIndexStatus(await api<IndexStatus>('set_index_paused',{paused:!indexPaused}));await refresh()}
  catch(error){notify($t(String(error)))}
 }
 async function rebuildFailedIndexes(){
  if(rebuildingFailedIndexes||indexing||indexPaused||!failedIndexFiles)return;
  rebuildingFailedIndexes=true;retryCycleActive=true;retryDocuments=[...failedIndexDocuments];failedIndexRetryError='';indexProgress=null;
  try{
   roots=await api<Root[]>('retry_failed_indexes');
   void refresh().catch(e=>notify($t(String(e))));
  }catch(e){retryCycleActive=false;failedIndexRetryError=$t(String(e));}
  finally{rebuildingFailedIndexes=false;}
 }
 let libraryPath='';
 let savedRemovals=new Set<string>(),pendingRemovals=new Map<string,'keep'|'trash'>(),restoringPaths=new Set<string>();
 $:if(indexingPastes.size){
  const waiting=[...indexingPastes].filter(path=>!indexPaused&&!indexedPaths.has(path)
   &&indexTasks.some(task=>task.kind!=='enhancement'&&inside(path,task.path)));
  if(waiting.length!==indexingPastes.size)indexingPastes=new Set(waiting);
 }
 $:addingPaths=pasting||indexingPastes.size
  ?new Set([...restoringPaths,...(pasting?.entries??[]).map(entry=>entry.path),...indexingPastes]):restoringPaths;
 $:removedPaths=pendingRemovals.size?new Set([...savedRemovals,...pendingRemovals.keys()]):savedRemovals;
 function browserEntries(path:string,removedCount=removedPaths.size){
  return api<Entry[]>('list_entries',!web&&removedCount?{path,includeRemoved:true}:{path});
 }
 async function refreshSnapshots(){
  while(refreshPending&&!appDisposed){
   refreshPending=false;const generation=refreshGeneration;
   try{
    const paths=[...new Set([...expanded,...scopeExpanded,selected].filter(Boolean))];
    const [nextRoots,nextStatus,nextFiles,removed,nextNotes]=await Promise.all([
     api<Root[]>('list_roots'),api<IndexStatus>('get_index_status'),api<FileInfo[]>('list_files'),api<string[]>('list_removed_directories'),api<NoteSummary[]>('list_notes',{scope:null}).catch(()=>[] as NoteSummary[])
    ]);
    noteSummaries=nextNotes;if(draft&&!draft.is_new&&isNote(draft.body)&&nextNotes.some(n=>n.path===draft!.path))void loadNote(draft.path);
    if(appDisposed||generation!==refreshGeneration)continue;
    const removedRoots=roots.filter(root=>!nextRoots.some(current=>current.path===root.path));
    const included=(path:string)=>!removed.some(directory=>inside(path,directory))&&!removedRoots.some(root=>inside(path,root.path));
    const library=nextRoots.find(root=>/[\\/]Documents[\\/]sag-wiki$/.test(root.path)&&root.status!=='error')?.path??'';
    if(library&&!paths.includes(library))paths.push(library);
    const entries=await Promise.all(paths.filter(path=>included(path)&&nextRoots.some(root=>inside(path,root.path))).map(async path=>[path,await browserEntries(path,removed.length)] as const));
    const subscriptions=entries.find(([path])=>path===library)?.[1].find(entry=>entry.name==='subscriptions'&&entry.directory&&!entry.symlink);
    if(subscriptions&&!paths.includes(subscriptions.path)&&included(subscriptions.path)&&localSharing.published.some(site=>!site.remoteRemoved&&dirname(site.path)===subscriptions.path)){
     entries.push([subscriptions.path,await browserEntries(subscriptions.path,removed.length)]);
    }
    if(appDisposed||generation!==refreshGeneration)continue;
    if(workspaceSnapshotLoaded&&(indexing||nextStatus.tasks?.length)){
     const previous=new Set(files.map(file=>file.source_path??file.path));
     const added=nextFiles.filter(file=>!previous.has(file.source_path??file.path)).map(file=>file.source_path??file.path);
     if(added.length)recentIndexedFiles=[...new Set([...added,...recentIndexedFiles])].slice(0,5);
    }
    workspaceSnapshotLoaded=true;
    reconcileRetryCycle(nextStatus,nextRoots);
    const stableRoots=stableRows(roots,nextRoots,root=>root.path),stableFiles=stableRows(files,nextFiles,file=>file.id);
    libraryPath=library;
    if(!web)savedRemovals=new Set(removed);
    if(stableRoots!==roots)roots=stableRoots;
    if(stableFiles!==files){
     const hits=[...results,...summaryEvidence,...rememberedCandidates.values()];
     if(hits.length&&stableFiles.length<files.length){
      const retained=new Set(stableFiles.map(file=>file.path));
      if(hits.some(hit=>indexedPaths.has(hit.path)&&!retained.has(hit.path)))await resetSearch(false,search);
     }
     files=stableFiles;
    }
    applyIndexStatus(nextStatus);
    if(indexProgress&&!nextStatus.tasks.some(task=>task.path===indexProgress?.path)&&!nextRoots.some(root=>root.path===indexProgress?.path&&root.status==='indexing'))indexProgress=null;
    expanded=new Set([...expanded].filter(path=>included(path)&&nextRoots.some(root=>inside(path,root.path))));scopeExpanded=new Set([...scopeExpanded].filter(included));
    scope=scope.filter(included);references=references.filter(included);
    const nextCache=Object.fromEntries(Object.entries(cache).filter(([path])=>included(path)));
    let cacheChanged=Object.keys(nextCache).length!==Object.keys(cache).length;
    for(const [path,rows] of entries){const stable=stableRows(cache[path]??[],rows,entry=>entry.path);if(stable!==cache[path]){nextCache[path]=stable;cacheChanged=true;}}
    if(cacheChanged)cache=nextCache;
    if(selected&&!included(selected)&&!draft)selected=nextRoots.find(root=>inside(selected,root.path))?.path||'';
    libraryRevision++;
   }catch(error){if(appDisposed)return;if(!refreshPending)throw error;}
  }
 }

 async function history(append=false){
  const request=++historyRequest,help=helpMode,scope=Number(help);
  if(historyHelp!==help){historyHelp=help;conversations=[];historyMore=false;}
  const offset=append?conversations.length:0,limit=append?historyPageSize:historyDepth[scope];
  historyLoading=true;
  try{
   const page=await conversationPage(help,offset,limit);
   if(appDisposed||request!==historyRequest)return;
   conversations=append?[...conversations,...page]:page;
   historyMore=page.length===limit;
   historyDepth[scope]=Math.max(historyPageSize,conversations.length);
   if(!append&&conversation){
    const id=conversation.id;
    const item=page.find(c=>c.id===id);
    if(!item&&!historyMore&&!askBusy){conversation=null;resetDraftPhotos();}
    else if(item){
     const current=await readConversation(item);
     if(!appDisposed&&request===historyRequest&&conversation?.id===id)conversation=current;
    }
   }
  }finally{if(request===historyRequest)historyLoading=false}
 }
 function readConversation(item:HistoryItem){
  return 'messages' in item?item as Conversation:api<Conversation>('get_conversation',{id:item.id});
 }
 async function protect():Promise<boolean>{if(!draft||!dirty)return true;return new Promise(resolve=>leave=resolve)}
 async function acceptQuickSearch(){
  if(!settings)return;
  const request=await api<{query:string;candidate:Candidate|null;entry?:Entry;deep:boolean}|null>('take_quick_search_request');
  if(!request)return;
  settingsOpen=false;scopeOpen=false;historySearchOpen=false;indexDetailsOpen=false;
  if(localStorage.getItem('sag.onboarding.seen')==='1')onboardingOpen=false;
  if(request.entry){await openNameMatch(request.entry);return;}
  await resetSearch(false);readOnlyDoc=null;view='search';search=request.query;searchMode=request.deep?'deep_search':'search';
  if(request.candidate){
   searched=true;searchQuestion=request.query;results=[request.candidate];activeResult=0;searchRanked=request.deep;
   await tick();await focusResult(request.candidate);
  }else if(request.query){await tick();await run(request.deep?'deep_search':'search');}
  else{await tick();searchInput?.focus();}
 }
 onMount(()=>{
  let disposed=false,stop=()=>{};
  void listen('quick-search-open',()=>{void acceptQuickSearch().catch(e=>notify($t(String(e))))}).then(unlisten=>{if(disposed)unlisten();else stop=unlisten;}).catch(e=>notify($t(String(e))));
  return()=>{disposed=true;stop();};
 });
 async function requestQuit(){if(quitPending||leave)return;quitPending=true;try{if(draft&&dirty)await api('reveal_main_window');if(await protect())await api('quit_application')}catch(e){notify($t(String(e)))}finally{quitPending=false}}
 async function leaveChoice(choice:'save'|'discard'|'cancel'){if(choice==='save'&&!await save())return;if(choice==='discard'&&draft){clearTimeout(draftTimer);await api('delete_draft',{path:draft.path});dirty=false;draft=null}const done=leave;leave=null;done?.(choice!=='cancel')}
 // Keep the reader and its scroll positions mounted after the first visit.
 $: discoverLanguage=$language.startsWith('zh')?'zh':'en';
 let mountedLanguage='';
 $: if(discoverEnabled&&view==='discover'&&(!discoverSrc||mountedLanguage!==discoverLanguage)){
  mountedLanguage=discoverLanguage;
  discoverReady=discoverSlow=false;
  const page=previewFeed?null:sessionStorage.getItem(sharedPageKey);
  discoverSrc=discoverUrl+'?v=bilingual-1&lang='+discoverLanguage+(page==='published'?'#created':page==='channels'?'&view=channels':previewFeed);
 }
 async function navigate(next:string,pointer=false){
  if(next==='tasks'&&view!=='tasks')taskResume=null;
  const destination=next==='files'&&draft?'editor':next;
  slideWorkspaceTab=pointer&&!web&&destination!==view;
  nextDocumentReadRequest();inlineFigureViewer=null;view=destination;menu=null;
  await tick();
  if(destination==='editor'&&!editorViewing)workspaceContent.querySelector<HTMLElement>('#rich-editor [contenteditable=true]')?.focus({preventScroll:true});
  if(next==='ask')askInput?.focus({preventScroll:true});
  if(next==='search')searchInput?.focus({preventScroll:true});
 }
 type AnswerEvent=ReturnType<typeof answerEvents>[number];
 // Consecutive tool calls with no answer text between them read as one research step.
 const joinsToolRun=(m:Message,events:AnswerEvent[],i:number)=>i>0&&events[i].kind==='tool'&&events[i-1].kind==='tool'&&!m.answer.slice(events[i].from,events[i].offset).trim();
 function toolRun(m:Message,events:AnswerEvent[],i:number){const run=[i];while(run.at(-1)!+1<events.length&&joinsToolRun(m,events,run.at(-1)!+1))run.push(run.at(-1)!+1);return run}
 const toolState=(m:Message,call:ToolCallRecord,current:Message|null,active:Map<string,string>,working:boolean)=>call.error&&!call.is_error&&m.status==='stopped'?'stopped':m===current&&active.has(call.id)?(m.error?'failed':working?'running':'stopped'):'complete';
 // Converted sources are stored as <name>.md next to the original; show the original name.
 const citationName=sourceName;
 async function toggleSidebar(event:MouseEvent){
  if(narrowLayout){await toggleMobileSidebar(false);return;}
  const animate=event.detail>0&&!matchMedia('(prefers-reduced-motion: reduce)').matches;
  const controls=[...(event.currentTarget as HTMLElement).closest('aside')!.querySelectorAll<HTMLElement>('.brand-mark,.sidebar-titlebar>.icon-button,.nav-item,.sidebar-tools>button')];
  const before=animate?controls.map(node=>node.getBoundingClientRect()):[];
  sidebarAnimations.forEach(animation=>animation.cancel());sidebarAnimations=[];
  sidebarMotion=animate;collapsed=!collapsed;
  await tick();
  if(!animate)return;
  controls.forEach((node,index)=>{
   const after=node.getBoundingClientRect();
   sidebarAnimations.push(node.animate([
    {transform:`translate(${before[index].left-after.left}px,${before[index].top-after.top}px)`},
    {transform:'translate(0,0)'}
   ],{duration:220,easing:'cubic-bezier(.32,.72,0,1)'}));
  });
 }
 async function loadFolderTimes(){
  try{return await api<Entry[]>('list_entries',{path:selected,folderTimes:true})}
  catch(error){notify($t(String(error)));return []}
 }
 function setTreeExpansion(next:Set<string>){
  expanded=next;
  localStorage.setItem('sag.sidebar.expanded',JSON.stringify([...next]));
 }
 async function revealTreeSelection(){
  await tick();
  document.querySelector('.tree .tree-name[aria-current="page"]')?.scrollIntoView({block:'nearest'});
 }
 function selectLibraryFolder(path:string){
  selected=path;
  const parents=folderParents(path,navigationRoots).map(parent=>parent.path);
  const follow=expanded.has(parents[0]??path);
  const next=new Set(follow?[...parents,path]:[]);
  if(next.size!==expanded.size||[...next].some(item=>!expanded.has(item)))setTreeExpansion(next);
  return follow?parents.filter(parent=>!cache[parent]):[];
 }
 async function browse(path:string,directory=false,revealFile=''){
  if(addingPaths.has(path))return;
  if(pendingRemovals.has(path))return notify($t('正在移除…'));
  if(removedPaths.has(path))return notify($t(directory?'已移除文件夹，原文件保留':'已从知识库移除文件，原文件保留'),()=>restoreRemoved(path,!directory));
  if(!directory&&(isMarkdown(path)||files.some(f=>f.path===path)||Object.values(cache).some(rows=>rows.some(e=>e.path===path&&!e.directory)))){
   await edit(path,[],'',undefined,'library');return;
  }
  if(!await protect())return;
  const request=nextDocumentReadRequest();
  if(revealFile&&librarySessions[path])librarySessions[path].mode='files';
  exploreReturn='';view='files';draft=null;menu=null;readingFolder=path;
  const missing=selectLibraryFolder(path);
  try{
   const rows=await Promise.all([path,...missing].map(async folder=>[folder,await browserEntries(folder)] as const));
   cache={...cache,...Object.fromEntries(rows)};
   if(revealFile){
    await tick();
    if(request===documentReadRequest&&view==='files'&&selected===path)await libraryWorkspace?.revealFile(revealFile);
   }
   if(selected===path&&expanded.has(path))await revealTreeSelection();
  }finally{if(readingFolder===path)readingFolder=''}
 }
 async function toggle(path:string,isScope=false){
  const opening=!(isScope?scopeExpanded:expanded).has(path);
  const start=opening&&!isScope&&view==='files'?libraryAncestors.findIndex(parent=>parent.path===path):-1;
  const branch=start<0?[path]:libraryAncestors.slice(start).map(parent=>parent.path);
  if(opening){
   const missing=branch.filter(parent=>parent===path||!cache[parent]);
   const rows=await Promise.all(missing.map(async parent=>[parent,await browserEntries(parent)] as const));
   cache={...cache,...Object.fromEntries(rows)};
  }
  if(isScope){
   const next=new Set(scopeExpanded);
   if(opening)next.add(path);
   else next.delete(path);
   scopeExpanded=next;
   return;
  }
  const parents=folderParents(path,navigationRoots).map(parent=>parent.path);
  setTreeExpansion(new Set(opening?[...parents,...branch]:parents));
  if(start>=0)await revealTreeSelection();
 }
 async function add(){
  if(web){
   if(!await libraryBrowse(''))return;
   if(mobileSidebarOpen)await toggleMobileSidebar(false);
   creatingWebFolder=true;
   return;
  }
  folderPicker={initialTab:'folders',initialDirectory:''};
 }
 async function openCreatedFolder(path:string){
  try{await refresh();await browse(path,true)}catch(error){notify($t(String(error)))}
 }
 async function openLibraryFolder(path:string){
  try{
   if(!await protect())return;
   await refresh();
   const root=publishedRoots.find(entry=>inside(path,entry.path))?.path??(subscriptionPath&&inside(path,subscriptionPath)?subscriptionPath:roots.find(root=>inside(path,root.path))?.path);
   if(root){
    const next=new Set(expanded);
    for(let parent=dirname(path);parent&&inside(parent,root);parent=dirname(parent))next.add(parent);
    setTreeExpansion(next);
    await refresh();
   }
   await browse(path,true);
   settingsOpen=false;
   folderPicker=null;
   await revealTreeSelection();
  }catch(error){notify($t(String(error)))}
 }
 async function addFolders(paths:string[],options?:FolderIndexOptions){
  const failures:{path:string;error:string}[]=[];
  if(!indexTasks.length)indexProgress=null;
  for(const path of paths){try{await api<string>(options?'add_root_with_options':'add_root',options?{path,options}:{path})}catch(e){failures.push({path,error:$t(String(e))})}}
  if(failures.length<paths.length){await refresh();notify($t('已添加 {value0} 个文件夹，正在后台建立索引，大文件夹可能耗时数分钟',{value0:paths.length-failures.length}))}
  return failures;
 }
 async function edit(path:string,terms:string[]=[],origin='',citation?:Candidate,navigation:'context'|'library'|'task'='context'){
  const request=nextDocumentReadRequest();
  const viewFirst=navigation==='task'||!canManage||settings?.editor_open_mode!=='edit';
  const trace=beginDocumentTrace(viewFirst||!isMarkdown(path)?'readonly':'editor');
  if(!await protect()||request!==documentReadRequest){trace.cancel();return;}
  const loadingTimer=setTimeout(()=>{if(request===documentReadRequest&&!appDisposed)loadingDocument=request},150);
  const previousView=view,previousSelected=selected,previousBody=draft?.body,previousName=draft?.name;
  const current=()=>!appDisposed&&request===documentReadRequest&&view===previousView&&selected===previousSelected&&draft?.body===previousBody&&draft?.name===previousName;
  const fromSearch=navigation==='context'&&view==='search',fromConversation=navigation==='context'&&view==='ask',target=citation??(fromSearch&&focus?.path===path?focus:null),scroll=fromSearch?(searchList?.scrollTop??0):0,chatScroll=fromConversation?(chatLog?.scrollTop??0):0;
  try{
   const readDone=trace.stage('read-rpc');
   let doc:Document;try{doc=await api<Document>('read_document',{path});}finally{readDone();}
   if(!current()){trace.cancel();return;}
   const markdown=isMarkdown(doc.path);
   if(markdown&&viewFirst&&isLargeMarkdown(doc)&&!isNote(doc.body)){
    // Reading a large file must not wait for the whole document to be parsed
    // into the editor: the progressive reader shows the first screen at once.
    const readerDone=trace.stage('component');
    let reader:any;try{reader=(await import('./components/LargeDocumentReader.svelte')).default;}finally{readerDone();}
    if(!current()){trace.cancel();return;}
    rememberDocument(doc.path);
    trace.setRenderer('readonly');
    documentTrace=trace;documentInitialMatch=0;documentFromSearch=fromSearch;documentFromConversation=fromConversation;documentSearchScroll=scroll;documentConversationScroll=chatScroll;exploreReturn=origin;documentSearchTerms=terms;menu=null;
    taskDocument=navigation==='task'?doc.path:'';
    largeDoc=doc;largeDocCandidate=target;fileReader=reader;readOnlyDoc=null;draft=null;dirty=false;EditorComponent=null;
    selected=dirname(doc.source_path??path);view='document';source=null;noteDetail=null;noteRequest++;
    return;
   }
   trace.setRenderer(markdown&&!viewFirst?'editor':'readonly');
   const targetDone=trace.stage('target');
   let initialMatch:number;try{initialMatch=target?await documentMatchIndex(doc.body,doc.path,terms,target):0;}finally{targetDone();}
   const componentDone=trace.stage('component');
   let editor:typeof import('./components/RichEditor.svelte').default|null;
   try{editor=markdown?(await import('./components/RichEditor.svelte')).default:null;}finally{componentDone();}
   if(!current()){trace.cancel();return;}
   rememberDocument(doc.path);
   documentTrace=trace;
   documentInitialMatch=initialMatch;documentFromSearch=fromSearch;documentFromConversation=fromConversation;documentSearchScroll=scroll;documentConversationScroll=chatScroll;exploreReturn=origin;documentSearchTerms=terms;menu=null;
   if(!editor){
    readOnlyDoc=doc;largeDoc=null;largeDocCandidate=null;fileReader=null;draft=null;dirty=false;selected=dirname(doc.source_path??path);view='document';source=null;
    noteDetail=null;noteRequest++;
    if(trace.enabled){await tick();void afterDocumentPaint(trace,()=>!appDisposed&&request===documentReadRequest&&readOnlyDoc===doc);}return;}
   taskDocument=navigation==='task'?doc.path:'';editorMode=viewFirst?'view':'edit';draft={...doc,is_new:false};dirty=false;selected=dirname(doc.source_path??path);EditorComponent=editor;view='editor';source=null;
   noteDetail=null;if(isNote(doc.body))void loadNote(doc.path);else noteRequest++;
  }catch(e){trace.cancel();if(current())notify($t(String(e)))}
  finally{clearTimeout(loadingTimer);if(request===documentReadRequest)loadingDocument=0;}
 }
 function showEditor(update:()=>void){
  const apply=async()=>{
   const top=largeDoc?workspaceContent.querySelector<HTMLElement>('.markdown-preview .markdown-reader')?.scrollTop:0;
   update();
   await tick();
   if(top)workspaceContent.querySelector<HTMLElement>('.rich-document-sheet')!.scrollTop=top;
  };
  if(!document.startViewTransition||keyboard.current||matchMedia('(prefers-reduced-motion: reduce)').matches)return apply();
  return document.startViewTransition(apply).updateCallbackDone;
 }
 // The reader keeps a large file responsive; editing loads the editor on request.
 async function editLarge(){
  const doc=largeDoc;if(!doc)return;
  const request=nextDocumentReadRequest();
  if(!await protect()||request!==documentReadRequest)return;
  loadingDocument=request;
  try{
   const editor=(await import('./components/RichEditor.svelte')).default;
   if(request!==documentReadRequest||largeDoc!==doc)return;
   await showEditor(()=>{
    largeDoc=null;largeDocCandidate=null;fileReader=null;
    editorMode='edit-from-view';draft={...doc,is_new:false};dirty=false;selected=dirname(doc.source_path??doc.path);EditorComponent=editor;view='editor';source=null;
    noteDetail=null;if(isNote(doc.body))void loadNote(doc.path);else noteRequest++;
   });
  }catch(e){notify($t(String(e)))}
  finally{if(request===documentReadRequest)loadingDocument=0;}
 }
 async function loadNote(path:string){
  const request=++noteRequest;
  try{const detail=await api<NoteDetail>('get_note',{path});if(request===noteRequest)noteDetail=detail;}
  catch{if(request===noteRequest)noteDetail=null;}
 }
 async function recheckNote(){
  if(!noteDetail||noteChecking)return;noteChecking=true;
  try{await api<NoteSummary[]>('verify_notes',{paths:[noteDetail.summary.path]});await loadNote(noteDetail.summary.path);}
  catch(e){notify($t(String(e)))}finally{noteChecking=false}
 }
 function openReference(status:NoteSourceStatus){
  if(status.state==='missing'||status.state==='unverified')noteStatus.openCitation(status);
  else if(editorViewing&&'file' in status.source&&status.source.file)void edit(status.source.path);
  else void openNoteSource(status);
 }
 async function openNoteSource(status:NoteSourceStatus){
  const span=status.current??{start_byte:status.source.start_byte,end_byte:status.source.end_byte,start_line:status.source.start_line,start_column:1,end_line:status.source.end_line,end_column:1};
  const content=status.current_text??status.source.text;
  const candidate:Candidate={id:0,document_id:0,path:status.source.path,title:basename(status.source.path),heading:'',content,start_line:span.start_line,end_line:span.end_line,source_ranges:[[span.start_byte,span.end_byte]],source_spans:[span],bm25:0,score:0,order:0,hash:status.current_hash??status.source.hash};
  source=candidate;
 }
 async function reaskNote(){
  if(!noteDetail||!await protect())return;
  const detail=noteDetail;
  await stop('ask');editingMessage=null;conversation=null;pending=null;draft=null;readOnlyDoc=null;noteDetail=null;
  resetDraftPhotos();ask=detail.summary.question;scope=normalizeScope(detail.summary.scope??[]);references=[];view='ask';
  await tick();askInput?.focus({preventScroll:true});
 }
 async function openNote(path:string){await edit(path);}
 function noteSaved(conversationId:string,index:number,note:NoteDetail){
  const path=note.summary.path;
  if(conversation?.id===conversationId)conversation={...conversation,messages:conversation.messages.map((m,i)=>i===index?{...m,note_path:path}:m)};
  void history();notify($t('已保存笔记《{value0}》',{value0:note.summary.title}),async()=>{closeNotice();await openNote(path)});
 }
 async function saveNote(index:number,forcePanel=false){
  const folder=settings?.notes?.folder?.trim();
  if(forcePanel||!folder||settings?.notes?.ask_location){saveNoteFor={index};return;}
  if(!conversation)return;
  const conversationId=conversation.id;
  try{noteSaved(conversationId,index,await api<NoteDetail>('save_note',{conversationId,messageIndex:index,target:folder,fileName:null,expectedHash:null,remember:false}));}
  catch(e){notify($t(String(e)))}
 }
 async function returnToFiles(){
  if(taskDocument&&(draft??largeDoc)?.path===taskDocument){
   if(!await protect())return;
   taskDocument='';draft=null;view='tasks';return
  }
  if(documentFromConversation){
   if(!await protect())return;documentFromConversation=false;view='ask';draft=null;readOnlyDoc=null;
   await tick();await new Promise<void>(resolve=>requestAnimationFrame(()=>resolve()));
   if(chatLog?.isConnected){chatLog.scrollTop=documentConversationScroll;chatLog.dispatchEvent(new Event('scroll'));}
  }else if(documentFromSearch){
   if(!await protect())return;documentFromSearch=false;restorePreview=true;view='search';draft=null;readOnlyDoc=null;
   await tick();if(searchList)searchList.scrollTop=documentSearchScroll;
  }else if(exploreReturn){if(!await protect())return;selected=exploreReturn;exploreReturn='';view='files';draft=null;readOnlyDoc=null;}else await libraryBrowse(selected)
 }
 async function libraryBrowse(path:string){if(!path){if(!await protect())return false;nextDocumentReadRequest();selectLibraryFolder('');view='files';draft=null;readOnlyDoc=null;exploreReturn='';documentFromSearch=false;documentFromConversation=false;return true;}const entry=currentEntries.find(e=>e.path===path);if(entry?.symlink){try{await api('reveal_path',{path})}catch(e){notify($t(String(e)))}}else try{await browse(path,entry?.directory??libraryAncestors.some(parent=>parent.path===path))}catch(e){notify($t(String(e)))}}
 async function create(folder=selected){
  if(!await protect())return;
  const request=nextDocumentReadRequest();const editor=(await import('./components/RichEditor.svelte')).default;
  if(request!==documentReadRequest||appDisposed)return;EditorComponent=editor;
  selected=folder;documentFromConversation=false;documentFromSearch=false;documentSearchTerms=[];
  editorMode='edit';draft={path:(folder?folder+'/':'')+'.draft-'+requestId(),name:$t("未命名.md"),body:'',hash:'',is_new:true};dirty=false;view='editor';
 }
 function draftFolder(value:Draft){return value.is_new&&value.path.startsWith('.draft-')?'':dirname(value.path)}
 function finishSaveFolder(folder:string|null){
  if(folder){try{fileName(draft!.name)}catch(e){saveNameNeeded=true;saveFolderError=$t(String(e));return;}}
  const resolve=chooseSaveFolder!;chooseSaveFolder=null;resolve(folder);
 }
 async function toggleSaveFolder(path:string){
  saveFolderError='';
  if(saveFolderExpanded.has(path)){saveFolderExpanded=new Set([...saveFolderExpanded].filter(item=>item!==path));return;}
  try{cache={...cache,[path]:await browserEntries(path)};saveFolderExpanded=new Set([...saveFolderExpanded,path]);}
  catch(e){saveFolderError=$t(String(e));}
 }
 function changed(body:string){if(!draft)return;draft={...draft,body};dirty=true;clearTimeout(draftTimer);draftTimer=setTimeout(()=>{if(draft)api('put_draft',{draft}).catch(e=>notify($t('草稿保存失败：{value0}',{value0:$t(String(e))})))},500)}
 async function save(){
  if(!draft||saving||editorViewing)return false;
  saving=true;
  try{
   let folder=draftFolder(draft);
   const draftName=draft.name.trim();
   const needsName=!draftName||languageOptions.some(({value})=>draftName===translate('未命名.md',value));
   if(draft.is_new&&(!folder||needsName)){
    newDocumentFolder=folder||roots[0]?.path||'';
    saveFolderExpanded=new Set();saveFolderError='';saveNameNeeded=needsName;
    folder=await new Promise<string|null>(resolve=>chooseSaveFolder=resolve)??'';
    if(!folder)return false;
   }
   const written=draft;
   const name=fileName(written.name),path=written.is_new?folder+'/'+name:written.path;
   const doc=await api<Document>('save_document',{path,body:written.is_new?localizeDraft(written.body,path):written.body,expectedHash:written.is_new?null:written.hash});
   if(draft===written||written.is_new){
    clearTimeout(draftTimer);
    await api('delete_draft',{path:written.path});
   }
   if(draft?.path!==written.path)return false;
   if(!written.is_new&&draft!==written){
    draft={...draft,hash:doc.hash};
    return false;
   }
   draft={path:doc.path,source_path:doc.source_path,name:doc.name,body:doc.body,hash:doc.hash,is_new:false};
   selected=dirname(doc.source_path??doc.path);dirty=false;
   if(!isNote(doc.body)){noteRequest++;noteDetail=null;}
   if(editorMode==='edit-from-view')editorMode='view';
   await refresh();notify($t("文件已保存，索引正在更新"));return true;
  }catch(e){notify($t(String(e)));return false}finally{saving=false}
 }
 function scopeShow(){scopeDraft=[...scope];scopeExpanded=new Set(expanded);scopeOpen=true;menu=null}
 function scopeCheck(path:string){
  if(chatFile&&scopeDraft.includes(chatFile))scopeDraft=[path];
  else scopeDraft=scopeDraft.some(p=>inside(path,p))?scopeDraft.filter(p=>!inside(path,p)&&!inside(p,path)):normalizeScope([...scopeDraft,path]);
 }
 async function applyScope(){
  if(view!=='ask'||!chatFile)await stop();
  if(chatFile&&!scopeDraft.includes(chatFile)){
   references=references.filter(path=>path!==chatFile);
   fileScopePath='';
  }
  scope=normalizeScope(scopeDraft);scopeOpen=false;searched=false;results=[];summaryText='';summaryError='';summaryEvidence=[];summaryContext=null;
 }
 async function beginRename(path:string,file:boolean){
  if(movableFolder(path)&&await protect()){renameFile=file;renamePath=path}
 }
 async function fileAction(action:FileAction,entries:Entry[],folder=selected){
  const paths=entries.map(item=>item.path);
  if(action==='cancelCut'){if(fileClipboard?.cut)fileClipboard=null;return}
  if(action==='paste'){
   if(!fileClipboard||!folder||pasting)return;
   const saved=fileClipboard;
   const sources=saved.entries.map(entry=>entry.path);
   if(!saved.cut||dirname(sources[0])!==folder){
    if(!await transferEntries(sources,folder,saved))return;
   }
   if(saved.cut&&fileClipboard===saved)fileClipboard=null;
   return;
  }
  if(action==='copy'||action==='cut'){
   if(action==='cut'&&paths.some(path=>!movableFolder(path)))return notify($t('无法移动到此文件夹'));
   fileClipboard={entries,cut:action==='cut'};
   return;
  }
  const [entry]=entries;
  if(action==='properties'){properties=entry;return}
  if(action==='rename')return beginRename(entry.path,!entry.directory);
  const file=!entry.directory,path=entry.path;
  removeError='';
  removal={path:file?indexedSourcePath(path,files.find(item=>item.path===path)?.source_path):path,file,
   action:file?'delete_file':'delete_folder'};
 }
 function pasteItems(folder:string){
  return fileClipboard&&folder?[{label:$t('粘贴'),glyph:'paste',run:()=>fileAction('paste',[],folder)}]:[];
 }
 function receiveShare(){shareDialog={path:'',code:'',directory:selected}}
 function showBlankFileMenu(event:MouseEvent){
  const items=[
   {label:$t('新建文档'),glyph:'plus',run:()=>{void create()}},
   ...(selected?[{label:$t('新建文件夹'),glyph:'plus',run:()=>folderPicker={initialTab:'folders',initialDirectory:selected}}]:[]),
   ...pasteItems(selected),
   ...(selected?[{label:$t('添加文件'),glyph:'plus',run:()=>{void importFiles(selected).catch(e=>notify($t(String(e))));}}]:[]),
   {label:$t('导入数据'),glyph:'folder-up',run:()=>folderPicker={initialTab:'imports',initialDirectory:selected}},
   {label:$t('接收分享'),glyph:'download',run:receiveShare},
   {label:$t('加入同步'),glyph:'refresh',run:()=>folderPicker={initialTab:'sync',initialDirectory:selected}}
  ];
  menu={x:Math.max(8,Math.min(event.clientX,innerWidth-240)),y:Math.max(8,Math.min(event.clientY,innerHeight-items.length*38-12)),trigger:event.currentTarget as HTMLElement,items};
 }
 function entryMenuItems(path:string,isRoot:boolean,file:boolean,selection:Entry[]=[]):MenuState['items']{
  const reveal={label:mac?$t("在 Finder 中打开"):$t("在文件资源管理器中打开"),glyph:'folder',run:()=>api('reveal_path',{path}).catch(e=>notify($t(String(e))))};
  const source=file?indexedSourcePath(path,files.find(item=>item.path===path)?.source_path):path;
  const confirm=(action:CleanupAction)=>{removeError='';removal={path:source,file,action};};
  const trashItem={label:$t('删除文件'),glyph:'delete',destructive:true,run:()=>confirm(file?'delete_file':'delete_folder')};
  const bound=!web&&!selection[0]?.symlink&&$syncSpaces.find(s=>!s.archived&&s.path&&(file?inside(source,s.path):s.path===path));
  const related:MenuState['items']=[];
  if(bound&&bound.path){
   if(file&&/\.(md|markdown|jpe?g|png|gif|webp)$/i.test(source)){
    const filter=source.slice(bound.path.length+1).replaceAll('\\','/');
    related.push({label:$t('本地历史版本'),glyph:'clock',run:()=>{syncHistory={row:bound,filter}}});
   }else if(!file)related.push({label:$t('管理同步'),glyph:'refresh',run:()=>{syncDialog={path,sid:bound.sid}}});
  }
  if(!web&&removedPaths.has(path))return [
   ...related,
   {label:$t('添加到知识库'),glyph:'plus',run:()=>restoreRemoved(path,file)},
   trashItem,reveal
  ];
  const editing:MenuState['items']=[];
  if(!web&&selection.length&&!selection.some(item=>item.symlink)){
   editing.push({label:$t('复制'),glyph:'copy',run:()=>fileAction('copy',selection)});
   if(selection.every(item=>movableFolder(item.path)))editing.push({label:$t('剪切'),glyph:'cut',run:()=>fileAction('cut',selection)});
   if(selection.length>1)return editing;
  }
  const items:MenuState['items']=[
   {label:$t("对话"),glyph:'chat',run:()=>folderQuery(path,'ask',file)},
   {label:$t("搜索"),glyph:'search',run:()=>folderQuery(path,'search',file)}
  ];
  if(!web&&(!file||path.toLowerCase().endsWith(".md")))items.push({label:$t("分享"),glyph:"externalLink",run:()=>{shareDialog={path,code:""}}});
  if(discoverAvailable&&!file){
   const subscription=localSharing.subscribed.find(entry=>entry.localPath===path&&!entry.remoteRemoved);
   const published=localSharing.published.some(entry=>!entry.remoteRemoved&&entry.path===path);
   if(subscription)items.push({label:$t('取消订阅'),glyph:'minimize',run:()=>{void changeSubscription(subscription,false).catch(e=>notify($t(String(e))))}});
   if(!subscription||published)items.push({label:$t(published?'管理发布':'发布'),glyph:published?'edit':'folder-up',run:()=>{managePublication(path)}});
  }
  if(!web&&!file&&!selection[0]?.symlink&&!bound)items.push({label:$t('同步'),glyph:'refresh',run:()=>{syncDialog={path}}});
  items.push(...related);
  if(!web&&!file)editing.push(...pasteItems(path));
  if(!web&&movableFolder(path)&&!selection[0]?.symlink){
   editing.push({label:$t('重命名'),glyph:'edit',run:()=>beginRename(path,file)});
  }
  if(!web&&selection.length)editing.push({label:$t('属性'),glyph:'info',run:()=>fileAction('properties',selection)});
  const library:MenuState['items']=[];
  if(canManage&&!file)library.push({label:$t("索引设置"),glyph:'settings',run:()=>folderIndexPath=path});
  const indexedFile=file&&indexedPaths.has(path);
  if(canManage&&indexedFile)library.push({label:$t("重新索引此文件"),glyph:'refresh',run:()=>{menu=null;void reindexFile(path).catch(e=>notify($t(String(e))));}});
  if(file?indexedFile:!web)library.push({
   label:$t(isRoot?'移除':'从知识库移除'),glyph:'close',
   run:()=>{removeError='';removal={path:source,file};}
  });
  if(!web)library.push(trashItem);
  else if(canManage&&webLibrary&&source!==webLibrary&&inside(source,webLibrary)){
   if(file)library.push({label:$t('删除原文件'),glyph:'delete',destructive:true,run:()=>confirm('delete_file')});
   else{
    library.push({label:$t('清空文件夹'),glyph:'delete',run:()=>confirm('clear_folder')});
    library.push({label:$t('删除文件夹'),glyph:'delete',run:()=>confirm('delete_folder')});
   }
  }
  const system:MenuState['items']=[];
  if(!web&&file)system.push({label:$t("打开原文件"),glyph:'externalLink',run:()=>api('open_source_file',{path}).catch(e=>notify($t(String(e))))});
  if(!web)system.push(reveal);
  for(const group of [editing,library,system]){
   if(!group.length)continue;
   group[0].separatorBefore=true;
   items.push(...group);
  }
  return items;
 }
 function showMenu(e:MouseEvent,path:string,isRoot:boolean,file:boolean,selection?:Entry[]){
  if(addingPaths.has(path))return;
  if(pendingRemovals.has(path))return notify($t('正在移除…'));
  const child=!isRoot&&!selection&&cache[dirname(path)]?.find(item=>item.path===path);
  const items=entryMenuItems(path,isRoot,file,child?[child]:selection);
  const menuHeight=items.length*38+items.filter(item=>item.separatorBefore).length*7+12;
  const trigger=(e.target as Element).closest<HTMLElement>('button')||(e.currentTarget as HTMLElement).querySelector<HTMLElement>('button')!;const rect=trigger.getBoundingClientRect();menu={x:Math.min(e.clientX||rect.left,innerWidth-240),y:Math.max(8,Math.min((e.clientY||rect.bottom)+8,innerHeight-menuHeight)),trigger,items,entryPath:path};
 }
 async function folderQuery(path:string,next:string,file=false){if(!await protect())return false;nextDocumentReadRequest();await stop(next==='ask'?'ask':'search');if(next==='ask'){helpMode=false;editingMessage=null;conversation=null;pending=null;ask='';resetDraftPhotos();references=file?[path]:[];draft=null;error='';}fileScopePath=file?path:'';scope=[path];searched=false;view=next;menu=null;await tick();if(next==='ask')askInput?.focus();else searchInput?.focus();return true;}
 async function askDocument(question:string){
  let path=(draft??readOnlyDoc??largeDoc)!.path;
  if(draft?.is_new){if(!await save())return;path=draft!.path;}
  try{
   if(!await folderQuery(path,'ask',true))return;
   readOnlyDoc=null;largeDoc=null;fileReader=null;source=null;retryIndex=null;closeMention();documentFromSearch=false;documentFromConversation=false;
   ask=question;await run('ask');
  }catch(e){notify($t(String(e)));}
 }
 let folderHistory:string[]=[],folderIndex=-1;
 function rememberFolder(path:string){
  if(folderHistory[folderIndex]===path)return;
  folderHistory.splice(folderIndex+1,folderHistory.length,path);
  folderIndex++;
 }
 $:if(!web&&view==='files')rememberFolder(selected);
 function sideButton(event:MouseEvent){
  if(web||view!=='files'||(event.button!==3&&event.button!==4))return;
  event.preventDefault();
  if(event.type!=='mousedown'||menu||document.querySelector('[role=dialog]'))return;
  const step=event.button===3?-1:1;
  for(let i=folderIndex+step;i>=0&&i<folderHistory.length;i+=step){
   const path=folderHistory[i];
   if(path&&(!roots.some(root=>inside(path,root.path))||[...removedPaths].some(removed=>inside(path,removed))))continue;
   folderIndex=i;
   if(path)void browse(path,true).catch(e=>notify($t(String(e))));
   else void libraryBrowse('');
   return;
  }
 }
 let dropTarget:HTMLElement|null=null;
 function desktopDrop(event:DragDropEvent){
  if(event.type==='leave'||view!=='files'||document.querySelector('[role=dialog]')){
   dropTarget=highlightFolder(dropTarget,null);
   if(event.type==='drop'&&view==='ask'&&!askBusy&&!helpMode)void addChatImagePaths(event.paths);
   return;
  }
  // Wry forwards Cocoa points on macOS and client pixels on Windows.
  const scale=mac?1:window.devicePixelRatio;
  const target=dropFolder(event.position.x/scale,event.position.y/scale,true);
  dropTarget=highlightFolder(dropTarget,event.type==='drop'?null:target);
  if(event.type==='drop'){
   const folder=target?.dataset.dropFolder??(target?.dataset.importFolder?selected:'');
   if(folder)void importFiles(folder,event.paths).catch(e=>notify($t(String(e))));
   else if(!selected)notify($t('请拖到文件夹上'));
  }
 }
 function movableFolder(path:string){
  return path!==libraryPath&&path!==subscriptionPath
   &&!localSharing.published.some(site=>!site.remoteRemoved&&inside(site.path,path))
   &&!localSharing.subscribed.some(site=>!site.remoteRemoved&&site.localPath&&(inside(site.localPath,path)||inside(path,site.localPath)));
 }
 let confirmMove:((allow:boolean)=>void)|null=null;
 function endMove(allow:boolean){confirmMove?.(allow);confirmMove=null}
 async function transferEntries(paths:string[],folder:string,clipboard?:FileClipboard){
  const copy=clipboard&&!clipboard.cut;
  if(!copy&&paths.some(path=>!movableFolder(path))){notify($t('无法移动到此文件夹'));return}
  if(!await protect())return;
  menu=null;
  if(!web){
   const bindings=$syncSpaces.filter((s):s is SyncRow&{path:string}=>!s.archived&&!!s.path);
   if(!copy&&bindings.some(s=>paths.some(path=>inside(s.path,path)))){
    if(bindings.some(s=>inside(folder,s.path)))return notify($t('同步文件夹不能重复或相互包含。'));
    if(localSharing.published.some(site=>!site.remoteRemoved&&inside(folder,site.path)))return notify($t('此目录与已发布网站重叠，请先调整发布范围。'));
   }
   const leaves=!copy&&bindings.some(s=>paths.some(path=>path!==s.path&&inside(path,s.path))&&!inside(folder,s.path));
   if(leaves&&!await new Promise<boolean>(resolve=>confirmMove=resolve))return;
  }
  if(clipboard)pasting={folder,entries:pastePreview(folder,cache[folder]??[],clipboard.entries,clipboard.cut)};
  try{
   const targets=copy?await api<string[]>('copy_entries',{root:folder,paths}):await api<string[]>('move_entries',{folder,paths});
   if(clipboard){
    pasting={folder,entries:targets.map((path,i)=>({...clipboard.entries[i],path,name:basename(path)}))};
   }
   if(copy){
    await refresh();
    notify($t('已复制 {value0} 项',{value0:targets.length}));
   }else{
    notify($t('已移动 {value0} 项',{value0:paths.length}));
    await updateLibraryPaths(paths,targets);
   }
   if(clipboard)indexingPastes=new Set([...indexingPastes,...targets]);
   return true;
  }catch(e){notify($t(String(e)))}
  finally{if(clipboard)pasting=null}
 }

 async function importFiles(folder:string,dropped?:string[]){
  if(web||!await protect())return;
  const picked=dropped??await open({multiple:true,directory:false,title:$t('选择要添加的文件')});
  const paths=(Array.isArray(picked)?picked:picked?[picked]:[]).map(String);
  if(!paths.length)return;
  menu=null;
  try{
   const created=await api<string[]>('import_files',{root:folder,paths});
   await refresh();
   notify($t(dropped?'已添加 {value0} 项，正在建立索引':'已添加 {value0} 个文件，正在建立索引',{value0:created.length}));
  }catch(e){notify($t(String(e)));}
 }
 async function reindexFile(path:string){
  if(!await protect())return;
  const source=indexedSourcePath(path,files.find(item=>item.path===path)?.source_path);
  await api('reindex_file',{path:source});
  await refresh();
  notify($t('已重新索引「{value0}」',{value0:basename(source)}));
 }
 async function renamedEntry(target:string){
  const old=renamePath;
  renamePath='';
  await updateLibraryPaths([old],[target]);
 }
 async function updateLibraryPaths(paths:string[],targets:string[]){
  const remap=(path:string)=>{
   const i=paths.findIndex(old=>inside(path,old));
   return i<0?path:targets[i]+path.slice(paths[i].length);
  };
  if(fileClipboard)fileClipboard.entries=fileClipboard.entries.map(entry=>{
   const path=remap(entry.path);
   return {...entry,path,name:basename(path)};
  });
  folderHistory=folderHistory.map(remap);
  selected=remap(selected);
  scope=scope.map(remap);
  if(fileScopePath)fileScopePath=remap(fileScopePath);
  references=references.map(remap);
  expanded=new Set([...expanded].map(remap));
  scopeExpanded=new Set([...scopeExpanded].map(remap));
  scheduledTasks?.renameFolder(remap);
  if(!web){
   const moving=$syncSpaces.filter(s=>!s.archived&&s.path&&remap(s.path)!==s.path);
   for(const s of moving){
    try{await syncRequest('relocate',{sid:s.sid,path:remap(s.path!)})}
    catch(e){notify($t('文件夹已移动，请在同步设置中重新定位。')+' '+$t(syncError(e)))}
   }
   if(moving.length)void refreshSpaces().catch(e=>notify($t(syncError(e))));
  }
  cache=Object.fromEntries(Object.entries(cache).filter(([path])=>remap(path)===path));
  librarySessions=Object.fromEntries(Object.entries(librarySessions).map(([path,session])=>[remap(path),session]));
  const doc=draft??readOnlyDoc??largeDoc;
  if(doc&&paths.some(old=>inside(doc.path,old)||doc.source_path&&inside(doc.source_path,old))){
   nextDocumentReadRequest();
   draft=null;readOnlyDoc=null;largeDoc=null;fileReader=null;view='files';
  }
  try{
   if(searchBusy||[...results,...summaryEvidence,...rememberedCandidates.values()].some(hit=>paths.some(old=>inside(hit.source_path??hit.path,old))))await resetSearch(false,search);
   await Promise.all([refresh(),history()]);
   settings=await api<Settings>('get_settings');
  }catch(e){notify($t(String(e)))}
 }
 async function remove(path:string,file=false,trash=false,action?:CleanupAction){
  nextDocumentReadRequest();
  const searchAtRemoval=searchJob;
  await stop();
  if(trash&&file)action='delete_file';
  const clearing=action==='clear_folder';
  const affected=(candidate:string)=>inside(candidate,path)&&(!clearing||candidate!==path);
  if(action&&web)await api('cleanup_web',{path,action});
  else if(action)await api(file?'trash_file':'trash_folder',{path});
  else await api(trash?'trash_folder':web?'remove_indexed_file':'remove_root',{path});
  const outputs=new Set(files.filter(item=>affected(indexedSourcePath(item.path,item.source_path))).map(item=>item.path));
  const excluded=(candidate:string)=>affected(candidate)||outputs.has(candidate);
  if(!action||!web){
   if(roots.some(root=>root.path===path))roots=roots.filter(root=>root.path!==path);
   else if(!web&&!trash)savedRemovals=new Set(savedRemovals).add(path);
   if(!web&&trash){
    const parent=dirname(path);
    if(cache[parent])cache[parent]=cache[parent].filter(entry=>entry.path!==path);
   }
   files=files.filter(item=>!outputs.has(item.path));
  }
  scope=scope.filter(p=>!excluded(p));
  references=references.filter(p=>!excluded(p));
  expanded=new Set([...expanded].filter(p=>!affected(p)));
  scopeExpanded=new Set([...scopeExpanded].filter(p=>!affected(p)));
  cache=Object.fromEntries(Object.entries(cache).filter(([p])=>!affected(p)));
  const openDocument=draft??readOnlyDoc??largeDoc;
  if(!(draft&&dirty)){
   if(affected(selected))selected=clearing?path:'';
   if(openDocument&&(excluded(openDocument.path)||openDocument.source_path&&excluded(openDocument.source_path))){
    draft=null;readOnlyDoc=null;largeDoc=null;fileReader=null;
    if(view==='editor'||view==='document')view='files';
   }
  }
  if(searchJob===searchAtRemoval&&(searchBusy||[...results,...summaryEvidence,...rememberedCandidates.values()]
    .some(candidate=>excluded(indexedSourcePath(candidate.path,candidate.source_path))))){
   await resetSearch(false,search);
  }
  if(!action&&!trash){
   notify($t(file?'已从知识库移除文件，原文件保留':'已移除文件夹，原文件保留'),()=>restoreRemoved(path,file));
   void refresh().catch(e=>notify($t(String(e))));
   return;
  }
  if(web){
   await refresh();
   notify($t(clearing?'文件夹已清空':'已永久删除'));
  }else{
   notify($t(file?'已移入回收站':'文件夹已移入系统废纸篓或回收站。'));
   await refresh().catch(e=>notify($t(String(e))));
  }
 }
 async function restoreRemoved(path:string,file:boolean){
  if(addingPaths.has(path))return;
  restoringPaths=new Set(restoringPaths).add(path);
  try{
   await api(web?'restore_removed_file':'add_root',{path});
   await refresh();
   notify($t(web?'已恢复，正在重新索引。':file?'已恢复文件':'文件夹已添加到知识库'));
  }catch(e){notify($t(String(e)))}
  finally{restoringPaths.delete(path);restoringPaths=new Set(restoringPaths);}
 }
 async function confirmRemoval(trash=false){
  if(!removal||removing)return;
  const {path,file,action}=removal;
  removing=true;removeError='';
  try{
   if(!await protect())return;
   if((trash||removal.pause)&&removingRoots.length){
    for(const row of removingRoots)await syncRequest('configure',{sid:row.sid,manual:row.plan.manual,paused:true});
    await refreshSpaces();
   }
   if(web&&action){
    await remove(path,file,trash,action);
    removal=null;
    return;
   }
  }catch(e){removeError=$t(String(e));return;}
  finally{removing=false;}
  removal=null;
  pendingRemovals=new Map(pendingRemovals).set(path,trash?'trash':'keep');
  if(view==='files'&&inside(selected,path))selected='';
  try{await remove(path,file,trash,action);}
  catch(e){notify($t(trash?'删除「{value0}」失败：{value1}':'移除「{value0}」失败：{value1}',{value0:basename(path),value1:$t(String(e))}));}
  finally{pendingRemovals.delete(path);pendingRemovals=new Map(pendingRemovals);}
 }
 async function setChatsDeleted(ids:string[],deleted=true){
  try{
   if(ids.length===1)await api('edit_conversation',{id:ids[0],title:null,deleted});
   else await api('set_conversations_deleted',{ids,deleted});
  }catch(e){notify($t(String(e)));return false}
  if(deleted&&conversation&&ids.includes(conversation.id)){conversation=null;pending=null;references=[];ask='';resetDraftPhotos();editingMessage=null;retryIndex=null;error=''}
  let status=$t(deleted?'已删除问答记录':'已恢复问答记录');
  try{await history()}catch(e){status+=' · '+$t(String(e))}
  notify(status,deleted?async()=>{closeNotice();await setChatsDeleted(ids,false)}:null);
  return true;
 }
 function chatMenu(e:MouseEvent,c:HistoryItem){
  if((askBusy||cancellingAsk)&&conversation?.id===c.id)return;
  const trigger=e.currentTarget as HTMLElement,rect=trigger.getBoundingClientRect();
  menu={x:Math.min(e.clientX||rect.left,innerWidth-240),y:Math.min((e.clientY||rect.bottom)+8,innerHeight-92),trigger,items:[
   {label:$t("重命名"),glyph:'edit',run:()=>{renameId=c.id;renameTitle=c.title;renameError=''}},
   {label:$t("删除"),glyph:'close',run:async()=>{await setChatsDeleted([c.id])}}
  ]};
 }
 async function rename(){
  if(renaming||!renameTitle.trim())return;
  renaming=true;renameError='';
  try{await api('edit_conversation',{id:renameId,title:renameTitle.trim(),deleted:null});await history();renameId=''}
  catch(e){renameError=$t(String(e))}finally{renaming=false}
 }
 async function copyMessage(text:string){try{await copyText(text);notify($t("已复制"))}catch(e){notify($t('复制失败：{value0}',{value0:$t(String(e))}))}}
 async function replaceMessages(id:string,messages:Message[]){const updated=await api<Conversation>('replace_messages',{id,messages});if(conversation?.id===id){conversation=updated;pending=null}await history()}
 async function deleteMessage(index:number){try{const before=structuredClone(conversation!);await replaceMessages(before.id,before.messages.filter((_,i)=>i!==index));editingMessage=null;notify($t("已删除此轮问答"),async()=>{await replaceMessages(before.id,before.messages);notify($t("已恢复此轮问答"))})}catch(e){notify($t(String(e)))}}
 async function beginEdit(index:number){editingMessage=index;editingText=displayedMessages[index].question;await tick();messageInput.focus();messageInput.setSelectionRange(editingText.length,editingText.length)}
 async function regenerate(index:number,question:string){const before=conversation?structuredClone(conversation):null;const message=displayedMessages[index];editingMessage=null;retryIndex=null;await run('ask',{message,question,replaceFrom:before&&index<before.messages.length?index:undefined});if(before)notify(error?$t("重新生成未完成"):$t("已重新生成回答"),async()=>{await replaceMessages(before.id,before.messages);notify($t("已恢复原问答"))})}
 function retryMessage(index:number){if(index<displayedMessages.length-1)retryIndex=index;else void regenerate(index,displayedMessages[index].question)}
 async function newChat(nextHelp=helpMode,scrollToTop=false){
  if(askBusy||cancellingAsk)return;
  nextDocumentReadRequest();editingMessage=null;retryIndex=null;await stop('ask');
  if(nextHelp)helpQuestion=(helpQuestion+1)%helpQuestions.length;
  helpMode=nextHelp;conversation=null;pending=null;inlineFigureViewer=null;ask='';resetDraftPhotos();references=[];closeMention();source=null;error='';view='ask';
  await tick();
  if(scrollToTop)askInput?.closest('.ask-home')?.scrollTo(0,0);
  askInput?.focus({preventScroll:true});
 }
 async function stopSummary(){const id=summaryJob;summaryJob='';summaryBusy=false;if(id)await api('cancel_query',{id});}
 async function summarizeSearch(question:string,candidates:Candidate[],open=true){
  if(!settings||settings.search_summary_enabled===false||!candidates.length||(settings.answer.auth_mode!=='none'&&settings.answer.has_key===false)||!(settings.search_summary_model||settings.answer.model).trim())return;
  summarySelected=open;lastSearchFocus=candidates[0];
  const id=requestId();summaryJob=id;summaryBusy=true;summaryError='';summaryText='';summaryContext=null;summaryEvidence=documentResults(candidates).slice(0,settings?.search_summary_sources??10).map(group=>group.first);
  try{const output=await api<SearchSummaryResult>('summarize_search',{id,question,results:summaryEvidence});if(summaryJob===id){summaryText=output.text;summaryEvidence=output.evidence;summaryModel=output.model;summaryContext=output.context}}
  catch(e){if(summaryJob===id)summaryError=$t(String(e))}
  finally{if(summaryJob===id){summaryBusy=false;summaryJob='';
   // Without a summary to show, the reader opens the first result instead.
   if(!summaryText&&!summaryError&&!focus&&results.length)void focusResult(results[0]);}}
 }
 async function stop(kind:'ask'|'search'=view==='search'?'search':'ask'){
  if(kind==='ask'){
   const id=askJob;if(!id||cancellingAsk===id)return;
   cancellingAsk=id;toolApproval=null;
   try{
    await api('cancel_query',{id});
    if(askJob===id){askJob='';askBusy=false;askStage='';askSearchProgress=null;askSearchCount=0;askHeartbeatCount=0;if(pending)pending={...pending,status:'stopped'}}
   }catch(e){notify($t(String(e)))}
   finally{if(cancellingAsk===id){toolApproval=null;cancellingAsk=''}}
  }
  else{const summaryCancellation=stopSummary();if(searchBusy)searchStopped=true;const id=searchJob;searchJob='';searchBusy=false;paging=false;searchPage=searchPagination?.page??1;searchStage='';searchProgress=null;searchProgressCount=0;searchHeartbeatCount=0;stopSearchElapsedTimer();await Promise.all([summaryCancellation,...(id?[api('cancel_query',{id})]:[])]);}
 }
 async function resetSearch(focusInput=true,query=''){
  await stop('search');passagesOpen=false;summarySelected=false;searchFocusMode=false;rememberedCandidates.clear();summaryText='';summaryError='';summaryEvidence=[];summaryContext=null;search=query;searched=false;results=[];quickHits=null;nameMatches=[];focus=null;focusedEntry=null;namedPreview=null;previewDocument=null;preview='';previewError='';previewLoading=false;abandonPreview();searchTerms=[];searchQuestion='';searchPagination=null;searchPage=1;searchElapsed=null;searchError='';
  await tick();if(focusInput)searchInput.focus();
 }
 async function clearAllDataState(){
  clearTimeout(draftTimer);draft=null;dirty=false;readOnlyDoc=null;
  await resetSearch(false);searchHistory=[];clearConversationState();clearFoldersState();
  librarySessions={};exploreReturn='';documentFromSearch=false;documentFromConversation=false;view='ask';
  tabPreferences={start:web?'files':'ask',hidden:[],order:[]};
  for(const key of Object.keys(localStorage))if(key.startsWith('sag.')&&(!web||key!=='sag.web.code'))localStorage.removeItem(key);
  settings=await api<Settings>('get_settings');setLanguage(settings.language);
  notify($t('所有应用数据已清除，设置已恢复默认，本地原文件已保留。'));
 }
 function clearSearchHistory(){
  try{localStorage.removeItem('sag.search.history');searchHistory=[]}catch(e){notify($t(String(e)))}
 }
 function mentionPlacement(node:HTMLFormElement){
  function update(){
   const anchor=node.getBoundingClientRect(),boundary=workspaceContent.getBoundingClientRect();
   const above=anchor.top-Math.max(0,boundary.top)-14,below=Math.min(window.innerHeight,boundary.bottom)-anchor.bottom-14;
   // Compare against the full menu height, even after a smaller window has shrunk it.
   mentionSide=above>=300||above>=below?'top':'bottom';
  }
  const observer=new ResizeObserver(update);observer.observe(node);observer.observe(workspaceContent);
  window.addEventListener('resize',update);workspaceContent.addEventListener('scroll',update,true);update();
  return {destroy(){observer.disconnect();window.removeEventListener('resize',update);workspaceContent.removeEventListener('scroll',update,true)}};
 }
 function closeMention(){
  mention=false;skillPicker=false;mentionTerm='';mentionIndex=0;
 }
 $:if(view!=='ask'||helpMode)closeMention();
 function mentionUpdate(){if(helpMode)return;const value=askInput.value.slice(0,askInput.selectionStart);skillPicker=/^\/[^\s/]*$/.test(value);
 if(skillPicker){
  mentionTerm=value;mentionIndex=0;
  mention=filterSkills(chatSkills,value).length>0;
  return;
 }
 const match=value.match(/(?:^|\s)@([^@\n]*)$/);mention=!!match;if(match){mentionStart=value.lastIndexOf('@');mentionEnd=askInput.selectionStart;mentionTerm=match[1];mentionIndex=0;}}
 function removeReference(path:string){
  references=references.filter(p=>p!==path);
  if(path===chatFile){scope=[];fileScopePath='';void resetSearch(false,search)}
 }
 function reference(path:string){references=[...references,path];ask=ask.slice(0,mentionStart)+ask.slice(mentionEnd);closeMention();tick().then(()=>{askInput.focus();askInput.setSelectionRange(mentionStart,mentionStart)})}
 function imeKey(e:KeyboardEvent){return composing||e.isComposing||e.keyCode===229||(e.key==='Enter'&&performance.now()-compositionEndedAt<100)}
 function compositionStart(){composing=true}
 function compositionEnd(){composing=false;compositionEndedAt=performance.now()}
 function compositionKeyUp(e:KeyboardEvent){if(e.key==='Enter')compositionEndedAt=-Infinity}
 function isModelKeyError(error:string,message:string){const detail=error.replace(/^Error: /,'');return detail===message||detail===$t(message)}
 function changeSearchMode(value:string){searchMode=value as SearchMode;searchModeChosen=true;localStorage.setItem('sag.search.mode',searchMode);if(searched&&search.trim())void run(searchMode);}
 async function openNameMatch(entry:Entry){
  try{
   if(entry.directory)await browse(entry.path,true);
   else namedPreview=entry;
  }catch(error){notify($t(String(error)))}
 }
 async function changeSearchPage(page:number){
  if(searchBusy||page===searchPagination?.page)return;
  if(!searchRanked){await run(searchJobKind,undefined,page);return;}
  searchPage=page;searchPagination={...searchPagination!,page};activeResult=0;
  void focusResult(rankedGroups[(page-1)*20].first);
  await tick();if(searchList)searchList.scrollTop=0;
 }
 function searchKey(e:KeyboardEvent){if(e.key==='Enter'&&imeKey(e)&&!composing&&!e.isComposing)e.preventDefault()}
 function askKey(e:KeyboardEvent){if(imeKey(e)){if(e.key==='Enter'&&!composing&&!e.isComposing)e.preventDefault();return;}if(helpSuggestion&&!ask.trim()&&e.key==='Tab'&&!e.shiftKey&&!e.altKey&&!e.ctrlKey&&!e.metaKey){e.preventDefault();ask=helpSuggestion;void tick().then(()=>askInput?.setSelectionRange(ask.length,ask.length));return;}if(mention&&skillPicker&&(e.key==='Enter'||e.key==='Tab')){e.preventDefault();chooseSkill(mentionIndex);return}
  if(mention){if(e.key==='Escape'){closeMention();e.preventDefault()}else if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();const count=skillPicker?matchingSkills.length:mentions.length;mentionIndex=(mentionIndex+(e.key==='ArrowDown'?1:-1)+count)%Math.max(1,count);tick().then(()=>{document.querySelector<HTMLElement>('.mention-options [aria-selected="true"]')?.scrollIntoView({block:'nearest',inline:'nearest',behavior:'instant'})})}else if(e.key==='Enter'&&mentions[mentionIndex]){e.preventDefault();reference(mentions[mentionIndex].path);return}else if(e.key==='Enter'){closeMention()}else return;if(mention)return}if(e.key==='Enter'&&!e.shiftKey){e.preventDefault();submitAsk()}}

 const maxChatImageBytes=20*1024*1024;
 const chatImageExtensions=['jpg','jpeg','png','gif','webp','bmp','tif','tiff','heic','heif'];
 function fileDataUrl(file:File){return new Promise<string>((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));reader.onerror=()=>reject(reader.error);reader.readAsDataURL(file)})}
 async function addDraftPhotos<T>(items:T[],save:(item:T)=>Promise<ChatImage|undefined>,generation:number){
  const currentDraft=()=>generation===photoDraftGeneration&&!appDisposed;
  if(helpMode||askBusy||!currentDraft())return;
  const available=Math.max(0,4-askImages.length-pendingPhotoUploads);
  const selected=items.slice(0,available);
  if(selected.length<items.length)notify($t('每轮最多附加 4 张照片'));
  pendingPhotoUploads+=selected.length;
  for(const item of selected){
   if(!currentDraft())return;
   try{
    const image=await save(item);
    if(image&&currentDraft())askImages=[...askImages,image];
   }catch(e){if(currentDraft())notify($t(String(e)));}
   finally{if(currentDraft())pendingPhotoUploads--;}
  }
 }
 function addChatImageFiles(files:File[],generation=photoDraftGeneration){
  const images=files.filter(file=>file.type.startsWith('image/')||chatImageExtensions.includes(file.name.split('.').pop()?.toLowerCase()??''));
  return addDraftPhotos(images,async file=>{
   if(file.size>maxChatImageBytes){notify($t('照片不得超过 20 MiB'));return;}
   if(web)return uploadWebChatImage(file);
   const data=await fileDataUrl(file);
   if(generation!==photoDraftGeneration||appDisposed)return;
   return api<ChatImage>('save_chat_image_data',{name:file.name||$t('照片'),data});
  },generation);
 }
 function addChatImagePaths(paths:string[],generation=photoDraftGeneration){
  if(web)return;
  const images=paths.filter(path=>chatImageExtensions.includes(path.split('.').pop()?.toLowerCase()??''));
  return addDraftPhotos(images,path=>api<ChatImage>('save_chat_image',{path}),generation);
 }
 async function pickChatImages(){
  if(helpMode||askBusy)return;
  const generation=photoDraftGeneration;
  if(web){browserPickerDraft=generation;imageInput?.click();return;}
  try{
   const picked=await open({multiple:true,filters:[{name:$t('照片'),extensions:chatImageExtensions}]});
   const paths=(Array.isArray(picked)?picked:picked?[picked]:[]) as string[];
   await addChatImagePaths(paths,generation);
  }catch(e){if(generation===photoDraftGeneration&&!appDisposed)notify($t(String(e)));}
 }
 async function pasteChatImages(event:ClipboardEvent){
  if(helpMode||askBusy)return;
  const files=[...(event.clipboardData?.items??[])].filter(item=>item.kind==='file'&&item.type.startsWith('image/')).map(item=>item.getAsFile()).filter((file):file is File=>!!file);
  if(!files.length)return;
  event.preventDefault();
  void addChatImageFiles(files);
 }
 async function compactChat(command=false){
  closeMention();
  if(!canCompact||!conversation||!settings){notify($t('没有新的对话可压缩'));return}
  const id=requestId(),chat=conversation.id;
  if(command)ask=ask.trim()==='/compact'?'':askInput.value.slice(askInput.selectionStart).trimStart();
  askBusy=true;askJob=id;askStage='正在压缩上下文';
  try{
   const output=await api<QueryOutput>('run_query',{query:{id,kind:'compact',question:'/compact',scope:[],references:[],images:[],conversation_id:chat,model:settings.answer.model}});
   if(askJob!==id||conversation?.id!==chat)return;
   conversation=output.conversation;
   notify($t('上下文已压缩'));
  }catch(e){
   if(askJob===id&&!cancellingAsk)notify($t(String(e)));
  }finally{
   if(askJob===id){
    askBusy=false;askJob='';askStage='';
    const next=followUps.find(q=>q.chat===chat);
    if(next&&!cancellingAsk&&!appDisposed)sendFollowUp(next);
   }
  }
 }
 function submitAsk(){
  if(!web&&!helpMode&&ask.trim()==='/compact'){void compactChat(true);return}
  if(mention&&skillPicker){chooseSkill(mentionIndex);return}
  if(skillWithoutInput){askInput.focus();return}
  if(!askBusy){void run('ask');return}
  const question=ask.trim();
  if(!question||!conversation||!settings||cancellingAsk||composing||performance.now()-compositionEndedAt<100)return;
  if(toolApproval?.scheduled_task&&['create','update'].includes(toolApproval.arguments.action)){
   void reviseTask(question);return
  }
  followUps=[...followUps,{id:requestId(),chat:conversation.id,question,scope:helpMode?[]:[...scope],
   references:helpMode?[]:[...references],model:settings.answer.model,steering:false}];
  ask='';closeMention();references=[];
  askInput?.focus();
 }
 function removeFollowUp(item:FollowUp){followUps=followUps.filter(q=>q.id!==item.id)}
 async function editFollowUp(item:FollowUp){
  removeFollowUp(item);
  ask=ask.trim()?ask+'\n\n'+item.question:item.question;
  if(!helpMode)scope=item.scope;
  references=[...new Set([...references,...item.references])];
  closeMention();
  await tick();
  askInput.focus({preventScroll:true});
  askInput.setSelectionRange(ask.length,ask.length);
 }
 function sendFollowUp(item:FollowUp){
  if(askBusy||cancellingAsk||item.steering||item.chat!==conversation?.id||!settings)return;
  removeFollowUp(item);
  void run('ask',undefined,undefined,item);
 }
 async function steerFollowUp(item:FollowUp){
  if(!pending||!askJob||cancellingAsk||item.steering||item.chat!==conversation?.id)return;
  const id=askJob;
  followUps=followUps.map(q=>q.id===item.id?{...q,steering:true}:q);
  try{
   await api('steer_query',{id,instruction:item.question});
   removeFollowUp(item);
   if(askJob===id&&pending)pending={...pending,question:pending.question+'\n\n'+item.question};
  }catch(e){
   followUps=followUps.map(q=>q.id===item.id?{...q,steering:false}:q);
   notify($t(String(e)));
  }
 }
 async function run(kind:'ask'|SearchMode,retry?:{message:Message,question:string,replaceFrom?:number},page?:number,queued?:FollowUp){
  if(!queued&&(composing||performance.now()-compositionEndedAt<100))return;
  if(kind==='ask'&&!queued&&!retry&&pendingPhotoUploads>0)return;
  const askingHelp=kind==='ask'&&helpMode;
  const attached=kind==='ask'&&!askingHelp&&!queued?(retry?retry.message.images??[]:askImages):[];
  const queryScope=askingHelp?[]:queued?.scope??retry?.message.scope??scope;
  const queryReferences=kind==='ask'&&!askingHelp?(queued?.references??retry?.message.references??references):[];
  const question=(kind==='ask'?(queued?.question??(retry?retry.question:ask.trim()||helpSuggestion)):page===undefined?search:searchQuestion).trim();
  if((!question&&!attached.length)||(kind==='ask'?askBusy||cancellingAsk:searchBusy)||!settings)return;
  const asked=question||$t('请看这张照片');
  const model=queued?.model??settings.answer.model;
  let advance=false;
  if(page===undefined&&matchMedia('(max-width: 680px), (pointer: coarse)').matches)(kind==='ask'?askInput:searchInput)?.blur();
  closeNotice();menu=null;
  const id=requestId(),conversationId=conversation?.id||null;let summaryCancellation:Promise<void>|undefined;
  if(kind==='ask'){
   error='';askJob=id;askBusy=true;askStage='思考中';askSearchProgress=null;askSearchCount=0;askHeartbeatCount=0;activeTools=new Map();
   if(!conversation)conversation={id,title:asked.slice(0,30),messages:[],updated:Date.now(),deleted:false};
   chatScrollKey++;pendingHistoryLength=retry?.replaceFrom??conversation.messages.length;
   pending={created_at:Date.now(),help:askingHelp,question:asked,images:[...attached],answer:'',evidence:[],model,scope:[...queryScope],references:[...queryReferences],status:'running',error:null,retrieval_question:question};
   if(!retry&&!queued){ask='';resetDraftPhotos();closeMention();}
  }else{
   if(page===undefined){summaryCancellation=stopSummary();summaryText='';summaryError='';summaryEvidence=[];summaryContext=null}
   searchError='';searchJob=id;searchBusy=true;searchJobKind=kind;
   searchStage=kind==='search_names'?'正在查找文件和文件夹':kind==='search'?'正在搜索本地文件':'SAG2 正在分析';
   searchProgress=null;searchProgressCount=0;searchHeartbeatCount=0;
   if(kind==='deep_search')startSearchElapsedTimer();else stopSearchElapsedTimer();
   if(page===undefined)nameMatches=[];
   paging=page!==undefined;searched=true;searchStopped=false;searchElapsed=null;searchRanked=kind==='deep_search';
   if(!paging){searchGeneration++;rememberedCandidates.clear();passagesOpen=false;summarySelected=false;previewFindOpen=false;previewFindTerm='';searchFocusMode=false;searchQuestion=question;searchPagination=null;searchPage=1;results=[];quickHits=null;searchTerms=[];focus=null;focusedEntry=null;previewDocument=null;preview='';previewError='';previewLoading=false;abandonPreview()}
  }
  try{
   if(summaryCancellation)await summaryCancellation;
   if(kind!=='ask'&&page===undefined){const recent=[question,...searchHistory.filter(item=>item!==question)].slice(0,8);localStorage.setItem('sag.search.history',JSON.stringify(recent));searchHistory=recent;}
   if(kind==='ask'&&!answerRenderer)renderAnswers(displayedMessages);
   if(kind==='search_names'){
    const started=performance.now();
    const output=await api<{entries:Entry[];pagination:SearchPagination}>('search_entries',{id,query:question,scope:queryScope,page:page??1});
    if(searchJob===id){
     nameMatches=output.entries;searchPagination=output.pagination;searchPage=output.pagination.page;
     searchElapsed=Math.round(performance.now()-started);
     await tick();if(nameSearchList)nameSearchList.scrollTop=0;
    }
    return;
   }
   if(kind==='search'){
    const started=performance.now();
    const output=await api<QuickSearchPage>('search_quick',{id,query:question,scope:queryScope,page:page??1});
    if(searchJob!==id)return;
    quickHits=output.hits;
    results=quickHits.flatMap(hit=>'candidate' in hit?[hit.candidate]:[]);
    searchTerms=output.terms;searchPagination=output.pagination;searchPage=output.pagination.page;
    searchElapsed=Math.round(performance.now()-started);
    await tick();if(searchJob!==id)return;
    if(searchList)searchList.scrollTop=0;
    activeResult=0;passagesOpen=false;
    const kept=results.find(candidate=>candidate.path===focus?.path);
    if(kept)void focusResult(kept,true);
    else if(results.length)void focusResult(results[0]);
    else{
     focus=null;abandonPreview();
     const index=searchRows.findIndex(row=>row.entry&&!row.entry.directory);
     focusedEntry=index<0?null:searchRows[index].entry;
     if(index>=0)activeResult=index;
    }
    if(page===undefined)void summarizeSearch(question,results,false);
    return;
   }
   const output=await api<QueryOutput>('run_query',{query:{id,kind:askingHelp?'ask_help':kind,question:kind==='ask'?asked:question,scope:queryScope,references:queryReferences,model,conversation_id:kind==='ask'?conversationId:null,replace_from:retry?.replaceFrom??null,page:null,images:attached.map(image=>image.id)}});
   if((kind==='ask'?askJob:searchJob)!==id)return;
   if(kind==='ask'){aliasStreamedFigures(pending?.evidence,output.conversation?.messages.at(-1)?.evidence);conversation=output.conversation;pending=null;if(!retry&&!queued&&references===queryReferences)references=[];advance=conversation?.messages.at(-1)?.status==='complete';await history()}
   else{searchTerms=output.terms||[];results=output.results;searchRanked=kind==='deep_search';searchElapsed=output.elapsed_ms??null;searchPagination=kind==='deep_search'?{total:documentResults(output.results).length,page:1,page_size:20}:output.pagination??null;searchPage=searchPagination?.page??1;await tick();if(searchList)searchList.scrollTop=0;if(page===undefined){activeResult=0;passagesOpen=false;void summarizeSearch(question,output.results)}if(page!==undefined||!summarySelected){const kept=results.find(c=>c.path===focus?.path);if(kept)void focusResult(kept,true);else if(results.length)void focusResult(results[0]);else{focus=null;abandonPreview()}}}
  }catch(e){
   if((kind==='ask'?askJob:searchJob)===id){
    if(kind==='ask'){error=$t(String(e));if(pending)pending={...pending,status:'failed',error};await history()}
    else searchError=$t(String(e));
   }
  }finally{
   if(kind==='ask'){if(askJob===id){askBusy=false;askStage='';askSearchProgress=null;askSearchCount=0;askHeartbeatCount=0;askJob='';toolApproval=null;
    if(advance&&!cancellingAsk&&!appDisposed){
     const next=followUps.find(q=>q.chat===conversation?.id);
     if(next)sendFollowUp(next);
    }
   }}
   else if(searchJob===id){searchBusy=false;paging=false;searchPage=searchPagination?.page??1;searchStage='';searchProgress=null;searchProgressCount=0;searchHeartbeatCount=0;stopSearchElapsedTimer();searchJob=''}
  }
 }
// New searches open the automatic summary; selecting a result opens its source.
 let activeResult=0,resultsFocused=false,passagesOpen=false,passageReturn:HTMLElement|null=null;
 let searchFocusMode=false,summarySelected=false,lastSearchFocus:Candidate|null=null;
 let previewFindOpen=false,previewFindDraft='',previewFindTerm='',previewFindInput:HTMLInputElement;
 const searchSession=requestId();
 let searchGeneration=0,restorePreview=false;
 const rememberedCandidates=new Map<string,Candidate>();
 $:focusedGroup=focus?rankedGroups.find(group=>group.first.path===focus?.path):null;
 $:focusedPassages=focusedGroup?.matches??(focus?[focus]:[]);
 $:passageIndex=Math.max(0,focusedPassages.findIndex(c=>c.id===focus?.id));
 $:readerTerms=previewFindOpen?(previewFindTerm?[previewFindTerm]:searchTerms):previewReader?.doc===previewDocument?previewReader.terms:searchTerms;
 $:readerMemoryKey=previewDocument?JSON.stringify([searchSession,searchGeneration,previewDocument.path,previewDocument.hash,previewFindTerm]):'';
 $:if(view!=='search'){passagesOpen=false;searchFocusMode=false;}

 let searchListWidth=Math.min(520,Math.max(260,Number(localStorage.getItem('sag.search.listWidth'))||340));
 $:showSummary=settings?.search_summary_enabled!==false&&(summaryBusy||!!summaryText||!!summaryError);
 $:if(summaryText&&!answerRenderer)void loadAnswerRenderer();
 $:renderedSummary=summaryText&&answerRenderer?answerRenderer(summaryText,summaryEvidence):null;
 $:summaryCitations=citedNumbers(renderedSummary?.sources??[]);
 function closePassages(restore=true){
  passagesOpen=false;
  if(restore)tick().then(()=>{if(passageReturn?.isConnected)passageReturn.focus({preventScroll:true});else document.querySelector<HTMLButtonElement>('.search-passage-trigger')?.focus()});
 }
 function togglePassages(path:string){
  if(passagesOpen&&focus?.path===path){closePassages();return;}
  passageReturn=document.activeElement instanceof HTMLElement?document.activeElement:null;
  const candidate=rankedGroups.find(group=>group.first.path===path)?.first??(focus?.path===path?focus:null);if(!candidate)return;
  if(focus?.path!==path)void focusResult(candidate,true);
  passagesOpen=true;
 }
 function selectPassage(candidate:Candidate){closePassages();void focusResult(candidate,false);}
 function stepPassage(step:number){const next=focusedPassages[passageIndex+step];if(next){closePassages(false);void focusResult(next,false);}}
 function abandonPreview(){previewRequest++;previewTrace?.cancel();previewLoading=false;}
 function leaveSearchReader(){closePassages(false);focus=null;focusedEntry=null;summarySelected=false;abandonPreview();searchFocusMode=false;tick().then(()=>searchList?.focus({preventScroll:true}));}
 function toggleSearchSummary(){
  closePassages(false);searchFocusMode=false;
  if(summarySelected){summarySelected=false;if(lastSearchFocus)void focusResult(lastSearchFocus,true);return;}
  if(!showSummary)return;
  lastSearchFocus=focus;focus=null;focusedEntry=null;abandonPreview();summarySelected=true;previewFindOpen=false;
 }
 async function openPreviewFind(){previewFindOpen=true;await tick();previewFindInput?.focus();}
 function applyPreviewFind(){if(previewFindTerm&&previewFindTerm===previewFindDraft.trim()){document.querySelector<HTMLButtonElement>('.search-preview .match-next')?.click();return;}previewFindTerm=previewFindDraft.trim();restorePreview=false;}
 function closePreviewFind(){previewFindOpen=false;previewFindDraft='';previewFindTerm='';restorePreview=true;tick().then(()=>document.querySelector<HTMLButtonElement>('.search-find-trigger')?.focus());}
 function searchOutside(event:MouseEvent){if(passagesOpen&&event.target instanceof Element&&!event.target.closest('.search-passage-picker,.search-passage-trigger,.search-result-more'))closePassages(false);}

 function showResult(index:number){
  if(!searchRows.length)return;
  activeResult=(index+searchRows.length)%searchRows.length;
  const row=searchRows[activeResult];
  closePassages(false);
  if(row.group)void focusResult(row.group.first,true);
  else{focus=null;focusedEntry=row.entry;summarySelected=false;abandonPreview();}
  tick().then(()=>document.getElementById(`search-result-${activeResult}`)?.scrollIntoView({block:'nearest'}));
 }
 function resultKeys(e:KeyboardEvent){
  const button=e.target instanceof Element?e.target.closest('button'):null;
  if(button&&(e.key==='Enter'||e.key===' ')&&!e.metaKey&&!e.ctrlKey)return;
  const row=searchRows[activeResult];if(!row)return;
  const {group,entry}=row;
  if(button&&['ArrowDown','ArrowUp','Home','End','ArrowRight','ArrowLeft'].includes(e.key))searchList.focus({preventScroll:true});
  if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();showResult(activeResult+(e.key==='ArrowDown'?1:-1))}
  else if(e.key==='Home'||e.key==='End'){e.preventDefault();showResult(e.key==='Home'?0:searchRows.length-1)}
  else if(e.key==='ArrowRight'&&group){e.preventDefault();togglePassages(group.first.path)}
  else if(e.key==='ArrowLeft'&&passagesOpen){e.preventDefault();closePassages()}
  else if(e.key==='Enter'&&entry){e.preventDefault();void openNameMatch(entry)}
  else if(e.key==='Enter'&&group&&(e.metaKey||e.ctrlKey)){e.preventDefault();void edit(group.first.path,searchTerms)}
  else if(e.key==='Enter'){e.preventDefault();showResult(activeResult)}
 }
 function setListWidth(width:number){searchListWidth=Math.round(Math.min(520,Math.max(260,width)));try{localStorage.setItem('sag.search.listWidth',String(searchListWidth))}catch{}}
 function startResize(e:PointerEvent){
  const handle=e.currentTarget as HTMLElement,start=e.clientX,width=searchListWidth;
  handle.setPointerCapture(e.pointerId);
  const move=(event:PointerEvent)=>setListWidth(width+event.clientX-start);
  const end=()=>{handle.removeEventListener('pointermove',move);handle.removeEventListener('pointerup',end);handle.removeEventListener('pointercancel',end)};
  handle.addEventListener('pointermove',move);handle.addEventListener('pointerup',end);handle.addEventListener('pointercancel',end);
 }
 function resizeKey(e:KeyboardEvent){if(e.key==='ArrowLeft'||e.key==='ArrowRight'){e.preventDefault();setListWidth(searchListWidth+(e.key==='ArrowRight'?16:-16))}}
 async function focusResult(candidate:Candidate,restore=false,resume=false){
   suspendedPreview=null;focusedEntry=null;
   if(focus)rememberedCandidates.set(focus.path,focus);
   const remembered=rememberedCandidates.get(candidate.path);
   const c=restore&&remembered?remembered:candidate;
   if(focus?.id===c.id&&previewDocument&&!previewLoading&&restore){summarySelected=false;return;}
   restorePreview=resume;summarySelected=false;
   if(!resume){previewFindOpen=false;previewFindDraft='';previewFindTerm='';}
  const index=searchRows.findIndex(row=>row.path===c.path);if(index>=0)activeResult=index;
  focus=c;rememberedCandidates.set(c.path,c);previewDocument=null;previewReader=null;preview='';previewError='';previewLoading=true;const request=++previewRequest;
  const trace=beginDocumentTrace('reader');previewTrace=trace;
  try{
   const readDone=trace.stage('read-rpc');let doc:Document;try{doc=await api<Document>('read_document',{path:c.path});}finally{readDone();}
   if(request!==previewRequest||focus?.id!==c.id){trace.cancel();return;}
   if(isLargeMarkdown(doc)){
    const stop=trace.stage('component');
    try{LargeReader=(await import('./components/LargeDocumentReader.svelte')).default;}finally{stop();}
    if(request!==previewRequest||focus?.id!==c.id){trace.cancel();return;}
    previewDocument=doc;
    if(doc.hash!==c.hash)previewError=$t('原文件已更新，以下显示当前内容。');
    return;
   }
   trace.cancel();
   if(isMarkdown(c.path)&&!legacyPreview()){
    const [{markdownModel,candidateRanges,modelCitationTerms},{default:Reader}]=await Promise.all([import('./lib/document-model'),import('./components/MarkdownReader.svelte')]);
    if(request!==previewRequest||focus?.id!==c.id)return;
    const model=markdownModel(doc),ranges=candidateRanges(model,c);
    const terms=await modelCitationTerms(model,c,ranges);
    if(request!==previewRequest||focus?.id!==c.id)return;
    previewReader={doc,Reader,model,target:ranges[0].from,terms};previewDocument=doc;preview='';
    if(doc.hash!==c.hash)previewError=$t('原文件已更新，以下显示当前内容。');
    return;
   }
   const initial=await documentMatchIndex(doc.body,c.path,searchTerms,c);
   const md=isMarkdown(c.path)?await import('./lib/markdown'):null;
   if(request!==previewRequest||focus?.id!==c.id)return;
   previewDocument=doc;previewInitialMatch=initial;preview=md?md.renderMarkdown(doc.body):isHtml(c.path)?'':readonlyHtml(c.path,doc.body);
   if(doc.hash!==c.hash)previewError=$t('原文件已更新，以下显示当前内容。');
  }catch(e){trace.cancel();if(request===previewRequest)previewError=$t(String(e))}
  finally{if(request===previewRequest)previewLoading=false}
 }
 async function chooseHistory(item:HistoryItem){
  if(conversation?.id===item.id||askBusy||cancellingAsk)return;
  const request=nextDocumentReadRequest(),help=helpMode;
  try{
   const c=await readConversation(item);
   if(appDisposed||request!==documentReadRequest||help!==helpMode||view!=='ask'||askBusy)return;
   editingMessage=null;await stop('ask');chatScrollKey++;conversation=c;helpMode=isAssistantConversation(c);
   pending=null;inlineFigureViewer=null;references=[];ask='';resetDraftPhotos();closeMention();source=null;error='';
  }catch(e){if(request===documentReadRequest)notify($t(String(e)))}
 }
 function setReasoning(value:ReasoningEffort|null){if(!settings)return;const model=settings.answer.model;const profile=settings.model_profiles?.[model]??{system_prompt:'',sag2_enabled:true,mcp_servers:[],mcp_tools:{}};settings={...settings,model_profiles:{...settings.model_profiles,[model]:{...profile,reasoning_effort:value}}};}
 async function changeReadingSize(size:number){
  await api('save_settings',{settings:{...settings,editor_size:size},answerKey:'',jevKey:'',mcpCredentials:{}});
  settings!.editor_size=size;
 }
 async function saveReasoning(){if(!canManage||!settings)return;try{await api('save_settings',{settings,answerKey:'',jevKey:'',mcpCredentials:{}})}catch(e){notify($t('思考强度保存失败：{value0}',{value0:$t(String(e))}))}}
 async function saveSettings(value:Settings,a:string,j:string,credentials:Record<string,McpCredentials>={},mineruKey=''){
  const moving=!web&&JSON.stringify(value.conversion_storage??{mode:'library'})!==JSON.stringify(settings?.conversion_storage??{mode:'library'});
  const visibilityChanged=value.show_hidden!==settings?.show_hidden;
  if(moving&&dirty&&draft?.source_path&&!await save())throw new Error($t('请先保存当前转换文档'));
  await api('save_settings',{settings:value,answerKey:a,jevKey:j,mcpCredentials:credentials,mineruKey});
  settings=await api<Settings>('get_settings');setLanguage(settings.language);
  if(settings.search_summary_enabled===false)await stopSummary();
  if(moving||visibilityChanged)await refresh();
  if(moving){
   const byOriginal=new Map(files.filter(file=>file.source_path).map(file=>[file.source_path!,file.path]));
   if(draft?.source_path){
    const path=byOriginal.get(draft.source_path);
    if(path&&path!==draft.path){draft={...draft,path};if(isNote(draft.body))void loadNote(path);}
   }
   if(readOnlyDoc?.source_path){
    const path=byOriginal.get(readOnlyDoc.source_path);
    if(path&&path!==readOnlyDoc.path){
     readOnlyDoc={...readOnlyDoc,path};
    }
   }
   if(largeDoc?.source_path){
    const path=byOriginal.get(largeDoc.source_path);
    if(path&&path!==largeDoc.path){
     largeDoc={...largeDoc,path};
    }
   }
   results=results.map(candidate=>candidate.source_path&&byOriginal.has(candidate.source_path)?{...candidate,path:byOriginal.get(candidate.source_path)!}:candidate);
   const focused=focus&&results.find(candidate=>candidate.id===focus!.id);
   if(focused&&focused.path!==focus?.path)await focusResult(focused);
  }
 }
 async function keys(e:KeyboardEvent){
  if(namedPreview&&e.key===' '&&!e.repeat&&!(e.target instanceof Element&&e.target.closest('input,textarea,video,audio,[contenteditable=true]'))){e.preventDefault();namedPreview=null;return}
  if(previewDoc||onboardingOpen||syncDialog||folderPicker||linkImportFolder||renamePath||view==='tasks'&&document.querySelector('.scheduled-dialog'))return;if(e.key==='Escape'){if(view==='search'&&passagesOpen){e.preventDefault();closePassages();return;}if(view==='search'&&previewFindOpen){e.preventDefault();closePreviewFind();return;}if(view==='search'&&searchFocusMode){e.preventDefault();searchFocusMode=false;return;}if(leave||renameId||settingsOpen||quickSetupOpen||historySearchOpen||chooseSaveFolder||menu||source||inlineFigureViewer||scopeOpen||toolApproval)return;if(narrowLayout&&mobileSidebarOpen&&!indexDetailsOpen){e.preventDefault();await toggleMobileSidebar(false);return;}if(mention){closeMention();return;}if(view==='search'&&focus&&showSummary&&!(e.target instanceof Element&&e.target.closest('input,textarea,[contenteditable=true],[role=listbox]:not(.search-results)'))){toggleSearchSummary()}return;}if(view==='search'&&focus&&(e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='f'){e.preventDefault();await openPreviewFind();return;}if(view==='search'&&focus&&(e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='g'){e.preventDefault();previewFindOpen=true;await tick();document.querySelector<HTMLButtonElement>(`.search-preview ${e.shiftKey?'.match-previous':'.match-next'}`)?.click();return}if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='s'&&view==='editor'&&!editorViewing){e.preventDefault();await save()}if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'){e.preventDefault();await navigate('search')}if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='n'){e.preventDefault();await newChat()}}
 onMount(()=>{
  const openLink=(event:Event)=>{void api('open_external_link',{url:(event as CustomEvent<string>).detail}).catch(e=>notify($t(String(e))));};
  window.addEventListener('open-external-link',openLink);
  return()=>window.removeEventListener('open-external-link',openLink);
 });
 onMount(()=>{const cleanup:(()=>void)[]=[];let active=true;const addCleanup=(stop:()=>void)=>{if(active)cleanup.push(stop);else stop();};addCleanup(pollIndexStatus());void(async()=>{try{addCleanup(await listen('quit-requested',requestQuit));if(!web&&'__TAURI_INTERNALS__' in window)try{const{getCurrentWebview}=await import('@tauri-apps/api/webview');addCleanup(await getCurrentWebview().onDragDropEvent(event=>desktopDrop(event.payload)));}catch(e){notify($t(String(e)))}addCleanup(await listen<string>('app-error',e=>{if(loading)startupError=e.payload;else notify(e.payload)}));addCleanup(await listen<IndexProgress>('index-progress',e=>{refreshGeneration++;if(refreshRunning)refreshPending=true;indexProgress=e.payload;roots=roots.map(r=>r.path===e.payload.path?{...r,status:'indexing'}:r)}));addCleanup(await subscribeDataChanges(()=>{void refresh().catch(e=>notify($t(String(e))))}));addCleanup(await listen('history-changed',()=>history().catch(e=>notify($t(String(e))))));addCleanup(await listen('settings-changed',async()=>{try{settings=await api<Settings>('get_settings');setLanguage(settings.language);if(settings.search_summary_enabled===false)await stopSummary()}catch(e){notify($t(String(e)))}}));addCleanup(await listen<ToolApproval>('tool-approval',e=>{if(e.payload.query_id===askJob&&e.payload.query_id!==cancellingAsk){taskDraft=null;toolApproval=e.payload}}));addCleanup(await listen<Progress>('query-progress',e=>{if(e.payload.id===summaryJob){if(e.payload.delta!==null)summaryText=e.payload.replace?e.payload.delta:summaryText+e.payload.delta;return;}if(e.payload.id===searchJob){searchStage=e.payload.stage;searchProgressCount=e.payload.count;if(e.payload.search){searchProgress=e.payload.search;if(e.payload.search.heartbeat)searchHeartbeatCount++;if(e.payload.search.elapsed_ms!=null)searchLiveElapsed=Math.max(searchLiveElapsed??0,e.payload.search.elapsed_ms);}return;}if(e.payload.id!==askJob||e.payload.id===cancellingAsk)return;askStage=e.payload.stage;askSearchCount=e.payload.count;if(e.payload.search){askSearchProgress=e.payload.search;if(e.payload.search.heartbeat)askHeartbeatCount++;}else if(e.payload.tool?.finished||e.payload.delta!==null){askSearchProgress=null;askHeartbeatCount=0;}if(pending&&e.payload.tool){
  const {call,finished}=e.payload.tool;
  if(finished){
   activeTools.delete(call.id);
   if(activeTools.size===1)askStage=activeTools.values().next().value!;
  }
  else{activeTools.set(call.id,e.payload.stage);askSearchProgress=null;askHeartbeatCount=0;}
  activeTools=activeTools;
  const calls=[...pending.tool_calls??[]];
  const index=calls.findIndex(t=>t.id===call.id);
  calls[index<0?calls.length:index]=call;
  pending={...pending,tool_calls:calls};
 }if(pending&&e.payload.evidence?.length)pending={...pending,evidence:[...pending.evidence,...e.payload.evidence]};if(pending&&e.payload.reasoning_delta)pending={...pending,reasoning:(pending.reasoning||'')+e.payload.reasoning_delta};if(pending&&e.payload.reasoning_block){const block=e.payload.reasoning_block;const blocks=[...(pending.reasoning_blocks||[])];const last=blocks.at(-1);if(last&&last.answer_offset===block.answer_offset&&last.tool_count===block.tool_count)blocks[blocks.length-1]={...last,content:last.content+block.content};else blocks.push(block);pending={...pending,reasoning_blocks:blocks};}if(pending&&e.payload.delta!==null)pending={...pending,answer:e.payload.replace?e.payload.delta:pending.answer+e.payload.delta,reasoning_blocks:e.payload.replace?pending.reasoning_blocks?.map(block=>({...block,answer_offset:Math.min(block.answer_offset,e.payload.delta!.length)})):pending.reasoning_blocks};}));await loadWorkspace();if(!web)await api('quick_search_main_ready');const saved=canManage?await api<Draft[]>('list_drafts'):[];if(saved.length){notify($t("有 {value0} 份未保存草稿",{value0:saved.length}),async()=>{editorMode='edit';draft=saved[0];dirty=true;selected=draftFolder(draft);EditorComponent=(await import('./components/RichEditor.svelte')).default;view='editor';closeNotice()})}}catch(e){startupError=String(e)}finally{if(active)loading=false}})();return()=>{active=false;appDisposed=true;cancelDocumentTrace();refreshGeneration++;clearTimeout(draftTimer);clearTimeout(noticeTimer);stopSearchElapsedTimer();cleanup.forEach(fn=>fn())}});
</script>
<svelte:window on:mousedown={sideButton} on:mouseup={sideButton} on:auxclick={sideButton} on:focus={()=>void checkShareClipboard()} bind:innerWidth={viewportWidth} on:keydown={keys} on:click={searchOutside} on:contextmenu|preventDefault/>
{#snippet previewHeader(doc:Document|Draft)}
 <div class="editor-head preview-head">
  <h2 title={readOnlyDoc?displayPath(doc.path):doc.name}>{doc.name}</h2>
  <div class="editor-save-actions">
   {#if readOnlyDoc}
    <Button.Root class="icon-button" title={mac?$t("在 Finder 中打开"):$t("在文件资源管理器中打开")} aria-label={mac?$t("在 Finder 中打开"):$t("在文件资源管理器中打开")} onclick={()=>api('reveal_path',{path:doc.path}).catch(e=>notify($t(String(e))))}>{@html icon('folder')}</Button.Root>
   {:else if canManage}<Button.Root class="outline small edit-document" disabled={!!loadingDocument} onclick={()=>{if(largeDoc)void editLarge();else void showEditor(()=>editorMode='edit-from-view')}}>{$t(doc.source_path?'编辑转换稿':'编辑')}</Button.Root>{/if}
   {#if settings&&canManage&&isMarkdown(doc.path)}
    <ReadingStyle width={previewWidth} onWidth={changePreviewWidth} size={settings.editor_size} onSize={changeReadingSize} onManage={()=>{settingsPage='appearance';settingsOpen=true}} onError={notify}/>
   {/if}
   <OpenOriginal path={indexedSourcePath(doc.path,doc.source_path)} onError={notify}/>
   <Button.Root class="icon-button" aria-label={$t('关闭')} title={$t(taskDocument===doc.path?'返回任务':documentFromConversation?'返回会话':documentFromSearch?'返回搜索':'返回文件夹')} onclick={returnToFiles}>{@html icon('close')}</Button.Root>
  </div>
 </div>
{/snippet}
<div class="desktop-window real-client" class:windows-client={!web&&!mac} class:narrow-layout={narrowLayout} class:compact-sidebar={collapsed&&!narrowLayout} class:search-workbench={workspacePage==='search'} data-sidebar-motion={sidebarMotion}>
 {#if narrowLayout&&!web}
  <div class="compact-window-bar" data-tauri-drag-region>{#if !mac}<DesktopWindowControls/>{/if}</div>
 {/if}
 <div class="shell" style:--sidebar-width={`${visibleSidebarWidth}px`}>
 {#if narrowLayout&&mobileSidebarOpen}<Button.Root type="button" class="mobile-sidebar-backdrop" tabindex={-1} aria-label={$t("收起侧边栏")} onclick={()=>toggleMobileSidebar(false)}/>{/if}
 <aside class="sidebar" id="workspace-sidebar" hidden={narrowLayout&&!mobileSidebarOpen}><div class="sidebar-titlebar" data-tauri-drag-region>{#if !mac&&!web&&!narrowLayout}<DesktopWindowControls/>{/if}<Button.Root bind:ref={sidebarToggle} class="icon-button" aria-label={!narrowLayout&&collapsed?$t("展开侧边栏"):$t("收起侧边栏")} title={!narrowLayout&&collapsed?$t("展开侧边栏"):$t("收起侧边栏")} aria-controls="workspace-sidebar" aria-expanded={narrowLayout?mobileSidebarOpen:!collapsed} onclick={toggleSidebar}>{@html icon('panel')}</Button.Root></div><div class="brand-row">{@html logo}<span class="brand">{'SAG Wiki'}</span></div>
 <div class="tree-heading"><Button.Root class="folder-management-link" onclick={()=>{if(narrowLayout)void toggleMobileSidebar(false);void libraryBrowse('').catch(e=>notify($t(String(e))));}}>{$t("文件夹管理")}</Button.Root><Button.Root class="icon-button" title={$t(web?"创建文件夹":"添加文件夹")} aria-label={$t(web?"创建文件夹":"添加文件夹")} disabled={web&&!webLibrary} onclick={add}>{@html icon('plus')}</Button.Root></div><div class="tree" use:rememberScroll={{key:'sag.sidebar.library.scroll',enabled:!loading&&(narrowLayout?mobileSidebarOpen:!collapsed)}}>
  {#each navigationRoots as folder (folder.path)}
   <div class="sidebar-branch">
    <Tree nodes={[folder]} {folderIcons} {expanded} cache={sidebarFolders} {removedPaths} {addingPaths} selected={view==='files'?selected:view==='editor'&&draft?indexedSourcePath(draft.path):view==='document'&&(readOnlyDoc??largeDoc)?indexedSourcePath((readOnlyDoc??largeDoc)!.path,(readOnlyDoc??largeDoc)!.source_path):''} onbrowse={(path)=>{if(narrowLayout)void toggleMobileSidebar(false);void browse(path,removedPaths.has(path)).catch(e=>notify($t(String(e))));}} ontoggle={(path)=>toggle(path).catch(e=>notify($t(String(e))))} onmenu={showMenu}/>
   </div>
  {/each}
  {#if !loading&&!roots.length}<div class="folder-empty-state"><p>{$t("添加文件夹后，即可对其中的文件提问和搜索。")}</p>{#if !web}<Button.Root class="outline" onclick={add}>{@html icon('plus')}<span>{$t("添加文件夹")}</span></Button.Root>{/if}</div>{/if}</div>
 <div class="index-status">{#if canManage&&!activeIndexCardHidden&&(roots.length||indexing||retryCycleActive)&&dismissedIndexResult!==indexResultSignature}<IndexStatusCard active={indexing||retryCycleActive} paused={indexPaused} retrying={retryCycleActive||rebuildingFailedIndexes} retryBusy={rebuildingFailedIndexes} retryTotal={retryDocuments.length||failedIndexFiles} task={indexProgress?indexParserTask:(indexTasks.find(task=>task.kind!=='enhancement')??indexTasks[0])} progress={indexProgress} failures={retryCycleActive?retryDocuments:failedIndexDocuments} failureCount={retryCycleActive?retryDocuments.length||failedIndexFiles:failedIndexFiles} {roots} {conversionStates} recentFiles={recentIndexedFiles} retryError={failedIndexRetryError} onPause={toggleIndexPause} onDismiss={()=>{if(indexing||indexPaused||retryCycleActive||rebuildingFailedIndexes)activeIndexCardHidden=true;else dismissedIndexResult=indexResultSignature}} onRetry={rebuildFailedIndexes} onHistory={()=>indexDetailsOpen=true}/>{/if}</div><div class="sidebar-bottom"><div class="sidebar-tools">{#if canManage}<Button.Root class="sidebar-settings" aria-label={$t("设置")} title={$t("设置")} onclick={()=>{settingsPage='general';settingsOpen=true}}>{@html icon('settings')}<span>{$t("设置")}</span></Button.Root><DoclingDownload/>{/if}{#if onWebSignOut}<Button.Root title={$t("退出网页")} aria-label={$t("退出网页")} onclick={async()=>{if(await protect())onWebSignOut?.()}}>{$t("退出")}</Button.Root>{/if}
 {#if settings&&!web}<UpdateNotification config={updateSettingsForLanguage(settings.updates,settings.language)} onBeforeInstall={()=>leave?Promise.resolve(false):protect()}/>{/if}
 <Button.Root class="sidebar-help" aria-label={$t("打开帮助文档")} title={$t("打开帮助文档")} onclick={()=>{void api('open_external_link',{url:`https://sag-wiki.zleap.com/${interfaceLocales[$language].docs}/docs`}).catch(e=>notify($t(String(e))));}}>{@html icon('help')}</Button.Root><Button.Root aria-label={$t("切换明暗主题")} onclick={()=>{if(settings&&!canManage){settings={...settings,theme:settings.theme==='dark'?'light':'dark'};return;}if(settings)saveSettings({...settings,theme:settings.theme==='dark'?'light':'dark'},'','').then(()=>notify($t('设置已保存'))).catch(e=>notify($t(String(e))))}}>{@html icon(settings?.theme==='dark'?'sun':'moon')}</Button.Root></div></div></aside>
 {#if !collapsed&&!narrowLayout}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="sidebar-resizer" role="separator" tabindex="0" aria-orientation="vertical" aria-label={$t("调整侧边栏宽度")} aria-controls="workspace-sidebar"
   aria-valuemin={minSidebarWidth} aria-valuemax={maxSidebarWidth} aria-valuenow={visibleSidebarWidth}
   on:pointerdown={startSidebarResize} on:dblclick={()=>saveSidebarWidth(defaultSidebarWidth)} on:keydown={sidebarResizeKey}></div>
 {/if}
 <main class="workspace" inert={narrowLayout&&mobileSidebarOpen}><div class="workspace-header" bind:this={workspaceHeader} data-tauri-drag-region>
 {#if narrowLayout}<Button.Root bind:ref={mobileSidebarToggle} type="button" class="icon-button mobile-sidebar-toggle" aria-label={$t("展开侧边栏")} aria-controls="workspace-sidebar" aria-expanded={mobileSidebarOpen} onclick={()=>toggleMobileSidebar(true)}>{@html icon('panel')}</Button.Root>{/if}
 {#if narrowLayout && ((view==='ask'&&(shownMessages.length||pending))||(view==='search'&&searched))}<span class="workspace-page-title">{$t(view==='ask'?'对话':'搜索')}</span>{/if}
 {#if view==='ask'&&(shownMessages.length||pending)}<Button.Root class="icon-button workspace-back chat-new" title={$t("返回会话列表")} aria-label={$t("返回会话列表")} disabled={askBusy||!!cancellingAsk} onclick={()=>newChat()}>{@html icon('back')}</Button.Root>{:else if view==='search'&&searched}<Button.Root class="icon-button workspace-back" title={$t("返回搜索")} aria-label={$t("返回搜索")} onclick={()=>resetSearch().catch(e=>notify($t(String(e))))}>{@html icon('back')}</Button.Root>{/if}
 <nav class="workspace-switch" class:has-indicator={!web} style:--tabs={visibleTabs.length} class:slide-indicator={slideWorkspaceTab} data-tab={activeTab} aria-label={$t("主要导航")}>
  {#if !web&&activeTab>=0}<span class="workspace-switch-indicator" aria-hidden="true" on:transitionend={()=>slideWorkspaceTab=false}></span>{/if}
  {#each visibleTabs as tab,i (tab.id)}
   <Button.Root class={`nav-item ${activeTab===i?'active':''}`} aria-label={$t(tab.label)} aria-current={activeTab===i?'page':undefined}
    title={tab.id==='search'?$t("搜索（⌘ / Ctrl + K）"):$t(tab.label)} onclick={(event:MouseEvent)=>navigate(tab.id,event.detail>0)}>
    {@html icon(tab.icon)}<span>{$t(tab.label)}</span>
   </Button.Root>
  {/each}
 </nav>
 {#if view==='ask'&&(shownMessages.length||pending)}
  <Button.Root type="button" class="outline new-chat-entry" title={$t('新会话')} aria-label={$t('新会话')} disabled={askBusy||!!cancellingAsk} onclick={()=>newChat(helpMode,true)}>
   {@html icon('plus')}<span>{$t('新会话')}</span>
  </Button.Root>
 {:else if !web}
  <div class="workspace-actions">
   <Button.Root type="button" class="outline data-sources-entry" title={$t("数据源")} aria-label={$t("数据源")} onclick={()=>{settingsPage='imports';settingsOpen=true}}>{@html icon('plug')}</Button.Root>
   <Button.Root type="button" class="outline web-clipper-entry" title={$t("网页剪藏")} aria-label={$t("网页剪藏")} onclick={()=>{settingsPage='clipper';settingsOpen=true}}>{@html icon('globe')}</Button.Root>
   <Button.Root type="button" class="outline cli-entry" title="CLI" aria-label="CLI" onclick={()=>{settingsPage='cli';settingsOpen=true}}>{@html icon('codeBlock')}</Button.Root>
  </div>
 {/if}
 </div>
 <div class="content" bind:this={workspaceContent}>
 {#if loadingDocument}<div class="document-loading" data-document-loading><span role="status">{$t('正在读取文件…')}</span><Button.Root type="button" onclick={nextDocumentReadRequest}>{$t('取消')}</Button.Root></div>{/if}
 {#if discoverSrc}
  {#key mountedLanguage+discoverAttempt}
   <iframe class="discover-frame" hidden={view!=='discover'} inert={!discoverReady} title={$t("发现")} src={discoverSrc} referrerpolicy="no-referrer" sandbox="allow-scripts allow-same-origin allow-downloads" use:syncDiscoverPreview={{records:localSharing,active:view==='discover'&&!settingsOpen}}></iframe>
  {/key}
  {#if view==='discover'&&!discoverReady}
   <div class="discover-loading">
    <span role="status">{$t('正在加载…')}</span>
    {#if discoverSlow}<Button.Root class="outline" onclick={()=>{discoverSlow=false;discoverAttempt++}}>{$t('重试')}</Button.Root>{/if}
   </div>
  {/if}
 {/if}
 {#if canManage&&!loading&&!startupError&&(workspacePage==='tasks'||taskEditing)}
  <ScheduledTasks {settings} onOpenSource={openNoteSource} bind:this={scheduledTasks} bind:editing={taskEditing} hidden={workspacePage!=='tasks'} {prices} model={settings?.answer?.model??''} models={settings?.answer?.models??[]} {roots} {webLibrary} cache={activeCache} resume={taskResume} onEdit={(path,state)=>{taskResume=state;void edit(path,[],'',undefined,'task')}} onAdd={add}/>
 {/if}
 {#if loading&&view!=='discover'}<div class="empty">{$t("正在打开本地知识库…")}</div>
 {:else if startupError}<div class="empty startup-error"><p>{$t(web?"无法连接网页服务":"无法连接本地 SAG 服务")}</p><p class="startup-error-detail">{$t(startupError)}</p>{#if !web}<p class="startup-error-hint">{$t("如果旧版本的 SAG 服务仍在运行，请先在终端执行 sag service stop，然后重试。")}</p>{/if}<Button.Root class="primary" disabled={retrying} onclick={retryStartup}>{$t("重试")}</Button.Root></div>
 {:else if workspacePage==='ask'}<div class="ask-layout"><section class="ask-content" class:ask-home={!shownMessages.length&&!pending} class:workspace-home={!shownMessages.length&&!pending} class:has-history={visibleConversations.length>0} use:rememberScroll={{key:helpMode?'sag.assistant.history.scroll':'sag.history.scroll',enabled:!loading&&!shownMessages.length&&!pending&&(!historyLoading||visibleConversations.length>0)}}>{#if !shownMessages.length&&!pending}<div class="welcome"><WelcomeMark glyph="chat" enabled={welcomeMotionEnabled} chooseMotion={chooseWelcomeMotion}/><h1>{helpMode?$t("SAG Wiki 助手"):roots.length?$t("向你的文件提问"):$t("你的文件，直接成为知识库。")}</h1>{#if helpMode}<p>{$t("只依据 SAG Wiki 使用文档回答。")}</p>{:else if roots.length}<p>{canDraftDocuments?$t("跨文件查找资料，也能直接创建和编辑文档。"):$t("跨文件查找信息，随时查看原文。")}</p>{:else if web}<p>{$t("先创建文件夹，再上传文件或文件夹。")}</p><Button.Root class="primary add-folder-cta" onclick={add}>{@html icon('plus')}{$t("创建文件夹")}</Button.Root>{/if}{#if !helpMode&&settings&&!answerReady&&web}<p class="setup-hint" role="status">{$t("请联系管理员配置问答模型。")}</p>{:else if !helpMode&&settings&&answerReady&&!jevReady}<p class="setup-hint" role="status">{#if web}{$t("请联系管理员配置决策模型。配置前仍可使用快速搜索。")}{:else}{$t("未配置 Jev 时只能使用本地快速检索；深入检索与多跳问答需要先配置。")}{#if canManage}<Button.Root class="settings-error-link" onclick={()=>{settingsPage="models";settingsOpen=true}}>{$t("前往设置")}</Button.Root>{/if}{/if}</p>{/if}</div>{:else}<div class="chat-log" bind:this={chatLog} use:followChat={[chatScrollKey,pending,renderedAnswers,toolApproval]}><div class="chat-messages">{#each displayedMessages as m,index}{@const rendered=renderedAnswers[answerKey(m)]}{@const outputs=savedFiles(m.tool_calls??[])}{@const receipts=completedTasks(m.tool_calls??[])}{@const events=answerEvents(m.tool_calls,m.reasoning_blocks)}<div class="user-turn">
 {#if editingMessage===index}<form class="message-editor" on:submit|preventDefault={()=>regenerate(index,editingText.trim())}>
 <Textarea aria-label={$t("编辑问题")} bind:ref={messageInput} bind:value={editingText} oncompositionstart={compositionStart} oncompositionend={compositionEnd} onkeyup={compositionKeyUp} onkeydown={(event:KeyboardEvent)=>{if(imeKey(event))return;if(event.key==='Escape'){editingMessage=null;event.preventDefault()}else if(event.key==='Enter'&&(event.metaKey||event.ctrlKey)){event.preventDefault();if(editingText.trim())void regenerate(index,editingText.trim())}}}/>
 {#if index<displayedMessages.length-1}<p class="message-edit-note">{$t("重新发送将替换此轮及后续 {value0} 轮问答，可在完成后撤销。",{value0:displayedMessages.length-index-1})}</p>{/if}
 <div class="message-editor-actions"><Button.Root type="button" class="outline" onclick={()=>editingMessage=null}>{$t("取消")}</Button.Root><Button.Root type="submit" class="primary" disabled={!editingText.trim()}>{$t("保存并发送")}</Button.Root></div>
 </form>{:else}
 {@const selection=questionQuote(m)}
 <div class="user-message">{#if selection}
  {@const file=indexedSourcePath(selection.path,files.find(item=>item.path===selection.path)?.source_path)}
  <blockquote class="question-quote"><button type="button" title={displayPath(file)} on:click={()=>edit(selection.path,selection.quote.split('\n').map(line=>line.trim()).filter(Boolean))}>{@html icon('file')}<span>{basename(file)}</span></button>{selection.quote}</blockquote>{selection.question}
 {:else}{m.question}{/if}</div><ChatImageGrid images={m.images??[]}/><div class="message-actions user-actions" aria-label={$t("问题操作")}>
 <Button.Root class="icon-button" title={$t("复制问题")} aria-label={$t("复制问题")} onclick={()=>copyMessage(m.question)}>{@html icon('copy')}</Button.Root>
 <Button.Root class="icon-button" title={$t("编辑问题")} aria-label={$t("编辑问题")} disabled={busy} onclick={()=>beginEdit(index)}>{@html icon('edit')}</Button.Root>
 <Button.Root class="icon-button" title={$t("删除此轮问答")} aria-label={$t("删除此轮问答")} disabled={busy||!conversation} onclick={()=>deleteMessage(index)}>{@html icon('delete')}</Button.Root>
 </div>{/if}</div><article class="answer"><AnswerProcess hasContent={!!(events.length||m.reasoning)} answering={!!m.answer.slice(events.at(-1)?.offset??0).trim()} running={m===pending&&askBusy} startedAt={m.created_at} elapsedMs={m.context?.elapsed_ms}>{#if m.reasoning&&!m.reasoning_blocks?.length}<Reasoning content={m.reasoning} running={m===pending&&busy&&!m.answer}/>{/if}{#each events as event,i(`${event.kind}:${event.index}`)}{@const html=rendered?.events[i]?.html??escaped(m.answer.slice(event.from,event.offset)).replace(/\n/g,'<br>')}{#if html}<div class="answer-text" role="presentation" on:click={(e)=>handleAnswerClick(e,m,rendered)} use:answerHtml={html}></div>{/if}{#if event.kind==='reasoning'}{@const block=m.reasoning_blocks![event.index]}<Reasoning content={block.content} running={event.index===m.reasoning_blocks!.length-1&&m===pending&&busy&&block.answer_offset===m.answer.length&&block.tool_count===(m.tool_calls?.length??0)}/>{:else if !joinsToolRun(m,events,i)}{@const run=toolRun(m,events,i)}<ToolGroup calls={run.map(j=>m.tool_calls![events[j].index])} states={run.map(j=>toolState(m,m.tool_calls![events[j].index],pending,activeTools,busy))}>{#each run as j(j)}{@const call=m.tool_calls![events[j].index]}<ToolCall {call} state={toolState(m,call,pending,activeTools,busy)} stage={m===pending&&activeTools.has(call.id)?(activeTools.size===1?searchStageText:activeTools.get(call.id)):''} detail={m===pending&&activeTools.size===1&&activeTools.has(call.id)?askToolDetail:''} scope={m.scope.length===0?$t("全部文件"):m.scope.map(basename).join('、')}/>{/each}</ToolGroup>{/if}{/each}{#if m===pending&&busy&&!toolApproval?.scheduled_task&&!activeTools.size&&!(stage==='思考中'&&(m.reasoning_blocks?.length?m.reasoning_blocks.at(-1)!.answer_offset===m.answer.length&&m.reasoning_blocks.at(-1)!.tool_count===(m.tool_calls?.length??0):m.reasoning))}<div class="answer-progress" role="status"><span class="progress-indicator" aria-hidden="true"></span><span>{$t(stage)}</span></div>{/if}</AnswerProcess>{#if m.context?.summary_error}<div class="answer-notice" role="status"><span class="answer-notice-mark" aria-hidden="true">!</span><div><p>{$t("本次未能生成上下文摘要，已只保留最近一轮对话和本轮记录继续回答；更早的 {value0} 轮内容本次未参考。",{value0:m.context.omitted_history})}</p><details class="answer-notice-reason"><summary>{$t("查看原因")}</summary><pre>{$t(m.context.summary_error)}</pre></details></div></div>{/if}<div class="answer-text" role="presentation" on:click={(e)=>handleAnswerClick(e,m,rendered)} use:answerHtml={rendered?.html??(answerRenderer?'':escaped(m.answer.slice(events.at(-1)?.offset??0)).replace(/\n/g,'<br>'))}></div>{#each outputs as output (output.path)}<SavedFile file={output} onOpen={path=>isImage(path)?void openNameMatch({path,name:basename(path),directory:false,symlink:false}):void edit(path)} onFolder={path=>void browse(dirname(path),true,path).catch(e=>notify($t(String(e))))}/>{/each}
 {#if m===pending&&toolApproval?.scheduled_task&&['create','update'].includes(toolApproval.arguments.action)}
  {#key toolApproval.id}
   <TaskApproval request={toolApproval.arguments} {settings} {roots} cache={activeCache} model={settings?.answer.model??''} scope={m.scope} bind:draft={taskDraft} sending={responding} answer={answerTask}/>
  {/key}
 {/if}
 {#each receipts as item}
  <div class="task-receipt">
   {@html icon('check')}<span>{item.name} · {$t(item.created?'已创建':'已修改')}</span>
   {#if !web&&visibleTabs.some(tab=>tab.id==='tasks')&&!taskEditing}
    <button on:click={()=>showTask(item.id)}>{$t('查看任务')}{@html icon('chevron')}</button>
   {/if}
  </div>
 {/each}
 {#if !outputs.length&&!receipts.length&&m.status==='complete'&&!m.error&&!m.answer.slice(events.at(-1)?.offset??0).trim()&&m!==pending}<div class="answer-empty" role="status"><span class="answer-empty-mark" aria-hidden="true">×</span><span>{$t("本轮没有正文。检索结果仍保留在上方的处理过程中。")}{#if conversation&&!busy} <Button.Root class="answer-empty-action" onclick={()=>retryMessage(index)}>{$t("重新生成回答")}</Button.Root>{/if}</span></div>{/if}{#if m.error}<p class="form-error">{$t(m.error)}{#if isModelKeyError(m.error,"请在设置中填写问答模型 API 密钥")||m.error.includes("Jev")}{#if canManage}<Button.Root class="settings-error-link" onclick={()=>{settingsPage="models";settingsOpen=true}}>{$t("前往设置")}</Button.Root>{/if}{/if}</p>{/if}{#if settings?.show_answer_sources!==false&&rendered?.sources.length}<div class="source-list">{#each rendered.sources as group}<Button.Root class="source-chip" onclick={()=>source=group.first}><small>{group.number}</small>{@html icon('file')}<span>{sourceName(group.first)}</span></Button.Root>{/each}</div>{/if}{#if rendered?.galleryFigures.length}<FigureGallery figures={rendered.galleryFigures} onOpenSource={index=>source=m.evidence[index]}/>{/if}{#if m.context||m.created_at!=null}<div class="answer-context-reveal"><p class="answer-context">{#if m.context}{$t("{value0} 输入 tokens{value1} · ",{value0:compactNumber(m.context.input_tokens??m.context.estimated_input),value1:m.context.input_tokens===null?$t("（估算）"):''})}{#if m.context.output_tokens===null}{$t("输出 tokens 未返回")}{:else}{$t("{value0} 输出 tokens",{value0:compactNumber(m.context.output_tokens)})}{/if}{#if m.status==='complete'&&m.context.output_tokens!=null}<ModelCost {prices} model={m.model} context={m.context}/>{/if}{#if m.context.elapsed_ms!=null}{$t(" · 耗时 {value0}",{value0:durationLabel(m.context.elapsed_ms)})}{/if}{#if m.context.output_tokens!==null&&m.context.generation_ms} · {compactNumber(m.context.output_tokens*1000/m.context.generation_ms)} tokens/s{/if}{#if m.context.omitted_sources}{$t(" · 已略去 {value0} 个片段以满足预算",{value0:compactNumber(m.context.omitted_sources)})}{/if}{#if m.context.summary_error&&m.context.omitted_history}{$t(" · 已略去 {value0} 轮较早对话（本次未生成摘要）",{value0:m.context.omitted_history})}{/if}{/if}{#if m.created_at!=null}{#if m.context}{' · '}{/if}<Timestamp value={m.created_at}/>{/if}</p></div>{/if}{#if !m.tool_calls?.length&&m.retrieval_question!==m.question}<details class="trace"><summary>{$t("检索问题")}</summary>{m.retrieval_question}</details>{/if}
 {#if m.answer||!busy}<div class="message-actions answer-actions" aria-label={$t("回答操作")}>
 <Button.Root class="icon-button" title={$t("复制回答")} aria-label={$t("复制回答")} disabled={!m.answer} onclick={()=>copyMessage(m.answer)}>{@html icon('copy')}</Button.Root>
 {#if !m.help}{#if m.note_path}<Button.Root class="icon-button note-saved" title={$t("已保存为笔记，点击打开")} aria-label={$t("打开笔记")} onclick={()=>openNote(m.note_path!)}>{@html icon('file')}</Button.Root>{:else}<Button.Root class="icon-button" title={$t("保存为笔记")} aria-label={$t("保存为笔记")} disabled={busy||!conversation||m.status!=='complete'||!m.answer.trim()} onclick={(event:MouseEvent)=>saveNote(index,event.altKey)}>{@html icon('download')}</Button.Root>{/if}{/if}
 <Button.Root class="icon-button" title={$t("重新生成回答")} aria-label={$t("重新生成回答")} disabled={busy} onclick={()=>retryMessage(index)}>{@html icon('refresh')}</Button.Root>
 <Button.Root class="icon-button" title={$t("删除此轮问答")} aria-label={$t("删除此轮问答")} disabled={busy||!conversation} onclick={()=>deleteMessage(index)}>{@html icon('delete')}</Button.Root>
 
 </div>{/if}</article>{/each}</div></div>{/if}
 <div class="composer-wrap">
 <FollowUpQueue items={queuedQuestions} running={askBusy||!!cancellingAsk} {pending} onEdit={editFollowUp} onSteer={steerFollowUp} onSend={sendFollowUp} onRemove={removeFollowUp}/>
 {#if mention}<Popover.Root open={true} onOpenChange={open=>{if(!open)closeMention()}}><Popover.Portal to=".real-client"><Popover.Content class="mention-picker" customAnchor={composer} collisionBoundary={workspaceContent} side={mentionSide} sideOffset={6} collisionPadding={8} align="start" trapFocus={false} onOpenAutoFocus={event=>event.preventDefault()} onCloseAutoFocus={event=>event.preventDefault()}>{#if skillPicker}
  <div class="mention-heading">{$t("技能")}</div>
  <div class="mention-options" role="listbox" aria-label={$t("技能")}>
   {#each matchingSkills as skill,i (skill.name)}
    <Button.Root type="button" role="option" aria-selected={i===mentionIndex} onmousedown={(event:MouseEvent)=>event.preventDefault()} onclick={()=>chooseSkill(i)}>{@html icon('file')}<span><strong>{skill.label}</strong><small>{skill.description}</small></span></Button.Root>
   {/each}
  </div>
 {:else}<div class="mention-heading">{$t("@ 引用文件")}</div>{#if !files.length}<div class="mention-empty" aria-live="polite">{@html icon('folder')}<strong>{$t('知识库还没有可引用的文件')}</strong><p>{$t('添加文件夹并完成索引后，就可以用 @ 选择要引用的文件。')}</p><Button.Root type="button" class="outline mention-add-folder" onclick={()=>{closeMention();add()}}>{@html icon('plus')}{$t('添加文件夹')}</Button.Root></div>{:else if !mentions.length}<div class="mention-empty" aria-live="polite">{@html icon('search')}<strong>{$t('没有匹配的文件')}</strong><p>{$t('试试其他文件名或路径关键词。')}</p></div>{:else}<div class="mention-options" role="listbox" aria-label={$t("引用文件")}>{#each mentions as f,i}<Button.Root role="option" aria-selected={i===mentionIndex} onmousedown={(event:MouseEvent)=>{event.preventDefault();(()=>reference(f.path))();}}>{@html icon('file')}<span><strong>{f.name}</strong><small>{displayPath(f.path)}</small></span></Button.Root>{/each}</div><div class="mention-help">{$t("↑ ↓ 选择 · Enter 引用 · Esc 关闭")}</div>{/if}{/if}</Popover.Content></Popover.Portal></Popover.Root>{/if}<form class="composer" bind:this={composer} use:mentionPlacement on:submit|preventDefault={submitAsk} on:dragover|preventDefault={()=>{}} on:drop|preventDefault={(event)=>{if(web&&!busy&&!helpMode)void addChatImageFiles([...event.dataTransfer?.files??[]])}}><input class="chat-image-input" type="file" accept="image/*" multiple bind:this={imageInput} on:change={(event)=>{const input=event.currentTarget as HTMLInputElement;const files=[...input.files??[]];input.value='';const generation=browserPickerDraft??photoDraftGeneration;browserPickerDraft=undefined;void addChatImageFiles(files,generation)}}/><div class="reference-chips">{#each composerFiles as path}<span class="reference-chip" title={path}>{@html icon('file')}<span>{basename(path)}</span><Button.Root type="button" aria-label={$t("移除引用 {value0}",{value0:basename(path)})} onclick={()=>removeReference(path)}>{@html icon('close')}</Button.Root></span>{/each}</div>{#if askImages.length||pendingPhotoUploads}<div class="chat-image-drafts" aria-label={$t('照片附件')}>{#each askImages as image (image.id)}<div class="chat-image-draft"><ChatImageGrid images={[image]}/><Button.Root type="button" class="icon-button chat-image-remove" aria-label={$t('移除照片')} title={$t('移除照片')} onclick={()=>askImages=askImages.filter(item=>item.id!==image.id)}>{@html icon('close')}</Button.Root></div>{/each}{#if pendingPhotoUploads}<span role="status">{$t('正在上传…')}</span>{/if}</div>{/if}<Textarea aria-label={helpMode?$t("询问 SAG Wiki 用法"):$t("向你的文件提问")} bind:ref={askInput} bind:value={ask} oninput={mentionUpdate} onpaste={pasteChatImages} onkeydown={askKey} onkeyup={compositionKeyUp} oncompositionstart={compositionStart} oncompositionend={compositionEnd} placeholder={toolApproval?.scheduled_task&&['create','update'].includes(toolApproval.arguments.action)?$t('输入修改要求…'):busy?$t("输入问题，按回车排队…"):helpMode?(helpSuggestion||$t("询问 SAG Wiki 用法…")):$t("向你的文件提问，输入 @ 引用文件…")}/><div class="composer-bottom"><div class="composer-options">{#if !helpMode}<Button.Root type="button" class="composer-attach" aria-label={$t('添加照片')} title={$t('添加照片')} disabled={busy||helpMode} onclick={pickChatImages}>{@html icon('image')}</Button.Root>{/if}{#if helpMode}<span class="scope-button help-scope">{@html icon('file')}<span>{$t("SAG Wiki 使用文档")}</span></span>{:else}<Button.Root class="scope-button" type="button" aria-haspopup="dialog" aria-expanded={scopeOpen} aria-label={chatFile?$t("选择查询范围"):undefined} title={chatFile?$t("选择查询范围"):undefined} onclick={scopeShow}>{@html icon(scope.length?'folder':'globe')}{#if !chatFile}<span>{scopeLabel}</span>{@html icon('down')}{/if}</Button.Root>{/if}</div><div class="composer-model-controls">{#if settings&&!web&&!answerReady}<Button.Root type="button" class="primary quick-setup-action" onclick={openQuickSetup}>{$t("快速配置")}</Button.Root>{:else if settings}<ContextUsage context={busy?pending?.context:conversation?.messages.at(-1)?.context} limit={settings.answer_context_tokens||modelCapability(settings.answer.model,settings.answer.url)?.context_window||0} loading={busy&&!pending?.context} compacting={askBusy&&!pending} onCompact={canCompact?()=>void compactChat():undefined}/><ReasoningControl model={settings.answer.model} models={settings.answer.models} onModelChange={model=>{if(settings)settings={...settings,answer:{...settings.answer,model}}}} endpoint={settings.answer.url} value={settings.model_profiles?.[settings.answer.model]?.reasoning_effort} disabled={busy} onChange={setReasoning} onCommit={saveReasoning}/>{/if}{#if busy&&(!ask.trim()||cancellingAsk)}<Button.Root type="button" class="send" aria-label={$t("停止生成")} onclick={()=>stop()}>{@html icon('stop')}</Button.Root>{:else}<Button.Root type="submit" class="send" aria-label={busy&&!toolApproval?.scheduled_task?$t("排队"):$t("发送问题")} disabled={pendingPhotoUploads>0||skillWithoutInput||!ask.trim()&&!helpSuggestion&&!askImages.length}>{@html icon('arrow')}</Button.Root>{/if}</div></div></form>{#if !shownMessages.length&&!pending}<div class="help-entry"><Button.Root type="button" class="outline" disabled={askBusy||!!cancellingAsk} onclick={()=>newChat(!helpMode)}>{@html icon(helpMode?'back':'help')}<span>{helpMode?$t("切回我的文件"):$t("SAG Wiki 助手")}</span>{#if !helpMode}{@html icon('chevron')}{/if}</Button.Root></div>{/if}</div>{#if !shownMessages.length&&!pending&&visibleConversations.length}
  {#key helpMode}
   <ConversationList conversations={visibleConversations} help={helpMode} more={historyMore} loading={historyLoading}
    onMore={()=>history(true).catch(e=>notify($t(String(e))))} activeId={conversation?.id} onOpen={chooseHistory}
    onMenu={chatMenu} onSearch={()=>historySearchOpen=true} onDelete={setChatsDeleted}/>
  {/key}
 {/if}</section></div>
 {:else if workspacePage==='search'}<section class="search-page" class:workspace-home={!searched} class:has-results={searched} aria-busy={busy}>{#if !searched}<div class="welcome search-welcome"><WelcomeMark glyph="search" enabled={welcomeMotionEnabled} chooseMotion={chooseWelcomeMotion}/><h1>{$t("搜索你的文件")}</h1>{#if searchMode!=='search_names'}<p>{$t("查找文件内容，随时查看原文。")}</p>{/if}</div>{/if}<div class="search-query-row"><form class="search-composer" class:compact={searched} on:submit|preventDefault={()=>run(searchMode)}><div class="search-entry"><Input aria-label={$t("搜索关键词")} bind:ref={searchInput} bind:value={search} onkeydown={searchKey} onkeyup={compositionKeyUp} oncompositionstart={compositionStart} oncompositionend={compositionEnd} placeholder={$t(searchMode==='search_names'?"输入文件或文件夹名称…":"输入关键词或问题，搜索你的文件…")}/></div><div class="search-composer-bottom"><Button.Root class="scope-button" type="button" aria-haspopup="dialog" aria-expanded={scopeOpen} onclick={scopeShow}>{@html icon(scope.length?'folder':'globe')}<span>{scopeLabel}</span>{@html icon('down')}</Button.Root><div class="search-composer-actions"><Select class="search-mode" label={$t("搜索模式")} value={searchMode} onValueChange={changeSearchMode} disabled={busy} items={[{value:"deep_search",label:jevReady?$t("深入"):$t("深入（需配置 Jev）")},{value:"search",label:$t("快速")},{value:"search_names",label:$t("按名称")}]}/>{#if busy}<Button.Root type="button" class="send" aria-label={$t("停止搜索")} onclick={()=>stop()}>{@html icon('stop')}</Button.Root>{:else}<Button.Root class="send" aria-label={$t("搜索文件")} disabled={!search.trim()}>{@html icon('arrow')}</Button.Root>{/if}</div></div></form></div>
 {#if !searched&&!quickSearchHintDismissed&&quickSearchConfiguration?.preferences?.enabled&&!quickSearchConfiguration.error}<p class="quick-search-hint"><kbd>{shortcutLabel(quickSearchConfiguration.preferences.shortcut)}</kbd><span>{$t("打开快捷搜索")}</span><Button.Root type="button" class="quick-search-hint-close" aria-label={$t('关闭快捷搜索提示')} onclick={()=>{quickSearchHintDismissed=true;localStorage.setItem('sag.quick-search-hint.dismissed','1')}}>{@html icon('close')}</Button.Root></p>{/if}
 {#if !searched&&searchHistory.length}<section class="search-history" aria-label={$t("最近搜索")}><div class="search-history-heading"><span>{$t("最近搜索")}</span><Button.Root class="icon-button" aria-label={$t("清空搜索历史")} title={$t("清空搜索历史")} onclick={clearSearchHistory}>{@html icon('delete')}</Button.Root></div><div class="search-history-items">{#each searchHistory as question}<Button.Root class="search-history-item" title={question} onclick={()=>{search=question;void run(searchMode)}}>{@html icon('search')}<span>{question}</span></Button.Root>{/each}</div></section>{/if}{#if searched}
 {#if searchJobKind==='search_names'}
  {#if searchError}<p class="form-error" role="alert">{searchError}</p>{/if}
  {#if busy&&!paging}<div class="search-loading" role="status"><strong>{searchStageText}</strong></div>
  {:else if searchStopped&&!searchPagination}<div class="search-empty"><h2>{$t("已停止搜索")}</h2></div>
  {:else if searchPagination}<NameSearchResults entries={nameMatches} total={searchPagination.total} {paging} bind:list={nameSearchList} onOpen={openNameMatch}/>{/if}
 {:else}
 {#if !(busy&&!paging&&searchJobKind==='deep_search')}
  <div class="search-options-row"><div class="search-summary"><span aria-live="polite">{searchStopped?$t("已停止搜索 · "):''}{busy&&!paging?$t("快速搜索中"):`${searchRanked?$t("深入搜索"):$t("快速搜索")} · ${$t(quickHits?"{value0} 个结果":"{value0} 个文件",{value0:searchPagination?.total??searchRows.length})}`}{#if searchElapsed!==null&&!(busy&&!paging)}{' · '}{searchElapsed<1000?`${searchElapsed} ms`:$t("{value0} 秒",{value0:(searchElapsed/1000).toFixed(1)})}{/if}</span></div><div class="search-options-actions">{#if showSummary}<Button.Root class="search-summary-toggle" aria-label={$t('搜索总结')} aria-pressed={summarySelected} onclick={toggleSearchSummary}>{@html icon('chat')}<span>{$t('搜索总结')}</span>{#if summaryBusy}<span class="summary-running" aria-hidden="true"></span>{/if}</Button.Root>{/if}</div></div>
 {/if}
 {#if searchError}<p class="form-error" role="alert">{$t(searchError)}{#if isModelKeyError(searchError,"请在设置中填写 Jev API 密钥")}{#if canManage}<Button.Root class="settings-error-link" onclick={()=>{settingsPage="jev";settingsOpen=true}}>{$t("前往设置")}</Button.Root>{/if}{/if}</p>{/if}{#if busy&&!paging}
 <div class="search-loading" role="status" class:deep-loading={searchJobKind==='deep_search'}>
  {#if searchJobKind==='deep_search'}
   <strong><span class="search-heartbeat-dot" class:pulsing={searchHeartbeatCount>0} aria-hidden="true"></span>{searchMeta.detail||searchStageText}</strong>
   <p class="search-loading-meta" aria-live="off">{searchMeta.summary}</p>
  {:else}
   <div class="search-skeleton" aria-hidden="true">{#each [0,1,2,3] as row}<span style={`--row:${row}`}></span>{/each}</div>
   <strong>{searchStageText}</strong>
  {/if}
 </div>
 {:else if searchRows.length}
 <div class="search-layout" class:is-paging={paging} class:reading={!!focus||!!focusedEntry||summarySelected} class:focus-mode={searchFocusMode} inert={paging} style={`--search-list-width:${searchListWidth}px`}>
  <section class="search-results-column" aria-label={$t(quickHits?"搜索结果":"相关文件")}><header class="search-results-heading"><strong>{$t(quickHits?"搜索结果":"相关文件")}</strong></header><div class="search-results" use:quietScroll bind:this={searchList} role="listbox" tabindex="0" aria-label={$t("搜索结果")} aria-activedescendant={searchRows[activeResult]?`search-result-${activeResult}`:undefined} on:keydown={resultKeys} on:focus={()=>resultsFocused=true} on:blur={()=>resultsFocused=false}>
   {#each searchRows as row,i (row.path)}{@const g=row.group}{@const entry=row.entry}{#if g}<SearchResultItem group={g} id={`search-result-${i}`} terms={searchTerms} {roots} selected={focus?.path===g.first.path} active={activeResult===i&&resultsFocused} focused={focus} cited={summaryCitations.get(g.first.path)??[]} expanded={passagesOpen&&focus?.path===g.first.path} onSelect={c=>{activeResult=i;closePassages(false);void focusResult(c,true)}} onToggle={()=>togglePassages(g.first.path)} onFocus={()=>activeResult=i}/>
   {:else if entry}
    <Button.Root type="button" class="quick-name-row" id={`search-result-${i}`} role="option" aria-selected={focusedEntry?.path===entry.path} data-active={activeResult===i&&resultsFocused} onfocus={()=>activeResult=i} onclick={()=>entry.directory?openNameMatch(entry):showResult(i)}>
     {@html icon(entry.directory?'folder':'file')}<span><strong title={entry.name}>{entry.name}</strong><small>{displayPath(dirname(entry.path))}</small></span>
    </Button.Root>
   {/if}{/each}
  </div></section>
  <!-- A focusable separator with a value is the ARIA splitter widget. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="search-resizer" role="separator" tabindex="0" aria-orientation="vertical" aria-label={$t("调整结果列表宽度")} aria-valuemin={260} aria-valuemax={520} aria-valuenow={searchListWidth} on:pointerdown={startResize} on:keydown={resizeKey}></div>
  <article class="search-preview" class:showing-summary={!focus&&!focusedEntry} class:search-finding={previewFindOpen}>
   {#if focus}
    <div class="search-preview-head">
     {#if showSummary}<Button.Root class="icon-button search-preview-back summary-only" aria-label={$t("返回搜索总结")} title={$t("返回搜索总结")} onclick={toggleSearchSummary}>{@html icon('back')}</Button.Root>{/if}
     <Button.Root class="icon-button search-preview-back list-only" aria-label={$t("返回结果列表")} title={$t("返回结果列表")} onclick={leaveSearchReader}>{@html icon('back')}</Button.Root>
     <div class="search-preview-title"><strong title={sourceName(focus)}>{sourceName(focus)}</strong><span class="source-path" title={displayPath(indexedSourcePath(focus.path,focus.source_path))}>{sourceFolder(focus.path,roots,focus.source_path)}</span></div>
     <div class="search-preview-actions">
      <div class="search-passage-nav" role="group" aria-label={$t('相关片段')}>
       <Button.Root class="search-passage-trigger" aria-expanded={passagesOpen} aria-controls="search-passage-picker" title={$t('选择相关片段')} onclick={()=>togglePassages(focus!.path)}>{@html icon('bulletList')}<span>{$t('相关片段')}</span><b>{passageIndex+1} / {focusedPassages.length}</b>{@html icon('down')}</Button.Root>
       <Button.Root class="icon-button search-passage-step search-passage-previous" aria-label={$t('上一个片段')} title={$t('上一个片段')} disabled={passageIndex<=0} onclick={()=>stepPassage(-1)}>{@html icon('chevron')}</Button.Root>
       <Button.Root class="icon-button search-passage-step search-passage-next" aria-label={$t('下一个片段')} title={$t('下一个片段')} disabled={passageIndex>=focusedPassages.length-1} onclick={()=>stepPassage(1)}>{@html icon('chevron')}</Button.Root>
      </div>
      <Button.Root class="icon-button search-find-trigger" aria-label={$t('在文档中查找')} title={$t('在文档中查找')} aria-expanded={previewFindOpen} onclick={()=>previewFindOpen?closePreviewFind():openPreviewFind()}>{@html icon('search')}</Button.Root>
      <Button.Root class="icon-button search-focus-toggle" aria-label={$t(searchFocusMode?'退出专注阅读':'进入专注阅读')} title={$t(searchFocusMode?'退出专注阅读':'进入专注阅读')} aria-pressed={searchFocusMode} onclick={()=>{closePassages(false);searchFocusMode=!searchFocusMode}}>{@html icon(searchFocusMode?'panel':'maximize')}</Button.Root>
      {#if !web}<Popover.Root><Popover.Trigger class="icon-button" aria-label={$t('文档操作')} title={$t('文档操作')}>{@html icon('more')}</Popover.Trigger><Popover.Portal><Popover.Content class="search-document-menu" side="bottom" align="end" sideOffset={8} collisionPadding={12}><p>{displayPath(indexedSourcePath(focus.path,focus.source_path))}</p><Button.Root onclick={()=>api('reveal_path',{path:indexedSourcePath(focus!.path,focus!.source_path)}).catch(e=>notify($t(String(e))))}>{$t('在文件夹中显示')}</Button.Root><Button.Root onclick={()=>edit(focus!.path,searchTerms)}>{$t('打开文档')}</Button.Root></Popover.Content></Popover.Portal></Popover.Root>{/if}
      <OpenOriginal path={indexedSourcePath(focus.path,focus.source_path)} onError={notify}/>
      <Button.Root class="search-open-document" onclick={()=>edit(focus!.path,searchTerms)}>{$t('打开文档')}</Button.Root>
     </div>
    </div>
    {#if previewFindOpen}<form class="search-find-bar" on:submit|preventDefault={applyPreviewFind}><label for="preview-find">{$t('正文查找')}</label><input id="preview-find" bind:this={previewFindInput} bind:value={previewFindDraft} placeholder={$t('输入词语，按 Enter 查找')}/><Button.Root type="submit">{$t('查找')}</Button.Root><Button.Root type="button" class="icon-button" aria-label={$t('关闭正文查找')} onclick={closePreviewFind}>{@html icon('close')}</Button.Root></form>{/if}
    {#if previewError}<p class="small muted search-preview-note" role="status">{previewError}</p>{/if}
    {#if previewLoading}<div class="search-preview-loading" role="status"><span class="search-skeleton" aria-hidden="true">{#each [0,1,2] as row}<span style={`--row:${row}`}></span>{/each}</span><span class="sr-only">{$t("正在读取文件…")}</span></div>{:else if previewDocument}
     {#key `${previewRequest}:${previewFindOpen}:${previewFindTerm}`}
      {#if isLargeMarkdown(previewDocument)&&LargeReader}<svelte:component this={LargeReader} doc={previewDocument} candidate={previewFindTerm?null:focus} deriveTerms={!previewFindOpen} terms={readerTerms} showNavigation={previewFindOpen} explicitFind={!!previewFindTerm} memoryKey={readerMemoryKey} restoreScroll={restorePreview} trace={previewTrace}/>
      {:else if isHtml(focus.path)}<HtmlDocument paragraphHighlight body={previewDocument.body} terms={readerTerms} initialMatch={previewFindTerm?0:previewInitialMatch} showNavigation={previewFindOpen} memoryKey={readerMemoryKey} restoreScroll={restorePreview}/>
      {:else if previewReader?.doc===previewDocument}<svelte:component this={previewReader.Reader} model={previewReader.model} terms={readerTerms} target={previewFindTerm?0:previewReader.target} path={displayPath(focus.path)} showNavigation={previewFindOpen} memoryKey={readerMemoryKey} restoreScroll={restorePreview}/>
      {:else}<HighlightedDocument html={preview} terms={readerTerms} path={displayPath(focus.path)} initialMatch={previewFindTerm?0:previewInitialMatch} showNavigation={previewFindOpen} memoryKey={readerMemoryKey} restoreScroll={restorePreview}/>{/if}
     {/key}
    {/if}
    {#if passagesOpen}{#key focus.path}<SearchPassagePicker candidates={focusedPassages} selectedId={focus.id} terms={searchTerms} onSelect={selectPassage} onClose={()=>closePassages()}/>{/key}{/if}
   {:else if focusedEntry}
    <div class="search-preview-head">
     <Button.Root class="icon-button search-preview-back list-only" aria-label={$t("返回结果列表")} title={$t("返回结果列表")} onclick={leaveSearchReader}>{@html icon('back')}</Button.Root>
     <div class="search-preview-title"><strong title={focusedEntry.name}>{focusedEntry.name}</strong><span class="source-path">{displayPath(focusedEntry.path)}</span></div>
     {#if focusedEntry.directory}<Button.Root class="outline small" onclick={()=>openNameMatch(focusedEntry!)}>{$t('打开')}</Button.Root>{:else}<OpenOriginal path={focusedEntry.path} onError={notify}/>{/if}
    </div>
    {#if !focusedEntry.directory}<NamedFilePreview entry={focusedEntry}/>{/if}
   {:else if summarySelected&&showSummary}
    <div class="search-summary-scroll" use:quietScroll><SearchSummary {prices} model={summaryModel} text={summaryText} rendered={renderedSummary} running={summaryBusy} error={summaryError} evidence={summaryEvidence} context={summaryContext} onSource={candidate=>{closePassages(false);void focusResult(candidate)}} onCopy={copyMessage} onBack={leaveSearchReader}/></div>
   {:else}<div class="search-preview-empty">{@html icon('file')}<p>{$t("选择左侧的结果查看原文。")}</p></div>{/if}
  </article>
 </div>
{:else if !busy}<div class="search-empty">{@html icon('search')}<h2>{searchStopped?$t("已停止搜索"):searchError?$t("搜索未完成"):$t("没有找到相关文件")}</h2><p>{searchStopped?$t("可以重新搜索，或调整范围。"):searchError?$t("可以重试搜索，或切换搜索模式。"):$t("换一个关键词，或调整查询范围。")}</p><Button.Root class="outline" onclick={scopeShow}>{$t("选择范围")}</Button.Root></div>{/if}{/if}
{#if searchPagination&&searchPagination.total>searchPagination.page_size}
 <div class="search-pagination-footer">
  <span class="search-page-range" aria-live="polite">{paging?$t("正在翻页…"):$t(searchRanked?"第 {value0}–{value1} 个，共 {value2} 个文件":"第 {value0}–{value1} 项，共 {value2} 项",{value0:(searchPagination.page-1)*searchPagination.page_size+1,value1:Math.min(searchPagination.page*searchPagination.page_size,searchPagination.total),value2:searchPagination.total})}</span>
  <Pagination.Root class="search-pagination" role="navigation" aria-label={$t("搜索结果分页")} count={searchPagination.total} perPage={searchPagination.page_size} bind:page={searchPage} onPageChange={changeSearchPage} siblingCount={1}>
   {#snippet children({pages})}
    <Pagination.PrevButton class="page-button" disabled={busy} aria-label={$t("上一页")}>{@html icon('back')}</Pagination.PrevButton>
    {#each pages as page (page.key)}
     {#if page.type==='ellipsis'}<span class="page-ellipsis" aria-hidden="true">…</span>
     {:else}<Pagination.Page class="page-button" {page} disabled={busy}>
      {#snippet child({props})}<button {...props} disabled={busy} aria-label={$t("前往第 {value0} 页",{value0:page.value})} aria-current={searchPage===page.value?'page':undefined}>{page.value}</button>{/snippet}
     </Pagination.Page>{/if}
    {/each}
    <Pagination.NextButton class="page-button page-next" disabled={busy} aria-label={$t("下一页")}>{@html icon('back')}</Pagination.NextButton>
   {/snippet}
  </Pagination.Root>
 </div>
{/if}
{/if}</section>
 {:else if workspacePage==='files'&&librarySessions[selected]}{#key selected}<LibraryWorkspace bind:this={libraryWorkspace} menuPath={menu?.entryPath} onmove={web?undefined:transferEntries} onaction={web?undefined:fileAction} cutPaths={fileClipboard?.cut?fileClipboard.entries.map(entry=>entry.path):[]} {removedPaths} {addingPaths} {loadFolderTimes} {newestFirst} {folderIcons} onManageSync={(sid,path)=>syncDialog={sid,path}} onManagePublication={discoverAvailable?managePublication:undefined} onBlankMenu={web?undefined:showBlankFileMenu} showIndexDetails={settings?.show_index_details??false} {conversionStates} {indexTasks} {indexPaused} scope={displayPath(selected)} folderTitle={selected===subscriptionPath?$t('订阅内容'):basename(selected)} ancestors={libraryAncestors} session={librarySessions[selected]} onModeChange={()=>librarySessions={...librarySessions}} entries={directoryEntries} {pasteRows} totalFiles={files.length} indexedFiles={folderFiles} notes={noteSummaries} {roots} onIndexDetails={()=>indexDetailsOpen=true} onPauseChange={indexPauseChanged} onImportLinks={!web&&selected?()=>linkImportFolder=selected:undefined} onReceiveShare={!web&&selected?receiveShare:undefined} oncreatefolder={!web&&selected?()=>folderPicker={initialTab:'folders',initialDirectory:selected}:undefined} oncreate={canManage&&(!web||roots.length)?()=>create():undefined} onadd={web?undefined:add} webFolder={web&&webLibrary?{path:selected,canUpload:!!selected&&inside(selected,webLibrary)}:undefined} bind:creatingWebFolder onWebFolderCreated={openCreatedFolder} onWebUploaded={()=>refresh().catch(error=>notify($t(String(error))))} reading={!!selected&&readingFolder===selected} revision={libraryRevision} onpreview={(entry,unindexed)=>namedPreview={...entry,unindexed}} onbrowse={libraryBrowse} onopen={(path,terms)=>edit(path,terms,selected)} onmenu={showMenu} onSettings={canManage?()=>{settingsPage='files';settingsOpen=true}:undefined}/>{/key}
 {/if}
 {#if draft||(view==='document'&&(readOnlyDoc||largeDoc))}
  <!-- Keep the editor mounted while switching between preview and editing. -->
  <Dialog.Root open={!!previewDoc} onOpenChange={open=>{if(!open)void returnToFiles()}}>
   <div class={previewDoc?'modal-backdrop':'document-inline'} transition:previewTransition|global={'overlay'}>
    <Dialog.Content forceMount aria-label={previewDoc?.name}
     onEscapeKeydown={event=>{if(workspaceContent.querySelector('.markdown-preview .reading-actions'))event.preventDefault()}}
     onOpenAutoFocus={event=>{event.preventDefault();workspaceContent.querySelector<HTMLElement>('.markdown-preview')?.focus({preventScroll:true})}}>
     {#snippet child({props})}
     <!-- Selection tools use viewport coordinates, so the dialog must not contain fixed positioning. -->
     <div {...(previewDoc?props:{})} data-preview-width={previewDoc&&isMarkdown(previewDoc.path)?previewWidth:undefined} style:contain={previewDoc?'style':undefined} class={previewDoc?'dialog-panel markdown-preview':'document-inline'} transition:previewTransition|global={'dialog'}>
     {#if view==='document'&&(readOnlyDoc||largeDoc)}
      {@const shown=readOnlyDoc??largeDoc!}
      <section class="readonly-document">
       {#if previewDoc}{@render previewHeader(shown)}{:else}
       <div class="editor-head"><Button.Root class="icon-button" title={$t(documentFromConversation?"返回会话":documentFromSearch?"返回搜索":"返回文件夹")} onclick={returnToFiles}>{@html icon('back')}</Button.Root><span>{shown.name}</span><span class="document-status">{#if isRtf(shown.path)}{$t("RTF 正文")} · {/if}{$t("只读")}</span><OpenOriginal path={indexedSourcePath(shown.path,shown.source_path)} onError={notify}/><Button.Root class="outline" onclick={()=>api('reveal_path',{path:shown.path}).catch(e=>notify($t(String(e))))}>{mac?$t("在 Finder 中打开"):$t("在文件资源管理器中打开")}</Button.Root></div><div class="source-path">{displayPath(shown.path)}</div>
       {/if}
       {#if largeDoc&&fileReader}<div class="large-reader-host">{#key largeDoc.source_path??largeDoc.path}<svelte:component this={fileReader} doc={largeDoc} path={largeDoc.path} candidate={largeDocCandidate} terms={documentSearchTerms} showFind memoryKey="file" restoreScroll trace={documentTrace}/>{/key}</div>{:else if isHtml(shown.path)}<HtmlDocument body={shown.body} terms={documentSearchTerms} initialMatch={documentInitialMatch}/>{:else}<HighlightedDocument html={readonlyHtml(shown.path,shown.body)} terms={documentSearchTerms} initialMatch={documentInitialMatch}/>{/if}{#key shown.path}{#if canManage&&!isHtml(shown.path)}<ReadingActions doc={shown} onAsk={askDocument} onOpen={openNote} onError={notify}/>{/if}<DocumentQuestion name={shown.name} onAsk={askDocument}/>{/key}</section>
     {:else if draft}
      <section class="editor wysiwyg-editor" hidden={view!=='editor'} style:--document-question-bottom={editorViewing?'22px':undefined}>
       {#if editorViewing}{@render previewHeader(draft)}{:else}
       <div class="editor-head"><div class="editor-location"><Button.Root class="icon-button" title={$t(taskDocument===draft.path?'返回任务':documentFromConversation?"返回会话":documentFromSearch?"返回搜索":"返回文件夹")} onclick={returnToFiles}>{@html icon('back')}</Button.Root>{#if selected}<Popover.Root><Popover.Trigger type="button" class="scope-info" title={displayPath(selected)} aria-label={$t("文件夹路径")}>{@html icon('folder')}<span>{selected===subscriptionPath?$t('订阅内容'):basename(selected)}</span></Popover.Trigger><Popover.Portal><Popover.Content class="document-folder-path" aria-label={$t("文件夹路径")} side="bottom" align="start" sideOffset={8} collisionPadding={12}>{displayPath(selected)}</Popover.Content></Popover.Portal></Popover.Root>{/if}</div><div class="document-name-wrap"><Input class="document-name" aria-label={$t("文件名")} title={draft.name} bind:value={draft.name} readonly={!draft.is_new} oninput={()=>dirty=true}/></div><div class="editor-save-actions">{#if draft.source_path}<OpenOriginal path={draft.source_path} onError={notify}/>{/if}{#if canManage}<span class="document-status">{dirty?$t("未保存"):draft.is_new?'':$t("已保存")}</span><Button.Root class="primary small" disabled={saving} onclick={save}>{$t("保存")}</Button.Root>{/if}</div></div>
       {/if}
       {#if noteDetail&&noteDetail.summary.path===draft.path}<NoteStatus bind:this={noteStatus} note={noteDetail} checking={noteChecking} onRecheck={recheckNote} onOpenSource={openNoteSource} onReask={noteDetail.summary.question?reaskNote:undefined}/>{/if}{#if EditorComponent}
       <!-- Reload original HTML on Edit so serializing a preview cannot flatten merged cells. -->
       {@const tablePreview=editorViewing&&draft.source_path&&/<table(?:\s|>)/i.test(draft.body)}
       {#key tablePreview?'table-preview:'+draft.path:(draft.source_path??draft.path)}<svelte:component this={EditorComponent} converted={!!draft.source_path} editable={!editorViewing} {files} {recentDocuments} onReference={rememberDocument} noteSources={noteDetail?.summary.path===draft.path?noteDetail.sources:[]} onCitation={(status:NoteSourceStatus)=>openReference(status)} body={draft.body} path={draft.path} searchTerms={documentSearchTerms} initialMatch={documentInitialMatch} performanceTrace={documentTrace} onChange={changed}/>{/key}{/if}{#key draft.path}{#if canManage&&editorViewing&&view==='editor'&&EditorComponent}<ReadingActions doc={draft} onAsk={askDocument} onOpen={openNote} onError={notify}/>{/if}<DocumentQuestion name={draft.name} onAsk={askDocument}/>{/key}{#if !editorViewing}<div class="editor-footer">{draft.is_new?$t("保存后才创建文件并加入知识库。"):$t("修改后点击保存。")}</div>{/if}</section>
     {/if}
     </div>
     {/snippet}
    </Dialog.Content>
   </div>
  </Dialog.Root>
 {/if}
 {#if error&&view!=='search'&&view!=='discover'&&!answerHasError}<p class="form-error">{$t(error)}</p>{/if}
 </div></main></div></div>
{#if menu}<ActionMenu {menu} onClose={()=>menu=null}/>{/if}
{#if confirmMove}
 <Modal label={$t('移出同步文件夹')} onClose={()=>endMove(false)}>
  <div class="dialog-head"><h2>{$t('移出同步文件夹')}</h2></div>
  <div class="dialog-body"><p>{$t('移出后，可写文件夹中的原文件将在其他设备上同步删除。移入另一个同步文件夹时，文件会分享给那里的成员。')}</p></div>
  <div class="dialog-footer">
   <Button.Root type="button" data-autofocus onclick={()=>endMove(false)}>{$t('取消')}</Button.Root>
   <Button.Root type="button" class="primary" onclick={()=>endMove(true)}>{$t('确认移动')}</Button.Root>
  </div>
 </Modal>
{/if}
{#if removal?.action}
 {@const clearing=removal.action==='clear_folder'}
 {@const label=$t(clearing?'清空文件夹':!web?'删除文件':removal.file?'删除原文件':'删除文件夹')}
 <Modal {label} onClose={()=>{if(!removing)removal=null}}>
  <div class="dialog-head"><h2>{label}</h2></div>
  <div class="dialog-body">
   {#if removingRoots.length}<p>{$t('本机同步将暂停，其他设备上的文件会保留。')}</p>
   {:else if sharedDeletion}<p>{$t('删除操作会同步到其他设备。')}</p>{/if}
   <strong>{basename(removal.path)}</strong>
   <p class="small muted" style="overflow-wrap:anywhere">{displayPath(removal.path)}</p>
   <p>{$t(web?(clearing?'将永久删除其中的所有文件和子文件夹，保留当前文件夹。此操作无法撤销。':removal.file?'将永久删除原文件及其索引。此操作无法撤销。':'将永久删除此文件夹及其中的所有文件和子文件夹。此操作无法撤销。'):removal.file?'将原文件移入系统回收站，并移除索引。':'将整个文件夹及其内容移入系统回收站，并移除索引。')}</p>
   {#if removeError}<p class="form-error" role="alert">{removeError}</p>{/if}
  </div>
  <div class="dialog-footer">
   <Button.Root type="button" data-autofocus disabled={removing} onclick={()=>removal=null}>{$t('取消')}</Button.Root>
   <Button.Root type="button" class={web?'primary':'trash-confirm'} disabled={removing} onclick={()=>confirmRemoval(true)}>{$t(web?(removing?'正在删除…':'永久删除'):'删除文件')}</Button.Root>
  </div>
 </Modal>
{:else if removal}
 {@const label=$t(removal.file?'从知识库移除':'移除文件夹')}
 {@const canTrash=!web}
 <Modal {label} class={canTrash?'folder-removal-dialog':''} onClose={()=>{if(!removing)removal=null}}>
  <div class="dialog-head"><h2>{label}</h2></div>
  <div class="dialog-body">
   <p>{$t('确定移除「{value0}」及其索引吗？',{value0:basename(removal.path)})}</p>
   <p class="small muted" style="overflow-wrap:anywhere">{displayPath(removal.path)}</p>
   {#if removingRoots.length}
    <label style="display:flex;align-items:center;gap:8px"><input type="checkbox" checked={!!removal.pause} on:change={e=>{if(removal)removal.pause=e.currentTarget.checked}}/>{$t('移除时同时暂停本机同步')}</label>
   {:else if sharedDeletion}<p>{$t('选择「同时删除文件」会在其他设备上同步删除。')}</p>{/if}
   <p>{$t(removal.file?(web?'原文件会保留，可以在文件设置中恢复。':'「确认移除」保留原文件。「同时删除文件」将原文件移入回收站。'):'确认移除会保留原文件。同时删除文件会将整个文件夹移入系统废纸篓或回收站。')}</p>
   {#if removeError}<p class="form-error" role="alert">{removeError}</p>{/if}
  </div>
  <div class="dialog-footer">
   {#if canTrash}<Button.Root type="button" class="trash-folder" disabled={removing} onclick={()=>confirmRemoval(true)}>{$t('同时删除文件')}</Button.Root>{/if}
   <Button.Root type="button" data-autofocus aria-label={$t(removal.file?'取消':'取消移除文件夹')} disabled={removing} onclick={()=>removal=null}>{$t('取消')}</Button.Root>
   <Button.Root type="button" class="primary" aria-label={removal.file?undefined:$t('确认移除文件夹')} disabled={removing} onclick={()=>confirmRemoval()}>{$t('确认移除')}</Button.Root>
  </div>
 </Modal>
{/if}
{#if scopeOpen}<Modal label={$t("选择查询范围")} class="scope-dialog" onClose={()=>scopeOpen=false}><div class="dialog-head"><h2>{$t("选择查询范围")}</h2><Button.Root class="icon-button" aria-label={$t("关闭")} onclick={()=>scopeOpen=false}>{@html icon('close')}</Button.Root></div><div class="dialog-body"><p>{$t("选中的文件夹包含全部子文件夹。")}</p><Button.Root class="scope-all" aria-pressed={!scopeDraft.length} onclick={()=>scopeDraft=[]}>{@html icon('globe')}<span>{$t("全部文件")}</span>{#if !scopeDraft.length}{@html icon('check')}{/if}</Button.Root><div class="scope-tree"><Tree nodes={navigationRoots} {folderIcons} expanded={scopeExpanded} cache={pickerCache} mode="scope" checked={scopeDraft} ontoggle={(path)=>toggle(path,true).catch(e=>notify($t(String(e))))} oncheck={scopeCheck}/></div></div><div class="dialog-footer"><Button.Root onclick={()=>scopeOpen=false}>{$t("取消")}</Button.Root><Button.Root class="primary" onclick={applyScope}>{$t("应用")}</Button.Root></div></Modal>{/if}
{#if indexDetailsOpen}<IndexDetails {roots} onClose={()=>indexDetailsOpen=false} onPauseChange={indexPauseChanged}/>{/if}
{#if canManage&&settingsOpen&&settings}<SettingsPanel onSyncJoined={joinedSync} {discoverAvailable} {tabPreferences} onShareReceived={path=>{void sharedReceived(path).catch(e=>notify($t(String(e))))}} onChatImported={refresh} onOpenImportedFolder={openLibraryFolder} {narrowLayout} onBeforeUpdate={protect} onIndexHistory={()=>indexDetailsOpen=true} onDataCleared={clearAllDataState} onFoldersRemoved={clearFoldersState} onConversationsCleared={clearConversationState} value={settings} initial={settingsPage} onClose={()=>settingsOpen=false} onSave={saveSettings} {figureDisplay} {previewWidth} onSaved={(mode,tabs,width)=>{if(width!==previewWidth)changePreviewWidth(width);saveFigureDisplay(mode);applyTabs(tabs);notify($t("设置已保存"))}} onShowGuide={()=>{settingsOpen=false;onboardingOpen=true}}>
 {#snippet sites()}
  <SettingsSiteList title={$t('我创建的')} empty={$t('还没有创建网站')} action={$t('管理')}
   sites={localSharing.published.map(site=>({...settingsSite(site),awaitingSync:site.awaitingSync,sync:()=>syncPublicationNow(site.id),open:()=>managePublication(site.path)}))}
   onDelete={id=>deleteExpired('published',id)}/>
  <SettingsSiteList title={$t('我订阅的')} empty={$t('还没有订阅网站')} action={$t('取消订阅')}
   sites={localSharing.subscribed.map(site=>({...settingsSite(site),sync:()=>syncSubscriptionNow(site),open:()=>changeSubscription(site,false)}))}
   onCopy={copySubscriptionLink} onDelete={id=>deleteExpired('subscribed',id)}/>
 {/snippet}
</SettingsPanel>{/if}
{#if renameId}<Modal label={$t("重命名问答")} onClose={()=>renameId=''}><form on:submit|preventDefault={rename}><div class="dialog-head"><h2>{$t("重命名问答")}</h2></div><div class="dialog-body"><Input data-autofocus aria-label={$t("问答名称")} bind:value={renameTitle} required/>{#if renameError}<p class="form-error" role="alert">{renameError}</p>{/if}</div><div class="dialog-footer"><Button.Root type="button" onclick={()=>renameId=''}>{$t("取消")}</Button.Root><Button.Root class="primary" disabled={renaming||!renameTitle.trim()}>{$t("保存")}</Button.Root></div></form></Modal>{/if}
{#if leave&&!saving}<Modal label={$t("保存文档")} onClose={()=>{void leaveChoice('cancel')}}><div class="dialog-head"><h2>{$t("保存文档？")}</h2></div><div class="dialog-body"><p>{$t("「{value0}」还有未保存内容。",{value0:draft?.name})}</p></div><div class="dialog-footer"><Button.Root onclick={()=>leaveChoice('cancel')}>{$t("取消")}</Button.Root><Button.Root onclick={()=>leaveChoice('discard')}>{$t("不保存")}</Button.Root><Button.Root class="primary" onclick={()=>leaveChoice('save')}>{$t("保存")}</Button.Root></div></Modal>{/if}
{#if namedPreview}
 <Modal label={namedPreview.name} class="named-preview-dialog" onClose={()=>namedPreview=null}>
  <div class="dialog-head">
   <h2 title={namedPreview.name}>{namedPreview.name}</h2>
   <OpenOriginal path={namedPreview.path} onError={notify}/>
   <Button.Root class="icon-button" aria-label={$t('关闭')} onclick={()=>namedPreview=null}>{@html icon('close')}</Button.Root>
  </div>
  <NamedFilePreview entry={namedPreview} unindexed={namedPreview.unindexed} onConverted={namedPreview.unindexed===false?()=>{const path=namedPreview!.path;namedPreview=null;void libraryBrowse(path)}:undefined}/>
 </Modal>
{/if}
{#if source}<Modal label={$t("引用原文")} drawer onClose={()=>source=null}><div class="context-top"><span class="citation-mark" aria-hidden="true">{@html icon('file')}</span><div class="citation-heading"><span class="citation-title" title={source.title}>{citationName(source)}</span><span class="source-path" title={isHelpDocument(source.path)?source.heading:source.path} dir="rtl"><bdi dir="ltr">{isHelpDocument(source.path)?(source.heading||$t("SAG Wiki 使用文档")):source.path}</bdi></span></div><OpenOriginal path={indexedSourcePath(source.path,source.source_path)} onError={notify}/><Button.Root class="icon-button citation-close" aria-label={$t("关闭引用")} onclick={()=>source=null}>{@html icon('close')}</Button.Root></div><CitationDocument {source} onOpen={terms=>edit(source!.path,terms,'',source!)}/></Modal>{/if}
<svelte:document on:visibilitychange={scheduleNotice} on:click={externalLinkClick}/>
{#if toast}<div id="notice" role="status" style:display="flex" on:mouseenter={()=>clearTimeout(noticeTimer)} on:mouseleave={scheduleNotice} on:focusin={()=>clearTimeout(noticeTimer)} on:focusout={()=>queueMicrotask(scheduleNotice)}><span>{$t(toast)}</span>{#if undo}<Button.Root onclick={()=>undo?.()}>{$t("恢复")}</Button.Root>{/if}<Button.Root aria-label={$t("关闭提示")} onclick={closeNotice}>{@html icon('close')}</Button.Root></div>{/if}

{#if retryIndex!==null}<Modal label={$t("重新生成回答")} onClose={()=>retryIndex=null}><form on:submit|preventDefault={()=>regenerate(retryIndex!,displayedMessages[retryIndex!].question)}><div class="dialog-head"><h2>{$t("重新生成回答")}</h2></div><div class="dialog-body"><p>{$t("此轮及后续 {value0} 轮问答将被替换。完成后可以撤销，恢复原问答。",{value0:displayedMessages.length-retryIndex-1})}</p></div><div class="dialog-actions"><Button.Root type="button" class="outline" onclick={()=>retryIndex=null}>{$t("取消")}</Button.Root><Button.Root type="submit" class="primary">{$t("重新生成")}</Button.Root></div></form></Modal>{/if}

{#if toolApproval?.scheduled_task}
 {#if toolApproval.arguments.action==='run'||toolApproval.arguments.action==='delete'}
  <TaskApproval request={toolApproval.arguments} {settings} {roots} cache={activeCache} scope={pending?.scope??[]} model={settings?.answer.model??''} answer={answerTask}/>
 {/if}
{:else if toolApproval}
 <Modal label={$t("确认 MCP 工具调用")} onClose={()=>answerApproval(false)}>
  <div class="dialog-head"><h2>{$t("确认工具调用")}</h2></div>
  <div class="dialog-body">
   <p><strong>{toolApproval.server_name}</strong> · {toolApproval.tool_name}</p>
   <pre class="tool-approval-arguments">{JSON.stringify(toolApproval.arguments,null,2)}</pre>
   <p class="small muted">{web?$t("只有允许后才会执行本次调用。"):$t("选择「始终允许」后，所有模型调用此服务的已启用工具时都无需确认。")}</p>
  </div>
  <div class="dialog-footer tool-approval-actions">
   <Button.Root onclick={()=>answerApproval(false)}>{$t("拒绝")}</Button.Root>
   {#if !web}<Button.Root class="outline" onclick={()=>answerApproval('always')}>{$t("始终允许")}</Button.Root>{/if}
   <Button.Root class="primary" onclick={()=>answerApproval(true)}>{$t("允许本次")}</Button.Root>
  </div>
 </Modal>
{/if}

{#if historySearchOpen}<HistorySearch conversations={visibleConversations} help={helpMode} onClose={()=>historySearchOpen=false} onSelect={async c=>{await chooseHistory(c);if(conversation?.id===c.id)historySearchOpen=false}}/>{/if}
{#if onboardingOpen}<Onboarding onClose={closeOnboarding} onQuickSetup={!web&&!answerReady?()=>{closeOnboarding();openQuickSetup()}:undefined}/>{/if}
{#if quickSetupOpen&&settings&&!web}<QuickSetup {settings} onSave={saveSettings} onSaved={()=>notify($t('快速配置已完成'))} onClose={()=>quickSetupOpen=false} onManual={()=>{quickSetupOpen=false;settingsPage='models';settingsOpen=true}}/>{/if}

{#if properties}<FileProperties entry={properties} onClose={()=>properties=null}/>{/if}
{#if linkImportFolder}<LinkImport folder={linkImportFolder} onClose={()=>linkImportFolder=''} onSaved={()=>refresh().catch(error=>notify($t(String(error))))}/>{/if}
{#if renamePath}<NewFolder {renamePath} file={renameFile} parent={dirname(renamePath)} onClose={()=>renamePath=''} onCreated={renamedEntry}/>{/if}
{#if saveNoteFor&&conversation&&displayedMessages[saveNoteFor.index]}<SaveNoteDialog message={displayedMessages[saveNoteFor.index]} conversationId={conversation.id} messageIndex={saveNoteFor.index} {roots} cache={activeCache} defaultFolder={settings?.notes?.folder} onClose={()=>saveNoteFor=null} onAddFolder={()=>{saveNoteFor=null;add()}} onSaved={(note,context)=>{saveNoteFor=null;noteSaved(context.conversationId,context.messageIndex,note);}}/>{/if}

{#if chooseSaveFolder&&!folderPicker&&draft}<Modal label={$t("保存文档")} class="new-document-dialog" onClose={()=>finishSaveFolder(null)}>
 <form class="save-document-form" on:submit|preventDefault={()=>finishSaveFolder(newDocumentFolder)}>
  <div class="dialog-head"><h2>{$t("保存文档")}</h2><Button.Root type="button" class="icon-button" aria-label={$t("关闭")} onclick={()=>finishSaveFolder(null)}>{@html icon('close')}</Button.Root></div>
  <div class="dialog-body">
   {#if saveNameNeeded}<label class="save-document-name"><span>{$t("文件名")}</span><Input data-autofocus aria-label={$t("文件名")} bind:value={draft.name} required onfocus={event=>event.currentTarget.select()} oninput={()=>{dirty=true;saveFolderError='';}}/></label>{/if}
   {#if draftFolder(draft)}<p class="save-document-location"><span>{$t("保存位置")}</span><strong>{basename(newDocumentFolder)}</strong></p>
   {:else if roots.length}<p>{$t("选择文档的保存文件夹。")}</p><div class="save-folder-tree" role="group" aria-label={$t("保存位置")}><Tree nodes={navigationRoots} {folderIcons} expanded={saveFolderExpanded} cache={pickerCache} mode="folder" selected={newDocumentFolder} onbrowse={path=>newDocumentFolder=path} ontoggle={toggleSaveFolder}/></div>
   {:else}<p>{$t("请先添加一个文件夹，再保存文档。")}</p><Button.Root type="button" class="outline" onclick={add}>{@html icon('plus')}{$t("添加文件夹")}</Button.Root>{/if}
   {#if saveFolderError}<p class="form-error" role="alert">{saveFolderError}</p>{/if}
  </div>
  <div class="dialog-footer"><Button.Root type="button" onclick={()=>finishSaveFolder(null)}>{$t("取消")}</Button.Root><Button.Root type="submit" class="primary" disabled={!newDocumentFolder||!draft.name.trim()}>{$t("保存")}</Button.Root></div>
 </form>
</Modal>{/if}
{#if syncHistory}<FolderSyncHistory {...syncHistory} onClose={()=>syncHistory=null}/>{/if}
{#if syncDialog}<FolderSyncDialog {...syncDialog} onClose={()=>syncDialog=null}/>{/if}
{#if folderPicker}<FolderPicker {...folderPicker} onJoined={joinedSync} onCreated={createdDirectory} onShareReceived={path=>{void sharedReceived(path).catch(e=>notify($t(String(e))))}} defaults={{file_types:{markdown:true,text:true,code:false,config:false,...settings?.file_types},convert_other_formats:settings?.convert_other_formats??false,conversion_formats:settings?.conversion_formats}} roots={roots.map(root=>root.path)} onClose={()=>folderPicker=null} onAdd={addFolders} onImported={refresh} onOpenImportedFolder={openLibraryFolder} onDestinationChange={folder=>{if(settings)settings={...settings,chat_import_folder:folder}}}/>{/if}

{#if folderIndexPath}<FolderIndexSettings path={folderIndexPath} onClose={()=>folderIndexPath=''} onSaved={rebuild=>{void refresh().catch(e=>notify($t(String(e))));notify($t(rebuild?'正在重新索引当前文件夹':'索引设置已保存，正在更新索引'))}}/>{/if}


<style>
 :global(.named-preview-dialog){display:flex;flex-direction:column}
 :global(.named-preview-dialog .dialog-head){flex-shrink:0}
 :global(.named-preview-dialog .open-original){margin-left:auto;margin-right:6px}
 .document-inline{display:contents}
 :global(:root:active-view-transition) :is(.markdown-preview,.document-inline>.wysiwyg-editor:not([hidden])){view-transition-name:document-editor;background:var(--color-paper)}
 :global(::view-transition-group(document-editor)){animation-duration:220ms;animation-timing-function:cubic-bezier(.22,.72,.16,1)}
 :global(::view-transition-old(document-editor)),:global(::view-transition-new(document-editor)){height:100%;animation-duration:180ms}
 .dialog-panel.markdown-preview,:global(.dialog-panel.named-preview-dialog){width:min(960px,94vw);height:min(920px,85dvh);overflow:hidden;outline:none}
 .markdown-preview[data-preview-width=narrow]{width:min(760px,78vw)}
 .markdown-preview[data-preview-width=wide]{width:min(1200px,calc(100vw - 24px))}
 .markdown-preview[data-preview-width=wide] :global(.rich-document-sheet #rich-editor){max-width:1040px}
 .markdown-preview .readonly-document{position:relative;--document-question-bottom:22px}
 .markdown-preview .editor-head.preview-head{display:flex;align-items:center;justify-content:space-between;padding:16px 20px 16px 24px;flex:none}
 .preview-head h2{margin:0;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:18px;font-weight:600}
 .preview-head .editor-save-actions{flex:none;gap:6px}
 @media(max-width:600px){.markdown-preview .editor-head.preview-head{padding:10px 12px}.preview-head h2{font-size:15px}}
 :global(.named-preview-dialog .dialog-head h2){min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 :global(.quick-name-row){width:100%;display:flex;align-items:center;gap:10px;padding:10px 12px;margin-bottom:2px;border:0;border-radius:8px;background:transparent;text-align:left;color:var(--color-ink)}
 :global(.quick-name-row:hover),:global(.quick-name-row[aria-selected=true]){background:var(--color-hover)}
 :global(.quick-name-row[data-active=true]){outline:2px solid var(--color-focus);outline-offset:-2px}
 :global(.quick-name-row>svg){flex:none;width:17px;height:17px;color:var(--color-muted)}
 :global(.quick-name-row>span){display:grid;gap:3px;min-width:0}
 :global(.quick-name-row strong),:global(.quick-name-row small){overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 :global(.quick-name-row small){color:var(--color-muted)}

 .document-loading{position:absolute;top:8px;left:50%;transform:translateX(-50%);z-index:36;white-space:nowrap;border:1px solid var(--color-rule);border-radius:10px;box-shadow:0 2px 8px var(--color-shadow);display:flex;align-items:center;justify-content:center;gap:12px;padding:4px 12px;background:var(--color-panel);font-size:var(--text-caption)}
 .discover-frame{display:block;width:100%;height:100%;border:0}
 .discover-frame[inert]{opacity:0}
 .discover-loading{position:absolute;inset:0;display:flex;align-items:center;justify-content:center;gap:12px;color:var(--color-secondary);font-size:var(--text-body)}
 .discover-loading span{display:flex;align-items:center;gap:10px}
 .discover-loading span::before{content:'';width:18px;height:18px;border:2px solid var(--color-rule);border-top-color:currentColor;border-radius:50%;animation:discover-spin .8s linear infinite}
 @keyframes discover-spin{to{transform:rotate(360deg)}}
 @media(prefers-reduced-motion:reduce){.discover-loading span::before{display:none}}
 .discover-frame[hidden],.wysiwyg-editor[hidden]{display:none}
 .composer-model-controls .quick-setup-action{flex-shrink:0;min-height:28px;padding:0 12px;font-size:12px}

 .chat-image-drafts{display:flex;flex-wrap:wrap;gap:8px;padding:6px 0}
 .chat-image-drafts [role="status"]{align-self:center;font-size:12px;color:var(--color-secondary)}
 .chat-image-draft{position:relative;display:flex}
 .chat-image-draft :global(.chat-image-grid){margin:0}
 .chat-image-draft :global(.chat-image-grid img){max-width:120px;max-height:90px}
 .chat-image-remove{position:absolute;top:-6px;right:-6px;width:20px;height:20px;min-height:20px;padding:0;border-radius:50%;background:var(--color-panel);border:1px solid var(--color-rule);color:var(--color-secondary)}
 .chat-image-input{display:none}
</style>

{#if inlineFigureViewer}<FigureViewer figures={inlineFigureViewer.figures} index={inlineFigureViewer.index} onClose={()=>inlineFigureViewer=null} onNavigate={next=>{if(inlineFigureViewer)inlineFigureViewer={...inlineFigureViewer,index:next}}} onOpenSource={idx=>{const ev=inlineFigureViewer?.evidence;inlineFigureViewer=null;if(ev&&ev[idx])source=ev[idx]}}/>{/if}
{#if shareDialog}<ShareDialog path={shareDialog.path} initialCode={shareDialog.code} initialDirectory={shareDialog.directory??''} onClose={()=>shareDialog=null} onReceived={path=>{void sharedReceived(path).catch(e=>notify($t(String(e))))}}/>{/if}
{#if channelApproval}
 {@const approval=channelApproval}
 {@const label=$t(approval.action==='delete'?'删除':approval.action==='subscribe'?'确认订阅':'取消订阅')}
 <Modal {label} onClose={()=>approval.answer(false)}>
  <div class="dialog-head"><h2>{label}</h2></div>
  <div class="dialog-body"><strong>{approval.title}</strong><p>{$t(approval.action==='delete'?'仅删除本机记录，保留所有本地文件。':approval.action==='subscribe'?'新文章将自动保存到本机。':'已下载的文件会保留在本机。')}</p></div>
  <div class="dialog-footer"><Button.Root class="outline" onclick={()=>approval.answer(false)}>{$t('返回')}</Button.Root><Button.Root class="primary" onclick={()=>approval.answer(true)}>{label}</Button.Root></div>
 </Modal>
{/if}
{#if publishPath}
 <PublishDialog {discoverUrl} path={publishPath} publication={localSharing.published.find(entry=>!entry.remoteRemoved&&entry.path===publishPath)}
  onOpenFolder={path=>{publishPath='';settingsOpen=false;void openLibraryFolder(path)}} onSync={syncPublicationNow}
  onPublish={publishFolder} onNotify={notify} onUnpublish={cancelPublication} onClose={()=>publishPath=''} onDone={()=>{void finishPublishing()}}/>
{/if}
