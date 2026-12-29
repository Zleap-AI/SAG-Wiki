import brandIconUrl from '../assets/brand-icon.png';
import {
 ArrowLeft, ArrowLeftRight, ArrowRight, ArrowUp, ArrowUpRight, CornerDownRight, ListEnd, Bold, Check, ChevronDown, ChevronRight, ChevronsLeft, CircleArrowUp, CircleHelp, CodeXml, Copy, Scissors, ClipboardPaste,
 SquareCheckBig, Clock3, Link, Rss, Share2, Download, Ellipsis, FileText, Folder, FolderSync, FolderUp, Globe, History, Info, Italic, List, ListOrdered,
 Maximize, MessageSquareText, Minus, Moon, Network, PanelLeft, Pause, Play, Pencil, Plus, Quote, Image as ImageGlyph,
 Redo2, RefreshCw, Route, Search, SlidersHorizontal, Square, Strikethrough, Sun, Trash2, Undo2, X, Plug, CircleAlert,
 Eye, EyeOff, Compass, Computer, Disc, HardDrive, House, Monitor, Server, Usb,
 BookOpen, PanelsTopLeft, LockKeyhole, Star, Smile, Leaf, Coffee, Plane, Trophy, Lightbulb, Heart, LayoutGrid, ListFilter, ArrowUpDown, type LucideIconData,
} from '@lucide/icons';
import {buildLucideSvg} from '@lucide/icons/build';

const glyph:Record<string,LucideIconData>={
 star:Star,smile:Smile,leaf:Leaf,coffee:Coffee,plane:Plane,trophy:Trophy,bulb:Lightbulb,heart:Heart,
 book:BookOpen,blog:PanelsTopLeft,lock:LockKeyhole,
 'folder-rss':{...Folder,name:'folder-rss',node:[
  ...Folder.node,
  ['path',{d:'M9 9.75a6.25 6.25 0 0 1 6.25 6.25M9 12.8a3.2 3.2 0 0 1 3.2 3.2','stroke-width':'1.5',key:'waves'}],
  ['circle',{cx:'9',cy:'16',r:'1',fill:'currentColor',stroke:'none',key:'dot'}],
 ]},
 folder:Folder,eye:Eye,'eye-off':EyeOff,'folder-up':FolderUp,'folder-sync':FolderSync,file:FileText,chat:MessageSquareText,search:Search,plus:Plus,
 chevron:ChevronRight,'chevrons-left':ChevronsLeft,down:ChevronDown,check:Check,globe:Globe,settings:SlidersHorizontal,
 sun:Sun,moon:Moon,arrow:ArrowUp,back:ArrowLeft,forward:ArrowRight,close:X,panel:PanelLeft,info:Info,
 edit:Pencil,queue:ListEnd,steer:CornerDownRight,download:Download,refresh:RefreshCw,update:CircleArrowUp,more:Ellipsis,bold:Bold,italic:Italic,
 strike:Strikethrough,filter:ListFilter,sort:ArrowUpDown,grid:LayoutGrid,bulletList:List,orderedList:ListOrdered,blockquote:Quote,
 codeBlock:CodeXml,undo:Undo2,redo:Redo2,stop:Square,minimize:Minus,maximize:Maximize,
 tasks:SquareCheckBig,clock:Clock3,link:Link,rss:Rss,share:Share2,copy:Copy,cut:Scissors,paste:ClipboardPaste,delete:Trash2,pause:Pause,play:Play,history:History,
 externalLink:ArrowUpRight,plug:Plug,network:Network,route:Route,switch:ArrowLeftRight,help:CircleHelp,alert:CircleAlert,
 home:House,desktop:Monitor,drive:HardDrive,usb:Usb,server:Server,disc:Disc,computer:Computer,image:ImageGlyph,compass:Compass,
};
export const icon=(name:string)=>buildLucideSvg(glyph[name],{
 className:'icon',hasA11yProp:false,attributes:{focusable:'false'},
});
export const siteBadge=(name:'globe'|'rss'|'lock')=>'data:image/svg+xml,'+encodeURIComponent(
 buildLucideSvg(glyph[name],{attributes:{viewBox:'-12 -12 48 48',stroke:'#3666ba'}})
);
export const logo=`<img class="brand-mark" src="${brandIconUrl}" alt="" aria-hidden="true" draggable="false">`;
