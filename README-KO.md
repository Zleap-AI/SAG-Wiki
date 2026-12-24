<p align="center">
  <img src="docs/assets/readme/sag-wiki-logo.png" alt="SAG Wiki" width="96" />
</p>

<h1 align="center">SAG Wiki</h1>

<p align="center">
  <a href="README.md">English</a> · <a href="README-CN.md">简体中文</a> · <a href="README-ZH-TW.md">繁體中文</a> · <a href="README-JA.md">日本語</a> · <strong>한국어</strong> · <a href="README-ES.md">Español</a> · <a href="CHANGELOG.md">변경 기록</a>
</p>

<p align="center">
  <a href="https://arxiv.org/abs/2610.22588"><img alt="논문" src="https://img.shields.io/badge/paper-arXiv%3A2610.22588-18181b" /></a>
  <a href="https://github.com/Zleap-AI/SAG-Wiki/releases/latest"><img alt="SAG-Wiki 버전" src="https://img.shields.io/github/v/release/Zleap-AI/SAG-Wiki?label=SAG-Wiki&amp;color=18181b" /></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-3776ab" />
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-339933" />
  <img alt="Svelte" src="https://img.shields.io/badge/Svelte-5-18181b" />
  <a href="LICENSE"><img alt="라이선스" src="https://img.shields.io/badge/license-MIT-18181b" /></a>
</p>

<p align="center"><strong>무료 오픈 소스 로컬 지식 관리 플랫폼</strong></p>

<p align="center">가볍고 간편한 사용법, 빠른 색인, 정확한 검색.</p>

https://github.com/user-attachments/assets/cd26e2c1-6e95-4118-b5f1-e7239befd61c

## 목차

<p align="center">
  <a href="#user-guide">빠른 시작</a> ·
  <a href="#sources">자료 수집</a> ·
  <a href="#writing">읽기와 정리</a> ·
  <a href="#writing-and-publishing">작성과 게시</a> ·
  <a href="#technology">검색 기술 소개</a> ·
  <a href="#advanced">고급 사용법</a> ·
  <a href="#community">프로젝트와 커뮤니티</a>
</p>

---

<a id="user-guide"></a>

## 빠른 시작

**Notion + Obsidian + Typora + Feedly**처럼 내 컴퓨터에서 자료를 정리하고 Markdown으로 노트를 쓰고 웹사이트를 구독할 수 있습니다.

로컬에서 본문을 색인할 때 벡터 변환이나 대규모 언어 모델 호출이 필요 없어 **모델 사용료가 들지 않습니다**. API 키 없이 오프라인에서도 파일 이름과 본문을 검색할 수 있습니다.

1. [macOS 또는 Windows용 SAG Wiki를 다운로드](https://github.com/Zleap-AI/SAG-Wiki/releases/latest)하고 설치한 다음 앱을 엽니다.
2. 사이드바의 **폴더 관리** 옆 **＋** 버튼을 눌러 로컬 폴더를 선택합니다. 원본 파일은 기존 위치에 그대로 두고 업로드할 필요가 없습니다.
3. **검색**에서 **빠른** 모드를 선택하고 파일 이름이나 본문 일부를 입력합니다. 결과를 클릭하면 원문을 볼 수 있습니다.

색인은 백그라운드에서 진행되며 완료된 파일부터 바로 검색할 수 있습니다. 파일을 수정하면 색인도 자동으로 갱신됩니다.

[사용 설명서](https://sag-wiki.zleap.com/ko/docs)

<a id="sources"></a>

## 자료 수집

### 파일과 데이터 소스

조사 보고서가 있는 폴더를 추가하고 **설정 → 데이터 소스**에서 Feishu의 프로젝트 기획서와 Codex 대화를 가져옵니다. 이제 프로젝트 이름으로 세 가지 자료를 한 번에 찾을 수 있습니다.

- **로컬 파일** — PDF, Office 문서, 전자책, Markdown, 코드 등이 들어 있는 폴더를 추가합니다.
- **온라인 문서** — Notion, Feishu, Yuque, GitHub 등을 연결하고 정기적으로 동기화할 자료를 선택합니다.
- **웹페이지와 노트** — [브라우저 확장 프로그램](https://sag-wiki.zleap.com/ko/docs/web-clipper)으로 기사를 저장하거나 기존 노트를 가져옵니다.
- **AI 대화와 결과물** — Claude Code와 Codex 대화를 Markdown으로 저장하고 생성된 파일은 원래 형식으로 보관합니다.

<details>
<summary>모든 데이터 소스와 가져오기 방법</summary>

| 데이터 소스 | 저장하거나 검색할 수 있는 내용 |
| --- | --- |
| 로컬 파일 | Markdown, PDF, Office 문서, 전자책, HTML, 코드. 이미지 인식과 오디오 및 동영상의 음성 텍스트 변환도 선택 가능 |
| [웹사이트와 RSS](https://sag-wiki.zleap.com/ko/docs/subscriptions) | 사이트 구독, RSS 또는 Atom 피드 가져오기, [브라우저 확장 프로그램](https://sag-wiki.zleap.com/ko/docs/web-clipper)으로 현재 페이지 저장 |
| [온라인 문서](https://sag-wiki.zleap.com/ko/docs/data-sources) | Notion, Feishu, Lark, Yuque, DingTalk Docs, Tencent ima 및 GitHub와 GitLab의 Markdown 파일 |
| [개인 노트](https://sag-wiki.zleap.com/ko/docs/data-sources) | Evernote, Google Keep, Apple 메모(macOS) |
| 에이전트 대화와 결과물 | Claude Code, Claude Desktop, Codex, WorkBuddy의 로컬 대화 기록과 생성 파일 |
| [API 요청](https://sag-wiki.zleap.com/ko/docs/data-source-api)과 [Apify](https://sag-wiki.zleap.com/ko/docs/data-source-apify) | API 응답에서 선택한 필드 또는 웹에서 수집한 내용을 Markdown으로 저장 |

폴더의 빈 곳을 마우스 오른쪽 버튼으로 클릭하고 **데이터 가져오기**를 선택하면 현재 폴더에 자료를 저장할 수 있습니다.

<p align="center">
  <img src="docs-site/public/images/product-chat-import-en.png" alt="Claude Code 대화 선택 및 로컬 파일 미리 보기" width="860" />
</p>

[데이터 소스 연결과 동기화](https://sag-wiki.zleap.com/ko/docs/data-sources) · [동기화 예약](https://sag-wiki.zleap.com/ko/docs/data-source-scheduled-sync)

</details>

<a id="subscriptions"></a>

### 웹사이트와 RSS 구독

**둘러보기**에서 [Google AI Blog](https://sag.wiki/?lang=en#feed/ai-528209c39aae5ec7)를 검색하고 기사를 엽니다. 기사와 이미지를 저장하려면 **다운로드**, 사이트의 새 글을 받아 보려면 **구독**을 누릅니다. **설정 → 데이터 소스**에서 RSS 또는 Atom 주소를 직접 추가할 수도 있습니다.

<p align="center">
  <a href="https://blog.google/innovation-and-ai/technology/ai/google-ai-tips-2026/"><img src="docs/assets/readme/google-ai-blog-subscription-en.jpg" alt="둘러보기에서 연 Google AI Blog 기사와 오른쪽 위의 다운로드 및 구독 버튼" width="940" /></a>
</p>

둘러보기에서 구독한 사이트마다 로컬 폴더가 생깁니다. 데스크톱 앱이 실행 중이면 한 시간마다 새 글과 이미지를 동기화합니다. **구독을 취소해도 이미 다운로드한 파일은 유지됩니다.**

<details>
<summary>구독한 기사 저장 위치</summary>

Google AI Blog를 구독하면 문서 폴더에 다음과 같이 기사가 저장됩니다.

```text
sag-wiki/
└── subscriptions/
    └── Google AI Blog/
        ├── 70 of our most helpful tips and prompts of 2026.md
        ├── Introducing EmbeddingGemma for Biomedicine.md
        └── assets/
```

다른 Markdown 편집기에서도 기사를 열 수 있습니다. 직접 수정한 기사에 업데이트가 있으면 새 내용은 별도 파일로 저장됩니다. [구독과 동기화 자세히 보기](https://sag-wiki.zleap.com/ko/docs/subscriptions)

</details>

<a id="writing"></a>

## 읽기와 정리

### Markdown 편집과 발췌

본문을 선택하고 **발췌**를 누르면 같은 기사의 발췌문이 하나의 Markdown 노트에 모입니다. 강조 표시된 부분을 클릭하면 원문을 바꾸지 않고 의견을 덧붙일 수 있습니다.

<table>
  <tr>
    <td width="50%"><img src="docs-site/public/images/product-excerpt-en.png" alt="출시 절차 문서에서 발췌문 저장" /></td>
    <td width="50%"><img src="docs-site/public/images/product-document-map-en.png" alt="문서 맵에서 섹션 편집" /></td>
  </tr>
  <tr>
    <td align="center">선택한 부분을 발췌하거나 질문하기</td>
    <td align="center">문서 맵에서 제목과 본문 편집</td>
  </tr>
</table>

[시각적 편집기](https://sag-wiki.zleap.com/ko/docs/files)에서 `@`를 입력하면 다른 파일이나 문단을 인용할 수 있습니다. 긴 글은 문서 맵에서 섹션별로 편집합니다. 저장하면 로컬 `.md` 파일에 변경 사항이 반영됩니다.

<a id="search"></a>

### 검색과 AI 답변

단어가 몇 개 떠오른다면 빠른 검색을 사용하세요. 여러 자료를 비교하려면 답변 모델을 설정하고 프로젝트 폴더를 선택한 다음 아래와 같이 질문해 보세요.

> 지난번 출시가 지연된 이유가 뭐야? 회의록과 인수 점검표를 비교해서 해결한 문제를 정리하고 출처를 알려 줘.

<p align="center">
  <img src="docs-site/public/images/product-search-en.png" alt="검색 결과와 일치하는 부분을 강조한 원문" width="940" />
</p>

인용 번호를 클릭하면 해당 원문이 열립니다. 답변을 노트로 저장하면 원문이 바뀐 뒤에도 저장 당시의 발췌문과 대조할 수 있습니다.

<details>
<summary>인용이 포함된 답변과 원문 보기</summary>

<p align="center">
  <img src="docs-site/public/images/product-chat-en.png" alt="출시 절차에 대한 답변과 인용 번호" width="940" />
  <img src="docs-site/public/images/product-citation-en.png" alt="인용을 클릭하면 사이드바에 해당 원문 표시" width="940" />
</p>

</details>

<a id="writing-and-publishing"></a>

## 작성과 게시

<a id="tasks"></a>

### 구독 요약 및 주간 보고서 예약

**작업 → 새 작업**에서 **구독 요약**을 선택하고 구독 및 스크랩 폴더를 지정합니다. 매주 금요일 18시에 실행하도록 설정하고 다음과 같이 요청해 보세요.

> 이번 주에 같은 소식을 다룬 기사를 묶고 독립 개발자에게 가장 중요한 소식 세 가지를 골라 줘. 각각 출처를 표시하고 주말에 읽을 기사 한 편을 추천해 줘.

<p align="center">
  <img src="docs-site/public/images/product-task-results-en.png" alt="최근 주간 보고서, 구독 요약, 회의 요약과 로컬 파일 링크" width="860" />
</p>

요약은 출처가 포함된 Markdown 파일로 저장됩니다. 폴더와 지시 사항을 바꾸면 회의록으로 주간 보고서를 작성하거나 에이전트와의 대화로 한 주의 작업을 돌아볼 수 있습니다. [작업 템플릿과 설정](https://sag-wiki.zleap.com/ko/docs/scheduled-tasks)

<a id="publish"></a>

### 파일 공유와 웹사이트 게시

공개할 기사를 폴더에 모은 뒤 마우스 오른쪽 버튼으로 클릭하고 **게시**를 선택합니다. 독자는 사이트를 방문하거나 RSS로 구독할 수 있습니다.

<p align="center">
  <img src="docs-site/public/images/product-publish-en.png" alt="여행 블로그 미리 보기 및 RSS 설정" width="820" />
</p>

사진 블로그, 지식 베이스, 간단한 목록에 맞는 세 가지 [사이트 레이아웃](https://sag-wiki.zleap.com/ko/docs/publish)을 제공합니다. 이미지가 포함된 기사 사본을 보내려면 [파일 공유](https://sag-wiki.zleap.com/ko/docs/file-sharing)를 사용하세요.

<a id="technology"></a>

## 검색 기술 소개

SAG Wiki는 **Zleap 팀이 개발한 검색 기술 SAG2**를 사용합니다. 본문 색인과 빠른 검색에는 모델이 필요하지 않습니다. 심층 검색은 판단 모델로 한 문서에서 단서를 찾고 다른 문서에서 관련 근거를 찾습니다.

**빠른 색인.** 논문의 MuSiQue 평가에서 SAG2는 11,656개 문단을 **2.36초** 만에 색인했습니다. 색인 크기는 **25.87 MiB**였습니다.

**정확한 검색.** 출시 지연 사례에서는 회의록에서 문제 번호를 찾고 그 번호로 테스트 보고서를 검색해 어떤 검사를 통과하지 못했는지 확인할 수 있습니다.

EnterpriseRAG-Bench에서 **SAG2는 아홉 가지 문서 규모 모두에서 문서 재현율 1위**를 기록했습니다. 문서가 511,959개일 때 상위 5개 결과에 참조 문서의 평균 83.15%가 포함되어 BM25보다 20.75%포인트 높았습니다.

MuSiQue의 1,000개 질문에서 SAG2의 상위 10개 검색 결과에 포함된 정답 근거 문단의 비율은 평균 **88.46%** (Recall@10)였습니다. 11개 방법 중 1위로, 2위인 SAG보다 5.09%포인트 높았습니다.

**모델 사용료.** 이 1,000개 질문에서 SAG2의 색인 비용은 0달러, 검색 비용은 **4.27달러**였습니다. SAG의 색인 및 검색 비용 14.85달러보다 **71.2% 절감**했습니다. 두 수치 모두 답변 생성 비용을 제외했습니다.

<p align="center">
  <img src="docs/assets/readme/sag2-enterprise-musique-ko.png" alt="SAG2는 아홉 가지 규모에서 문서 재현율 1위, MuSiQue에서 Recall@10 88.46%로 11개 방법 중 1위" width="940" />
</p>

<sub>SAG2 논문 12월 22일 초안 기준입니다. 위 그래프는 EnterpriseRAG-Bench의 500개 질문을 비교하며 각 선은 해당 방법을 평가한 최대 규모에서 끝납니다. 아래 그래프는 MuSiQue의 1,000개 질문에 대한 문단 재현율을 보고한 방법만 비교합니다.</sub>

[기술 개요](https://sag-wiki.zleap.com/ko/docs/sag2) · [데모](https://github.com/user-attachments/assets/bcdf9dbf-7535-41d6-bd22-bde0ea824525) · [SAG2 논문(arXiv v2)](https://arxiv.org/abs/2610.22588) · [실험과 재현 방법](https://github.com/Zleap-AI/SAG-Benchmark)

<a id="advanced"></a>

## 고급 사용법

<details>
<summary>로컬 데이터, 모델 사용료와 백업</summary>

| 작업 | 데이터와 비용 |
| --- | --- |
| 파일 관리, 내려받은 기사 읽기, Markdown 편집, 본문 색인, 빠른 검색 | 로컬에서 실행하며 모델과 API 키가 필요 없음 |
| 심층 검색, AI 답변, 예약 글쓰기 | 설정한 모델을 사용합니다. 클라우드 제공업체에 관련 질문이나 문서 일부, 문맥이 전송되며 요금이 부과될 수 있습니다 |
| 클라우드 문서 처리, 파일 공유, 사이트 게시 | 선택한 내용이 업로드됩니다. 게시 전에 하위 폴더까지 확인하세요 |

AI 답변과 예약 글쓰기에는 답변 모델을 설정하세요. 작업이 제시간에 실행되도록 백그라운드 서비스를 켜 두세요. 컴퓨터를 옮길 때 색인, 대화 기록, 작업을 백업할 수 있습니다.

[모델 설정](https://sag-wiki.zleap.com/ko/docs/models) · [백업과 복원](https://sag-wiki.zleap.com/ko/docs/privacy) · [자주 묻는 질문](https://sag-wiki.zleap.com/ko/docs/faq)

</details>

<a id="agent-guide"></a>

<details>
<summary>Claude Code, Codex, OpenCode에서 같은 지식 베이스 사용</summary>

SAG Skill을 사용하면 에이전트가 문서를 검색하고 원문을 읽고 파일 경로를 알려 줄 수 있습니다. 예를 들어 Claude Code에서 문제를 해결한 대화를 저장한 뒤 Codex에서 다시 찾을 수 있습니다.

**Claude Code, Codex 또는 OpenCode**에 다음 지시를 보냅니다.

```text
https://github.com/Zleap-AI/SAG-Wiki/blob/main/cli/skills/sag/SKILL.md 을 설치하고 안내에 따라 현재 프로젝트에 설정해 줘.
```

[에이전트 연동 가이드](https://sag-wiki.zleap.com/ko/docs/agents)

</details>

<details>
<summary>CLI, MCP와 HTTP API</summary>

CLI는 독립적으로 사용하거나 데스크톱 앱과 설정 및 색인을 공유할 수 있습니다. Node.js 18 이상을 설치하고 프로젝트 폴더에서 다음 명령을 실행하세요.

```sh
npm install -g @zleap-ai/sag
sag --version
sag add
sag check
sag --fast "출시 절차" .
```

[npm 패키지](https://www.npmjs.com/package/@zleap-ai/sag)에는 macOS(Apple Silicon 및 Intel), Windows x64, Linux(ARM64 및 x86_64)용 실행 파일이 포함됩니다. 심층 검색은 판단 모델을 설정하고 터미널에 키를 입력하세요. MCP나 HTTP API를 사용할 때는 프로젝트별로 접근 가능한 폴더를 제한할 수 있습니다.

[Skill 설치](cli/skills/sag/references/setup.md#first-use-setup) · [CLI 참조](https://sag-wiki.zleap.com/ko/docs/cli) · [MCP 설정](https://sag-wiki.zleap.com/ko/docs/mcp-guide) · [HTTP API](https://sag-wiki.zleap.com/ko/docs/api-guide)

</details>

<a id="linux-guide"></a>

<details>
<summary>Linux와 NAS에 배포</summary>

Linux에서 CLI의 웹 서비스를 실행하면 브라우저로 지식 베이스에 접속할 수 있습니다.

Node.js 18 이상과 npm을 설치합니다. 아래 명령을 실행하고 같은 컴퓨터에서 `sag api status`에 표시된 주소를 엽니다. 기본 포트는 `24681`입니다.

```sh
npm install -g @zleap-ai/sag
sag --version
sag api web start --host 127.0.0.1
sag api status
```

다른 기기에서 접속하기 전에 [웹 서비스 가이드](https://sag-wiki.zleap.com/ko/docs/remote-access)를 읽고 접근 코드를 설정한 다음 접속 가능한 네트워크를 확인하세요. Linux의 새 설정에서는 접근 코드가 기본적으로 꺼져 있습니다.

NAS를 사용한다면 원본 파일은 NAS에, 앱 데이터와 SQLite 색인은 호스트의 로컬 디스크에 저장하세요. 기존 지식 베이스는 빈 폴더가 열리지 않도록 이전 가이드를 따라 주세요.

</details>

<a id="developer-guide"></a>

<details>
<summary>소스에서 데스크톱 앱 실행</summary>

[개발 가이드](docs/en/development.md)에 따라 Node.js, Rust, 시스템 의존성을 준비한 다음 아래 명령을 실행하세요.

```sh
git clone https://github.com/Zleap-AI/SAG-Wiki.git
cd SAG-Wiki
npm ci
npm run tauri dev
```

타입 검사는 `npm run check`, 테스트는 `npm test`를 사용합니다. 색인, 검색, 질의응답은 `core/`, 데스크톱 UI는 `src/`, CLI와 Skill은 `cli/`에 있습니다.

[아키텍처](docs/en/architecture.md) · [개발 문서](docs/en/README.md) · [타사 라이선스](src-tauri/licenses/)

</details>

<a id="community"></a>

## 프로젝트와 커뮤니티

SAG Wiki는 [MIT 라이선스](LICENSE)로 배포합니다. [GitHub](https://github.com/Zleap-AI/SAG-Wiki)에서 Star를 누르거나 커뮤니티에서 자료 정리 방법을 공유해 주세요.

[문제 신고](https://github.com/Zleap-AI/SAG-Wiki/issues) · [개발 참여](https://github.com/Zleap-AI/SAG-Wiki/pulls) · [타사 라이선스](src-tauri/licenses/)

<table align="center">
  <tr><th>Discord</th><th>WeChat</th></tr>
  <tr>
    <td align="center"><img src="docs/assets/readme/discord-community-qr.jpg" alt="SAG Discord QR 코드" width="196" /></td>
    <td align="center"><img src="docs/assets/readme/wechat-community-qr.png" alt="SAG WeChat 그룹 QR 코드" width="196" /></td>
  </tr>
</table>
