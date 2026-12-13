//! Windows system OCR fallback for sparse scanned PDF pages.
//!
//! Only pages that `pdf-inspector` marks as needing OCR are rendered and
//! recognized. Text-layer pages stay on the existing parser output and both
//! streams are merged in original page order with the usual page markers.
use anyhow::{bail, Context, Result};
use sag_protocol::{
    types::{DocumentParser, LocalOcr, Settings},
    ConversionSegment, DoclingProfile,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
#[cfg(not(test))]
use std::sync::OnceLock;

use super::Attempt;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(not(target_os = "windows"))]
mod stub;

const MAX_LOCAL_OCR_PAGES: usize = 20;
const MAX_PURE_SCAN_PAGES: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PageText {
    /// 1-based page number in the source PDF.
    pub page: u32,
    pub markdown: String,
    pub needs_ocr: bool,
}

pub(crate) trait PageSource {
    fn pages(&self) -> Result<Vec<PageText>>;
    fn render(&self, page: u32) -> Result<Vec<u8>>;
}

pub(crate) trait Recognizer {
    fn recognize(&self, png: &[u8], checkpoint: &dyn Fn() -> Result<()>) -> Result<String>;
    fn name(&self) -> &'static str;
    fn language_identity(&self) -> String {
        "auto".into()
    }
}

pub(crate) struct PdfPageSource {
    path: PathBuf,
    bytes: Vec<u8>,
}

impl PdfPageSource {
    pub(crate) fn new(path: &Path) -> Result<Self> {
        Ok(Self {
            path: path.to_path_buf(),
            bytes: fs::read(path)?,
        })
    }
}

impl PageSource for PdfPageSource {
    fn pages(&self) -> Result<Vec<PageText>> {
        let extraction = pdf_inspector::extract_pages_markdown_mem(&self.bytes, None)?;
        Ok(extraction
            .pages
            .into_iter()
            .map(|page| PageText {
                page: page.page + 1,
                needs_ocr: page.needs_ocr,
                markdown: page.markdown,
            })
            .collect())
    }

    fn render(&self, page: u32) -> Result<Vec<u8>> {
        #[cfg(test)]
        if let Some(render) = TEST_RENDER
            .lock()
            .expect("test render mutex poisoned")
            .clone()
        {
            return render(page);
        }
        super::pdf_render::render_page_png(&self.path, page.saturating_sub(1) as usize)
            .map(|(png, _)| png)
    }
}

#[derive(Debug)]
pub(crate) enum Outcome {
    Converted,
    Fallback,
    TooManyPages { pages: usize, total: usize },
    Unsupported,
}

pub(crate) fn system_recognizer() -> Box<dyn Recognizer> {
    #[cfg(test)]
    if let Some(recognize) = TEST_RECOGNIZER
        .lock()
        .expect("test OCR mutex poisoned")
        .clone()
    {
        return Box::new(TestRecognizer(recognize));
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::SystemRecognizer::new())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Box::new(stub::SystemRecognizer)
    }
}

#[cfg(test)]
type TestRecognize = std::sync::Arc<dyn Fn(&[u8]) -> Result<String> + Send + Sync>;

#[cfg(test)]
type TestRender = std::sync::Arc<dyn Fn(u32) -> Result<Vec<u8>> + Send + Sync>;

#[cfg(test)]
static TEST_RECOGNIZER: std::sync::Mutex<Option<TestRecognize>> = std::sync::Mutex::new(None);

#[cfg(test)]
static TEST_RENDER: std::sync::Mutex<Option<TestRender>> = std::sync::Mutex::new(None);

#[cfg(test)]
static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Serialize tests that install process-wide OCR fakes.
#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    TEST_LOCK.lock().expect("test OCR lock poisoned")
}

#[cfg(test)]
pub(crate) struct TestRecognizerGuard;

#[cfg(test)]
impl Drop for TestRecognizerGuard {
    fn drop(&mut self) {
        *TEST_RECOGNIZER.lock().expect("test OCR mutex poisoned") = None;
    }
}

/// Install a fake recognizer for one store-level test. The returned guard
/// clears it on drop, so tests that do not touch this hook stay unaffected.
#[cfg(test)]
pub(crate) fn set_test_recognizer(
    recognize: impl Fn(&[u8]) -> Result<String> + Send + Sync + 'static,
) -> TestRecognizerGuard {
    *TEST_RECOGNIZER.lock().expect("test OCR mutex poisoned") = Some(std::sync::Arc::new(recognize));
    TestRecognizerGuard
}

#[cfg(test)]
pub(crate) struct TestRenderGuard;

#[cfg(test)]
impl Drop for TestRenderGuard {
    fn drop(&mut self) {
        *TEST_RENDER.lock().expect("test render mutex poisoned") = None;
    }
}

/// Avoid loading the real PDFium library in unit tests; page detection still
/// goes through `pdf-inspector` on the supplied PDF.
#[cfg(test)]
pub(crate) fn set_test_render(
    render: impl Fn(u32) -> Result<Vec<u8>> + Send + Sync + 'static,
) -> TestRenderGuard {
    *TEST_RENDER.lock().expect("test render mutex poisoned") = Some(std::sync::Arc::new(render));
    TestRenderGuard
}

#[cfg(test)]
struct TestRecognizer(TestRecognize);

#[cfg(test)]
impl Recognizer for TestRecognizer {
    fn recognize(&self, png: &[u8], _checkpoint: &dyn Fn() -> Result<()>) -> Result<String> {
        (self.0)(png)
    }

    fn name(&self) -> &'static str {
        "test"
    }

    fn language_identity(&self) -> String {
        "test".into()
    }
}

/// Whether this source may use the Windows system OCR fallback.
pub(crate) fn enabled(
    source: &Path,
    settings: &Settings,
    docling: &crate::docling::Docling,
) -> bool {
    configured(source, settings) && !docling.has_profile(DoclingProfile::Documents)
}

pub(super) fn configured(source: &Path, settings: &Settings) -> bool {
    cfg!(windows)
        && !matches!(settings.local_ocr, Some(LocalOcr::Off))
        && source
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
        && settings.document_parser != Some(DocumentParser::Vision)
}

/// A completed result remains usable when OCR is turned off or Docling is installed.
pub(crate) fn matches_cached_hash(source: &Path, settings: &Settings, hash: &str) -> bool {
    hash.starts_with("local-ocr-v1:")
        && source.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
        && settings.document_parser != Some(DocumentParser::Vision)
        && hash.rsplit_once(':').is_some_and(|(backend, _)| backend == identity())
}

/// Identity of the local OCR backend, used as a conversion cache prefix.
pub(crate) fn identity() -> String {
    #[cfg(not(test))]
    {
        static IDENTITY: OnceLock<String> = OnceLock::new();
        return IDENTITY.get_or_init(compute_identity).clone();
    }
    #[cfg(test)]
    {
        // Tests may swap the fake recognizer, so do not cache its identity.
        compute_identity()
    }
}

fn compute_identity() -> String {
    let recognizer = system_recognizer();
    format!(
        "local-ocr-v1:system:{}:{}:{}",
        std::env::consts::OS,
        recognizer.name(),
        recognizer.language_identity()
    )
}

pub(crate) fn source_hash(content_hash: &str, identity: &str) -> String {
    format!("{identity}:{content_hash}")
}

/// Only fall back for failures that another local OCR attempt can plausibly
/// solve. Cancellation, memory limits and source I/O failures are terminal.
pub(crate) fn should_try(error: &anyhow::Error) -> bool {
    if error.is::<crate::docling::ComponentMissing>() || crate::conversion::component_missing(error) {
        return true;
    }
    // `EngineFailures` only treats a file as component-missing when every
    // engine reported a missing component. A failed cloud engine (for example
    // MinerU losing its network) must not hide the fact that the local engines
    // still have no OCR backend. Any non-resource all-engine failure is
    // therefore eligible for the local fallback; cancellation and memory
    // limits remain terminal.
    if error.downcast_ref::<super::EngineFailures>().is_some()
        && !crate::conversion::resource_failure(error)
    {
        return true;
    }
    match error.downcast_ref::<crate::process_supervisor::Failure>() {
        Some(failure) => matches!(
            failure.kind,
            crate::process_supervisor::FailureKind::Compatibility
                | crate::process_supervisor::FailureKind::Timeout
                | crate::process_supervisor::FailureKind::Exit
                | crate::process_supervisor::FailureKind::Signal
                | crate::process_supervisor::FailureKind::Spawn
        ),
        None => false,
    }
}

/// Try the system OCR fallback for a PDF. The caller owns the staged output
/// path; on success it contains complete Markdown and can be published through
/// the normal atomic conversion path.
pub(crate) fn convert_pdf(
    source: &Path,
    staged: &Path,
    settings: &Settings,
    cancel: &impl Fn() -> bool,
    report: impl FnMut(Attempt),
) -> Result<Outcome> {
    if matches!(settings.local_ocr, Some(LocalOcr::Off)) {
        return Ok(Outcome::Fallback);
    }
    if !cfg!(windows) {
        return Ok(Outcome::Unsupported);
    }
    let page_source = PdfPageSource::new(source)?;
    let recognizer = system_recognizer();
    convert_with(
        &page_source,
        recognizer.as_ref(),
        staged,
        settings,
        cancel,
        report,
    )
}

fn convert_with(
    source: &dyn PageSource,
    recognizer: &dyn Recognizer,
    staged: &Path,
    settings: &Settings,
    cancel: &impl Fn() -> bool,
    mut report: impl FnMut(Attempt),
) -> Result<Outcome> {
    let started = Instant::now();
    let deadline = Duration::from_secs(settings.runtime.anydoc_timeout_secs);
    let checkpoint = || {
        anyhow::ensure!(!cancel(), "已停止转换，未发布输出");
        anyhow::ensure!(started.elapsed() < deadline, "本地 OCR 超时");
        Ok(())
    };
    checkpoint()?;
    let pages = source.pages()?;
    checkpoint()?;
    let total = pages.len();
    if total == 0 {
        return Ok(Outcome::Fallback);
    }
    let ocr_count = pages.iter().filter(|page| page.needs_ocr).count();
    if ocr_count == 0 {
        return Ok(Outcome::Fallback);
    }
    if ocr_count > MAX_LOCAL_OCR_PAGES
        || (ocr_count == total && total > MAX_PURE_SCAN_PAGES)
    {
        return Ok(Outcome::TooManyPages {
            pages: ocr_count,
            total,
        });
    }

    let limit = settings
        .runtime
        .conversion_output_mib
        .min(settings.runtime.max_decoded_text_mib)
        * 1024
        * 1024;
    let mut body = String::new();
    let mut current = 0usize;

    for page in pages {
        checkpoint()?;
        current += 1;
        report(Attempt {
            segment_status: None,
            segment: Some(ConversionSegment {
                current,
                total,
                start_page: page.page,
                end_page: page.page,
            }),
            phase: Some("ocr".into()),
            engine: "Local OCR".into(),
            elapsed_ms: 0,
            error: None,
        });

        let text = if page.needs_ocr {
            let image = source
                .render(page.page)
                .with_context(|| format!("本地 OCR 第 {} 页渲染失败", page.page))?;
            checkpoint()?;
            let text = recognizer
                .recognize(&image, &checkpoint)
                .with_context(|| format!("本地 OCR 第 {} 页识别失败", page.page))?;
            let text = sanitize_ocr_text(&text);
            if text.trim().is_empty() {
                bail!("本地 OCR 第 {} 页未识别出文字", page.page);
            }
            text
        } else {
            page.markdown
        };

        if !text.chars().any(char::is_alphanumeric) {
            continue;
        }
        let marker = format!("\n\n<!-- source-pages:{}-{} -->\n\n", page.page, page.page);
        if !body.is_empty() {
            body.push('\n');
        }
        if body.len() + marker.len() + text.len() > limit {
            bail!("本地 OCR 正文超过转换输出限制");
        }
        body.push_str(&marker);
        body.push_str(text.trim());
    }

    if body.trim().is_empty() {
        return Ok(Outcome::Fallback);
    }
    checkpoint()?;
    fs::write(staged, body.trim_start())?;
    report(Attempt {
        segment_status: None,
        segment: None,
        phase: None,
        engine: "Local OCR".into(),
        elapsed_ms: started.elapsed().as_millis() as u64,
        error: None,
    });
    Ok(Outcome::Converted)
}

/// Windows OCR often separates every CJK character with a space. Search
/// tokenization would then index single characters instead of the words a
/// query uses, so join CJK characters while preserving Latin word spacing.
fn normalize_ocr_text(text: &str) -> String {
    use std::sync::LazyLock;
    static CJK_SPACE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"([\p{Han}\p{Hiragana}\p{Katakana}\p{Hangul}])[ \t]+([\p{Han}\p{Hiragana}\p{Katakana}\p{Hangul}])",
        )
        .unwrap()
    });
    static BEFORE_PUNCT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"[ \t]+([，。！？；：、）】》」』])").unwrap()
    });
    static AFTER_OPEN: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"([（【《「『：])[ \t]+").unwrap()
    });

    let mut current = text.replace("\r\n", "\n").replace('\r', "\n");
    for _ in 0..3 {
        let next = CJK_SPACE.replace_all(&current, "$1$2").into_owned();
        if next == current {
            break;
        }
        current = next;
    }
    let current = BEFORE_PUNCT.replace_all(&current, "$1").into_owned();
    AFTER_OPEN.replace_all(&current, "$1").into_owned()
}

/// Keep OCR text from creating headings, fences, lists, HTML or fake page
/// markers in the converted Markdown. The indexer still sees the original
/// words because escaping only affects Markdown syntax characters.
fn sanitize_ocr_text(text: &str) -> String {
    let normalized = normalize_ocr_text(text);
    let mut output = String::new();
    for line in normalized.lines() {
        if line.trim().is_empty() {
            if !output.is_empty() && !output.ends_with("\n\n") {
                output.push('\n');
            }
            continue;
        }
        let line = line.trim_start();
        let number_end = line.bytes().take_while(u8::is_ascii_digit).count();
        for (offset, ch) in line.char_indices() {
            match ch {
                '<' => output.push_str("&lt;"),
                '>' => output.push_str("&gt;"),
                '&' => output.push_str("&amp;"),
                _ => {
                    let block_start = offset == 0 && matches!(ch, '#' | '+' | '-' | '=');
                    let list_separator = number_end > 0 && offset == number_end
                        && matches!(ch, '.' | ')') && line[offset + 1..].starts_with(char::is_whitespace);
                    if block_start || list_separator || matches!(ch, '\\' | '*' | '_' | '[' | ']' | '`' | '~' | '|' | '$') {
                        output.push('\\');
                    }
                    output.push(ch);
                }
            }
        }
        output.push('\n');
    }
    output.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct FakeSource {
        pages: Vec<PageText>,
        rendered: Cell<usize>,
    }

    impl PageSource for FakeSource {
        fn pages(&self) -> Result<Vec<PageText>> {
            Ok(self.pages.clone())
        }

        fn render(&self, _page: u32) -> Result<Vec<u8>> {
            self.rendered.set(self.rendered.get() + 1);
            Ok(b"fake-png".to_vec())
        }
    }

    struct FakeRecognizer {
        text: &'static str,
    }

    impl Recognizer for FakeRecognizer {
        fn recognize(&self, _png: &[u8], _checkpoint: &dyn Fn() -> Result<()>) -> Result<String> {
            Ok(self.text.into())
        }

        fn name(&self) -> &'static str {
            "fake"
        }
    }

    fn settings() -> Settings {
        let mut settings = Settings::default();
        settings.local_ocr = Some(LocalOcr::Auto);
        settings
    }

    fn page_entry(page: u32, markdown: &str, needs_ocr: bool) -> PageText {
        PageText {
            page,
            markdown: markdown.into(),
            needs_ocr,
        }
    }

    #[test]
    fn only_ocr_pages_are_rendered_and_merged_in_page_order() {
        let source = FakeSource {
            pages: vec![
                page_entry(1, "第一页文字", false),
                page_entry(2, "", true),
                page_entry(3, "第三页文字", false),
            ],
            rendered: Cell::new(0),
        };
        let recognizer = FakeRecognizer {
            text: "第二页扫描文字",
        };
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("out.md");
        let outcome = convert_with(
            &source,
            &recognizer,
            &staged,
            &settings(),
            &|| false,
            |_| {},
        )
        .unwrap();
        assert!(matches!(outcome, Outcome::Converted));
        assert_eq!(source.rendered.get(), 1);
        let body = fs::read_to_string(staged).unwrap();
        let first = body.find("第一页文字").unwrap();
        let second = body.find("第二页扫描文字").unwrap();
        let third = body.find("第三页文字").unwrap();
        assert!(first < second && second < third, "{body}");
        assert!(body.contains("<!-- source-pages:2-2 -->"), "{body}");
    }

    #[test]
    fn too_many_or_pure_scanned_pages_fall_back() {
        let pages = (1..=21).map(|page| page_entry(page, "", true)).collect();
        let source = FakeSource {
            pages,
            rendered: Cell::new(0),
        };
        let dir = tempfile::tempdir().unwrap();
        let outcome = convert_with(
            &source,
            &FakeRecognizer { text: "x" },
            &dir.path().join("out.md"),
            &settings(),
            &|| false,
            |_| {},
        )
        .unwrap();
        assert!(matches!(
            outcome,
            Outcome::TooManyPages { pages: 21, total: 21 }
        ));
        assert_eq!(source.rendered.get(), 0);

        let pure_scan = FakeSource {
            pages: (1..=9).map(|page| page_entry(page, "", true)).collect(),
            rendered: Cell::new(0),
        };
        let outcome = convert_with(
            &pure_scan,
            &FakeRecognizer { text: "x" },
            &dir.path().join("out.md"),
            &settings(),
            &|| false,
            |_| {},
        )
        .unwrap();
        assert!(matches!(
            outcome,
            Outcome::TooManyPages { pages: 9, total: 9 }
        ));
    }

    #[test]
    fn empty_ocr_text_fails_instead_of_publishing_a_partial_document() {
        let source = FakeSource {
            pages: vec![page_entry(1, "text", false), page_entry(2, "", true)],
            rendered: Cell::new(0),
        };
        let dir = tempfile::tempdir().unwrap();
        let error = convert_with(
            &source,
            &FakeRecognizer { text: "  " },
            &dir.path().join("out.md"),
            &settings(),
            &|| false,
            |_| {},
        )
        .unwrap_err();
        assert!(error.to_string().contains("未识别出文字"), "{error:#}");
        assert!(!dir.path().join("out.md").exists());
    }

    #[test]
    fn cancellation_stops_without_writing() {
        let source = FakeSource {
            pages: vec![page_entry(1, "", true)],
            rendered: Cell::new(0),
        };
        let dir = tempfile::tempdir().unwrap();
        let error = convert_with(
            &source,
            &FakeRecognizer { text: "text" },
            &dir.path().join("out.md"),
            &settings(),
            &|| true,
            |_| {},
        )
        .unwrap_err();
        assert!(error.to_string().contains("已停止转换"), "{error:#}");
        assert!(!dir.path().join("out.md").exists());

        let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let signal = cancelled.clone();
        let recognizer = TestRecognizer(std::sync::Arc::new(move |_| {
            signal.store(true, std::sync::atomic::Ordering::Relaxed);
            Ok("page text".into())
        }));
        let error = convert_with(&source, &recognizer, &dir.path().join("out.md"), &settings(),
            &|| cancelled.load(std::sync::atomic::Ordering::Relaxed), |_| {}).unwrap_err();
        assert!(error.to_string().contains("已停止转换"), "{error:#}");
        assert!(!dir.path().join("out.md").exists());
    }

    #[test]
    fn cloud_failure_with_missing_local_component_still_tries_local_ocr() {
        let error: anyhow::Error = super::super::EngineFailures {
            messages: vec!["MinerU：network reset".into(), "Docling：missing".into()],
            resource: false,
            component_missing: false,
        }
        .into();
        assert!(should_try(&error));

        let resource: anyhow::Error = super::super::EngineFailures {
            messages: vec!["MinerU：out of memory".into()],
            resource: true,
            component_missing: false,
        }
        .into();
        assert!(!should_try(&resource));
    }

    #[test]
    fn terminal_failures_do_not_trigger_local_ocr() {
        use crate::process_supervisor::{Failure, FailureKind};
        for kind in [FailureKind::Cancelled, FailureKind::Memory, FailureKind::Io] {
            assert!(!should_try(&anyhow::Error::new(Failure::new(kind, "terminal"))));
        }
        assert!(should_try(&anyhow::Error::new(Failure::new(
            FailureKind::Compatibility,
            "parser fallback",
        ))));
        assert!(!should_try(&anyhow::anyhow!("generic failure")));
    }

    #[test]
    fn cjk_ocr_spaces_are_joined_without_touching_latin_words() {
        assert_eq!(
            normalize_ocr_text("轻 量 OCR 测 试 ： 扫 描 页"),
            "轻量 OCR 测试：扫描页"
        );
        assert_eq!(normalize_ocr_text("hello world 2026"), "hello world 2026");
        assert_eq!(normalize_ocr_text("轻 量\n测 试"), "轻量\n测试");
    }

    #[test]
    #[ignore = "requires SAG_TEST_TEXT_PDF pointing to a text-layer-only PDF"]
    fn text_pdf_has_no_ocr_pages() {
        let source = std::env::var("SAG_TEST_TEXT_PDF").expect("SAG_TEST_TEXT_PDF");
        let pages = PdfPageSource::new(Path::new(&source))
            .unwrap()
            .pages()
            .unwrap();
        assert!(!pages.is_empty());
        assert!(
            pages.iter().all(|page| !page.needs_ocr),
            "text-layer PDF must not trigger local OCR: {:?}",
            pages
                .iter()
                .filter(|page| page.needs_ocr)
                .map(|page| page.page)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    #[ignore = "requires SAG_TEST_OCR_PDF, PDFium next to the test executable, and a Windows OCR language pack"]
    fn real_image_pdf_uses_windows_ocr() {
        let source = std::env::var("SAG_TEST_OCR_PDF").expect("SAG_TEST_OCR_PDF");
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("out.md");
        let outcome = convert_pdf(
            Path::new(&source),
            &staged,
            &settings(),
            &|| false,
            |_| {},
        )
        .unwrap();
        assert!(matches!(outcome, Outcome::Converted), "{outcome:?}");
        let body = fs::read_to_string(&staged).unwrap();
        eprintln!("real OCR body: {body}");
        assert!(body.contains("轻量 OCR"), "{body}");
        assert!(body.contains("<!-- source-pages:1-1 -->"), "{body}");
    }

    #[test]
    fn ocr_markup_and_list_numbers_remain_literal_text() {
        use pulldown_cmark::{Event, Parser, Tag};
        let source = "   # 标题\n1. 编号\nNotes: **bold** and [guide](manual)\nUse <b>text</b> & more";
        let text = sanitize_ocr_text(source);
        let mut visible = String::new();
        for event in Parser::new(&text) {
            match event {
                Event::Start(Tag::Paragraph) | Event::End(_) => {}
                Event::Text(s) => visible.push_str(&s),
                Event::SoftBreak | Event::HardBreak => visible.push('\n'),
                other => panic!("unexpected Markdown structure: {other:?}"),
            }
        }
        assert_eq!(visible, source.trim_start());
    }
}
