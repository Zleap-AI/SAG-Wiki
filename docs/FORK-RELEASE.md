# 自建 fork 的发布与更新方案

本仓库是 SAG Wiki 的 fork（`Yourstandby/SAG-Wiki`）。官方 1.0.x 的用户内置的是官方签名公钥和官网更新地址；他们无法通过内置更新器收到本 fork 的包，必须先手动安装一次本 fork 的安装包，之后由本 fork 的更新渠道接管。

## 一次性配置（已完成，勿改动）

- 签名密钥对：私钥在本机 `~/.tauri/sag-wiki-fork.key`（无密码），公钥已写入 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`。私钥丢失 = 以后发不了更新，务必备份；绝对不要提交到仓库。
- 更新地址：`src/lib/updates.ts` 的默认源改为 GitHub，指向 `https://github.com/Yourstandby/SAG-Wiki`；`protocol/src/types.rs` 的 `OFFICIAL_UPDATE_MANIFEST` 默认指向本 fork 的 `releases/latest/download/latest-v2.json`。
- 应用身份保持不变：`identifier = com.sag.desktop`、`productName = SAG Wiki`、数据目录不动，所以覆盖安装后用户原有知识库/会话/索引都在原处。

## 数据安全红线

1. 不改 `identifier`、`productName`、数据目录路径（改了就等于换应用，用户数据"消失"）。
2. 数据库只做向前迁移（`core/src/store.rs` 的 `INDEX_SCHEMA_VERSION` 加一，旧的迁移代码不要改语义、不要删列/删数据）。版本检查会拦住高分版本降级，这是保护不是故障。
3. 不发预发布版本号（`x.y.z` 仅数字，`release.mjs validate` 与更新器都会拒绝 `-beta` 之类）。
4. 每次发布版本号必须严格递增；已发布版本号和包不可回改，要回滚就发一个更高版本。

## 每次发版的步骤

1. 改版本号（保持几处一致，`node scripts/release.mjs validate` 会检查）：
   - `package.json`、`package-lock.json`（顶部 `version` 与 `packages[""].version`）
   - `src-tauri/tauri.conf.json`
   - `cli/Cargo.toml`、`cli/Cargo.lock`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`
2. 写更新说明到文件（如 `releases-notes.md`，Markdown）。
3. 构建 Windows 安装包（会先自动构建 sidecar CLI 与前端）：
   ```bash
   npm run package:windows
   ```
   产物在 `src-tauri/target/release/bundle/nsis/` 下的 `*_x64-setup.exe`。
4. 打包、签名、生成清单并发布 GitHub Release（默认最新版本标记）：
   ```bash
   node scripts/fork-release.mjs --exe src-tauri/target/release/bundle/nsis/SAG-Wiki_<version>_x64-setup.exe --notes releases-notes.md
   ```
   先加 `--dry-run` 可只签名并校验、不发布。脚本会：复制成 `SAG-Wiki-<version>-Windows-x64-setup.exe` → `.sig` 签名 → 用公钥校验 → 生成 `latest-v2.json`（含 `windows-x86_64` 的下载地址与签名）→ `gh release create v<version> --latest` 上传 exe、sig、最新版 `latest-v2.json`。
5. 提交版本号改动并推分支（`git push origin dev` 等，不要推 upstream）。

## 用户侧如何更新

- 已装本 fork 旧版的用户：应用内「检查更新」会读到 `releases/latest/download/latest-v2.json`，下载并校验签名后提示安装，数据原样保留。
- 已装官方版的用户：一次性手动下载本 fork 的安装包覆盖安装，之后走上面的自动更新。
- macOS 用户：目前无 macOS 产物，清单没有 `darwin-*` 条目时应用会提示"新版本尚未提供当前系统的安装包"；要支持就在同一套脚本里加 `--macos` / `--macosIntel` 产物，并在 GitHub Actions 的 mac 机器上构建。

## 回滚

- 用户侧：不能用旧版覆盖回去（版本只能升），出问题优先修复后发更高版本。
- 发布侧：`gh release delete v<version> --repo Yourstandby/SAG-Wiki` 后重打更高版本；已下载的用户不受影响，因为更新器只认 `latest-v2.json`。
