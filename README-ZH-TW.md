<p align="center">
  <img src="docs/assets/readme/sag-wiki-logo.png" alt="SAG Wiki" width="96" />
</p>

<h1 align="center">SAG Wiki</h1>

<p align="center">
  <a href="README.md">English</a> · <a href="README-CN.md">简体中文</a> · <strong>繁體中文</strong> · <a href="README-JA.md">日本語</a> · <a href="README-KO.md">한국어</a> · <a href="README-ES.md">Español</a> · <a href="CHANGELOG.md">更新記錄</a>
</p>

<p align="center">
  <a href="https://arxiv.org/abs/2610.22588"><img alt="論文" src="https://img.shields.io/badge/paper-arXiv%3A2610.22588-18181b" /></a>
  <a href="https://github.com/Zleap-AI/SAG-Wiki/releases/latest"><img alt="SAG-Wiki 版本" src="https://img.shields.io/github/v/release/Zleap-AI/SAG-Wiki?label=SAG-Wiki&amp;color=18181b" /></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-3776ab" />
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-339933" />
  <img alt="Svelte" src="https://img.shields.io/badge/Svelte-5-18181b" />
  <a href="LICENSE"><img alt="授權" src="https://img.shields.io/badge/license-MIT-18181b" /></a>
</p>

<p align="center"><strong>開放原始碼、免費的本機知識管理平台</strong></p>

<p align="center">輕量易用，極速索引，精準檢索。</p>

https://github.com/user-attachments/assets/fa05e819-da5c-4d5d-a2a6-e1462e1e2a92

## 目錄

<p align="center">
  <a href="#user-guide">快速開始</a> ·
  <a href="#sources">收集資料</a> ·
  <a href="#writing">閱讀與整理</a> ·
  <a href="#writing-and-publishing">寫作與發佈</a> ·
  <a href="#technology">技術解析</a> ·
  <a href="#advanced">進階用法</a> ·
  <a href="#community">專案與社群</a>
</p>

---

<a id="user-guide"></a>

## 快速開始

SAG Wiki 就像 **Notion + Obsidian + Typora + Feedly**，用它就能在本機整理資料、寫 Markdown 筆記、訂閱網站。

在本機建立全文索引無需向量化，也不呼叫大型語言模型，**模型費用為 0**。無需 API Key，離線也能搜尋檔名和正文。

1. [下載 macOS 或 Windows 版](https://github.com/Zleap-AI/SAG-Wiki/releases/latest)，安裝並開啟 SAG Wiki。
2. 點選側欄「資料夾管理」旁的 **＋**，選擇本機資料夾。原始檔案留在原處，無需上傳。
3. 在 **搜尋** 頁選擇 **快速**，輸入檔名或正文中的關鍵字，點選結果查看原文。

索引在背景建立，已索引的檔案可以立即搜尋。修改檔案後，索引會自動更新。

[使用文件](https://sag-wiki.zleap.com/zh-TW/docs)

<a id="sources"></a>

## 收集資料

### 檔案與資料來源

新增存放研究報告的本機資料夾後，開啟 **設定 → 資料來源**，匯入飛書裡的專案方案和 Codex 的對話紀錄。現在，搜尋專案名稱就能同時尋找這三類資料。

- **本機檔案**　直接新增 PDF、Office 文件、電子書、Markdown 和程式碼所在的資料夾。
- **線上文件**　連接 Notion、飛書、語雀、GitHub 等平台，選擇要定期同步的內容。
- **網頁與筆記**　用[瀏覽器擴充功能](https://sag-wiki.zleap.com/zh-TW/docs/web-clipper)擷取文章，或匯入已有筆記。
- **AI 對話與產物**　把 Claude Code、Codex 等應用的對話儲存為 Markdown，按原格式歸檔它們產生的檔案。

<details>
<summary>查看全部資料來源和匯入方式</summary>

| 來源 | 可以儲存或檢索的內容 |
| --- | --- |
| 本機檔案 | Markdown、PDF、Office、電子書、HTML、程式碼。圖片辨識和音訊與影片轉寫可按需設定 |
| [網站與 RSS](https://sag-wiki.zleap.com/zh-TW/docs/subscriptions) | 訂閱網站、匯入 RSS / Atom，或用[瀏覽器擴充功能](https://sag-wiki.zleap.com/zh-TW/docs/web-clipper)擷取目前的網頁 |
| [線上文件](https://sag-wiki.zleap.com/zh-TW/docs/data-sources) | Notion、飛書、Lark、語雀、釘釘文件、騰訊 ima，以及 GitHub、GitLab 中的 Markdown |
| [個人筆記](https://sag-wiki.zleap.com/zh-TW/docs/data-sources) | Evernote、Google Keep、Apple Notes（macOS） |
| Agent 對話和產物 | Claude Code、Claude Desktop、Codex、WorkBuddy 的本機對話與產生的檔案 |
| [API 請求](https://sag-wiki.zleap.com/zh-TW/docs/data-source-api) 和 [Apify](https://sag-wiki.zleap.com/zh-TW/docs/data-source-apify) | 選擇API返回的欄位，或採集網頁內容，儲存為 Markdown |

在資料夾空白處右鍵選擇 **匯入資料**，可以把新資料直接儲存到目前的目錄。

<p align="center">
  <img src="docs-site/public/images/product-chat-import-cn.png" alt="從 Claude Code 挑選會話，預覽將寫入本機的聊天紀錄" width="860" />
</p>

[連接與同步指南](https://sag-wiki.zleap.com/zh-TW/docs/data-sources) · [設定定時同步](https://sag-wiki.zleap.com/zh-TW/docs/data-source-scheduled-sync)

</details>

<a id="subscriptions"></a>

### 網站與 RSS 訂閱

在桌面版的 **發現** 頁搜尋「[极客公园](https://sag.wiki/#feed/ai-8015ad210f264584)」，開啟一篇文章。點選 **下載** 儲存單篇文章和插圖，點選 **訂閱** 持續接收新文章。如果已有 RSS 或 Atom 位址，也可以在 **設定 → 資料來源** 中新增。

<p align="center">
  <a href="https://www.geekpark.net/news/375834"><img src="docs/assets/readme/geekpark-subscription-cn.png" alt="在 SAG Wiki 的「發現」頁閱讀极客公园的文章，右上角可下載單篇文章或訂閱網站" width="940" /></a>
</p>

透過「發現」訂閱的網站各有一個本機資料夾。桌面版執行時，每小時同步一次新文章和插圖。**取消訂閱後，已下載的檔案仍會保留。**

<details>
<summary>查看訂閱文章在電腦裡的儲存方式</summary>

以极客公园為例，訂閱的文章和插圖預設儲存在文件目錄下。

```text
sag-wiki/
└── subscriptions/
    └── 极客公园/
        ├── 自变量发布椰仔，兑现具身大模型的硬件红利.md
        ├── 我们试了拓竹版「扫一扫」，比想象中好玩.md
        └── assets/
```

你可以用其他 Markdown 編輯器開啟這些文章。如果修改過本機內容，後續更新會另存一份。[瞭解訂閱與同步](https://sag-wiki.zleap.com/zh-TW/docs/subscriptions)

</details>

<a id="writing"></a>

## 閱讀與整理

### Markdown 編輯與摘錄

閱讀時，選取文字並點選 **摘錄**，同一篇文章的摘錄會彙整到一份 Markdown 筆記裡。點選醒目標示處可以補充自己的想法，原文保持不變。

<table>
  <tr>
    <td width="50%"><img src="docs-site/public/images/product-excerpt-cn.png" alt="選中發佈流程中的一段文字，儲存摘錄" /></td>
    <td width="50%"><img src="docs-site/public/images/product-document-map-cn.png" alt="在文件結構心智圖中展開並修改章節正文" /></td>
  </tr>
  <tr>
    <td align="center">選取文字，儲存摘錄或直接提問</td>
    <td align="center">展開結構心智圖，直接修改標題和正文</td>
  </tr>
</table>

在[所見即所得編輯器](https://sag-wiki.zleap.com/zh-TW/docs/files)裡，輸入 `@` 可以引用其他檔案或段落。長文可以切換到結構心智圖，直接編輯章節。儲存後，改動會寫入本機 `.md` 檔案。

<a id="search"></a>

### 搜尋與 AI 問答

記得幾個關鍵字，就能用快速搜尋找到原文。需要對照多份資料時，設定回答模型，選中專案資料夾，試著這樣問。

> 上次發佈為什麼延期？請對照會議紀要和驗收清單，列出已經解決的問題，並註明出處。

<p align="center">
  <img src="docs-site/public/images/product-search-cn.png" alt="搜尋結果與原文並排展示，命中的文字在正文中醒目標示" width="940" />
</p>

點選回答中的引用編號即可查看原文。把回答儲存為筆記後，即使原文有改動，也能對照當時的摘錄核對結論。

<details>
<summary>查看帶引用的問答和原文定位</summary>

<p align="center">
  <img src="docs-site/public/images/product-chat-cn.png" alt="根據本機文件回答發佈流程問題，附帶編號引用" width="940" />
  <img src="docs-site/public/images/product-citation-cn.png" alt="點選引用編號，在側欄查看原始段落" width="940" />
</p>

</details>

<a id="writing-and-publishing"></a>

## 寫作與發佈

<a id="tasks"></a>

### 排程產生簡報和週報

如果每週都要整理訂閱文章，可以在 **任務 → 新增任務** 中選擇 **訂閱簡報**，勾選訂閱和擷取資料夾，設為每週五 18:00 執行。可以試試以下寫作指示。

> 合併本週報道同一件事的文章，選出三條對獨立開發者影響最大的變化。每條附上出處，最後推薦一篇值得週末精讀的文章。

<p align="center">
  <img src="docs-site/public/images/product-task-results-cn.png" alt="近期任務結果中的專案週報、訂閱簡報和會議彙整，可定位到本機檔案" width="860" />
</p>

每期簡報都會儲存為帶引用的 Markdown 文件。換一組資料和寫作要求，還能根據會議紀要產生專案週報，或根據 Agent 對話回顧本週的開發工作。[查看任務範本與設定](https://sag-wiki.zleap.com/zh-TW/docs/scheduled-tasks)

<a id="publish"></a>

### 分享檔案與發佈網站

把準備公開的文章放進一個資料夾，右鍵選擇 **發佈**。讀者可以瀏覽網站，也可以透過 RSS 訂閱後續更新。

<p align="center">
  <img src="docs-site/public/images/product-publish-cn.png" alt="為旅行手記選擇圖文部落格主題，預覽網站並設定 RSS" width="820" />
</p>

支持圖文部落格、知識庫、簡潔列表三種[網站佈局](https://sag-wiki.zleap.com/zh-TW/docs/publish)。只想傳送一份副本時，可用[檔案分享](https://sag-wiki.zleap.com/zh-TW/docs/file-sharing)把文件和插圖一起發給朋友。

<a id="technology"></a>

## 技術解析

SAG Wiki 採用 **Zleap 團隊研發的 SAG2 檢索技術**。建立全文索引和快速搜尋都無需呼叫模型。深入檢索時，SAG2 會呼叫決策模型，從一份文件中提取線索，再到其他文件中尋找證據。

**極速索引。** 在論文的 MuSiQue 測試中，SAG2 為 11,656 個段落建立全文索引只用了 **2.36 秒**，索引佔用 **25.87 MiB**。

**精準檢索。** 以「上次發佈為什麼延期」為例，SAG2 可以先從會議紀要裡找到問題編號，再按編號查到測試報告，定位哪項測試沒有通過。

在 EnterpriseRAG-Bench 的 9 種文件規模下，**SAG2 的文件召回率均排名第一**。當文件量達到 511,959 份時，SAG2 的前 5 條結果平均覆蓋了 83.15% 的參考文件，比 BM25 高 20.75 個百分點。

在 MuSiQue 的 1,000 道題中，SAG2 的前 10 條檢索結果平均覆蓋了回答問題所需段落的 **88.46%**（Recall@10）。這一成績在 11 種方法中排名第一，領先第二名 SAG 5.09 個百分點。

**模型費用。** 在這 1,000 道題的評測中，SAG2 建庫的模型費用為 0，檢索共花費 **4.27 美元**。與 SAG 的建庫和檢索總費用（14.85 美元）相比，**節省 71.2%**。兩者均不含產生回答的費用。

<p align="center">
  <img src="docs/assets/readme/sag2-enterprise-musique-zh-tw.png" alt="SAG2 在 EnterpriseRAG-Bench 的文件召回率折線圖，以及 MuSiQue 上 11 種檢索方法的橫向條形圖。SAG2 的 Recall@10 為 88.46%，排名第一。" width="940" />
</p>

<sub>資料來自 SAG2 論文 12 月 22 日稿。上圖為 EnterpriseRAG-Bench 的 500 個問題，折線止於各方法最後測評的規模。下圖為 MuSiQue 的 1,000 個問題，僅列出報告了段落召回率的方法。</sub>

[技術介紹](https://sag-wiki.zleap.com/zh-TW/docs/sag2) · [示範影片](https://github.com/user-attachments/assets/439bbb1c-3fd8-41e1-a77b-865e8dce4d48) · [SAG2 論文（arXiv v2）](https://arxiv.org/abs/2610.22588) · [實驗與復現](https://github.com/Zleap-AI/SAG-Benchmark)

<a id="advanced"></a>

## 進階用法

<details>
<summary>本機資料、模型費用與備份</summary>

| 使用場景 | 資料和費用 |
| --- | --- |
| 管理檔案、閱讀已下載的文章、編輯 Markdown、建立文字索引、快速搜尋 | 本機完成，無需模型或 API Key |
| 深入檢索、AI 問答、排程寫作 | 使用你設定的模型。使用雲端服務時，相關問題、資料片段或上下文會傳送給服務供應商，費用取決於所選服務 |
| 雲端文件解析、檔案分享、網站發佈 | 這些操作會上傳相應的檔案或內容。發佈前請核對資料夾及其子目錄 |

使用 AI 問答和排程寫作前，請先設定回答模型。要讓任務按時執行，請保持背景服務開啟。換電腦時，可以備份並移轉索引、問答紀錄和任務。

[模型設定](https://sag-wiki.zleap.com/zh-TW/docs/models) · [備份與還原](https://sag-wiki.zleap.com/zh-TW/docs/privacy) · [常見問題](https://sag-wiki.zleap.com/zh-TW/docs/faq)

</details>

<a id="agent-guide"></a>

<details>
<summary>讓 Claude Code、Codex 和 OpenCode 使用同一份知識庫</summary>

安裝 SAG Skill 後，Agent 可以搜尋資料、讀取原文並給出檔案路徑。例如，用 Claude Code 排查問題後，把對話匯入知識庫，換到 Codex 也能查到之前的排查過程。

把下面這句話發給 **Claude Code、Codex 或 OpenCode**。

```text
請安裝 https://github.com/Zleap-AI/SAG-Wiki/blob/main/cli/skills/sag/SKILL.md 並按其中的 setup 流程設定目前的專案。
```

[Agent 接入指南](https://sag-wiki.zleap.com/zh-TW/docs/agents)

</details>

<details>
<summary>CLI、MCP 與 HTTP API</summary>

CLI 可以獨立執行，也能與桌面版共用本機的設定和索引。安裝 Node.js 18 或更高版本後，在專案目錄執行以下指令。

```sh
npm install -g @zleap-ai/sag
sag --version
sag add
sag check
sag --fast "發佈流程" .
```

[npm 套件](https://www.npmjs.com/package/@zleap-ai/sag)提供 macOS Apple Silicon / Intel、Windows x64 和 Linux ARM64 / x86_64 程式。深入檢索需要設定決策模型，請在終端機輸入金鑰。透過 MCP 或 HTTP API 接入時，可以把每個專案的存取範圍限定到指定資料夾。

[Skill 安裝](cli/skills/sag/references/setup.md#first-use-setup) · [CLI 指令](https://sag-wiki.zleap.com/zh-TW/docs/cli) · [MCP 接入](https://sag-wiki.zleap.com/zh-TW/docs/mcp-guide) · [HTTP API](https://sag-wiki.zleap.com/zh-TW/docs/api-guide)

</details>

<a id="linux-guide"></a>

<details>
<summary>Linux 與 NAS 部署</summary>

在 Linux 主機上安裝 CLI 並開啟網頁服務，就可以透過瀏覽器存取知識庫。

安裝 Node.js 18 或更高版本和 npm 後，執行以下指令，在本機開啟 `sag api status` 顯示的位址。預設連接埠為 `24681`。

```sh
npm install -g @zleap-ai/sag
sag --version
sag api web start --host 127.0.0.1
sag api status
```

需要從其他裝置存取時，請先閱讀[網頁服務指南](https://sag-wiki.zleap.com/zh-TW/docs/remote-access)，設定存取碼並確認網路存取範圍。Linux 新設定預設關閉存取碼。

使用 NAS 時，建議把原始檔案放在 NAS 上，把應用程式資料和 SQLite 索引放在主機的本機磁碟。已有知識庫請按指南移轉，避免開啟空目錄。

</details>

<a id="developer-guide"></a>

<details>
<summary>從原始碼啟動桌面版</summary>

按[開發指南](docs/zh-CN/开发指南.md)準備 Node.js、Rust 和系統依賴，再執行以下指令。

```sh
git clone https://github.com/Zleap-AI/SAG-Wiki.git
cd SAG-Wiki
npm ci
npm run tauri dev
```

開發時可用 `npm run check` 做型別檢查，用 `npm test` 執行測試。索引、檢索和問答由 `core/` 實現，桌面介面位於 `src/`，CLI 與配套 Skill 位於 `cli/`。

[架構設計](docs/zh-CN/架构设计.md) · [開發文件](docs/zh-CN/README.md) · [第三方授權](src-tauri/licenses/)

</details>

<a id="community"></a>

## 專案與社群

SAG Wiki 採用 [MIT 授權條款](LICENSE)。歡迎在 [GitHub](https://github.com/Zleap-AI/SAG-Wiki) 點亮 Star，或加入社群分享你整理資料的方法。

[回報問題](https://github.com/Zleap-AI/SAG-Wiki/issues) · [參與開發](https://github.com/Zleap-AI/SAG-Wiki/pulls) · [第三方授權](src-tauri/licenses/)

<table align="center">
  <tr><th>Discord</th><th>WeChat</th></tr>
  <tr>
    <td align="center"><img src="docs/assets/readme/discord-community-qr.jpg" alt="SAG Discord 社群二維碼" width="196" /></td>
    <td align="center"><img src="docs/assets/readme/wechat-community-qr.png" alt="SAG WeChat交流群二維碼" width="196" /></td>
  </tr>
</table>
