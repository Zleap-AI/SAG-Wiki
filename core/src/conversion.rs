//! Ordered parsing and per-engine history; only complete output is published.
use crate::{
    anydoc,
    docling::Docling,
    process_supervisor::{Failure, FailureKind},
};
use anyhow::{bail, Context, Result};
use sag_protocol::types::Settings;
use std::{fs, path::Path, sync::Arc, time::Instant};

mod pdf_render;
pub(crate) use pdf_render::render_page_png;
mod pdf_segments;
mod selective_pdf;
pub(crate) mod local_ocr;
pub(crate) mod vision;

pub struct Attempt {
    /// Aggregate snapshot and lowest unfinished segment. The event's own segment
    /// below is kept separately for the per-engine history.
    pub segment_status: Option<(sag_protocol::SegmentProgress, Option<sag_protocol::ConversionSegment>)>,
    pub segment: Option<sag_protocol::ConversionSegment>,
    pub phase: Option<String>,
    pub engine: String,
    pub elapsed_ms: u64,
    pub error: Option<String>,
}

#[derive(Debug)]
struct EngineFailures {
    messages: Vec<String>,
    resource: bool,
    /// Every engine stopped because a required component is not installed, so
    /// the same source fails the same way until the component is added.
    component_missing: bool,
}
impl std::fmt::Display for EngineFailures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "所有适用解析器均失败：\n{}", self.messages.join("\n"))
    }
}
impl std::error::Error for EngineFailures {}
pub(crate) fn resource_failure(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<EngineFailures>()
        .is_some_and(|error| error.resource)
        || error
            .downcast_ref::<Failure>()
            .is_some_and(|error| error.kind == FailureKind::Memory)
}
pub(crate) fn should_try_document_ocr(error: &anyhow::Error) -> bool {
    !error.downcast_ref::<pdf_segments::PartFailure>().is_some_and(|part| part.cloud)
        && local_ocr::should_try(error)
}
/// True when nothing but installing a component can change the outcome.
pub(crate) fn component_missing(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<EngineFailures>()
        .is_some_and(|error| error.component_missing)
}
fn run_engines(
    engines: &[&str],
    cancel: &impl Fn() -> bool,
    mut convert: impl FnMut(&str) -> Result<()>,
    mut report: impl FnMut(Attempt),
) -> Result<String> {
    let mut failures = vec![];
    let mut resource = false;
    let mut component_missing = true;
    for engine in engines {
        if cancel() {
            bail!("已停止转换，未发布输出")
        }
        report(Attempt {
            segment_status: None, segment: None,
            phase: Some("starting".into()),
            engine: (*engine).into(),
            elapsed_ms: 0,
            error: None,
        });
        let started = Instant::now();
        let result = convert(engine);
        let message = result.as_ref().err().map(|error| format!("{error:#}"));
        report(Attempt {
            segment_status: None, segment: None,
            phase: None,
            engine: (*engine).into(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            error: message.clone(),
        });
        if cancel() {
            bail!("已停止转换，未发布输出")
        }
        match result {
            Ok(()) => return Ok((*engine).into()),
            Err(error) => {
                resource |= resource_failure(&error);
                component_missing &= crate::docling::component_missing(&error);
                failures.push(format!("{engine}：{}", message.unwrap()))
            }
        }
    }
    let component_missing = component_missing && !failures.is_empty();
    Err(EngineFailures {
        messages: failures,
        resource,
        component_missing,
    }
    .into())
}

pub(crate) fn mineru_supports(source:&Path, config:&sag_protocol::mineru::MineruConfig)->bool {
    config.enabled && crate::mineru::supports(source) && (config.provider != sag_protocol::mineru::MineruProvider::Ai302 || source.extension().is_some_and(|ext|ext.eq_ignore_ascii_case("pdf")))
}
/// A locally installed MinerU parses the whole document itself: no upload
/// limit, so long PDFs are neither split nor page-mapped.
fn local_mineru(source: &Path, config: &sag_protocol::mineru::MineruConfig) -> bool {
    config.enabled && config.provider == sag_protocol::mineru::MineruProvider::Local && crate::mineru::supports(source)
}
/// HEIC/HEIF has a converter only while photo or document vision is selected.
pub(crate) fn should_convert(path: &Path, options: &sag_protocol::types::FolderIndexOptions, settings: &Settings) -> bool {
    (!vision::vision_only(path) || vision::selected(path, settings)) && crate::docling::should_convert(path, options)
}

pub(crate) fn local_formats(formats:&Option<Vec<String>>,settings:&Settings)->Option<Vec<String>> {
    formats.as_ref().map(|formats|formats.iter().filter(|extension| {
        let path = std::path::PathBuf::from(format!("file.{extension}"));
        !vision::vision_only(&path) && (!vision::selected(&path, settings) || vision::with_parser(&path, settings)) && !mineru_supports(&path, &settings.mineru)
    }).cloned().collect())
}

/// Remembered conversion failures survive routine scans. This key changes only
/// when something able to change the outcome changes: the parsed-content
/// identity, the installed tools, or the conversion budgets the runner
/// receives. A retry therefore happens after an upgrade, an install or a
/// settings change, but a known bad file is not parsed again on every scan.
pub fn failure_identity(source: &Path, settings: &Settings, tools: &str) -> String {
    let runtime = &settings.runtime;
    if vision::selected(source, settings) && !vision::with_parser(source, settings) {
        let pdfium = if source.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf")) {
            pdf_render::library_path().is_ok_and(|path| path.is_file())
        } else { false };
        // Bump this prefix when photo decoding changes without invalidating
        // successful model output: failed files retry, cached photos stay.
        return format!("photo-parser-v2:{}:pdfium={pdfium}:timeout={}:input={}:output={}:pages={}",
            identity(source, settings), settings.timeout_secs, runtime.conversion_input_mib,
            runtime.conversion_output_mib, runtime.max_document_pages);
    }
    let ocr = if local_ocr::configured(source, settings) && tools.starts_with("component=missing:") {
        format!(":{}", local_ocr::identity())
    } else {
        String::new()
    };
    format!(
        "{}:{tools}{ocr}:timeout={}:input={}:output={}:threads={}:ocr_batch={}:layout_batch={}:table_batch={}:queue={}",
        identity(source, settings),
        runtime.docling_timeout_secs,
        runtime.conversion_input_mib,
        runtime.conversion_output_mib,
        runtime.docling_threads,
        runtime.ocr_batch_size,
        runtime.layout_batch_size,
        runtime.table_batch_size,
        runtime.queue_max_size,
    )
}

pub fn identity(source: &Path, settings: &Settings) -> String {
    if vision::selected(source, settings) {
        return vision::identity(source, settings);
    }
    let base = engine_identity(source, settings);
    // Scope invalidation to DOCX/PPTX; changing this switch must not rebuild PDF caches.
    if anydoc::office_text_only(source, &settings.runtime) {
        return format!("office-text-only-v2:{base}");
    }
    if source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    {
        format!(
            "pdf-content-v1:segments-{}:{base}",
            crate::mineru::PDF_SEGMENT_PAGES
        )
    } else {
        base
    }
}

/// Successful PDF output follows a content contract, not the optional runtime's
/// package revision. Bump pdf-content-v1 for incompatible parser/output changes,
/// including built-in, Docling and fallback behavior. Failures still include the
/// installed tools in failure_identity so installing a runtime enables retry.
/// Only the known equivalent legacy contract is admitted; older parser output
/// (including pre-segmentation versions) must pass through conversion again.
pub(crate) fn compatible_success_hash(
    source: &Path,
    settings: &Settings,
    stored: &str,
) -> Option<String> {
    if local_ocr::matches_cached_hash(source, settings, stored) {
        return Some(stored.to_owned());
    }
    let (prefix, stored) = if let Some(hash) = stored.strip_prefix("basic-v1:") {
        ("basic-v1:", hash)
    } else if let Some(hash) = stored.strip_prefix("basic-text-v1:") {
        ("basic-text-v1:", hash)
    } else {
        ("", stored)
    };
    let content = stored.rsplit(':').next()?;
    let identity = identity(source, settings);
    let canonical = if identity.is_empty() {
        content.to_owned()
    } else {
        format!("{identity}:{content}")
    };
    // Keep the destination contract explicit as well: a future v2 bump must not
    // silently declare this v1 legacy result compatible with different output.
    let legacy_destination = format!(
        "pdf-content-v1:segments-{}:{}:{content}",
        crate::mineru::PDF_SEGMENT_PAGES,
        engine_identity(source, settings),
    );
    let compatible = stored == canonical
        || source
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
            && canonical == legacy_destination
            && stored == format!(
                "pdf-segments-v1:{}:2.140.0-documents.1:{}:{content}",
                crate::mineru::PDF_SEGMENT_PAGES,
                engine_identity(source, settings),
            );
    compatible.then(|| format!("{prefix}{canonical}"))
}

fn engine_identity(source: &Path, settings: &Settings) -> String {
    let local = if anydoc::handles(source) {
        anydoc::cache_version(source)
    } else {
        "docling-v1".into()
    };
    let cloud = if mineru_supports(source, &settings.mineru) {
        // MinerU equations used to be wrapped twice when the hosted payload
        // already carried `$$…$$`; rebuild those PDF results once so cached
        // conversions no longer render a KaTeX error.
        let equations = source
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
            .then_some(":equations-v2")
            .unwrap_or_default();
        format!("{}:local-images-v2{equations}", settings.mineru.content_identity())
    } else {
        "local".into()
    };
    if cloud == "local"
        && settings.runtime.content_identity()
            == sag_protocol::runtime::RuntimeSettings::default().content_identity()
    {
        return if anydoc::handles(source) {
            anydoc::cache_version(source).into_owned()
        } else {
            String::new()
        };
    }
    format!("{local}:{}:{cloud}", settings.runtime.content_identity())
}

pub fn convert(
    source: &Path,
    output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    report: impl FnMut(Attempt),
) -> Result<()> {
    convert_mode(source, output, docling, settings, cancel, report, false, false, None)
}

pub fn convert_enhanced(
    source: &Path,
    output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    report: impl FnMut(Attempt),
) -> Result<()> {
    convert_mode(source, output, docling, settings, cancel, report, true, false, None)
}

/// Shared body for the figure-aware entries: one collector, one finalization.
fn convert_collecting(
    source: &Path,
    output: &Path,
    figure_output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    report: impl FnMut(Attempt),
    enhanced: bool,
    selective: bool,
) -> Result<()> {
    let figures = match crate::figures::FigureCollector::new(figure_output) {
        Ok(figures) => Some(figures),
        Err(error) => {
            eprintln!("图片目录不可用，正文继续转换：{error:#}");
            None
        }
    };
    convert_mode(source, output, docling, settings, cancel, report, enhanced, selective, figures.as_ref())?;
    if let Some(figures) = &figures {
        if let Err(error) = finish_figures(source, output, figures) {
            eprintln!("图片清单发布失败，正文继续索引：{error:#}");
        }
    }
    Ok(())
}

/// Like [`convert`], also keeping the pictures a parser found.
///
/// `figure_output` is where the result will finally be published: pictures live
/// beside that path, so retries and cached PDF parts keep finding them.
/// [`crate::figures::publish`] makes the manifest current once the text is.
pub fn convert_with_figures(
    source: &Path,
    output: &Path,
    figure_output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    report: impl FnMut(Attempt),
) -> Result<()> {
    convert_collecting(source, output, figure_output, docling, settings, cancel, report, false, false)
}

/// Like [`convert_enhanced`], also keeping the pictures a parser found.
pub fn convert_enhanced_with_figures(
    source: &Path,
    output: &Path,
    figure_output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    report: impl FnMut(Attempt),
) -> Result<()> {
    convert_collecting(source, output, figure_output, docling, settings, cancel, report, true, false)
}

/// Like [`convert_enhanced_selective`], also keeping the pictures a parser found.
pub(crate) fn convert_enhanced_selective_with_figures(
    source: &Path,
    output: &Path,
    figure_output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    report: impl FnMut(Attempt),
) -> Result<()> {
    convert_collecting(source, output, figure_output, docling, settings, cancel, report, true, true)
}

fn finish_figures(
    source: &Path,
    output: &Path,
    figures: &Arc<crate::figures::FigureCollector>,
) -> Result<()> {
    // A photo or a scan is its own figure: the answer can show it beside its text.
    if let Some(extension) = crate::figures::asset_extension(source) {
        if fs::metadata(source).is_ok_and(|meta| meta.len() <= 20 * 1024 * 1024) {
            if let Ok(bytes) = fs::read(source) {
                let caption = source
                    .file_stem()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let _ = figures.add_document_image(&bytes, extension, &caption);
            }
        }
    }
    let Ok(text) = fs::read_to_string(output) else {
        return Ok(());
    };
    let cleaned = match figures.finalize(&text) {
        Ok(cleaned) => cleaned,
        Err(error) => {
            // The text must still be searchable even when its manifest cannot be written.
            eprintln!("图片清单写入失败：{error:#}");
            crate::figures::strip_markers(&text)
        }
    };
    if cleaned != text {
        let Some(parent) = output.parent() else { return Ok(()) };
        let Ok(mut file) = tempfile::NamedTempFile::new_in(parent) else { return Ok(()) };
        if std::io::Write::write_all(&mut file, cleaned.as_bytes()).is_ok() {
            let _ = file.persist(output);
        }
    }
    Ok(())
}

pub(crate) fn convert_enhanced_selective(
    source: &Path,
    output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    report: impl FnMut(Attempt),
) -> Result<()> {
    convert_mode(source, output, docling, settings, cancel, report, true, true, None)
}

fn convert_mode(
    source: &Path,
    output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    mut report: impl FnMut(Attempt),
    enhanced: bool,
    selective: bool,
    figures: Option<&Arc<crate::figures::FigureCollector>>,
) -> Result<()> {
    if cancel() {
        bail!("已停止转换，未发布输出")
    }
    if fs::metadata(source)?.len() > settings.runtime.conversion_input_mib as u64 * 1024 * 1024 {
        return Err(Failure::new(FailureKind::Memory, "文档超过配置的转换输入大小限制").into());
    }
    if vision::selected(source, settings) {
        let mut base = None;
        let mut parser_error = None;
        if vision::with_parser(source, settings) {
            let parent = output.parent().context("转换输出缺少父目录")?;
            fs::create_dir_all(parent)?;
            let temporary = tempfile::NamedTempFile::new_in(parent)?.into_temp_path();
            match convert_using(source, &temporary, docling, settings, &cancel, &mut report,
                None, enhanced, None, Engines::All, figures) {
                Ok(()) => base = Some((fs::read_to_string(&temporary)?, temporary)),
                Err(error) if !cancel() && error.is::<EngineFailures>() => parser_error = Some(error),
                Err(error) => return Err(error),
            }
        }
        let report = std::cell::RefCell::new(report);
        let engine = &settings.document_parser_model;
        let result = run_engines(&[engine], &cancel, |_| {
            let parsed = base.as_ref().map(|(markdown, _)| markdown.as_str());
            vision::convert(source, output, docling.data_directory(), settings, parsed, &cancel, |progress| {
                let representative = progress.active.first().map(|page| sag_protocol::ConversionSegment {
                    current: page.segment_id,
                    total: progress.total,
                    start_page: page.start_page,
                    end_page: page.end_page,
                });
                report.borrow_mut()(Attempt {
                    segment_status: Some((progress, representative)), segment: None, phase: Some("segment".into()),
                    engine: engine.clone(), elapsed_ms: 0, error: None,
                });
            })
        }, |attempt| report.borrow_mut()(attempt));
        if let Err(error) = result {
            if cancel() { return Err(error); }
            // Both attempts are reported above. Publish the parser result if only the model failed.
            if let Some((_, temporary)) = base {
                temporary.persist(output).map_err(|error| error.error)?;
            } else if let Some(first) = parser_error {
                return Err(error.context(first));
            } else {
                return Err(error);
            }
        }
        return Ok(());
    }
    if source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        && !local_mineru(source, &settings.mineru)
    {
        // Only run selective per-page OCR on enhanced local mixed-PDF conversions;
        // clean text-only (`basic-text-v1`) and pure-scan (`awaiting_ocr`) PDFs
        // skip this probe completely so they incur zero extra parsing overhead.
        if enhanced && selective && !mineru_supports(source, &settings.mineru) {
            if let selective_pdf::SelectiveOutcome::Converted =
                selective_pdf::try_convert(source, output, docling, settings, &cancel, &mut report)?
            {
                return Ok(());
            }
        }
        let limit = if mineru_supports(source, &settings.mineru) {
            settings.mineru.provider.upload_limit_bytes()
        } else {
            settings.runtime.conversion_input_mib as u64 * 1024 * 1024
        };
        let parts =
            match crate::mineru::prepare_pdf_segments(source, limit, &settings.runtime, &cancel) {
                Ok(parts) => parts,
                // The preflight only decides how to split a PDF. A file it cannot
                // measure (lopdf recovers from an unreadable cross-reference by
                // scanning, then sees no catalog in object-stream exports), a file
                // it rejects, or a missing QPDF splitter must not veto conversion:
                // Docling can still repair it. Only a decision the user made
                // (page/input limits) or a cancellation stays fatal.
                Err(error) if preflight_falls_back(&error) => {
                    return convert_using(source, output, docling, settings, cancel, report, None, enhanced, None, Engines::All, figures);
                }
                Err(error) => return Err(error),
            };
        if parts.len() > 1 {
            return pdf_segments::convert_document(&parts, output,
                &format!("{}:enhanced={enhanced}", identity(source, settings)),
                docling, settings, &cancel, &mut report, enhanced, figures);
        }
    }
    convert_using(source, output, docling, settings, cancel, report, None, enhanced, None, Engines::All, figures)
}

/// Whether a failed PDF segment preflight leaves the file convertible as a whole.
/// Configured limits and cancellation keep their meaning; every other preflight
/// failure only means "cannot segment this file", not "cannot read this file".
fn preflight_falls_back(error: &anyhow::Error) -> bool {
    !error.chain().any(|cause| {
        cause
            .downcast_ref::<Failure>()
            .is_some_and(|failure| matches!(failure.kind, FailureKind::Cancelled | FailureKind::Memory))
    })
}

#[derive(Clone, Copy)]
enum Engines<'a> {
    All,
    Cloud(&'a std::sync::atomic::AtomicBool),
    Local,
}

fn convert_using<'a>(
    source: &Path,
    output: &Path,
    docling: &'a Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    report: impl FnMut(Attempt),
    original_start: Option<u32>,
    enhanced: bool,
    session: Option<&std::cell::OnceCell<crate::docling::PdfSession<'a>>>,
    engines_to_run: Engines<'_>,
    figures: Option<&Arc<crate::figures::FigureCollector>>,
) -> Result<()> {
    if cancel() {
        bail!("已停止转换，未发布输出")
    }
    if fs::metadata(source)?.len() > settings.runtime.conversion_input_mib as u64 * 1024 * 1024 {
        return Err(Failure::new(FailureKind::Memory, "文档超过配置的转换输入大小限制").into());
    }
    let mut engines = vec![];
    if !matches!(engines_to_run, Engines::Local) && !anydoc::office_text_only(source, &settings.runtime) && mineru_supports(source, &settings.mineru) {
        engines.push("MinerU")
    }
    if !matches!(engines_to_run, Engines::Cloud(_)) && !enhanced && anydoc::handles(source) {
        engines.push("anydoc")
    }
    // Ordinary fallback parsers may load assets, so they cannot serve text-only requests.
    // Docling cannot read built-in-only formats, so a built-in failure stays final.
    if !matches!(engines_to_run, Engines::Cloud(_)) && !anydoc::office_text_only(source, &settings.runtime)
        && !anydoc::builtin_only(source) {
        engines.push("Docling");
    }
    let parent = output.parent().context("转换输出缺少父目录")?;
    fs::create_dir_all(parent)?;
    // Parsers atomically replace this path. Close our handle first: Windows
    // cannot replace a NamedTempFile that is still held open by its caller.
    let temporary = tempfile::NamedTempFile::new_in(parent)?.into_temp_path();
    let report = std::cell::RefCell::new(report);
    run_engines(
        &engines,
        &cancel,
        |engine| {
            // Every fallback gets a fresh, unpublished result path.
            fs::write(&temporary, b"")?;
            match engine {
                "MinerU" => {
                    let last_phase = std::cell::RefCell::new(String::new());
                    let progress = |phase: &str| {
                        if last_phase.borrow().as_str() == phase { return; }
                        last_phase.borrow_mut().replace_range(.., phase);
                        report.borrow_mut()(Attempt {
                            segment_status: None, segment: None,
                            phase: Some(phase.into()),
                            engine: "MinerU".into(),
                            elapsed_ms: 0,
                            error: None,
                        });
                    };
                    if settings.mineru.provider == sag_protocol::mineru::MineruProvider::Local {
                        // A local command needs no credential and no task journal.
                        crate::mineru::convert_local(
                            source,
                            &temporary,
                            &settings.mineru,
                            &settings.runtime,
                            &cancel,
                            &progress,
                            figures,
                        )?;
                    } else {
                        let key = crate::mineru::key(docling.data_directory(), &settings.mineru)?;
                        if let Some(start) = original_start {
                            crate::mineru::convert_pdf_segment_with_runtime_figures(
                                source,
                                &temporary,
                                &settings.mineru,
                                &key,
                                &settings.runtime,
                                &cancel,
                                &progress,
                                start,
                                match engines_to_run { Engines::Cloud(paused) => Some(paused), _ => None },
                                &settings.model_proxy,
                                figures,
                            )?;
                        } else {
                            crate::mineru::convert_with_runtime_figures(
                                source,
                                &temporary,
                                &settings.mineru,
                                &key,
                                &settings.runtime,
                                &cancel,
                                &progress,
                                &settings.model_proxy,
                                figures,
                            )?;
                        }
                    }
                }
                "anydoc" => match anydoc::convert_with_runtime(
                    source,
                    &temporary,
                    &settings.runtime,
                    &cancel,
                )? {
                    anydoc::Outcome::Converted => {}
                    anydoc::Outcome::NeedsOcr(detail)
                        if !docling.has_profile(sag_protocol::DoclingProfile::Documents) =>
                    {
                        return Err(crate::docling::ComponentMissing(format!(
                            "内置解析需要 OCR：{detail}"
                        ))
                        .into())
                    }
                    anydoc::Outcome::NeedsOcr(detail) => bail!("内置解析需要 OCR：{detail}"),
                },
                _ => match (figures, session) {
                    (Some(figures), Some(session)) => session
                        .get_or_init(|| docling.pdf_session_with_pictures(&settings.runtime, true))
                        .convert_with_figures(
                            source,
                            &temporary,
                            &cancel,
                            Some(figures),
                            original_start.map_or(0, |start| start.saturating_sub(1)),
                        )?,
                    (Some(figures), None) => docling.convert_docling_with_runtime_figures(
                        source,
                        &temporary,
                        &settings.runtime,
                        &cancel,
                        Some(figures),
                        original_start.map_or(0, |start| start.saturating_sub(1)),
                    )?,
                    (None, Some(session)) => session.get_or_init(|| docling.pdf_session(&settings.runtime)).convert(source, &temporary, &cancel)?,
                    (None, None) => docling.convert_docling_with_runtime(source, &temporary, &settings.runtime, &cancel)?,
                },
            }
            let size = fs::metadata(&temporary)?.len();
            if size > settings.runtime.conversion_output_mib as u64 * 1024 * 1024 {
                return Err(Failure::new(FailureKind::Memory, "转换输出超过配置的大小限制").into());
            }
            anyhow::ensure!(
                !fs::read_to_string(&temporary)?.trim().is_empty(),
                "解析器未生成有效正文"
            );
            Ok(())
        },
        |attempt| report.borrow_mut()(attempt),
    )?;
    if cancel() {
        bail!("已停止转换，未发布输出")
    }
    temporary.persist(output).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembered_failures_expire_only_after_relevant_changes() {
        let settings = Settings::default();
        let source = Path::new("report.pdf");
        let tools = "component=missing:splitter=missing";
        let base = failure_identity(source, &settings, tools);
        assert_eq!(base, failure_identity(source, &settings, tools));
        // Installing a component or the page splitter, changing a budget or the
        // parsed-content options can turn the same source into a success.
        assert_ne!(base, failure_identity(source, &settings, "component=2.140.0-documents.1:splitter=missing"));
        assert_ne!(base, failure_identity(source, &settings, "component=missing:splitter=qpdf"));
        for change in [
            |runtime: &mut sag_protocol::runtime::RuntimeSettings| runtime.docling_timeout_secs += 300,
            |runtime: &mut sag_protocol::runtime::RuntimeSettings| runtime.conversion_input_mib += 1,
            |runtime: &mut sag_protocol::runtime::RuntimeSettings| runtime.conversion_output_mib += 1,
            |runtime: &mut sag_protocol::runtime::RuntimeSettings| runtime.ocr_batch_size += 1,
            |runtime: &mut sag_protocol::runtime::RuntimeSettings| runtime.queue_max_size += 1,
            |runtime: &mut sag_protocol::runtime::RuntimeSettings| runtime.do_ocr = false,
        ] {
            let mut changed = settings.clone();
            change(&mut changed.runtime);
            assert_ne!(base, failure_identity(source, &changed, tools));
        }
    }

    #[test]
    fn mineru_equation_fix_rebuilds_only_cloud_pdf_results() {
        let mut settings = Settings::default();
        settings.mineru.enabled = true;
        settings.mineru.provider = sag_protocol::mineru::MineruProvider::Official;
        let pdf = identity(Path::new("report.pdf"), &settings);
        assert!(pdf.contains(":equations-v2"), "{pdf}");
        let docx = identity(Path::new("report.docx"), &settings);
        assert!(!docx.contains(":equations-v2"), "{docx}");
        settings.mineru.enabled = false;
        assert!(!identity(Path::new("report.pdf"), &settings).contains(":equations-v2"));
    }

    fn text_pdf(pages: u32) -> Vec<u8> {
        use lopdf::{dictionary, Document, Object, Stream};
        let mut pdf = Document::with_version("1.5");
        let pages_id = pdf.new_object_id();
        let font =
            pdf.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
        let mut kids = Vec::<Object>::new();
        for page in 1..=pages {
            let content = pdf.add_object(Stream::new(
                dictionary! {},
                format!("BT /F1 12 Tf 10 50 Td (Evidence page {page}) Tj ET").into_bytes(),
            ));
            let id = pdf.add_object(dictionary!{"Type"=>"Page","Parent"=>pages_id,"MediaBox"=>vec![0.into(),0.into(),200.into(),100.into()],"Contents"=>content,"Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}}});
            kids.push(id.into());
        }
        pdf.objects.insert(
            pages_id,
            dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>pages}.into(),
        );
        let catalog = pdf.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages_id});
        pdf.trailer.set("Root", catalog);
        let mut bytes = Vec::new();
        pdf.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn vision_prompt_changes_only_invalidate_the_matching_format() {
        let mut settings = Settings::default();
        settings.document_parser = Some(sag_protocol::types::DocumentParser::Vision);
        let pdf = Path::new("test.pdf");
        let image = Path::new("test.png");
        let default_pdf = identity(pdf, &settings);
        let default_image = identity(image, &settings);
        settings.document_parser_pdf_prompt = "Custom PDF prompt".into();
        assert_ne!(identity(pdf, &settings), default_pdf);
        assert_eq!(identity(image, &settings), default_image);
        settings.document_parser_pdf_prompt = " \n ".into();
        settings.document_parser_image_prompt = "Custom image prompt".into();
        assert_eq!(identity(pdf, &settings), default_pdf);
        assert_ne!(identity(image, &settings), default_image);
        settings.document_parser_image_prompt = include_str!("../../protocol/src/image-recognition-prompt.txt").into();
        assert_eq!(identity(image, &settings), default_image);
    }

    mod vision_http {
        use super::Instant;
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::{TcpListener, TcpStream};
        use std::time::Duration;
        use base64::{engine::general_purpose::STANDARD, Engine};
        use serde_json::{json, Value};

        pub(super) fn request(listener: &TcpListener) -> (TcpStream, String, Vec<u8>) {
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("model request missing: {error}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut header = String::new();
            while !header.ends_with("\r\n\r\n") && reader.read_line(&mut header).unwrap() > 0 {}
            assert!(header.starts_with("POST /v1/chat/completions "));
            let header = header.to_ascii_lowercase();
            assert!(header.contains("authorization: bearer synthetic-key"));
            let length = header.lines().find_map(|line| line.strip_prefix("content-length: ")).unwrap().parse().unwrap();
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["model"], "visual-fixture");
            let content = &body["messages"][0]["content"];
            let prompt = content[0]["text"].as_str().unwrap().to_owned();
            let image_url = content[1]["image_url"]["url"].as_str().unwrap();
            let image = STANDARD.decode(image_url.strip_prefix("data:image/png;base64,").unwrap()).unwrap();
            (stream, prompt, image)
        }

        pub(super) fn respond(mut stream: TcpStream, status: &str, body: Value) {
            let body = body.to_string();
            write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }

        pub(super) fn reply(stream: TcpStream, finish_reason: &str, text: &str) {
            respond(stream, "200 OK", json!({"choices":[{"finish_reason":finish_reason,"message":{"content":text}}]}));
        }

    }

    #[cfg(unix)]
    #[test]
    fn combined_photos_supply_markdown_to_the_model_and_keep_partial_results() {
        use std::net::TcpListener;
        use std::os::unix::fs::PermissionsExt;
        use sag_protocol::{mineru::MineruProvider, types::DocumentParser};

        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let source = data.join("product.png");
        let picture = include_bytes!("../assets/image-probe.png");
        fs::write(&source, picture).unwrap();
        let command = data.join("mineru");
        fs::write(&command, r#"#!/bin/sh
set -eu
mkdir -p "$4/product/auto"
echo 'Power 65W' > "$4/product/auto/product.md"
"#).unwrap();
        fs::set_permissions(&command, fs::Permissions::from_mode(0o755)).unwrap();
        let docling = Docling::new(data);
        let output = data.join("product.md");
        let mut settings = Settings::default();
        settings.document_parser = Some(DocumentParser::Mineru);
        settings.mineru.enabled = true;
        settings.mineru.provider = MineruProvider::Local;
        settings.mineru.local_command = command.to_string_lossy().into_owned();
        settings.mineru.local_flavor = "legacy".into();
        settings.document_parser_model = "visual-fixture".into();
        settings.answer.models.push(settings.document_parser_model.clone());
        settings.runtime.retry_count = 0;
        settings.timeout_secs = 5;
        settings.model_proxy.mode = sag_protocol::types::ProxyMode::None;
        crate::models::save_secret(data, "answer", "synthetic-key").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        settings.answer.url = format!("http://{}/v1", listener.local_addr().unwrap());

        let pdf = Path::new("manual.pdf");
        let pdf_identity = identity(pdf, &settings);
        let parser_identity = identity(&source, &settings);
        settings.photo_vision = true;
        let model_identity = identity(&source, &settings);
        settings.photo_with_parser = true;
        assert_ne!(identity(&source, &settings), parser_identity);
        assert_ne!(identity(&source, &settings), model_identity);
        assert_eq!(identity(pdf, &settings), pdf_identity);
        assert!(!vision::with_parser(Path::new("photo.heic"), &settings));

        let server = std::thread::spawn(move || {
            for content in ["Black enclosure", "[NO_READABLE_TEXT]", "Power 65W", "failure", "Photo only"] {
                let (stream, prompt, image) = vision_http::request(&listener);
                assert_eq!(image, picture);
                assert_eq!(prompt.contains("Power 65W"), content != "Photo only");
                if content == "failure" {
                    vision_http::respond(stream, "400 Bad Request", serde_json::json!({"error":"rejected"}));
                } else {
                    vision_http::reply(stream, "stop", content);
                }
            }
        });
        for (index, expected) in ["Power 65W\n\nBlack enclosure", "Power 65W", "Power 65W", "Power 65W", "Photo only"].iter().enumerate() {
            if index == 4 {
                fs::remove_file(&command).unwrap();
            }
            let mut errors = Vec::new();
            convert(&source, &output, &docling, &settings, || false, |attempt| {
                if attempt.error.is_some() { errors.push(attempt.engine); }
            }).unwrap();
            assert_eq!(fs::read_to_string(&output).unwrap().trim(), *expected);
            if index == 3 { assert_eq!(errors, ["visual-fixture"]); }
            if index == 4 { assert!(errors.iter().any(|engine| engine == "MinerU")); }
        }
        server.join().unwrap();
    }

    #[test]
    fn vision_converts_and_indexes_without_docling() {
        use vision_http::{request, respond, reply};
        use std::{net::TcpListener, time::Duration};
        use sag_protocol::SegmentProgressUnit;
        use sag_protocol::types::DocumentParser;
        use serde_json::json;

        fn pdf_page(image: Vec<u8>) -> u32 {
            let png = png::Decoder::new(std::io::Cursor::new(image)).read_info().unwrap();
            match png.info().width {
                556 => 1,
                694 => 2,
                width => panic!("unexpected rendered PDF width: {width}"),
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let root = temp.path().join("library");
        fs::create_dir(&root).unwrap();
        let store = crate::store::Store::open(&data.join("index.sqlite")).unwrap();
        assert!(!store.docling.installed());
        let root_id = store.add_root(&root).unwrap();
        let picture = include_bytes!("../assets/image-probe.png");
        fs::write(root.join("picture.png"), picture).unwrap();
        let truncated_picture = root.join("truncated.png");
        let mut truncated = picture.to_vec();
        truncated.extend_from_slice(b"fixture-truncated-reply");
        fs::write(&truncated_picture, &truncated).unwrap();
        let test_pdf = std::env::var_os("SAG_TEST_PDFIUM").is_some();
        let pdf_path = root.join("pages.pdf");
        if test_pdf {
            let mut pdf = lopdf::Document::load_mem(&text_pdf(2)).unwrap();
            let second = pdf.get_pages()[&2];
            pdf.get_object_mut(second).unwrap().as_dict_mut().unwrap()
                .set("MediaBox", vec![0.into(), 0.into(), 250.into(), 100.into()]);
            pdf.save(&pdf_path).unwrap();
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut settings = store.settings().unwrap();
        settings.document_parser = Some(DocumentParser::Vision);
        settings.document_parser_model = "visual-fixture".into();
        let pdf_prompt = "Transcribe the page using the custom PDF prompt";
        let image_prompt = "Read this picture using the custom image prompt";
        settings.document_parser_pdf_prompt = pdf_prompt.into();
        settings.document_parser_image_prompt = image_prompt.into();
        settings.answer.models.push(settings.document_parser_model.clone());
        settings.answer.url = format!("http://{}/v1", listener.local_addr().unwrap());
        settings.convert_other_formats = true;
        settings.conversion_formats = Some(vec!["png".into(), "pdf".into()]);
        settings.conversion_workers = 1;
        settings.timeout_secs = 10;
        settings.runtime.vision_pdf_page_concurrency = 2;
        settings.runtime.retry_count = 1;
        settings.runtime.retry_base_secs = 1;
        settings.runtime.retry_max_secs = 1;
        store.save_settings(&settings).unwrap();
        crate::models::save_secret(&data, "answer", "synthetic-key").unwrap();
        let indexing = store.indexing.clone();
        let server = std::thread::spawn(move || {
            let mut pdf_requests = [None, None];
            for _ in 0..if test_pdf { 4 } else { 2 } {
                let (stream, prompt, image) = request(&listener);
                if prompt == pdf_prompt {
                    let page = pdf_page(image);
                    assert!(pdf_requests[page as usize - 1].replace(stream).is_none());
                    if pdf_requests.iter().all(Option::is_some) {
                        // Hold both replies until the server has the two requests. A
                        // serial client cannot reach this branch.
                        respond(pdf_requests[1].take().unwrap(), "429 Too Many Requests", json!({"error":"fixture throttle"}));
                        let (retried, prompt, image) = request(&listener);
                        assert_eq!(prompt, pdf_prompt);
                        assert_eq!(pdf_page(image), 2);
                        reply(retried, "stop", "Rendered evidence 2");

                        let deadline = Instant::now() + Duration::from_secs(5);
                        loop {
                            let page_two_completed = indexing.status().tasks.iter()
                                .flat_map(|task| &task.conversions)
                                .filter_map(|conversion| conversion.segment_progress.as_ref())
                                .any(|progress| {
                                    progress.unit == Some(SegmentProgressUnit::Page)
                                        && progress.total == 2
                                        && progress.completed == 1
                                        && progress.active.len() == 1
                                        && progress.active[0].start_page == 1
                                });
                            if page_two_completed { break; }
                            assert!(Instant::now() < deadline, "page 2 did not finish while page 1 was in flight");
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        reply(pdf_requests[0].take().unwrap(), "stop", "Rendered evidence 1");
                    }
                } else {
                    assert_eq!(prompt, image_prompt);
                    if image == truncated {
                        reply(stream, "length", "Incomplete result must never be indexed");
                    } else {
                        assert_eq!(image, picture);
                        reply(stream, "stop", "Recognized picture evidence");
                    }
                }
            }
            listener
        });
        store.scan(&root_id, |_| {}).unwrap();
        let listener = server.join().unwrap();
        assert!(!store.search_files("Recognized picture evidence", &[], 10).unwrap().is_empty());
        assert!(store.search_files("Incomplete result must never be indexed", &[], 10).unwrap().is_empty());
        if test_pdf {
            assert!(!store.search_files("Rendered evidence", &[], 10).unwrap().is_empty());
            let result = store.document(&pdf_path).unwrap();
            let pages = result.body.split("<!-- source-pages:").skip(1).map(str::trim).collect::<Vec<_>>();
            assert_eq!(pages, ["1-1 -->\n\nRendered evidence 1", "2-2 -->\n\nRendered evidence 2"]);
        }
        let cancelled_output = temp.path().join("cancelled.md");
        assert!(vision::convert(&root.join("picture.png"), &cancelled_output, &data, &settings, None, &|| true, |_| {})
            .unwrap_err().to_string().contains("已停止转换"));
        assert!(!cancelled_output.exists());
        let first_count = store.indexed_file_count(&root).unwrap();
        settings.runtime.vision_pdf_page_concurrency = 1;
        store.save_settings(&settings).unwrap();
        store.scan(&root_id, |_| {}).unwrap();
        assert_eq!(listener.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
        assert_eq!(store.indexed_file_count(&root).unwrap(), first_count);

        if test_pdf {
            let original = store.document(&pdf_path).unwrap();
            let indexed_path = pdf_path.canonicalize().unwrap();
            let work = store.prepare_file_reindex(&[indexed_path]).unwrap();
            let server = std::thread::spawn(move || {
                let (first, prompt, image) = request(&listener);
                assert_eq!(prompt, pdf_prompt);
                assert_eq!(pdf_page(image), 1);
                reply(first, "stop", "Unpublishedreplacement");
                let (second, prompt, image) = request(&listener);
                assert_eq!(prompt, pdf_prompt);
                assert_eq!(pdf_page(image), 2);
                respond(second, "400 Bad Request", json!({"error":"second page failed"}));
            });
            for (root, files) in work {
                store.reindex_files(&root, &files, |_| {}).unwrap();
            }
            server.join().unwrap();
            assert_eq!(fs::read_to_string(&original.path).unwrap(), original.body);
            assert!(!store.search_files("Rendered evidence", &[], 10).unwrap().is_empty());
            assert!(store.search_files("Unpublishedreplacement", &[], 10).unwrap().is_empty());
            assert!(store.failed_index_documents().unwrap().iter().any(|failure|
                Path::new(&failure.path).ends_with("pages.pdf")
                    && failure.error.contains("PDF 第 2 页识别失败")
            ));
        }
    }

    #[test]
    fn heif_requires_a_vision_route_even_with_legacy_all_formats() {
        use sag_protocol::types::{DocumentParser, FolderIndexOptions};
        let mut settings = Settings::default();
        let options = FolderIndexOptions { file_types: settings.file_types.clone(), extensions: None,
            convert_other_formats: true, conversion_formats: None };
        for extension in ["heic", "HEIF"] {
            let path = std::path::PathBuf::from(format!("photo.{extension}"));
            assert!(crate::docling::is_source(&path));
            settings.document_parser = Some(DocumentParser::Docling);
            settings.photo_vision = false;
            assert!(!should_convert(&path, &options, &settings));
            settings.photo_vision = true;
            assert!(should_convert(&path, &options, &settings));
            settings.photo_vision = false;
            settings.document_parser = Some(DocumentParser::Vision);
            assert!(should_convert(&path, &options, &settings));
        }
        assert!(should_convert(std::path::Path::new("photo.bmp"), &options, &Settings::default()));
    }

    #[test]
    fn photo_vision_indexes_selected_formats_with_the_chosen_model() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        use base64::{engine::general_purpose::STANDARD, Engine};
        use serde_json::{json, Value};

        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let root = temp.path().join("library");
        fs::create_dir(&root).unwrap();
        let store = crate::store::Store::open(&data.join("index.sqlite")).unwrap();
        let root_id = store.add_root(&root).unwrap();
        let mut bitmap = image::RgbImage::new(640, 360);
        for (x, y, pixel) in bitmap.enumerate_pixels_mut() {
            *pixel = image::Rgb([(x % 255) as u8, (y % 255) as u8, 90]);
        }
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(bitmap)
            .write_to(&mut encoded, image::ImageFormat::Bmp)
            .unwrap();
        fs::write(root.join("photo.bmp"), encoded.into_inner()).unwrap();

        let extensions = if cfg!(target_os = "macos") {
            // macOS ships the same HEIF codec used by the production conversion path.
            let status = std::process::Command::new("sips").args(["-s", "format", "heic"])
                .arg(root.join("photo.bmp")).arg("--out").arg(root.join("photo.heic")).status().unwrap();
            assert!(status.success());
            fs::copy(root.join("photo.heic"), root.join("photo.heif")).unwrap();
            vec!["bmp", "heic", "heif"]
        } else { vec!["bmp"] };

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut settings = store.settings().unwrap();
        settings.document_parser = Some(sag_protocol::types::DocumentParser::Docling);
        settings.photo_vision = true;
        settings.document_parser_model = "visual-fixture".into();
        settings.answer.models.push(settings.document_parser_model.clone());
        settings.answer.url = format!("http://{}/v1", listener.local_addr().unwrap());
        settings.convert_other_formats = true;
        settings.conversion_formats = Some(extensions.iter().map(|extension| (*extension).into()).collect());
        settings.conversion_workers = 1;
        settings.timeout_secs = 10;
        settings.runtime.retry_count = 0;
        store.save_settings(&settings).unwrap();
        crate::models::save_secret(&data, "answer", "synthetic-key").unwrap();
        assert!(vision::selected(std::path::Path::new("photo.bmp"), &settings));
        assert!(!vision::selected(std::path::Path::new("report.pdf"), &settings));

        let expected = extensions.len();
        let server = std::thread::spawn(move || {
            for _ in 0..expected {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(&mut stream);
                let mut header = String::new();
                while !header.ends_with("\r\n\r\n") && reader.read_line(&mut header).unwrap() > 0 {}
                let length = header.to_ascii_lowercase().lines()
                    .find_map(|line| line.strip_prefix("content-length: ")).unwrap().parse().unwrap();
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["model"], "visual-fixture");
                let content = &body["messages"][0]["content"];
                let prompt = content[0]["text"].as_str().unwrap();
                assert!(prompt.contains("Scene"), "default photo prompt should describe the photo: {prompt}");
                let (media, data) = content[1]["image_url"]["url"].as_str().unwrap().split_once(',').unwrap();
                let bytes = STANDARD.decode(data).unwrap();
                assert!(matches!(media, "data:image/png;base64" | "data:image/jpeg;base64"));
                assert!(image::load_from_memory(&bytes).is_ok());
                let reply = json!({"choices":[{"finish_reason":"stop","message":{"content":"Photo shows a blue whale near the sea"}}]}).to_string();
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
            }
        });
        store.scan(&root_id, |_| {}).unwrap();
        for extension in extensions {
            let source = std::path::Path::new(&root_id).join(format!("photo.{extension}"));
            assert!(store.has_valid_conversion(&source).unwrap(), "{extension}");
        }
        server.join().unwrap();
        assert!(!store.search_files("blue whale", &[], 10).unwrap().is_empty());
    }

    #[test]
    fn long_pdf_uses_50_page_parts_and_merges_original_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("report.pdf");
        fs::write(&source, text_pdf(51)).unwrap();
        let output = dir.path().join("converted/report.md");
        let settings = Settings::default();
        convert(
            &source,
            &output,
            &Docling::new(dir.path()),
            &settings,
            || false,
            |_| {},
        )
        .unwrap();
        let result = fs::read_to_string(&output).unwrap();
        assert!(
            result.contains("source-pages:1-50"),
            "missing first segment range"
        );
        assert!(
            result.contains("source-pages:51-51"),
            "missing original last page"
        );
        assert!(result.find("Evidence page 1").unwrap() < result.find("Evidence page 51").unwrap());
        assert_eq!(
            fs::read_dir(output.parent().unwrap().join(".sag-pdf-parts"))
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
                .count(),
            2
        );
    }

    #[test]
    fn segmented_pdf_falls_back_per_part_and_retry_only_reads_cache() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("report.pdf");
        fs::write(&source, text_pdf(51)).unwrap();
        let output = dir.path().join(".sag-converted/report.pdf.md");
        let mut settings = Settings::default();
        settings.mineru.enabled = true;
        settings.mineru.provider = sag_protocol::mineru::MineruProvider::Official;
        let mut attempts = vec![];
        convert(
            &source,
            &output,
            &Docling::new(dir.path()),
            &settings,
            || false,
            |a| attempts.push(a),
        )
        .unwrap();
        let progress = &attempts.last().unwrap().segment_status.as_ref().unwrap().0;
        assert_eq!((progress.completed, progress.total), (2, 2));
        assert!(progress.active.is_empty());
        assert!(attempts
            .iter()
            .filter(|a| a.engine == "MinerU" && a.phase.is_none())
            .all(|a| a.error.is_some()));
        let first = fs::read(&output).unwrap();
        convert(
            &source,
            &output,
            &Docling::new(dir.path()),
            &settings,
            || false,
            |attempt| assert_eq!(attempt.phase.as_deref(), Some("segment"), "cached parts must only report progress"),
        )
        .unwrap();
        assert_eq!(fs::read(output).unwrap(), first);
    }

    #[test]
    fn concurrent_parts_tag_each_engine_outcome_with_its_original_pages() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("report.pdf");
        fs::write(&source, text_pdf(51)).unwrap();
        let mut settings = Settings::default();
        settings.mineru.enabled = true;
        let mut outcomes = vec![];
        convert(&source, &dir.path().join("out.md"), &Docling::new(dir.path()), &settings,
            || false, |attempt| {
                if attempt.phase.is_none() {
                    outcomes.push((attempt.segment.map(|s| s.start_page), attempt.engine));
                }
            }).unwrap();
        for start in [1, 51] {
            let engines = outcomes.iter().filter(|(page, _)| *page == Some(start))
                .map(|(_, engine)| engine.as_str()).collect::<Vec<_>>();
            assert_eq!(engines, ["MinerU", "anydoc"]);
        }
    }

    // A valid PDF whose trailer points at a missing catalog object: lopdf loads it
    // without an error and reports no pages, which is what object-stream exports
    // look like after lopdf recovers an unreadable cross-reference.
    fn pdf_without_a_resolvable_catalog() -> Vec<u8> {
        let mut bytes = text_pdf(1);
        let marker = b"/Root ";
        let start = bytes.windows(marker.len()).position(|window| window == marker).unwrap() + marker.len();
        let end = start + bytes[start..].iter().position(|byte| !byte.is_ascii_digit()).unwrap();
        bytes.splice(start..end, b"9".iter().copied());
        bytes
    }

    #[test]
    fn pdf_preflight_that_cannot_count_pages_still_falls_back() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("no-catalog.pdf");
        fs::write(&source, pdf_without_a_resolvable_catalog()).unwrap();
        let runtime = sag_protocol::runtime::RuntimeSettings::default();
        let error = crate::mineru::prepare_pdf_segments(&source, 512 * 1024 * 1024, &runtime, &|| false)
            .unwrap_err();
        // lopdf accepts the file, so this error is not a lopdf::Error and the old
        // fallback condition failed the file instead of reaching Docling.
        assert!(!error.chain().any(|cause| cause.is::<lopdf::Error>()));
        assert!(error.to_string().contains("PDF 中没有可解析页面"), "{error:#}");
        assert!(preflight_falls_back(&error));
    }

    #[test]
    fn configured_limits_and_cancellation_stay_fatal() {
        let cancelled = anyhow::Error::new(Failure::new(FailureKind::Cancelled, "已停止转换，未发布输出"));
        assert!(!preflight_falls_back(&cancelled));
        let pages = anyhow::Error::new(Failure::new(FailureKind::Memory, "文档页数超过配置上限"));
        assert!(!preflight_falls_back(&pages));
        assert!(preflight_falls_back(&anyhow::anyhow!("缺少 QPDF 拆页程序，请重新安装完整安装包")));
    }

    #[cfg(unix)]
    fn docling_recovery_fixture(dir: &Path) {
        use std::os::unix::fs::PermissionsExt;
        let home = dir.join("docling");
        fs::create_dir_all(home.join("bin")).unwrap();
        fs::write(home.join("ready"), "2.140.0").unwrap();
        let binary = home.join("bin/docling");
        fs::write(
            &binary,
            r#"#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
 if [ "$1" = '--output-file' ]; then shift; output="$1"; fi
 shift
done
printf '# recovered by alternate parser\n' > "$output"
"#,
        )
        .unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn pdf_split_preflight_failure_still_reaches_docling() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("repairable.pdf");
        fs::write(&source, "PDF rejected by the splitter").unwrap();
        docling_recovery_fixture(dir.path());
        let output = dir.path().join(".sag-converted/repaired.md");
        let mut attempts = vec![];
        convert(
            &source,
            &output,
            &Docling::new(dir.path()),
            &Settings::default(),
            || false,
            |a| attempts.push(a),
        )
        .unwrap();
        assert!(fs::read_to_string(output)
            .unwrap()
            .contains("recovered by alternate parser"));
        assert_eq!(
            attempts
                .iter()
                .filter(|a| a.phase.is_none())
                .map(|a| a.engine.as_str())
                .collect::<Vec<_>>(),
            ["anydoc", "Docling"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn chm_failures_are_final_even_when_docling_is_installed() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("broken.chm");
        fs::write(&source, "not a compiled help file").unwrap();
        docling_recovery_fixture(dir.path());
        let docling = Docling::new(dir.path());
        let output = dir.path().join(".sag-converted/broken.chm.md");
        let mut attempts = vec![];
        let error = convert(&source, &output, &docling, &Settings::default(), || false, |a| attempts.push(a))
            .unwrap_err();
        assert!(format!("{error:#}").contains("CHM 帮助文档无法读取"), "{error:#}");
        assert_eq!(
            attempts.iter().filter(|a| a.phase.is_none()).map(|a| a.engine.as_str()).collect::<Vec<_>>(),
            ["anydoc"]
        );
        assert!(!component_missing(&error));
        let error = docling.convert(&source, &output).unwrap_err();
        assert!(format!("{error:#}").contains("CHM 帮助文档无法读取"), "{error:#}");
        assert!(!output.exists());
    }

    // The icd_test.pdf failure: a valid PDF that lopdf can load but whose pages it
    // cannot enumerate. The preflight must not decide the file is unreadable.
    #[cfg(unix)]
    #[test]
    fn pdf_without_an_enumerated_catalog_still_reaches_docling() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("no-catalog.pdf");
        fs::write(&source, pdf_without_a_resolvable_catalog()).unwrap();
        docling_recovery_fixture(dir.path());
        let output = dir.path().join(".sag-converted/no-catalog.md");
        let mut attempts = vec![];
        convert(
            &source,
            &output,
            &Docling::new(dir.path()),
            &Settings::default(),
            || false,
            |attempt| attempts.push(attempt),
        )
        .unwrap();
        assert!(fs::read_to_string(output)
            .unwrap()
            .contains("recovered by alternate parser"));
        assert_eq!(
            attempts
                .iter()
                .filter(|attempt| attempt.phase.is_none())
                .map(|attempt| attempt.engine.as_str())
                .collect::<Vec<_>>(),
            ["anydoc", "Docling"]
        );
    }

    #[test]
    fn local_ocr_upgrade_to_mineru_waits_for_explicit_reindex() {
        use crate::store::Store;
        use rusqlite::{params, Connection};
        use sag_protocol::types::{ConversionStorage, DocumentParser};

        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("library");
        fs::create_dir(&library).unwrap();
        let data = dir.path().join("data");
        let db = data.join("index.sqlite");
        let store = Store::open(&db).unwrap();
        let _lock = local_ocr::test_lock();
        let _recognizer = local_ocr::set_test_recognizer(|_| panic!("the cached output must be reused"));
        let mut settings = store.settings().unwrap();
        settings.conversion_storage = ConversionStorage::Library;
        settings.document_parser = Some(DocumentParser::Mineru);
        settings.mineru.base_url = "http://127.0.0.1:0".into();
        settings.model_proxy.mode = sag_protocol::types::ProxyMode::None;
        store.save_settings(&settings).unwrap();
        crate::mineru::save_key(&data, &settings.mineru, "fixture-key").unwrap();

        let registered = store.add_root(&library).unwrap();
        let root = Path::new(&registered);
        let source = root.join("cached.pdf");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/anydoc/pdf-handmade-mixed.pdf");
        fs::copy(fixture, &source).unwrap();
        let output = crate::docling::output_path(root, &source).unwrap();
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        fs::write(&output, "savedocrfixture").unwrap();
        let source_key = local_ocr::source_hash(&crate::docling::fingerprint(&source).unwrap(), &local_ocr::identity());
        let sql = Connection::open(&db).unwrap();
        sql.execute(
            "INSERT INTO conversions(source,root,source_hash,output,output_hash,valid) VALUES(?,?,?,?,?,1)",
            params![source.to_str(), registered, source_key, output.to_str(), crate::docling::fingerprint(&output).unwrap()],
        ).unwrap();
        drop(store);

        let reopened = Store::open(&db).unwrap();
        let status = || sql.query_row("SELECT status FROM conversion_states WHERE source=?", [source.to_str()], |row| row.get::<_, String>(0)).unwrap();
        reopened.scan_basic(&registered, |_| {}).unwrap();
        assert_eq!(status(), "complete");
        reopened.prepare_reindex().unwrap();
        reopened.scan_basic(&registered, |_| {}).unwrap();
        assert_eq!(status(), "awaiting_ocr");
        assert_eq!(reopened.enhance(&registered, |_| {}).unwrap(), 1);
        assert_eq!(status(), "enhancement_failed");
        let error: String = sql.query_row("SELECT error FROM conversion_states WHERE source=?", [source.to_str()], |row| row.get(0)).unwrap();
        assert!(error.contains("MinerU"), "{error}");
        assert_eq!(fs::read_to_string(&output).unwrap(), "savedocrfixture");
        assert_eq!(reopened.search_files("savedocrfixture", &[], 5).unwrap().len(), 1);
    }

    #[test]
    fn folder_cloud_formats_save_without_docling_but_media_still_requires_component() {
        let dir=tempfile::tempdir().unwrap();let root=dir.path().join("library");fs::create_dir(&root).unwrap();
        let store=crate::store::Store::open(&dir.path().join("data/index.sqlite")).unwrap();let registered=store.add_root(&root).unwrap();store.scan(&registered,|_|{}).unwrap();
        let mut settings=store.settings().unwrap();settings.mineru.provider=sag_protocol::mineru::MineruProvider::Ai302;
        crate::mineru::save_key(&dir.path().join("data"),&settings.mineru,"fixture-key").unwrap();
        assert!(store.settings().unwrap().mineru.enabled);
        store.save_settings(&settings).unwrap();
        let mut options=store.folder_index_options(&root).unwrap();options.convert_other_formats=true;options.conversion_formats=Some(vec!["pdf".into()]);
        store.save_folder_index_options(&root,&options,false).unwrap();
        assert_eq!(store.folder_index_options(&root).unwrap().conversion_formats,Some(vec!["pdf".into()]));
        let open=sag_protocol::mineru::MineruConfig{enabled:true,..Default::default()};
        let settings = Settings { mineru: open, ..Settings::default() };
        assert_eq!(local_formats(&Some(vec!["pdf".into(),"png".into()]),&settings),Some(vec!["png".into()]));
        options.conversion_formats=Some(vec!["wav".into()]);assert!(store.save_folder_index_options(&root,&options,false).is_err());
        crate::mineru::clear_key(&dir.path().join("data"), &settings.mineru).unwrap();
        assert!(!store.settings().unwrap().mineru.enabled);
    }
    #[test]
    fn mineru_first_then_anydoc_then_docling_and_stops_at_success() {
        let mut seen = vec![];
        let mut reports = vec![];
        let chosen = run_engines(
            &["MinerU", "anydoc", "Docling"],
            &|| false,
            |engine| {
                seen.push(engine.to_string());
                if engine == "Docling" {
                    Ok(())
                } else {
                    anyhow::bail!("test rejection")
                }
            },
            |attempt| reports.push(attempt),
        )
        .unwrap();
        assert_eq!(seen, ["MinerU", "anydoc", "Docling"]);
        assert_eq!(chosen, "Docling");
        let reports: Vec<_> = reports.iter().filter(|attempt| attempt.phase.is_none()).collect();
        assert_eq!(reports.len(), 3);
        assert!(reports[0].error.is_some());
        assert!(reports[2].error.is_none());
        let mut seen = vec![];
        run_engines(
            &["MinerU", "anydoc", "Docling"],
            &|| false,
            |engine| {
                seen.push(engine.to_string());
                Ok(())
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(seen, ["MinerU"]);
    }
    #[test]
    fn enabled_cloud_with_missing_key_falls_back_to_real_builtin_parser() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("report.docx");
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("[Content_Types].xml", options).unwrap();
        zip.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#).unwrap();
        zip.start_file("word/document.xml", options).unwrap();
        zip.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>builtin fallback evidence</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
        let original = zip.finish().unwrap().into_inner();
        fs::write(&source, &original).unwrap();
        let output = dir.path().join(".sag-converted/report.md");
        let mut settings = Settings::default();
        settings.mineru.enabled = true;
        assert!(!mineru_supports(&source,&settings.mineru));
        settings.mineru.provider=sag_protocol::mineru::MineruProvider::Ai302;
        let mut attempts = vec![];
        convert(
            &source,
            &output,
            &Docling::new(dir.path()),
            &settings,
            || false,
            |attempt| attempts.push(attempt),
        )
        .unwrap();
        assert!(fs::read_to_string(&output)
            .unwrap()
            .contains("builtin fallback evidence"));
        assert_eq!(
            attempts
                .iter()
                .filter(|attempt| attempt.phase.is_none())
                .map(|attempt| attempt.engine.as_str())
                .collect::<Vec<_>>(),
            ["anydoc"]
        );
        assert!(attempts[0].error.is_none());
        assert_eq!(fs::read(&source).unwrap(), original);
    }
    #[test]
    fn cancellation_prevents_fallback_and_all_failures_are_preserved() {
        let stopped = std::cell::Cell::new(false);
        let mut seen = vec![];
        let result = run_engines(
            &["MinerU", "anydoc"],
            &|| stopped.get(),
            |engine| {
                seen.push(engine.to_string());
                stopped.set(true);
                anyhow::bail!("network stopped")
            },
            |_| {},
        );
        assert!(result.is_err());
        assert_eq!(seen, ["MinerU"]);
        let error = run_engines(
            &["MinerU", "anydoc"],
            &|| false,
            |engine| anyhow::bail!("{engine} failed"),
            |_| {},
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("MinerU failed") && error.contains("anydoc failed"));
    }
}

#[cfg(test)]
mod parser_start_tests {
    use super::*;
    #[test]
    fn reports_each_parser_before_work_including_fallback() {
        let active = std::cell::RefCell::new(String::new());
        let seen = std::cell::RefCell::new(Vec::new());
        run_engines(&["MinerU", "anydoc", "Docling"], &|| false, |engine| {
            assert_eq!(*active.borrow(), engine, "parser must be visible before work starts");
            seen.borrow_mut().push(engine.to_string());
            if engine == "Docling" { Ok(()) } else { bail!("fallback") }
        }, |attempt| {
            if attempt.phase.as_deref() == Some("starting") { *active.borrow_mut() = attempt.engine; }
            else if attempt.phase.is_none() { active.borrow_mut().clear(); }
        }).unwrap();
        assert_eq!(*seen.borrow(), ["MinerU", "anydoc", "Docling"]);
        assert!(active.borrow().is_empty());
    }
}
