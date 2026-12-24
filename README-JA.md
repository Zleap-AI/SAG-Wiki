<p align="center">
  <img src="docs/assets/readme/sag-wiki-logo.png" alt="SAG Wiki" width="96" />
</p>

<h1 align="center">SAG Wiki</h1>

<p align="center">
  <a href="README.md">English</a> · <a href="README-CN.md">简体中文</a> · <a href="README-ZH-TW.md">繁體中文</a> · <strong>日本語</strong> · <a href="README-KO.md">한국어</a> · <a href="README-ES.md">Español</a> · <a href="CHANGELOG.md">変更履歴</a>
</p>

<p align="center">
  <a href="https://arxiv.org/abs/2610.22588"><img alt="Paper" src="https://img.shields.io/badge/paper-arXiv%3A2610.22588-18181b" /></a>
  <a href="https://github.com/Zleap-AI/SAG-Wiki/releases/latest"><img alt="SAG Wiki version" src="https://img.shields.io/github/v/release/Zleap-AI/SAG-Wiki?label=SAG-Wiki&amp;color=18181b" /></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-3776ab" />
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-339933" />
  <img alt="Svelte" src="https://img.shields.io/badge/Svelte-5-18181b" />
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-MIT-18181b" /></a>
</p>

<p align="center"><strong>無料で使えるオープンソースのローカル知識管理プラットフォーム</strong></p>

<p align="center">軽くて使いやすい。高速なインデックス作成と高精度な検索。</p>

https://github.com/user-attachments/assets/cd26e2c1-6e95-4118-b5f1-e7239befd61c

## 目次

<p align="center">
  <a href="#user-guide">クイックスタート</a> ·
  <a href="#sources">資料を集める</a> ·
  <a href="#writing">読む・整理する</a> ·
  <a href="#writing-and-publishing">書く・公開する</a> ·
  <a href="#technology">検索の仕組み</a> ·
  <a href="#advanced">高度な使い方</a> ·
  <a href="#community">プロジェクトとコミュニティ</a>
</p>

---

<a id="user-guide"></a>

## クイックスタート

**Notion + Obsidian + Typora + Feedly** のように、手元の PC で資料の整理、Markdown での執筆、Web サイトの購読ができます。

全文インデックスの作成にベクトル化や大規模言語モデルの呼び出しは不要で、**モデルの利用料はゼロ**です。API キーがなくても、オフラインでファイル名や本文を検索できます。

1. [macOS 版または Windows 版をダウンロード](https://github.com/Zleap-AI/SAG-Wiki/releases/latest)し、インストールして SAG Wiki を開きます。
2. サイドバーの「フォルダーの管理」の横にある **＋** をクリックし、ローカルフォルダーを選びます。元のファイルはそのままの場所に残り、アップロードは不要です。
3. **検索** で **クイック** を選び、ファイル名や本文の一部を入力します。検索結果をクリックすると原文を確認できます。

インデックスはバックグラウンドで作成され、処理が終わったファイルからすぐに検索できます。ファイルの変更も自動で反映されます。

[ドキュメント](https://sag-wiki.zleap.com/ja/docs)

<a id="sources"></a>

## 資料を集める

### ファイルとデータソース

調査報告書のフォルダーを追加し、**設定 → データソース** から Feishu の企画書と Codex の会話を取り込みます。プロジェクト名で検索すると、これらの資料をまとめて確認できます。

- **ローカルファイル** — PDF、Office 文書、電子書籍、Markdown、コードなどを含むフォルダーを追加できます。
- **オンライン文書** — Notion、Feishu、Yuque、GitHub などに接続し、定期的に同期する内容を選べます。
- **Web ページとノート** — [ブラウザー拡張機能](https://sag-wiki.zleap.com/ja/docs/web-clipper)で記事を保存したり、既存のノートを取り込んだりできます。
- **AI との会話と成果物** — Claude Code や Codex の会話を Markdown で保存し、生成されたファイルは元の形式で残せます。

<details>
<summary>対応するデータソースと取り込み方法</summary>

| データソース | 保存・検索できる内容 |
| --- | --- |
| ローカルファイル | Markdown、PDF、Office 文書、電子書籍、HTML、コード。画像認識や音声・動画の文字起こしも選択可能 |
| [Web サイトと RSS](https://sag-wiki.zleap.com/ja/docs/subscriptions) | サイトの購読、RSS・Atom フィードの取り込み、[ブラウザー拡張機能](https://sag-wiki.zleap.com/ja/docs/web-clipper)によるページの保存 |
| [オンライン文書](https://sag-wiki.zleap.com/ja/docs/data-sources) | Notion、Feishu、Lark、Yuque、DingTalk Docs、Tencent ima、GitHub や GitLab の Markdown ファイル |
| [個人のノート](https://sag-wiki.zleap.com/ja/docs/data-sources) | Evernote、Google Keep、Apple のメモ（macOS） |
| エージェントの会話と成果物 | Claude Code、Claude Desktop、Codex、WorkBuddy のローカル会話履歴と生成ファイル |
| [API リクエスト](https://sag-wiki.zleap.com/ja/docs/data-source-api)と [Apify](https://sag-wiki.zleap.com/ja/docs/data-source-apify) | API の応答から選んだ項目や収集した Web コンテンツを Markdown で保存 |

フォルダー内の空白を右クリックして **データをインポート** を選ぶと、そのフォルダーに資料を保存できます。

<p align="center">
  <img src="docs-site/public/images/product-chat-import-en.png" alt="Claude Code の会話を選択し、ローカルファイルをプレビュー" width="860" />
</p>

[接続と同期](https://sag-wiki.zleap.com/ja/docs/data-sources) · [定期同期](https://sag-wiki.zleap.com/ja/docs/data-source-scheduled-sync)

</details>

<a id="subscriptions"></a>

### Web サイトと RSS の購読

**見つける** で [Google AI Blog](https://sag.wiki/?lang=en#feed/ai-528209c39aae5ec7)を検索し、記事を開きます。記事と画像を保存するには **ダウンロード**、サイトの更新を受け取るには **購読** をクリックします。RSS や Atom の URL は **設定 → データソース** からも追加できます。

<p align="center">
  <a href="https://blog.google/innovation-and-ai/technology/ai/google-ai-tips-2026/"><img src="docs/assets/readme/google-ai-blog-subscription-en.jpg" alt="「見つける」で開いた Google AI Blog の記事。右上にダウンロードと購読のボタン" width="940" /></a>
</p>

「見つける」で購読したサイトごとにローカルフォルダーが作成されます。デスクトップ版の起動中は、毎時間、新しい記事と画像が同期されます。**購読を解除しても、ダウンロード済みのファイルは残ります。**

<details>
<summary>購読した記事の保存場所</summary>

Google AI Blog を購読すると、「ドキュメント」フォルダーに次のように記事が保存されます。

```text
sag-wiki/
└── subscriptions/
    └── Google AI Blog/
        ├── 70 of our most helpful tips and prompts of 2026.md
        ├── Introducing EmbeddingGemma for Biomedicine.md
        └── assets/
```

記事はほかの Markdown エディターでも開けます。ローカルで編集した記事に更新があると、新しい内容は別のファイルに保存されます。[購読と同期の詳細](https://sag-wiki.zleap.com/ja/docs/subscriptions)

</details>

<a id="writing"></a>

## 読む・整理する

### Markdown の編集と抜粋

文章を選択して **抜粋** をクリックすると、同じ記事の抜粋が 1 つの Markdown ノートにまとまります。ハイライトをクリックすれば、原文を変更せずにコメントを追加できます。

<table>
  <tr>
    <td width="50%"><img src="docs-site/public/images/product-excerpt-en.png" alt="リリース手順書から文章を抜粋" /></td>
    <td width="50%"><img src="docs-site/public/images/product-document-map-en.png" alt="文書マップでセクションを編集" /></td>
  </tr>
  <tr>
    <td align="center">選択範囲を抜粋して保存、または質問</td>
    <td align="center">文書マップで見出しと本文を編集</td>
  </tr>
</table>

[ビジュアルエディター](https://sag-wiki.zleap.com/ja/docs/files)で `@` を入力すると、別のファイルや段落を参照できます。長い記事は文書マップから章ごとに編集できます。保存するとローカルの `.md` ファイルに反映されます。

<a id="search"></a>

### 検索と AI への質問

覚えている単語があればクイック検索を使います。複数の資料を比較するには、回答モデルを設定し、プロジェクトのフォルダーを選んで次のように質問します。

> 前回のリリースが遅れた理由は何ですか？ 議事録と受け入れチェックリストを照合し、解決済みの問題とその出典を示してください。

<p align="center">
  <img src="docs-site/public/images/product-search-en.png" alt="検索結果と該当箇所をハイライトした原文" width="940" />
</p>

引用番号をクリックすると原文の該当箇所が開きます。回答をノートに保存すると、元の文書が変わっても保存時の抜粋を確認できます。

<details>
<summary>引用付きの回答と原文を見る</summary>

<p align="center">
  <img src="docs-site/public/images/product-chat-en.png" alt="リリース手順についての回答と引用番号" width="940" />
  <img src="docs-site/public/images/product-citation-en.png" alt="引用を開くとサイドバーに原文を表示" width="940" />
</p>

</details>

<a id="writing-and-publishing"></a>

## 書く・公開する

<a id="tasks"></a>

### ダイジェストや週報を定期的に作成

**タスク → 新規タスク** で **購読ダイジェスト** を選びます。購読記事とクリップのフォルダーを指定して、実行日時を毎週金曜日の 18 時に設定し、次のように指示します。

> 今週の記事を同じ話題ごとにまとめ、個人開発者に特に関係のあるニュースを 3 件選んでください。各項目に出典を付け、週末に読む記事を 1 本推薦してください。

<p align="center">
  <img src="docs-site/public/images/product-task-results-en.png" alt="最近の週報、ダイジェスト、会議の要約とローカルファイルへのリンク" width="860" />
</p>

ダイジェストは出典付きの Markdown ファイルとして保存されます。フォルダーと指示を変更すれば、議事録から週報を作成したり、エージェントとの会話から 1 週間を振り返ったりできます。[タスクのテンプレートと設定](https://sag-wiki.zleap.com/ja/docs/scheduled-tasks)

<a id="publish"></a>

### ファイルの共有とサイトの公開

公開する記事をフォルダーにまとめ、右クリックして **公開** を選びます。読者はサイトを閲覧したり、RSS で購読したりできます。

<p align="center">
  <img src="docs-site/public/images/product-publish-en.png" alt="旅行ブログのプレビューと RSS 設定" width="820" />
</p>

写真ブログ、ナレッジベース、シンプルな一覧の 3 種類から[サイトのレイアウト](https://sag-wiki.zleap.com/ja/docs/publish)を選べます。画像を含めて記事のコピーを送るときは[ファイル共有](https://sag-wiki.zleap.com/ja/docs/file-sharing)を使います。

<a id="technology"></a>

## 検索の仕組み

SAG Wiki は **Zleap チームが開発した検索技術 SAG2** を採用しています。全文インデックスの作成とクイック検索にはモデルを使いません。詳細検索では、判断モデルで文書から手がかりを抽出し、ほかの文書から根拠を探します。

**高速なインデックス作成。** 論文の MuSiQue 評価では、SAG2 は 11,656 段落を **2.36 秒** でインデックス化しました。インデックスのサイズは **25.87 MiB** です。

**高精度な検索。** リリース遅延の例では、議事録から課題番号を見つけ、その番号でテスト報告書を検索し、どの項目が不合格だったかを特定できます。

EnterpriseRAG-Bench では、**9 段階すべての文書規模で SAG2 の文書再現率が 1 位** でした。511,959 件の文書を対象とした場合、上位 5 件で参照文書の平均 83.15% を取得し、BM25 を 20.75 ポイント上回りました。

MuSiQue の 1,000 問では、回答に必要な段落の平均 **88.46%** が上位 10 件に含まれました（Recall@10）。11 手法中 1 位で、2 位の SAG を 5.09 ポイント上回りました。

**モデル利用料。** この 1,000 問で、SAG2 のインデックス作成費用は 0 ドル、検索費用は **4.27 ドル** でした。SAG の合計 14.85 ドルに比べて **71.2% 削減** しました。いずれも回答生成費用を含みません。

<p align="center">
  <img src="docs/assets/readme/sag2-enterprise-musique-ja.png" alt="SAG2 の文書再現率は全 9 規模で 1 位。MuSiQue でも Recall@10 が 88.46% で 11 手法中 1 位" width="940" />
</p>

<sub>SAG2 論文の 12 月 22 日の原稿に基づく結果です。上段は EnterpriseRAG-Bench の 500 問で、各線はその手法を評価した最大規模までを示します。下段は MuSiQue の 1,000 問で段落再現率を報告した手法の比較です。</sub>

[技術解説](https://sag-wiki.zleap.com/ja/docs/sag2) · [デモ](https://github.com/user-attachments/assets/bcdf9dbf-7535-41d6-bd22-bde0ea824525) · [SAG2 論文（arXiv v2）](https://arxiv.org/abs/2610.22588) · [実験と再現手順](https://github.com/Zleap-AI/SAG-Benchmark)

<a id="advanced"></a>

## 高度な使い方

<details>
<summary>ローカルデータ、モデル利用料とバックアップ</summary>

| 操作 | データと費用 |
| --- | --- |
| ファイル管理、保存済み記事の閲覧、Markdown の編集、テキストのインデックス作成、クイック検索 | ローカルで完結し、モデルも API キーも不要 |
| 詳細検索、AI への質問、定期的な執筆 | 設定したモデルを使用。クラウドサービスには該当する質問、抜粋、文脈が送信され、利用料が発生する場合があります |
| クラウドでの文書解析、ファイル共有、サイト公開 | 選択した内容をアップロードします。公開前にサブフォルダーも確認してください |

AI への質問と定期的な執筆には回答モデルを設定してください。タスクを実行するにはバックグラウンドサービスを起動しておきます。PC の移行時にはインデックス、会話履歴、タスクをバックアップできます。

[モデル設定](https://sag-wiki.zleap.com/ja/docs/models) · [バックアップと復元](https://sag-wiki.zleap.com/ja/docs/privacy) · [よくある質問](https://sag-wiki.zleap.com/ja/docs/faq)

</details>

<a id="agent-guide"></a>

<details>
<summary>Claude Code、Codex、OpenCode で同じナレッジベースを使う</summary>

SAG Skill でエージェントが文書を検索し、原文を読んでファイルパスを示せます。例えば、Claude Code での問題解決の記録を保存し、後から Codex で参照できます。

**Claude Code、Codex、OpenCode** のいずれかに次の指示を送ります。

```text
https://github.com/Zleap-AI/SAG-Wiki/blob/main/cli/skills/sag/SKILL.md をインストールし、記載された手順に従って現在のプロジェクトに設定してください。
```

[エージェント連携ガイド](https://sag-wiki.zleap.com/ja/docs/agents)

</details>

<details>
<summary>CLI、MCP、HTTP API</summary>

CLI は単独でも、デスクトップ版と設定・インデックスを共有しても使えます。Node.js 18 以降をインストールし、プロジェクトのディレクトリで次のコマンドを実行します。

```sh
npm install -g @zleap-ai/sag
sag --version
sag add
sag check
sag --fast "リリース手順" .
```

[npm パッケージ](https://www.npmjs.com/package/@zleap-ai/sag)には macOS（Apple Silicon / Intel）、Windows x64、Linux（ARM64 / x86_64）用のバイナリが含まれます。詳細検索には判断モデルを設定し、端末からキーを入力してください。MCP や HTTP API では、プロジェクトごとにアクセス可能なフォルダーを制限できます。

[Skill のインストール](cli/skills/sag/references/setup.md#first-use-setup) · [CLI リファレンス](https://sag-wiki.zleap.com/ja/docs/cli) · [MCP の設定](https://sag-wiki.zleap.com/ja/docs/mcp-guide) · [HTTP API](https://sag-wiki.zleap.com/ja/docs/api-guide)

</details>

<a id="linux-guide"></a>

<details>
<summary>Linux と NAS への導入</summary>

Linux で CLI の Web サービスを起動すると、ブラウザーからナレッジベースにアクセスできます。

Node.js 18 以降と npm をインストールします。以下を実行し、同じマシンで `sag api status` に表示されるアドレスを開きます。既定のポートは `24681` です。

```sh
npm install -g @zleap-ai/sag
sag --version
sag api web start --host 127.0.0.1
sag api status
```

別の端末から接続する前に[Web サービスガイド](https://sag-wiki.zleap.com/ja/docs/remote-access)を読み、アクセスコードを設定して接続可能なネットワークを確認してください。Linux の新規設定ではアクセスコードは既定で無効です。

NAS を使う場合は元のファイルを NAS に置き、アプリのデータと SQLite インデックスはホストのローカルディスクに保存します。既存のライブラリは空のフォルダーを開かないよう、移行ガイドに従ってください。

</details>

<a id="developer-guide"></a>

<details>
<summary>ソースからデスクトップ版を起動</summary>

[開発ガイド](docs/en/development.md)に従って Node.js、Rust、システムの依存関係を準備し、以下のコマンドを実行します。

```sh
git clone https://github.com/Zleap-AI/SAG-Wiki.git
cd SAG-Wiki
npm ci
npm run tauri dev
```

型チェックには `npm run check`、テストには `npm test` を使います。インデックス作成、検索、質問応答は `core/`、デスクトップ UI は `src/`、CLI と Skill は `cli/` にあります。

[アーキテクチャ](docs/en/architecture.md) · [開発者向けドキュメント](docs/en/README.md) · [サードパーティのライセンス](src-tauri/licenses/)

</details>

<a id="community"></a>

## プロジェクトとコミュニティ

SAG Wiki は [MIT ライセンス](LICENSE)で公開しています。[GitHub](https://github.com/Zleap-AI/SAG-Wiki) での Star や、コミュニティでの活用事例の共有を歓迎します。

[問題を報告](https://github.com/Zleap-AI/SAG-Wiki/issues) · [開発に参加](https://github.com/Zleap-AI/SAG-Wiki/pulls) · [サードパーティのライセンス](src-tauri/licenses/)

<table align="center">
  <tr><th>Discord</th><th>WeChat</th></tr>
  <tr>
    <td align="center"><img src="docs/assets/readme/discord-community-qr.jpg" alt="SAG Discord の QR コード" width="196" /></td>
    <td align="center"><img src="docs/assets/readme/wechat-community-qr.png" alt="SAG WeChat グループの QR コード" width="196" /></td>
  </tr>
</table>
