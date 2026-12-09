import brandIconUrl from '../assets/brand-icon.png';
import {
 ArrowLeft, ArrowLeftRight, ArrowRight, ArrowUp, ArrowUpRight, Bold, BookImage, Check, ChevronDown, ChevronRight, ChevronsLeft, CircleHelp, CodeXml, Copy,
 Clock3, Rss, Share2, Download, Ellipsis, FileText, Folder, FolderUp, Globe, History, Info, Italic, LayoutGrid, List, ListOrdered,
 Maximize, MessageSquareText, Minus, Moon, Network, PanelLeft, PanelLeftDashed, PanelRightDashed, Pause, Play, Pencil, Plus, Quote, Image as ImageGlyph,
 Redo2, RefreshCw, Route, Search, SlidersHorizontal, Square, Strikethrough, Sun, Trash2, Undo2, X, Plug, CircleAlert,
 Eye, EyeOff, Computer, Disc, HardDrive, House, Monitor, Server, Usb,
 type LucideIconData,
} from '@lucide/icons';
import {buildLucideSvg} from '@lucide/icons/build';

const glyph:Record<string,LucideIconData>={
 folder:Folder,eye:Eye,'eye-off':EyeOff,'folder-up':FolderUp,file:FileText,chat:MessageSquareText,search:Search,plus:Plus,
 chevron:ChevronRight,'chevrons-left':ChevronsLeft,down:ChevronDown,check:Check,globe:Globe,settings:SlidersHorizontal,
 sun:Sun,moon:Moon,arrow:ArrowUp,back:ArrowLeft,forward:ArrowRight,close:X,panel:PanelLeft,'panel-open':PanelLeftDashed,'panel-closed':PanelRightDashed,info:Info,
 edit:Pencil,download:Download,refresh:RefreshCw,more:Ellipsis,bold:Bold,italic:Italic,
 strike:Strikethrough,bulletList:List,orderedList:ListOrdered,blockquote:Quote,
 codeBlock:CodeXml,undo:Undo2,redo:Redo2,stop:Square,minimize:Minus,maximize:Maximize,
 clock:Clock3,rss:Rss,share:Share2,copy:Copy,delete:Trash2,pause:Pause,play:Play,history:History,
 externalLink:ArrowUpRight,plug:Plug,network:Network,route:Route,switch:ArrowLeftRight,help:CircleHelp,alert:CircleAlert,
 home:House,desktop:Monitor,drive:HardDrive,usb:Usb,server:Server,disc:Disc,computer:Computer,image:ImageGlyph,'layout-grid':LayoutGrid,'book-image':BookImage,
};
export const icon=(name:string)=>buildLucideSvg(glyph[name],{
 className:'icon',hasA11yProp:false,attributes:{focusable:'false'},
});
export const logo=`<img class="brand-mark" src="${brandIconUrl}" alt="" aria-hidden="true" draggable="false">`;
