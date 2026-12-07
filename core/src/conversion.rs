//! Ordered parsing and per-engine history; only complete output is published.
use crate::{
    anydoc,
    docling::Docling,
    process_supervisor::{Failure, FailureKind},
};
use anyhow::{bail, Context, Result};
use sag_protocol::types::Settings;
use std::{fs, path::Path, time::Instant};

mod pdf_segments;

pub struct Attempt {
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
            phase: Some("starting".into()),
            engine: (*engine).into(),
            elapsed_ms: 0,
            error: None,
        });
        let started = Instant::now();
        let result = convert(engine);
        let message = result.as_ref().err().map(|error| format!("{error:#}"));
        report(Attempt {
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

fn cloud_supports(source:&Path, config:&sag_protocol::mineru::MineruConfig)->bool {
    config.enabled && crate::mineru::supports(source) && (config.provider != sag_protocol::mineru::MineruProvider::Ai302 || source.extension().is_some_and(|ext|ext.eq_ignore_ascii_case("pdf")))
}
pub(crate) fn local_formats(formats:&Option<Vec<String>>,config:&sag_protocol::mineru::MineruConfig)->Option<Vec<String>> {
    formats.as_ref().map(|formats|formats.iter().filter(|extension|!cloud_supports(Path::new(&format!("file.{extension}")),config)).cloned().collect())
}

pub fn identity(source: &Path, settings: &Settings) -> String {
    let base = engine_identity(source, settings);
    if source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    {
        format!(
            "pdf-segments-v1:{}:{}:{base}",
            crate::mineru::PDF_SEGMENT_PAGES,
            crate::docling_component::VERSION
        )
    } else {
        base
    }
}

fn engine_identity(source: &Path, settings: &Settings) -> String {
    let local = if anydoc::handles(source) {
        anydoc::CACHE_VERSION
    } else {
        "docling-v1"
    };
    let cloud = if cloud_supports(source, &settings.mineru) {
        settings.mineru.content_identity()
    } else {
        "local".into()
    };
    if cloud == "local"
        && settings.runtime.content_identity()
            == sag_protocol::runtime::RuntimeSettings::default().content_identity()
    {
        return if anydoc::handles(source) {
            anydoc::CACHE_VERSION.into()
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
    convert_with_figures(source, output, output, docling, settings, cancel, report)
}

/// Like [`convert`], for callers that convert into a staging file.
///
/// `figure_output` is where the result will finally be published. Pictures
/// extracted on the way live beside it, so retries and cached PDF parts keep
/// finding them; `crate::figures::publish` makes them current once the text is.
pub fn convert_with_figures(
    source: &Path,
    output: &Path,
    figure_output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    mut report: impl FnMut(Attempt),
) -> Result<()> {
    if cancel() {
        bail!("已停止转换，未发布输出")
    }
    if fs::metadata(source)?.len() > settings.runtime.conversion_input_mib as u64 * 1024 * 1024 {
        return Err(Failure::new(FailureKind::Memory, "文档超过配置的转换输入大小限制").into());
    }
    let figures = crate::figures::FigureCollector::new(figure_output)?;
    if source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    {
        let limit = if cloud_supports(source, &settings.mineru) {
            settings.mineru.provider.upload_limit_bytes()
        } else {
            settings.runtime.conversion_input_mib as u64 * 1024 * 1024
        };
        let parts =
            match crate::mineru::prepare_pdf_segments(source, limit, &settings.runtime, &cancel) {
                Ok(parts) => parts,
                // Docling's alternate backend can repair PDFs rejected by lopdf.
                // Preparation incompatibility must not bypass the parser chain.
                Err(error) if error.chain().any(|cause| cause.is::<lopdf::Error>()) => {
                    return convert_whole(source, output, docling, settings, cancel, report, &figures);
                }
                Err(error) => return Err(error),
            };
        if parts.len() > 1 {
            return pdf_segments::convert_parts(
                &parts,
                output,
                &identity(source, settings),
                settings.runtime.conversion_output_mib as u64 * 1024 * 1024,
                &cancel,
                &figures,
                |part, input, result| {
                    convert_single(
                        input,
                        result,
                        docling,
                        settings,
                        &cancel,
                        &mut report,
                        Some(part.start),
                        Some(&figures),
                    )
                },
            );
        }
    }
    convert_whole(source, output, docling, settings, cancel, report, &figures)
}

fn convert_whole(
    source: &Path,
    output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    report: impl FnMut(Attempt),
    figures: &std::sync::Arc<crate::figures::FigureCollector>,
) -> Result<()> {
    convert_single(source, output, docling, settings, cancel, report, None, Some(figures))?;
    // A photo or a scan is its own figure: the answer can show it beside its text.
    if let Some(extension) = displayable_image(source) {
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
    let text = fs::read_to_string(output).context("读取转换结果失败")?;
    let cleaned = figures.finalize(&text)?;
    if cleaned != text {
        fs::write(output, cleaned)?;
    }
    Ok(())
}

/// Formats the answer view can load; other image types are only read for their text.
fn displayable_image(source: &Path) -> Option<&'static str> {
    let extension = source.extension()?.to_str()?.to_ascii_lowercase();
    ["png", "jpg", "jpeg", "gif", "webp"]
        .into_iter()
        .find(|known| *known == extension)
}

fn convert_single(
    source: &Path,
    output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: impl Fn() -> bool + Sync,
    report: impl FnMut(Attempt),
    original_start: Option<u32>,
    figures: Option<&std::sync::Arc<crate::figures::FigureCollector>>,
) -> Result<()> {
    if cancel() {
        bail!("已停止转换，未发布输出")
    }
    if fs::metadata(source)?.len() > settings.runtime.conversion_input_mib as u64 * 1024 * 1024 {
        return Err(Failure::new(FailureKind::Memory, "文档超过配置的转换输入大小限制").into());
    }
    let mut engines = vec![];
    if cloud_supports(source, &settings.mineru) {
        engines.push("MinerU")
    }
    if anydoc::handles(source) {
        engines.push("anydoc")
    }
    engines.push("Docling");
    let parent = output.parent().context("转换输出缺少父目录")?;
    fs::create_dir_all(parent)?;
    let temporary = tempfile::NamedTempFile::new_in(parent)?;
    let report = std::cell::RefCell::new(report);
    run_engines(
        &engines,
        &cancel,
        |engine| {
            // Every fallback gets a fresh, unpublished result path.
            fs::write(temporary.path(), b"")?;
            match engine {
                "MinerU" => {
                    let key = crate::mineru::key(docling.data_directory(), &settings.mineru)?;
                    let progress = |phase: &str| {
                        report.borrow_mut()(Attempt {
                            phase: Some(phase.into()),
                            engine: "MinerU".into(),
                            elapsed_ms: 0,
                            error: None,
                        });
                    };
                    if let Some(start) = original_start {
                        crate::mineru::convert_pdf_segment_with_runtime_figures(
                            source,
                            temporary.path(),
                            &settings.mineru,
                            &key,
                            &settings.runtime,
                            &cancel,
                            &progress,
                            start,
                            figures,
                        )?;
                    } else {
                        crate::mineru::convert_with_runtime_figures(
                            source,
                            temporary.path(),
                            &settings.mineru,
                            &key,
                            &settings.runtime,
                            &cancel,
                            &progress,
                            figures,
                        )?;
                    }
                }
                "anydoc" => match anydoc::convert_with_runtime(
                    source,
                    temporary.path(),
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
                _ => docling.convert_docling_with_runtime_figures(
                    source,
                    temporary.path(),
                    &settings.runtime,
                    &cancel,
                    figures,
                    original_start.map_or(0, |start| start.saturating_sub(1)),
                )?,
            }
            let size = fs::metadata(temporary.path())?.len();
            if size > settings.runtime.conversion_output_mib as u64 * 1024 * 1024 {
                return Err(Failure::new(FailureKind::Memory, "转换输出超过配置的大小限制").into());
            }
            anyhow::ensure!(
                !fs::read_to_string(temporary.path())?.trim().is_empty(),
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
        let engines = attempts
            .iter()
            .filter(|a| a.phase.is_none())
            .map(|a| a.engine.as_str())
            .collect::<Vec<_>>();
        assert_eq!(engines, ["MinerU", "anydoc", "MinerU", "anydoc"]);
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
            |_| panic!("successful parts should be cached"),
        )
        .unwrap();
        assert_eq!(fs::read(output).unwrap(), first);
    }

    #[cfg(unix)]
    #[test]
    fn pdf_split_preflight_failure_still_reaches_docling() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("repairable.pdf");
        fs::write(&source, "PDF rejected by the splitter").unwrap();
        let home = dir.path().join("docling");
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
        assert_eq!(local_formats(&Some(vec!["pdf".into(),"png".into()]),&open),Some(vec!["png".into()]));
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
        assert!(!cloud_supports(&source,&settings.mineru));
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
    #[cfg(unix)]
    #[test]
    fn a_photo_is_its_own_figure_and_publishes_with_the_text() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("photo.png");
        fs::write(&source, crate::figures::test_png(300, 200, 9)).unwrap();
        let home = dir.path().join("docling");
        fs::create_dir_all(home.join("bin")).unwrap();
        fs::write(home.join("ready"), "2.140.0").unwrap();
        let binary = home.join("bin/docling");
        fs::write(
            &binary,
            "#!/bin/sh\nset -eu\nwhile [ \"$#\" -gt 0 ]; do\n if [ \"$1\" = '--output-file' ]; then shift; output=\"$1\"; fi\n shift\ndone\nprintf 'recognized text\\n' > \"$output\"\n",
        )
        .unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        let staged = dir.path().join(".sag-converted/.sag-pending-1.md");
        let output = dir.path().join(".sag-converted/photo.png.md");
        convert_with_figures(
            &source,
            &staged,
            &output,
            &Docling::new(dir.path()),
            &Settings::default(),
            || false,
            |_| {},
        )
        .unwrap();
        assert!(fs::read_to_string(&staged).unwrap().contains("recognized text"));
        // The staged text moves into place, and only then do the figures become current.
        assert!(crate::figures::manifest_figures(&output, &[(1, 9)]).unwrap().is_empty());
        fs::rename(&staged, &output).unwrap();
        crate::figures::publish(&output).unwrap();
        let figures = crate::figures::manifest_figures(&output, &[(1, 1)]).unwrap();
        assert_eq!(figures.len(), 1);
        assert_eq!(figures[0].caption, "photo");
        assert!(Path::new(&figures[0].path).is_file());
    }

    /// Opt-in acceptance with the installed Docling component. A PDF whose page holds a
    /// chart must come back with the chart as a figure that keeps its caption and page:
    /// SAG_FIGURE_ACCEPTANCE_PDF=<pdf> SAG_FIGURE_ACCEPTANCE_DOCLING=<docling home>
    #[cfg(unix)]
    #[test]
    #[ignore = "requires SAG_FIGURE_ACCEPTANCE_PDF and SAG_FIGURE_ACCEPTANCE_DOCLING"]
    fn real_docling_exports_the_chart_of_a_pdf() {
        let pdf = std::path::PathBuf::from(std::env::var("SAG_FIGURE_ACCEPTANCE_PDF").unwrap());
        let component = std::path::PathBuf::from(std::env::var("SAG_FIGURE_ACCEPTANCE_DOCLING").unwrap());
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        fs::create_dir_all(root.join(".sag-converted")).unwrap();
        let root = root.canonicalize().unwrap();
        fs::copy(&pdf, root.join("report.pdf")).unwrap();
        let data = dir.path().join("data");
        fs::create_dir_all(&data).unwrap();
        std::os::unix::fs::symlink(&component, data.join("docling")).unwrap();
        let docling = Docling::new(&data);
        assert!(
            docling.has_profile(sag_protocol::DoclingProfile::Documents),
            "installed document component required"
        );
        let output = root.join(".sag-converted/report.pdf.md");
        let staged = root.join(".sag-converted/.sag-pending-1.md");
        let figures = crate::figures::FigureCollector::new(&output).unwrap();
        docling
            .convert_docling_with_runtime_figures(
                &root.join("report.pdf"),
                &staged,
                &sag_protocol::runtime::RuntimeSettings::default(),
                || false,
                Some(&figures),
                0,
            )
            .unwrap();
        let text = fs::read_to_string(&staged).unwrap();
        assert!(
            text.contains("[图片：Figure 1: Quarterly revenue by region in millions of dollars.]<!--sag-figure:"),
            "{text}"
        );
        assert!(!text.contains("sagfig/"), "exported links must not survive: {text}");
        fs::write(&output, figures.finalize(&text).unwrap()).unwrap();
        crate::figures::publish(&output).unwrap();
        let found = crate::figures::manifest_figures(&output, &[(1, 1000)]).unwrap();
        assert_eq!(found.len(), 1, "{text}");
        assert_eq!(found[0].page, Some(1));
        assert!(found[0].caption.starts_with("Figure 1"), "{:?}", found[0]);
        let image = fs::read(&found[0].path).unwrap();
        assert!(image.starts_with(b"\x89PNG"), "the exported chart is a PNG");
        assert!(image.len() > 2000, "the chart keeps real pixels, not a stub");
        println!("acceptance passed: {} bytes, caption {:?}, page {:?}", image.len(), found[0].caption, found[0].page);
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
