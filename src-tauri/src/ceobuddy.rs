//! CEOBuddy 内核桥：以子进程方式常驻 `ceobuddy.exe serve`（GUI 服务模式）。
//!
//! 内核契约（见 ceobuddy `src/cli.ts`）：
//! - 启动时 stdout 输出一行 `{"ok":true,"event":"ready"}`；
//! - stdin 每行一个请求 `{"id":"...","text":"..."}`；
//! - stdout 每行一个响应 `{"id":"...","ok":true,"response":"...","warning":...}`
//!   或 `{"id":"...","ok":false,"error":"..."}`；串行执行。
//!
//! 该链路即内核的完整 agent 闭环：能力画像 → jev/model-route 选路 → pi 本地模型 →
//! 记忆读写。桌面端只负责搬运文本，不复制其语义。

use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::OpenOptions,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{Manager, State};

use crate::{error, AppState, CommandResult};

/// 单次对话等待上限：内核闭环含路由探活 + pi 启动（~25s）+ 生成（~90s），留足余量给慢模型。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

/// 单次请求的内核原始响应（含诊断字段，便于前端区分空回复原因）。
#[derive(Debug, Deserialize)]
struct KernelEnvelope {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    response: Option<String>,
    #[serde(default)]
    warning: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct KernelStatus {
    pub available: bool,
    pub exe: String,
    pub work_dir: String,
    pub running: bool,
    pub error: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct KernelReply {
    pub ok: bool,
    pub response: String,
    pub warning: Option<String>,
    pub error: Option<String>,
}

type Waiters = Arc<Mutex<HashMap<String, std::sync::mpsc::Sender<String>>>>;

/// 随包携带的 pi 可执行文件：`<内核所在目录>/pi/pi.exe`（release 为 `<install>/bin/pi/pi.exe`）。
fn bundled_pi(exe: &Path) -> Option<PathBuf> {
    let candidate = exe.parent()?.join("pi").join("pi.exe");
    candidate.is_file().then_some(candidate)
}

pub struct CeobuddySession {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    /// 串行化请求，避免两条请求在内核侧交错（内核本身按行串行，这里再兜底）。
    order: Mutex<()>,
    waiters: Waiters,
    counter: AtomicU64,
}

impl CeobuddySession {
    pub fn spawn(exe: &Path, work_dir: &Path) -> Result<Arc<Self>, String> {
        let mut command = Command::new(exe);
        command
            .arg("serve")
            .current_dir(work_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // 安装包内置 pi：与内核同级的 bin/pi/pi.exe（NSIS resources 平铺）。存在才注入，
        // 让内核无需用户预装 pi；未随包时内核自身会回落 winget/PATH。
        if let Some(pi) = bundled_pi(exe) {
            command.env("PI_BIN", pi);
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("无法启动内核 {}：{error}", exe.display()))?;
        let stdin = child.stdin.take().ok_or("无法接管内核 stdin")?;
        let stdout = child.stdout.take().ok_or("无法接管内核 stdout")?;
        let stderr = child.stderr.take().ok_or("无法接管内核 stderr")?;
        let log_dir = work_dir.to_path_buf();
        std::thread::spawn(move || log_stderr(log_dir, stderr));
        let session = Arc::new(Self {
            child: Mutex::new(child),
            stdin: Mutex::new(stdin),
            order: Mutex::new(()),
            waiters: Arc::new(Mutex::new(HashMap::new())),
            counter: AtomicU64::new(1),
        });
        let reader = Arc::clone(&session);
        std::thread::spawn(move || reader.pump(stdout));
        Ok(session)
    }

    fn pump(self: Arc<Self>, stdout: std::process::ChildStdout) {
        let lines = BufReader::new(stdout).lines();
        for line in lines.flatten() {
            let text = line.trim();
            if text.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
                continue;
            };
            // ready 事件没有 id，直接丢弃；其余按 id 分发。
            let Some(id) = value.get("id").and_then(|id| id.as_str()) else {
                continue;
            };
            let waiter = self.waiters.lock().unwrap().remove(id);
            if let Some(waiter) = waiter {
                let _ = waiter.send(text.to_string());
            }
        }
    }

    pub fn is_running(&self) -> bool {
        match self.child.lock() {
            Ok(mut child) => matches!(child.try_wait(), Ok(None)),
            Err(_) => false,
        }
    }

    pub fn shutdown(&self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.waiters.lock().unwrap().clear();
    }

    pub fn request(&self, text: &str, timeout: Duration) -> KernelReply {
        let _guard = self.order.lock().unwrap();
        let id = format!("board-{}", self.counter.fetch_add(1, Ordering::SeqCst));
        let (sender, receiver) = std::sync::mpsc::channel();
        self.waiters.lock().unwrap().insert(id.clone(), sender);

        let payload = match serde_json::json!({ "id": id, "text": text }) {
            value => value.to_string(),
        };
        let written = {
            let mut stdin = match self.stdin.lock() {
                Ok(stdin) => stdin,
                Err(_) => {
                    self.waiters.lock().unwrap().remove(&id);
                    return KernelReply {
                        ok: false,
                        response: String::new(),
                        warning: None,
                        error: Some("内核 stdin 不可用".into()),
                    };
                }
            };
            writeln!(stdin, "{payload}").and_then(|_| stdin.flush())
        };
        if let Err(error) = written {
            self.waiters.lock().unwrap().remove(&id);
            return KernelReply {
                ok: false,
                response: String::new(),
                warning: None,
                error: Some(format!("内核请求发送失败：{error}")),
            };
        }

        match receiver.recv_timeout(timeout) {
            Ok(line) => parse_envelope(&line),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                self.waiters.lock().unwrap().remove(&id);
                KernelReply {
                    ok: false,
                    response: String::new(),
                    warning: None,
                    error: Some("内核响应超时".into()),
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                self.waiters.lock().unwrap().remove(&id);
                KernelReply {
                    ok: false,
                    response: String::new(),
                    warning: None,
                    error: Some("内核连接已断开".into()),
                }
            }
        }
    }
}

/// 内核 stderr 落盘到工作目录 kernel.log（release 无控制台，否则错误无处可查）。
fn log_stderr(dir: PathBuf, stderr: std::process::ChildStderr) {
    let Ok(file) = OpenOptions::new().create(true).append(true).open(dir.join("kernel.log")) else {
        return;
    };
    let mut file = std::io::BufWriter::new(file);
    for line in BufReader::new(stderr).lines().flatten() {
        let _ = writeln!(file, "{line}");
        let _ = file.flush();
    }
}

fn parse_envelope(line: &str) -> KernelReply {
    let envelope: KernelEnvelope = match serde_json::from_str(line) {
        Ok(envelope) => envelope,
        Err(error) => {
            return KernelReply {
                ok: false,
                response: String::new(),
                warning: None,
                error: Some(format!("内核响应无法解析：{error}")),
            }
        }
    };
    if envelope.ok {
        KernelReply {
            ok: true,
            response: envelope.response.unwrap_or_default(),
            warning: envelope.warning,
            error: None,
        }
    } else {
        KernelReply {
            ok: false,
            response: String::new(),
            warning: None,
            error: Some(envelope.error.unwrap_or_else(|| "内核未返回错误详情".into())),
        }
    }
}

/// 内核可执行文件：显式环境变量优先；release 用安装包内 `bin/ceobuddy.exe`，
/// 开发态回落到同级内核工程 `dist/ceobuddy.exe`。
pub fn resolve_kernel_exe(app: &tauri::AppHandle) -> CommandResult<PathBuf> {
    if let Ok(path) = std::env::var("CEOBUDDY_EXE") {
        if !path.trim().is_empty() {
            return Ok(PathBuf::from(path));
        }
    }
    if cfg!(debug_assertions) {
        let sibling = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ceobuddy/dist/ceobuddy.exe");
        if sibling.is_file() {
            return Ok(sibling);
        }
        return Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("bin/development/ceobuddy.exe"));
    }
    Ok(app.path().resource_dir().map_err(error)?.join("bin/ceobuddy.exe"))
}

/// 内核工作目录决定其 `data/`（记忆、pi-sessions、路由配置）位置：显式环境变量优先，
/// 否则使用应用数据目录下的 `ceobuddy-home`。
pub fn resolve_work_dir(app: &tauri::AppHandle) -> CommandResult<PathBuf> {
    if let Ok(dir) = std::env::var("CEOBUDDY_WORK_DIR") {
        if !dir.trim().is_empty() {
            return Ok(PathBuf::from(dir));
        }
    }
    Ok(app.path().app_data_dir().map_err(error)?.join("ceobuddy-home"))
}

pub(crate) fn session(
    app: &tauri::AppHandle,
    state: &AppState,
) -> CommandResult<Arc<CeobuddySession>> {
    if let Some(session) = state.kernel.lock().unwrap().clone() {
        if session.is_running() {
            return Ok(session);
        }
    }
    let exe = resolve_kernel_exe(app)?;
    if !exe.is_file() {
        return Err(format!(
            "未找到 CEOBuddy 内核（{}）；请设置 CEOBUDDY_EXE 或重新安装包含内核的安装包",
            exe.display()
        ));
    }
    let work_dir = resolve_work_dir(app)?;
    if !work_dir.is_dir() {
        std::fs::create_dir_all(&work_dir).map_err(error)?;
    }
    let session = CeobuddySession::spawn(&exe, &work_dir)?;
    *state.kernel.lock().unwrap() = Some(session.clone());
    Ok(session)
}

pub(crate) fn shutdown<R: tauri::Runtime>(state: &AppState<R>) {
    if let Some(session) = state.kernel.lock().unwrap().take() {
        session.shutdown();
    }
}

#[tauri::command]
pub async fn kernel_chat(
    text: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<KernelReply> {
    let session = session(&app, &state)?;
    let reply = tauri::async_runtime::spawn_blocking(move || {
        session.request(&text, REQUEST_TIMEOUT)
    })
    .await
    .map_err(error)?;
    Ok(reply)
}

#[tauri::command]
pub fn kernel_status(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<KernelStatus> {
    let exe = resolve_kernel_exe(&app)?;
    let work_dir = resolve_work_dir(&app)?;
    let running = state
        .kernel
        .lock()
        .unwrap()
        .as_ref()
        .map(|session| session.is_running())
        .unwrap_or(false);
    Ok(KernelStatus {
        available: exe.is_file(),
        exe: exe.display().to_string(),
        work_dir: work_dir.display().to_string(),
        running,
        error: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_success_and_failure_envelopes() {
        let ok = parse_envelope(r#"{"id":"a","ok":true,"response":"结论：可以","warning":null}"#);
        assert!(ok.ok);
        assert_eq!(ok.response, "结论：可以");
        let failed = parse_envelope(r#"{"id":"a","ok":false,"error":"内核仅返回工具调用"}"#);
        assert!(!failed.ok);
        assert!(failed.error.unwrap().contains("工具调用"));
    }
}
