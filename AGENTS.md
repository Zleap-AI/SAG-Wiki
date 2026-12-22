# SAG Wiki 文档维护

- 文档站与桌面端共用本仓库，站点源码位于 `docs-site/`。修改功能、界面操作、CLI 参数、安装方式或支持范围时，同一任务中同步更新 `docs-site/content/docs/` 对应的中文与英文页面；以实际代码和已验证行为为准。
- 界面变化涉及文档截图时，同步更新 `docs-site/public/images/` 的演示截图，隐藏个人信息和凭据。下载链接只指向已发布版本。
- 文档更新后运行 `npm --prefix docs-site run build`，检查受影响页面、链接和搜索结果；完成时说明文档同步结果。发布按用户当次指令执行。
- 文档站源码、内容、正式图片和依赖锁文件随本仓库同步到 GitHub 与 GitLab。`node_modules/`、`.next/`、`.source/`、`qa/` 等本地产物不提交。

## 铁律：分支与上游同步（所有 agent 必须遵守）

- `main` 是上游的只读镜像，只允许 `git checkout main && git fetch up-proxy main && git merge --ff-only FETCH_HEAD`，禁止在 `main` 上提交、合并或改写历史。
- 所有开发都在 `dev` 分支进行。开工前先确认当前分支是 `dev`（不是则 `git checkout dev`）。
- 尽量新增文件、在少数位置集中改动上游已有文件，不要到处散落修改，便于 rebase。
- 同步上游改动：先按上一条更新 `main`，再 `git checkout dev && git rebase main`，当场解决冲突。
- 自己的改动保持小而独立的提交，一个功能一个提交；禁止 force push `main`。
- 开工前先检查 `.git/upstream-sync.json`：存在说明每周自动同步 rebase 冲突，先 `git rebase main` 解决冲突并删除该标记，再开始任务。
- 推送只到自己的 fork（`origin` / `origin-proxy`，`Yourstandby/SAG-Wiki`），默认 `git push` 已指向 `origin` 当前分支；`upstream` 与 `up-proxy` 的 push 地址已设为 `DISABLED`，禁止向它们推送。
- 禁止提交任何个人资料：用户文档、PDF/Office 附件、下载物、`.pi/`、`dist-portable/`、`qa/`、`releases/` 等本地数据只留在本地。仓库已启用 `.githooks/pre-commit` 拦截；禁止用 `--no-verify` 绕过。提交前先看 `git status`，不要盲目 `git add -A`。
- 构建前端前用 `NODE_OPTIONS=--max-old-space-size=4096` 覆盖外层环境（默认 192MB 会导致 vite / svelte-check / vitest 堆溢出）。
