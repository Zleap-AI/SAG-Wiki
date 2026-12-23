<p align="center">
  <img src="docs/assets/readme/sag-wiki-logo.png" alt="SAG-Wiki" width="294" />
</p>

<h1 align="center">SAG-Wiki</h1>

<p align="center">
  <strong>English</strong> · <a href="README-CN.md">简体中文</a> · <a href="README-ZH-TW.md">繁體中文</a> · <a href="README-JA.md">日本語</a> · <a href="README-KO.md">한국어</a> · <a href="README-ES.md">Español</a> · <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center">
  <a href="https://arxiv.org/abs/2610.22588"><img alt="Paper" src="https://img.shields.io/badge/paper-arXiv%3A2610.22588-18181b" /></a>
  <a href="https://github.com/Zleap-AI/SAG-Wiki/releases/latest"><img alt="SAG-Wiki version" src="https://img.shields.io/github/v/release/Zleap-AI/SAG-Wiki?label=SAG-Wiki&amp;color=18181b" /></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-3776ab" />
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-339933" />
  <img alt="Svelte" src="https://img.shields.io/badge/Svelte-5-18181b" />
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-MIT-18181b" /></a>
</p>

<p align="center"><strong>Lightweight and easy. Fast indexing. Precise retrieval.</strong></p>

<p align="center">
  A lightweight knowledge base for people and agents. Index and search your local files without LLM calls, then ask questions with answers you can trace to the source.
</p>

https://github.com/user-attachments/assets/e9c5499d-6057-4add-ac7e-f57eae381a2f

## 1.0.0 Update · Discover & Share

- **Publish a website** — Turn a Markdown folder into a website with an RSS feed, or publish just the feed. Choose from three themes, add a password and sync changes hourly.
- **Subscribe** — Save articles and images automatically to your computer. Read offline, search your collection and ask AI questions about it.
- **Discover** — Browse sites by category, read the latest stories and follow the sites you like.

[Explore sag.wiki →](https://sag.wiki/)

## Contents

<p align="center">
  <a href="#project">Project</a> ·
  <a href="#technology">Technology</a> ·
  <a href="#user-guide">User Guide</a> ·
  <a href="#agent-guide">Agent Guide</a> ·
  <a href="#linux-guide">Linux Guide</a> ·
  <a href="#developer-guide">Developer Guide</a> ·
  <a href="#community">Community</a>
</p>

---

<a id="project"></a>

## SAG-Wiki in one minute

[Download the latest desktop release for macOS and Windows](https://github.com/Zleap-AI/SAG-Wiki/releases/latest)

**Install for your agent**

```text
Install https://github.com/Zleap-AI/SAG-Wiki/blob/main/cli/skills/sag/SKILL.md and follow its setup flow for my current project.
```

The installer size excludes optional document conversion components and recognition models downloaded on demand.

Add a folder to make your documents, notes, and code searchable. Find a passage, ask a question across files, open the source behind an answer, or give your coding agent access to the same knowledge base.

- **Light:** no separate database to install; optional recognition components download separately.
- **Fast:** index a million characters in approximately **200 ms**, with no LLM calls for indexing or retrieval.
- **Precise:** our original **SAG2** retrieval technology outperforms RAG, GraphRAG, and other approaches.

The indexing figure above concerns text indexing, excluding document conversion, OCR and table recognition; it is not a whole-PDF completion-time estimate.

Read and edit Markdown, preview HTML, explore related documents, or search from the terminal. PDF, Office, EPUB and CHM documents convert out of the box; image recognition and audio/video transcription are optional components.

For image-heavy DOCX/PPTX files where only text is needed, enable **Office text only** in **Settings → File settings** (off by default). Images and embedded objects are skipped before loading; text inside images is not recognized. See the [folder guide](docs-site/content/docs/folders.en.mdx#office-text-only).

### How it compares

| Capability | **SAG-Wiki** | LLM Wiki | Typical vector RAG |
| --- | --- | --- | --- |
| Getting started | **Add a local folder** | Have an agent read sources and maintain wiki pages | Import documents, split them, and build a vector index |
| Preparing knowledge | **No LLM calls or embeddings** | An LLM writes and updates summaries and links | An embedding model encodes document chunks |
| Knowledge you search | **Original documents, with passage locations** | Generated, interlinked wiki pages | Indexed document chunks |
| File changes | **Watch local files and update the index** | Have the agent revise affected pages | Update affected chunks and embeddings |
| Finding information | **SAG2 evidence retrieval across files** | Navigate and query the maintained wiki | Retrieve by vector similarity, optionally with reranking |
| Everyday use | **Desktop search, cited Q&A, document editing, and relationship exploration** | Agent workflows and a Markdown editor | Depends on the application |
| Agent access | **CLI and a ready-to-install Skill** | Instructions for maintaining and reading the wiki | Application-specific tools or APIs |

The comparison uses [Karpathy's LLM Wiki pattern](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f) and the [standard vector RAG workflow](https://docs.langchain.com/oss/python/deepagents/retrieval). Features vary by implementation.

---

<a id="technology"></a>

## Technology

SAG-Wiki runs on **SAG2, our original retrieval method**. It builds a local index without embeddings or LLM calls, then uses Jev evidence scoring and query-time expansion to find supporting passages across documents. LLMs are used when you choose to generate an answer.

https://github.com/user-attachments/assets/bcdf9dbf-7535-41d6-bd22-bde0ea824525

<p align="center">
  <img src="docs/assets/readme/sag2-retrieval-comparison-en.png" alt="SAG2 Recall@10 exceeds SAG and BM25 on high-difficulty MuSiQue, medium-difficulty 2WikiMultiHopQA, and low-difficulty HotpotQA, with relative percentage gains" width="940" />
</p>

<sub>SAG-Wiki is represented by its underlying SAG2 benchmark results. Recall@10 measures evidence recall in the first ten results. SAG2 uses 1,000 questions per benchmark; MuSiQue was used for method development. SAG and BM25 are reference values from the original SAG paper. Difficulty labels are presentation categories; relative gains use the displayed scores.</sub>

**[Read the SAG2 paper](https://arxiv.org/abs/2610.22588)** · For the method, benchmark results, and reproduction code, see **[SAG-Benchmark](https://github.com/Zleap-AI/SAG-Benchmark)**.

---

<a id="user-guide"></a>

## User Guide

| Feature | What you need |
| --- | --- |
| File indexing and quick search | Add a folder; no API key needed |
| SAG2 semantic retrieval | Configure a decision model; supply an API key when required |
| Cited Q&A | Configure an answer model and API key; SAG2 retrieval also requires a decision model |

SAG-Wiki itself is free and open source. External service charges depend on your chosen provider. Original files stay on your machine; in-depth retrieval and Q&A send the required questions, document passages, or context to the services you configure.

### 1. Download, then add a folder or import data

Download the macOS DMG from the latest release link above, open it, and drag SAG Wiki into Applications. The macOS app, bundled CLI, and DMG are Developer ID signed and notarized by Apple.

Install and open SAG-Wiki, switch the sidebar to **Folders**, then click **+** beside folder management to add the folder you want to search. Your files stay in their original locations.

<p align="center">
  <img src="docs/assets/readme/product-folders-en.png" alt="Local folders and documents in SAG-Wiki" width="940" />
</p>

#### Connect data sources

In the desktop app, open **Settings → Data sources** to import chats and notes or connect an online platform.

- **Chats and notes** can be imported from Claude Code, Codex, Evernote, Google Keep, and Apple Notes (macOS).
- **Online sources** include Notion, Feishu, Lark, Yuque, GitHub, GitLab, DingTalk Docs, Tencent ima, and RSS / Atom. Import on demand or on a schedule.
- **Apify** runs Actors on demand and imports website content or structured results as Markdown.

See the [connection and sync guide](docs-site/content/docs/data-sources.en.mdx) for setup steps.

### 2. Search your files

Use **Search** as soon as basic text is indexed. For mixed or scanned PDFs, OCR and table enhancement continue in the background; file-list states show whether basic text is searchable, enhancement is pending/running, or enhancement failed. Existing text remains searchable after an enhancement failure; image-only scans become searchable only after recognized text is indexed. Wait for completion and check the original for full coverage. Quick search works locally; configure a decision model in **Settings → Models** for in-depth semantic retrieval.

For a local decision model, select **Custom** and enter its model name and base URL (for example, `http://127.0.0.1:8000/v1`), or its complete `/systemone` or `/decisions` endpoint. Choose **No authentication** under **Decision model authentication** if the service does not require an API key; this omits the authorization header and removes the saved decision model key. Endpoints ending in `/v1/decisions` use Luna Decisions, which accepts `input` and returns a `probability` for each answer. Other local decision endpoints use Jev’s `state`, `questions`, and `answers.*.noul` protocol. For the CLI, run `sag config --url http://127.0.0.1:8000/v1 --model YOUR_MODEL --auth none`. To switch back to a keyed service, use `--auth bearer --key-stdin` and enter that service’s key.

<p align="center">
  <img src="docs/assets/readme/product-search-en.png" alt="Search results with the matching source passage" width="940" />
</p>

### 3. Ask questions and check the source

Configure your answer model in **Settings → Models**, then ask in **Chat**. Use `@` to select files, and click a citation to see the passage supporting the answer.

<p align="center">
  <img src="docs/assets/readme/product-chat-en.png" alt="A question answered with document citations in SAG-Wiki" width="940" />
</p>

<p align="center">
  <img src="docs/assets/readme/product-citation-en.png" alt="Opening a citation highlights the original passage" width="940" />
</p>

---

<a id="agent-guide"></a>

## Agent Guide

Give your agent this one sentence:

```text
Install https://github.com/Zleap-AI/SAG-Wiki/blob/main/cli/skills/sag/SKILL.md and follow its setup flow for my current project.
```

SAG supports **Claude Code, Codex, and OpenCode**. The Skill includes CLI installation, configuration, project indexing and verification. **The CLI works without SAG Wiki desktop** and shares its settings and knowledge base when the desktop is installed. Existing settings are reused; API-key-authenticated semantic search needs your own decision model key, entered privately in a terminal. The GitHub Skill link is the canonical installation entry; the agent retrieves its supporting files from the same directory.

With Node.js 18 or later installed:

```sh
npm install -g @zleap-ai/sag
```

The [published npm package](https://www.npmjs.com/package/@zleap-ai/sag) includes **macOS Apple Silicon and Intel (Intel since `0.3.11`), Windows x64 and Linux ARM64 / x86_64** binaries (Linux verified on Ubuntu 24.04 and Debian 12). It requires no Rust toolchain or source compilation. Installing the CLI does not install the desktop app.

<details>
<summary>Manual installation and usage</summary>

If `sag` is already installed, reuse it. Otherwise run the npm command above, then verify the command and complete first-time decision model setup in a terminal:

```sh
sag --version
sag
```

Install the linked [Skill folder](https://github.com/Zleap-AI/SAG-Wiki/tree/main/cli/skills/sag), including `SKILL.md` and `references/`, at the location for your agent:

| Agent | Skill folder |
| --- | --- |
| Codex | `~/.agents/skills/sag/` |
| Claude Code | `~/.claude/skills/sag/` |
| OpenCode | `~/.config/opencode/skills/sag/` |

Start a new agent session. In the project you want to search, add the folder and confirm indexing is ready before searching:

```sh
sag add
sag check
sag "Where is permission checked?" . -m 5
```

For a large folder, use `sag add --timeout 3600` to increase the wait limit. An expired wait does not remove the folder or stop background indexing; use `sag list --json` to inspect progress.

See the Skill's [setup guide](cli/skills/sag/references/setup.md#first-use-setup) for the complete agent workflow and the [CLI guide](docs/en/cli-and-harness.md) for other commands.

</details>

---

<a id="linux-guide"></a>

## Linux Guide

Run SAG Wiki in a browser from a Linux computer or server, without installing the desktop app. The npm CLI has been verified on Ubuntu 24.04 and Debian 12 (ARM64 and x86_64).

**1. Install the CLI.** With Node.js 18 or later and npm installed, run:

```sh
npm install -g @zleap-ai/sag
sag --version
```

On a minimal Ubuntu or Debian installation, install the system certificates if they are missing: `sudo apt install ca-certificates`.

**Using a NAS?** Keep source documents on the NAS and store application data and the SQLite index on a local disk. Before the first start, you can set `export SAG_DATA_DIR=/data/sag` to use a writable local directory. If you already have a library, see [Linux storage and migration](docs-site/content/docs/remote-access.en.mdx#linux-storage-and-migration) first. Pointing SAG at an empty directory opens a new library.

**2. Start the web service.** Run these commands on the Linux host. `0.0.0.0` listens on all IPv4 interfaces; network and firewall rules determine which devices can connect:

```sh
sag api web start --host 0.0.0.0
sag api status
```

For access from the Linux host only, use `--host 127.0.0.1`. The default port is `24681`; if you changed it, omitting `--port` reuses the saved port.

**3. Open SAG Wiki in your browser.** Use the local address shown by `sag api status` on the host, or the LAN address from another device on the same network. The access code is off by default for fresh Linux configurations. To require it, run `sag api web access-code on`, then use `sag api web code` to view the code. Keep the Linux host and background service running. Use a trusted local network, as the web service uses HTTP.

If your cloud server maps a public IP to a private IP, use `sag api web external-url http://PUBLIC_IP:PORT` to save the browser-facing address. This command leaves the web service and access code settings unchanged. See [public access](docs-site/content/docs/remote-access.en.mdx#access-via-a-public-ip-address-or-domain).

To add files, run `sag add /path/to/your/folder` on the Linux host. Quick search works without a model. To stop browser access, run `sag api web stop`. See the [web service guide](docs-site/content/docs/remote-access.en.mdx#start-from-the-cli) for more details.

---

<a id="developer-guide"></a>

## Developer Guide

The **Rust CLI is the runtime foundation**. The `sag` executable starts a shared local service; both terminal commands and the Tauri desktop connect to it through the same client. Indexing, retrieval, and model configuration live in one core, and remain available after the desktop exits.

```mermaid
flowchart TD
    Desktop["Desktop · Svelte + Tauri"] --> Client["sag-client"]
    Agent["Terminal / Agent · sag CLI"] --> Client
    Client --> Service["sag service serve · Rust core"]
    Service --> Local["Local files + SQLite index"]
    Service --> Jev["Jev · evidence retrieval"]
    Service --> LLM["LLM · answer generation"]
```

| Directory | Contents |
| --- | --- |
| `src/` | Desktop interface |
| `src-tauri/` | Desktop system features and service connection |
| `cli/` | Command-line entry point and Skill installation |
| `core/` | Indexing, retrieval, and Q&A |
| `client/`, `protocol/` | Client communication and protocol |

Follow the [environment guide](docs/en/development.md#environment) to prepare Node.js, Rust, and your platform's Tauri development dependencies, then run:

```sh
git clone https://github.com/Zleap-AI/SAG-Wiki.git
cd SAG-Wiki
npm ci
npm run tauri dev
```

After changes, run `npm run check` and `npm test`; the [checks section](docs/en/development.md#code-checks) lists all validation commands. See the [development guide](docs/en/development.md), [architecture](docs/en/architecture.md), and [documentation index](docs/en/README.md) for builds and implementation details.

---

## Contributing and License

Contributions are welcome through [Issues](https://github.com/Zleap-AI/SAG-Wiki/issues) and [Pull Requests](https://github.com/Zleap-AI/SAG-Wiki/pulls). For changes to the application, follow the [development guide](docs/en/development.md); retrieval research and reproduction code live in [SAG-Benchmark](https://github.com/Zleap-AI/SAG-Benchmark).

SAG-Wiki is released under the [MIT License](LICENSE). Third-party notices are in [src-tauri/licenses](src-tauri/licenses/).

---

<a id="community"></a>

## Community

Join the SAG community on Discord or WeChat to connect with maintainers and other users.

<table align="center">
  <tr>
    <th>Discord</th>
    <th>WeChat</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/readme/discord-community-qr.jpg" alt="SAG Discord community QR code" width="220" /></td>
    <td align="center"><img src="docs/assets/readme/wechat-community-qr.png" alt="SAG WeChat community QR code" width="220" /></td>
  </tr>
</table>
