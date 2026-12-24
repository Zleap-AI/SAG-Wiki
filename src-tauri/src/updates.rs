use anyhow::{bail, ensure, Context, Result};
use base64::Engine as _;
use reqwest::Url;
use sag_client::network_proxy::{saved_proxy, NetworkProxy};
use sag_protocol::types::{UpdateSettings, UpdateSource};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha512};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::{ipc::Channel, State};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Default)]
pub struct UpdateSession(Mutex<Session>);

#[derive(Default)]
struct Session {
    busy: bool,
    package: Option<(String, StagedPackage)>,
}

/// A release ready to install: either the signed Tauri bundle or a downloaded installer.
enum StagedPackage {
    Plugin(Update, Arc<Vec<u8>>),
    Installer(PathBuf),
}

#[derive(Clone, Serialize)]
pub struct DownloadProgress {
    stage: &'static str,
    downloaded: u64,
    total: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct UpdateInfo {
    current_version: String,
    latest_version: String,
    available: bool,
    notes: String,
    download_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha512: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<u64>,
}

#[derive(Deserialize)]
struct UpdateManifest {
    version: String,
    #[serde(default)]
    notes: String,
    platforms: BTreeMap<String, ManifestPackage>,
}
#[derive(Deserialize)]
struct ManifestPackage {
    url: String,
}

fn https_url(value: &str) -> Result<Url> {
    let url = Url::parse(value.trim()).context("更新地址无效")?;
    ensure!(
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none(),
        "更新地址必须使用 HTTPS，且不能包含账号或密码"
    );
    Ok(url)
}

fn github_endpoint(value: &str) -> Result<Url> {
    let url = https_url(value)?;
    ensure!(
        url.host_str() == Some("github.com") && url.port().is_none(),
        "请填写 GitHub 项目地址"
    );
    let segments: Vec<_> = url.path().trim_matches('/').split('/').collect();
    ensure!(
        segments.len() == 2 && segments.iter().all(|part| !part.is_empty()),
        "请填写 GitHub 项目地址"
    );
    let repo = segments[1].trim_end_matches(".git");
    ensure!(!repo.is_empty(), "请填写 GitHub 项目地址");
    Ok(Url::parse(&format!(
        "https://github.com/{}/{repo}/releases/latest/download/latest-v2.json",
        segments[0]
    ))?)
}

fn update_info(current: &str, latest: &str, notes: String) -> Result<UpdateInfo> {
    let current_version = Version::parse(current).context("当前版本号无效")?;
    let latest_version =
        Version::parse(latest.trim().trim_start_matches('v')).context("发布版本号无效")?;
    ensure!(latest_version.pre.is_empty(), "更新源返回了预发布版本");
    Ok(UpdateInfo {
        current_version: current.into(),
        available: latest_version.cmp_precedence(&current_version).is_gt(),
        latest_version: latest_version.to_string(),
        notes,
        download_url: None,
        sha512: None,
        sha256: None,
        size: None,
    })
}

fn manifest_update(
    release: UpdateManifest,
    current: &str,
    os: &str,
    arch: &str,
) -> Result<UpdateInfo> {
    let mut info = update_info(current, &release.version, release.notes)?;
    if info.available {
        let os = if os == "macos" { "darwin" } else { os };
        let installer = release
            .platforms
            .get(&format!("{os}-{arch}"))
            .context("新版本尚未提供当前系统的安装包")?;
        info.download_url = Some(https_url(&installer.url)?.to_string());
    }
    Ok(info)
}

// --------------------------------------------------------------------------
// Our hot-update Worker (electron-updater style latest.yml feed)
// --------------------------------------------------------------------------

#[derive(Debug, Default)]
struct WorkerFeed {
    version: String,
    url: Option<String>,
    sha512: Option<String>,
    sha256: Option<String>,
    size: Option<u64>,
}

fn unquote(value: &str) -> &str {
    let value = value.trim();
    let bytes = value.as_bytes();
    if bytes.len() >= 2
        && ((bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\''))
    {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

/// Parse the small subset of YAML used by electron-updater's generic feed.
fn parse_worker_feed(text: &str) -> Result<WorkerFeed> {
    let mut feed = WorkerFeed::default();
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed == "---"
            || trimmed.starts_with('%')
        {
            continue;
        }
        let indented = raw.starts_with([' ', '\t']);
        if !indented {
            if let Some(value) = trimmed.strip_prefix("version:") {
                if feed.version.is_empty() {
                    feed.version = unquote(value).to_owned();
                }
            } else if let Some(value) = trimmed.strip_prefix("sha512:") {
                feed.sha512 = Some(unquote(value).to_owned());
            } else if let Some(value) = trimmed.strip_prefix("sha256:") {
                feed.sha256 = Some(unquote(value).to_owned());
            } else if let Some(value) = trimmed.strip_prefix("size:") {
                if let Ok(size) = unquote(value).parse::<u64>() {
                    feed.size = Some(size);
                }
            } else if let Some(value) = trimmed.strip_prefix("path:") {
                if feed.url.is_none() {
                    feed.url = Some(unquote(value).to_owned());
                }
            }
            continue;
        }
        // Only the `files:` list matters; other indented blocks are ignored.
        if !trimmed.starts_with('-') && !trimmed.contains(':') {
            continue;
        }
        let content = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        if let Some(value) = content.strip_prefix("url:") {
            feed.url = Some(unquote(value).to_owned());
        } else if let Some(value) = content.strip_prefix("sha512:") {
            feed.sha512 = Some(unquote(value).to_owned());
        } else if let Some(value) = content.strip_prefix("sha256:") {
            feed.sha256 = Some(unquote(value).to_owned());
        } else if let Some(value) = content.strip_prefix("size:") {
            if let Ok(size) = unquote(value).parse::<u64>() {
                feed.size = Some(size);
            }
        }
    }
    Ok(feed)
}

fn decode_digest(value: &str, hex_chars: usize) -> Option<Vec<u8>> {
    let normalized = value.trim();
    if normalized.len() == hex_chars && normalized.chars().all(|c| c.is_ascii_hexdigit()) {
        return (0..hex_chars)
            .step_by(2)
            .map(|index| u8::from_str_radix(&normalized[index..index + 2], 16).ok())
            .collect();
    }
    base64::engine::general_purpose::STANDARD
        .decode(normalized)
        .ok()
}

async fn worker_check(config: &UpdateSettings, current: &str, proxy: &NetworkProxy) -> Result<UpdateInfo> {
    let endpoint = worker_endpoint(config)?;
    let builder = reqwest::Client::builder()
        .user_agent(format!("CEOBuddy/{current}"))
        .https_only(true)
        .timeout(Duration::from_secs(15));
    let client = proxy.apply(builder).build()?;
    let response = client
        .get(endpoint)
        .header("Accept", "text/yaml, application/x-yaml, */*")
        .send()
        .await?;
    if !response.status().is_success() {
        bail!("更新检查失败（HTTP {}）", response.status().as_u16());
    }
    let feed = parse_worker_feed(&response.text().await?).context("无法解析更新清单")?;
    ensure!(!feed.version.trim().is_empty(), "更新清单缺少版本号");
    let mut info = update_info(
        current,
        &feed.version,
        "CEOBuddy 热更新服务".into(),
    )?;
    if info.available {
        let url = feed.url.context("更新清单缺少安装包地址")?;
        info.download_url = Some(https_url(&url)?.to_string());
        info.sha512 = feed.sha512;
        info.sha256 = feed.sha256;
        info.size = feed.size;
        ensure!(
            info.sha512.is_some() || info.sha256.is_some(),
            "更新清单未提供校验和，已拒绝下载"
        );
    }
    Ok(info)
}

async fn check(config: UpdateSettings, current: &str, os: &str, arch: &str, proxy: &NetworkProxy) -> Result<UpdateInfo> {
    if matches!(config.source, UpdateSource::Worker) {
        return worker_check(&config, current, proxy).await;
    }
    let endpoint = manifest_endpoint(&config)?;
    let builder = reqwest::Client::builder()
        .user_agent(format!("CEOBuddy/{current}"))
        .https_only(true)
        .timeout(Duration::from_secs(15));
    let client = proxy.apply(builder).build()?;
    let response = client
        .get(endpoint)
        .header("Accept", "application/json")
        .send()
        .await?;
    if !response.status().is_success() {
        bail!("更新检查失败（HTTP {}）", response.status().as_u16());
    }
    manifest_update(response.json().await?, current, os, arch)
}

#[tauri::command]
pub async fn check_app_update(
    app: tauri::AppHandle,
    state: State<'_, Arc<crate::AppState>>,
    config: UpdateSettings,
) -> Result<UpdateInfo, String> {
    let proxy = saved_proxy(&state.data_dir).and_then(|proxy| NetworkProxy::new(&proxy)).map_err(crate::error)?;
    check(
        config,
        &app.package_info().version.to_string(),
        std::env::consts::OS,
        std::env::consts::ARCH,
        &proxy,
    )
    .await
    .map_err(|error| format!("{error:#}"))
}

/// Feed endpoint on the shared Worker: query parameters select the owner/repo,
/// workflow and artifact names, so one Worker serves CEOBuddy, AiBuddy and weauto.
fn worker_feed_endpoint(config: &UpdateSettings) -> Result<Url> {
    let base = https_url(&config.worker_url)?;
    let feed = &config.worker_feed;
    let mut endpoint = base.join("update/latest.yml")?;
    endpoint
        .query_pairs_mut()
        .append_pair("owner", &feed.owner)
        .append_pair("repo", &feed.repo)
        .append_pair("workflow", &feed.workflow)
        .append_pair("ymlArtifact", &feed.yml_artifact)
        .append_pair("exeArtifact", &feed.exe_artifact)
        .append_pair("exeAsset", &feed.exe_asset);
    Ok(endpoint)
}

fn worker_endpoint(config: &UpdateSettings) -> Result<Url> {
    worker_feed_endpoint(config)
}

fn manifest_endpoint(config: &UpdateSettings) -> Result<Url> {
    match config.source {
        UpdateSource::Github => github_endpoint(&config.github_url),
        UpdateSource::Website => https_url(&config.website_url),
        UpdateSource::Worker => worker_feed_endpoint(config),
    }
}

/// Streaming verifier for the installer checksum published in latest.yml.
enum PacketDigest {
    Sha512(Sha512),
    Sha256(Sha256),
}

impl PacketDigest {
    fn new(info: &UpdateInfo) -> Option<Self> {
        if info.sha512.is_some() {
            Some(Self::Sha512(Sha512::new()))
        } else {
            info.sha256.as_ref().map(|_| Self::Sha256(Sha256::new()))
        }
    }

    fn update(&mut self, data: &[u8]) {
        match self {
            Self::Sha512(hasher) => hasher.update(data),
            Self::Sha256(hasher) => hasher.update(data),
        }
    }

    fn verify(&self, info: &UpdateInfo) -> bool {
        let (value, hex_chars) = match self {
            Self::Sha512(_) => (info.sha512.as_deref(), 128),
            Self::Sha256(_) => (info.sha256.as_deref(), 64),
        };
        let Some(value) = value else { return false };
        let Some(expected) = decode_digest(value, hex_chars) else {
            return false;
        };
        match self {
            Self::Sha512(hasher) => {
                hasher.clone().finalize().as_slice() == expected.as_slice()
            }
            Self::Sha256(hasher) => {
                hasher.clone().finalize().as_slice() == expected.as_slice()
            }
        }
    }
}

fn installer_path(data_dir: &Path, version: &str) -> PathBuf {
    data_dir.join("updates").join(format!("ceobuddy-{version}.exe"))
}

async fn worker_download(
    info: &UpdateInfo,
    on_progress: Channel<DownloadProgress>,
    proxy: NetworkProxy,
    data_dir: &Path,
) -> Result<StagedPackage> {
    use tokio::io::AsyncWriteExt;

    let url = info.download_url.as_deref().context("缺少更新下载地址")?;
    https_url(url)?;
    let mut digest = PacketDigest::new(info).context("更新清单未提供可用的校验和")?;
    let builder = reqwest::Client::builder()
        .user_agent(format!("CEOBuddy/{}", info.current_version))
        .https_only(true)
        .timeout(Duration::from_secs(1800));
    let client = proxy.apply(builder).build()?;
    let mut response = client.get(url).send().await.context("无法连接更新服务")?;
    if !response.status().is_success() {
        bail!("下载失败（HTTP {}）", response.status().as_u16());
    }
    let total = info.size.or(response.content_length());
    let destination = installer_path(data_dir, &info.latest_version);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = tokio::fs::File::create(&destination)
        .await
        .context("无法写入更新文件")?;
    let mut downloaded = 0u64;
    while let Some(chunk) = response.chunk().await? {
        if chunk.is_empty() {
            continue;
        }
        file.write_all(&chunk).await?;
        digest.update(&chunk);
        downloaded += chunk.len() as u64;
        if let Err(error) = on_progress.send(DownloadProgress {
            stage: "downloading",
            downloaded,
            total,
        }) {
            eprintln!("update progress: {error}");
        }
    }
    file.shutdown().await?;
    if let Some(total) = total {
        ensure!(
            downloaded == total,
            "下载不完整：应为 {total} 字节，实际收到 {downloaded} 字节"
        );
    }
    if let Err(error) = on_progress.send(DownloadProgress {
        stage: "verifying",
        downloaded,
        total,
    }) {
        eprintln!("update progress: {error}");
    }
    ensure!(digest.verify(info), "安装包校验失败，请重新下载");
    Ok(StagedPackage::Installer(destination))
}

async fn download(
    app: &tauri::AppHandle,
    config: &UpdateSettings,
    info: &UpdateInfo,
    data_dir: &Path,
    on_progress: Channel<DownloadProgress>,
    proxy: NetworkProxy,
) -> Result<StagedPackage> {
    if matches!(config.source, UpdateSource::Worker) {
        return worker_download(info, on_progress, proxy, data_dir).await;
    }
    let update = app
        .updater_builder()
        .endpoints(vec![manifest_endpoint(config)?])?
        .timeout(Duration::from_secs(15))
        .configure_client(move |builder| proxy.apply(builder))
        .build()?
        .check()
        .await
        .context("无法获取已签名的更新，请确认更新清单和签名已发布")?
        .context("当前已是最新版本，请重新检查更新")?;
    ensure!(update.version == info.latest_version, "发布版本已变化，请重新检查更新");
    https_url(update.download_url.as_str())?;
    let (update, bytes) = download_package(update, &info.latest_version, on_progress).await?;
    Ok(StagedPackage::Plugin(update, bytes))
}

async fn download_package(
    mut update: Update,
    version: &str,
    on_progress: Channel<DownloadProgress>,
) -> Result<(Update, Arc<Vec<u8>>)> {
    ensure!(update.version == version, "发布版本已变化，请重新检查更新");
    update.timeout = Some(Duration::from_secs(1800));
    let mut downloaded = 0;
    let bytes = update
        .download(
            |length, total| {
                downloaded += length as u64;
                if let Err(error) = on_progress.send(DownloadProgress {
                    stage: "downloading",
                    downloaded,
                    total,
                }) {
                    eprintln!("update progress: {error}");
                }
            },
            || {
                if let Err(error) = on_progress.send(DownloadProgress {
                    stage: "verifying",
                    downloaded: 0,
                    total: None,
                }) {
                    eprintln!("update progress: {error}");
                }
            },
        )
        .await
        .context("更新下载或签名校验失败")?;
    Ok((update, Arc::new(bytes)))
}

#[tauri::command]
pub async fn download_app_update(
    app: tauri::AppHandle,
    app_state: State<'_, Arc<crate::AppState>>,
    session: State<'_, UpdateSession>,
    config: UpdateSettings,
    version: String,
    on_progress: Channel<DownloadProgress>,
) -> Result<(), String> {
    let proxy = saved_proxy(&app_state.data_dir).and_then(|proxy| NetworkProxy::new(&proxy)).map_err(crate::error)?;
    // Re-check against the feed so a stale download never installs a different version.
    let current = app.package_info().version.to_string();
    let version_info = check(config.clone(), &current, std::env::consts::OS, std::env::consts::ARCH, &proxy)
        .await
        .map_err(|error| format!("{error:#}"))?;
    if !version_info.available || version_info.latest_version != version {
        return Err("发布版本已变化，请重新检查更新".into());
    }
    {
        let mut state = session.0.lock().unwrap();
        if state.busy {
            return Err("更新操作正在进行".into());
        }
        state.busy = true;
        state.package = None;
    }
    let result = download(&app, &config, &version_info, &app_state.data_dir, on_progress, proxy).await;
    let mut state = session.0.lock().unwrap();
    state.busy = false;
    match result {
        Ok(package) => {
            state.package = Some((version.clone(), package));
            Ok(())
        }
        Err(error) => Err(format!("{error:#}")),
    }
}

// Tauri opens a new macOS instance before the old one exits (#16449).
// Wait outside the app process so Dock can reuse the pinned tile.
#[cfg(target_os = "macos")]
const RELAUNCH_AFTER_EXIT: &str = r#"
pid=$1
shift
attempts=0
while kill -0 "$pid" 2>/dev/null; do
    if [ "$attempts" -ge 100 ]; then
        /usr/bin/logger -t ceobuddy "Timed out waiting for CEOBuddy to exit after an update"
        exit 1
    fi
    attempts=$((attempts + 1))
    /bin/sleep 0.1
done
if ! "$@"; then
    /usr/bin/logger -t ceobuddy "Could not reopen CEOBuddy after an update"
    exit 1
fi
"#;

#[tauri::command]
pub async fn install_app_update(
    app: tauri::AppHandle,
    session: State<'_, UpdateSession>,
    version: String,
) -> Result<(), String> {
    // Installing from cargo run would replace a development build, not the installed application.
    if cfg!(debug_assertions) {
        return Err("请在安装版中执行更新".into());
    }
    #[cfg(target_os = "macos")]
    let bundle = {
        let executable = tauri::process::current_binary(&app.env()).map_err(|e| e.to_string())?;
        tauri_plugin_updater::extract_path_from_executable(&executable)
            .map_err(|e| e.to_string())?
    };
    let staged = {
        let mut state = session.0.lock().unwrap();
        if state.busy {
            return Err("更新操作正在进行".into());
        }
        let (staged_version, _) = state.package.as_ref().ok_or("请先下载更新")?;
        if *staged_version != version {
            return Err("下载的更新版本不一致，请重新下载".into());
        }
        state.busy = true;
        state.package.take().unwrap().1
    };
    match staged {
        StagedPackage::Plugin(update, bytes) => {
            let result =
                tauri::async_runtime::spawn_blocking(move || update.install(bytes.as_ref()))
                    .await;
            session.0.lock().unwrap().busy = false;
            result
                .map_err(|error| error.to_string())?
                .map_err(|error| error.to_string())?;
            #[cfg(target_os = "macos")]
            {
                use std::os::unix::process::CommandExt;
                use std::process::{Command, Stdio};
                Command::new("/bin/sh")
                    .args(["-c", RELAUNCH_AFTER_EXIT, "ceobuddy-relaunch"])
                    .arg(std::process::id().to_string())
                    .arg("/usr/bin/open")
                    .arg(bundle)
                    .arg("--args")
                    .args(app.env().args_os.into_iter().skip(1))
                    .process_group(0)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| {
                        format!("更新已安装，无法自动重启。请重新打开 CEOBuddy：{e}")
                    })?;
                app.exit(0);
            }
            #[cfg(not(any(windows, target_os = "macos")))]
            app.restart();
            // Windows' updater launches the installer, exits and relaunches the app itself.
            #[cfg(windows)]
            let _ = app;
            #[cfg(any(windows, target_os = "macos"))]
            Ok(())
        }
        StagedPackage::Installer(path) => {
            if !path.is_file() {
                return Err("安装包不存在，请重新下载".into());
            }
            #[cfg(windows)]
            {
                // NSIS silent install replaces the running application, then the
                // installer hook stops the bundled service and refreshes shortcuts.
                std::process::Command::new(&path)
                    .arg("/S")
                    .spawn()
                    .map_err(|error| format!("无法启动安装程序：{error}"))?;
                session.0.lock().unwrap().busy = false;
                app.exit(0);
                Ok(())
            }
            #[cfg(not(windows))]
            {
                let _ = path;
                bail!("当前平台不支持该更新包")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sag_protocol::types::DEFAULT_UPDATE_WORKER;
    use serde_json::json;

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_relaunch_waits_for_the_old_process_to_exit() {
        use std::process::{Command, Stdio};
        let mut old = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let pid = old.id().to_string();
        let mut relaunch = Command::new("/bin/sh")
            .args(["-c", RELAUNCH_AFTER_EXIT, "sag-relaunch", &pid])
            .args([
                "/bin/sh",
                "-c",
                "if kill -0 \"$1\" 2>/dev/null; then exit 1; fi; printf '%s' \"$2\"",
                "launch",
                &pid,
                "/Applications/CEOBuddy.app",
            ])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(250));
        let before_exit = relaunch.try_wait().unwrap();
        old.kill().unwrap();
        old.wait().unwrap();
        let output = relaunch.wait_with_output().unwrap();
        assert!(before_exit.is_none());
        assert!(output.status.success());
        assert_eq!(output.stdout, b"/Applications/SAG Wiki.app");
    }

    #[test]
    fn new_installation_uses_our_update_worker() {
        let config = UpdateSettings::default();
        assert!(matches!(config.source, UpdateSource::Worker));
        assert_eq!(config.worker_url, DEFAULT_UPDATE_WORKER);
        assert_eq!(
            manifest_endpoint(&config).unwrap().as_str(),
            "https://aibuddy.tuptup.top/update/latest.yml?owner=Zleap-AI&repo=SAG-Wiki&workflow=Desktop+build+and+release&ymlArtifact=ceobuddy-gui-latest-yml&exeArtifact=ceobuddy-gui-setup&exeAsset=SAG-Wiki-%24%7Bversion%7D-Windows-x64-setup.exe"
        );
        let custom = UpdateSettings {
            worker_url: "https://update.example.com/".into(),
            worker_feed: sag_protocol::types::WorkerFeed {
                owner: "acme".into(),
                repo: "widgets".into(),
                workflow: "desktop-build".into(),
                yml_artifact: "gui-latest-yml".into(),
                exe_artifact: "gui-setup".into(),
                exe_asset: "widgets-${version}-setup.exe".into(),
            },
            ..Default::default()
        };
        assert_eq!(
            worker_feed_endpoint(&custom).unwrap().as_str(),
            "https://update.example.com/update/latest.yml?owner=acme&repo=widgets&workflow=desktop-build&ymlArtifact=gui-latest-yml&exeArtifact=gui-setup&exeAsset=widgets-%24%7Bversion%7D-setup.exe"
        );
    }

    #[test]
    fn parses_electron_updater_feed() {
        let feed = parse_worker_feed(
            "version: 1.2.3\nfiles:\n  - url: CEOBuddy_1.2.3_x64-setup.exe\n    sha512: aGVsbG8=\n    size: 28197857\npath: CEOBuddy_1.2.3_x64-setup.exe\nsha512: aGVsbG8=\nreleaseDate: '2026-12-23T00:00:00.000Z'\n",
        )
        .unwrap();
        assert_eq!(feed.version, "1.2.3");
        assert_eq!(feed.url.as_deref(), Some("CEOBuddy_1.2.3_x64-setup.exe"));
        assert_eq!(feed.sha512.as_deref(), Some("aGVsbG8="));
        assert_eq!(feed.size, Some(28197857));
        assert!(parse_worker_feed("version: 1.2.3\n").unwrap().url.is_none());
    }

    #[test]
    fn accepts_hex_and_base64_checksums() {
        let digest = "a".repeat(128);
        assert_eq!(decode_digest(&digest, 128).unwrap().len(), 64);
        let base64_value = base64::engine::general_purpose::STANDARD.encode([7u8; 64]);
        assert_eq!(decode_digest(&base64_value, 128).unwrap(), vec![7u8; 64]);
        let info = UpdateInfo {
            current_version: "1.0.0".into(),
            latest_version: "1.0.1".into(),
            available: true,
            notes: String::new(),
            download_url: Some("https://example.com/setup.exe".into()),
            sha512: Some(base64_value.clone()),
            sha256: None,
            size: Some(7),
        };
        let mut hasher = PacketDigest::new(&info).unwrap();
        hasher.update(&[7u8; 64]);
        assert!(hasher.verify(&info));
        let mut hasher = PacketDigest::new(&info).unwrap();
        hasher.update(b"tampered");
        assert!(!hasher.verify(&info));
    }

    #[test]
    fn resolves_signed_manifests_without_opening_a_browser() {
        let config = UpdateSettings {
            source: UpdateSource::Github,
            github_url: "https://github.com/Zleap-AI/SAG-Wiki.git/".into(),
            ..Default::default()
        };
        assert_eq!(
            manifest_endpoint(&config).unwrap().as_str(),
            "https://github.com/Zleap-AI/SAG-Wiki/releases/latest/download/latest-v2.json"
        );
        let config = UpdateSettings {
            source: UpdateSource::Website,
            website_url: "https://example.com/latest.json".into(),
            ..Default::default()
        };
        assert_eq!(
            manifest_endpoint(&config).unwrap().as_str(),
            "https://example.com/latest.json"
        );
    }

    // Real HTTP transfer and updater signature/installation code, scoped to temporary files.
    #[cfg(target_os = "macos")]
    #[test]
    fn downloads_verifies_and_replaces_only_the_temporary_application() {
        use std::io::{BufRead, BufReader, Write};
        use tauri::ipc::InvokeResponseBody;
        use tauri::test::{mock_builder, mock_context, noop_assets};
        let temp = tempfile::tempdir().unwrap();
        let application = temp.path().join("SAG-Test.app/Contents/MacOS/SAG-Test");
        std::fs::create_dir_all(application.parent().unwrap()).unwrap();
        std::fs::write(&application, b"old application").unwrap();
        let data = temp.path().join("user-data");
        std::fs::create_dir(&data).unwrap();
        std::fs::write(data.join("conversation.json"), b"preserved conversation").unwrap();
        std::fs::write(data.join("original.md"), b"preserved document").unwrap();
        let mut context = mock_context(noop_assets());
        context.config_mut().plugins.0.insert(
            "updater".into(),
            json!({
                "pubkey":include_str!("update-fixtures/public.key").trim(),
                "dangerousInsecureTransportProtocol":true,
                "requireSignedVersion":true
            }),
        );
        let app = mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap();
        let payload = include_bytes!("update-fixtures/SAG-Test.app.tar.gz");
        let signature = include_str!("update-fixtures/SAG-Test.app.tar.gz.sig").trim();
        for (announced, requested, corrupt, expected_error) in [
            ("9.9.9", "9.9.8", false, Some("发布版本已变化")),
            ("9.9.8", "9.9.8", false, Some("更新下载或签名校验失败")),
            ("9.9.9", "9.9.9", true, Some("更新下载或签名校验失败")),
            ("9.9.9", "9.9.9", false, None),
        ] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let proxy = NetworkProxy::new(&sag_protocol::types::ModelProxy {
                mode: sag_protocol::types::ProxyMode::Custom,
                url: format!("http://{address}"),
                ..Default::default()
            }).unwrap();
            let server = std::thread::spawn(move || {
                for request in 0..if announced == requested { 2 } else { 1 } {
                    let (mut stream, _) = listener.accept().unwrap();
                    let path = if request == 0 { "latest.json" } else { "update" };
                    let mut line = String::new();
                    BufReader::new(&mut stream).read_line(&mut line).unwrap();
                    assert_eq!(line.trim_end(), format!("GET http://192.0.2.10/{path} HTTP/1.1"));
                    let manifest = serde_json::to_vec(
                        &json!({"version":announced,"platforms":{(format!("darwin-{}", std::env::consts::ARCH)):{
                            "url":"http://192.0.2.10/update","signature":signature
                        }}}),
                    )
                    .unwrap();
                    let body: &[u8] = if request == 0 {
                        manifest.as_slice()
                    } else if corrupt {
                        b"corrupt download"
                    } else {
                        payload
                    };
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .unwrap();
                    stream.write_all(body).unwrap();
                }
            });
            let updater = app
                .updater_builder()
                .executable_path(&application)
                .configure_client(move |builder| proxy.apply(builder))
                .timeout(Duration::from_secs(5))
                .endpoints(vec!["http://192.0.2.10/latest.json".parse().unwrap()])
                .unwrap()
                .build()
                .unwrap();
            let update = tauri::async_runtime::block_on(updater.check())
                .unwrap()
                .unwrap();
            let progress = Arc::new(Mutex::new(Vec::new()));
            let recorded = progress.clone();
            let channel = Channel::new(move |body| {
                if let InvokeResponseBody::Json(value) = body {
                    recorded
                        .lock()
                        .unwrap()
                        .push(serde_json::from_str::<serde_json::Value>(&value).unwrap());
                }
                Ok(())
            });
            let result = tauri::async_runtime::block_on(download_package(update, requested, channel));
            server.join().unwrap();
            if let Some(expected_error) = expected_error {
                let error = result.err().expect("invalid update must fail");
                assert!(error.to_string().contains(expected_error), "{error:#}");
                if announced == "9.9.8" {
                    assert!(matches!(error.downcast_ref::<tauri_plugin_updater::Error>(),
                        Some(tauri_plugin_updater::Error::SignedVersionMismatch { .. })), "{error:#}");
                }
                assert_eq!(std::fs::read(&application).unwrap(), b"old application");
            } else {
                let (update, bytes) = result.unwrap();
                assert_eq!(bytes.as_slice(), payload);
                assert_eq!(
                    std::fs::read(&application).unwrap(),
                    b"old application",
                    "download must not install"
                );
                update.install(bytes.as_ref()).unwrap();
                assert_eq!(
                    std::fs::read(&application).unwrap(),
                    b"updated fixture application\n"
                );
                let progress = progress.lock().unwrap();
                assert!(progress.iter().any(|event| event["stage"] == "downloading"
                    && event["downloaded"].as_u64().unwrap() > 0));
                assert_eq!(progress.last().unwrap()["stage"], "verifying");
            }
            assert_eq!(
                std::fs::read(data.join("conversation.json")).unwrap(),
                b"preserved conversation"
            );
            assert_eq!(
                std::fs::read(data.join("original.md")).unwrap(),
                b"preserved document"
            );
        }
    }

    fn release() -> UpdateManifest {
        serde_json::from_value(json!({
            "version":"0.1.10", "notes":"Release notes", "platforms":{
                "darwin-aarch64":{"url":"https://example.com/mac-arm.app.tar.gz"},
                "darwin-x86_64":{"url":"https://example.com/mac-intel.app.tar.gz"},
                "windows-x86_64":{"url":"https://example.com/windows.exe"}
            }
        }))
        .unwrap()
    }

    #[test]
    fn selects_the_matching_installer() {
        for (os, arch, suffix) in [
            ("macos", "aarch64", "mac-arm.app.tar.gz"),
            ("macos", "x86_64", "mac-intel.app.tar.gz"),
            ("windows", "x86_64", "windows.exe"),
        ] {
            let info = manifest_update(release(), "0.1.9", os, arch).unwrap();
            assert!(info.available);
            assert_eq!(info.notes, "Release notes");
            assert!(info.download_url.unwrap().ends_with(suffix));
        }
        assert!(manifest_update(release(), "0.1.9", "windows", "aarch64").is_err());
    }

    #[test]
    fn compares_semantic_versions_and_does_not_offer_downgrades() {
        assert!(
            manifest_update(release(), "0.1.9", "macos", "aarch64")
                .unwrap()
                .available
        );
        for current in ["0.1.10", "0.1.10+customer1", "0.2.0"] {
            let info = manifest_update(release(), current, "macos", "aarch64").unwrap();
            assert!(!info.available);
            assert!(info.download_url.is_none());
        }
        assert!(update_info("0.1.5", "v0.2.0-beta.1", String::new()).is_err());
        assert!(update_info("0.1.5", "invalid", String::new()).is_err());
    }

    #[test]
    fn validates_external_addresses() {
        assert_eq!(
            github_endpoint("https://github.com/customer/wiki.git/")
                .unwrap()
                .as_str(),
            "https://github.com/customer/wiki/releases/latest/download/latest-v2.json"
        );
        for address in [
            "http://github.com/a/b",
            "https://github.com.evil.test/a/b",
            "https://github.com/a",
            "https://github.com/a/b/releases",
            "https://user:secret@github.com/a/b",
        ] {
            assert!(github_endpoint(address).is_err(), "{address}");
        }
        assert!(https_url("file:///tmp/update.exe").is_err());
        assert!(https_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn reads_a_website_manifest() {
        let release = serde_json::from_value(
            json!({"version":"0.2.0", "notes":"Website notes", "platforms":{
                "darwin-aarch64":{"url":"https://example.com/new.app.tar.gz"},
                "windows-x86_64":{"url":"https://example.com/new.exe"}
            }}),
        )
        .unwrap();
        let info = manifest_update(release, "0.1.5", "windows", "x86_64").unwrap();
        assert_eq!(
            info.download_url.as_deref(),
            Some("https://example.com/new.exe")
        );
        assert_eq!(info.notes, "Website notes");
    }

    #[test]
    #[ignore = "read-only live GitHub integration check"]
    fn checks_real_github_release() {
        let config = UpdateSettings { source: UpdateSource::Github, ..Default::default() };
        let proxy = NetworkProxy::new(&Default::default()).unwrap();
        for (os, arch, suffix) in [
            ("macos", "aarch64", "macOS-arm64.app.tar.gz"),
            ("windows", "x86_64", "Windows-x64-setup.exe"),
        ] {
            let info =
                tauri::async_runtime::block_on(check(config.clone(), "0.1.6", os, arch, &proxy))
                    .unwrap();
            assert!(info.available);
            assert!(info.download_url.unwrap().ends_with(suffix));
            assert!(!info.notes.is_empty());
            println!(
                "GitHub manifest version for {os}/{arch}: {}",
                info.latest_version
            );
        }
    }
}
