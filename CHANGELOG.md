# 更新日志 / Changelog

## 1.3.0

- 新增端到端加密的私密文件夹同步，支持单向和双向同步。默认每小时同步，也可手动同步。
- 文件分享升级为端到端加密，优化分享与接收体验。
- 优化文件管理、批量操作及笔记状态显示。
- 提升本地决策模型兼容性。

### English

- Sync private folders across devices with end-to-end encryption. Choose one-way or two-way sync, hourly by default or manually.
- File sharing now uses end-to-end encryption, with simpler ways to send and receive files.
- Improved file management, bulk actions, and note status indicators.
- Improved compatibility with local decision models.

## 1.2.0

- **定时任务**支持结合本地资料、网页和 MCP 工具生成报告，可在对话中创建、编辑任务和查看进度。
- **对话**支持使用技能、保存图文笔记和编辑文件。生成时可将新消息排队或用它引导当前任务，长对话支持自动和手动压缩。
- **图片解析**支持单独使用 MinerU、Docling 或视觉模型，也可由 MinerU 或 Docling 先提取文字和表格，再由模型补充画面描述。
- 桌面端新增**批量导入网页链接**。在文件夹中选择「新建文档 → 导入链接」，即可将多篇网页保存为 Markdown，并下载正文配图。
- **问答会话**按时间分组，滚动时分批加载。支持搜索全部会话、批量删除和撤销删除，对话右上角新增「新会话」按钮。
- 客户端、API 和 MCP 的**搜索结果**保持一致，重复搜索更快。
- **本地决策树**在快速搜索中优化结果排序，在深入搜索中筛选相关片段。

### English

- **Scheduled tasks** can combine local files, web pages and MCP tools in one report. Create, edit and track tasks in desktop chat.
- **Chat** now supports skills, saving illustrated notes, and editing files. Queue a new message or use it to steer the current task. Long chats can be compacted automatically or manually.
- **Image parsing** can use MinerU, Docling, or a vision model on its own. In combined mode, MinerU or Docling extracts text and tables first, then the model adds missing visual details.
- **Import multiple web pages** on desktop. Open a folder and choose **New document → Import links** to save each page as Markdown and download its images.
- **Q&A conversations** are grouped by date and load in batches as you scroll. Search all conversations, delete several at once, or undo a deletion. Select **New chat** in the upper right to start a new conversation.
- **Search** results are now consistent across the app, API, and MCP, and repeated searches are faster.
- A **local decision tree** ranks quick search results and selects relevant passages for deep search.

## 1.1.2

- 桌面端调用 **MCP 工具**时可选择「始终允许」，今后该服务已启用的工具无需重复确认。
- 侧栏的**索引状态条**精简为一行，点击可查看进度、失败原因并重试失败文件。
- 侧栏底部新增**更新按钮**，点击即可下载新版并查看进度，校验通过后自动安装并重启。

### English

- Choose **Always allow** when approving an **MCP tool** on desktop to skip future prompts for all enabled tools on that server.
- The sidebar now shows **indexing status** on one line. Click to view progress, check errors, and retry failed files.
- Use the new **update button** at the bottom of the sidebar to download an update and track its progress. The app installs the verified update and restarts automatically.

## 1.1.1

- 新增 **20 款文档主题**，包括论文、公文和工作报告样式，支持导入 Typora 主题和自定义 CSS。
- 在 **Markdown 预览**中点击 Aa 即可切换主题、字号和三档窗口宽度，与外观设置同步。
- **MCP** 新增 `show-image`，可直接查看授权目录内的图片，包括 Markdown 引用的配图。
- **CLI 和 MCP** 可通过 `sag find` 和 `find-files` 按名称或扩展名查找文件和文件夹，图片无需单独索引。
- 更新**快速入门**，介绍数据导入、网站订阅、笔记、搜索和问答。
- 修复 **MinerU** 转换稿中部分 HTML 表格显示异常的问题。
- 修复切换明暗模式后订阅目录显示为空的问题，问答图片下方不再显示自动生成的哈希文件名。

### English

- Choose from **20 document themes**, including academic papers, official notices, and reports. Import Typora themes or customize the CSS.
- Select Aa in a **Markdown preview** to change the theme, font size, or window width. The three width options and other preferences stay in sync with Appearance settings.
- The new **MCP** tool `show-image` opens images in authorized folders, including images linked from Markdown.
- Use `sag find` in the **CLI** or `find-files` in **MCP** to find files and folders by name or extension. Images need no separate index.
- The updated **Quick Start** covers data imports, website subscriptions, notes, search, and Q&A.
- Fixed incorrect rendering of some HTML tables in documents converted by **MinerU**.
- Fixed subscription folders appearing empty after switching between light and dark modes. Q&A now hides auto-generated hash filenames below images.

## 1.1.0

- **文件管理**支持多选、拖放、复制、剪切、粘贴和目录内搜索。
- 统一了文件和文件夹的**移除与删除**操作，移除后可右键重新添加到知识库。
- 优化了**大目录加载**，复制和移动文件时可复用已有索引。
- **文档预览**支持直接打开原文件，精简了阅读工具栏。
- **图片查看器**支持左右拖动切图，优化了缩放和切换体验。
- **首页标签栏**支持在设置中拖动排序。
- **定时任务**支持定位结果文件和单独删除结果记录。
- 可在**发现**中下载单篇文章，也可从文件夹直接管理已发布的网站。
- 补充了 **Linux 和 NAS** 存储配置及知识库迁移指南。

### English

- **File management** now supports multi-select, drag and drop, copy, cut, paste, and in-folder search.
- **Removal and deletion** work the same way for files and folders. Right-click a removed item to add it back to the library.
- **Large folders** load more efficiently. SAG Wiki can reuse existing indexes when you copy or move files.
- **Document previews** have a simpler reading toolbar and a shortcut to open the original file.
- The **image viewer** supports swiping between images, with smoother zooming and transitions.
- Drag **home tabs** in Settings to reorder them.
- **Scheduled tasks** let you locate output files and remove individual result entries.
- Download individual articles in **Discover** and manage published sites directly from their folders.
- The **user guide** now covers Linux and NAS storage setup and library migration.

## 1.0.5

- 新增**划选摘录**。阅读时选中文字即可提问或保存摘录。同一份资料的摘录汇总到一个 Markdown 文件，可在原文高亮处补充想法，原文件保持不变。
- 编辑 Markdown 时，输入 `@` 可搜索并引用文件或段落，也可以粘贴复制的引用。手动插入的引用按正文顺序自动编号。点击问答笔记中的引用编号可定位原文。
- 新增**文档结构导图**，在本地按 Markdown 标题生成，无需调用模型。可在导图中增删标题、编辑正文，调整标题和正文的文字格式，保存后写回原文件。
- 桌面端支持**知识库备份与恢复**，可迁移设置、索引、问答记录和定时任务，按需附带已索引的原文件、转换缓存和模型密钥。附带密钥时必须设置备份密码。
- Markdown 支持**弹窗预览**。点击「编辑」可展开为完整编辑器，保存后回到预览。查看转换稿时，点击右上角的 ↗ 可打开原文件。
- 文件页新增**网格视图**，可浏览图片缩略图。切换文件夹后沿用上次选择的列表或网格视图。
- 网页问答可调用主机为当前模型启用的 **MCP 工具**。关闭访问码后，能访问网页的访客也可调用这些工具。
- 自定义决策模型可勾选「直接使用填写的地址」，保留完整接口路径。默认仍会自动补全地址。

### English

- **Highlight and save excerpts** or ask a question about selected text as you read. Excerpts from the same source go into one Markdown file. Click a highlight to add a thought without changing the source file.
- Type `@` in the Markdown editor to find and cite a file or passage, or paste a copied reference. Manual references are numbered in order of appearance. Click a citation in a Q&A note to jump to the source passage.
- The new **document map** uses Markdown headings to build an outline locally without a model. Add or remove headings, edit section text, format headings and body text, and save changes to the original file.
- **Back up and restore a knowledge base** on desktop, including settings, the index, conversations and scheduled tasks. You can include indexed source files, the conversion cache and model API keys. Including keys requires a backup password.
- **Preview Markdown** in a dialog. Select **Edit** to expand the preview into the full editor and save to return to the preview. When viewing a converted document, click ↗ to open the original file.
- **Grid view** shows image thumbnails in Files. SAG Wiki remembers your last choice of list or grid view across folders.
- Web chat can use **MCP tools** enabled on the host for the selected model. When the access code is off, anyone who can reach the web app can use those tools.
- Select **Use URL as entered** for a custom decision model to keep the full endpoint path. Automatic URL completion remains the default.

## 1.0.4

- 桌面端支持右键**重命名文件夹**。本地文件夹改名后，索引和定时任务中的路径会自动更新，无需重新添加文件夹。
- 修复附图提问时，模型检索知识库可能导致回答中断的问题。
- 修复 Windows 发布网站和 RSS 时，无法读取 Markdown 中用相对路径引用的本地图片的问题。

### English

- On desktop, right-click a local folder and choose **Rename**. SAG Wiki updates the index and scheduled task paths automatically, so you don't need to add the folder again.
- Fixed an issue that could interrupt answers when the model searched the knowledge base with a photo attached to the question.
- Fixed an issue on Windows that prevented websites and RSS feeds from including local images referenced by relative paths in Markdown.

## 1.0.3

- 新增**定时任务**，可定期汇总指定文件夹中的资料，生成带配图的 Markdown 报告。支持自定义模板和流式试写。
- CLI 新增 `sag read` 命令，MCP 新增 `read` 工具。可根据搜索结果中的路径和行号分段读取已索引文档，按需继续读取下一页。
- 在「设置 → 通用」中可勾选首页显示的标签，并从中选择启动页面。至少保留一个标签。隐藏「任务」或「发现」后，定时任务和订阅同步照常运行。
- 桌面端进入文件夹后，可在「新建文档」旁或通过右键菜单新建子文件夹。设置任务的资料文件夹和保存位置时，也可直接在文件树中新建子文件夹。
- 问答、搜索总结、任务试写和运行记录支持**费用预估**，可在「模型设置」中开启。

### English

- **Scheduled tasks** turn files from selected folders into illustrated Markdown reports on a schedule. You can save custom templates and preview drafts as they stream.
- The new `sag read` CLI command and MCP `read` tool let you use paths and line numbers from search results to read indexed documents a page at a time.
- In **Settings → General**, choose which tabs to show and which one opens at startup. At least one tab must remain visible. Scheduled tasks and subscription sync continue when you hide Tasks or Discover.
- On desktop, open a folder and create a subfolder next to **New document** or from the context menu. You can also create subfolders in the folder tree when choosing task sources and destinations.
- Enable **Cost estimates** in **Model settings** for answers, search summaries, trial drafts and task runs.

## 1.0.2

- 修复 CLI 同时添加父文件夹和子文件夹时，偶尔误报文件夹已移除的问题。
- 桌面端可将单个文件移入回收站。使用访问码登录后，可在 Web 工作区删除文件、清空文件夹或删除整个文件夹。API 密钥需要单独授予删除权限。([#251](https://github.com/Zleap-AI/SAG-Wiki/issues/251))
- 网页访问码仅可在主机上管理。匿名访客无法修改设置或管理 API 密钥。
- 深入搜索时，主窗口分两行显示当前步骤和耗时，多轮检索或分批评分时还会显示轮次和批次进度。([#247](https://github.com/Zleap-AI/SAG-Wiki/issues/247))
- 可从图片预览直接查看已索引的 Markdown 转换稿，修复 MinerU 识别开关的显示问题。([#254](https://github.com/Zleap-AI/SAG-Wiki/issues/254))
- **深入检索**按选定范围计算扩词权重和候选排序，减少小范围检索的重复统计，避免其他目录的内容影响结果。([#249](https://github.com/Zleap-AI/SAG-Wiki/issues/249) · [#250](https://github.com/Zleap-AI/SAG-Wiki/issues/250))
- 修复 DeepSeek 在检索或阅读资料后因缺少思考内容而返回 HTTP 400 的问题。
- 问答时检测模型持续重复的思考内容。支持关闭思考的服务会保留已有检索结果，临时关闭思考并重试一次。

### English

- Fixed an intermittent CLI error that reported a folder as removed when adding a parent and child folder at the same time.
- Move individual files to the system trash on desktop. Sign in with a web access code to delete files, empty folders or remove entire folders in the Web workspace. API keys require a separate deletion grant. ([#251](https://github.com/Zleap-AI/SAG-Wiki/issues/251))
- Manage web access codes on the host only. Anonymous visitors can no longer change settings or manage API keys.
- Deep search now shows the current step and elapsed time on two lines in the main window, with round and batch progress when applicable. ([#247](https://github.com/Zleap-AI/SAG-Wiki/issues/247))
- Open indexed Markdown conversions directly from image previews. Fixed the alignment of the MinerU recognition switches. ([#254](https://github.com/Zleap-AI/SAG-Wiki/issues/254))
- **Deep search** now uses the selected scope for query expansion and candidate ranking. It reuses statistics for narrow searches and keeps changes in unrelated folders from affecting those calculations. ([#249](https://github.com/Zleap-AI/SAG-Wiki/issues/249) · [#250](https://github.com/Zleap-AI/SAG-Wiki/issues/250))
- Fixed a DeepSeek HTTP 400 error caused by missing reasoning after a search or document read.
- Q&A now detects repeated reasoning across models. On supported services, SAG Wiki keeps the search results and retries once with thinking off.

## 1.0.1

- **新增「发现」页面**（自 1.0.0 起可用）。浏览近期资讯，按分类查找网站。订阅后，文章会自动保存到本地，方便离线阅读、搜索和提问。
- **优化检索性能**，缩短搜索和问答时的检索等待时间。

### English

- **New Discover page** (available since 1.0.0). Browse recent stories and find websites by category. Subscribe to save articles locally for offline reading, search, and Q&A.
- **Faster retrieval** reduces wait times in Search and Q&A.

## 1.0.0

- **大模型并行解析 PDF**：选用问答模型时，可在文件设置中将同一份 PDF 的并行页数设为 1–4。索引详情显示正在识别的页码，结果按原页序合并。
- **发现**：新增发现页，支持浏览近期资讯、分类网站和搜索订阅源，根据语言自动匹配中英文内容。
- **发布网站**：支持将本地 Markdown 文件夹发布为网站和 RSS，提供简洁列表、图文博客、知识库三种主题，支持自定义图标、密码保护和专属订阅链接，每小时自动同步文件的新增、修改和删除。
- **订阅网站**：订阅的文章和图片自动保存到本地，支持离线阅读、搜索和问答，每小时增量同步，保留用户已编辑的内容。
- **本地文件预览**：支持直接预览 PDF 原始排版、图片、音视频及常见文档，未索引的文件仍以灰色显示。
- **文件排序**：支持按名称或修改时间排序。订阅和已发布的文件夹默认显示最近更新的文件，子文件夹按其中最近修改的文件排序。
- **文件夹管理**：移除文件夹时可同时将原文件移入系统废纸篓或回收站。
- **数学公式渲染修复**：修复多编号公式、OCR 识别异常及 HTML 表格内数学公式的显示问题。
- **长文档与 Markdown 问答配图优化**：MinerU 单文档配图上限提升至 4,000 张，改善长文档配图缺失、图注错配和 Markdown 引用图片遗漏的问题。
- **配置迁移**：可将应用设置、模型密钥、网站管理密钥和订阅凭证导出为备份，在新电脑导入。密码保护可选。
- **模型设置支持自定义请求头**：问答模型和 Jev 模型卡片可填写额外的请求头（每行一个 `名称: 值`），用于要求 `x-opencode-session` 等协议头的第三方兼容接口；请求头随问答、测试连接、获取模型列表和图片解析发送，网页端不可见也不可修改。
- 自建 Luna 决策模型可以使用完整的 `/v1/decisions` 地址测试连接，并为检索结果评分。([#238](https://github.com/Zleap-AI/SAG-Wiki/issues/238))

### English

- **Concurrent PDF parsing with answer models**: choose 1–4 pages to recognize at once in File settings. Index details show which pages are being recognized, and results are merged in their original page order.
- **Discover**: Browse recent stories, explore websites by category and search for feeds, with content recommendations tailored to Chinese and English users.
- **Website publishing**: Publish local Markdown folders as websites with RSS. Choose from three themes, customize icons, set passwords and create dedicated subscription links. File changes sync hourly.
- **Website subscriptions**: Save articles and images locally for offline reading, search and Q&A. Hourly incremental updates preserve local edits.
- **Local file previews**: Preview original PDF layouts, images, audio, video and common documents. Unindexed files remain gray.
- **File sorting**: Sort by name or modification time. Subscribed and published folders show the newest files first by default. Subfolders are ordered by the most recently modified file inside them.
- **Folder management**: Optionally move original files to the system trash when removing a folder.
- **Math rendering fixes**: Improved rendering of multi-tag equations, OCR-generated formulas and equations inside HTML tables.
- **Figure retrieval improvements**: Increased the MinerU limit to 4,000 figures per document and improved figure retrieval and caption matching for long documents and Markdown files.
- **Configuration transfer**: Back up app settings, model keys, site management keys and subscription credentials and import them on another computer. Password protection is optional.
- **Custom request headers in model settings**: the answer and Jev model cards accept extra request headers (one `Name: Value` per line) for OpenAI-compatible services that require headers such as `x-opencode-session`; the headers are sent with answers, connection tests, model list fetches and image parsing, and the web client cannot read or change them.
- Self-hosted Luna decision models now support connection tests and retrieval scoring when configured with a full `/v1/decisions` endpoint. ([#238](https://github.com/Zleap-AI/SAG-Wiki/issues/238))

## 0.4.10

- **问答与引用展示来源图片**：MinerU、Docling 解析的 PDF、Word 等文档会保留图表，回答按引用顺序列出相关图片并标注来源和页码；点击可放大浏览，引用原文顶部也会显示片段图片。
- **Markdown 本地图片进入回答**：源文档中的相对路径图片会显示在回答的图片来源中；外部链接图片仍然不会自动加载。
- **图片与转换结果同批发布**：图片保存在转换目录旁的 `.sag-figures`，与正文一起发布和清理；回答引用过的图片另存应用数据目录的私有副本，清空对话或清除所有数据时一并删除。
- **笔记保留引用图片**：保存为笔记时，引用的图片复制到笔记旁的 `.assets` 目录，并在正文后列出，笔记可单独阅读。
- **问答附图内嵌模式与流式实时显示**：插图默认按编号或引用位置内嵌到对应段落和表格下方，可在「设置 → 问答设置 → 插图显示」切换至文末图库；回答流式输出期间实时显示引用图片，内嵌模式随段落、列表项与表格完成即时落位且保持平滑不闪烁。
- **本地 MinerU 命令行解析**：文档解析设置新增“本地 MinerU”选项，无需密钥或上传文件即可调用本机 MinerU 4（`mineru-kit`）与 MinerU 2/3（`mineru`）解析文档，自动识别命令代际并复用本地图片资源管理；网页端禁止修改或测试本机命令。
- **大型 Markdown 文档渐进阅读**：从文件列表以查看模式打开大型 Markdown 文档时改用渐进阅读器按需加载，点击编辑时再加载富文本编辑器且不重复读取正文。
- **单文件重新索引与导入文件**：文件列表支持对单个文件强制重新解析与索引（保留健康索引直至替换完成），支持直接向已加入的文件夹或子目录导入本地文件，同时增强服务通信帧容错与 Windows 图片路径兼容。
- **数学公式渲染与文档编辑修复**：打开 Markdown 文档的查看与编辑模式现在直接渲染行内与独立数学公式（编辑模式下双击可原地修改 TeX 并保留原分隔符）；修复了问答与阅读视图中带尾随编号/标点的公式跨段吞并、行内 `$$…$$`/`\[…\]`、`$ … $`、数字公式、有序列表和表格内公式、`<…>` 原文保护误转代码块、大文档公式段落回退源码以及搜索高亮破坏公式结构等问题。
- **思考过程保持稳定**：推理模型在思考阶段重复返回空正文增量时，界面不再在“思考中”和“正在生成回答”之间反复切换，当前思考块保持展开，不再反复收起和重放展开动画。
- **长对话不再反复压缩上下文**：本轮已取得工具证据、上下文接近预算但仍能容纳时，应用停止继续检索并依据已有证据作答，不再把本轮证据压成摘要后重新检索，减少问答等待时间。
- **MCP 工具参数恢复与大结果分页**。SAG 在确认前检查工具参数是否为 JSON 对象，格式有误时把原因交给模型修正。外部 MCP 的大结果先返回预览，符合大小限制的完整结果会保存在本地，供模型按需分页读取。

### English

- **Figures in answers and citations**: PDFs, Word documents and similar files parsed by MinerU or Docling keep their charts. Answers list the pictures of cited passages in citation order with their source and page; select one to enlarge it, and a cited source shows its figures at the top of the side panel.
- **Local Markdown pictures in answers**: relative images of source documents appear among an answer's figures; external image links are still never loaded automatically.
- **Pictures publish with the converted text**: they live in `.sag-figures` beside converted files and are replaced or removed together with the text. Pictures cited by an answer are also copied into the application data directory and removed when conversations or all data are cleared.
- **Notes keep cited pictures**: saving an answer as a note copies its pictures into an `.assets` folder beside the note and lists them after the answer, so the note reads on its own.
- **Inline figure display and live figure streaming**: Figures appear inline beneath matching paragraphs, list items or tables by default. Choose **Gallery** in **Settings → Chat settings → Figure display** to group them below the answer. Cited figures stream live during answer generation—appearing in the gallery immediately and promoting inline beneath settled blocks without flicker or reloads.
- **Local MinerU CLI parsing**: document parsing settings add a **Local MinerU** provider that runs locally installed MinerU 4 (`mineru-kit`) or MinerU 2/3 (`mineru`) without API keys or cloud uploads, with automatic generation detection and shared local figure storage; web clients are blocked from modifying or testing local commands.
- **Progressive reading for large Markdown files**: opening large Markdown files from the Files view in view mode now uses the progressive reader and defers `RichEditor` initialization until editing is requested without re-reading the document.
- **Per-file reindexing and file import**: files can be individually re-converted and reindexed without erasing healthy index entries, local files can be imported directly into registered folders and subfolders, and wire framing resilience plus Windows figure path handling are improved.
- **Math formula rendering and Markdown editor fixes**: opening Markdown files now renders inline and display formulas in both View and Edit modes (double-click in Edit mode to edit TeX in place while preserving delimiters); fixed cross-block swallowing on display formulas with trailing tags or punctuation, inline `$$…$$`/`\[…\]`, inner-spaced `$ … $`, numeric inline math, formulas inside ordered lists and tables, angle-bracket expressions inside display math, large-document source fallback on math-heavy sections, and search highlights mutating KaTeX markup.
- **Steady thinking panel**: when a reasoning model repeats empty content deltas during the thinking phase, the interface no longer flips between "thinking" and "generating answer" on every chunk, and the current thinking block stays open instead of collapsing and replaying its animation.
- **No repeated compaction in long turns**: when a turn already has tool evidence and the context is close to the budget but still fits, the app stops retrieving and answers from that evidence instead of summarizing the evidence away and fetching the same files again, reducing the wait for an answer.
- **MCP argument recovery and large results**. SAG checks that tool arguments are a JSON object before requesting confirmation and reports invalid arguments to the model for correction. Large external MCP results are previewed first, with eligible full results saved locally for paginated reads.

## 0.4.9

- 新增 **按名称搜索**。在桌面端和网页端输入部分文件名或文件夹名，即可找到尚未索引正文的文件、压缩包和空文件夹。结果支持分页，可直接打开文件夹或预览文档和图片。
- **快速搜索**同时匹配名称和已索引的正文。同一文件只显示一次，正文命中优先。桌面端的全局快捷搜索也可以查找文件名和文件夹名，并预览仅名称匹配的文档和图片。
- **索引分批写入**。扫描和更新文件夹索引时，每批最多写入 32 个文件，减少逐个写入的开销。已写入的结果可立即搜索，等待刷新的文件继续使用原索引。
- **长文档索引**的默认正文准备上限从 64 MiB 提高到 128 MiB。长文档超出首次分配的内存时，索引会在总预算内增加分配并重试一次。
- **照片识别兼容性**得到改善。`.jpg` 文件实际保存为 PNG 或 HEIC 时，也能按真实格式解析。超过 8000 万像素的照片可使用系统图像转换工具先缩小，再解析。

### English

- **Search by name** on desktop and web finds files and folders using part of their names, including archives, empty folders, and files whose contents have yet to be indexed. Browse paginated results, open folders directly, and preview documents and images.
- **Quick search** matches names and indexed content, lists each file once, and shows content matches first. The desktop search shortcut also finds file and folder names and previews documents and images that match by name alone.
- **Batched index writes** reduce database overhead by saving up to 32 files at a time during folder scans and index updates. Each saved batch is searchable immediately, and files awaiting an update remain searchable through their existing index entries.
- **Long document indexing** raises the default limit for prepared text from 64 MiB to 128 MiB. If a long document exceeds its initial memory allocation, indexing retries once with a larger allocation within the total budget.
- **Photo format detection** uses the file content, so a `.jpg` containing PNG or HEIC data can be parsed. Photos above 80 megapixels can be resized with a system image converter before parsing.

## 0.4.8

- **MCP 知识库接入**：MCP 客户端会收到只读使用说明；`folders` 支持 `limit` / `offset` 分页，大型目录不再一次返回全部子文件夹。
- **移除与恢复单个文件**：桌面端、网页端和 CLI 均可从知识库移除单个文件，原文件保留在原位置。重启服务或重建索引后，该文件仍会被排除。可在文件设置中恢复，或用 `sag add` 指定同一文件路径恢复并重新索引。
- **CHM 帮助文档**：`.chm` 文件直接加入即可搜索和问答，默认开启，无需先转换成 EPUB 或下载组件。目录层级保留为文档标题，没有目录的 CHM 按首页和链接顺序整理；支持 GBK、Big5 等旧编码，插图暂只保留替代文字。
- **Windows 系统 OCR 兜底**：未安装 Docling 时，可对 PDF 中少量扫描页使用 Windows 系统 OCR；单份文档最多 20 页，纯扫描超过 8 页时回退 Docling。只识别文字，不重建版面、表格或公式；安装 Docling 后可手动重新索引升级。
- **照片多模态解析**：新增独立开关，可用所选问答模型解析 JPG、PNG、WebP、GIF、BMP、TIFF 和 HEIC/HEIF 照片，PDF 仍按优先解析方式处理；默认图片提示词补充场景、主体、可见细节与图表描述，便于语义检索。
- **聊天照片提问**：桌面端和网页端问答框支持粘贴、拖入或选择照片，每轮最多 4 张；网页端先上传到运行服务的主机。照片随问题交给支持图片输入的问答模型，并保留缩略图供回看。
- **部分索引目录可用与状态提示**：文件夹因个别超大文件或监听上限处于部分索引状态时，CLI 仍可检索已索引文档，并在输出与错误流中提示跳过文件数。
- **并行与预过滤精准匹配**：`sag -F` 与 `-E` 改用并行遍历、整文件预过滤与行级匹配，单次最大返回条数提升至 10000。
- **扩展文件类型与自定义扩展名**：内置支持 SystemVerilog、Verilog、Hjson、FuseSoC 等硬件与系统代码格式及常见无后缀构建文件，`sag add --types` 支持任意有效纯文本扩展名并自动过滤二进制文件。
- **CLI 本地快速检索与原生 stdio MCP**：`sag` 新增 `--fast` / `--mode`（本地 FTS5 零模型检索）与 `--hops` 跳数控制；新增 `sag mcp --stdio` 本地接入命令及 MCP `match` 工具。
- **代码符号检索与精准切片**：代码文件按函数、结构体、类与模块声明切片并保留符号标题，同时索引驼峰、下划线子词与相对路径。
- **PDF 按页选择性 OCR 与决策结果缓存**：混合 PDF 仅对需要 OCR 的页面抽取子集并回拼；重复决策检索按索引版本与鉴权配置缓存结果，并支持可配置的 Hop-0 早停阈值。

### English

- **MCP knowledge-base access**: MCP clients receive read-only usage instructions, and `folders` supports `limit` / `offset` pagination so large directories no longer return every subfolder at once.
- **Remove and restore individual files** from the knowledge base on desktop, web, or the CLI. The original file stays in place and remains excluded across restarts and reindexing. Restore it from **File settings** or run `sag add` with the same file path to index it again.
- **CHM help files** can be added directly for search and answers, enabled by default with no EPUB conversion or component download. The table of contents becomes the heading structure, CHM files without one follow the home page and its links, and legacy encodings such as GBK and Big5 are supported. Images keep only their alternative text for now.
- **Windows system OCR fallback** recognizes a few scanned PDF pages when Docling is unavailable: up to 20 pages per document, with pure scans over 8 pages falling back to Docling. It recognizes text only, without rebuilding layout, tables or formulas; install Docling and reindex to upgrade later.
- **Photo parsing with a vision model** adds an independent switch for JPG, PNG, WebP, GIF, BMP, TIFF and HEIC/HEIF photos while PDFs keep the preferred parser. The default image prompt now describes the scene, main subjects, visible details and charts for semantic search.
- **Ask about photos in chat**: the desktop and web composers accept pasted, dropped or selected photos, up to four per turn; the web workspace uploads them to the host first. Photos are sent to a vision-capable answer model with the question and stay available as thumbnails.
- **Searchable partial indexes with warnings**: When a folder is partially indexed due to oversized files or watcher limits, the CLI can still search all indexed documents and reports skipped-file warnings in JSON output and stderr.
- **Parallel prefiltered exact and regex matching**: `sag -F` and `-E` now use parallel traversal with whole-file prefiltering and raise the maximum result limit to 10,000.
- **Expanded file types and custom extensions**: Added built-in support for SystemVerilog, Verilog, Hjson, FuseSoC, and common extensionless build files; `sag add --types` accepts any valid plain-text extension with NUL-byte binary sniffing.
- **Fast local CLI search and stdio MCP**: Added `--fast` / `--mode` (local FTS5 search without a decision model) and `--hops` hop control to `sag`, along with `sag mcp --stdio` and the MCP `match` tool.
- **Code-aware tokenization and symbol headings**: Source files are chunked along function, struct, class, and module declarations with symbol headings, alongside camelCase/snake_case sub-tokens and relative-path titles.
- **Selective per-page PDF OCR splicing and decision cache**: Mixed PDFs send only OCR-needed pages and splice results back into page markers; repeated decision searches cache results per index version and credential config with optional Hop-0 early exit.

## 0.4.7

- **表格与公式检索**：Markdown 和 HTML 表格按完整行索引并保留表头，点击表格引用可高亮对应行；多行公式保持完整，阅读器支持 `align`、`equation` 等公式块。升级后会在后台重建 Markdown 和 HTML 索引。
- **Agent 聊天记录搜索**：命中导入的提问时，直接定位到同一轮的回答。
- **添加文件夹时切换磁盘**：新增位置菜单，可快速跳到常用目录和本机各磁盘，路径栏支持直接粘贴路径。
- **CLI 多目录搜索**：`sag` 可重复使用 `--path`，一次搜索多个目录并统一排序（#196）。
- **思考强度浮层**：优化滑块样式，恢复默认按钮只在需要时显示，点击有动画反馈。

### English

- **Table and formula search** indexes Markdown and HTML tables by complete rows with their headers, and table citations highlight the cited row. Multiline formulas stay intact, and the reader renders `align`, `equation` and similar blocks. Markdown and HTML indexes are rebuilt in the background after upgrading.
- **Agent chat search** opens the reply from the same turn when a search matches an imported question.
- **The Add folder dialog** has a location menu for common folders and every drive on this computer, and the path field accepts pasted paths.
- **`sag` searches several directories at once** when `--path` is repeated, with a single ranking (#196).
- **The reasoning effort panel** has a refined slider, and its reset button appears only when needed and animates when clicked.

## 0.4.6

- **文档默认查看**：配置中没有记录打开方式时，已有文档默认进入查看模式。升级后沿用旧版记录的模式，可在“设置 → 通用”切换。新建文档直接编辑；从查看进入编辑后，保存会返回查看。转换文档的编辑入口标注为“编辑转换稿”。
- **回答来源卡片**：可在“设置 → 问答设置”关闭回答底部的来源卡片，正文引用和模型生成的来源文字继续保留。保存设置后生效，重启后仍会保留。转换 PDF 的卡片根据转换信息显示原文件名。
- **Chrome / Edge 网页剪藏**：直接保存到文件夹时，剪藏窗口按实际写入结果显示状态。即使扩展无法记录错误，窗口仍会显示原始保存错误。
- **Windows x64 文档组件**：选择“通过命令行安装”时使用 `docling-parse 7.27.1`，修复中文用户目录下无法读取 PDF 解析资源的问题。

### English

- **Documents open in view mode by default** when no document mode is stored. Upgrading keeps the stored mode, which you can change in **Settings → General**. New documents open for editing. When you start editing from View mode, saving returns you to View mode. Converted documents show **Edit converted text**.
- **Answer source cards** can be hidden in **Settings → Chat settings** while preserving inline citations and source text generated by the model. The setting takes effect when saved and persists across restarts. Source cards for converted PDFs use conversion metadata to show the original filename.
- **Web Clipper for Chrome and Edge**: When saving directly to a folder, the clipping window reports the result of writing the file. It still shows the original save error if extension storage cannot record it.
- **Docling on Windows x64**: **Install via command line** uses `docling-parse 7.27.1` to fix loading PDF parser resources from user folders with Chinese characters.

## 0.4.5

- **文档查看模式**可在「设置 → 通用」设为 Markdown 的默认打开方式，初始设置为编辑。在查看模式下点击右上角的「编辑」可原地修改，保存后回到查看模式。长 Markdown 和 PDF 的 Markdown 转换稿也适用。
- **修复 SAG Wiki 助手的回答流式输出**。配置回答模型后，回答会在生成过程中实时显示。

### English

- **Document view mode** can be set as the default for Markdown in **Settings → General**. Edit mode is the initial default. In view mode, click **Edit** to make changes in place, then save to return to view mode. This also applies to long Markdown documents and Markdown converted from PDFs.
- **Fixed streaming output in SAG Wiki Assistant**. With an answer model configured, the assistant displays the response as it is generated.

## 0.4.4

- **新增 Agent 产物导入功能**，支持归档 Claude Code、Claude Desktop、Codex 和 WorkBuddy 生成的文件。可按文件类型筛选、勾选文件，并为各应用单独开启自动同步。
- **Linux 网页端**支持从服务器已接入的文件夹导入和自动同步 Agent 产物。可以选择交付目录和归档位置，归档后的文件可在文件页查看。
- **聊天记录导入**新增 Claude Desktop 和 WorkBuddy。可预览和选择会话，再按来源保存为 Markdown。工具调用默认隐藏。
- **设置页**调整侧栏分组、间距和颜色，并将重新索引的提示放到操作旁。

### English

- **New agent artifact import** lets you archive files generated by Claude Code, Claude Desktop, Codex, and WorkBuddy. Filter by file type, select files to archive, and enable automatic sync for each app.
- **Linux web workspace** supports importing and automatically syncing agent artifacts from folders already added on the server. Choose the output folder and archive location, then view archived files in the Files tab.
- **Chat history import** now supports Claude Desktop and WorkBuddy. Preview and select conversations, then save them as Markdown grouped by source. Tool calls are hidden by default.
- **Settings** has updated sidebar groups, spacing, and colors. Reindex guidance appears next to the action.

## 0.4.3

- **在线数据源**新增 GitHub、GitLab、钉钉文档、腾讯 ima、API 请求和 Apify。GitHub 和 GitLab 可按分支、目录或单个 Markdown 文件同步。API 请求支持在桌面端和 Linux 网页端通过 GET 或 POST 获取 JSON，选择字段并定时追加到每日 Markdown，可在同一天内按记录 ID 去重，也可选用 AI 清洗。Apify 可在后台运行 Actor，将网页正文或选定字段导入为 Markdown，并按连接设置定时同步。
- **导入入口**统一为「设置 → 数据源」，也可从文件页右键进入。首次在线导入成功后可直达保存目录，默认导入位置在 `sag-wiki/data-sources/` 下按平台和连接组织。
- **网络代理**统一在「设置 → 网络代理」配置和测试。

### English

- **Online data sources** now include GitHub, GitLab, DingTalk Docs, Tencent ima, API requests, and Apify. Sync branches, folders, or individual Markdown files from GitHub and GitLab. On desktop and Linux web, use GET or POST to fetch JSON and append selected fields to daily Markdown files on a schedule, with optional same-day deduplication by record ID and AI cleanup. Apify can run Actors in the background and import web page content or selected fields as Markdown on a schedule for each connection.
- **Data import** is available under **Settings → Data sources** and from the Files context menu. You can go straight to the destination after a first successful online import. Default destinations are grouped by platform and connection under `sag-wiki/data-sources/`.
- **Network proxy** configuration and testing are available under **Settings → Network proxy**.

## 0.4.2

- **快速配置**：未配置回答模型时，问答首页和快速入门提供「快速配置」入口。填入一个 302.AI API Key 并测试通过后，自动配好 qwen3.8-flash 回答模型、jev-latest 决策模型和 302.AI MinerU 解析。新安装的默认回答模型改为 qwen3.8-flash。([PR #188](https://github.com/Zleap-AI/SAG-Wiki/pull/188))
- **网络代理**：新增「设置 → 网络代理」页面，可选跟随系统、自定义或不使用代理。自定义代理支持 SOCKS5 和账号密码，密码只保存在本机；测试连接会报告实际走的线路。([Issue #171](https://github.com/Zleap-AI/SAG-Wiki/issues/171)、[Issue #125](https://github.com/Zleap-AI/SAG-Wiki/issues/125)、[PR #183](https://github.com/Zleap-AI/SAG-Wiki/pull/183))
- **探索模式**：转换结果存放在应用数据目录时，PDF、Office 文档不再从探索视图中消失。([Issue #185](https://github.com/Zleap-AI/SAG-Wiki/issues/185)、[PR #186](https://github.com/Zleap-AI/SAG-Wiki/pull/186))
- **问答回复格式**：多轮追问时不再出现 `{"answer":…}` 形式的 JSON 回答。([PR #177](https://github.com/Zleap-AI/SAG-Wiki/pull/177))
- **上下文压缩**：压缩时显示“第 N/M 块”进度，不再像卡死；摘要失败时继续作答并说明原因，不再整轮失败。
- **空回答**：模型只返回空白时自动重试一次，仍为空则明确报错，不再显示“已完成”却没有正文。
- **工具调用**：同一轮内参数完全相同的重复检索自动跳过；每轮调用上限默认改为 20，已设为 0 的继续不限制。

### English

- **Quick setup**: While no answer model is configured, the chat home and the quick-start guide offer **Quick setup**. Enter one 302.AI API key; once the tests pass, the app configures the qwen3.8-flash answer model, the jev-latest decision model and 302.AI MinerU parsing. New installs default to qwen3.8-flash. ([PR #188](https://github.com/Zleap-AI/SAG-Wiki/pull/188))
- **Network proxy**: Add a **Settings → Network proxy** page with follow-system, custom and direct modes. A custom proxy accepts SOCKS5 and username/password, the password stays on this device, and **Test connection** reports the route taken. ([Issue #171](https://github.com/Zleap-AI/SAG-Wiki/issues/171), [Issue #125](https://github.com/Zleap-AI/SAG-Wiki/issues/125), [PR #183](https://github.com/Zleap-AI/SAG-Wiki/pull/183))
- **Explore mode**: PDF and Office documents no longer disappear from Explore when conversion results are stored in the application data directory. ([Issue #185](https://github.com/Zleap-AI/SAG-Wiki/issues/185), [PR #186](https://github.com/Zleap-AI/SAG-Wiki/pull/186))
- **Reply format**: Follow-up answers no longer come back as `{"answer":…}` JSON. ([PR #177](https://github.com/Zleap-AI/SAG-Wiki/pull/177))
- **Context compaction**: Compaction shows "part N of M" progress instead of looking stuck, and a failed summary no longer fails the turn; the answer continues with the reason shown.
- **Empty answers**: A whitespace-only reply is retried once, then reported as an error instead of a "complete" turn with no text.
- **Tool calls**: Repeated retrieval calls with identical arguments are skipped; the per-turn limit defaults to 20, and a saved 0 stays unlimited.

## 0.4.1

- **SAG Wiki 助手**：内置中英文更新日志。输入完整版本号即可检索该版本的改动，繁体中文、日语、韩语和西班牙语界面也可查阅英文日志。
- **更新日志链接**：从助手的引用打开内置日志后，点击下载安装、文件夹管理等链接会跳转到官网对应页面。
- **帮助入口**：左下角问号打开当前界面语言的在线文档，保留当前会话。问答首页仍可进入 SAG Wiki 助手。

### English

- **SAG Wiki Assistant**: Search the bundled Chinese and English changelogs by full version number. The English changelog is also available in the Traditional Chinese, Japanese, Korean, and Spanish interfaces.
- **Changelog links**: Links such as installation and folder management open the corresponding pages on the official site when you read the changelog from an assistant citation.
- **Help access**: The question mark in the lower-left corner opens the online documentation in the current interface language and keeps the conversation open. The assistant remains available from the Q&A home.

## 0.4.0

- **在线数据导入**：支持连接飞书、Lark、Notion、语雀和 RSS / Atom，按所选范围导入知识库。每个连接可手动或定时同步；未变化的内容会跳过，保留本地编辑。
- **Linux 网页端**：可在浏览器创建文件夹、上传文件或整个目录，上传后自动索引。网页设置支持配置模型、连接在线数据源，以及管理 API、MCP 和密钥。
- **PDF 和图片识别**：可选用支持图片输入的问答模型解析 PDF、PNG 和 JPEG，分别设置 PDF 和图片提示词。现有 Docling 和 MinerU 解析方式继续可用。
- **网页远程访问**：CLI 可配置公网 IP 或 HTTPS 反向代理的外部地址，并控制网页访问码。Linux 新配置默认关闭访问码，已有设置保留；远程使用时可开启验证。
- **聊天记录导入**：Claude Code 和 Codex 可分别设置定时导入，默认关闭。新增消息更新原 Markdown，未变化的会话会跳过。预览自动定位到最新消息。
- **应用数据位置**：桌面端可迁移索引、配置、问答记录和应用内转换结果，并保留旧目录作为备份。桌面端与 CLI 共用新位置；远程服务自启和文件夹授权随迁移更新，数据目录不可用时可在启动时选择已有数据目录。([PR #176](https://github.com/Zleap-AI/SAG-Wiki/pull/176))
- **SAG Wiki 助手**：可在问答首页直接查询内置使用指南，点击引用可定位原文。未配置回答模型时仍可检索并查看相关章节。
- **统一代理**：问答模型、Jev、MinerU、应用更新、组件下载、分享和远程 HTTP MCP 共用代理设置。支持指定直连地址和在保存前测试连接。
- **Linux 文件监听**：达到监听上限时，CLI 和索引详情提示调高 inotify 配额并重启后台服务；已索引内容仍可搜索。([Issue #174](https://github.com/Zleap-AI/SAG-Wiki/issues/174), [PR #175](https://github.com/Zleap-AI/SAG-Wiki/pull/175))

### English

- **Online data import**: Connect Feishu, Lark, Notion, Yuque, and RSS or Atom feeds to import selected content into your library. Sync each connection manually or on a schedule. Unchanged items are skipped and local edits are preserved.
- **Linux web workspace**: Create folders and upload individual files or entire directories from the browser. Uploaded files are indexed automatically. Web settings let you configure models, connect online sources, and manage API and MCP settings and keys.
- **PDF and image recognition**: Use a vision-capable answer model to parse PDF, PNG, and JPEG files, with separate prompts for PDFs and images. Docling and MinerU remain available.
- **Remote web access**: Use the CLI to set an external URL for access through a public IP or an HTTPS reverse proxy and control the web access code. New Linux setups start with the code disabled; existing settings are preserved. You can enable verification for remote access.
- **Chat history import**: Schedule Claude Code and Codex imports separately. Scheduling is off by default. New messages update the existing Markdown file, unchanged chats are skipped, and previews open at the latest message.
- **Application data location**: Move indexes, settings, conversations, and in-app conversion results from the desktop app while keeping the previous folder as a backup. Desktop and CLI share the new location, remote service autostart and folder permissions move with it, and startup recovery lets you choose an existing data folder if the saved location is unavailable. ([PR #176](https://github.com/Zleap-AI/SAG-Wiki/pull/176))
- **SAG Wiki Assistant**: Search the built-in user guides from the chat home screen and follow citations to the relevant sections. You can still search and read matching sections without an answer model.
- **Shared proxy settings**: Use one proxy configuration for answer models, Jev, MinerU, app updates, component downloads, sharing, and remote HTTP MCP. Set proxy bypass addresses and test the connection before saving.
- **Linux file monitoring**: When the watch limit is reached, CLI and indexing details explain how to raise the inotify quota and restart the background service. Indexed content remains searchable. ([Issue #174](https://github.com/Zleap-AI/SAG-Wiki/issues/174), [PR #175](https://github.com/Zleap-AI/SAG-Wiki/pull/175))

## 0.3.13

- **桌面更新源**：官方更新源随已保存的界面语言切换。简体中文使用 Zleap 官网，其余界面语言使用 GitHub。升级时迁移默认官方更新设置，并保留自定义更新源。
- **多语言支持**：在通用设置中可选择新增的日语、繁体中文、韩语和西班牙语，适用于桌面主界面、网页界面、快捷搜索和托盘。文档站提供这四种语言的安装、入门、文件、搜索和问答指南。
- **问答滚动**：修复流式回答偶尔停止自动跟随的问题，滚回底部后可继续跟随新内容。

### English

- **Desktop update source**: Select the official update source using the saved interface language. Simplified Chinese uses the Zleap website, and the other interface languages use GitHub. Migrate default official update settings once and preserve custom sources.
- **Multilingual support**: Choose Japanese, Traditional Chinese, Korean, or Spanish in General settings for the desktop app, browser workspace, Quick Search, and tray. The documentation site offers installation, getting started, files, search, and Q&A guides in all four languages.
- **Chat scrolling**: Keep following streamed answers at the bottom, including after scrolling back down.

## 0.3.12

- **大文档解析提速**：长 PDF 分段并发调用 MinerU，并行数跟随文档解析设置，默认 2，所有文档共享总并发上限；显示已完成和正在处理的分段，失败重试复用成功段，结果按原页顺序合并。([PR #165](https://github.com/Zleap-AI/SAG-Wiki/pull/165))

### English

- **Faster large-document parsing**: Process long PDF segments concurrently with MinerU using the document parsing concurrency setting, defaulting to 2 with a shared limit across documents. Show completed and active segments, reuse successful segments on retry, and merge results in original page order. ([PR #165](https://github.com/Zleap-AI/SAG-Wiki/pull/165))

## 0.3.11

- **项目文件夹授权**：MCP 与 HTTP API 的 Key 可绑定多个知识库根目录或子目录，不同项目使用各自的 Key，仅搜索和浏览授权范围，公共目录可同时授权给多个项目。([PR #159](https://github.com/Zleap-AI/SAG-Wiki/pull/159))
- **存量升级兼容**：已有 Key、MCP 地址、客户端配置和工具调用保持兼容，继续访问全部知识库及以后新增的目录；只有主动设置文件夹范围的 Key 才受限。
- **范围管理与配置复制**：远程服务设置和 CLI 支持创建、编辑文件夹范围；多个可复制 Key 时明确选择项目凭据。范围修改取消该 Key 的运行中及排队请求，失效目录不会回退为全库访问。
- **文内查找**：修复文本包含连字或全角字符时，希腊语词尾 Sigma 无法匹配的问题，并保留正确的原文高亮位置。 ([PR #155](https://github.com/Zleap-AI/SAG-Wiki/pull/155))

### English

- **Project folder access**: Bind MCP and HTTP API keys to multiple knowledge-base roots or subfolders. Projects use their own keys to search and browse only granted folders, while shared folders can belong to multiple projects. ([PR #159](https://github.com/Zleap-AI/SAG-Wiki/pull/159))
- **Upgrade compatibility**: Existing keys, MCP endpoints, client configurations and tool calls remain compatible, retaining access to the entire knowledge base and folders added later. Only keys explicitly assigned folder scopes become restricted.
- **Scope management and configuration copying**: Create and edit folder scopes in Remote services settings and the CLI. Select the project credential when multiple copyable keys exist. Scope changes cancel that key’s running and queued requests, and unavailable folders never fall back to full-library access.
- **Find in document**: Preserve Greek final-sigma matches when text also contains ligatures or full-width characters, keeping highlights aligned with the original source. ([PR #155](https://github.com/Zleap-AI/SAG-Wiki/pull/155))

## 0.3.10

- **发布耗时优化**：前端资源只构建一次，复用原生输入未变时已通过的原生 Rust 测试，移除 Safari 开发包、重复未签名 DMG 和重复端到端验证；保留三平台安装包验证与 Mac 签名公证。
- **平台下载入口**：发布页直接列出 Windows x64、Apple Silicon 和 Intel 安装包下载链接，每次正式发布继续包含三个平台。

### English

- **Faster releases**: Build frontend assets once, reuse successful native Rust tests when native inputs are unchanged, and remove Safari development packaging, duplicate unsigned DMGs and duplicate end-to-end runs. Preserve three-platform installer verification and Mac signing and notarization.
- **Platform downloads**: List Windows x64, Apple Silicon and Intel installer links directly on the release page, with all three platforms included in every stable release.

## 0.3.9

- **Intel Mac 公证连接**：在 Intel 签名任务中让 Apple 公证票据请求使用 TCP，避免运行器 HTTP/3 连接中断；保留签名、公证及票据验证。
- **发布任务恢复**：失败任务重跑时复用未重新执行的成功构建及其原始 checkpoint，避免 attempt 编号变化造成产物缺失；无需重复编译。
- **发布兼容性验证**：修正 Windows 换行格式导致的发布回归测试失败，以及 Intel Mac 更新验证中固定使用 Apple Silicon 目标的测试清单；保留原有安装包、签名和公证检查。

### English

- **Intel Mac notarization connection**: Use TCP for Apple notarization tickets in the Intel signing job to avoid hosted-runner HTTP/3 connection drops. Preserve signature, notarization and ticket verification.
- **Release task recovery**: Reuse unchanged successful builds and their original checkpoints when retrying failed tasks, avoiding missing artifacts caused by copied attempt records without repeating compilation.
- **Release compatibility checks**: Fix release regression tests on Windows CRLF checkouts and use the current Mac architecture in the updater test manifest. Preserve the existing installer, signing and notarization checks.

## 0.3.8

- **Intel Mac 安装包**：发布流程新增 Intel Mac（`x86_64`）独立安装包与应用内更新包，与 Apple Silicon（`arm64`）和 Windows x64 包分别构建。两种 Mac 架构并行签名与公证，并复用现有构建缓存。
- **按架构下载**：中英文安装页说明 Mac 芯片与安装包的对应关系，仅在正式版本实际包含 Intel 安装包时显示下载入口。

### English

- **Intel Mac packages**: Add separate Intel Mac (`x86_64`) installers and in-app update packages alongside Apple Silicon (`arm64`) and Windows x64 packages. Sign and notarize both Mac architectures in parallel and reuse existing build caches.
- **Architecture-specific downloads**: Explain Mac chip and installer selection in both installation guides, and show the Intel download only when the published release includes that installer.

## 0.3.7

- **分享记录**：分享弹窗和数据导入设置新增分享记录，查看本机发起的分享名称、分享码、分享时间和到期时间；过期记录自动清理。
- **取消分享**：支持取消本机创建的有效分享，成功后分享码失效、服务器文件删除，本地列表同步移除；失败时保留记录以便重试，已下载的副本不受影响。
- **CLI 分享管理**：新增 `sag share-history` 和 `sag cancel-share` 命令，支持以 JSON 查看分享记录，并同步更新 Agent Skill 使用说明。

### English

- **Share history**: View shares created on this device from the sharing dialog or Data import settings, including names, codes, creation times and expiry times. Expired records are removed automatically.
- **Cancel shares**: Cancel an active share created on this device. After success, the code is invalidated, the server file is deleted and the local record is removed. Failed cancellations retain the record for retry; downloaded copies are unaffected.
- **CLI share management**: Add `sag share-history` and `sag cancel-share`, support JSON history output and update the Agent Skill instructions.

## 0.3.6

- **文件分享**：支持分享 Markdown 文件或文件夹，自动打包正文引用的本地图片并保留目录结构。确认后上传并生成分享码，可复制分享码和接收指引。
- **接收分享**：添加文件夹窗口新增“接收分享”标签页，文件页空白处右键也可接收。支持从剪贴板识别分享码，确认保存位置后下载并加入知识库；默认接收到文档目录下的 `sag-wiki/share`，可更改位置或关闭剪贴板识别，同名文件夹自动编号。
- **CLI 分享与下载**：新增 `sag share` 和 `sag download` 命令，无需启动桌面端或配置模型；支持指定下载位置，并同步补充 Agent Skill 使用说明。
- **索引详情显示**：文件设置新增“显示索引详情”开关，默认关闭；开启并保存后显示文件页的索引状态与详情入口。关闭后仍可通过索引历史查看进度和失败原因。
- **索引状态操作**：侧栏状态卡片标题旁提供暂停、继续和关闭按钮。处理期间关闭卡片不影响后台索引，同一轮任务刷新时保持隐藏。

### English

- **File sharing**: Share a Markdown file or folder with referenced local images and its directory structure. Confirm the upload to generate a share code, then copy the code and receiving instructions.
- **Receiving shared files**: Add a Receive share tab to the add-folder dialog and a receiving action to the file-area context menu. Recognize share codes from the clipboard, then download and add the files to the knowledge base after the destination is confirmed. Save by default under `Documents/sag-wiki/share`, with a configurable destination, optional clipboard detection and numbered folders for name conflicts.
- **CLI sharing and downloads**: Add `sag share` and `sag download`, with no desktop app or model configuration required. Support a custom download destination and include usage instructions in the Agent Skill.
- **Index details display**: Add a Show index details switch in File settings, off by default. Enable and save it to show indexing status and the details entry point on the Files page. Index history remains available for progress and failure details when the switch is off.
- **Index status controls**: Add pause, resume and dismiss buttons beside the sidebar status title. Dismissing the card keeps background indexing running and the card hidden during the same task.

## 0.3.5

- **大文档阅读**：侧边栏、搜索和引用中的大 Markdown 默认先进入阅读界面，按阅读位置显示正文并加载本地图片，减少打开时的长时间卡顿；支持全文目录、查找和复制完整源码，点击“编辑文档”后再进入完整编辑器。

### English

- **Large document reading**: Open large Markdown files from the sidebar, search and citations in a reading view that displays nearby content and loads local images as needed, reducing long opening stalls. Keep full-document outline, find and source copying, and enter the full editor only after selecting Edit document.

## 0.3.4

- **Windows 远程服务**：修复打开远程服务设置后，后台状态检查反复弹出命令行窗口的问题。

### English

- **Windows remote services**: Prevent background status checks from repeatedly opening a command window while Remote services settings is open.

## 0.3.3

- **文档处理进度**：精简侧栏状态，默认显示当前任务的文件进度和文档名称；详情展示搜索可用状态、解析方式、PDF 分段及页码，处理结束后不再保留当前文档名称，并可关闭状态卡片。
- **失败文件重试**：详情列出失败文件及原因，仅重试失败文件并保留成功索引；修复错过任务开始或完成通知时，界面可能一直显示重试中的问题。
- **MinerU 表格兼容**：保留图片表格、标题和脚注，跳过空占位项，支持含空格的图片路径；缺少有效表格内容或图片时仍尝试下一解析方式。
- **大 PDF 解析**：同一文档的分段回退到 Docling 时复用已加载模型，减少重复加载；保留取消处理、资源释放和成功分段缓存。

### English

- **Document processing progress**: Simplify the sidebar to show the current task's file progress and document name. Expand details for search availability, the parser, PDF parts and page ranges. Clear the current document name when processing ends and allow the finished status card to be dismissed.
- **Failed-file retry**: List failed files and their causes in details, retry only those files and preserve successful indexes. Fix the interface remaining stuck in retry mode when task-start or completion notifications are missed.
- **MinerU table compatibility**: Preserve image-only tables, captions and footnotes, skip empty placeholders and support image paths containing spaces. Continue to the next applicable parser when meaningful table content or image assets are missing.
- **Large PDF parsing**: Reuse loaded Docling models across fallback parts of the same document to reduce repeated loading, while retaining cancellation, resource release and successful-part caching.

## 0.3.2

- 修复转换文档中的上下标丢失，以及以上下标标签开头的公式行被错误显示为代码块的问题。（[PR #142](https://github.com/Zleap-AI/SAG-Wiki/pull/142)）
- 孤立的上下标片段保留为文本，同时正确渲染带底数的前置上下标和转义下划线公式。
- 修复 MinerU 分段解析结果重复包裹公式定界符导致的显示错误，并兼容不同的公式类型和正文格式。

### English

- Preserve superscripts and subscripts in converted documents, and prevent formula lines starting with script tags from appearing as code blocks. ([PR #142](https://github.com/Zleap-AI/SAG-Wiki/pull/142))
- Keep isolated script fragments literal while correctly rendering leading scripts followed by a base and formulas containing escaped underscores.
- Fix formula rendering errors caused by duplicated delimiters in segmented MinerU results, and support alternate equation types and content fields.

## 0.3.1

- **Docling 安装与转换**：统一处理 Windows 文档组件的资源、模型目录及转换任务输入输出路径，修复 `additional.dat` 和 `tm_config.json` 的读取错误。保留已下载并校验通过的安装包，安装失败后重试复用缓存；缓存损坏或安装包变化时重新下载。
- **快速入门**：首次启动时独立显示教程，避免后台加载、启动错误或快捷搜索导致教程被跳过。
- **Windows 窗口**：重复打开程序时恢复已有主窗口，避免创建重复窗口。
- **退出应用**：Windows 从托盘或应用菜单退出时，先停止独立后台服务并阻止自动重启，再退出客户端，修复退出时偶发的“访问被拒绝”错误。macOS 保留原有行为，退出客户端后后台继续运行，CLI 和 MCP 可继续使用；关闭窗口时隐藏应用。

详细操作见[文件夹与索引](/zh/docs/folders)和[偏好与快捷键](/zh/docs/preferences)，安装包见[下载安装](/zh/docs/installation)。

### English

- **Docling installation and conversion**: Handle Windows document component resource paths, model directories and conversion input/output paths consistently. Fix errors reading `additional.dat` and `tm_config.json`. Cache completed, verified downloads and reuse them after installation failures. Download again when the cache is damaged or the package changes.
- **Quick start**: Show the first-launch tutorial independently of background loading, startup errors and quick search.
- **Windows app**: Restore the existing main window when reopening the app, avoiding duplicate windows.
- **App exit**: On Windows, quitting from the tray or app menu stops the standalone service before exiting the client and prevents automatic restarts during shutdown. Fix an intermittent “Access is denied” error during shutdown. macOS retains its existing behavior: the service keeps running after the client exits, so CLI and MCP remain available. Closing the window hides the app.

See [Folders and indexing](/en/docs/folders) and [Preferences and shortcuts](/en/docs/preferences) for details, and [Installation](/en/docs/installation) for installers.

## 0.3.0

- **聊天记录导入**：支持将 Claude Code 和 Codex 本地聊天记录转换为 Markdown，默认保存到 `文档/sag-wiki/agent-history`，按 `claude code` 和 `codex` 分子文件夹，也可更改保存位置。
- **聊天预览与清洗**：支持搜索、项目筛选、分页和跨页勾选，优化 Codex 列表读取速度。过滤系统提示词、环境信息、内部通知和自动注入的 Skill 正文；开启“展示工具调用过程”后，预览和导入同时保留工具调用与结果。重复导入跳过未变化内容，更新时保留手动修改的文件。
- **笔记导入**：支持 Notion HTML 导出包、Evernote ENEX、Google Keep Takeout 和 macOS Apple Notes，转换为 Markdown 并保留可转换的格式、内部链接与附件，完成后加入知识库。
- **数据导入入口**：设置中的“数据导入”和添加文件夹窗口统一提供聊天与笔记导入入口；文件设置改用“索引文件类型”，区分文件索引和数据导入。

详细操作见[导入数据](/zh/docs/data-import)，安装包见 [0.3.0 正式版](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.3.0)。

### English

- **Chat history imports**: Convert local Claude Code and Codex chats to Markdown. Save by default under `Documents/sag-wiki/agent-history`, in separate `claude code` and `codex` subfolders, or choose another location.
- **Chat previews and cleanup**: Search, filter by project, browse pages and keep selections across pages, with faster Codex listing. Exclude system prompts, environment context, internal notifications and injected Skill content. Enable “Show tool calls and results” to include them in both previews and imports. Repeated imports skip unchanged content and preserve manually edited files.
- **Note imports**: Import Notion HTML exports, Evernote ENEX, Google Keep Takeout and macOS Apple Notes as Markdown, retaining supported formatting, internal links and attachments, then add them to the knowledge base.
- **Data import entry points**: Access chat and note imports from Data import in Settings or the add-folder dialog. “File types to index” distinguishes indexing preferences from data imports.

See [Import data](/en/docs/data-import) for instructions and the [0.3.0 release](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.3.0) for installers.

## 0.2.18

- **转换结果存放位置**：可选择应用数据目录、资料文件夹或自定义目录，切换时迁移已有结果，无需重新识别。阅读转换结果时可直接打开原文件。
- **文件与解析设置**：Docling 和 MinerU 的配置入口统一到文件设置，可选择优先解析方式，并调整设置分组。
- **macOS 更新重启**：应用内更新后等待旧进程退出，再从原安装位置重新启动。

- **转换结果存放位置**：可选择应用数据目录、资料文件夹或自定义目录，迁移已有结果无需重新识别，并可直接打开原文件。
- **文件与解析设置**：统一 Docling 和 MinerU 配置入口，可选择优先解析方式，并调整设置分组。
- **macOS 更新重启**：等待旧进程退出后，从原安装位置重新启动。

### English

- **Conversion storage**: Save converted files in the app data directory, library folders, or a custom directory. Move existing results without repeating OCR, and open the original file from the reader.
- **File and parser settings**: Configure Docling and MinerU in File settings, choose the preferred parser, and use the revised settings groups.
- **macOS update restart**: After an in-app update, wait for the old process to exit before reopening the app from its original location.

- **Conversion storage**: Choose the app data directory, library folders, or a custom directory. Move existing results without repeating OCR and open the original file from the reader.
- **File and parser settings**: Configure Docling and MinerU in one place, choose the preferred parser, and use the revised settings groups.
- **macOS update restart**: Wait for the old process to exit before reopening the app from its original location.

## 0.2.17

- **窄屏布局**：改善手机网页和窄桌面窗口中的侧栏、设置、搜索和问答。
- **问答模型与搜索总结**：支持从服务商获取模型列表、选择多个问答模型，并接入 OpenAI Decisions。搜索总结可单独选择模型并查看用量。
- **文档解析**：Docling 组件可从资源站安装，MinerU 可配置自定义接口。文件转换默认并行数提高到 4，已保存的设置继续保留。
- **系统代理**：Windows 和 macOS 上的模型请求可使用手动配置的系统代理，修改后无需重启。

- **窄屏布局**：改善手机网页和窄桌面窗口中的侧栏、设置、搜索和问答。
- **问答模型与搜索总结**：支持获取模型列表和接入 OpenAI Decisions，搜索总结可单独选择模型并查看用量。
- **文档解析**：Docling 可从资源站安装，MinerU 可配置自定义接口。文件转换默认并行数提高到 4，保留已保存的设置。
- **系统代理**：Windows 和 macOS 上的模型请求可使用手动配置的系统代理。

### English

- **Narrow layouts**: Improve the sidebar, settings, search, and chat on mobile browsers and in narrow desktop windows.
- **Chat models and search summaries**: Fetch model lists from providers, select multiple chat models, and use OpenAI Decisions. Choose a separate model for search summaries and view its usage.
- **Document parsing**: Install Docling from the resource site and configure a custom MinerU endpoint. File conversion defaults to four concurrent tasks and preserves saved settings.
- **System proxy**: Model requests on Windows and macOS support manually configured system proxies. Changes take effect without restarting.

- **Narrow layouts**: Improve the sidebar, settings, search, and chat on mobile browsers and in narrow desktop windows.
- **Chat models and search summaries**: Fetch model lists and use OpenAI Decisions. Choose a separate model for search summaries and view its usage.
- **Document parsing**: Install Docling from the resource site and configure a custom MinerU endpoint. File conversion defaults to four concurrent tasks and preserves saved settings.
- **System proxy**: Model requests on Windows and macOS support manually configured system proxies.

## 0.2.16

- **数学公式**：问答和文档阅读支持显示 TeX 公式，离线也可用。
- **搜索排除**：CLI、MCP 和 HTTP API 支持按相对路径排除文件和目录。
- **PDF 索引**：修复部分 PDF 无法读取页数时的索引失败，可重新索引受影响文件。

- **数学公式**：问答和文档阅读支持离线显示 TeX 公式。
- **搜索排除**：CLI、MCP 和 HTTP API 可按相对路径排除文件和目录。
- **PDF 索引**：修复部分 PDF 无法读取页数时的索引失败。

### English

- **Math formulas**: Render TeX formulas in answers and document reading views, including offline.
- **Search exclusions**: Exclude files and folders by relative path in CLI, MCP, and HTTP API searches.
- **PDF indexing**: Fix indexing for PDFs whose page count could not be read. Reindex affected files to retry.

- **Math formulas**: Render TeX formulas offline in answers and document reading views.
- **Search exclusions**: Exclude files and folders by relative path in CLI, MCP, and HTTP API searches.
- **PDF indexing**: Fix indexing for PDFs whose page count could not be read.

## 0.2.13

- **升级缓存与索引统计**：启动或升级后的检查复用未变化的索引和兼容的转换结果；索引详情区分已检查、已复用、已更新和失败，避免将检查文件数误认为重新构建数。内容、解析设置或必要迁移变化时，仍会更新受影响文档。
- **Office 仅提取文字**：新增 DOCX/PPTX 纯文字解析选项，跳过图片和内嵌对象且不执行图片 OCR；设置变化后重新检查相关文档。
- **远程服务**：提供本机和局域网网页入口，支持文件浏览、Markdown 编辑、搜索和问答。
- **CLI 随桌面端升级**：修复受管的旧版 `sag` 未同步更新的问题，替换前会备份校验不一致的旧文件。

- **MCP 接入**：通过 API 服务连接外部 MCP 客户端，支持搜索知识库和浏览文件夹；可从设置页复制连接配置，也可用 CLI 导出。
- **API Key 管理**：新建的 Key 可在桌面设置中再次复制，旧 Key 仍可使用。

- **升级缓存与索引统计**：启动或升级后的检查复用未变化的索引和兼容的转换结果；索引详情区分已检查、已复用、已更新和失败，避免将检查文件数误认为重新构建数。内容、解析设置或必要迁移变化时，仍会更新受影响文档。
- **Office 仅提取文字**：新增 DOCX/PPTX 纯文字解析选项，跳过图片和内嵌对象，不识别图片文字。修改设置后重新检查相关文档，详见[文件夹与索引](/zh/docs/folders)。
- **远程服务**：可在本机或局域网浏览器中浏览文件、编辑 Markdown、搜索和问答。Linux 服务器只装独立 CLI 即可运行网页服务，无需安装桌面端。网页服务与 API 可分别开关，详见[网页服务](/zh/docs/remote-access)。
- **CLI 随桌面端升级**：修复受管的旧版 `sag` 未同步更新的问题，替换前会备份校验不一致的旧文件。

- **MCP 接入**：外部 MCP 客户端可搜索知识库、浏览文件夹；可在桌面设置中复制连接配置，也可用 CLI 导出。
- **API Key 管理**：可在桌面设置中再次复制新建的 Key。

### English

- **Upgrade cache reuse and indexing summaries**: Startup and upgrade checks reuse unchanged indexes and compatible conversion results. Indexing details distinguish checked, reused, updated and failed files, so a check is not mistaken for a rebuild. Content changes, parsing settings and required migrations can still update affected documents.
- **Office text only**: Add an opt-in DOCX/PPTX parsing mode that skips images and embedded objects without image OCR. Changed settings recheck affected documents.
- **Remote services**: Open the workspace from a browser on the host or LAN to browse files, edit Markdown, search and ask questions.
- **CLI updates with the desktop app**: Fix an older managed `sag` being left behind. The app backs up an old executable if its checksum no longer matches.

- **MCP access**: Connect external MCP clients through the API service to search the knowledge base and browse folders. Copy the configuration from desktop settings or export it with the CLI.
- **API key management**: Copy newly created keys again from desktop settings. Existing keys continue to work.

- **Upgrade cache reuse and indexing summaries**: Startup and upgrade checks reuse unchanged indexes and compatible conversion results. Indexing details distinguish checked, reused, updated and failed files, so a check is not mistaken for a rebuild. Content changes, parsing settings and required migrations can still update affected documents.
- **Office text only**: Add an opt-in DOCX/PPTX parsing mode that skips images and embedded objects without image OCR. Changed settings recheck affected documents. See [Folders and indexing](/en/docs/folders).
- **Remote services**: Browse files, edit Markdown, search and ask questions in a browser on the host or LAN. A Linux server can run the web service with just the standalone CLI, without installing the desktop app. The web app and API can be enabled independently. See [Web service](/en/docs/remote-access).
- **CLI updates with the desktop app**: Fix an older managed `sag` being left behind. The app backs up an old executable if its checksum no longer matches.

- **MCP access**: External MCP clients can search the knowledge base and browse folders. Copy the configuration from desktop settings or export it with the CLI.
- **API key management**: Copy newly created keys again from desktop settings.

## 0.2.12

- **基础文字先可搜索**：PDF 先发布可提取的文字，混合或扫描 PDF 在后台继续 OCR 和表格增强；文件列表明确显示可搜索范围及增强状态。纯文字 PDF 保持快速完成。
- **大 PDF 不再挡住新文件**：基础索引和增强使用独立工作线程，本地内置解析支持的 Office、RTF 等文件可先完成文字索引；云解析沿用原配置顺序。增强失败保留已有可用文字，并支持只重试失败文件。
- **减少 PDF 重复加载模型**：同一 PDF 的多个分段复用 Docling 进程和模型，文档完成、失败或取消后释放；保持现有 CPU 线程策略、OCR 和表格识别配置。修复并行扫描误删或覆盖新增强结果的问题。
- **更可靠的索引进度与恢复**：分别显示基础索引、后台增强和 PDF 分段进度，减少状态闪动；未变化的失败文件复用失败记录，文件、组件或相关预算变化后重新尝试。
- **改善 CLI 与问答兼容性**：`sag add` 支持用 `--timeout` 调整等待时间，超时明确提示后台仍在索引；决策模型批次因问题条数超限被拒绝时自动拆批重试。修复数学区间被误判为引用、金额内容被数学表达式过滤的问题；切换决策模型提供商时重置模型选择。
- **改善组件安装与分发**：调整文档组件安装内存限制，保留失败诊断，正确识别 Windows 解析进程在启动阶段超过内存上限的情况；继续精简 QPDF 分发内容。

桌面端与随包 CLI 版本统一为 0.2.12。基础文字可搜索不代表扫描内容和复杂表格已全部完成，请以界面状态及原文核对完整性。

- **分阶段索引**：PDF 可提取的文字先进入搜索，OCR 和表格识别在后台继续，大 PDF 处理期间仍可索引其他文件。
- **PDF 分段处理**：同一份 PDF 的多个分段复用 Docling 模型，并显示处理进度。
- **失败重试**：可单独重试索引失败的文件，保留已可搜索的文字。

### English

- **Search basic text sooner**: publish usable PDF text before background OCR and table enhancement for mixed or scanned PDFs. File-list states identify search availability and enhancement progress. Text-only PDFs retain fast completion.
- **Keep new files moving**: independent basic-indexing and enhancement workers let supported local Office, RTF and other built-in formats become searchable while a large PDF is enhanced. Cloud parsing retains its configured order. Enhancement failures retain usable text, with selective failed-file retry.
- **Reuse PDF models**: share one Docling process and its models across a PDF's segments, releasing resources on completion, failure or cancellation. Keep CPU thread policy and OCR/table settings unchanged. Fix concurrent scans deleting or overwriting newly enhanced indexes.
- **Clearer progress and recovery**: show separate basic, enhancement and PDF-segment progress with more stable updates. Reuse unchanged failure records and retry when files, components or relevant budgets change.
- **CLI and answer compatibility**: `sag add --timeout` controls the wait and explains when indexing continues after timeout. Split decision-model batches rejected for exceeding question-count limits. Avoid treating mathematical intervals as citations or stripping prices as mathematical expressions, and reset the model selection when switching decision-model providers.
- **Component installation and distribution**: adjust document-component installation memory limits while retaining diagnostics, correctly report Windows parser memory-limit failures during startup, and further reduce the QPDF distribution payload.

The desktop app and bundled CLI both use 0.2.12. Searchable basic text does not imply complete scanned-content or complex-table coverage; check the displayed state and original document.

- **Progressive indexing**: Search available PDF text while OCR and table recognition continue in the background. Other files can be indexed while a large PDF is processed.
- **PDF segments**: Reuse Docling models across segments of the same PDF and show conversion progress.
- **Retry failed files**: Retry indexing only affected files while keeping available text searchable.

## 0.2.11

- **长 PDF 分段转换与恢复**：按最多 50 页分段，每段独立尝试 MinerU、适用的内置解析器和已安装的 Docling。失败只降级当前分段，成功分段缓存复用，全部完成后才合并入库；停止或失败不会发布残缺正文。
- **减少长文档等待**：使用随包 QPDF 拆页，避免克隆并逐页删除整份 PDF；明确没有文字层的扫描分段尽快交给 OCR。恢复云端任务时从首次提交计算等待期限，避免重试反复等待同一过期任务。
- **保留 MinerU 文档图片**：ZIP 结果中的图片保存到本地，阅读器通过相对链接显示；检索保留描述和图注，过滤图片资源地址。兼容引用式图片、嵌套或转义的图片描述以及带空格的图片路径。
- **改善打包与 Windows 兼容性**：桌面端和独立 CLI 携带 QPDF，修复迁移安装目录后依赖失效、npm 包遗漏 QPDF、Windows 临时文件占用和规范化路径处理问题。
- **精简 QPDF 打包内容**：移除重复动态库、未使用工具和 Windows 开发文件，保留运行所需依赖与许可证，减少桌面端和独立 CLI 的分发体积。
- **区分失败文件重试进度**：索引详情明确显示正在重试失败文件，避免与正常转换进度混淆。

桌面端与随包 CLI 版本统一为 0.2.11。

### English

- **Resumable long-PDF conversion**: process PDFs in parts of at most 50 pages, independently trying MinerU, the applicable built-in parser, and installed Docling. Only failed parts fall back; successful parts are cached. Merge and index the complete document only after every part succeeds, without publishing partial output after failure or cancellation.
- **Less waiting on long documents**: use bundled QPDF for page selection instead of cloning and deleting pages from the whole PDF. Hand scanned parts with no text layer off to OCR promptly. Resumed cloud tasks keep their original submission deadline instead of restarting the wait for an expired task.
- **Preserve MinerU document images**: save ZIP result images locally for the reader to display through relative links. Search retains descriptions and captions while filtering image resource addresses. Support reference images, nested or escaped image descriptions, and image paths containing spaces.
- **Packaging and Windows compatibility**: bundle QPDF with the desktop app and standalone CLI. Fix dependencies that broke after installation relocation, missing QPDF in npm packages, open temporary file handles on Windows, and canonical path handling.
- **Smaller QPDF payload**: remove duplicate shared libraries, unused utilities, and Windows development files while retaining runtime dependencies and licenses, reducing distribution size for the desktop app and standalone CLI.
- **Distinct failed-file retry progress**: index details distinguish retries of failed files from normal conversion progress.

The desktop app and bundled CLI both use 0.2.11.

## 0.2.10

- **新增 HTTP API**：本机和局域网程序可通过 API 进行快速或深入检索、浏览文件夹，并按完整路径指定一个或多个搜索目录。API 与桌面端、CLI 共用知识库、索引和决策模型配置，结果按原文片段返回。
- **API 服务设置与 CLI 命令**：桌面端新增 **设置 → API 服务**，可开关服务、查看本机与局域网地址、管理 Key 和开机自启；独立 CLI 新增 `sag api start/stop/status`、`sag api key create/list/revoke` 和 `sag api autostart` 命令。
- **独立 CLI 支持 Linux**：npm 包新增 Linux ARM64 / x86_64，已在 Ubuntu 24.04 和 Debian 12 上验证，无需桌面端即可运行搜索和 API 服务。
- **支持 Responses API**：问答模型地址填写完整的 `/v1/responses` 接口即可启用 Responses 流式回答，支持多轮工具调用携带推理状态与调用标识，思考强度使用 `reasoning.effort`。仅填写 `/v1` 仍使用原来的 Chat Completions 接口。
- **超长 PDF 不再因页眉页脚转换失败**：超过 200 页的 PDF 拆分解析后，MinerU 返回的页眉、页脚和页码会被过滤，代码块保留语言、标题和脚注，图表保留说明和脚注；遇到无法识别的内容会提示类型和原始页码，而不是笼统失败。
- **索引时显示当前使用的解析方式**：转换过程中，索引状态栏和索引详情会显示 MinerU、anydoc 或 Docling。
- **改善长对话的摘要重试**：上下文压缩时，摘要请求在流式响应中断或超时后按配置重试，必要时缩小当前分块；已完成的摘要分块保留，界面显示重试进度。
- **修复转换文档的 CLI 检索**：PDF、CSV 等转换后的文档此前不计入原文目录的 `sag check` 结果，`-F` / `-E` 也搜不到；现在按源目录正确计数和匹配。
- **修复 Windows 匹配结果路径**：命令行匹配结果统一使用 `/` 分隔符，不再显示反斜杠。
- **Jev 更名为决策模型**：设置页与文档统一使用“决策模型”名称；切换到 Zleap 时自动填入 `Zev-1`。
- **检索结果按相关性排序**：深入检索在本地按相关性分数排序返回，不再进行 DPP 多样性重排。
- **改善符号链接目录的索引**：知识库根目录变为符号链接后，仍按原有路径识别已索引内容，已移除的目录会明确提示重新添加。

桌面端与随包 CLI 版本统一为 0.2.10。

### English

- **HTTP API**: programs on this computer or the local network can run fast or deep searches, browse folders and limit a search to one or more folders by full path. The API shares the knowledge base, index and decision-model settings with the desktop app and CLI, and returns source passages.
- **API service settings and CLI commands**: the desktop app adds **Settings → API service** to turn the service on or off, show local and LAN addresses, and manage keys and launch at startup. The standalone CLI adds `sag api start/stop/status`, `sag api key create/list/revoke` and `sag api autostart`.
- **Standalone CLI on Linux**: the npm package adds Linux ARM64 and x86_64, verified on Ubuntu 24.04 and Debian 12, so search and the API service run without the desktop app.
- **Responses API support**: entering a complete `/v1/responses` endpoint for an answer model enables streamed Responses answers, including reasoning state and call identifiers across tool rounds, with effort set through `reasoning.effort`. A plain `/v1` address keeps using Chat Completions.
- **Long PDFs no longer fail on running headers and footers**: after split parts are merged, MinerU's headers, footers and page numbers are dropped, code blocks keep their language, caption and footnote, and charts keep their description and footnote. Unrecognised content now names its type and original page instead of failing generically.
- **Active parser shown during conversion**: the index status bar and index details show MinerU, anydoc or Docling while files convert.
- **Reliable summary retries in long conversations**: when a summary request is interrupted mid-stream or times out, context compaction retries within the configured limits and shrinks the current chunk if needed, keeping chunks already summarised and showing retry progress.
- **CLI search over converted documents**: documents converted from PDF, CSV and similar formats were missing from `sag check` counts and `-F` / `-E` results under their source folder; they are now counted and matched there.
- **Windows match paths**: command-line match results use `/` separators instead of backslashes.
- **Jev renamed to decision model**: Settings and the documentation use "decision model" throughout; switching to Zleap fills in `Zev-1` automatically.
- **Results ordered by relevance**: deep search returns results sorted by local relevance score, without DPP diversity reranking.
- **Indexing symlinked folders**: when a knowledge-base root becomes a symbolic link, indexed content is still recognized under its original path, and removed folders ask to be added again.

The desktop app and bundled CLI both use 0.2.10.

## 0.2.9

- **修复 Windows 快捷搜索崩溃**：Windows 版此前未创建快捷搜索窗口，通过全局快捷键、托盘菜单或快捷键设置打开快捷搜索会导致应用退出；现已修复，缺少窗口时报错而不再崩溃。
- **改善 Windows 启动失败提示**：本地服务启动失败时显示完整原因（含系统错误码），不再只显示“无法检查 SAG 服务构建”；检查服务、配置 PATH 和目录权限时不再依赖 NUL 设备。
- **减少重启后的重复索引**：因未安装文档组件而无法转换的文件（如需要 OCR 的扫描 PDF）在组件安装或文件变化前不再逐次重新解析；未变化的 PDF 与 Office 文件按修改时间和大小跳过，不再每次完整读取计算哈希。手动重新索引仍会完整校验。
- **修复离线组件导入入口**：同时勾选文档与媒体格式时，下载失败后仍显示“导入离线组件”按钮。
- **Jev 默认使用 Zleap 决策模型**：首次启动默认选择 Zleap 开放平台的 `Zev-1`，设置页可直接打开控制台获取 API Key；已有用户的配置保持不变。
- **改善模型连接测试**：问答模型测试不再附带部分服务不支持的输出长度限制。
- **对话续问保持系统提示词在前**：引用检查、空回答检查和工具调用上限提醒后的再次请求均保持系统提示词位于开头。

桌面端与随包 CLI 版本统一为 0.2.9。

### English

- **Windows quick-search crash**: the Windows build did not create the quick-search window, so opening quick search from the global shortcut, the tray menu or the shortcut settings exited the app. Fixed; a missing window now reports an error instead of crashing.
- **Windows startup diagnostics**: when the local service fails to start, show the full cause including the OS error code instead of only "cannot check the SAG service build". Service checks, PATH configuration and directory permissions no longer depend on the NUL device.
- **Less re-indexing after restart**: files that could not be converted because the document component is missing (such as scanned PDFs needing OCR) are not parsed again until the component is installed or the file changes. Unchanged PDF and Office files are skipped by modification time and size instead of being read in full to hash on every scan. Manual re-index still verifies everything.
- **Offline component import entry**: the "Import offline component" button stays visible after a download failure when document and media formats are selected together.
- **Zleap decision model as the Jev default**: first launch selects `Zev-1` from the Zleap Open Platform, and Settings links to the console for an API key. Existing configurations are unchanged.
- **Model connection tests**: the chat-model test no longer sends an output-length limit that some services reject.
- **System prompt stays first in follow-ups**: the system prompt remains at the start of re-requests after citation checks, empty-answer checks and tool-call limit reminders.

The desktop app and bundled CLI both use 0.2.9.

## 0.2.8

- **新增 MinerU 文档解析**：支持 302.AI 和 MinerU 官方服务。配置密钥后优先使用云端解析，失败时尝试适用的本地解析器；302.AI 当前仅支持 PDF。启用云端解析会上传原文档。
- **改善长 PDF 处理**：支持按服务限制自动分段，成功后合并正文并保留原始页号；中断后可续查已有任务，减少重复提交。
- **开放运行参数设置**：可在设置页调整转换超时、内存预算、文件大小与页数限制，以及模型重试、搜索并发、缓存和文档折叠参数。保存后对新任务生效。
- **大文件夹后台索引与进度展示**：添加大文件夹后即可继续操作，文件监听准备与索引在后台完成；显示排队、扫描、转换和索引阶段，方便查看进度与失败原因。
- **提高索引监听稳定性**：修复根目录变化可能引发的监听异常，改善目录恢复、重新添加后的自动更新；移除文件夹时及时停止相关任务。
- **提高图片文字识别效率**：连续处理图片时复用已加载的 OCR 模型，减少重复加载；空闲后自动释放资源，并遵守设置中的超时和内存预算。
- **支持手动导入文档识别组件**：下载失败时，可导入完整离线文档组件或解压后的 uv 目录；完善手动下载地址及镜像配置提示。
- **修复 Windows 本地服务启动问题**：修复部分电脑因账户权限识别错误，导致无法保存连接记录、无法连接本地后台服务的问题。
- **改善文件阅读与切换体验**：点击侧栏文件直接切换内容，减少列表闪现；修复快速切换时旧内容覆盖新选择的问题，读取失败时保留当前阅读内容并提示错误。

桌面端与随包 CLI 版本统一为 0.2.8。

### English

- **MinerU document parsing**: support 302.AI and the official MinerU service. With a key configured, supported files use cloud parsing first and fall back to an applicable local parser on failure. 302.AI currently supports PDF only. Enabling cloud parsing uploads the original document.
- **Long PDF handling**: split PDFs according to service limits, merge successful results and retain original page numbers. After an interruption, check existing tasks to reduce duplicate submissions.
- **Runtime settings**: adjust conversion timeouts, memory budgets, file-size and page limits, model retries, search concurrency, caches and document-folding parameters in Settings. Saved changes apply to new tasks.
- **Background indexing and progress**: keep using the app after adding a large folder while file monitoring and indexing are prepared in the background. Show queueing, scanning, conversion and indexing stages, with progress and failure details.
- **File monitoring reliability**: fix monitoring errors triggered by root-directory changes and improve automatic updates after directories are restored or added again. Removing a folder promptly stops its related tasks.
- **Faster image text recognition**: reuse loaded OCR models across consecutive images, release idle resources automatically and respect the configured timeout and memory budgets.
- **Manual document-component import**: when downloads fail, import a complete offline document component or an extracted uv directory. Improve manual-download links and mirror-configuration guidance.
- **Windows local-service startup**: fix account-permission resolution on affected computers that prevented saving connection records and connecting to the local background service.
- **File reading and switching**: open sidebar files directly with less list flicker. Prevent older reads from replacing the latest selection; keep the current document visible and show an error when reading fails.

The desktop app and bundled CLI both use 0.2.8.

## 0.2.7

- **文档折叠**：Markdown 支持全文、简述、关键句、要点、卡片和导图六个阅读标签，保留原文供编辑。
- **后台处理与缓存**：关闭折叠面板后继续处理，支持查看进度、主动停止和复用已完成的结果。
- **长文档索引**：改进超长表格行、Windows 换行和数字内容的处理，保留完整原文及对应位置。

桌面端与随包 CLI 版本统一为 0.2.7。

- **文档折叠**：Markdown 支持多级阅读，可直接切换卡片与导图，保留原文供编辑。
- **后台处理与缓存**：关闭面板后继续处理，支持查看进度、主动停止和复用已完成结果。
- **长文档索引**：改进超长表格行、Windows 换行和数字内容的处理，保留完整原文及对应位置。

### English

- **Document folding**: Markdown offers Full, Brief, Key, Takeaway, Cards and Map tabs while keeping the source editable.
- **Background processing and caching**: processing continues when the fold panel closes, with progress, explicit cancellation and reuse of completed results.
- **Long-document indexing**: improve handling of long table rows, Windows line endings and numeric content while preserving complete source text and locations.

The desktop app and bundled CLI both use 0.2.7.

- **Document folding**: Markdown supports multiple reading levels and direct switching between cards and a map while keeping the source editable.
- **Background processing and caching**: processing continues when the panel closes, with progress, explicit cancellation and reuse of completed results.
- **Long-document indexing**: improve handling of long table rows, Windows line endings and numeric content while preserving complete source text and locations.

## 0.2.6

- **快捷搜索**：新增独立的快捷搜索窗口，默认用 macOS 的 ⌘⇧Space、Windows 的 Ctrl+Shift+Space 在其他应用中唤起，也可从菜单栏或托盘打开。输入即在本地索引中搜索，最多列出 10 个文件；↑ ↓ 选择、Enter 在主窗口打开原文、⌘ / Ctrl+Enter 查看全部结果、Esc 关闭并返回原应用。设置中的“快捷键”页可启用、关闭或改键，搜索首页显示当前快捷键。
- **跨语言检索**：问答要求模型在同一次自然语言检索中同时给出中英文等义表述并保留原问题的条件与限定，中文提问默认用中文回答；精确文字、代码和文件路径不翻译。
- **工具调用默认不限制**：每轮工具调用上限的默认值由 10 次改为 0（不限制），仍可设为 1–100 限制 SAG 与 MCP 工具的总调用次数。
- **内置文档默认纳入索引**：文本型 PDF、Office、RTF、CSV、EPUB 等内置解析格式统一算作文本类型，默认索引且无需下载转换组件；`sag add --types` 可直接选择这些扩展名，是否转换沿用文件夹的文件类型设置，旧转换缓存继续复用。
- **本机 Skill 接入**：后台服务在同一端口提供 `/sag-wiki.md` 及其 `references/` 文档；CLI 设置的“其他”一栏改为复制 `set up: http://127.0.0.1:端口/sag-wiki.md` 指令，由 Agent 直接读取，不再下载 Skill 文件夹。
- **转换与索引内存预算**：Docling 转换按物理内存计算预算，全部任务合计为一半、单任务为四分之一，低内存机器尽量保留 4 GiB 的 OCR 运行空间，读取物理内存失败时给出明确错误；文本准备预算提高到 512 MiB 且单文件至少预留 64 MiB，长标题与段落密集的文档可以正常索引。
- **HTML 与本地图片**：搜索预览、快捷搜索和引用原文会渲染 HTML 表格（保留合并单元格与加粗）、段落和标题对齐、链接与图片尺寸；相对路径的本地图片支持 PNG、JPEG、GIF、WebP 和 SVG，编辑仍保留原始 HTML。
- **文档**：文档站补充快捷搜索、HTML 表格与本地图片、转换内存与索引预算、跨语言问答、MCP 添加服务流程和 Skill 接入说明，并更新中英文截图。

桌面端与随包 CLI 版本统一为 0.2.6，沿用现行更新签名通道；本次更新不涉及数据库迁移。

- **快捷搜索**：新增全局快捷键（macOS ⌘⇧Space，Windows Ctrl+Shift+Space）唤起的搜索弹窗，可选择结果并在主窗口打开原文，关闭后返回原应用；设置中可启用、关闭或改键。
- **跨语言检索**：问答在同一次检索中同时提供中英文等义表述，中文提问默认用中文作答，精确文字与代码不翻译。
- **工具调用**：每轮工具调用次数默认不限制，仍可设为 1–100。
- **索引**：文本型 PDF、Office、RTF、CSV、EPUB 等内置文档默认纳入索引；转换内存按物理内存计算，文本准备预算提高到 512 MiB。
- **接入与显示**：CLI 设置提供本机 Skill 接入指令；搜索预览、快捷搜索和引用原文渲染 HTML 表格、对齐方式与本地图片，本地图片支持 SVG。

桌面端与随包 CLI 版本统一为 0.2.6。

### English

- **Quick Search**: add a dedicated popup opened from other apps with ⌘⇧Space on macOS or Ctrl+Shift+Space on Windows, or from the menu bar and tray. Typing searches the local index and lists up to ten files; use ↑ ↓ to select, Enter to open the passage in the main window, ⌘ / Ctrl+Enter for all results and Esc to close and return to the previous app. Settings → Shortcuts can enable, disable or rebind the shortcut, and the search home page shows the current one.
- **Cross-language retrieval**: Q&A now asks the model to include equivalent Chinese and English wording in the same natural-language search while keeping the original constraints, and answers Chinese questions in Chinese. Exact text, code and file paths are not translated.
- **Unlimited tool calls by default**: the per-turn tool-call limit now defaults to 0 (unlimited) instead of 10; 1–100 still caps combined SAG and MCP calls.
- **Built-in documents indexed by default**: text-based PDF, Office, RTF, CSV and EPUB files count as text, are indexed without downloading a conversion component, and can be selected with `sag add --types`. Per-folder file-type settings still decide conversion, and existing conversion caches keep working.
- **Local Skill setup**: the background service now serves `/sag-wiki.md` and its `references/` on the same port. The "Other" row in CLI settings copies a `set up: http://127.0.0.1:PORT/sag-wiki.md` instruction for the agent to read, replacing the Skill folder download.
- **Conversion and indexing memory budgets**: Docling conversions budget half of physical memory in total and one quarter per job, keep 4 GiB for OCR on smaller machines and report a clear error when physical memory cannot be read. Text preparation now allows 512 MiB overall with at least 64 MiB per file, so long headings and paragraph-dense documents index reliably.
- **HTML and local images**: search previews, Quick Search and citations render HTML tables with merged cells and bold text, paragraph and heading alignment, links and image sizes. Local images load from relative paths, including PNG, JPEG, GIF, WebP and SVG, while editing keeps the original HTML.
- **Documentation**: the documentation site covers Quick Search, HTML tables and local images, conversion memory and indexing budgets, cross-language Q&A, adding MCP servers and Skill setup, with refreshed Chinese and English screenshots.

The desktop app and bundled CLI both use 0.2.6, retaining the current update-signing channel. This update requires no database migration.

- **Quick Search**: a global shortcut (⌘⇧Space on macOS, Ctrl+Shift+Space on Windows) opens a search popup that lists local matches and opens the passage in the main window, then returns to the previous app. Settings can enable, disable or rebind it.
- **Cross-language retrieval**: Q&A includes equivalent Chinese and English wording in the same search and answers Chinese questions in Chinese; exact text and code stay untranslated.
- **Tool calls**: calls per turn are unlimited by default and can still be capped at 1–100.
- **Indexing**: text-based PDF, Office, RTF, CSV and EPUB files are indexed by default. Conversion memory follows physical memory, and text preparation allows 512 MiB.
- **Setup and display**: CLI settings provide a local Skill setup instruction; previews, Quick Search and citations render HTML tables, alignment and local images, including SVG.

The desktop app and bundled CLI both use 0.2.6.

## 0.2.5

- **搜索总结**：有结果且回答模型可用时默认展示自动总结，支持从原文返回已有总结。
- **原文定位**：Markdown 按所选片段的来源位置高亮段落，语义结果不含搜索原词时也能定位；切换文件后滚动到所选片段。
- **HTML 高亮修复**：使用段落轮廓标记，保留原文的文字和背景色，避免白底白字等对比度问题。
- **定时更新检查**：运行期间每隔 8 小时检查新版，发现更新后可由用户选择下载与安装。
- **开发窗口刷新修复**：文档、缓存及扩展构建目录的变化不再触发桌面开发窗口刷新。
- **macOS 签名与公证**：发布流程为应用、包内 CLI 和 DMG 接入 Developer ID 签名、Apple 公证及票据装订，并增加最终安装包校验。

桌面端与随包 CLI 版本统一为 0.2.5，沿用现行更新签名通道；本次更新不涉及数据库迁移。

- **搜索总结**：有结果且回答模型可用时默认展示自动总结，支持从原文返回已有总结。
- **原文定位**：Markdown 按所选片段的来源位置高亮段落，切换文件后滚动到所选片段。
- **HTML 高亮修复**：使用段落轮廓标记，保留原文文字和背景色。
- **定时更新检查**：运行期间每隔 8 小时检查新版，下载与安装由用户选择。
- **macOS 签名与公证**：发布流程为应用、包内 CLI 和 DMG 接入签名、公证与票据装订。

桌面端与随包 CLI 版本统一为 0.2.5。

### English

- **Search summaries**: open the automatic summary by default when results and an answer model are available, and return to an existing summary from its source.
- **Source navigation**: highlight Markdown paragraphs using the selected passage's source position, including semantic results without the original search words. Scroll to the selected passage when switching files.
- **HTML highlight fix**: outline the selected paragraph while preserving source text and background colors, preventing white-on-white text and other contrast problems.
- **Periodic update checks**: check for updates every eight hours while the app is running, with downloads and installation controlled by the user.
- **Development reload fix**: changes to documentation, caches and extension build output no longer reload the desktop development window.
- **macOS signing and notarization**: add Developer ID signing, Apple notarization, stapled tickets and final-package verification to the release workflow for the app, bundled CLI and DMG.

The desktop app and bundled CLI both use 0.2.5, retaining the current update-signing channel. This update requires no database migration.

- **Search summaries**: open the automatic summary by default when results and an answer model are available.
- **Source navigation**: highlight Markdown paragraphs from the selected passage's source position and scroll to it when switching files.
- **HTML highlight fix**: outline the selected paragraph while keeping its text and background colors.
- **Periodic update checks**: check for updates every eight hours, with downloads and installation controlled by the user.
- **macOS signing and notarization**: sign, notarize and staple the app, bundled CLI and DMG in the release workflow.

The desktop app and bundled CLI both use 0.2.5.

## 0.2.4

- **CLI 连接反馈**：测试成功后默认收起详情，支持展开查看；在设置分类间切换时保留最近结果和展开状态。
- **连接状态更新**：再次测试清除旧结果并防止重复请求；关闭 CLI 时清除缓存状态。成功徽标停留后淡出，适配明暗主题与减少动态效果偏好。
- **模型设置**：LLM 与 Jev 的“测试连接”按钮统一放在卡片右下角。
- **Windows 窗口控制**：将最小化、最大化／还原和关闭按钮恢复到左侧栏顶部，移除独立顶部标题栏；侧栏收起时仍可操作，macOS 继续使用原生窗口控件。

桌面端与随包 CLI 版本统一为 0.2.4，沿用现行更新签名通道；本次更新不涉及数据库迁移。

- **CLI 连接反馈**：测试成功后默认收起详情，支持展开查看。
- **连接状态更新**：再次测试清除旧结果并防止重复请求，关闭 CLI 时清除缓存状态。
- **模型设置**：LLM 与 Jev 的“测试连接”按钮统一放在卡片右下角。
- **Windows 窗口控制**：最小化、最大化／还原和关闭按钮恢复到左侧栏顶部。

桌面端与随包 CLI 版本统一为 0.2.4。

### English

- **CLI connection feedback**: collapse successful connection details by default, with an option to expand them. Preserve the latest result and disclosure state when switching settings categories.
- **Connection state updates**: clear stale results before retesting, prevent duplicate requests and clear cached feedback when CLI access is disabled. The success badge fades away, with light/dark theme and reduced-motion support.
- **Model settings**: align the LLM and Jev connection-test buttons at the bottom right of their cards.
- **Windows window controls**: restore minimize, maximize/restore and close to the top of the sidebar, removing the separate title bar. Keep controls available with the sidebar collapsed; macOS retains its native window controls.

The desktop app and bundled CLI both use 0.2.4, retaining the current update-signing channel. This update requires no database migration.

- **CLI connection feedback**: collapse successful connection details by default, with an option to expand them.
- **Connection state updates**: clear stale results before retesting and prevent duplicate requests; clear cached feedback when CLI access is disabled.
- **Model settings**: align the LLM and Jev connection-test buttons at the bottom right of their cards.
- **Windows window controls**: restore minimize, maximize/restore and close to the top of the sidebar.

The desktop app and bundled CLI both use 0.2.4.

## 0.2.3

- **文件夹侧栏**：恢复首版直接展示文件夹的布局，移除会话／文件夹切换，保留文件夹导入。
- **问答首页**：恢复会话列表、时间与历史搜索；会话内可返回列表，生成或取消中的回答受到保护。
- **布局修复**：收起侧栏后仍可浏览首页会话列表。
- **文档截图**：使用当前界面重新生成中英文桌面截图，同步 README 与文档站。

桌面端与随包 CLI 版本统一为 0.2.3。

### English

- **Folder sidebar**: restore the original folder-first layout, remove the conversation/folder switch and retain folder import.
- **Q&A home**: restore conversation history, timestamps and search. Return to the list from a conversation, with active generation and cancellation protected.
- **Layout fix**: keep conversation history visible when the sidebar is collapsed.
- **Documentation screenshots**: regenerate bilingual desktop screenshots from the current UI and synchronize the READMEs and documentation site.

The desktop app and bundled CLI both use 0.2.3.

## 0.2.2

相对 0.2.1 的更新 / Changes since 0.2.1.

### 新功能与改进

- **可核对笔记**：将已完成的回答保存为 Markdown，保留实际引用及保存时的原文；支持修改文件名、选择目录和记住保存位置。
- **引用状态**：来源变化后在本地核对引用，区分一致、位置更新、内容修改、缺失和未核对；支持查看词级对照、打开原文及筛选待核对笔记，无需调用模型。
- **搜索与阅读**：结果按文件归组，原文使用更大的阅读区域；新增相关片段切换、文内查找、专注阅读和可调整的列表宽度，并记住阅读位置。
- **大文档预览**：优先显示目标段落，分批渲染其余内容、按需加载图片，减少打开长文档与跳转引用时的等待。
- **双语文档**：刷新 README 和文档站的桌面截图，同步搜索、问答、索引与 MCP 操作说明。

### 升级说明

桌面端与随包 CLI 统一为 0.2.2，适用于 macOS 和 Windows，沿用现行更新签名通道。旧会话保持兼容；笔记保存在本地 Markdown 中，核对需要来源文件可访问并已加入知识库。

### English

### Features and improvements

- **Verifiable notes**: save completed answers as Markdown with the citations actually used and their original passages. Edit the file name, choose a folder and remember the save location.
- **Citation status**: locally check sources for unchanged, moved, edited, missing or unverified passages. Compare changes word by word, open sources and filter notes needing attention, without calling a model.
- **Search and reading**: group results by file and give source text more reading space. Navigate related passages, find text within a document, enter focus mode and resize the result list, with reading positions preserved.
- **Large-document previews**: show the target passage first, render remaining content progressively and load images as needed to reduce waits when opening long documents or following citations.
- **Bilingual documentation**: refresh desktop screenshots in both READMEs and the documentation site, with updated search, Q&A, indexing and MCP instructions.

### Upgrading

The desktop app and bundled CLI both use 0.2.2 for macOS and Windows, retaining the current update-signing channel. Existing conversations remain compatible. Notes are local Markdown files; verification requires accessible source files registered in the knowledge base.

## 0.2.1

本次版本包含桌面端体验更新。

### 新功能与体验改进

- 合并问答会话与文件夹导航，支持按日期浏览会话、搜索标题和回答，并提供更紧凑的侧栏与新建会话入口。
- 优化索引状态与历史详情：按文件夹汇总最近索引、折叠历史记录，并用易读说明呈现失败原因和受影响文件。
- 改进问答过程展示与输入体验：工具调用折叠为研究步骤，回答生成时仍可编辑输入框，优化引用编号、进度和耗时展示。
- 重新设计引用原文侧栏，突出文件信息与命中段落，改善匹配段落切换和长路径显示。
- 收紧取消后的事件处理并修复会话历史刷新覆盖新回答的问题；优化空知识库及无匹配文件时的 `@` 引用提示。

### 发布与兼容性

- 桌面端和随包 CLI 统一为 0.2.1，沿用现行应用内更新签名通道和安装迁移要求。
- GitHub 发布范围仍为 macOS 和 Windows 桌面端；PR 执行两平台 CLI/服务 E2E，完整构建、单元测试、文档构建与安装器检查由桌面发布工作流执行。

- 会话与文件夹共用侧栏，支持按日期浏览及搜索会话。
- 索引历史按文件夹汇总，提供更清晰的失败原因与文件详情。
- 问答工具调用归入研究步骤，优化生成中的输入与引用原文侧栏。
- 修复取消后的事件处理、历史刷新覆盖新回答及空知识库引用提示。

桌面端与随包 CLI 统一为 0.2.1，沿用现行更新签名通道。

### English

- Share the sidebar between conversations and folders, with date grouping and conversation search.
- Group indexing history by folder and show clearer failure reasons and file details.
- Group tool calls into research steps and improve input during generation and the citation source panel.
- Fix event handling after cancellation, history refreshes overwriting new answers and empty-library mention hints.

The desktop app and bundled CLI both use 0.2.1 and retain the current update-signing channel.

## 0.2.0

- 新增网页剪藏、Mermaid 图表和文档目录。
- 内置解析 Office、文本型 PDF 和电子书。
- 改善文件管理、问答过程展示和索引体验。
- 新增中英文帮助文档。

2026-10-23 · [发布说明](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.2.0)

- 新增网页剪藏，支持预览后保存为本地 Markdown。
- 新增 Mermaid 图表和文档目录。
- Office、文本型 PDF 和电子书支持内置解析。
- 改善文件浏览与新建文档，支持按文件夹设置索引。
- 问答处理过程自动折叠，并显示用时。
- 改善索引进度、失败提示和文档转换。
- 改善首次启动、连接恢复和 MCP 服务设置。
- 新增中英文帮助文档。

### English

2026-10-23 · [Release notes](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.2.0)

- Adds web clipping with a preview before saving local Markdown.
- Adds Mermaid diagrams and a document outline.
- Adds built-in parsing for Office files, text-based PDFs and ebooks.
- Improves file browsing, document creation and per-folder indexing settings.
- Collapses answer processing details and displays elapsed time.
- Improves indexing progress, failure notices and document conversion.
- Improves first launch, connection recovery and MCP server settings.
- Adds Chinese and English documentation.

## 0.1.9

- 支持本地 Jev 和无需 API Key 的连接方式。
- 改善文档转换、索引和密钥保存。
- 修复 Windows CLI 的后台启动和搜索路径问题。
- 更换更新签名密钥，旧版本需手动升级一次至 0.1.9。

2026-10-22 · [发布说明](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.1.9)

- 支持本地 Jev，以及无需 API Key 的连接方式。
- 改善索引、文档转换和密钥保存。
- 修复 Windows CLI 的后台启动和搜索路径问题。
- 更换更新签名密钥。

### English

2026-10-22 · [Release notes](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.1.9)

- Supports local Jev services and connections without an API key.
- Improves indexing, document conversion and credential storage.
- Fixes Windows CLI background startup and search-result paths.
- Changes the update-signing key.

## 0.1.8

- 修复 Windows 文档转换问题。
- 文档转换完成后即可搜索。
- 改善文件路径、失败定位和文件引用操作。

2026-10-20 · [发布说明](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.1.8)

### English

2026-10-20 · [Release notes](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.1.8)

- Fixes Windows document conversion.
- Makes documents searchable as soon as conversion finishes.
- Improves file paths, failure details and file mentions.

## 0.1.7

2026-10-20 · [发布说明](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.1.7)

- 支持浏览未索引文件和空文件夹。
- 新增“全部”“已索引”“未索引”筛选。
- 改善 Windows 安装与卸载。

### English

2026-10-20 · [Release notes](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.1.7)

- Supports browsing unindexed files and empty folders.
- Adds All, Indexed and Not indexed filters.
- Improves Windows installation and removal.

## 0.1.6

2026-10-20 · [发布说明](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.1.6)

- 新增应用内更新和多语言 Windows 安装器。
- 支持自定义 Jev 地址和 CLI 文件类型设置。
- 增加文件夹移除确认，完善 Agent 接入说明。

### English

2026-10-20 · [Release notes](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.1.6)

- Adds in-app updates and a multilingual Windows installer.
- Supports custom Jev endpoints and CLI file-type settings.
- Adds folder-removal confirmation and improves Agent setup guidance.

## 0.1.5

2026-10-19 · [发布说明](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.1.5)

- 提供 macOS 和 Windows 安装包，完成 macOS 签名与公证。
- 补充 CLI 安装和 Agent 接入文档。

### English

2026-10-19 · [Release notes](https://github.com/Zleap-AI/SAG-Wiki/releases/tag/v0.1.5)

- Provides macOS and Windows installers, with macOS signing and notarization.
- Adds CLI installation and Agent setup documentation.

## 0.1.0

2026-10-14 – 2026-10-18

- 支持本地文件管理、Markdown 编辑和文件变化监听。
- 提供快速搜索、SAG2 深入检索和本地文档关联图。
- 支持多模型问答、原文引用和会话历史。
- 提供独立 CLI、MCP 工具和共享后台服务。
- 支持文件夹范围、忽略规则和模型配置。

### English

2026-10-14 – 2026-10-18

- Supports local file management, Markdown editing and file watching.
- Provides quick search, SAG2 retrieval and a local document relationship graph.
- Supports multiple answer models, source citations and conversation history.
- Provides a standalone CLI, MCP tools and a shared background service.
- Supports folder scopes, ignore rules and model configuration.
