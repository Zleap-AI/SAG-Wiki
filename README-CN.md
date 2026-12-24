<p align="center">
  <img src="docs/assets/readme/sag-wiki-logo.png" alt="SAG Wiki" width="96" />
</p>

<h1 align="center">SAG Wiki</h1>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong> · <a href="README-ZH-TW.md">繁體中文</a> · <a href="README-JA.md">日本語</a> · <a href="README-KO.md">한국어</a> · <a href="README-ES.md">Español</a> · <a href="CHANGELOG.md">更新日志</a>
</p>

<p align="center">
  <a href="https://arxiv.org/abs/2610.22588"><img alt="论文" src="https://img.shields.io/badge/paper-arXiv%3A2610.22588-18181b" /></a>
  <a href="https://github.com/Zleap-AI/SAG-Wiki/releases/latest"><img alt="SAG-Wiki 版本" src="https://img.shields.io/github/v/release/Zleap-AI/SAG-Wiki?label=SAG-Wiki&amp;color=18181b" /></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-3776ab" />
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-339933" />
  <img alt="Svelte" src="https://img.shields.io/badge/Svelte-5-18181b" />
  <a href="LICENSE"><img alt="许可" src="https://img.shields.io/badge/license-MIT-18181b" /></a>
</p>

<p align="center"><strong>开源、免费的本地知识管理平台</strong></p>

<p align="center">轻量易用，极速索引，精准检索。</p>

https://github.com/user-attachments/assets/fa05e819-da5c-4d5d-a2a6-e1462e1e2a92

## 目录

<p align="center">
  <a href="#user-guide">快速开始</a> ·
  <a href="#sources">收集资料</a> ·
  <a href="#writing">阅读与整理</a> ·
  <a href="#writing-and-publishing">写作与发布</a> ·
  <a href="#technology">技术解析</a> ·
  <a href="#advanced">进阶用法</a> ·
  <a href="#community">项目与社区</a>
</p>

---

<a id="user-guide"></a>

## 快速开始

SAG Wiki 就像 **Notion + Obsidian + Typora + Feedly**，用它就能在本地整理资料、写 Markdown 笔记、订阅网站。

在本地建立全文索引无需向量化，也不调用大模型，**模型费用为 0**。无需 API Key，离线也能搜索文件名和正文。

1. [下载 macOS 或 Windows 版](https://github.com/Zleap-AI/SAG-Wiki/releases/latest)，安装并打开 SAG Wiki。
2. 点击侧栏「文件夹管理」旁的 **＋**，选择本地文件夹。原文件留在原处，无需上传。
3. 在 **搜索** 页选择 **快速**，输入文件名或正文中的关键词，点击结果查看原文。

索引在后台建立，已索引的文件可以立即搜索。修改文件后，索引会自动更新。

[使用文档](https://sag-wiki.zleap.com/zh/docs)

<a id="sources"></a>

## 收集资料

### 文件与数据源

添加存放调研报告的本地文件夹后，打开 **设置 → 数据源**，导入飞书里的项目方案和 Codex 的对话记录。现在，搜索项目名称就能同时查找这三类资料。

- **本地文件**　直接添加 PDF、Office 文档、电子书、Markdown 和代码所在的文件夹。
- **在线文档**　连接 Notion、飞书、语雀、GitHub 等平台，选择要定期同步的内容。
- **网页与笔记**　用[浏览器扩展](https://sag-wiki.zleap.com/zh/docs/web-clipper)剪藏文章，或导入已有笔记。
- **AI 对话与产物**　把 Claude Code、Codex 等应用的对话保存为 Markdown，按原格式归档它们生成的文件。

<details>
<summary>查看全部数据源和导入方式</summary>

| 来源 | 可以保存或检索的内容 |
| --- | --- |
| 本地文件 | Markdown、PDF、Office、电子书、HTML、代码。图片识别和音视频转写可按需配置 |
| [网站与 RSS](https://sag-wiki.zleap.com/zh/docs/subscriptions) | 订阅网站、导入 RSS / Atom，或用[浏览器扩展](https://sag-wiki.zleap.com/zh/docs/web-clipper)剪藏当前网页 |
| [在线文档](https://sag-wiki.zleap.com/zh/docs/data-sources) | Notion、飞书、Lark、语雀、钉钉文档、腾讯 ima，以及 GitHub、GitLab 中的 Markdown |
| [个人笔记](https://sag-wiki.zleap.com/zh/docs/data-sources) | Evernote、Google Keep、Apple Notes（macOS） |
| Agent 对话和产物 | Claude Code、Claude Desktop、Codex、WorkBuddy 的本地对话与生成的文件 |
| [API 请求](https://sag-wiki.zleap.com/zh/docs/data-source-api) 和 [Apify](https://sag-wiki.zleap.com/zh/docs/data-source-apify) | 选择接口返回的字段，或采集网页内容，保存为 Markdown |

在文件夹空白处右键选择 **导入数据**，可以把新资料直接保存到当前目录。

<p align="center">
  <img src="docs-site/public/images/product-chat-import-cn.png" alt="从 Claude Code 挑选会话，预览将写入本地的聊天记录" width="860" />
</p>

[连接与同步指南](https://sag-wiki.zleap.com/zh/docs/data-sources) · [设置定时同步](https://sag-wiki.zleap.com/zh/docs/data-source-scheduled-sync)

</details>

<a id="subscriptions"></a>

### 网站与 RSS 订阅

在桌面端的 **发现** 页搜索「[极客公园](https://sag.wiki/#feed/ai-8015ad210f264584)」，打开一篇文章。点击 **下载** 保存单篇文章和配图，点击 **订阅** 持续接收新文章。如果已有 RSS 或 Atom 地址，也可以在 **设置 → 数据源** 中添加。

<p align="center">
  <a href="https://www.geekpark.net/news/375834"><img src="docs/assets/readme/geekpark-subscription-cn.png" alt="在 SAG Wiki 的「发现」页阅读极客公园的文章，右上角可下载单篇文章或订阅网站" width="940" /></a>
</p>

通过「发现」订阅的网站各有一个本地文件夹。桌面端运行时，每小时同步一次新文章和配图。**取消订阅后，已下载的文件仍会保留。**

<details>
<summary>查看订阅文章在电脑里的保存方式</summary>

以极客公园为例，订阅的文章和配图默认保存在文稿目录下。

```text
sag-wiki/
└── subscriptions/
    └── 极客公园/
        ├── 自变量发布椰仔，兑现具身大模型的硬件红利.md
        ├── 我们试了拓竹版「扫一扫」，比想象中好玩.md
        └── assets/
```

你可以用其他 Markdown 编辑器打开这些文章。如果修改过本地内容，后续更新会另存一份。[了解订阅与同步](https://sag-wiki.zleap.com/zh/docs/subscriptions)

</details>

<a id="writing"></a>

## 阅读与整理

### Markdown 编辑与摘录

阅读时，选中文字并点击 **摘录**，同一篇文章的摘录会汇总到一份 Markdown 笔记里。点击高亮处可以补充自己的想法，原文保持不变。

<table>
  <tr>
    <td width="50%"><img src="docs-site/public/images/product-excerpt-cn.png" alt="选中发布流程中的一段文字，保存摘录" /></td>
    <td width="50%"><img src="docs-site/public/images/product-document-map-cn.png" alt="在文档结构导图中展开并修改章节正文" /></td>
  </tr>
  <tr>
    <td align="center">选中文字，保存摘录或直接提问</td>
    <td align="center">展开结构导图，直接修改标题和正文</td>
  </tr>
</table>

在[所见即所得编辑器](https://sag-wiki.zleap.com/zh/docs/files)里，输入 `@` 可以引用其他文件或段落。长文可以切换到结构导图，直接编辑章节。保存后，改动会写入本地 `.md` 文件。

<a id="search"></a>

### 搜索与 AI 问答

记得几个关键词，就能用快速搜索找到原文。需要对照多份资料时，配置回答模型，选中项目文件夹，试着这样问。

> 上次发布为什么延期？请对照会议纪要和验收清单，列出已经解决的问题，并标明出处。

<p align="center">
  <img src="docs-site/public/images/product-search-cn.png" alt="搜索结果与原文并排展示，命中的文字在正文中高亮" width="940" />
</p>

点击回答中的引用编号即可查看原文。把回答保存为笔记后，即使原文有改动，也能对照当时的摘录核对结论。

<details>
<summary>查看带引用的问答和原文定位</summary>

<p align="center">
  <img src="docs-site/public/images/product-chat-cn.png" alt="根据本地文档回答发布流程问题，附带编号引用" width="940" />
  <img src="docs-site/public/images/product-citation-cn.png" alt="点击引用编号，在侧栏查看原始段落" width="940" />
</p>

</details>

<a id="writing-and-publishing"></a>

## 写作与发布

<a id="tasks"></a>

### 定时生成简报和周报

如果每周都要整理订阅文章，可以在 **任务 → 新建任务** 中选择 **订阅简报**，勾选订阅和剪藏文件夹，设为每周五 18:00 运行。试试这条写作要求。

> 合并本周报道同一件事的文章，选出三条对独立开发者影响最大的变化。每条附上出处，最后推荐一篇值得周末精读的文章。

<p align="center">
  <img src="docs-site/public/images/product-task-results-cn.png" alt="近期任务结果中的项目周报、订阅简报和会议汇总，可定位到本地文件" width="860" />
</p>

每期简报都会保存为带引用的 Markdown 文档。换一组资料和写作要求，还能根据会议纪要生成项目周报，或根据 Agent 对话复盘本周的开发工作。[查看任务模板与设置](https://sag-wiki.zleap.com/zh/docs/scheduled-tasks)

<a id="publish"></a>

### 分享文件与发布网站

把准备公开的文章放进一个文件夹，右键选择 **发布**。读者可以浏览网站，也可以通过 RSS 订阅后续更新。

<p align="center">
  <img src="docs-site/public/images/product-publish-cn.png" alt="为旅行手记选择图文博客主题，预览网站并配置 RSS" width="820" />
</p>

支持图文博客、知识库、简洁列表三种[网站布局](https://sag-wiki.zleap.com/zh/docs/publish)。只想发送一份副本时，可用[文件分享](https://sag-wiki.zleap.com/zh/docs/file-sharing)把文档和配图一起发给朋友。

<a id="technology"></a>

## 技术解析

SAG Wiki 采用 **Zleap 团队研发的 SAG2 检索技术**。建立全文索引和快速搜索都无需调用模型。深入检索时，SAG2 会调用决策模型，从一份文档中提取线索，再到其他文档中查找证据。

**极速索引。** 在论文的 MuSiQue 测试中，SAG2 为 11,656 个段落建立全文索引只用了 **2.36 秒**，索引占用 **25.87 MiB**。

**精准检索。** 以「上次发布为什么延期」为例，SAG2 可以先从会议纪要里找到问题编号，再按编号查到测试报告，定位哪项测试没有通过。

在 EnterpriseRAG-Bench 的 9 种文档规模下，**SAG2 的文档召回率均排名第一**。当文档量达到 511,959 份时，SAG2 的前 5 条结果平均覆盖了 83.15% 的参考文档，比 BM25 高 20.75 个百分点。

在 MuSiQue 的 1,000 道题中，SAG2 的前 10 条检索结果平均覆盖了回答问题所需段落的 **88.46%**（Recall@10）。这一成绩在 11 种方法中排名第一，领先第二名 SAG 5.09 个百分点。

**模型费用。** 在这 1,000 道题的评测中，SAG2 建库的模型费用为 0，检索共花费 **4.27 美元**。与 SAG 的建库和检索总费用（14.85 美元）相比，**节省 71.2%**。两者均不含生成回答的费用。

<p align="center">
  <img src="docs/assets/readme/sag2-enterprise-musique-cn.png" alt="SAG2 在 EnterpriseRAG-Bench 的文档召回率折线图，以及 MuSiQue 上 11 种检索方法的横向条形图。SAG2 的 Recall@10 为 88.46%，排名第一。" width="940" />
</p>

<sub>数据来自 SAG2 论文 12 月 22 日稿。上图为 EnterpriseRAG-Bench 的 500 个问题，折线止于各方法最后测评的规模。下图为 MuSiQue 的 1,000 个问题，仅列出报告了段落召回率的方法。</sub>

[技术介绍](https://sag-wiki.zleap.com/zh/docs/sag2) · [演示视频](https://github.com/user-attachments/assets/439bbb1c-3fd8-41e1-a77b-865e8dce4d48) · [SAG2 论文（arXiv v2）](https://arxiv.org/abs/2610.22588) · [实验与复现](https://github.com/Zleap-AI/SAG-Benchmark)

<a id="advanced"></a>

## 进阶用法

<details>
<summary>本地数据、模型费用与备份</summary>

| 使用场景 | 数据和费用 |
| --- | --- |
| 管理文件、阅读已下载的文章、编辑 Markdown、建立文字索引、快速搜索 | 本地完成，无需模型或 API Key |
| 深入检索、AI 问答、定时写作 | 使用你配置的模型。使用云端服务时，相关问题、资料片段或上下文会发送给服务商，费用取决于所选服务 |
| 云端文档解析、文件分享、网站发布 | 这些操作会上传相应的文件或内容。发布前请核对文件夹及其子目录 |

使用 AI 问答和定时写作前，请先配置回答模型。要让任务按时运行，请保持后台服务开启。换电脑时，可以备份并迁移索引、问答记录和任务。

[模型设置](https://sag-wiki.zleap.com/zh/docs/models) · [备份与恢复](https://sag-wiki.zleap.com/zh/docs/privacy) · [常见问题](https://sag-wiki.zleap.com/zh/docs/faq)

</details>

<a id="agent-guide"></a>

<details>
<summary>让 Claude Code、Codex 和 OpenCode 使用同一份知识库</summary>

安装 SAG Skill 后，Agent 可以搜索资料、读取原文并给出文件路径。例如，用 Claude Code 排查问题后，把对话导入知识库，换到 Codex 也能查到之前的排查过程。

把下面这句话发给 **Claude Code、Codex 或 OpenCode**。

```text
请安装 https://github.com/Zleap-AI/SAG-Wiki/blob/main/cli/skills/sag/SKILL.md 并按其中的 setup 流程配置当前项目。
```

[Agent 接入指南](https://sag-wiki.zleap.com/zh/docs/agents)

</details>

<details>
<summary>CLI、MCP 与 HTTP API</summary>

CLI 可以独立运行，也能与桌面端共用本机的配置和索引。安装 Node.js 18 或更高版本后，在项目目录运行以下命令。

```sh
npm install -g @zleap-ai/sag
sag --version
sag add
sag check
sag --fast "发布流程" .
```

[npm 包](https://www.npmjs.com/package/@zleap-ai/sag)提供 macOS Apple Silicon / Intel、Windows x64 和 Linux ARM64 / x86_64 程序。深入检索需要配置决策模型，请在终端输入密钥。通过 MCP 或 HTTP API 接入时，可以把每个项目的访问范围限定到指定文件夹。

[Skill 安装](cli/skills/sag/references/setup.md#first-use-setup) · [CLI 命令](https://sag-wiki.zleap.com/zh/docs/cli) · [MCP 接入](https://sag-wiki.zleap.com/zh/docs/mcp-guide) · [HTTP API](https://sag-wiki.zleap.com/zh/docs/api-guide)

</details>

<a id="linux-guide"></a>

<details>
<summary>Linux 与 NAS 部署</summary>

在 Linux 主机上安装 CLI 并开启网页服务，就可以通过浏览器访问知识库。

安装 Node.js 18 或更高版本和 npm 后，运行以下命令，在本机打开 `sag api status` 显示的地址。默认端口为 `24681`。

```sh
npm install -g @zleap-ai/sag
sag --version
sag api web start --host 127.0.0.1
sag api status
```

需要从其他设备访问时，请先阅读[网页服务指南](https://sag-wiki.zleap.com/zh/docs/remote-access)，设置访问码并确认网络访问范围。Linux 新配置默认关闭访问码。

使用 NAS 时，建议把原始文档放在 NAS 上，把应用数据和 SQLite 索引放在主机本地磁盘。已有知识库请按指南迁移，避免打开空目录。

</details>

<a id="developer-guide"></a>

<details>
<summary>从源码启动桌面端</summary>

按[开发指南](docs/zh-CN/开发指南.md)准备 Node.js、Rust 和系统依赖，再运行以下命令。

```sh
git clone https://github.com/Zleap-AI/SAG-Wiki.git
cd SAG-Wiki
npm ci
npm run tauri dev
```

开发时可用 `npm run check` 做类型检查，用 `npm test` 运行测试。索引、检索和问答由 `core/` 实现，桌面界面位于 `src/`，CLI 与配套 Skill 位于 `cli/`。

[架构设计](docs/zh-CN/架构设计.md) · [开发文档](docs/zh-CN/README.md) · [第三方许可](src-tauri/licenses/)

</details>

<a id="community"></a>

## 项目与社区

SAG Wiki 采用 [MIT 许可证](LICENSE)。欢迎在 [GitHub](https://github.com/Zleap-AI/SAG-Wiki) 点亮 Star，或加入社区分享你整理资料的方法。

[反馈问题](https://github.com/Zleap-AI/SAG-Wiki/issues) · [参与开发](https://github.com/Zleap-AI/SAG-Wiki/pulls) · [第三方许可](src-tauri/licenses/)

<table align="center">
  <tr><th>Discord</th><th>微信</th></tr>
  <tr>
    <td align="center"><img src="docs/assets/readme/discord-community-qr.jpg" alt="SAG Discord 社区二维码" width="196" /></td>
    <td align="center"><img src="docs/assets/readme/wechat-community-qr.png" alt="SAG 微信交流群二维码" width="196" /></td>
  </tr>
</table>
