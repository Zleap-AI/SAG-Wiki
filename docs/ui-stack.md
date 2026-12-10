# SAG Wiki UI Stack & Architecture Reference

> Snapshot updated on `2026-12-10` on branch `feat/ui-local-mineru-sync`.
> Purpose: Ground-truth reference of the frontend implementation for UI optimization, UX refinement, and user experiments.

---

## 1. Runtime Topology & Build Entrypoints

A single Vite bundle (`index.html` → `src/main.ts`) powers **three runtime modes**:

| Mode | Mounted Root | Window / Transport |
| :--- | :--- | :--- |
| **Desktop Main** | `src/App.svelte` | Tauri 2 main window (`1280×850`, min `520×600`; macOS `titleBarStyle: "Overlay"`, Windows `decorations: false` via `src-tauri/tauri.windows.conf.json`). Uses Tauri `invoke()` + `@tauri-apps/api/event`. |
| **Desktop QuickSearch** | `src/QuickSearch.svelte` | Secondary Tauri window (`index.html?quick-search`, `900×520`, borderless, `alwaysOnTop`, `skipTaskbar`, hidden on startup). Independent Svelte root and memory instance. |
| **Web Client (`dist-web/`)** | `src/WebApp.svelte` → `src/App.svelte` | Built via `scripts/build-web-assets.mjs` (`vite build --outDir dist-web`). Rust (`core/src/http_api/web.rs`) injects `data-sag-web` on `<html>`; `src/lib/web-connection.ts` routes RPC to `POST /web/operation`, events to SSE `/web/events` (`X-Sag-Tab` + Bearer token, 1.5s reconnect), and uploads to `/web/upload` & `/web/chat-image`. |

### Core Frontend Dependencies (`package.json`)
- **Framework & Primitives**: `svelte@^5.0.0`, `bits-ui@2.19.5`, `@lucide/icons@1.56.0` (compiled to inline SVG strings via `src/lib/icons.ts` and injected via `{@html icon(...)}`).
- **Editor & Document Rendering**: `@tiptap/core@3.32.0`, `@tiptap/markdown`, `@tiptap/starter-kit`, `@tiptap/extension-{code-block,image,list,placeholder,table}`, `katex@^0.19.1`, `pele@1.8.0` (synchronous Mermaid SVG), `dompurify@^3.2.0`, `morphdom@2.7.8`.
- **Graph Visualization**: `sigma@^3.0.3`, `graphology@^0.26.0`, `graphology-layout-forceatlas2@^0.10.1`.
- **Note Import Engine**: `turndown`, `@joplin/turndown-plugin-gfm`, `defuddle`, `@zip.js/zip.js`, `fflate`, `protobufjs`, `sax`, `yaml`, `mathml-to-latex` — bundled via `scripts/build-importer.mjs` into `public/importer/frame.js` and run inside a hidden sandboxed iframe.
- **Vite Optimizations (`vite.config.ts`)**:
  - Pre-bundles 16 lazy-loaded packages (`@tiptap/*`, `dompurify`, `pele`, `graphology`, `sigma`) to prevent mid-session Vite reloads during dev.
  - Custom `katexWoff2Only` plugin strips `.woff`/`.ttf` KaTeX faces (~900 KB savings) and adds `?no-inline` because desktop CSP (`src-tauri/tauri.conf.json`) forbids `data:` fonts.
  - Watches only `docs-site/content/docs/data-source-*.mdx` (imported as `?raw` in `OnlineImport` / `ApifyImport`), ignoring the rest of `docs-site/`.

### Svelte 4 / Svelte 5 Paradigm Split
- Only **~5 files** (`src/components/ui/*` wrappers, `ReasoningControl.svelte`, `ContextUsage.svelte`) use Svelte 5 runes (`$props()`, `$state()`, `$derived()`, `$bindable()`).
- **~68 files** (including `App.svelte` and `Settings.svelte`) remain in Svelte 4 reactivity (`let`, `export let`, `$:`, `on:click`, `<svelte:component>`) mixed with Svelte 5 `{#snippet}` and `onclick` props on `bits-ui` components.

---

## 2. App Shell & `src/App.svelte` Anatomy

`src/App.svelte` is a single central hub (**1,275 compacted lines / 147 KB**) containing:
- **76** imports (interleaved with early state/functions in L1–71)
- **202** top-level `let` variables + **11** `const`
- **51** `$:` reactive blocks
- **128** named functions + **4** `onMount` hooks
- **20** mounted modals/drawers/overlays (note: `<ShareDialog>` is placed at **L1275**, after `</style>`).

### Section Line Map (`src/App.svelte`)
| Lines | Responsibility |
| :--- | :--- |
| `L1–71` | Imports interleaved with `shareDialog` (L4–6), `chooseWelcomeMotion` (L17), note state (L26), `folderIndexPath` (L51). |
| `L72–169` | Core state clusters: library sessions, document/editor/preview handles, `view`/chat/search/help/narrow sidebar, IME & `@` mentions, search modes/history/pagination/summary, photo attachments, indexing status, onboarding, modals, answer render cache. |
| `L170–204` | Core `$:` derivations (`scopeLabel`, `directoryEntries`, `indexedPaths`/`indexedCache`, offscreen document/preview suspension, `shownMessages`/`displayedMessages`, `renderAnswers`, `rankedGroups`/`searchRows`, `mentions`, theme & `--editor-font-size`). |
| `L205–298` | Tool approval, state resets, toast notice scheduler, coalesced `refresh()`/`refreshSnapshots()`, `pollIndexStatus()` (1s interval while indexing), `history()` (`list_conversations`). |
| `L299–395` | Draft guard `protect()`, `acceptQuickSearch()` & `quick-search-open` handoff, quit confirmation, `navigate()`, tool-run grouping, `toggleSidebar()`, folder tree ops. |
| `L396–552` | `edit()` & `editLarge()`, note lifecycle (`loadNote`, `recheckNote`, `openNoteSource`, `reaskNote`, `saveNote`), `returnToFiles()`, `create()`, 500ms debounced `put_draft`, `save()`. |
| `L553–687` | Scope picker, context menus, `folderQuery`/`askDocument`, `importFiles`, `reindexFile`, removal + undo, conversation CRUD/rename/retry/edit/regenerate. |
| `L688–811` | `summarizeSearch`, `stop`, `resetSearch`, `@` mention placement & IME helpers, pagination/keyboard handlers, chat photo upload pipeline (4 photos / 20 MiB max, `photoDraftGeneration` guard). |
| `L812–889` | Unified `run()` query orchestrator (`ask`, `ask_help`, `search_names`, `search`, `deep_search`). |
| `L890–1007` | Search workbench state, passage picker, `searchFocusMode`, `summarySelected`, preview find bar, resizable list width (`260–520px`), `resultKeys`, 4-way `focusResult()`. |
| `L1008–1047` | `chooseHistory`, reasoning persistence, `saveSettings` (with `conversion_storage` path remapping), global `keys` handler (L1040), bootstrap `onMount` (L1046). |
| `L1048–1077` | Shell markup: full-height collapsible `<aside class="sidebar">` (topbar toggle, desktop quick-actions, `Tree`, `IndexStatusCard`, settings/docling/help/theme), `<main class="workspace">` 44px `.app-toolbar` (3-tab switcher & Windows caption controls). |
| `L1080–1097` | **Ask / Q&A View**: Welcome or `.chat-log` turns + composer + `@` mention popover + Help toggle + inline `.recent-conversations`. |
| `L1098–1182` | **Search View**: Home/history, `NameSearchResults`, status bar, 2-column `.search-layout`, ARIA resizer, 4-way `.search-preview`, `SearchSummary`, `bits-ui` `Pagination`. |
| `L1183–1186` | **Files / Document / Editor Views**: `LibraryWorkspace`, readonly/large doc, `RichEditor` + `NoteStatus`. |
| `L1188–1247, 1275` | All 20 modals, drawers, toast `#notice`, and `UpdateNotification`. |

### Navigation & Responsive Behavior
- **Top tabs**: `ask` (`问答`), `search` (`搜索`), `files` (`文件`).
- **Internal `view` values**: `'ask' | 'search' | 'files' | 'document' | 'editor'` (`fileView` groups the last 3).
- **Sub-modes**: `helpMode` inside `ask` (SAG Wiki docs Q&A), `searchFocusMode` inside `search` (hides results column & resizer), `narrowLayout` (`viewportWidth <= 680px` turns sidebar into slide-over drawer with backdrop + `inert` workspace).
- **Desktop vs. Web divergence**: Web defaults to `view='files'`; hides native window controls, sliding tab indicator, header quick-actions (Data Sources / Web Clipper / CLI), QuickSearch, Onboarding, QuickSetup, ShareDialog/clipboard polling, `UpdateNotification`, `reveal_path`/`open_source_file`; adds web folder creation/upload and Sign Out.

---

## 3. Feature Subsystems

### 3.1 AI Chat / Q&A & Conversations
- **Components**: `App.svelte` (L1080–1097), `AnswerProcess.svelte`, `Reasoning.svelte`, `ReasoningControl.svelte`, `ToolGroup.svelte`, `ToolCall.svelte`, `ContextUsage.svelte`, `ChatImageGrid.svelte`, `CitationDocument.svelte`, `HistorySearch.svelte`, `SaveNoteDialog.svelte`, and orphaned `ConversationSidebar.svelte`.
- **Libraries**: `src/lib/answer-events.ts`, `src/lib/answer-html.ts`, `src/lib/figures.ts`, `src/lib/chat-scroll.ts`, `src/lib/reasoning.ts`, `src/lib/tool-label.ts`, `src/lib/tool-result.ts`.
- **Streaming & Timeline**:
  - `query-progress` streams `stage`, `tool` (`{call, finished}`), `reasoning_delta`, `reasoning_block`, and `delta` (+ `replace`) into `pending`.
  - `answerEvents()` interleaves text slices, reasoning blocks, and tool calls chronologically by `answer_offset`; consecutive tool calls with no intervening text collapse into one `ToolGroup`.
  - `AnswerProcess` wraps all pre-answer reasoning/tools (`$: open = !answering`, ticking 1s while active). `Reasoning` tracks `$: open = running`.
  - `renderAnswer()` gathers passage figures via `citedFigures()`, optionally embeds them beneath matching paragraphs/tables via `placeInlineFigures()` (Gallery vs. Inline mode), compiles Markdown via Tiptap `MarkdownManager` → `DOMPurify` → Mermaid SVG → `[n]` citation buttons, and patches live DOM via `morphdom` (`use:answerHtml`) with lazy figure hydration (`loadFigure`).
  - `use:followChat` pins `.chat-log` to bottom via `ResizeObserver` + `rAF`, pausing on upward scroll and re-engaging within `4px` of bottom.
- **Conversation Switching**: Conversations are shown only on the empty Ask home screen (`.recent-conversations`) and in `HistorySearch.svelte`. `ConversationSidebar.svelte` (date-grouped sidebar with search snippets) is **not mounted in production**, only unit-tested.

### 3.2 Search Workbench & QuickSearch
- **Modes** (`localStorage['sag.search.mode']`):
  - `deep_search`: Jev-reranked via `run_query`, client-paginated 20 docs/page; auto-opens `SearchSummary`.
  - `search`: fast hybrid `search_quick` returning mixed `QuickSearchHit` (filename `entry` + content `candidate`), server-paginated; auto-opens top result with `SearchSummary` in background toggle.
  - `search_names`: `search_entries` → flat `NameSearchResults.svelte` list; files open `NamedFilePreview` modal, folders navigate to `files`.
- **Workbench (`src/styles/search.css`)**:
  - Container queries (`container: search / inline-size`): `<=900px` hides passage button text; `<=820px` fixes list at `280px`; `<=680px` switches to single-column master/detail overlay.
  - `SearchResultItem.svelte`: 1 row per document with `highlightedText`, `searchSnippet`, citation badges, and `"N 处相关片段"` trigger (`SearchPassagePicker.svelte`).
  - `SearchSummary.svelte`: streams `summarize_search` on page 1; clicking citations calls `focusResult(candidate)`.
  - `focusResult()` (`App.svelte:967–1007`): remembers last-viewed passage per file, suspends large previews when leaving `search`, dispatches across `LargeDocumentReader`, `HtmlDocument`, `MarkdownReader`, or `HighlightedDocument`.
- **QuickSearch (`src/QuickSearch.svelte`, `src/lib/quick-search.ts`)**:
  - Separate Tauri window (`?quick-search`), listens to `quick-search-shown`, `quick-search-hidden`, `interface-language-changed`.
  - 250ms debounced `search_quick` (80ms post-IME guard), manual `deep_search` button, hard-capped at **10 deduplicated results**.
  - 2-column `300px` list + `CitationDocument compact` / `NamedFilePreview` pane; opens into main window via `open_quick_search_result` → `quick-search-open` → `take_quick_search_request`.

### 3.3 Document Reader, Rich Editor & Notes
Policy threshold (`src/lib/large-document-policy.ts`): `isLargeMarkdown(doc)` when `doc.body.length >= 100_000` UTF-16 chars (`richPieceLimit = 24_000`, `sourcePieceLimit = 4_000`).

- **Routing Matrix**:
  - **Open doc (`edit`)**: Large MD + view-first → `LargeDocumentReader` (`view='document'`, click "编辑转换稿" to lazy-load `RichEditor`); Small MD (or edit-first) → `RichEditor` (`view='editor'`, `editable={!editorViewing}`); HTML → `HtmlDocument`; Plain/Code/RTF → `HighlightedDocument`.
  - **Search preview (`focusResult`)**: Large MD → `LargeDocumentReader`; Small MD (non-legacy) → `MarkdownReader`; HTML → `HtmlDocument`; Other → `HighlightedDocument`.
  - **Citation drawer (`CitationDocument.svelte`)**: Matching `table_row` fast-path highlights `tr.cited-table-row`; otherwise routes via Large MD → `LargeDocumentReader`, Help/Small MD → `MarkdownReader`, HTML → `HtmlDocument`, Other → `HighlightedDocument`.
- **Chunking & Virtualization**:
  - `src/lib/markdown-chunks.ts`: cooperative generator splitting at safe top-level boundaries (outside fences/HTML/display math) to avoid `marked` quadratic behavior in JavaScriptCore.
  - `src/lib/document-model.ts`: cooperative 5ms-sliced model builder; LRU caches (`modelCache`: 16 MB / 6 models; `htmlCache`: 4 MB / 8,192 pieces); dense/oversized pieces (>24 KB, >1,200 inline syntax tokens, or rendered >250 KB / >1,600 tags on large docs) fall back to 4 KB `<pre class="source-presentation">` pieces.
  - `MarkdownReader.svelte`: progressive non-virtualized renderer expanding outward from target piece in ~6ms background slices with manual `scrollTop` compensation.
  - `LargeDocumentReader.svelte`: windowed virtualizer (`ReaderLayout` prefix-sum heights, `[top - 2vh, top + 3vh]` capped at 12 weighted slots), caret/block viewport anchor (`reader-viewport-anchor.ts`), 48-entry scroll memory (`reader-scroll.ts`), NFKC + grapheme-aware search (`text-matches.ts`, `source-piece-search.ts`, `source-search.worker.ts`, capped at 256 painted `<mark>`s per piece), lazy paginated outline (48/page).
- **Rich Editor (`RichEditor.svelte`)**:
  - Tiptap 3 + linear-time `BoundedTableKit`/`BoundedTaskList` (`markdown-extensions.ts`) + `protectHtml`/`restoreHtml` (`markdown-source.ts`) + `MermaidCodeBlock` NodeView + `searchHighlights` ProseMirror plugin.
  - Companion widgets: `DocumentOutline.svelte` (live `MutationObserver`, auto-expands `>=1320px`), `DocumentFold.svelte` (AI hierarchical folding via `fold_document` + `/textfold/reader.html` iframe + `textfold-reader.ts`), `NoteStatus.svelte` (citation drift `intact|moved|changed|missing|unverified` + `wordDiff`), `DocumentQuestion.svelte` (floating bottom-right Q&A pill).
- **Math, Mermaid, Images**:
  - `src/lib/math.ts`: KaTeX (`htmlAndMathml`, 256-entry cache) with PDF/prose false-positive guards — wired into `src/lib/markdown.ts`, **not** into `RichEditor.svelte`.
  - `src/lib/mermaid.ts`: synchronous `pele` + `DOMPurify`.
  - `hydrateImages`: blocks external/data URLs; loads local images via `load_image` RPC (`MarkdownReader`: `IntersectionObserver` 800px margin, max 4 concurrent; `LargeDocumentReader`: max 3 concurrent).
- **Telemetry**: `src/lib/document-performance.ts` instruments open stages (`read-rpc`, `target`, `model`, `component`, `editor-init`, `reader-*`, double-`rAF` paint).

### 3.4 Library Workspace, Indexing Status & Explore Graph
- **Files / Library**:
  - `Tree.svelte`: recursive tree in 3 modes (`browse`, `scope`, `folder`), clamped depth indent.
  - `LibraryWorkspace.svelte`: per-folder `LibrarySession` toggling `files` vs `explore`, index filter cycle (`全部` → `已索引` → `未索引` → `待核对笔记`), progressive status badges, note attention counters, unindexed file diagnostic modal.
  - `FolderPicker.svelte` (desktop multi-tab: folders / imports / receive share) & `WebLibraryActions.svelte` (web folder creation + sequential file/`webkitdirectory` upload).
- **Indexing UI (4 coordinated surfaces + `src/lib/index-stages.ts`)**:
  1. `IndexStatusCard.svelte` (sidebar card + expandable active files, `SegmentProgress.svelte`, failed retry, recent 5 files).
  2. `LibraryStats.svelte` (library root status card + stacked file-type distribution bar).
  3. Inline folder banner inside `LibraryWorkspace.svelte` (when `settings.show_index_details` is enabled).
  4. `IndexDetails.svelte` + `IndexHistoryEntry.svelte` (3-step pipeline indicator, up to 100 runs, lazy JSONL per-file logs, error humanizer `indexErrorHint`).
- **Explore Knowledge Graph (`ExploreView.svelte`, `ExploreGraph.svelte`, `ExploreEvidence.svelte`)**:
  - Lazy-loaded WebGL `sigma@3` + `graphology` + `graphology-layout-forceatlas2/worker` (sunflower spiral init, convergence stop or 5s timeout, 2.5% outlier trim, exponential `rAF` interpolation).
  - Overview sparsifies `>40` nodes via Kruskal's Maximum Spanning Forest + mutual top-2 neighbors (`src/lib/graph-layout.ts`); double-click enters 1-hop ego-graph (20-snapshot navigation history).
  - Labels disabled in WebGL (`renderLabels: false`), replaced by a hovered DOM tooltip; clicking an edge or `依据` opens `ExploreEvidence.svelte` drawer with highlighted paired passages.

### 3.5 Settings, Onboarding & Importers
- **Settings (`src/components/Settings.svelte`, 512 lines)**:
  - `<Modal class="settings-dialog settings-window">` (`900×720` desktop, full-viewport sheet with `<Select>` category switcher at `<=680px`).
  - **13 sections in 5 groups**:
    - *App*: `general`, `appearance` (`ThemePicker`), `shortcuts` (`QuickSearchSettings`).
    - *Knowledge Base*: `imports` (`DataImport`), `files` (Docling/MinerU/Vision, `RuntimeSettings`, `IndexSettings`, `OtherFormats`, `RemovedDirectories`), `clipper` (`WebClipper`).
    - *Search & Chat*: `models` (Answer + Jev + catalog picker), `answer` (`ReasoningControl`, `McpSettings`/`SagTools`), `retrieval`.
    - *Connections*: `cli` (`CliSettings`), `api` (`ApiSettings`), `network` (`NetworkSettings`).
    - *Other*: `privacy` (`DataDirectory` + 3 destructive modals), `about` (`AppUpdates`).
  - **Mixed save semantics**: Most tabs stage a `structuredClone(value)` draft committed via **Save Settings**; `imports`, `api` (polls every 3s), `cli` skill install, and `privacy` destructive actions mutate immediately.
- **Onboarding & QuickSetup**:
  - `Onboarding.svelte` (`z-index: 60`): 4-slide scroll-snap carousel gated by `localStorage['sag.onboarding.seen']`, decoupled from backend startup; Slide 3 links to `QuickSetup`.
  - `QuickSetup.svelte`: single 302.AI key wizard testing & configuring Answer (`qwen3.8-flash`), Jev (`jev-latest`), and MinerU (`302`) atomically.
- **Importers (`DataImport.svelte`)**:
  - Mounted in both `Settings → Data Sources` and `FolderPicker → 导入数据`:
    - *Agent*: `ChatImport.svelte` (desktop-only split-pane session browser + schedule), `AgentArtifacts.svelte`.
    - *Online*: `OnlineImport.svelte` (11 platforms, OAuth polling, bundled `docs-site/content/docs/data-source-*.mdx?raw` guides), `ApifyImport.svelte` (Actor Store + schema form + background run polling).
    - *Third-Party Apps*: `NoteImport.svelte` (Evernote/Keep/Apple Notes/Notion zip via hidden `/importer/frame.html` iframe + `postMessage`).
    - *LAN Share*: `ShareSettings.svelte` + `ShareDialog.svelte`.

---

## 4. Design System, CSS Architecture & i18n

### 4.1 Global CSS Cascade (`src/main.ts`)
No CSS utility framework and no `@layer` rules. Seven global stylesheets cascade in order (plus ~66 scoped `<style>` blocks and `onboarding.css`, `editor.css`, `explore.css`, `math.css`, `mermaid.css`):

1. `src/tokens.css` (1.6 KB) — Original `:root` & `[data-theme="dark"]` tokens (`--color-*`, `--space-*`, `--radius-*`, `--ease-out`, `--dur-fast`).
2. `src/prototype.css` (52.0 KB) — Duplicate `@import url('tokens.css')` at L5; original desktop HTML prototype ("Hallmark · Workbench"), still shipping dead prototype rules (`.variant-b`, `.variant-c`, `.prototype-switcher`, `.desktop-titlebar`, `body { min-width: 960px }`) and aggressive element resets (`button { padding: 8px }`, `input { padding: 12px }`).
3. `src/app.css` (12.6 KB) — Minified `.real-client` overrides (`100dvh`, `.modal-backdrop`, `#notice`, `.source-dialog`, `.tool-call`, Tiptap task list).
4. `src/native.css` (57.4 KB) — Desktop finish layer. **Silently redefines ~14 color tokens and `--font-body` in `:root` & `[data-theme=dark]`** (overriding `tokens.css`), adds `--text-ui: 14px`, `--text-reading: 15px`, `--text-caption: 13px`, `--window-bar-height`, card-in-sidebar layout, and `@media (max-width: 680px)` responsive rules.
5. `src/styles/search.css` (15.9 KB) — Search workbench container queries, custom scrollbars, skeletons.
6. `src/components/settings.css` (27.4 KB) — Settings window & mobile sheet overrides.
7. `src/components/ui/controls.css` (12.1 KB) — Imported **after** `mount(...)` at `src/main.ts:14` (and redundantly in `ChatImport.svelte:8`); styles `.ui-input`, `.ui-textarea`, `.ui-select`, `.ui-switch`, `.ui-checkbox`, press interactions, and composer popovers.

### 4.2 Hardcoded Z-Index Map (No Centralized Tokens)
| `z-index` | Layers |
| :--- | :--- |
| `1–5` | Sticky headers, `.workspace-back` (`2`), `DocumentFold` (`2–4`), `.graph-node-tooltip` (`4`), `.explore-picker` (`5`) |
| `8` | `.mention-picker` (`prototype.css:65`) |
| `20` | `.search-passage-picker` |
| `21–22` | Mobile sidebar backdrop (`21`) & drawer (`22`, `native.css`) |
| `25` / `30` | Legacy `.menu-dismiss` (`25`), `#context-menu` `ActionMenu` (`30`) |
| `35–36` | Default `.modal-backdrop` (`35`), `.source-panel` (`36`) |
| `40` | `.source-dialog[data-dialog-overlay]`, `.update-notification` |
| `45` | Nested modals above Settings: `.mcp-dialog-backdrop`, `.model-catalog-backdrop` |
| `50` | `#notice` toast (`app.css:1`) |
| `60` | `.onboarding-backdrop` (`onboarding.css:1`) |
| `70` | `.ui-select-menu` (`controls.css:13`), `.folder-location-menu` |
| `80` | `.reasoning-popover`, `.context-popover`, `.reasoning-model-picker`, `.document-folder-path`, `.onboarding-benchmark-popover` |
| `100` | `.search-document-menu` (`search.css:102`) |

### 4.3 UI Primitives & Motion
- **`src/components/ui/`**: `Modal.svelte` (with `drawer` mode, `[data-autofocus]`, focus restoration, keyboard-aware zero-duration transitions via `IsUsingKeyboard`), `Select.svelte`, `Switch.svelte`, `ActionMenu.svelte`, `Input.svelte`, `Textarea.svelte`.
- **Direct `bits-ui` without wrappers**: `Button.Root` (everywhere via `.primary`/`.outline`/`.icon-button`/`.text-button`), `Checkbox.Root` (7 components), `Collapsible`, `Popover`, `Slider`, `Command`, `Tooltip`, `Pagination`, `DropdownMenu`.
- **Theming (`src/lib/theme.ts`)**: `document.documentElement.dataset.theme = 'light' | 'dark'`, `'system'` follows `prefers-color-scheme`. Non-tokenized feature accents exist in `onboarding.css` (`#596de4`), `controls.css` (`#3a83f7`), `explore.css` (`#8573d6`), `settings.css` (`#26724a`); `NoteImport.svelte:133` references non-existent `--color-error` (actual token: `--color-danger`).
- **Motion (`src/lib/motion.ts`)**: `surface` transition (`popover`: 160ms, `dialog`/`drawer`/`overlay`: 200ms), zero-duration on keyboard focus or `prefers-reduced-motion: reduce`.

### 4.4 i18n (`src/lib/i18n.ts`, `protocol/src/interface-locales.json`)
- **6 locales**: `zh-CN` (default), `en`, `zh-TW`, `ja`, `ko`, `es`.
- **Keying model**: Simplified Chinese UI strings are used directly as keys (`$t('设置')`). When `locale === 'zh-CN'` and a key is absent from `zh-CN.json`, `translate()` returns `source` verbatim.
- `zh-CN.json` (26 KB, 391 keys) only holds ~30 real overrides (dot-keys, backend status codes, `Jev` → `决策模型` copy remaps) plus 361 redundant identity entries.
- `en/ja/ko/es/zh-TW.json` (~200–260 KB each) hold all **2,591 keys** and must maintain strict key parity (`tests/i18n.test.ts` fails if keys diverge or CJK appears in `en.json`).
- **Backend error translation**: On startup, `i18n.ts` compiles regexes from every `{value\d+}` key in `en.json` to translate already-interpolated Chinese errors returned from Rust.

---

## 5. Frontend Test Infrastructure (`tests/`, `vitest.config.ts`)

- **Vitest 5.0.4** (`setupFiles: ['./tests/setup.ts']` forces reduced motion, resets locale to `zh-CN`, sets `sag.onboarding.seen = '1'`).
- **147 test files**:
  - **103 `happy-dom`** component tests (mounting real `App.svelte` / `Settings.svelte` / widgets with mocked Tauri `invoke`).
  - **10 `jsdom`** tests (`large-document-reader`, `large-reader-outline`, `markdown-html`, `math-rendering`, `mermaid`, `note-import`, `reader-viewport-anchor`, `source-piece-search`, `app-update-notes`, `i18n`).
  - **18 `node`** unit tests (domain, graph-layout, text-matches, performance, clipper).
  - **E2E**: Playwright real-browser desktop + 390px mobile suite (`tests/web-service-browser.cjs` driven by `tests/web-service-e2e.py`), plus Python HTTP/Jev/bundle suites.
- **Fast iteration tip**: `npm test` triggers `"pretest": "npm run build:clipper"` (which runs `npm ci` inside `browser-extension/`). Run targeted UI checks directly with:
  ```powershell
  npx vitest run tests/<target>.test.ts
  npm run check
  ```

---

## 6. Prioritized Optimization & Experiment Targets

### A. High-Value UX Friction (User Experiment Candidates)
1. **In-chat conversation navigation & concurrency**:
   - No conversation switcher inside active threads (`ConversationSidebar.svelte` is unmounted; `.recent-conversations` & `HistorySearch` only exist on the empty Ask home screen).
   - `askBusy` locks out switching threads, starting a new chat, and editing earlier turns.
2. **Streaming disclosure & composer persistence**:
   - `AnswerProcess.svelte` (`$: open = !answering`) and `Reasoning.svelte` (`$: open = running`) force-collapse panels even after the user manually expands them.
   - Model switching inside `ReasoningControl.svelte` updates `settings.answer.model` in memory (`App.svelte:1097`) without calling `saveSettings`, so it resets on reload or `settings-changed`.
3. **Search workbench consistency**:
   - `deep_search` opens `SearchSummary` by default while `search` opens the first file; collapsing `SearchSummary` inside `.search-preview.showing-summary` leaves a blank right pane.
   - Pressing `Escape` while reading a search result toggles back to `SearchSummary` (`App.svelte:1040`).
   - Switching `searchMode` immediately executes a query (`App.svelte:744`), firing a Jev LLM call without confirmation when switching to `深入`.
4. **QuickSearch polish**:
   - Retains stale `hits`/`searched` across hide/reopen; caps at 10 results without showing total/overflow; `Escape` closes the window instead of clearing non-empty input first.
5. **Reader & Editor parity**:
   - **Math gap**: `mathExtensions` (`src/lib/math.ts`) is missing from `RichEditor.svelte:40`, so small Markdown files opened in view-first mode display raw `$...$` LaTeX even though Search Preview and `LargeDocumentReader` render KaTeX.
   - `DocumentFold` is coupled to `RichEditor` DOM and unavailable on large docs (>100 KB).
   - Large Markdown opened with `editor_open_mode === 'edit'` bypasses virtualization and mounts full ProseMirror synchronously.
6. **Explore Graph usability**:
   - Right preview shows raw `body.slice(0, 1800)` including YAML frontmatter & Markdown syntax.
   - No zoom-threshold labels, no edge hover highlight (`enterEdge`/`leaveEdge`), no keyboard navigation, and strength slider doesn't re-layout or update node degree sizes.

### B. Perceived Performance & Jank Bottlenecks
1. **Chat streaming hot path**: Every `query-progress` delta runs `JSON.stringify` (`answerKey`) + synchronous full-answer Tiptap `renderAnswer()` + `DOMPurify` + `DOMParser` without `rAF`/debounce. `Reasoning.svelte` also re-parses full Markdown per delta; `ChatImageGrid` and `hydrateImages` call `load_image` sequentially; running `ToolCall` spawns 100ms `setInterval`s.
2. **Search preview find remount**: `{#key `${previewRequest}:${previewFindOpen}:${previewFindTerm}`}` (`App.svelte:1144`) tears down and remounts `LargeDocumentReader` (losing measured heights, outline cache, and DOM window) on every Find toggle/submit.
3. **Triple concurrent `get_index_status` polling**: `App.svelte` (1s active), `LibraryStats.svelte` (1.5s unconditionally even when idle), and `IndexDetails.svelte` (600ms active / 5s idle) poll independently instead of sharing one store.
4. **Explore Graph per-click/per-frame overhead**: `ExploreGraph.svelte:108` recomputes `overviewEdges()` (full sort + Kruskal Union-Find) and key string allocation on every node click and slider tick; `nodeReducer` recomputes `graphFolderColor()` every frame.
5. **Editor & Library scaling**: `RichEditor` runs `editorMatches` over all textblocks on every keystroke while `searchTerms` is set; `DocumentOutline` runs un-debounced `querySelectorAll` + `getBoundingClientRect` on every `MutationObserver` tick; `LargeDocumentReader:indexMatches` calls `DOMParser` redundantly on already-source pieces; `Tree` & `LibraryWorkspace` are non-virtualized and recompute `folderAttention()`/`conversionByPath.get()` repeatedly per row.

### C. Foundational CSS & Architecture Fixes (Unblock Fast Prototyping)
1. **Fix `.ui-switch` / `.ui-checkbox` whitelist bug (`src/components/ui/controls.css:19,24`)**: Currently scoped to `:is(.settings-window, .mcp-dialog, .chat-import, .chat-import-schedule, .agent-artifacts)`, breaking `<Switch>` styling in portaled modals like `NoteImport`, `MineruSettings`, and any new experiment modal.
2. **Consolidate tokens & z-index**: Merge `native.css`'s token overrides back into `tokens.css`, introduce semantic `--z-*` tokens, and prune dead `prototype.css` rules (`.variant-b`/`.variant-c`/`.prototype-switcher`).
3. **Promote `ui/Button` & `ui/Checkbox` and normalize raw form inputs** in `OnlineImport`, `ApifyImport`, and `NoteImport`.
4. **Incrementally carve `App.svelte` state into focused stores/controllers** (indexing store, search workbench controller, chat streaming store) before running parallel UI experiments.
