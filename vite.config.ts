import { readFileSync } from 'node:fs';
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
// Lazily imported modules (answer renderer, editor, Mermaid, explore graph) pull in these
// packages after startup. Pre-bundling them keeps the dev server from re-optimizing and
// force-reloading the window in the middle of a conversation.
const lazyDependencies=['@tiptap/core','@tiptap/markdown','@tiptap/starter-kit','@tiptap/extension-image','@tiptap/extension-placeholder','@tiptap/extension-code-block','@tiptap/extension-list','@tiptap/extension-table','@tiptap/pm/model','@tiptap/pm/state','@tiptap/pm/view','dompurify','pele','graphology','graphology-layout-forceatlas2/worker','sigma'];
// KaTeX declares woff2, woff and ttf for every face. Every WebView SAG Wiki
// supports reads woff2, so dropping the legacy copies saves ~900 KB per build.
// Keep even its smallest face as a local file: the desktop CSP blocks data: fonts.
const katexWoff2Only={name:'katex-woff2-only',enforce:'pre' as const,transform(code:string,id:string){
 if(!/katex(\.min)?\.css$/.test(id))return;
 return code.replace(/src:url\(([^)]*\.woff2)\) format\("woff2"\),url\([^)]*\.woff\) format\("woff"\),url\([^)]*\.ttf\) format\("truetype"\)/g,'src:url($1?no-inline) format("woff2")');
}};
// OnlineImport reads the data source guides directly. Keep them and their parent
// directories watched, while excluding the rest of the docs site from Vite.
const ignoredDocs=/\/docs-site\/(?!(?:content(?:\/docs(?:\/data-source-[\w-]+(?:\.en)?\.mdx)?)?)\/?$)/;
// Exposes the upstream sync conflict marker to the desktop UI banner.
const syncStatus={name:'upstream-sync-status',configureServer(server:any){server.middlewares.use('/__sync-status',(_req:any,res:any)=>{try{res.setHeader('Content-Type','application/json');res.end(readFileSync('.git/upstream-sync.json','utf8'))}catch{res.statusCode=204;res.end()}})}};
export default defineConfig({plugins:[katexWoff2Only,syncStatus,svelte()],clearScreen:false,server:{strictPort:true,port:1420,watch:{ignored:['**/.cache/**',ignoredDocs,'**/browser-extension/build/**','**/src-tauri/target/**','**/cli/target/**','**/core/target/**','**/protocol/target/**','**/client/target/**']}},envPrefix:['VITE_','TAURI_ENV_*'],optimizeDeps:{entries:['index.html'],include:lazyDependencies},build:{target:'es2022',sourcemap:false}});
