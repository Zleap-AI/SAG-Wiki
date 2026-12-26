//! Desktop Q&A only. The read-only MCP server never registers these operations.
use crate::{
    document_text, ignore_rules,
    indexer::{self, IndexRequest},
    process_supervisor,
    store::{self, Store},
    text,
    types::Settings,
};
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

pub const ID: &str = "builtin:local";
pub const NAMES: [&str; 5] = ["write", "edit", "fetch", "bash", "tasks"];

mod download;

pub(crate) type CreatedFiles = Arc<Mutex<HashSet<PathBuf>>>;

#[derive(Clone)]
pub(crate) struct Workspace {
    store: Arc<Store>,
    scan: mpsc::Sender<IndexRequest>,
    scope: Vec<String>,
    cwd: Option<PathBuf>,
    pub(crate) created: CreatedFiles,
    versions: Arc<Mutex<HashMap<PathBuf, String>>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Write {
    path: PathBuf,
    content: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    path: PathBuf,
    edits: Vec<Replacement>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Replacement {
    old_text: String,
    new_text: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bash {
    command: String,
    timeout: Option<u64>,
}

fn replace(original: &str, edits: Vec<Replacement>) -> Result<(String, Vec<Value>)> {
    ensure!(!edits.is_empty(), "edits 不能为空");
    let mut ranges = Vec::with_capacity(edits.len());
    for edit in edits {
        ensure!(!edit.old_text.is_empty(), "oldText 不能为空");
        let start = original
            .find(&edit.old_text)
            .context("未找到 oldText，请重新读取文件")?;
        ensure!(
            original.rfind(&edit.old_text) == Some(start),
            "oldText 匹配多处，请提供更多上下文"
        );
        ranges.push((start, start + edit.old_text.len(), edit.new_text));
    }
    ranges.sort_unstable_by_key(|range| range.0);
    let mut output = String::new();
    let mut changes = Vec::new();
    let mut offset = 0;
    for (start, end, replacement) in ranges {
        ensure!(start >= offset, "替换区域重叠");
        output.push_str(&original[offset..start]);
        output.push_str(&replacement);
        changes.push(json!({"before":&original[start..end],"after":replacement}));
        offset = end;
    }
    output.push_str(&original[offset..]);
    Ok((output, changes))
}

impl Workspace {
    pub fn new(
        store: Arc<Store>,
        scan: mpsc::Sender<IndexRequest>,
        scope: Vec<String>,
        notes: Option<&str>,
    ) -> Self {
        let cwd = match scope.as_slice() {
            [selected] => {
                let path = Path::new(selected);
                Some(if path.is_file() { path.parent().unwrap() } else { path }.to_owned())
            }
            _ => notes.filter(|s| !s.is_empty()).map(PathBuf::from),
        };
        Self {
            store,
            scan,
            scope,
            cwd,
            created: Default::default(),
            versions: Default::default(),
        }
    }

    // Only trust successful local writes from this conversation and selection.
    // A previous turn never supplies the version needed for an edit.
    pub fn with_history(self, history: &[crate::types::Message]) -> Self {
        let mut created = self.created.lock().unwrap();
        for turn in history.iter().filter(|m| m.scope == self.scope) {
            for call in &turn.tool_calls {
                if call.server_name.as_deref() == Some("SAG Wiki")
                    && matches!(call.tool_name.as_deref(), Some("write" | "fetch" | "download"))
                    && !call.is_error && !call.skipped && !call.denied
                {
                    if let Some(path) = call.result.as_ref().and_then(|r| r["saved_path"].as_str()) {
                        created.insert(PathBuf::from(path));
                    }
                }
            }
        }
        drop(created);
        self
    }

    pub fn record_read(&self, path: &Path, hash: &str) {
        self.versions.lock().unwrap().insert(path.to_owned(), hash.to_owned());
    }

    fn scope_paths(&self) -> Result<Vec<PathBuf>> {
        self.scope
            .iter()
            .map(|p| {
                let path = self.store.authorize(Path::new(p))?;
                ensure!(path == Path::new(p), "所选路径已变更，请重新选择");
                Ok(path)
            })
            .collect()
    }

    pub fn resolve(&self, input: &Path, create: bool) -> Result<PathBuf> {
        ensure!(!input.components().any(|p| p == Component::ParentDir), "路径不能包含 ..");
        if input.is_absolute() {
            return Ok(input.to_owned());
        }
        ensure!(
            input.components().all(|p| matches!(p, Component::Normal(_) | Component::CurDir)),
            "无效的相对路径"
        );
        Ok(self.directory(create)?.join(input))
    }

    pub fn instructions(&self) -> String {
        let directory = self.cwd.as_deref().map_or_else(
            || "默认笔记文件夹".to_owned(),
            |p| p.display().to_string(),
        );
        format!(
            "本轮工作目录 {}。相对路径仅相对于工作目录。用户所选路径为 {}，访问其他所选目录时直接使用对应的绝对路径。仅在用户要求保存或修改文件时写入。未指定位置时只传文件名。",
            json!(directory), json!(self.scope)
        )
    }

    fn default_library() -> Result<PathBuf> {
        Ok(dirs::document_dir()
            .context("无法获取文稿目录")?
            .canonicalize()?
            .join("sag-wiki"))
    }

    // Compute the key without creating a folder. Actual writes still go through target().
    pub(crate) fn write_target(&self, input: &Path) -> Result<PathBuf> {
        if input.is_absolute() {
            return Ok(input.to_owned());
        }
        Ok(match &self.cwd {
            Some(dir) => dir.join(input),
            None => Self::default_library()?.join(crate::notes::DEFAULT_FOLDER).join(input),
        })
    }

    fn directory(&self, create: bool) -> Result<PathBuf> {
        if let Some(dir) = &self.cwd {
            let authorized = self.store.authorize(dir)?;
            ensure!(authorized == *dir && dir.is_dir(), "工作目录已变更，请重新选择");
            return Ok(authorized);
        }
        let library = Self::default_library()?;
        let notes = library.join(crate::notes::DEFAULT_FOLDER);
        if !create {
            return self.store.authorize(&notes);
        }
        for dir in [&library, &notes] {
            if !dir.try_exists()? {
                fs::create_dir(dir)?;
            }
            ensure!(
                dir.symlink_metadata()?.is_dir() && dir.canonicalize()? == *dir,
                "默认笔记目录不可用"
            );
        }
        if !self
            .store
            .roots()?
            .iter()
            .any(|r| library.starts_with(&r.path))
        {
            indexer::add_root(&self.store, &self.scan, &library)?;
        }
        self.store.authorize(&notes)
    }

    fn target(
        &self,
        input: &Path,
        settings: &Settings,
        scope: &[PathBuf],
        create: bool,
    ) -> Result<(PathBuf, String, bool)> {
        ensure!(
            text::is_supported(input)
                && !input
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("rtf")),
            "仅支持 Markdown 和纯文本文件"
        );
        self.checked_path(input, settings, scope, create)
    }

    fn checked_path(
        &self,
        input: &Path,
        settings: &Settings,
        scope: &[PathBuf],
        create: bool,
    ) -> Result<(PathBuf, String, bool)> {
        let path: PathBuf = self.resolve(input, create)?.components().collect();
        let root = self
            .store
            .roots()?
            .into_iter()
            .find(|root| path.starts_with(&root.path))
            .context("该路径不在已添加的文件夹内")?
            .path;
        ensure!(!crate::docling::in_output(&path), "请勿修改转换缓存");
        let exists = path.try_exists()?;
        if !scope.is_empty() && !scope.iter().any(|item| path.starts_with(item)) {
            // New outputs do not grant access to any of their neighbours.
            ensure!(
                (create && !exists && path.starts_with(self.directory(create)?))
                    || self.created.lock().unwrap().contains(&path),
                "该路径不在本轮选择的文件范围内"
            );
        }
        ensure!(create || exists, "要编辑的文件不存在");
        let mut ignore = ignore_rules::matcher(Path::new(&root));
        let mut parent = PathBuf::from(&root);
        let mut missing = Vec::new();
        for part in path.strip_prefix(&root)?.components() {
            let name = part.as_os_str().to_str().context("文件名无效")?;
            ensure!(
                !name.starts_with('.')
                    && !name.contains([':', '\\'])
                    && !name.chars().any(char::is_control)
                    && !name.ends_with(['.', ' ']),
                "不支持隐藏路径或无效文件名"
            );
            parent.push(part);
            let directory = parent != path;
            ensure!(
                !self.store.is_excluded(&parent)?
                    && !(directory && settings.excluded.iter().any(|s| s == name))
                    && !ignore_rules::is_ignored(&mut ignore, &parent, directory)?,
                "该路径已移除或忽略"
            );
            match parent.symlink_metadata() {
                Ok(meta) => {
                    ensure!(
                        if directory {
                            meta.is_dir()
                        } else {
                            meta.is_file()
                        },
                        "不支持符号链接或特殊文件"
                    );
                    ensure!(self.store.authorize(&parent)? == parent, "路径已变更");
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && create => {
                    if directory {
                        missing.push(parent.clone());
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        ensure!(path != Path::new(&root), "请选择文件");
        for dir in missing {
            fs::create_dir(&dir)?;
            ensure!(self.store.authorize(&dir)? == dir, "路径已变更");
        }
        Ok((path, root, exists))
    }

    #[cfg(test)]
    fn run(&self, name: &str, args: Value, cancel: &CancellationToken) -> Result<String> {
        let result = self.run_with_writing(name, args, cancel, None)?;
        Ok(result["content"][0]["text"].as_str().unwrap().to_owned())
    }

    pub fn run_with_writing(
        &self,
        name: &str,
        args: Value,
        cancel: &CancellationToken,
        writing: Option<crate::skills::Writing>,
    ) -> Result<Value> {
        ensure!(!cancel.is_cancelled(), "已停止");
        let settings = self.store.settings()?;
        let scope = self.scope_paths()?;
        let (input, content, edits) = match name {
            "write" => {
                let write: Write = serde_json::from_value(args)?;
                (write.path, Some(write.content), vec![])
            }
            "edit" => {
                let edit: Edit = serde_json::from_value(args)?;
                (edit.path, None, edit.edits)
            }
            "bash" => {
                let bash: Bash = serde_json::from_value(args)?;
                ensure!(!bash.command.trim().is_empty(), "命令不能为空");
                let seconds = bash
                    .timeout
                    .unwrap_or(settings.timeout_secs)
                    .min(settings.timeout_secs);
                ensure!(seconds > 0, "超时必须大于零");
                let cwd = self.directory(true)?;
                let mut command = Command::new("bash");
                command
                    .args(["--noprofile", "--norc", "-c", &bash.command])
                    .env_remove("BASH_ENV")
                    .current_dir(&cwd);
                let output = process_supervisor::capture_bash(
                    &mut command,
                    Duration::from_secs(seconds),
                    &|| cancel.is_cancelled(),
                )?;
                return Ok(json!({"isError":false,"content":[{"type":"text","text":output}]}));
            }
            _ => bail!("未知的本地工具"),
        };
        let create = content.is_some();
        let (mut path, root, mut exists) = self.target(&input, &settings, &scope, create)?;
        let mut expected = None;
        let (body, changes) = match content {
            Some(text) => (text, vec![]),
            None => {
                expected = Some(self.versions.lock().unwrap().get(&path).cloned()
                    .context("修改已有文件前请先用 read 读取原文件")?);
                let bytes = fs::read(&path)?;
                ensure!(
                    expected.as_deref() == Some(store::hash(&bytes).as_str()),
                    "文件已变化，请重新读取原文件"
                );
                let before = document_text::decode(&bytes)?;
                replace(&before.body.replace("\r\n", "\n"), edits)?
            }
        };
        ensure!(!body.contains('\0'), "内容不是纯文本");
        // The final persist_noclobber also protects against a concurrent creator.
        let original = path.clone();
        let mut number = 1;
        loop {
            ensure!(!cancel.is_cancelled(), "已停止");
            if !create || !exists {
                let result = if let Some(note) = &writing {
                    let rendered = note.clone().render(
                        &self.store,
                        &path,
                        &scope,
                        &body,
                        settings.language == "en",
                    )?;
                    ensure!(!cancel.is_cancelled(), "已停止");
                    self.store.write_note(&path, &rendered, None).map(|_| ())
                } else {
                    self.store
                        .save_text(&path, &body, expected.as_deref())
                        .map(|_| ())
                };
                match result {
                    Ok(()) => break,
                    Err(e)
                        if create
                            && e.downcast_ref::<std::io::Error>().is_some_and(|err| {
                                err.kind() == std::io::ErrorKind::AlreadyExists
                            }) => {}
                    Err(e) => return Err(e),
                }
            }
            number += 1;
            let name = format!(
                "{} ({number}).{}",
                original.file_stem().unwrap().to_string_lossy(),
                original.extension().unwrap().to_string_lossy()
            );
            (path, _, exists) =
                self.target(&original.with_file_name(name), &settings, &scope, true)?;
        }
        let hash = store::hash(&fs::read(&path)?);
        if create {
            self.created.lock().unwrap().insert(path.clone());
        }
        self.versions.lock().unwrap().insert(path.clone(), hash);
        if writing.is_none() {
            self.scan.send(IndexRequest::Paths { root, paths: vec![path.clone()] })
                .context("文件已保存，但无法通知索引服务")?;
        }
        Ok(json!({
            "isError": false,
            "saved_path": path,
            "changes": changes,
            "content": [{"type":"text","text":format!("已保存 {}", path.display())}]
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sag_mcp::tests::fixture;
    use serde_json::json;

    #[test]
    fn new_files_never_replace_the_original_even_when_concurrent() {
        let (_dir, tools, root) = fixture();
        let (tx, _rx) = mpsc::channel();
        let ws = Workspace::new(tools.store, tx, tools.scope, None);
        let original = root.join("README.md");
        let body = fs::read_to_string(&original).unwrap();
        ws.record_read(&original, &store::hash(body.as_bytes()));
        std::thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| {
                    let saved = ws
                        .run(
                            "write",
                            json!({"path":"README.md","content":"新稿"}),
                            &tools.cancel,
                        )
                        .unwrap();
                    assert!(saved.contains("README ("));
                });
            }
        });
        assert_eq!(fs::read_to_string(original).unwrap(), body);
        for n in 2..=4 {
            assert_eq!(
                fs::read_to_string(root.join(format!("README ({n}).md"))).unwrap(),
                "新稿"
            );
        }
    }

    #[tokio::test]
    async fn desktop_reads_share_the_write_directory_and_guard_edits() {
        let (_dir, tools, root) = fixture();
        let (tx, _rx) = mpsc::channel();
        let ws = Workspace::new(tools.store.clone(), tx, tools.scope.clone(), None);
        let cancel = tools.cancel.clone();
        let mut session = crate::mcp::McpSession::open(
            vec![],
            &reqwest::Client::new(),
            5,
            &cancel,
            &Default::default(),
        )
        .await
        .unwrap();
        session.attach_sag(tools).await.unwrap();
        session.attach_desktop(ws, &Default::default(), vec![]);
        let file = root.join("例子.txt");
        fs::write(&file, "编号 ABC").unwrap();
        let args = json!({"path":"例子.txt","edits":[{"oldText":"ABC","newText":"DEF"}]});
        assert_eq!(
            session.call("edit", args.clone(), &cancel).await.unwrap()["isError"],
            true
        );
        for (tool, input) in [
            ("sag2_list", json!({"path":"."})),
            ("sag2_grep", json!({"path":"例子.txt","query":"ABC"})),
            ("sag2_read", json!({"path":"例子.txt"})),
        ] {
            let result = session.call(tool, input, &cancel).await.unwrap();
            assert_ne!(result["isError"], true, "{tool}: {result}");
        }
        assert!(session
            .call("sag2_read", json!({"path":"../例子.txt"}), &cancel)
            .await
            .is_err());
        let result = session.call("edit", args, &cancel).await.unwrap();
        assert_eq!(result["isError"], false, "{result}");
        assert_eq!(fs::read_to_string(file).unwrap(), "编号 DEF");
    }

    #[test]
    fn relative_paths_use_one_directory_and_preserve_user_subfolders() {
        let (_dir, tools, root) = fixture();
        let (tx, _rx) = mpsc::channel();
        let selected = vec![store::path_text(&root.join("src")).unwrap(), store::path_text(&root.join("README.md")).unwrap()];
        let ws = Workspace::new(tools.store, tx, selected, root.to_str());
        ws.run("write", json!({"path":"notes/摘要.md","content":"原文"}), &tools.cancel).unwrap();
        let path = ws.resolve(Path::new("notes/摘要.md"), false).unwrap();
        assert_eq!(path, root.join("notes/摘要.md"));
        let result = ws.run_with_writing("edit", json!({
            "path":"notes/摘要.md","edits":[{"oldText":"原文","newText":"定稿"}]
        }), &tools.cancel, None).unwrap();
        assert_eq!(result["saved_path"], json!(path));
        assert_eq!(result["changes"], json!([{"before":"原文","after":"定稿"}]));
        assert_eq!(fs::read_to_string(path).unwrap(), "定稿");
    }

    #[test]
    fn edits_are_exact_and_applied_together() {
        let (_dir, tools, root) = fixture();
        let (tx, rx) = mpsc::channel();
        let ws = Workspace::new(tools.store, tx, tools.scope, None);
        let run = |name, args| ws.run(name, args, &tools.cancel);
        let path = root.join("sub/例子.md");
        run("write", json!({"path":"sub/例子.md","content":"旧内容"})).unwrap();
        assert!(
            matches!(rx.recv().unwrap(), IndexRequest::Paths { paths, .. } if paths == [path.clone()])
        );
        run(
            "edit",
            json!({"path":path,"edits":[{"oldText":"旧内容","newText":"甲乙甲"}]}),
        )
        .unwrap();
        for edits in [
            json!([{"oldText":"甲","newText":"重复"}]),
            json!([{"oldText":"乙甲","newText":"a"},{"oldText":"甲乙","newText":"b"}]),
            json!([{"oldText":"乙","newText":"a"},{"oldText":"丙","newText":"b"}]),
            json!([]),
        ] {
            assert!(run("edit", json!({"path":path,"edits":edits})).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "甲乙甲");
        }
        fs::write(&path, "甲\r\n乙").unwrap();
        assert!(run(
            "edit",
            json!({"path":path,"edits":[{"oldText":"乙","newText":"新"}]})
        )
        .is_err());
        ws.record_read(&path, &store::hash(&fs::read(&path).unwrap()));
        run("edit",json!({"path":path,"edits":[{"oldText":"乙","newText":"乙\n丙"},{"oldText":"甲","newText":"乙"}]})).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "乙\r\n乙\r\n丙");
    }

    #[test]
    fn relative_paths_follow_scope_and_respect_existing_siblings() {
        let (_dir, tools, root) = fixture();
        let (tx, _rx) = mpsc::channel();
        let workspace = |scope| Workspace::new(tools.store.clone(), tx.clone(), scope, root.join("src").to_str());
        let ws = workspace(vec![store::path_text(&root.join("README.md")).unwrap()]);
        let write = |ws: &Workspace, path: &str| {
            ws.run(
                "write",
                json!({"path":path,"content":"新内容"}),
                &tools.cancel,
            )
        };
        write(&ws, "sibling.txt").unwrap();
        assert!(root.join("sibling.txt").is_file());
        assert!(write(&ws, "src/main.rs").is_err());
        assert!(write(&ws, "../escaped.md").is_err());
        assert!(write(&ws, ".hidden/file.md").is_err());
        assert!(write(&ws, "file.png").is_err());
        let ws = workspace(vec![]);
        write(&ws, "all.md").unwrap();
        assert!(root.join("src/all.md").is_file());
        let ws = workspace(vec![
            store::path_text(&root.join("README.md")).unwrap(),
            store::path_text(&root.join("sibling.txt")).unwrap(),
        ]);
        write(&ws, "many.md").unwrap();
        assert!(root.join("src/many.md").is_file());
        let ws = workspace(vec![store::path_text(&root.join("src")).unwrap()]);
        assert!(write(&ws, root.join("README.md").to_str().unwrap()).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&root, root.join("src/link")).unwrap();
            assert!(write(&ws, "link/other.md").is_err());
            assert!(!root.join("other.md").exists());
        }
    }

    #[cfg(unix)]
    #[test]
    fn replacing_a_selected_folder_with_a_link_cannot_redirect_writes() {
        let (_dir, tools, root) = fixture();
        let (tx, _rx) = mpsc::channel();
        let selected = root.join("src");
        let ws = Workspace::new(tools.store, tx, vec![store::path_text(&selected).unwrap()], None);
        fs::rename(&selected, root.join("moved")).unwrap();
        std::os::unix::fs::symlink(&root, &selected).unwrap();
        assert!(ws
            .run(
                "write",
                json!({"path":"README.md","content":"unexpected"}),
                &tools.cancel
            )
            .is_err());
        assert!(fs::read_to_string(root.join("README.md"))
            .unwrap()
            .starts_with("说明"));
    }

    #[test]
    fn removed_files_and_ignored_folders_stay_untouched() {
        let (_dir, tools, root) = fixture();
        let (tx, _rx) = mpsc::channel();
        let ws = Workspace::new(tools.store, tx, tools.scope, None);
        let file = root.join("README.md");
        ws.store.remove_path(&file).unwrap();
        fs::write(root.join(".sagignore"), "private/\n").unwrap();
        for path in ["README.md", "private/report.md"] {
            assert!(ws
                .run(
                    "write",
                    json!({"path":path,"content":"unexpected"}),
                    &tools.cancel
                )
                .is_err());
        }
        assert!(fs::read_to_string(file).unwrap().starts_with("说明"));
        assert!(!root.join("private").exists());
    }

    #[tokio::test]
    async fn default_tools_cannot_execute_shell_commands() {
        let (_dir, tools, _) = fixture();
        let (tx, _rx) = mpsc::channel();
        let mut session = crate::mcp::McpSession::open(
            vec![],
            &reqwest::Client::new(),
            5,
            &tools.cancel,
            &Default::default(),
        )
        .await
        .unwrap();
        session.attach_desktop(
            Workspace::new(tools.store, tx, tools.scope, None),
            &Default::default(),
            vec![],
        );
        for name in ["write", "edit", "fetch"] {
            assert!(session.tool(name).unwrap().confirmation.is_none());
        }
        assert!(session.tool("download").is_none());
        assert!(session.tool("bash").is_none());
        assert!(session
            .call("bash", json!({"command":"pwd"}), &tools.cancel)
            .await
            .is_err());
    }

    #[tokio::test]
    async fn fetch_replaces_only_the_selected_local_download_tool() {
        let (_dir, tools, _) = fixture();
        let (tx, _rx) = mpsc::channel();
        let ws = Workspace::new(tools.store, tx, tools.scope, None);
        for enabled in [true, false] {
            let local: Vec<&str> = if enabled { vec!["download"] } else { vec![] };
            let profile: crate::types::ModelProfile = serde_json::from_value(json!({
                "mcp_tools": {"builtin:local":local,"external":["download"]}
            })).unwrap();
            assert_eq!(profile.mcp_tools["external"], ["download"]);
            let mut session = crate::mcp::McpSession::open(
                vec![], &reqwest::Client::new(), 5, &tools.cancel, &Default::default(),
            ).await.unwrap();
            session.attach_desktop(ws.clone(), &profile, vec![]);
            assert_eq!(session.tool("fetch").is_some(), enabled);
            assert!(session.tool("download").is_none());
        }
    }

    #[tokio::test]
    async fn markdown_skill_and_write_are_independent() {
        let (_dir, tools, _) = fixture();
        let (tx, _rx) = mpsc::channel();
        let workspace = Workspace::new(tools.store, tx, tools.scope, None);
        let client = reqwest::Client::new();
        let mut profile: crate::types::ModelProfile = serde_json::from_value(json!({})).unwrap();
        assert!(profile.markdown_writing_enabled);
        for (sag, write, skill) in [
            (true, false, true),
            (false, true, true),
            (true, true, false),
            (false, false, false),
        ] {
            profile.sag2_enabled = sag;
            profile.markdown_writing_enabled = skill;
            profile
                .mcp_tools
                .insert(ID.into(), if write { vec!["write".into()] } else { vec![] });
            let mut session = crate::mcp::McpSession::open(
                vec![],
                &client,
                5,
                &tools.cancel,
                &Default::default(),
            )
            .await
            .unwrap();
            session.attach_desktop(workspace.clone(), &profile, vec![]);
            let loaded = session
                .call(
                    "load_skill",
                    json!({"name":crate::skills::NAME}),
                    &tools.cancel,
                )
                .await;
            assert_eq!(loaded.is_ok(), skill);
            assert_eq!(session.tool("write").is_some(), sag && write);
            if !sag || !write {
                assert!(session
                    .call(
                        "write",
                        json!({"path":"draft.md","content":"test"}),
                        &tools.cancel
                    )
                    .await
                    .is_err());
            } else {
                let schema = &session.definitions[0]["function"]["parameters"];
                assert!(schema["properties"].get("source").is_none());
                assert_eq!(schema["required"], json!(["path", "content"]));
                let written = session
                    .call(
                        "write",
                        json!({"path":"draft.md","content":"test"}),
                        &tools.cancel,
                    )
                    .await
                    .unwrap();
                assert_eq!(written["isError"], false);
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn bash_reports_failure_output_and_honors_timeout_and_cancellation() {
        let (_dir, tools, _) = fixture();
        let (tx, _rx) = mpsc::channel();
        let ws = Workspace::new(tools.store, tx, tools.scope, None);
        let bash = |command| {
            ws.run(
                "bash",
                json!({"command":command,"timeout":1}),
                &tools.cancel,
            )
        };
        assert!(bash("printf bad >&2; exit 1")
            .unwrap_err()
            .to_string()
            .contains("bad"));
        assert!(bash("sleep 10")
            .unwrap_err()
            .to_string()
            .contains("时间限制"));
        let cancel = tools.cancel.clone();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            cancel.cancel();
        });
        assert!(bash("sleep 10").unwrap_err().to_string().contains("取消"));
        thread.join().unwrap();
    }
}
