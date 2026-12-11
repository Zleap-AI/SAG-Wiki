//! Hosted document parsing. No API credential is attached to storage requests.
use anyhow::{bail, ensure, Context, Result};
use futures_util::StreamExt;
use reqwest::{Client, Response, Url};
use sag_protocol::mineru::{MineruConfig, MineruProvider};
use sag_protocol::runtime::RuntimeSettings;
use sag_protocol::types::ModelProxy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, LazyLock, Mutex},
    time::Duration,
};

const MIB: u64 = 1024 * 1024;
const ZIP_LIMIT: u64 = 200 * MIB;
const PAGE_LIMIT: u32 = 200;
pub(crate) const PDF_SEGMENT_PAGES: u32 = 50;

pub fn supports(source: &Path) -> bool {
    source
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            [
                "pdf", "png", "jpg", "jpeg", "jp2", "webp", "gif", "bmp", "doc", "docx", "ppt",
                "pptx", "xls", "xlsx",
            ]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
        })
}
/// Resolves a local MinerU command: an explicit path, or a name found on PATH.
fn find_command_file(base: &Path) -> Option<PathBuf> {
    if cfg!(windows) {
        if base.extension().is_none() {
            for ext in ["exe", "cmd", "bat"] {
                let candidate = base.with_extension(ext);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        return base.is_file().then(|| base.to_path_buf());
    }
    base.is_file().then(|| base.to_path_buf())
}

fn resolve_command(name: &str) -> Option<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let candidate = Path::new(name);
    if candidate.is_absolute() || name.contains('/') || name.contains('\\') {
        return find_command_file(candidate);
    }
    let path = std::env::var_os("PATH")?;
    for directory in std::env::split_paths(&path) {
        if let Some(found) = find_command_file(&directory.join(name)) {
            return Some(found);
        }
    }
    None
}

/// The local MinerU executable this configuration selects.
pub fn local_command(config: &MineruConfig) -> Result<PathBuf> {
    resolve_command(&config.local_command).with_context(|| {
        format!(
            "未找到本地 MinerU 命令：{}。请安装 MinerU 4（mineru-kit），或在设置中填写完整路径",
            config.local_command.trim()
        )
    })
}

/// Builds a local MinerU process command, safely wrapping `.cmd`/`.bat` shims
/// on Windows and suppressing update checks and telemetry.
fn local_process(command: &Path, args: &[std::ffi::OsString]) -> Result<std::process::Command> {
    let command = plain_path(command);
    #[cfg(windows)]
    let mut process = {
        let is_batch = command
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"));
        if is_batch {
            use std::os::windows::process::CommandExt;
            // `cmd /D /S /C ""cmd" "arg1" ..."` disables AutoRun, keeps quotes intact
            // when both the batch path and arguments contain spaces, and shields
            // shell operators like `&`, `|`, `^`, `(`, `)` inside quoted paths.
            let mut joined = std::ffi::OsString::from("\"");
            for item in std::iter::once(command.as_os_str()).chain(args.iter().map(std::ffi::OsString::as_os_str)) {
                let text = item.to_string_lossy();
                ensure!(
                    !text.contains(['"', '\r', '\n', '\0']),
                    "本地 MinerU 参数包含批处理不支持的字符"
                );
                if joined.len() > 1 {
                    joined.push(" ");
                }
                joined.push("\"");
                joined.push(item);
                joined.push("\"");
            }
            joined.push("\"");
            let mut cmd = std::process::Command::new("cmd");
            cmd.arg("/D").arg("/S").arg("/C").raw_arg(joined);
            cmd
        } else {
            let mut cmd = std::process::Command::new(&command);
            cmd.args(args);
            cmd
        }
    };
    #[cfg(not(windows))]
    let mut process = {
        let mut cmd = std::process::Command::new(&command);
        cmd.args(args);
        cmd
    };
    process
        // Indexing must not wait on release checks or send usage telemetry.
        .env("MINERU_UPDATE_CHECK_ENABLED", "false")
        .env("MINERU_TELEMETRY_DISABLED", "1");
    Ok(process)
}

/// The installed local MinerU version, read from its own version output.
pub fn local_version(command: &Path) -> Result<String> {
    local_version_with_cancel(command, &|| false)
}

fn local_version_with_cancel(command: &Path, cancel: &impl Fn() -> bool) -> Result<String> {
    let mut output = String::new();
    let args = [std::ffi::OsString::from("--version")];
    let mut process = local_process(command, &args)?;
    crate::process_supervisor::run(
        &mut process,
        crate::process_supervisor::Limits {
            timeout: Duration::from_secs(20),
            memory_bytes: None,
        },
        cancel,
        |line| {
            if output.len() < 4096 {
                output.push_str(&String::from_utf8_lossy(line));
                output.push('\n');
            }
        },
    )
    .map_err(|failure| anyhow::anyhow!("无法运行本地 MinerU：{failure}"))?;
    let version = output.trim();
    ensure!(!version.is_empty(), "本地 MinerU 未返回版本信息");
    Ok(version.lines().next().unwrap_or(version).trim().to_owned())
}

/// Which command line generation a local installation speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LocalFlavor {
    /// MinerU 4: `mineru-kit parse <file> --output <zip> --format zip`.
    V4,
    /// MinerU 2 and 3: `mineru -p <file> -o <directory> -m <method>`.
    Legacy,
}

static LOCAL_FLAVOR_CACHE: LazyLock<Mutex<HashMap<(PathBuf, Option<(u128, u64)>), LocalFlavor>>> =
    LazyLock::new(Default::default);

fn command_signature(command: &Path) -> Option<(u128, u64)> {
    let meta = std::fs::metadata(command).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some((mtime, meta.len()))
}

/// The first version number a command prints, e.g. `MinerU version: 4.2.3` → 4.
fn version_major(version: &str) -> Option<u32> {
    version
        .split(|value: char| !value.is_ascii_digit() && value != '.')
        .find(|part| part.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .and_then(|part| part.split('.').next())
        .and_then(|part| part.parse().ok())
}

/// MinerU 4 keeps parsing in `mineru-kit`; its `mineru` command is the
/// document-library client, which needs a running service and cannot export.
fn ensure_v4_command(command: &Path) -> Result<()> {
    let stem = command
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    ensure!(
        stem.contains("mineru-kit"),
        "MinerU 4 需要 mineru-kit 命令（当前为 {stem}）。请在设置中改用 mineru-kit，或选择 MinerU 2–3 代际"
    );
    Ok(())
}

fn validate_flavor_with_version(
    command: &Path,
    config: &MineruConfig,
    version: &str,
) -> Result<LocalFlavor> {
    match config.local_flavor.trim() {
        "v4" => {
            ensure_v4_command(command)?;
            Ok(LocalFlavor::V4)
        }
        "legacy" => Ok(LocalFlavor::Legacy),
        _ => match version_major(version) {
            Some(major) if major >= 4 => {
                ensure_v4_command(command)?;
                Ok(LocalFlavor::V4)
            }
            Some(_) => Ok(LocalFlavor::Legacy),
            None => bail!(
                "无法识别本地 MinerU 版本：{version}。请在高级参数中指定 MinerU 4 或 MinerU 2–3"
            ),
        },
    }
}

/// Resolves the command line generation, from the setting or the reported version.
#[cfg(test)]
pub(crate) fn local_flavor(command: &Path, config: &MineruConfig) -> Result<LocalFlavor> {
    local_flavor_with_cancel(command, config, &|| false)
}

fn local_flavor_with_cancel(
    command: &Path,
    config: &MineruConfig,
    cancel: &impl Fn() -> bool,
) -> Result<LocalFlavor> {
    match config.local_flavor.trim() {
        "v4" => {
            ensure_v4_command(command)?;
            return Ok(LocalFlavor::V4);
        }
        "legacy" => return Ok(LocalFlavor::Legacy),
        _ => {}
    }
    let key = (command.to_path_buf(), command_signature(command));
    if let Some(&cached) = LOCAL_FLAVOR_CACHE.lock().unwrap().get(&key) {
        return Ok(cached);
    }
    let version = local_version_with_cancel(command, cancel)?;
    let detected = validate_flavor_with_version(command, config, &version)?;
    let mut cache = LOCAL_FLAVOR_CACHE.lock().unwrap();
    if cache.len() >= 16 {
        cache.clear();
    }
    cache.insert(key, detected);
    Ok(detected)
}

/// Packs a MinerU 2/3 output directory into the archive shape the shared
/// publisher reads.
///
/// Those versions write `<output>/<name>/<parse dir>/<name>.md` next to an
/// `images/` folder; the parse directory name depends on backend and method, so
/// the Markdown is located by walking the tree and images are taken relative to
/// it. Only image files travel, each within the hosted per-image limit.
fn legacy_package(work: &Path, stem: &str) -> Result<Vec<u8>> {
    let mut markdown: Option<PathBuf> = None;
    for entry in walkdir::WalkDir::new(work).into_iter().filter_map(Result::ok) {
        if !entry.file_type().is_file()
            || entry.file_type().is_symlink()
            || !entry
                .path()
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        {
            continue;
        }
        let matches_stem = entry.path().file_stem().and_then(|name| name.to_str()) == Some(stem);
        if markdown.is_none() || matches_stem {
            markdown = Some(entry.path().to_path_buf());
        }
        if matches_stem {
            break;
        }
    }
    let markdown = markdown.with_context(|| "本地 MinerU 未生成 Markdown 文件")?;
    let base = markdown.parent().unwrap_or(work);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    // Store without re-compressing: the archive is unpacked in-process right away
    // and images are already compressed.
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored);
    let body_size = std::fs::metadata(&markdown)?.len();
    ensure!(body_size <= ZIP_LIMIT, "本地 MinerU 结果超过大小限制");
    let body = std::fs::read(&markdown)?;
    zip.start_file("full.md", options)?;
    std::io::Write::write_all(&mut zip, &body)?;
    let mut total = body.len() as u64;
    for entry in walkdir::WalkDir::new(base).into_iter().filter_map(Result::ok) {
        if !entry.file_type().is_file() || entry.file_type().is_symlink() || entry.path() == markdown {
            continue;
        }
        let extension = entry.path().extension().and_then(|ext| ext.to_str()).unwrap_or_default().to_ascii_lowercase();
        if !["png", "jpg", "jpeg", "gif", "webp", "svg"].contains(&extension.as_str()) {
            continue;
        }
        let relative = entry.path().strip_prefix(base).context("本地 MinerU 图片路径无效")?;
        let name = relative.to_string_lossy().replace('\\', "/");
        let file_size = entry.metadata()?.len();
        ensure!(file_size <= 20 * MIB, "本地 MinerU 图片超过大小限制");
        total = total.checked_add(file_size).context("本地 MinerU 图片大小无效")?;
        ensure!(total <= ZIP_LIMIT, "本地 MinerU 图片超过大小限制");
        let bytes = std::fs::read(entry.path())?;
        zip.start_file(name, options)?;
        std::io::Write::write_all(&mut zip, &bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Paths a Python-based parser can open.
///
/// The store hands out Windows verbatim paths (`\\?\C:\…`), which Rust accepts
/// but Python image and PDF writers reject with `Invalid argument`. Hand the
/// command the plain form, exactly as the Docling runner and the QPDF splitter
/// already do.
fn plain_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

/// Parses one document with a locally installed MinerU command.
///
/// MinerU 4's `mineru-kit parse` writes Markdown, extracted figures and the
/// structured result into a ZIP, which is the same shape the hosted services
/// return. MinerU 2 and 3 write the same pieces into a directory, which is
/// packed into that archive shape first. Either way the archive flows through
/// the shared asset publisher and FigureCollector, so figures land in
/// `.sag-mineru-assets/<hash>/` and the `.sag-figures` manifest.
pub(crate) fn convert_local(
    source: &Path,
    output: &Path,
    config: &MineruConfig,
    runtime: &RuntimeSettings,
    cancel: &impl Fn() -> bool,
    progress: &impl Fn(&str),
    figures: Option<&Arc<crate::figures::FigureCollector>>,
) -> Result<()> {
    ensure!(supports(source), "MinerU 不支持此文件格式");
    config.validate().map_err(anyhow::Error::msg)?;
    ensure!(!cancel(), "已停止 MinerU 转换，未发布输出");
    let command = local_command(config)?;
    let input_limit = runtime.conversion_input_mib as u64 * MIB;
    let size = std::fs::metadata(source)?.len();
    ensure!(size > 0 && size <= input_limit, "文档为空或超过配置的转换输入大小限制");
    if source.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf")) {
        let mut content = Vec::new();
        std::fs::File::open(source)?
            .take(input_limit + 1)
            .read_to_end(&mut content)?;
        ensure!(!content.is_empty() && content.len() as u64 <= input_limit, "文档为空或超过配置的转换输入大小限制");
        // Only enforce the page limit when lopdf can read the document; object-stream
        // or non-standard PDFs that lopdf rejects should still reach local MinerU.
        if let Ok(document) = lopdf::Document::load_mem(&content) {
            let count = document.get_pages().len();
            if count > runtime.max_document_pages {
                return Err(crate::process_supervisor::Failure::new(
                    crate::process_supervisor::FailureKind::Memory,
                    "文档页数超过配置上限",
                ).into());
            }
        }
    }
    let parent = output.parent().context("输出路径无效")?;
    std::fs::create_dir_all(parent)?;
    let work = tempfile::tempdir_in(parent)?;
    progress("starting");
    let _admission = admission(config, cancel)?;
    let flavor = local_flavor_with_cancel(&command, config, cancel)?;
    let (archive, args): (PathBuf, Vec<std::ffi::OsString>) = match flavor {
        LocalFlavor::V4 => {
            let archive = work.path().join("result.zip");
            let args = vec![
                "parse".into(),
                plain_path(source).into_os_string(),
                "--output".into(),
                plain_path(&archive).into_os_string(),
                "--format".into(),
                "zip".into(),
                "--tier".into(),
                config.local_tier.trim().into(),
                "--ocr-mode".into(),
                config.parse_method.trim().into(),
            ];
            (archive, args)
        }
        LocalFlavor::Legacy => {
            // The backend stays at the command's own default: its accepted names
            // differ between 2.x and 3.x, and both defaults parse locally.
            let args = vec![
                "-p".into(),
                plain_path(source).into_os_string(),
                "-o".into(),
                plain_path(work.path()).into_os_string(),
                "-m".into(),
                config.parse_method.trim().into(),
            ];
            (work.path().join("result.zip"), args)
        }
    };
    let mut process = local_process(&command, &args)?;
    progress("parsing");
    crate::process_supervisor::run(
        &mut process,
        crate::process_supervisor::Limits {
            timeout: Duration::from_secs(config.task_timeout_secs),
            memory_bytes: None,
        },
        cancel,
        |_| {},
    )
    .map_err(|failure| anyhow::anyhow!("本地 MinerU 解析失败：{failure}"))?;
    progress("collecting");
    let bytes = match flavor {
        LocalFlavor::V4 => {
            let meta = std::fs::metadata(&archive).context("本地 MinerU 未生成结果文件")?;
            ensure!(meta.len() <= ZIP_LIMIT, "本地 MinerU 结果超过大小限制");
            std::fs::read(&archive).context("本地 MinerU 未生成结果文件")?
        }
        LocalFlavor::Legacy => {
            let stem = source.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
            legacy_package(work.path(), stem)?
        }
    };
    ensure!(bytes.len() as u64 <= ZIP_LIMIT, "本地 MinerU 结果超过大小限制");
    let text = archive_content_with_assets(
        bytes,
        0,
        0,
        false,
        runtime.conversion_output_mib as u64 * MIB,
        Some(parent),
        figures,
    )?;
    ensure!(!cancel(), "已停止 MinerU 转换，未发布输出");
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(text.as_bytes())?;
    file.persist(output).map_err(|error| error.error)?;
    Ok(())
}
pub fn save_key(dir: &Path, config: &MineruConfig, key: &str) -> Result<()> {
    crate::models::save_secret(dir, config.provider.credential_kind(), key)
}
pub fn key(dir: &Path, config: &MineruConfig) -> Result<String> {
    crate::models::secret(dir, config.provider.credential_kind())
        .context("请在模型设置中填写当前 MinerU 服务商的 API Key")
}
pub fn has_key(dir: &Path, config: &MineruConfig) -> Result<bool> {
    crate::models::has_secret(dir, config.provider.credential_kind())
}
pub fn clear_key(dir: &Path, config: &MineruConfig) -> Result<()> {
    crate::models::clear_secret(dir, config.provider.credential_kind())
}
pub(crate) fn validate_base_url(base: &str) -> Result<()> {
    let url = Url::parse(base).context("MinerU 接口地址无效")?;
    ensure!(
        matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
            && url.username().is_empty() && url.password().is_none()
            && url.query().is_none() && url.fragment().is_none(),
        "MinerU 接口地址必须为不含凭据、查询参数或片段的 HTTP(S) 地址"
    );
    Ok(())
}
fn safe_url(value: &str) -> Result<Url> {
    let url = Url::parse(value).context("MinerU 返回的地址无效")?;
    let secure = url.scheme() == "https";
    #[cfg(test)]
    let secure = secure || (url.scheme() == "http" && url.host_str() == Some("127.0.0.1"));
    ensure!(
        secure && url.host_str().is_some() && url.username().is_empty() && url.password().is_none(),
        "MinerU 返回的地址不安全"
    );
    Ok(url)
}
fn client(timeout: u64, proxy: &ModelProxy) -> Result<Client> {
    let builder = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15.min(timeout)))
        .timeout(Duration::from_secs(timeout));
    Ok(crate::model_http::apply_proxy(builder, proxy)?.build()?)
}
fn endpoint(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), path)
}
fn task_path(provider: MineruProvider, id: &str) -> String {
    match provider {
        MineruProvider::Ai302 => format!("302/v2/mineru/task?task_id={id}"),
        MineruProvider::Official => format!("extract-results/batch/{id}"),
        // Local parsing never creates a hosted task; this path is never requested.
        MineruProvider::Local => String::new(),
    }
}
fn sanitized(error: anyhow::Error) -> anyhow::Error {
    // reqwest and JSON errors can include signed storage URLs or remote content.
    if error.chain().any(|cause| cause.is::<reqwest::Error>()) {
        anyhow::anyhow!("MinerU 网络请求失败或超时，请检查网络后重试")
    } else {
        error
    }
}
async fn checked(response: Response) -> Result<Response> {
    ensure!(
        response.status().is_success(),
        "MinerU 请求失败（HTTP {}），请检查密钥、额度或稍后重试",
        response.status().as_u16()
    );
    Ok(response)
}
async fn bytes(response: Response, limit: u64) -> Result<Vec<u8>> {
    let response = checked(response).await?;
    ensure!(
        response.content_length().unwrap_or(0) <= limit,
        "MinerU 返回内容超过大小限制"
    );
    let mut stream = response.bytes_stream();
    let mut output = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        ensure!(
            output.len() as u64 + chunk.len() as u64 <= limit,
            "MinerU 返回内容超过大小限制"
        );
        output.extend_from_slice(&chunk);
    }
    Ok(output)
}
async fn response_json(response: Response, success: i64) -> Result<Value> {
    let value: Value = serde_json::from_slice(&bytes(response, MIB).await?)
        .map_err(|_| anyhow::anyhow!("MinerU 返回了无效 JSON"))?;
    ensure!(
        value["code"].as_i64() == Some(success),
        "MinerU 服务拒绝请求，请检查密钥、额度及文件限制"
    );
    Ok(value["data"].clone())
}
async fn submission_json(response: Response, success: i64, path: &Path) -> Result<Value> {
    // Explicit client rejection confirms that no task was accepted. Keep the
    // uncertainty marker for transport loss/server failure instead of charging twice.
    if response.status().is_client_error() {
        let _ = std::fs::remove_file(path);
    }
    response_json(response, success).await
}

fn field<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    value[name]
        .as_str()
        .filter(|value| !value.is_empty())
        .with_context(|| format!("MinerU 响应缺少 {name}"))
}
fn task_id(value: &Value, name: &str) -> Result<String> {
    let id = field(value, name)?;
    ensure!(
        id.len() <= 256
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)),
        "MinerU 任务 ID 无效"
    );
    Ok(id.into())
}

fn unwrap_payload(mut value:Value)->Value {
    for _ in 0..4 {if let Some(text)=value.as_str(){if let Ok(decoded)=serde_json::from_str::<Value>(text){if decoded!=value {value=decoded;continue;}}}break;}value
}
async fn opensource_json(response:Response,limit:u64)->Result<Value> {
    let raw=bytes(response,limit.max(MIB)).await?;
    let value=unwrap_payload(serde_json::from_slice(&raw).unwrap_or_else(|_|json!(String::from_utf8_lossy(&raw))));
    if let Some(code)=value.get("code") {ensure!(["0","200","ok","success"].contains(&code.as_str().map(str::to_owned).unwrap_or_else(||code.to_string()).to_lowercase().as_str()),"MinerU 服务返回错误码，请检查权限、额度和解析参数");}
    Ok(value)
}
fn nested_text(value:&Value,keys:&[&str])->Option<String> {
    let value=unwrap_payload(value.clone());
    if let Some(map)=value.as_object(){for key in keys {if let Some(v)=map.get(*key){if let Some(text)=v.as_str(){if !text.trim().is_empty(){return Some(text.trim().into());}}if let Some(n)=v.as_u64(){return Some(n.to_string());}}}for key in ["data","result","task"] {if let Some(v)=map.get(key){if let Some(found)=nested_text(v,keys){return Some(found);}}}}
    None
}
fn is_markdown(text:&str)->bool {text.contains('\n')||text.starts_with("# ")||text.starts_with("## ")}
fn find_302_task_id(value:&Value)->Option<String> {
    let value=unwrap_payload(value.clone());
    if let Some(text)=value.as_str(){let text=text.trim();let state=text.to_lowercase();if !text.is_empty()&&text.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_".contains(&b))&&!((state.len()==5&&state.starts_with('a')||state.len()==6&&state.starts_with('-'))&&state[1..].bytes().all(|b|b.is_ascii_digit()))&&!["pending","queued","running","processing","done","success","failed","error"].contains(&state.as_str()){return Some(text.into());}return None;}
    if let Some(id)=nested_text(&value,&["task_id","taskId","request_id","id"]){return Some(id);}
    for key in ["data","result","task"] {if let Some(child)=value.get(key){if let Some(id)=find_302_task_id(child){return Some(id);}}}None
}
fn normalize_opensource(value:Value)->Result<Value> {
    let value=unwrap_payload(value);
    if let Some(text)=value.as_str(){let text=text.trim();if text.starts_with("https://")||text.starts_with("http://"){return Ok(json!({"state":"done","full_zip_url":text}));}if is_markdown(text){return Ok(json!({"state":"done","markdown":text}));}let state=text.to_lowercase();if (state.len()==5&&state.starts_with('a')&&state[1..].bytes().all(|c|c.is_ascii_digit()))||(state.len()==6&&state.starts_with('-')&&state[1..].bytes().all(|c|c.is_ascii_digit())){return Ok(json!({"state":"failed"}));}return Ok(json!({"state":match state.as_str(){"failed"|"failure"|"error"|"cancelled"|"canceled"=>"failed",_=>"pending"}}));}
    let state=nested_text(&value,&["status","state","task_status","taskState"]).unwrap_or_default().to_lowercase().replace(['-',' '],"_");
    if ["failed","failure","error","cancelled","canceled"].contains(&state.as_str()){return Ok(json!({"state":"failed"}));}
    if ["created","pending","queued","queueing","running","processing","converting","in_progress"].contains(&state.as_str()){return Ok(json!({"state":"pending"}));}
    if let Some(url)=nested_text(&value,&["full_zip_url","zip_url","download_url","result_url","markdown_url","md_url","file_url"]){safe_url(&url)?;return Ok(json!({"state":"done","full_zip_url":url}));}
    if let Some(md)=nested_text(&value,&["markdown","md_content","markdown_content","content"]){if is_markdown(&md){return Ok(json!({"state":"done","markdown":md}));}}
    if ["done","success","succeeded","completed","finished"].contains(&state.as_str()) {if let Some(url)=nested_text(&value,&["url"]){safe_url(&url)?;return Ok(json!({"state":"done","full_zip_url":url}));}bail!("MinerU 任务已完成，但未返回正文或结果地址");}
    for key in ["data","result","task"] {if let Some(v)=value.get(key){return normalize_opensource(v.clone());}}
    Ok(json!({"state":"pending"}))
}
async fn finish_302(client:&Client,result:&Value,part:&Part,require_pages:bool,limit:u64,parent:Option<&Path>,figures:Option<&Arc<crate::figures::FigureCollector>>)->Result<String> {
    if let Some(md)=result.get("markdown").and_then(Value::as_str){ensure!(!require_pages,"MinerU 分段结果缺少页码映射，尝试本地解析");ensure!(md.len() as u64<=limit,"MinerU 正文超过配置上限");return Ok(md.into());}
    let response=client.get(safe_url(field(result,"full_zip_url")?)?).send().await?;
    let content=bytes(response,ZIP_LIMIT).await?;
    if content.starts_with(b"PK\x03\x04"){return archive_content_with_assets(content,part.start,part.end,require_pages,limit,parent,figures);}
    let payload=unwrap_payload(serde_json::from_slice(&content).unwrap_or_else(|_|json!(String::from_utf8_lossy(&content))));
    let result=normalize_opensource(payload)?;
    if let Some(md)=result.get("markdown").and_then(Value::as_str){ensure!(!require_pages,"MinerU 分段结果缺少页码映射，尝试本地解析");ensure!(md.len() as u64<=limit,"MinerU 正文超过配置上限");return Ok(md.into());}
    bail!("MinerU 下载结果不是有效的 Markdown 或 ZIP")
}

/// This is a reachability/authentication probe, not a document conversion.
pub async fn test_connection(config: &MineruConfig, key: &str, proxy: &ModelProxy) -> Result<String> {
    if config.provider == MineruProvider::Local {
        config.validate().map_err(anyhow::Error::msg)?;
        let command = local_command(config)?;
        let config = config.clone();
        let version = tokio::task::spawn_blocking(move || -> Result<String> {
            let version = local_version(&command)?;
            // Validate command generation as well so choosing `mineru` instead of
            // `mineru-kit` for MinerU 4 fails during connection testing.
            validate_flavor_with_version(&command, &config, &version)?;
            Ok(version)
        })
        .await
        .context("本地 MinerU 检测失败")??;
        return Ok(format!("本地 MinerU 可用：{version}"));
    }
    test_connection_at(config, key, config.base_url(), proxy).await
}
async fn test_connection_at(config: &MineruConfig, key: &str, base: &str, proxy: &ModelProxy) -> Result<String> {
    config.validate().map_err(anyhow::Error::msg)?;
    validate_base_url(base)?;
    ensure!(!key.trim().is_empty(), "请填写 MinerU API Key");
    let result = async {
        let response = client(config.request_timeout_secs.min(15), proxy)?
            .get(endpoint(
                base,
                &if config.provider==MineruProvider::Ai302 {"302/v2/mineru/task".into()} else {task_path(config.provider,"sag-connection-check-no-task")},
            ))
            .bearer_auth(key.trim())
            .send()
            .await?;
        match response.status().as_u16() {

            401 => bail!("MinerU 鉴权未通过（HTTP 401）。请确认密钥属于当前服务商，且未过期或被撤销"),
            403 => bail!("MinerU 拒绝访问（HTTP 403）。请检查当前密钥的接口权限、IP 白名单或服务商访问限制；这不一定是密钥错误"),
            _ => {}
        }
        if config.provider==MineruProvider::Ai302 && matches!(response.status().as_u16(),400|422) {return Ok("MinerU 接口可达；未提交解析任务，尚未验证实际解析权限".into());}
        if response.status().as_u16() == 404 {
            return Ok("服务可达；测试任务不存在，尚未确认密钥有效，未上传文件".into());
        }
        let data: Value = serde_json::from_slice(&bytes(response, MIB).await?)
            .map_err(|_| anyhow::anyhow!("MinerU 测试响应无效"))?;
        match data["code"].as_i64() {
            Some(200) if config.provider == MineruProvider::Ai302 => Ok("服务可达；尚未确认实际解析权限，未上传文件".into()),
            Some(-60012) | Some(0) => Ok("服务可达；尚未确认实际解析权限，未上传文件".into()),
            _ => bail!("MinerU 测试被拒绝，请检查密钥、额度和服务状态"),
        }
    }
    .await;
    result.map_err(sanitized)
}

// Admission is separate from local Docling's memory budget.
static ACTIVE: LazyLock<(Mutex<HashMap<MineruProvider, usize>>, Condvar)> =
    LazyLock::new(|| (Mutex::new(HashMap::new()), Condvar::new()));
struct Admission(MineruProvider);
impl Drop for Admission {
    fn drop(&mut self) {
        let mut counts = ACTIVE.0.lock().unwrap();
        *counts.entry(self.0).or_default() -= 1;
        ACTIVE.1.notify_all();
    }
}
fn admission(config: &MineruConfig, cancel: &impl Fn() -> bool) -> Result<Admission> {
    let mut counts = ACTIVE.0.lock().unwrap();
    loop {
        ensure!(!cancel(), "已停止 MinerU 转换，未发布输出");
        if *counts.entry(config.provider).or_default() < config.concurrency {
            *counts.entry(config.provider).or_default() += 1;
            return Ok(Admission(config.provider));
        }
        counts = ACTIVE
            .1
            .wait_timeout(counts, Duration::from_millis(50))
            .unwrap()
            .0;
    }
}

// A resumed task journal must have only one submitter, even when two index jobs
// reach the same source simultaneously. The service owns one process per user.
static TASK_LOCKS: LazyLock<(Mutex<HashSet<PathBuf>>, Condvar)> =
    LazyLock::new(|| (Mutex::new(HashSet::new()), Condvar::new()));
pub(crate) struct TaskLock(PathBuf);
impl Drop for TaskLock {
    fn drop(&mut self) {
        TASK_LOCKS.0.lock().unwrap().remove(&self.0);
        TASK_LOCKS.1.notify_all();
    }
}
fn task_lock(path: &Path, cancel: &impl Fn() -> bool) -> Result<TaskLock> {
    task_lock_with_wait(path, cancel, || ())
}

pub(crate) fn task_lock_with_wait<W>(path: &Path, cancel: &impl Fn() -> bool, on_wait: impl FnOnce() -> W) -> Result<TaskLock> {
    let mut notify = Some(on_wait);
    let mut _waiting = None;
    let mut active = TASK_LOCKS.0.lock().unwrap();
    loop {
        ensure!(!cancel(), "已停止等待 MinerU 任务，未发布输出");
        if active.insert(path.to_path_buf()) {
            return Ok(TaskLock(path.to_path_buf()));
        }
        if let Some(notify) = notify.take() {
            drop(active);
            _waiting = Some(notify());
            active = TASK_LOCKS.0.lock().unwrap();
            continue;
        }
        active = TASK_LOCKS
            .1
            .wait_timeout(active, Duration::from_millis(50))
            .unwrap()
            .0;
    }
}

#[derive(Debug)]
pub(crate) struct Part {
    pub(crate) bytes: Vec<u8>,
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) name: String,
}
#[cfg(test)]
fn prepare(source: &Path, limit: u64, cancel: &impl Fn() -> bool) -> Result<Vec<Part>> {
    prepare_with_runtime(source, limit, &RuntimeSettings::default(), cancel)
}
fn prepare_with_runtime(
    source: &Path,
    limit: u64,
    runtime: &RuntimeSettings,
    cancel: &impl Fn() -> bool,
) -> Result<Vec<Part>> {
    prepare_with_page_limit(source, limit, PAGE_LIMIT, runtime, cancel)
}
pub(crate) fn prepare_pdf_segments(
    source: &Path,
    limit: u64,
    runtime: &RuntimeSettings,
    cancel: &impl Fn() -> bool,
) -> Result<Vec<Part>> {
    prepare_with_page_limit(source, limit, PDF_SEGMENT_PAGES, runtime, cancel)
}
pub(crate) fn splitter_path() -> PathBuf {
    std::env::var_os("SAG_QPDF").map(PathBuf::from).unwrap_or_else(|| {
        #[cfg(test)]
        { return Path::new(env!("CARGO_MANIFEST_DIR")).join("../src-tauri/bin/qpdf/bin").join(if cfg!(windows) { "qpdf.exe" } else { "qpdf" }); }
        #[cfg(not(test))]
        std::env::current_exe().unwrap_or_default().parent().unwrap_or(Path::new(".")).join("qpdf/bin").join(if cfg!(windows) { "qpdf.exe" } else { "qpdf" })
    })
}

fn prepare_with_page_limit(
    source: &Path,
    limit: u64,
    page_limit: u32,
    runtime: &RuntimeSettings,
    cancel: &impl Fn() -> bool,
) -> Result<Vec<Part>> {
    let input_limit = runtime.conversion_input_mib as u64 * MIB;
    ensure!(!cancel(), "已停止 MinerU 转换，未发布输出");
    ensure!(supports(source), "MinerU 不支持此文件格式");
    ensure!(
        std::fs::metadata(source)?.len() <= input_limit,
        "文档超过配置的转换输入大小限制"
    );
    let mut content = Vec::new();
    std::fs::File::open(source)?
        .take(input_limit + 1)
        .read_to_end(&mut content)?;
    ensure!(
        !content.is_empty() && content.len() as u64 <= input_limit,
        "文档为空或超过转换输入限制"
    );
    let name = source
        .file_name()
        .context("缺少文件名")?
        .to_string_lossy()
        .into_owned();
    if !source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    {
        ensure!(
            content.len() as u64 <= limit,
            "文件超过所选 MinerU 服务商的上传大小限制"
        );
        return Ok(vec![Part {
            bytes: content,
            start: 0,
            end: 0,
            name,
        }]);
    }
    let document =
        lopdf::Document::load_mem(&content).context("无法读取 PDF 页码，尝试下一解析器")?;
    let count = u32::try_from(document.get_pages().len()).context("PDF 页数超过支持范围")?;
    ensure!(count > 0, "PDF 中没有可解析页面");
    if count as usize > runtime.max_document_pages {
        return Err(crate::process_supervisor::Failure::new(
            crate::process_supervisor::FailureKind::Memory,
            "文档页数超过配置上限",
        ).into());
    }
    ensure!(!cancel(), "已停止 MinerU 转换，未发布输出");
    if count <= page_limit && content.len() as u64 <= limit {
        return Ok(vec![Part {
            bytes: content,
            start: 1,
            end: count,
            name,
        }]);
    }
    let mut ranges = std::collections::VecDeque::new();
    let mut start = 1;
    while start <= count {
        let end = (start + page_limit - 1).min(count);
        ranges.push_back((start, end));
        start = end + 1;
    }
    let qpdf = splitter_path();
    ensure!(qpdf.is_file(), "缺少 QPDF 拆页程序，请重新安装完整安装包");
    let temporary = tempfile::tempdir()?;
    // QPDF's Windows path parser does not accept verbatim (\\?\) paths.
    // Use a short local snapshot, also keeping all segments on the same bytes
    // if the original file changes while preparation is running.
    let qpdf_source = temporary.path().join("input.pdf");
    std::fs::write(&qpdf_source, &content)?;
    let split_started = std::time::Instant::now();
    let mut parts = Vec::new();
    let mut prepared_bytes = 0u64;
    while let Some((start, end)) = ranges.pop_front() {
        ensure!(!cancel(), "已停止 MinerU 转换，未发布输出");
        let destination = temporary.path().join(format!("pages-{start}-{end}.pdf"));
        let remaining = Duration::from_secs(120).saturating_sub(split_started.elapsed());
        ensure!(!remaining.is_zero(), "QPDF 拆页超时");
        let mut command = std::process::Command::new(&qpdf);
        command.arg("--warning-exit-0").arg("--deterministic-id").arg("--empty").arg("--pages").arg(&qpdf_source)
            .arg(format!("{start}-{end}")).arg("--").arg(&destination);
        crate::process_supervisor::run(&mut command,
            crate::process_supervisor::Limits { timeout: remaining, memory_bytes: None },
            cancel, |_| {}).context("QPDF 拆页失败")?;
        let bytes = std::fs::read(&destination)?;
        if bytes.len() as u64 > limit {
            ensure!(start < end, "PDF 单页超过所选 MinerU 服务商上传限制");
            let middle = start + (end - start) / 2;
            ranges.push_front((middle + 1, end));
            ranges.push_front((start, middle));
            continue;
        }
        ensure!(!cancel(), "已停止 MinerU 转换，未发布输出");
        prepared_bytes += bytes.len() as u64;
        if prepared_bytes > input_limit {
            return Err(crate::process_supervisor::Failure::new(
                crate::process_supervisor::FailureKind::Memory,
                "PDF 分段准备超过配置的转换输入大小限制",
            ).into());
        }
        parts.push(Part {
            bytes,
            start,
            end,
            name: format!("pages-{start}-{end}.pdf"),
        });
    }
    Ok(parts)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Task {
    id: Option<String>,
    upload: Option<String>,
    uploaded: bool,
    submitted_at: u64,
    #[serde(default,skip_serializing_if="Option::is_none")]
    result: Option<Value>,
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn write_task(path: &Path, task: &Task) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().context("任务记录路径无效")?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(&serde_json::to_vec(task)?)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}
fn journal(output: &Path, part: &Part, config: &MineruConfig, key: &str) -> Result<PathBuf> {
    let dir = output
        .parent()
        .context("输出路径缺少父目录")?
        .join(".sag-mineru-tasks");
    if let Ok(meta) = dir.symlink_metadata() {
        ensure!(
            !meta.file_type().is_symlink(),
            "MinerU 任务目录不能为符号链接"
        );
    }
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    }
    let mut hash = Sha256::new();
    hash.update(config.content_identity());
    hash.update(key);
    hash.update(&part.bytes);
    Ok(dir.join(format!("{:x}.json", hash.finalize())))
}
fn read_task(path: &Path) -> Result<Option<Task>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(
            serde_json::from_slice(&bytes).context("MinerU 任务记录无效")?,
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn inline_images(text: &str) -> String {
    // Only for checking whether OCR returned usable text; output keeps images.
    static IMAGES: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"!\[([^\]]*)\]\([^\n]*?\)|(?is:<img\b[^>]*>)").unwrap()
    });
    IMAGES
        .replace_all(text, |captures: &regex::Captures| {
            format!(
                "[图片：{}]",
                captures.get(1).map_or("", |value| value.as_str())
            )
        })
        .into_owned()
}
fn effective_markdown(text: &str) -> Result<String> {
    let output = inline_images(text);
    // Ignore only presentation when deciding whether OCR produced usable text.
    // Keep the original Markdown, formulas and table bodies in the actual result.
    static MARKUP: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?s:<!--.*?-->|<[^>]*>)|\[图片：\s*\]|(?i:&nbsp;|&#160;|&#x0*a0;)")
            .unwrap()
    });
    let content = MARKUP.replace_all(&output, "");
    ensure!(
        content.chars().any(char::is_alphanumeric),
        "MinerU 未提取到有效正文，尝试下一解析器"
    );
    Ok(text.to_owned())
}

#[cfg(test)]
fn archive_content(archive: Vec<u8>, start: u32, end: u32, require_pages: bool) -> Result<String> {
    archive_content_with_limit(
        archive,
        start,
        end,
        require_pages,
        RuntimeSettings::default().conversion_output_mib as u64 * MIB,
        None,
    )
}
#[cfg(test)]
fn archive_content_with_limit(
    archive: Vec<u8>,
    start: u32,
    end: u32,
    require_pages: bool,
    output_limit: u64,
    figures: Option<&Arc<crate::figures::FigureCollector>>,
) -> Result<String> {
    archive_content_with_assets(archive, start, end, require_pages, output_limit, None, figures)
}

/// Strips the delimiters a hosted MinerU equation may already carry.
fn equation_body(text: &str) -> String {
    let mut source = text.trim();
    for (open, close) in [("$$", "$$"), ("\\[", "\\]"), ("\\(", "\\)"), ("$", "$")] {
        if source.len() > open.len() + close.len()
            && source.starts_with(open)
            && source.ends_with(close)
        {
            source = source[open.len()..source.len() - close.len()].trim();
            break;
        }
    }
    source.to_owned()
}

#[cfg(test)]
pub(crate) fn replay_archive_with_assets(archive: Vec<u8>, start: u32, end: u32, limit: u64, parent: &Path) -> Result<String> {
    archive_content_with_assets(archive, start, end, true, limit, Some(parent), None)
}

/// Registers a referenced archive image with its caption and page, then returns
/// the marker to place after the image.
fn figure_marker(
    figures: Option<&Arc<crate::figures::FigureCollector>>,
    ids: &mut HashMap<String, String>,
    images: &HashMap<String, Vec<u8>>,
    requested: &str,
    caption: &str,
    page: u32,
) -> Option<String> {
    let collector = figures?;
    let requested = requested.trim().trim_start_matches("./").replace('\\', "/");
    let name = images
        .keys()
        .find(|name| {
            **name == requested
                || name.ends_with(&format!("/{requested}"))
                || requested.ends_with(&format!("/{name}"))
        })?
        .clone();
    let bytes = images.get(&name)?;
    let extension = Path::new(&name).extension().and_then(|value| value.to_str()).unwrap_or("");
    let id = collector
        .add_bytes(bytes, extension, caption, (page > 0).then_some(page))
        .ok()??;
    ids.insert(name, id.clone());
    Some(id)
}

// Immutable result packages survive the staged Markdown renames performed by
// conversion and Store. Failed/replaced conversions cannot break older readers.
fn archive_content_with_assets(
    archive: Vec<u8>, start: u32, end: u32, require_pages: bool,
    output_limit: u64, parent: Option<&Path>,
    figures: Option<&Arc<crate::figures::FigureCollector>>,
) -> Result<String> {
    let digest = format!("{:x}", Sha256::digest(&archive));
    let package = format!(".sag-mineru-assets/{digest}");
    let staging = parent.map(tempfile::tempdir_in).transpose()?;
    let mut image_paths = Vec::new();
    // Zip path -> figure id, so the final Markdown can point at the picture.
    let mut figure_ids: HashMap<String, String> = HashMap::new();
    // Kept until the page map supplies a caption and page number.
    let mut figure_images: HashMap<String, Vec<u8>> = HashMap::new();
    let mut full_path = PathBuf::from("full.md");
    let mut total = 0u64;
    let mut zip =
        zip::ZipArchive::new(std::io::Cursor::new(archive)).context("MinerU 结果不是有效 ZIP")?;
    let mut full = None;
    let mut content_list = None;
    for i in 0..zip.len() {
        let entry = zip.by_index(i)?;
        let Some(path) = entry.enclosed_name() else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let image = path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext|
            ["png", "jpg", "jpeg", "gif", "webp", "svg"].contains(&ext.to_ascii_lowercase().as_str()));
        if image {
            total = total.checked_add(entry.size()).context("MinerU 图片大小无效")?;
            ensure!(entry.size() <= 20 * MIB && total <= ZIP_LIMIT, "MinerU 图片超过大小限制");
            let mut bytes = Vec::new();
            if staging.is_some() || figures.is_some() {
                entry.take(20 * MIB + 1).read_to_end(&mut bytes)?;
                ensure!(bytes.len() as u64 <= 20 * MIB, "MinerU 图片超过大小限制");
                if let Some(dir) = &staging {
                    let target = dir.path().join(&path);
                    std::fs::create_dir_all(target.parent().context("图片路径无效")?)?;
                    std::fs::write(target, &bytes)?;
                }
                if figures.is_some() {
                    let key = path.to_string_lossy().replace('\\', "/");
                    figure_images.insert(key, bytes);
                }
            }
            image_paths.push(path);
            continue;
        }
        if name != "full.md" && name != "markdown.md" && !name.ends_with("_content_list.json") {
            continue;
        }
        ensure!(entry.size() <= output_limit, "MinerU 正文超过大小限制");
        let mut text = String::new();
        entry.take(output_limit + 1).read_to_string(&mut text)?;
        ensure!(text.len() as u64 <= output_limit, "MinerU 正文超过大小限制");
        if let Some(dir) = &staging {
            let target = dir.path().join(&path);
            std::fs::create_dir_all(target.parent().context("结果路径无效")?)?;
            std::fs::write(target, &text)?;
        }
        if name == "full.md" || name == "markdown.md" {
            full_path = path;
            full = Some(text);
        } else {
            content_list = Some(text);
        }
    }
    let publish = |text: String, figure_ids: &mut HashMap<String, String>, inline_markers: bool| -> Result<String> {
        let Some(parent) = parent else { return Ok(text); };
        let mut by_source: HashMap<String, (String, String)> = HashMap::with_capacity(image_paths.len());
        let full_dir = full_path.parent().unwrap_or(Path::new(""));
        for path in &image_paths {
            let zip_key = path.to_string_lossy().replace('\\', "/");
            let relative = path.strip_prefix(full_dir).unwrap_or(path);
            let source = relative.to_string_lossy().replace('\\', "/");
            let target = format!("{package}/{zip_key}");
            by_source.insert(source, (zip_key, target));
        }
        let mut register_inline = |zip_key: &str| -> Option<String> {
            if !inline_markers {
                return None;
            }
            if let Some(id) = figure_ids.get(zip_key) {
                return Some(id.clone());
            }
            let collector = figures?;
            let bytes = figure_images.get(zip_key)?;
            let extension = Path::new(zip_key).extension().and_then(|value| value.to_str()).unwrap_or("");
            let id = collector.add_bytes(bytes, extension, "", None).ok()??;
            figure_ids.insert(zip_key.to_owned(), id.clone());
            Some(id)
        };
        static DESTINATIONS: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(
            r#"!\[(?:\\.|\[[^\]\n]*\]|[^\]\\\n])*\]\(\s*(?:<([^<>\r\n]*)>|([^\s<>]+?))(?:\s+['"][^\n]*?['"])?\s*\)|(?i:<img\b[^>]*?\bsrc\s*=\s*["']([^"']*)["'][^>]*>)"#
        ).unwrap());
        static DEFINITIONS: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(
            r#"(?m)^(\s*\[[^\]\n]+\]:\s*)(?:<([^<>\r\n]*)>|([^\s<>]+))([^\r\n]*)"#
        ).unwrap());
        let text = DESTINATIONS.replace_all(&text, |captures: &regex::Captures| {
            let whole = captures.get(0).unwrap();
            let destination = captures.get(1).or_else(|| captures.get(2)).or_else(|| captures.get(3)).unwrap();
            let key = destination.as_str().trim_start_matches("./");
            let Some((zip_key, target)) = by_source.get(key) else {
                return whole.as_str().to_owned();
            };
            let start = destination.start() - whole.start();
            let end = destination.end() - whole.start();
            let replaced = format!("{}{}{}", &whole.as_str()[..start], target, &whole.as_str()[end..]);
            match register_inline(zip_key) {
                Some(id) => format!("{replaced}<!--sag-figure:{id}-->"),
                None => replaced,
            }
        }).into_owned();
        let text = DEFINITIONS.replace_all(&text, |captures: &regex::Captures| {
            let whole = captures.get(0).unwrap();
            let prefix = captures.get(1).unwrap().as_str();
            let angle = captures.get(2);
            let destination = angle.or_else(|| captures.get(3)).unwrap().as_str();
            let tail = captures.get(4).map_or("", |m| m.as_str());
            let key = destination.trim_start_matches("./");
            let Some((zip_key, target)) = by_source.get(key) else {
                return whole.as_str().to_owned();
            };
            let formatted = if angle.is_some() { format!("<{target}>") } else { target.clone() };
            match register_inline(zip_key) {
                Some(id) => format!("{prefix}{formatted}{tail}<!--sag-figure:{id}-->"),
                None => format!("{prefix}{formatted}{tail}"),
            }
        }).into_owned();
        // Build the destination with separate components so Windows verbatim
        // (`\\?\`) parent paths never contain a forward slash.
        let destination = parent.join(".sag-mineru-assets").join(&digest);
        std::fs::create_dir_all(destination.parent().context("资源路径无效")?)?;
        if !destination.exists() {
            if let Err(error) = std::fs::rename(staging.as_ref().unwrap().path(), &destination) {
                if !destination.is_dir() { return Err(error.into()); }
            }
        }
        Ok(text)
    };
    // Full Markdown preserves every supported construct for ordinary files.
    if !require_pages {
        let full = full.context("MinerU 结果中缺少 full.md 或 markdown.md")?;
        ensure!(!full.trim().is_empty(), "MinerU 未返回有效正文");
        return publish(effective_markdown(&full)?, &mut figure_ids, true);
    }
    if let Some(list) = content_list {
        let list: Value = serde_json::from_str(&list).context("MinerU 页码映射无效")?;
        let rows = list.as_array().context("MinerU 页码映射无效")?;
        let mut output = String::new();
        let mut previous = None;
        let mut body_bytes = 0;
        for row in rows {
            let page = u32::try_from(
                row["page_idx"]
                    .as_u64()
                    .context("MinerU 页码映射缺少页号")?,
            )
            .context("MinerU 页码映射无效")?;
            let original = start
                .max(1)
                .checked_add(page)
                .context("MinerU 页码映射无效")?;
            ensure!(end == 0 || original <= end, "MinerU 页码映射超出原文件范围");
            let strings = |name: &str| -> Result<String> {
                match row.get(name) {
                    None | Some(Value::Null) => Ok(String::new()),
                    Some(Value::String(text)) => Ok(text.clone()),
                    Some(Value::Array(items)) => items
                        .iter()
                        .map(|item| {
                            item.as_str()
                                .map(str::to_owned)
                                .context("MinerU 结构化正文格式无效")
                        })
                        .collect::<Result<Vec<_>>>()
                        .map(|items| items.join("\n\n")),
                    _ => bail!("MinerU 结构化正文格式无效"),
                }
            };
            // MinerU names the same value differently across versions, so take the
            // first populated field and ignore a block that carries nothing usable.
            // A version may also nest the text in an object instead of a plain string.
            let text_of = |name: &str| -> String {
                fn leaf(value: &Value) -> &str {
                    match value {
                        Value::String(text) => text,
                        _ => value
                            .get("text")
                            .or_else(|| value.get("content"))
                            .and_then(Value::as_str)
                            .unwrap_or_default(),
                    }
                }
                match row.get(name) {
                    Some(Value::String(text)) => text.clone(),
                    Some(Value::Array(items)) => items
                        .iter()
                        .map(leaf)
                        .filter(|text| !text.trim().is_empty())
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                    _ => String::new(),
                }
            };
            let first = |names: &[&str]| {
                names
                    .iter()
                    .map(|name| text_of(name))
                    .find(|value| !value.trim().is_empty())
                    .unwrap_or_default()
            };
            let kind = row["type"].as_str().unwrap_or("");
            let mut body = String::new();
            match kind {
                // Running headers, folios and footers repeat on every page and only
                // add retrieval noise; full.md leaves them out for single-part files.
                "header" | "footer" | "page_number" => continue,
                "image" => {
                    let caption = strings("image_caption")?;
                    if let Some(path) = row["img_path"].as_str() {
                        body.push_str(&format!("![]({path})"));
                        if let Some(id) = figure_marker(figures, &mut figure_ids, &figure_images, path, &caption, original) {
                            body.push_str(&format!("<!--sag-figure:{id}-->"));
                        }
                        body.push_str("\n\n");
                    }
                    body.push_str(&caption);
                    body.push_str("\n\n");
                    body.push_str(&strings("image_footnote")?);
                }
                "chart" => {
                    // An empty placeholder carries no information but still earns a
                    // page anchor, so emit the label only when there is a description.
                    let caption = first(&["chart_caption", "content", "text"]);
                    if !caption.trim().is_empty() {
                        body.push_str(&format!("[图片：{caption}]"));
                    }
                    if let Some(path) = row["img_path"].as_str() {
                        if let Some(id) = figure_marker(figures, &mut figure_ids, &figure_images, path, &caption, original) {
                            body.push_str(&format!("<!--sag-figure:{id}-->"));
                        }
                    }
                    body.push_str(&first(&["chart_footnote"]));
                }
                "table" => {
                    body.push_str(&strings("table_caption")?);
                    body.push_str("\n\n");
                    let table = strings("table_body")?;
                    if !table.trim().is_empty() {
                        body.push_str(&table);
                    } else if let Some(image) = row["img_path"].as_str().filter(|path| !path.trim().is_empty()) {
                        // Some VLM tables are returned as images, not HTML. Keep
                        // that image with captions/footnotes instead of rerunning
                        // the whole PDF segment through local OCR.
                        let present = image_paths.iter().any(|path| {
                            let relative = path.strip_prefix(full_path.parent().unwrap_or(Path::new(""))).unwrap_or(path);
                            relative.to_string_lossy().replace('\\', "/") == image.trim_start_matches("./")
                        });
                        ensure!(present && !image.contains(['<', '>', '\r', '\n']),
                            "MinerU 分段第 {original} 页表格图片缺失或路径无效，尝试下一解析器");
                        body.push_str(&format!("![](<{image}>)"));
                        if let Some(id) = figure_marker(figures, &mut figure_ids, &figure_images, image, "", original) {
                            body.push_str(&format!("<!--sag-figure:{id}-->"));
                        }
                    } else if body.trim().is_empty() && strings("table_footnote")?.trim().is_empty() {
                        // Empty layout placeholders carry no content or page evidence.
                        continue;
                    } else {
                        bail!("MinerU 分段第 {original} 页表格缺少正文，尝试下一解析器");
                    }
                    body.push_str("\n\n");
                    body.push_str(&strings("table_footnote")?);
                }
                "list" => {
                    for item in strings("list_items")?.split("\n\n") {
                        body.push_str("- ");
                        body.push_str(item);
                        body.push('\n');
                    }
                }
                "equation" | "interline_equation" => {
                    // Hosted MinerU returns the formula in `text` (older payloads
                    // carry `latex`) and usually wraps it in `$$…$$` already.
                    // Strip one wrapper so the merged Markdown holds exactly one
                    // block pair; nesting `$$` makes KaTeX fail on the whole line.
                    let text = first(&["latex", "text"]);
                    let text = equation_body(&text);
                    ensure!(!text.is_empty(), "MinerU 分段第 {original} 页公式缺少正文，尝试下一解析器");
                    body.push_str("$$\n");
                    body.push_str(&text);
                    body.push_str("\n$$");
                }
                "text" => {
                    if let Some(level) = row["text_level"].as_u64() {
                        body.push_str(&"#".repeat(level.clamp(1, 6) as usize));
                        body.push(' ');
                    }
                    body.push_str(&strings("text")?);
                }
                "code" => {
                    let caption = first(&["code_caption"]);
                    if !caption.trim().is_empty() {
                        body.push_str(&caption);
                        body.push_str("\n\n");
                    }
                    let code = first(&["code_body", "text"]);
                    ensure!(
                        !code.trim().is_empty(),
                        "MinerU 分段第 {original} 页代码块缺少正文，尝试下一解析器"
                    );
                    // Outrun any backtick run inside the code so the fence cannot close early.
                    let fence = "`".repeat(
                        code.split(|value| value != '`')
                            .map(str::len)
                            .max()
                            .unwrap_or(0)
                            .max(2)
                            + 1,
                    );
                    // Keep the language label instead of dropping names such as
                    // "objective c" or "c++ (17)": sanitise rather than discard.
                    let language = first(&["guess_lang", "code_language"]);
                    let language = language
                        .trim()
                        .chars()
                        .take(24)
                        .map(|value| {
                            if value.is_ascii_whitespace() {
                                '-'
                            } else if value.is_ascii_alphanumeric() || "+-_.#".contains(value) {
                                value
                            } else {
                                '\0'
                            }
                        })
                        .filter(|value| *value != '\0')
                        .collect::<String>();
                    let language = language.trim_matches('-');
                    body.push_str(&fence);
                    body.push_str(language);
                    body.push('\n');
                    body.push_str(code.trim_end_matches(['\n', '\r']));
                    body.push('\n');
                    body.push_str(&fence);
                    body.push('\n');
                    body.push_str(&first(&["code_footnote"]));
                }
                other => {
                    // Unknown named types keep their text; only a block with nothing
                    // readable at all fails, and the message names it for diagnosis.
                    let body_key = format!("{other}_body");
                    let text_key = format!("{other}_text");
                    let text = first(&["text", "content", "body", &body_key, &text_key]);
                    let invalid = format!("\"{}\"", other.chars().take(32).collect::<String>());
                    ensure!(
                        !text.trim().is_empty(),
                        "MinerU 分段第 {original} 页包含不支持的类型 {invalid}，尝试下一解析器"
                    );
                    body.push_str(&text);
                }
            }
            if body.trim().is_empty() {
                continue;
            }
            body_bytes += body.trim().len();
            if previous != Some(original) {
                output.push_str(&format!(
                    "\n\n<a id=\"page-{original}\"></a>\n<!-- source-page:{original} -->\n\n"
                ));
                previous = Some(original);
            }
            output.push_str(&body);
            output.push_str("\n\n");
        }
        ensure!(body_bytes > 0, "MinerU 未返回有效正文");
        return publish(effective_markdown(&output)?, &mut figure_ids, false);
    }
    bail!("MinerU 分段结果缺少页码映射，尝试下一解析器")
}
#[cfg(test)]
fn markdown(archive: Vec<u8>) -> Result<String> {
    archive_content(archive, 0, 0, false)
}

#[cfg(test)]
async fn parse_part(
    client: &Client,
    base: &str,
    part: &Part,
    path: &Path,
    config: &MineruConfig,
    key: &str,
    require_pages: bool,
    progress: &impl Fn(&str),
) -> Result<String> {
    parse_part_with_limit(
        client,
        base,
        part,
        path,
        config,
        key,
        require_pages,
        progress,
        RuntimeSettings::default().conversion_output_mib as u64 * MIB,
        None,
        None,
    )
    .await
}
async fn parse_part_with_limit(
    client: &Client,
    base: &str,
    part: &Part,
    path: &Path,
    config: &MineruConfig,
    key: &str,
    require_pages: bool,
    progress: &impl Fn(&str),
    output_limit: u64,
    pause_submissions: Option<&std::sync::atomic::AtomicBool>,
    figures: Option<&Arc<crate::figures::FigureCollector>>,
) -> Result<String> {
    // Also runs when the async operation is dropped by cancellation or timeout.
    // A retained, nonterminal journal must be queried before another submission.
    struct RemoteState<'a> {
        path: &'a Path,
        paused: Option<&'a std::sync::atomic::AtomicBool>,
        terminal: bool,
    }
    impl Drop for RemoteState<'_> {
        fn drop(&mut self) {
            if !self.terminal && self.path.exists() {
                if let Some(paused) = self.paused {
                    paused.store(true, std::sync::atomic::Ordering::Release);
                }
            }
        }
    }
    let mut remote = RemoteState { path, paused: pause_submissions, terminal: false };
    let mut task = match read_task(path)? {
        Some(task) => {
            ensure!(
                task.id.is_some() || task.result.is_some(),
                "MinerU 上次提交未返回任务编号，无法续查；已保留记录以避免重复提交，请使用本地解析或联系服务商确认任务"
            );
            task
        }
        None => {
            ensure!(!pause_submissions.is_some_and(|paused| paused.load(std::sync::atomic::Ordering::Acquire)),
                "当前文档有未确认的云任务，暂停新提交并尝试本地解析");
            progress("uploading");
            let mut task = Task {
                result: None,
                id: None,
                upload: None,
                uploaded: false,
                submitted_at: now(),
            };
            // Persist before a non-idempotent request: a lost response must not trigger another paid task.
            write_task(path, &task)?;
            let options = json!({"model_version":config.model_version,"is_ocr":config.ocr,"enable_table":config.table,"enable_formula":config.formula});
            if config.provider != MineruProvider::Official {
                let form = reqwest::multipart::Form::new().part(
                    "file",
                    reqwest::multipart::Part::bytes(part.bytes.clone())
                        .file_name(part.name.clone()).mime_str("application/pdf")?,
                );
                let uploaded = submission_json(
                    client
                        .post(endpoint(base, "302/upload-file"))
                        .bearer_auth(key)
                        .multipart(form)
                        .send()
                        .await?,
                    200,
                    path,
                )
                .await?;
                let file_url = uploaded.as_str().context("MinerU 上传结果缺少文件地址")?;
                safe_url(file_url)?;
                let body=json!({"pdf_url":file_url,"version":config.version,"parse_method":config.parse_method});
                let response=client.post(endpoint(base,"302/v2/mineru/task")).bearer_auth(key.trim()).json(&body).send().await?;
                if response.status().is_client_error(){let _=std::fs::remove_file(path);}
                let created=opensource_json(response,output_limit).await?;
                if let Some(id)=find_302_task_id(&created) {task.id=Some(task_id(&json!({"task_id":id}),"task_id")?);} else {
                    let direct=normalize_opensource(created)?;
                    if direct["state"]=="failed" {let _=std::fs::remove_file(path);bail!("302.AI 拒绝解析请求，请检查密钥权限、额度或文件参数");}
                    ensure!(direct["state"]=="done","MinerU 创建任务未返回任务编号或解析结果");task.result=Some(direct);
                }
                task.uploaded = true;
            } else {
                let mut body = options;
                body["files"] = json!([{"name":part.name,"is_ocr":config.ocr}]);
                let created = submission_json(
                    client
                        .post(endpoint(base, "file-urls/batch"))
                        .bearer_auth(key)
                        .json(&body)
                        .send()
                        .await?,
                    0,
                    path,
                )
                .await?;
                task.id = Some(task_id(&created, "batch_id")?);
                task.upload = Some(
                    created["file_urls"][0]
                        .as_str()
                        .context("MinerU 响应缺少上传地址")?
                        .into(),
                );
            }
            write_task(path, &task)?;
            task
        }
    };
    if !task.uploaded {
        progress("uploading");
        let upload = task.upload.as_deref().context("MinerU 任务缺少上传地址")?;
        ensure!(
            now().saturating_sub(task.submitted_at) < 24 * 3600,
            "MinerU 上传地址已过期，请清除该文件解析缓存后重试"
        );
        checked(
            client
                .put(safe_url(upload)?)
                .body(part.bytes.clone())
                .send()
                .await?,
        )
        .await?;
        task.uploaded = true;
        task.upload = None;
        write_task(path, &task)?;
    }
    if let Some(result)=&task.result {remote.terminal = true; progress("downloading");return finish_302(client,result,part,require_pages,output_limit,path.parent().and_then(Path::parent),figures).await;}
    progress("queued");
    let poll = endpoint(
        base,
        &task_path(config.provider, task.id.as_deref().unwrap()),
    );
    loop {
        let response=client.get(&poll).bearer_auth(key.trim()).send().await?;
        let result = if config.provider == MineruProvider::Ai302 {opensource_json(response,output_limit).await?} else {response_json(response,0).await?};
        let result = if config.provider == MineruProvider::Ai302 { normalize_opensource(result)? } else {result};
        let result = if config.provider == MineruProvider::Official {
            &result["extract_result"][0]
        } else {
            &result
        };
        match field(result, "state")? {
            "done" => {
                remote.terminal = true;
                progress("downloading");
                if config.provider==MineruProvider::Ai302 {
                    return finish_302(client,result,part,require_pages,output_limit,path.parent().and_then(Path::parent),figures).await;
                }
                return archive_content_with_assets(
                    bytes(
                        client
                            .get(safe_url(field(result, "full_zip_url")?)?)
                            .send()
                            .await?,
                        ZIP_LIMIT,
                    )
                    .await?,
                    part.start,
                    part.end,
                    require_pages,
                    output_limit,
                    path.parent().and_then(Path::parent),
                    figures,
                );
            }
            "failed" => {
                std::fs::remove_file(path)?;
                bail!("MinerU 解析失败，尝试下一解析器");
            }
            state @ ("waiting-file" | "pending" | "running" | "converting") => {
                // Query once before checking age: a previously timed-out task may
                // now have a complete result. Never restart a pending task's
                // budget on every reindex, or the same journal can wait forever.
                let remaining = config
                    .task_timeout_secs
                    .saturating_sub(now().saturating_sub(task.submitted_at));
                ensure!(remaining > 0,
                    "MinerU 任务超时（从首次提交计算，当前状态：{state}），任务记录已保留，尝试本地解析");
                progress(if matches!(state, "running" | "converting") {
                    "parsing"
                } else {
                    "queued"
                });
                tokio::time::sleep(Duration::from_secs(config.poll_interval_secs.min(remaining))).await;
            }
            _ => bail!("MinerU 返回了未知任务状态"),
        }
    }
}

#[cfg(test)]
pub fn convert(
    source: &Path,
    output: &Path,
    config: &MineruConfig,
    key: &str,
    cancel: &impl Fn() -> bool,
) -> Result<()> {
    convert_with_progress(source, output, config, key, cancel, &|_| {})
}
#[cfg(test)]
pub fn convert_with_progress(
    source: &Path,
    output: &Path,
    config: &MineruConfig,
    key: &str,
    cancel: &impl Fn() -> bool,
    progress: &impl Fn(&str),
) -> Result<()> {
    convert_at_with_progress(
        source,
        output,
        config,
        key,
        cancel,
        config.base_url(),
        &RuntimeSettings::default(),
        progress,
        &ModelProxy::default(),
        None,
    )
}
pub fn convert_with_runtime(
    source: &Path,
    output: &Path,
    config: &MineruConfig,
    key: &str,
    runtime: &RuntimeSettings,
    cancel: &impl Fn() -> bool,
    progress: &impl Fn(&str),
    proxy: &ModelProxy,
) -> Result<()> {
    convert_at_with_progress(
        source,
        output,
        config,
        key,
        cancel,
        config.base_url(),
        runtime,
        progress,
        proxy,
        None,
    )
}

/// Like [`convert_with_runtime`], also keeping the pictures MinerU returned.
pub fn convert_with_runtime_figures(
    source: &Path,
    output: &Path,
    config: &MineruConfig,
    key: &str,
    runtime: &RuntimeSettings,
    cancel: &impl Fn() -> bool,
    progress: &impl Fn(&str),
    proxy: &ModelProxy,
    figures: Option<&Arc<crate::figures::FigureCollector>>,
) -> Result<()> {
    convert_at_with_progress(
        source,
        output,
        config,
        key,
        cancel,
        config.base_url(),
        runtime,
        progress,
        proxy,
        figures,
    )
}
#[cfg(test)]
fn convert_at(
    source: &Path,
    output: &Path,
    config: &MineruConfig,
    key: &str,
    cancel: &impl Fn() -> bool,
    base: &str,
) -> Result<()> {
    convert_at_with_progress(
        source,
        output,
        config,
        key,
        cancel,
        base,
        &RuntimeSettings::default(),
        &|_| {},
        &ModelProxy::default(),
        None,
    )
}
pub(crate) fn convert_pdf_segment_with_runtime(
    source: &Path,
    output: &Path,
    config: &MineruConfig,
    key: &str,
    runtime: &RuntimeSettings,
    cancel: &impl Fn() -> bool,
    progress: &impl Fn(&str),
    original_start: u32,
    pause_submissions: Option<&std::sync::atomic::AtomicBool>,
    proxy: &ModelProxy,
) -> Result<()> {
    convert_range_at_with_progress(
        source,
        output,
        config,
        key,
        cancel,
        config.base_url(),
        runtime,
        progress,
        Some(original_start),
        pause_submissions,
        proxy,
        None,
    )
}

/// Like [`convert_pdf_segment_with_runtime`], also keeping the pictures.
pub(crate) fn convert_pdf_segment_with_runtime_figures(
    source: &Path,
    output: &Path,
    config: &MineruConfig,
    key: &str,
    runtime: &RuntimeSettings,
    cancel: &impl Fn() -> bool,
    progress: &impl Fn(&str),
    original_start: u32,
    pause_submissions: Option<&std::sync::atomic::AtomicBool>,
    proxy: &ModelProxy,
    figures: Option<&Arc<crate::figures::FigureCollector>>,
) -> Result<()> {
    convert_range_at_with_progress(
        source,
        output,
        config,
        key,
        cancel,
        config.base_url(),
        runtime,
        progress,
        Some(original_start),
        pause_submissions,
        proxy,
        figures,
    )
}

fn convert_at_with_progress(
    source: &Path,
    output: &Path,
    config: &MineruConfig,
    key: &str,
    cancel: &impl Fn() -> bool,
    base: &str,
    runtime: &RuntimeSettings,
    progress: &impl Fn(&str),
    proxy: &ModelProxy,
    figures: Option<&Arc<crate::figures::FigureCollector>>,
) -> Result<()> {
    convert_range_at_with_progress(
        source, output, config, key, cancel, base, runtime, progress, None, None, proxy, figures,
    )
}

fn convert_range_at_with_progress(
    source: &Path,
    output: &Path,
    config: &MineruConfig,
    key: &str,
    cancel: &impl Fn() -> bool,
    base: &str,
    runtime: &RuntimeSettings,
    progress: &impl Fn(&str),
    original_start: Option<u32>,
    pause_submissions: Option<&std::sync::atomic::AtomicBool>,
    proxy: &ModelProxy,
    figures: Option<&Arc<crate::figures::FigureCollector>>,
) -> Result<()> {
    if config.provider == MineruProvider::Ai302 {
        ensure!(source.extension().is_some_and(|ext|ext.eq_ignore_ascii_case("pdf")),"302.AI 开源部署版仅支持 PDF，尝试本地解析");
    }
    ensure!(config.provider.hosted(), "本地 MinerU 不使用云端任务流程");
    config.validate().map_err(anyhow::Error::msg)?;
    validate_base_url(base)?;
    ensure!(!cancel(), "已停止 MinerU 转换，未发布输出");
    ensure!(!key.trim().is_empty(), "请填写 MinerU API Key");
    progress("preparing");
    let started = std::time::Instant::now();
    let mut parts = prepare_with_runtime(
        source,
        config.provider.upload_limit_bytes(),
        runtime,
        cancel,
    )?;
    if let Some(start) = original_start {
        for part in &mut parts {
            part.start += start - 1;
            part.end += start - 1;
        }
    }
    let output_limit = runtime.conversion_output_mib as u64 * MIB;
    let prepared_elapsed = started.elapsed();
    let paths = parts
        .iter()
        .map(|part| journal(output, part, config, key))
        .collect::<Result<Vec<_>>>()?;
    // Journals are keyed by segment content: different documents can share a later one.
    // Lock every unique journal in a stable order, including when segments repeat.
    let mut lock_paths = paths.clone();
    lock_paths.sort();
    lock_paths.dedup();
    let _task_locks = lock_paths.iter().map(|path| task_lock(path, cancel)).collect::<Result<Vec<_>>>()?;
    let _admission = admission(config, cancel)?;
    // Waiting for the same source does not consume its conversion time budget.
    let remaining = Duration::from_secs(config.task_timeout_secs).saturating_sub(prepared_elapsed);
    ensure!(!remaining.is_zero(), "MinerU 文件准备超过任务时间限制");
    ensure!(!cancel(), "已停止 MinerU 转换，未发布输出");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let result:Result<String>=runtime.block_on(async{
        let operation=async{
            let http=client(config.request_timeout_secs, proxy)?;
            let mut output_text=String::new();
            for (part,path) in parts.iter().zip(&paths){
                let text=parse_part_with_limit(&http,base,part,path,config,key,parts.len()>1 || original_start.is_some(),progress,output_limit,pause_submissions,figures).await?;
                ensure!(output_text.len() as u64+text.len()as u64<=output_limit,"MinerU 合并正文超过大小限制");
                if part.start>0 && original_start.is_none(){output_text.push_str(&format!("\n\n<!-- source-pages:{}-{} -->\n\n",part.start,part.end));}
                output_text.push_str(&text);
            }
            Ok(output_text)
        };
        tokio::pin!(operation);
        let deadline=tokio::time::sleep(remaining);tokio::pin!(deadline);
        loop{
            ensure!(!cancel(),"已停止 MinerU 转换，未发布输出");
            tokio::select!{result=&mut operation=>return result,_=&mut deadline=>bail!("MinerU 解析超时，任务已保留以供下次继续查询"),_=tokio::time::sleep(Duration::from_millis(50))=>{}}
        }
    });
    let text = result.map_err(sanitized)?;
    ensure!(
        text.len() as u64 <= output_limit,
        "MinerU 合并正文超过配置的大小限制"
    );
    ensure!(!cancel(), "已停止 MinerU 转换，未发布输出");
    let mut file = tempfile::NamedTempFile::new_in(output.parent().context("输出路径无效")?)?;
    file.write_all(text.as_bytes())?;
    file.persist(output).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
#[path = "mineru_tests.rs"]
mod tests;
