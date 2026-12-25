//! DLP 加密文件桥接：doc/xls/ppt 用隐藏常驻 WPS COM 读正文（无窗口）；
//! PDF 交给 DLP 白名单里的解释器直读明文（WPS PDF 没有 COM 接口）。
//! 只把正文读进内存（不落盘明文），回调给转换层当作普通正文发布。
//! shortcut: Office 仅 Windows 且装有 WPS 可用；PDF 需要某个解释器在 DLP 白名单里。

use anyhow::{anyhow, bail, Context, Result};
use std::path::Path;

pub const IDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
const WINDOW: usize = 8192;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WORKER_SCRIPT: &str = include_str!("dlp_worker.ps1");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sniff {
    Plain,
    Encrypted,
    Unknown,
}

pub fn enabled() -> bool {
    !matches!(
        std::env::var("SAG_DLP_BRIDGE").ok().as_deref(),
        Some("0") | Some("off") | Some("OFF") | Some("false")
    )
}

fn forced() -> bool {
    matches!(std::env::var("SAG_DLP_FORCE").ok().as_deref(), Some("1"))
}

#[derive(Clone, Copy)]
enum Format {
    Zip,
    Ole,
    Pdf,
    Rtf,
    Text,
}

fn format_of(path: &Path) -> Option<Format> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" | "epub" => Format::Zip,
        "doc" | "xls" | "ppt" => Format::Ole,
        "rtf" => Format::Rtf,
        "pdf" => Format::Pdf,
        "txt" | "md" | "markdown" | "csv" | "tsv" | "json" | "log" | "xml" | "html" | "htm" => Format::Text,
        _ => return None,
    })
}

/// 用文件头判断是否被 DLP 包装：结构不符或文本混入控制字节即视为密文。
pub fn sniff_bytes(path: &Path, head: &[u8]) -> Sniff {
    if head.is_empty() {
        return Sniff::Plain;
    }
    let Some(format) = format_of(path) else { return Sniff::Unknown };
    match format {
        Format::Pdf => {
            if head.starts_with(b"%PDF") { Sniff::Plain } else { Sniff::Encrypted }
        }
        Format::Zip => {
            if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
                Sniff::Plain
            } else {
                Sniff::Encrypted
            }
        }
        Format::Ole => {
            if head.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
                Sniff::Plain
            } else {
                Sniff::Encrypted
            }
        }
        Format::Rtf => {
            if head.starts_with(b"{\\rtf") { Sniff::Plain } else { Sniff::Encrypted }
        }
        Format::Text => {
            if head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]) {
                return Sniff::Plain;
            }
            let control = head
                .iter()
                .filter(|b| **b == 0 || **b < 0x09 || (**b >= 0x0E && **b < 0x20))
                .count();
            if control * 100 > head.len() { Sniff::Encrypted } else { Sniff::Plain }
        }
    }
}

pub fn sniff(path: &Path) -> Sniff {
    let mut head = [0u8; WINDOW];
    match std::fs::File::open(path).and_then(|mut file| std::io::Read::read(&mut file, &mut head)) {
        Ok(read) => sniff_bytes(path, &head[..read]),
        Err(_) => Sniff::Unknown,
    }
}

pub fn should_bridge(path: &Path) -> bool {
    if !cfg!(windows) || !enabled() {
        return false;
    }
    forced() || sniff(path) == Sniff::Encrypted
}

pub fn should_bridge_bytes(path: &Path, bytes: &[u8]) -> bool {
    if !cfg!(windows) || !enabled() {
        return false;
    }
    forced() || sniff_bytes(path, &bytes[..bytes.len().min(WINDOW)]) == Sniff::Encrypted
}

/// 需要桥接时把正文写进 output 并返回 true；明文返回 false 交给常规引擎。
pub fn route(source: &Path, output: &Path) -> Result<bool> {
    route_with(source, output, should_bridge(source))
}

pub fn route_with(source: &Path, output: &Path, bridge: bool) -> Result<bool> {
    if !bridge {
        return Ok(false);
    }
    let text = extract(source)?;
    if text.trim().is_empty() {
        bail!("DLP 桥接提取结果为空");
    }
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(output, &text)?;
    Ok(true)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Child, ChildStdin, Command, Stdio};
    use std::sync::mpsc::{self, RecvTimeoutError, Receiver};
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    pub struct Worker {
        child: Child,
        stdin: ChildStdin,
        lines: Receiver<Option<String>>,
        pub last_used: Instant,
    }

    impl Worker {
        pub fn spawn() -> Result<Worker> {
            let temp = std::env::temp_dir();
            let script = temp.join("sag-dlp-worker.ps1");
            std::fs::write(&script, WORKER_SCRIPT).context("写入 DLP 桥脚本失败")?;
            let mut command = Command::new("powershell.exe");
            command
                .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(&script)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            use std::os::windows::process::CommandExt;
            command.creation_flags(CREATE_NO_WINDOW);
            let mut child = command.spawn().context("启动 WPS 桥接进程失败")?;
            let stdin = child.stdin.take().ok_or_else(|| anyhow!("桥接进程无 stdin"))?;
            let stdout = child.stdout.take().ok_or_else(|| anyhow!("桥接进程无 stdout"))?;
            let (tx, lines) = mpsc::channel();
            std::thread::Builder::new()
                .name("dlp-reader".into())
                .spawn(move || {
                    for line in BufReader::new(stdout).lines() {
                        let Ok(line) = line else { break };
                        if tx.send(Some(line)).is_err() {
                            return;
                        }
                    }
                    let _ = tx.send(None);
                })?;
            Ok(Worker { child, stdin, lines, last_used: Instant::now() })
        }

        pub fn request(&mut self, path: &Path) -> Result<String> {
            let line = serde_json::json!({ "path": path.to_string_lossy() }).to_string();
            self.stdin.write_all(line.as_bytes())?;
            self.stdin.write_all(b"\n")?;
            self.stdin.flush()?;
            let reply = match self.lines.recv_timeout(REQUEST_TIMEOUT) {
                Ok(Some(reply)) => reply,
                Ok(None) => bail!("WPS 桥接进程已退出"),
                Err(RecvTimeoutError::Timeout) => bail!("WPS 桥接超时"),
                Err(RecvTimeoutError::Disconnected) => bail!("WPS 桥接进程已退出"),
            };
            let value: serde_json::Value =
                serde_json::from_str(&reply).context("桥接回复不是 JSON")?;
            if value["ok"].as_bool() == Some(true) {
                Ok(value["text"].as_str().unwrap_or_default().to_owned())
            } else {
                bail!("{}", value["error"].as_str().unwrap_or("WPS 提取失败"))
            }
        }

        pub fn kill(&mut self) {
            let pid = self.child.id().to_string();
            let mut command = Command::new("taskkill");
            command
                .args(["/PID", &pid, "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            use std::os::windows::process::CommandExt;
            command.creation_flags(CREATE_NO_WINDOW);
            let _ = command.status();
            let _ = self.child.kill();
            let _ = self.child.wait();
        }

        pub fn quit(mut self) {
            let _ = self.stdin.write_all(b"{\"cmd\":\"quit\"}\n");
            let _ = self.stdin.flush();
            let deadline = Instant::now() + std::time::Duration::from_secs(3);
            while Instant::now() < deadline {
                match self.lines.recv_timeout(std::time::Duration::from_millis(200)) {
                    Ok(Some(_)) => break,
                    Ok(None) | Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => continue,
                }
            }
            self.kill();
        }
    }

    static SLOT: OnceLock<Mutex<Option<Worker>>> = OnceLock::new();
    static REAPER: OnceLock<()> = OnceLock::new();

    pub(super) fn slot() -> &'static Mutex<Option<Worker>> {
        SLOT.get_or_init(|| Mutex::new(None))
    }

    fn reap() {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            let Ok(mut guard) = slot().lock() else { return };
            let idle = guard.as_ref().is_some_and(|w| w.last_used.elapsed() >= IDLE_TIMEOUT);
            if idle {
                if let Some(worker) = guard.take() {
                    worker.quit();
                }
            }
        }
    }

    const PARSE_BUDGET_BYTES: usize = 512 * 1024 * 1024;
    const PARSE_COUNT_LIMIT: usize = 4;

    fn budget_state() -> &'static (Mutex<(usize, usize)>, std::sync::Condvar) {
        static STATE: OnceLock<(Mutex<(usize, usize)>, std::sync::Condvar)> = OnceLock::new();
        STATE.get_or_init(|| (Mutex::new((0, 0)), std::sync::Condvar::new()))
    }

    struct ParseBudget(usize);

    impl Drop for ParseBudget {
        fn drop(&mut self) {
            let (lock, ready) = budget_state();
            let mut state = lock.lock().unwrap_or_else(|error| error.into_inner());
            state.0 = state.0.saturating_sub(self.0);
            state.1 = state.1.saturating_sub(1);
            ready.notify_all();
        }
    }

    // Bounded parallelism and memory: four huge PDFs in flight can otherwise
    // hold a gigabyte of buffers at once on a bulk import.
    fn parse_budget(bytes: usize) -> ParseBudget {
        let (lock, ready) = budget_state();
        let charge = bytes.min(PARSE_BUDGET_BYTES);
        let mut state = lock.lock().unwrap_or_else(|error| error.into_inner());
        while state.1 >= PARSE_COUNT_LIMIT || (state.0 > 0 && state.0 + charge > PARSE_BUDGET_BYTES) {
            state = ready.wait(state).unwrap_or_else(|error| error.into_inner());
        }
        state.0 += charge;
        state.1 += 1;
        ParseBudget(charge)
    }

    fn parse_pdf_bytes(bytes: &[u8]) -> Result<String> {
        let _budget = parse_budget(bytes.len());
        let extraction =
            pdf_inspector::extract_pages_markdown_mem(bytes, None).context("解析 PDF 失败")?;
        let text = extraction
            .pages
            .into_iter()
            .map(|page| page.markdown)
            .collect::<Vec<_>>()
            .join("
");
        if text.trim().is_empty() {
            bail!("PDF 未取到正文");
        }
        Ok(text)
    }

    /// 明文 PDF 进程内解析；DLP 密文找一个 DLP 白名单解释器读出明文 PDF 字节。
    pub fn extract_pdf(path: &Path) -> Result<String> {
        let bytes = std::fs::read(path).context("读取 PDF 失败")?;
        if bytes.starts_with(b"%PDF") {
            return parse_pdf_bytes(&bytes);
        }
        let plain = plain_pdf_bytes(path)?;
        parse_pdf_bytes(&plain)
    }

    fn reader_cache_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("com.sag.desktop").join("dlp_pdf_reader.json")
    }

    fn fingerprint(path: &Path) -> Option<String> {
        let meta = std::fs::metadata(path).ok()?;
        let mtime = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
        Some(format!("{}:{}", meta.len(), mtime))
    }

    pub(super) fn load_reader_cache(file: &Path) -> Option<PathBuf> {
        let raw = std::fs::read_to_string(file).ok()?;
        let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
        let exe = PathBuf::from(value.get("exe")?.as_str()?);
        let fp = value.get("fp")?.as_str()?;
        (fingerprint(&exe).as_deref() == Some(fp)).then_some(exe)
    }

    pub(super) fn save_reader_cache(file: &Path, exe: &Path) -> Option<()> {
        let fp = fingerprint(exe)?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).ok()?;
        }
        let body = serde_json::json!({ "exe": exe.to_string_lossy(), "fp": fp });
        std::fs::write(file, body.to_string()).ok()
    }

    fn push_candidate(out: &mut Vec<PathBuf>, path: PathBuf) {
        if path.is_file() && !out.contains(&path) {
            out.push(path);
        }
    }

    fn find_in_path(name: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(format!("{name}.exe"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    fn push_versioned_python(dir: &Path, prefix: &str, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        entries.sort();
        for entry in entries {
            let Some(name) = entry.file_name().and_then(|name| name.to_str()) else { continue };
            if name.starts_with(prefix) {
                push_candidate(out, entry.join("python.exe"));
            }
        }
    }

    pub(super) fn reader_candidates() -> Vec<PathBuf> {
        let mut out = Vec::new();
        for key in ["SAG_DLP_READER", "SAG_DLP_PYTHON"] {
            let Ok(value) = std::env::var(key) else { continue };
            for part in value.split(';') {
                let path = part.trim().trim_matches('"');
                if !path.is_empty() {
                    push_candidate(&mut out, PathBuf::from(path));
                }
            }
        }
        for name in ["python", "python3", "py"] {
            if let Some(path) = find_in_path(name) {
                push_candidate(&mut out, path);
            }
        }
        if let Some(home) = std::env::var_os("USERPROFILE") {
            let home = PathBuf::from(home);
            push_versioned_python(&home.join("Python"), "Python", &mut out);
            push_candidate(&mut out, home.join("miniconda3").join("python.exe"));
            push_candidate(&mut out, home.join("anaconda3").join("python.exe"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            push_versioned_python(
                &PathBuf::from(local).join("Programs").join("Python"),
                "Python",
                &mut out,
            );
        }
        if let Some(program_files) = std::env::var_os("PROGRAMFILES") {
            push_versioned_python(&PathBuf::from(program_files), "Python", &mut out);
        }
        push_versioned_python(Path::new("C:\\"), "Python", &mut out);
        if let Some(program_data) = std::env::var_os("PROGRAMDATA") {
            let program_data = PathBuf::from(program_data);
            push_candidate(&mut out, program_data.join("miniconda3").join("python.exe"));
            push_candidate(&mut out, program_data.join("anaconda3").join("python.exe"));
        }
        out
    }

    pub(super) fn read_with_reader(exe: &Path, path: &Path) -> Option<Vec<u8>> {
        let mut command = Command::new(exe);
        command
            .args([
                "-c",
                "import sys;sys.stdout.buffer.write(open(sys.argv[1],'rb').read())",
            ])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
        let mut child = command.spawn().ok()?;
        let mut stdout = child.stdout.take()?;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut data = Vec::new();
            let _ = std::io::Read::read_to_end(&mut stdout, &mut data);
            let _ = tx.send(data);
        });
        let deadline = Instant::now() + Duration::from_secs(30);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {}
                Err(_) => break None,
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                break None;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let data = rx.recv_timeout(Duration::from_secs(2)).ok()?;
        if status?.success() && data.starts_with(b"%PDF") {
            Some(data)
        } else {
            None
        }
    }

    fn plain_pdf_bytes(path: &Path) -> Result<Vec<u8>> {
        let cache = reader_cache_path();
        let mut tried = Vec::new();
        if let Some(exe) = load_reader_cache(&cache) {
            if let Some(data) = read_with_reader(&exe, path) {
                return Ok(data);
            }
            tried.push(exe.to_string_lossy().into_owned());
        }
        for exe in reader_candidates() {
            let label = exe.to_string_lossy().into_owned();
            if tried.contains(&label) {
                continue;
            }
            if let Some(data) = read_with_reader(&exe, path) {
                save_reader_cache(&cache, &exe);
                return Ok(data);
            }
            tried.push(label);
        }
        let me = std::env::current_exe()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| "sag.exe".into());
        bail!(
            "DLP 加密 PDF 无法直接读取（当前进程和 {} 个候选解释器读到的都是密文）。请让 IT 把 {} 加入 DLP 信任名单，或用 WPS 手动另存为 PDF/DOCX 后再导入",
            tried.len(),
            me
        )
    }

    pub fn extract(path: &Path) -> Result<String> {
        let mut guard = slot().lock().map_err(|_| anyhow!("DLP 桥接锁失效"))?;
        if guard.is_none() {
            *guard = Some(Worker::spawn()?);
            if REAPER.set(()).is_ok() {
                let _ = std::thread::Builder::new().name("dlp-reaper".into()).spawn(reap);
            }
        }
        let worker = guard.as_mut().unwrap();
        worker.last_used = Instant::now();
        match worker.request(path) {
            Ok(text) => Ok(text),
            Err(first) => {
                if let Some(mut dead) = guard.take() {
                    dead.kill();
                }
                let mut fresh = Worker::spawn().context("重启 WPS 桥接失败")?;
                fresh.last_used = Instant::now();
                let result = fresh.request(path);
                *guard = Some(fresh);
                result.map_err(|second| anyhow!("{first:#}; 重试: {second:#}"))
            }
        }
    }
}

#[cfg(windows)]
pub fn extract(path: &Path) -> Result<String> {
    let is_pdf = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if is_pdf {
        imp::extract_pdf(path)
    } else {
        imp::extract(path)
    }
}

#[cfg(not(windows))]
pub fn extract(_path: &Path) -> Result<String> {
    bail!("DLP 桥接仅支持 Windows")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn sniff_plain_documents() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(sniff(&sample(dir.path(), "a.pdf", b"%PDF-1.7 ...")), Sniff::Plain);
        assert_eq!(sniff(&sample(dir.path(), "a.docx", b"PK\x03\x04rest")), Sniff::Plain);
        assert_eq!(sniff(&sample(dir.path(), "a.xlsx", b"PK\x03\x04rest")), Sniff::Plain);
        assert_eq!(
            sniff(&sample(dir.path(), "a.doc", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0])),
            Sniff::Plain
        );
        assert_eq!(sniff(&sample(dir.path(), "a.txt", "中文段落\nhello".as_bytes())), Sniff::Plain);
        assert_eq!(sniff(&sample(dir.path(), "a.rtf", b"{\\rtf1 ...")), Sniff::Plain);
    }

    #[test]
    fn sniff_encrypted_documents() {
        let dir = tempfile::tempdir().unwrap();
        let enc: Vec<u8> = (0..4096).map(|i| (i * 37 + 11) as u8).collect();
        assert_eq!(sniff(&sample(dir.path(), "a.pdf", &enc)), Sniff::Encrypted);
        assert_eq!(sniff(&sample(dir.path(), "a.docx", &enc)), Sniff::Encrypted);
        assert_eq!(sniff(&sample(dir.path(), "a.xlsx", &enc)), Sniff::Encrypted);
        assert_eq!(sniff(&sample(dir.path(), "a.txt", &enc)), Sniff::Encrypted);
        assert_eq!(sniff(&sample(dir.path(), "a.bin", &enc)), Sniff::Unknown);
    }

    #[test]
    fn sniff_text_edge_cases() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(sniff(&sample(dir.path(), "empty.txt", b"")), Sniff::Plain);
        assert_eq!(sniff(&sample(dir.path(), "utf16.txt", &[0xFF, 0xFE, b'a', 0, b'b', 0])), Sniff::Plain);
        assert_eq!(sniff(&sample(dir.path(), "bin.txt", b"hello\x00world\x01")), Sniff::Encrypted);
    }

    fn fixture_script(dir: &Path, kind: &str, name: &str, marker: &str) -> PathBuf {
        let script = dir.join("make-fixture.ps1");
        std::fs::write(
            &script,
            r#"
$kind = $args[0]; $path = $args[1]; $marker = $args[2]
if ($kind -eq 'docx') {
  $app = New-Object -ComObject KWPS.Application
  $app.Visible = $false; $app.DisplayAlerts = 0
  $doc = $app.Documents.Add()
  $doc.Content.Text = $marker
  $doc.SaveAs($path, 16)
  $doc.Close(0); $app.Quit(0)
} elseif ($kind -eq 'xlsx') {
  $app = New-Object -ComObject KET.Application
  $app.Visible = $false; $app.DisplayAlerts = $false
  $book = $app.Workbooks.Add()
  $book.Worksheets.Item(1).Cells.Item(1,1).Value2 = $marker
  $book.SaveAs($path, 51)
  $book.Close($false); $app.Quit()
}
"#,
        )
        .unwrap();
        let status = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .args([kind, dir.join(name).to_str().unwrap(), marker])
            .status()
            .unwrap();
        assert!(status.success(), "创建夹具失败：{name}");
        dir.join(name)
    }

    #[test]
    fn route_skips_plain_and_writes_forced_text() {
        let dir = tempfile::tempdir().unwrap();
        let plain = sample(dir.path(), "plain.docx", b"PK\x03\x04not-a-real-docx");
        let out = dir.path().join("out.md");
        assert!(!route_with(&plain, &out, false).unwrap());
        assert!(!out.exists());

        let txt = sample(dir.path(), "doc.txt", "SAG-ROUTE 中文段落".as_bytes());
        let out2 = dir.path().join("out2.md");
        if cfg!(windows) {
            assert!(route_with(&txt, &out2, true).unwrap());
            assert!(std::fs::read_to_string(&out2).unwrap().contains("SAG-ROUTE"));
        }
    }

    #[cfg(windows)]
    #[test]
    fn worker_protocol_reports_unsupported_without_hang() {
        let dir = tempfile::tempdir().unwrap();
        let bin = sample(dir.path(), "a.bin", b"whatever");
        let started = std::time::Instant::now();
        let error = extract(&bin).unwrap_err();
        assert!(error.to_string().contains("unsupported") || error.to_string().contains("JSON"), "{error:#}");
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
        assert!(extract(&bin).is_err(), "错误后 worker 仍需存活响应");
    }

    #[cfg(windows)]
    #[test]
    fn worker_restarts_after_idle_quit() {
        {
            let mut guard = imp::slot().lock().unwrap();
            if let Some(worker) = guard.take() {
                worker.quit();
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let bin = sample(dir.path(), "a.bin", b"whatever");
        assert!(extract(&bin).is_err());
    }

    #[cfg(windows)]
    fn minimal_pdf(text: &str) -> Vec<u8> {
        let content = format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET");
        let mut objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        let mut pdf = String::from("%PDF-1.4\n");
        let mut offsets = vec![0usize];
        for (i, body) in objs.iter_mut().enumerate() {
            offsets.push(pdf.len());
            pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", i + 1, body));
        }
        let xref = pdf.len();
        pdf.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
        for offset in offsets.iter().skip(1) {
            pdf.push_str(&format!("{:010} 00000 n \n", offset));
        }
        pdf.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", objs.len() + 1, xref));
        pdf.into_bytes()
    }

    #[cfg(windows)]
    #[test]
    fn wps_extracts_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let pdf = sample(dir.path(), "sample.pdf", &minimal_pdf("HELLO-PDF-SAG"));
        let text = extract(&pdf).unwrap();
        assert!(text.contains("HELLO-PDF-SAG"), "got: {text}");
    }

    #[cfg(windows)]
    #[test]
    fn plaintext_reader_channel_reads_pdf_bytes() {
        let Some(exe) = imp::reader_candidates().into_iter().next() else { return };
        let dir = tempfile::tempdir().unwrap();
        let pdf = sample(dir.path(), "plain.pdf", &minimal_pdf("READER-PDF"));
        let bytes = imp::read_with_reader(&exe, &pdf).expect("reader should read plain pdf");
        assert!(bytes.starts_with(b"%PDF"));
    }

    #[cfg(windows)]
    #[test]
    fn reader_cache_roundtrip_rejects_changed_binary() {
        let dir = tempfile::tempdir().unwrap();
        let exe = sample(dir.path(), "reader.exe", b"v1");
        let cache = dir.path().join("reader.json");
        imp::save_reader_cache(&cache, &exe);
        assert_eq!(imp::load_reader_cache(&cache), Some(exe.clone()));
        std::fs::write(&exe, b"v2-changed").unwrap();
        assert_eq!(imp::load_reader_cache(&cache), None);
    }

    #[cfg(windows)]
    #[test]
    fn wps_extracts_txt() {
        let dir = tempfile::tempdir().unwrap();
        let txt = sample(dir.path(), "sample.txt", "SAG-DLP-标记 中文段落\nsecond line".as_bytes());
        let text = extract(&txt).unwrap();
        assert!(text.contains("SAG-DLP-标记") && text.contains("second line"), "got: {text}");
    }

    #[cfg(windows)]
    #[test]
    fn wps_extracts_docx_and_xlsx() {
        let dir = tempfile::tempdir().unwrap();
        let docx = fixture_script(dir.path(), "docx", "sample.docx", "SAG-DOCX-标记");
        let text = extract(&docx).unwrap();
        assert!(text.contains("SAG-DOCX-标记"), "got: {text}");

        let xlsx = fixture_script(dir.path(), "xlsx", "sample.xlsx", "SAG-XLSX-标记");
        let text = extract(&xlsx).unwrap();
        assert!(text.contains("SAG-XLSX-标记"), "got: {text}");
    }
}
