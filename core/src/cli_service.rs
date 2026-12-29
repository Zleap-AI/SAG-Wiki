use crate::protocol::*;
use crate::{
    model_http::ModelHttp,
    models,
    sag_mcp::SagTools,
    store::{self, Store},
};
use anyhow::{bail, Context, Result};
#[cfg(test)]
use std::sync::Weak;
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::Duration,
};
#[cfg(test)]
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};
use tokio_util::sync::CancellationToken;

pub use sag_protocol::Access;

pub struct CliService {
    store: Arc<Store>,
    model_http: Arc<ModelHttp>,
    data: PathBuf,
    access: RwLock<Access>,
    token: String,
    stop: CancellationToken,
    _instance: Option<File>,
    preparation: Option<File>,
    add_root: Arc<dyn Fn(&Path) -> Result<String> + Send + Sync>,
    remove_root: Arc<dyn Fn(&Path) -> Result<()> + Send + Sync>,
    standalone: bool,
}
// Held for the full application lifetime, including when access is disabled.
pub fn lock_instance(data: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data.join("cli-instance.lock"))?;
    file.try_lock()
        .context("SAG 核心正在使用，请稍后重试")?;
    Ok(file)
}
impl CliService {
    pub(crate) fn shared(
        store: Arc<Store>, model_http: Arc<ModelHttp>, data: PathBuf,
        add_root: Arc<dyn Fn(&Path) -> Result<String> + Send + Sync>,
        remove_root: Arc<dyn Fn(&Path) -> Result<()> + Send + Sync>,
    ) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            store, model_http, access: RwLock::new(Self::load_access(&data)?), data,
            token: String::new(), stop: CancellationToken::new(), _instance: None,
            preparation: None, add_root, remove_root, standalone: false,
        }))
    }
    pub(crate) async fn handle(&self, path: PathBuf, command: Command, cancel: CancellationToken) -> Result<Response> {
        self.execute(Request { protocol_version: VERSION, token: self.token.clone(), path, command }, cancel).await
    }
    #[cfg(test)]
    fn local(data: PathBuf) -> Result<Arc<Self>> {
        fs::create_dir_all(&data)?;
        // Serialize standalone initialization and index writes, not model requests.
        let preparation = OpenOptions::new().create(true).truncate(false).write(true)
            .open(data.join("cli-prepare.lock"))?;
        preparation.lock().context("无法准备 SAG 索引")?;
        let instance = lock_instance(&data)?;
        let store = Arc::new(Store::open(&data.join("sag.sqlite"))?);
        let add_store = store.clone();
        let remove_store = store.clone();
        Ok(Arc::new(Self {
            store,
            model_http: Arc::new(ModelHttp::default()),
            access: RwLock::new(Self::load_access(&data)?),
            data,
            token: String::new(),
            stop: CancellationToken::new(),
            _instance: Some(instance),
            preparation: Some(preparation),
            add_root: Arc::new(move |path| {
                let root = add_store.add_root(path)?;
                add_store.scan(&root, |_| {})?;
                Ok(root)
            }),
            remove_root: Arc::new(move |path| remove_store.remove_path(path)),
            standalone: true,
        }))
    }
    fn load_access(data: &Path) -> Result<Access> {
        match fs::read(data.join("cli-access.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Access::default()),
            Err(e) => Err(e.into()),
        }
    }
    #[cfg(test)]
    async fn run_local(&self, path: PathBuf, command: Command, cancel: CancellationToken) -> Result<Response> {
        if matches!(command, Command::Search { .. } | Command::Match(_)) {
            let (scope, _) = self.authorized(&path)?;
            for root in self.store.roots()? {
                if scope.starts_with(&root.path) || Path::new(&root.path).starts_with(&scope) {
                    self.store.scan(&root.path, |_| {})?;
                }
            }
        }
        self.execute(Request { protocol_version: VERSION, token: self.token.clone(), path, command }, cancel).await
    }
    fn release_preparation(&self) -> Result<()> {
        if let Some(preparation) = &self.preparation {
            self._instance.as_ref().unwrap().unlock()?;
            preparation.unlock()?;
        }
        Ok(())
    }
    #[cfg(test)]
    fn start(
        store: Arc<Store>,
        data: PathBuf,
        instance: File,
        add_root: Arc<dyn Fn(&Path) -> Result<String> + Send + Sync>,
        remove_root: Arc<dyn Fn(&Path) -> Result<()> + Send + Sync>,
    ) -> Result<Arc<Self>> {
        let access = Self::load_access(&data)?;
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let token = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let endpoint = Endpoint {
            protocol_version: VERSION,
            port: listener.local_addr()?.port(),
            pid: std::process::id(),
            token: token.clone(),
        };
        let service = Arc::new(Self {
            store,
            model_http: Arc::new(ModelHttp::default()),
            data,
            access: RwLock::new(access),
            token,
            stop: CancellationToken::new(),
            _instance: Some(instance),
            preparation: None,
            add_root,
            remove_root,
            standalone: false,
        });
        let path = service.data.join("cli-endpoint.json");
        // The private file is replaced atomically; stale records never claim a live port.
        let mut temp = tempfile::NamedTempFile::new_in(&service.data)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            temp.as_file()
                .set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        #[cfg(windows)]
        {
            let username = std::env::var("USERNAME").context("无法获取当前用户")?;
            let result = sag_client::run_captured(
                std::process::Command::new("icacls")
                    .arg(temp.path())
                    .args(["/inheritance:r", "/grant:r", &format!("{username}:F")]),
            )
            .context("无法启动 icacls 保护 CLI 连接记录")?;
            if !result.status.success() {
                bail!("无法保护 CLI 连接记录：{}", String::from_utf8_lossy(&result.stderr).trim())
            }
        }
        temp.write_all(&serde_json::to_vec(&endpoint)?)?;
        temp.persist(path)?;
        let weak = Arc::downgrade(&service);
        let stop = service.stop.clone();
        tokio::spawn(async move {
            let result = Self::listen(listener, weak, stop).await;
            if let Err(e) = result {
                eprintln!("CLI 服务失败：{e:#}");
            }
        });
        Ok(service)
    }
    #[cfg(test)]
    async fn listen(
        listener: std::net::TcpListener,
        weak: Weak<Self>,
        stop: CancellationToken,
    ) -> Result<()> {
        let listener = TcpListener::from_std(listener)?;
        let connections = Arc::new(tokio::sync::Semaphore::new(20));
        loop {
            let (stream, _) = tokio::select! { _ = stop.cancelled() => return Ok(()), result = listener.accept() => result? };
            let permit = connections.clone().try_acquire_owned();
            let Ok(permit) = permit else {
                let mut stream = stream;
                let refusal = tokio::time::timeout(
                    Duration::from_secs(1),
                    stream.write_all(
                        b"{\"type\":\"error\",\"data\":\"CLI connections busy; retry later\"}\n",
                    ),
                )
                .await;
                if !matches!(refusal, Ok(Ok(()))) {
                    eprintln!("CLI 忙碌连接无法写入错误响应");
                }
                continue;
            };
            let Some(service) = weak.upgrade() else {
                return Ok(());
            };
            tokio::spawn(async move {
                let _permit = permit;
                if let Err(e) = service.serve(stream).await {
                    eprintln!("CLI 连接失败：{e:#}");
                }
            });
        }
    }
    pub fn access(&self) -> Access {
        self.access.read().unwrap().clone()
    }
    fn save_access(&self, access: &Access) -> Result<()> {
        let mut temp = tempfile::NamedTempFile::new_in(&self.data)?;
        temp.write_all(&serde_json::to_vec(access)?)?;
        temp.persist(self.data.join("cli-access.json"))?;
        Ok(())
    }
    pub fn configure(&self, access: Access) -> Result<()> {
        let mut current = self.access.write().unwrap();
        self.save_access(&access)?;
        *current = access;
        Ok(())
    }
    fn indexed_scope(&self, requested: &Path) -> Result<(PathBuf, Vec<crate::types::Root>)> {
        let path = requested.canonicalize()?;
        if !path.is_dir() { bail!("CLI 搜索范围必须是目录") }
        if self.store.is_excluded(&path)? { return Ok((path, vec![])); }
        let roots = self.store.roots()?.into_iter()
            .filter(|root| path.starts_with(&root.path) || Path::new(&root.path).starts_with(&path))
            .collect();
        Ok((path, roots))
    }
    fn require_enabled(access: Access) -> Result<()> {
        if !access.enabled {
            bail!("CLI 接入未启用，请运行 sag config --enable，或在桌面设置中启用")
        }
        Ok(())
    }
    pub(crate) fn ensure_persisted_enabled(data: &Path) -> Result<()> {
        Self::require_enabled(Self::load_access(data)?)
    }
    fn ensure_enabled(&self) -> Result<()> {
        if self.standalone {
            Self::ensure_persisted_enabled(&self.data)
        } else {
            Self::require_enabled(self.access())
        }
    }
    fn authorized(&self, requested: &Path) -> Result<(PathBuf, Vec<String>)> {
        self.ensure_enabled()?;
        self.indexed_scopes(requested)
    }
    /// Resolves every requested search directory, failing the whole request if any
    /// one is unusable. Repeats and directories inside another requested one are
    /// dropped so each indexed file is searched once.
    fn authorized_all(&self, primary: &Path, paths: &[PathBuf]) -> Result<Vec<(PathBuf, Vec<String>)>> {
        if paths.is_empty() { return Ok(vec![self.authorized(primary)?]); }
        self.ensure_enabled()?;
        let mut resolved = Vec::with_capacity(paths.len());
        for path in paths {
            if !path.is_absolute() { bail!("请求路径必须是完整路径") }
            // One message, not an error chain: the service reports only the top
            // message to the CLI, which must still say why the directory was rejected.
            resolved.push(self.indexed_scopes(path).map_err(|error| anyhow::anyhow!("无法搜索目录：{}。{error:#}", path.display()))?);
        }
        let mut selected = Vec::with_capacity(resolved.len());
        for (index, (path, scopes)) in resolved.iter().enumerate() {
            let covered = resolved.iter().enumerate().any(|(other, (parent, _))| {
                if parent == path { other < index } else { path.starts_with(parent) }
            });
            if !covered { selected.push((path.clone(), scopes.clone())); }
        }
        Ok(selected)
    }
    fn ensure_ready(&self, selected: &[(PathBuf, Vec<String>)], several: bool, ready: impl Fn(&Self, &Path) -> Result<bool>) -> Result<()> {
        for (path, _) in selected {
            if ready(self, path)? { continue; }
            if several { bail!("目录索引未就绪：{}。请运行 sag add 重试或检查桌面端索引错误", store::path_text(path)?) }
            bail!("目录索引未就绪，请运行 sag add 重试或检查桌面端索引错误")
        }
        Ok(())
    }
    fn indexed_scopes(&self, requested: &Path) -> Result<(PathBuf, Vec<String>)> {
        let (path, roots) = self.indexed_scope(requested)?;
        if roots.is_empty() { bail!("该文件夹下没有已索引目录，请运行 sag add") }
        let scopes = roots.into_iter().map(|root| {
            if path.starts_with(&root.path) { store::path_text(&path) } else { Ok(root.path) }
        }).collect::<Result<Vec<_>>>()?;
        Ok((path, scopes))
    }
    pub fn status(&self) -> Result<Status> {
        let access = self.access();
        let settings = self.store.settings()?;
        Ok(Status {
            protocol_version: VERSION,
            connected: !self.standalone,
            enabled: access.enabled,
            jev_configured: !settings.jev.model.trim().is_empty()
                && (settings.jev.auth_mode == crate::types::ModelAuthMode::None
                    || models::has_secret(&self.data, "jev")?),
        })
    }
    fn index_ready(&self, requested: &Path) -> Result<bool> {
        let (_, roots) = self.indexed_scope(requested)?;
        Ok(!roots.is_empty() && roots.iter().all(|root| self.search_ready(root)))
    }
    fn search_ready(&self, root: &crate::types::Root) -> bool {
        if root.status == "ready" {
            return true;
        }
        if root.status == "partial" {
            return root.count > 0
                || root
                    .error
                    .as_deref()
                    .is_some_and(|error| error.contains(crate::indexer::WATCH_LIMIT_HINT));
        }
        // Progressive PDF indexing publishes searchable text before background enhancement finishes.
        root.status == "pending"
            && root.count > 0
            && !self.store.indexing.is_active(&root.path, crate::index_status::IndexLane::Primary)
            && self.store.has_pending_enhancement(&root.path).unwrap_or(false)
    }
    fn partial_warnings(&self, selected: &[(PathBuf, Vec<String>)]) -> Result<Vec<String>> {
        let mut seen = std::collections::HashSet::new();
        let mut warnings = vec![];
        for (path, _) in selected {
            let (_, roots) = self.indexed_scope(path)?;
            for root in roots {
                if !seen.insert(root.path.clone()) {
                    continue;
                }
                if root.status == "partial" {
                    let summary = root
                        .error
                        .as_deref()
                        .and_then(|e| e.lines().next())
                        .unwrap_or("部分文件未索引");
                    warnings.push(format!(
                        "目录 {} 为部分索引状态（已索引 {} 个文件）：{}",
                        root.path, root.count, summary
                    ));
                } else if root.status == "pending"
                    && self.store.has_pending_enhancement(&root.path).unwrap_or(false)
                {
                    warnings.push(format!(
                        "目录 {} 正在后台增强部分文档（当前已索引 {} 个基础文件）",
                        root.path, root.count
                    ));
                }
            }
        }
        Ok(warnings)
    }
    fn local_files_ready(&self, requested: &Path) -> Result<bool> {
        let (_, roots) = self.indexed_scope(requested)?;
        // Local matching reads authorized files directly. A semantic indexing
        // resource failure must not make those files unavailable to -F/-E.
        Ok(!roots.is_empty() && roots.iter().all(|root| matches!(root.status.as_str(), "ready" | "partial")))
    }
    fn check(&self, requested: &Path) -> Result<CheckOutput> {
        let (path, roots) = self.indexed_scope(requested)?;
        let covering = roots.iter().find(|root| path.starts_with(&root.path));
        let mut excluded = self.store.is_excluded(&path)?;
        if let Some(root) = covering {
            let settings = self.store.settings()?;
            let mut matcher = crate::ignore_rules::matcher(Path::new(&root.path));
            let mut ancestor = PathBuf::from(&root.path);
            for component in path.strip_prefix(&root.path)?.components() {
                ancestor.push(component);
                let name = component.as_os_str();
                if name.as_encoded_bytes().starts_with(b".")
                    || settings.excluded.iter().any(|item| name == item.as_str())
                    || crate::ignore_rules::is_ignored(&mut matcher, &ancestor, true)? {
                    excluded = true;
                    break;
                }
            }
        }
        let coverage = if excluded { IndexCoverage::Excluded }
            else if covering.is_some() { IndexCoverage::Included }
            else if roots.is_empty() { IndexCoverage::None }
            else { IndexCoverage::Partial };
        let extensions = if coverage == IndexCoverage::Included {
            let options = self.store.folder_index_options(&path)?;
            Some(options.extensions.unwrap_or_else(|| crate::text::enabled_extensions(&options.file_types)))
        } else { None };
        Ok(CheckOutput {
            extensions,
            path: store::path_text(&path)?,
            coverage,
            index_ready: !excluded && !roots.is_empty() && roots.iter().all(|root| self.search_ready(root)),
            enabled: self.access().enabled,
            indexed_files: if excluded { 0 } else { self.store.indexed_file_count(&path)? },
            roots,
        })
    }
    async fn execute(&self, request: Request, cancel: CancellationToken) -> Result<Response> {
        if request.protocol_version != VERSION {
            bail!("CLI 协议版本不兼容，请重新安装 CLI")
        }
        if request.token != self.token {
            bail!("CLI 访问令牌无效，请重试连接")
        }
        if !request.path.is_absolute() {
            bail!("请求路径必须是完整路径")
        }
        match request.command {
            Command::Status => Ok(Response::Status(self.status()?)),
            Command::List => Ok(Response::Roots(self.store.roots()?)),
            Command::Check => Ok(Response::Checked(self.check(&request.path)?)),
            Command::Configure { enable, url, model, key, auth_mode } => {
                if enable { self.configure(Access { enabled: true })?; }
                let mut settings = self.store.settings()?;
                let previous = settings.jev.clone();
                let changed = url.is_some() || model.is_some() || key.is_some() || auth_mode.is_some();
                if changed && !self.access().enabled {
                    bail!("CLI 接入未启用，请运行 sag config --enable，或在桌面设置中启用")
                }
                if let Some(url) = url {
                    if url != settings.jev.url { settings.jev.use_full_url = false; }
                    settings.jev.url = url;
                }
                if let Some(model) = model { settings.jev.model = model; }
                if previous.url != settings.jev.url || previous.model != settings.jev.model {
                    settings.jev.jev_mapping = None;
                }
                if let Some(auth_mode) = auth_mode { settings.jev.auth_mode = auth_mode; }
                if changed {
                    Store::validate_settings(&settings)?;
                    if settings.jev.auth_mode == crate::types::ModelAuthMode::Bearer {
                        models::check_key_provider(&previous, &settings.jev, key.as_deref().unwrap_or(""), models::has_secret(&self.data, "jev")?)?;
                    }
                    // Clear the previous provider's credential before changing its
                    // address. A failed write must never leave a new URL with an old key.
                    if settings.jev.auth_mode == crate::types::ModelAuthMode::None
                        || reqwest::Url::parse(&previous.url)?.origin() != reqwest::Url::parse(&settings.jev.url)?.origin() {
                        models::clear_secret(&self.data, "jev")?;
                    }
                    self.store.save_settings(&settings)?;
                    if settings.jev.auth_mode == crate::types::ModelAuthMode::Bearer {
                        if let Some(key) = key { models::save_secret(&self.data, "jev", &key)?; }
                    }
                }
                settings.jev.has_key = models::has_secret(&self.data, "jev")?;
                Ok(Response::Configured(settings.jev))
            }
            Command::Remove => {
                if !self.access().enabled {
                    bail!("CLI 接入未启用，请运行 sag config --enable，或在桌面设置中启用")
                }
                let path = match self.store.roots()?.into_iter().find(|root| Path::new(&root.path) == request.path) {
                    Some(root) => PathBuf::from(root.path),
                    None => request.path.canonicalize().context("无法打开指定路径")?,
                };
                let path = if path.is_file() {
                    if crate::docling::in_output(&path) { bail!("请提供要移除的原文件路径") }
                    self.store.indexed_path(&path)?
                } else { path };
                (self.remove_root)(&path)?;
                Ok(Response::Removed { path: store::path_text(&path)? })
            }
            command @ (Command::Add | Command::AddWithTypes { .. }) => {
                if !self.access().enabled {
                    bail!("CLI 接入未启用，请运行 sag config --enable，或在桌面设置中启用")
                }
                let path = request.path.canonicalize().context("无法打开指定路径")?;
                if !path.is_dir() && !path.is_file() { bail!("请选择文件或文件夹") }
                if let Command::AddWithTypes { extensions } = command {
                    if !path.is_dir() { bail!("--types 仅适用于文件夹") }
                    self.store.check_add_symlink(&request.path)?;
                    let mut extensions: Vec<_> = extensions.into_iter()
                        .map(|extension| extension.trim().trim_start_matches('.').to_ascii_lowercase()).collect();
                    if extensions.is_empty() { bail!("请至少指定一种文件扩展名") }
                    for extension in &extensions {
                        let path = PathBuf::from(format!("file.{extension}"));
                        let allowed = crate::text::is_supported(&path)
                            || crate::anydoc::handles(&path)
                            || crate::text::is_valid_custom_extension(extension);
                        if !allowed {
                            bail!("不支持的索引格式：{extension}。--types 支持文本、代码、自定义纯文本扩展名及内置文档格式，如 md,txt,sv,hjson,py,docx,pdf,xlsx")
                        }
                    }
                    extensions.sort();
                    extensions.dedup();
                    let roots = self.store.roots()?;
                    let root = roots.iter().find(|root| path.starts_with(&root.path));
                    if root.is_some_and(|root| matches!(root.status.as_str(), "pending" | "indexing")) {
                        bail!("此文件夹正在索引，请完成后再修改索引设置")
                    }
                    let settings = self.store.settings()?;
                    let mut rules = crate::folder_index::Rules::new(root.map_or(path.as_path(), |root| Path::new(&root.path)), &settings)?;
                    let mut options = rules.directory(&path)?.clone();
                    options.extensions = Some(extensions);
                    options.convert_other_formats = false;
                    crate::folder_index::write(&path, &options)?;
                }
                let added_root = (self.add_root)(&request.path)?;
                let root = loop {
                    // A concurrent parent add can absorb this root before the status check.
                    let root = self.store.roots()?.into_iter()
                        .find(|item| Path::new(&added_root).starts_with(&item.path))
                        .context("目录已从知识库移除，请重新添加")?;
                    if self._instance.is_some() || root.status=="ready" || root.error.is_some(){break root;}
                    tokio::select!{_=cancel.cancelled()=>bail!("添加操作已取消，后台索引继续执行"),_=tokio::time::sleep(Duration::from_millis(20))=>{}}
                };
                if self.standalone || self._instance.is_none() {
                    if let Some(error) = root.error { bail!("目录已添加，但索引未完成：{error}") }
                }
                Ok(Response::Added(AddOutput { path: store::path_text(&path)?, index_status: root.status, cli_authorized: true }))
            }
            Command::Find { query, paths, page } => {
                if query.trim().is_empty() || query.chars().count() > 2000 || page == 0 {
                    bail!("名称需为 1–2000 个字符，页码从 1 开始")
                }
                let selected = self.authorized_all(&request.path, &paths)?;
                let scope: Vec<_> = selected.into_iter().flat_map(|(_, roots)| roots).collect();
                let store = self.store.clone();
                let output = tokio::task::spawn_blocking(move || {
                    store.search_entries(&query, &scope, page, &cancel)
                }).await??;
                self.authorized_all(&request.path, &paths)?;
                Ok(Response::Found(output))
            }
            Command::Read { start_line, limit } => {
                self.ensure_enabled()?;
                let store = self.store.clone();
                let page = tokio::task::spawn_blocking(move || {
                    let path = store.document_path(&request.path)?;
                    store.read_indexed_lines(&path, start_line, limit, &cancel)
                }).await??;
                self.ensure_enabled()?;
                Ok(Response::Read(page))
            }
            Command::Match(requested) => {
                if requested.max_results.is_some_and(|n| !(1..=10_000).contains(&n)) || !(1..=86400).contains(&requested.timeout)
                    || requested.options.before_context > 1000 || requested.options.after_context > 1000 {
                    bail!("搜索参数超出允许范围")
                }
                let paths = requested.paths.clone();
                let selected = self.authorized_all(&request.path, &paths)?;
                self.ensure_ready(&selected, !paths.is_empty(), Self::local_files_ready)?;
                self.release_preparation()?;
                let (bases, scopes): (Vec<_>, Vec<_>) = selected.into_iter().unzip();
                let tools = SagTools {
                    created_files: None,
                    store: self.store.clone(), http: self.model_http.clone(), data_dir: self.data.clone(),
                    settings: self.store.settings()?, scope: scopes.concat(), references: vec![],
                    enabled: vec![], cancel: cancel.clone(), progress: Arc::new(|_, _, _| {}),
                };
                let timeout = requested.timeout;
                let task = tokio::task::spawn_blocking(move || crate::cli_match::run(tools, bases, requested));
                let output = match tokio::time::timeout(Duration::from_secs(timeout), task).await {
                    Ok(result) => result.context("本地匹配任务失败")??,
                    Err(error) => { cancel.cancel(); return Err(error).context("搜索超时，请增加 --timeout 或缩小范围"); }
                };
                self.authorized_all(&request.path, &paths)?;
                Ok(Response::Matches(output))
            }
            Command::Search {
                paths,
                exclude,
                query,
                max_results,
                content,
                timeout,
                mode,
                max_hops,
            } => {
                if !(1..=100).contains(&max_results)
                    || !(1..=86400).contains(&timeout)
                    || max_hops.is_some_and(|h| h > 2)
                {
                    bail!("搜索参数超出允许范围")
                }
                let selected = self.authorized_all(&request.path, &paths)?;
                self.ensure_ready(&selected, !paths.is_empty(), Self::index_ready)?;
                if mode == SearchMode::Deep && !self.status()?.jev_configured {
                    bail!("JEV 未配置，请运行 sag config，或在 SAG Wiki 模型设置中配置（或使用 --fast 进行本地检索）")
                }
                self.release_preparation()?;
                let operation = async {
                    let selected = self.authorized_all(&request.path, &paths)?;
                    let bases = selected.iter().map(|(path, _)| path.clone()).collect::<Vec<_>>();
                    let scope_texts = bases.iter().map(|path| store::path_text(path)).collect::<Result<Vec<_>>>()?;
                    // Exclusion globs are relative to each requested directory, as in the HTTP API.
                    let mut scopes = vec![];
                    for (path, roots) in &selected {
                        scopes.extend(self.store.search_scopes_excluding(path, roots, &exclude)?);
                    }
                    if selected.len() > 1 {
                        scopes.sort();
                        scopes.dedup();
                    }
                    let mut result = SearchOutput {
                        protocol_version: VERSION,
                        scope: scope_texts[0].clone(),
                        scopes: scope_texts,
                        results: vec![],
                        truncated: false,
                        warnings: self.partial_warnings(&selected)?,
                    };
                    if scopes.is_empty() {
                        return Ok(Response::Search(result));
                    }
                    let sources = if mode == SearchMode::Fast {
                        let store = self.store.clone();
                        let query = query.clone();
                        let scopes_for_query = scopes.clone();
                        let files_only = !exclude.is_empty();
                        tokio::task::spawn_blocking(move || {
                            let expression = crate::text::match_query(&query);
                            if expression.is_empty() {
                                Ok(vec![])
                            } else {
                                let scope = if files_only {
                                    store::SearchScope::Files(&scopes_for_query)
                                } else {
                                    store::SearchScope::Paths(&scopes_for_query)
                                };
                                store.candidate_query_in_scope(&expression, None, scope, &[], &[], max_results)
                            }
                        })
                        .await
                        .context("本地快速检索任务失败")??
                    } else {
                        let mut settings = self.store.settings()?;
                        if let Some(hops) = max_hops {
                            settings.retrieval.max_hops = hops;
                        }
                        let tools = SagTools {
                            created_files: None,
                            store: self.store.clone(),
                            http: self.model_http.clone(),
                            data_dir: self.data.clone(),
                            settings,
                            scope: scopes.clone(),
                            references: vec![],
                            enabled: vec!["search".into()],
                            cancel,
                            progress: Arc::new(|_, _, _| {}),
                        };
                        let arguments = serde_json::json!({"query":query,"top_k":max_results});
                        let output = if exclude.is_empty() {
                            tools.execute("search", arguments).await?
                        } else {
                            tools.execute_with_file_scope("search", arguments).await?
                        };
                        output.sources
                    };
                    // Recheck authorization after awaiting remote requests, including revocation.
                    self.authorized_all(&request.path, &paths)?;
                    let mut groups = indexmap::IndexMap::<(String, String), (String, Vec<(usize, usize)>)>::new();
                    for candidate in sources {
                        let (_, ranges) = groups.entry((candidate.path, candidate.heading)).or_insert_with(|| (candidate.hash, vec![]));
                        ranges.extend(candidate.source_spans.iter().map(|span| (span.start_byte, span.end_byte)));
                    }
                    for ((candidate_path, heading), (hash, mut ranges)) in groups {
                        let document = self.store.document(Path::new(&candidate_path))?;
                        if document.hash != hash {
                            bail!("文件已修改，请重新搜索：{}", candidate_path)
                        }
                        let output_path = self.store.authorize(Path::new(&candidate_path))?;
                        let canonical = if bases.iter().any(|base| output_path.starts_with(base)) { output_path.clone() } else {
                            self.store.authorize(Path::new(document.source_path.as_deref().context("转换结果缺少原文件")?))?
                        };
                        let Some(base) = bases.iter().find(|base| canonical.starts_with(base)) else {
                            bail!("搜索结果超出授权目录")
                        };
                        if !scopes.iter().any(|scope| {
                            if exclude.is_empty() { canonical.starts_with(scope) } else { output_path == Path::new(scope) }
                        }) {
                            bail!("搜索结果超出授权目录")
                        }
                        // Merge selected source ranges before rendering overlap or repeated table headers.
                        ranges.sort_unstable();
                        let mut merged: Vec<(usize, usize)> = vec![];
                        for (start, end) in ranges {
                            if let Some(previous) = merged.last_mut().filter(|previous| start <= previous.1) {
                                previous.1 = previous.1.max(end);
                            } else { merged.push((start, end)); }
                        }
                        let lines = crate::text::Lines::new(&document.body);
                        for (start, end) in merged {
                            let span = lines.span(&document.body, start, end);
                            let relative = canonical.strip_prefix(base)?;
                            result.results.push(SearchResult {
                                heading: heading.clone(),
                                path: format!("./{}", relative.to_string_lossy().replace('\\', "/")),
                                absolute_path: store::path_text(&canonical)?,
                                start_line: span.start_line,
                                end_line: span.end_line,
                                content: content.then(|| {
                                    document.body[span.start_byte..span.end_byte].to_owned()
                                }),
                                matched_lines: vec![],
                            });
                            if serde_json::to_vec(&result)?.len() as u64 > MAX_RESPONSE - 1024 {
                                result.results.pop();
                                result.truncated = true;
                                break;
                            }
                        }
                        if result.truncated {
                            break;
                        }
                    }
                    Ok(Response::Search(result))
                };
                tokio::time::timeout(Duration::from_secs(timeout), operation)
                    .await
                    .context("搜索超时，请增加 --timeout 或缩小范围")?
            }
        }
    }
    #[cfg(test)]
    async fn serve(&self, stream: TcpStream) -> Result<()> {
        let (read, mut write) = stream.into_split();
        let mut read = BufReader::new(read);
        let mut line = Vec::new();
        let response = async {
            tokio::time::timeout(
                Duration::from_secs(10),
                (&mut read)
                    .take(MAX_REQUEST + 1)
                    .read_until(b'\n', &mut line),
            )
            .await
            .context("请求读取超时")??;
            if line.len() as u64 > MAX_REQUEST || !line.ends_with(b"\n") {
                bail!("请求不完整或超过长度上限")
            }
            let request: Request = serde_json::from_slice(&line).context("请求格式无效")?;
            let cancel = CancellationToken::new();
            let drop_guard = cancel.clone().drop_guard();
            let mut next = [0u8; 1];
            let response = tokio::select! {
                result = self.execute(request, cancel) => result,
                result = read.read(&mut next) => { result?; bail!("客户端已断开或发送了额外数据") },
                _ = self.stop.cancelled() => { bail!("SAG Wiki 正在退出") }
            };
            drop(drop_guard);
            response
        }
        .await;
        let response = response.unwrap_or_else(|e| Response::Error(format!("{e:#}")));
        let mut bytes = serde_json::to_vec(&response)?;
        if bytes.len() as u64 >= MAX_RESPONSE {
            bytes =
                serde_json::to_vec(&Response::Error("响应超过长度上限，请缩小搜索范围".into()))?;
        }
        bytes.push(b'\n');
        tokio::time::timeout(Duration::from_secs(10), write.write_all(&bytes)).await??;
        Ok(())
    }
    pub fn shutdown(&self) {
        self.stop.cancel();
        if self.standalone || self._instance.is_none() { return; }
        match fs::remove_file(self.data.join("cli-endpoint.json")) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => eprintln!("清理 CLI 连接记录失败：{e}"),
        }
    }
}
impl Drop for CliService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
#[path = "cli_service_tests.rs"]
mod tests;
