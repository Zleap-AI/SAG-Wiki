//! Selective per-page PDF conversion: retain native text-layer pages and send
//! only sparse/image-only pages (`pages_needing_ocr`) to Docling, then splice
//! both streams back in exact page order.
use super::Attempt;
use crate::{
    docling::Docling,
    mineru::PDF_SEGMENT_PAGES,
    process_supervisor::{Failure, FailureKind},
};
use anyhow::{ensure, Context, Result};
use sag_protocol::types::Settings;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::{Duration, Instant},
};

pub(super) enum SelectiveOutcome {
    /// Complete Markdown was atomically written to `output`.
    Converted,
    /// Document is better handled by the existing whole/segmented parser path
    /// (e.g., pure scan, tiny PDF, or extraction incompatibility).
    FallbackToFull,
}

/// Group sorted 1-based page numbers into contiguous inclusive ranges capped at `max_span`.
pub(crate) fn group_page_ranges(pages: &[u32], max_span: u32) -> Vec<(u32, u32)> {
    if pages.is_empty() || max_span == 0 {
        return vec![];
    }
    let unique: BTreeSet<u32> = pages.iter().copied().filter(|&p| p > 0).collect();
    let mut ranges = vec![];
    let mut iter = unique.into_iter();
    let Some(mut start) = iter.next() else {
        return vec![];
    };
    let mut end = start;
    for page in iter {
        if page == end + 1 && (page - start + 1) <= max_span {
            end = page;
        } else {
            ranges.push((start, end));
            start = page;
            end = page;
        }
    }
    ranges.push((start, end));
    ranges
}

/// Extract an inclusive 1-based page range `start..=end` into `dest`, preferring
/// QPDF when available and falling back to pure-Rust `lopdf` page subsetting.
pub(crate) fn extract_page_subset(
    source_bytes: &[u8],
    qpdf_input: &Path,
    total_pages: u32,
    start: u32,
    end: u32,
    dest: &Path,
    cancel: &impl Fn() -> bool,
) -> Result<()> {
    ensure!(start >= 1 && end >= start && end <= total_pages, "页码范围无效");
    let qpdf = crate::mineru::splitter_path();
    if qpdf.is_file() {
        let mut command = std::process::Command::new(&qpdf);
        command
            .arg("--warning-exit-0")
            .arg("--deterministic-id")
            .arg("--empty")
            .arg("--pages")
            .arg(qpdf_input)
            .arg(format!("{start}-{end}"))
            .arg("--")
            .arg(dest);
        if crate::process_supervisor::run(
            &mut command,
            crate::process_supervisor::Limits {
                timeout: Duration::from_secs(60),
                memory_bytes: None,
            },
            cancel,
            |_| {},
        )
        .is_ok()
            && dest.is_file()
        {
            return Ok(());
        }
    }
    let mut doc = lopdf::Document::load_mem(source_bytes).context("lopdf 加载 PDF 失败")?;
    let to_delete: Vec<u32> = (1..=total_pages)
        .filter(|&p| p < start || p > end)
        .collect();
    doc.delete_pages(&to_delete);
    doc.prune_objects();
    doc.save(dest).context("lopdf 保存拆页 PDF 失败")?;
    Ok(())
}

/// Assemble ordered Markdown from native text-layer pages and Docling OCR ranges.
pub(crate) fn splice_markdown(
    total_pages: u32,
    text_pages: &BTreeMap<u32, String>,
    ocr_ranges: &BTreeMap<u32, (u32, String)>,
    output_limit: usize,
) -> Result<String> {
    let mut out = String::new();
    let mut page = 1u32;
    while page <= total_pages {
        if let Some((end, markdown)) = ocr_ranges.get(&page) {
            if !markdown.trim().is_empty() {
                let marker = format!("\n\n<!-- source-pages:{page}-{end} -->\n\n");
                if out.len() + marker.len() + markdown.len() > output_limit {
                    return Err(Failure::new(
                        FailureKind::Memory,
                        "PDF 合并正文超过配置的大小限制",
                    )
                    .into());
                }
                out.push_str(&marker);
                out.push_str(markdown.trim());
            }
            page = end.saturating_add(1);
            continue;
        }
        if let Some(markdown) = text_pages.get(&page) {
            if !markdown.trim().is_empty() {
                let marker = format!("\n\n<!-- source-pages:{page}-{page} -->\n\n");
                if out.len() + marker.len() + markdown.len() > output_limit {
                    return Err(Failure::new(
                        FailureKind::Memory,
                        "PDF 合并正文超过配置的大小限制",
                    )
                    .into());
                }
                out.push_str(&marker);
                out.push_str(markdown.trim());
            }
        }
        page += 1;
    }
    Ok(out)
}

/// Attempt selective per-page PDF extraction & OCR splicing for local mixed PDFs.
///
/// Only activates for multi-page mixed PDFs (`total_pages >= 3`) where some pages
/// have a usable text layer and a strict non-empty subset require OCR. Clean
/// all-text PDFs, pure-scan PDFs, and tiny 1–2 page PDFs fall through to the
/// existing parser path so callers that explicitly request full Docling
/// enhancement keep their exact semantics.
pub(super) fn try_convert(
    source: &Path,
    output: &Path,
    docling: &Docling,
    settings: &Settings,
    cancel: &(impl Fn() -> bool + Sync),
    report: &mut impl FnMut(Attempt),
) -> Result<SelectiveOutcome> {
    if cancel() {
        return Err(Failure::new(FailureKind::Cancelled, "已停止转换，未发布输出").into());
    }
    let runtime = &settings.runtime;
    let bytes = fs::read(source)?;
    let (tx, rx) = std::sync::mpsc::channel();
    let started = Instant::now();
    std::thread::Builder::new()
        .name("pdf-selective".into())
        .spawn(move || {
            let extracted = pdf_inspector::extract_pages_markdown_mem(&bytes, None);
            let _ = tx.send((extracted, bytes));
        })?;
    let (extraction, bytes) = loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok((Ok(extracted), bytes)) => break (extracted, bytes),
            Ok((Err(_), _)) => return Ok(SelectiveOutcome::FallbackToFull),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if cancel() {
                    return Err(Failure::new(FailureKind::Cancelled, "已停止转换，未发布输出").into());
                }
                if started.elapsed() >= Duration::from_secs(runtime.anydoc_timeout_secs) {
                    return Ok(SelectiveOutcome::FallbackToFull);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Ok(SelectiveOutcome::FallbackToFull);
            }
        }
    };

    let total_pages = extraction.pages.len();
    if total_pages == 0 {
        return Ok(SelectiveOutcome::FallbackToFull);
    }
    if total_pages > runtime.max_document_pages {
        return Err(Failure::new(
            FailureKind::Memory,
            format!("PDF 页数超过配置上限（{total_pages} > {}）", runtime.max_document_pages),
        )
        .into());
    }

    let mut text_pages: BTreeMap<u32, String> = BTreeMap::new();
    let mut ocr_pages: Vec<u32> = vec![];
    for page in extraction.pages {
        let one_based = page.page + 1;
        if page.needs_ocr {
            ocr_pages.push(one_based);
        } else if page.markdown.chars().any(char::is_alphanumeric) {
            text_pages.insert(one_based, page.markdown);
        }
    }

    // Selective OCR splicing only applies to multi-page mixed documents (>= 3 pages)
    // with both usable text-layer pages and a strict non-empty subset needing OCR.
    if text_pages.is_empty()
        || ocr_pages.is_empty()
        || total_pages < 3
        || ocr_pages.len() >= total_pages
    {
        return Ok(SelectiveOutcome::FallbackToFull);
    }

    let total_u32 = u32::try_from(total_pages).unwrap_or(u32::MAX);
    let output_limit = runtime.conversion_output_mib * 1024 * 1024;
    let parent = output.parent().context("转换输出缺少父目录")?;
    fs::create_dir_all(parent)?;

    let ranges = group_page_ranges(&ocr_pages, PDF_SEGMENT_PAGES);
    let work = tempfile::Builder::new()
        .prefix(".sag-pdf-selective-")
        .tempdir_in(parent)?;
    let qpdf_input = work.path().join("source.pdf");
    if crate::mineru::splitter_path().is_file() {
        fs::write(&qpdf_input, &bytes)?;
    }

    let session = docling.pdf_session(runtime);
    let mut ocr_results: BTreeMap<u32, (u32, String)> = BTreeMap::new();
    let mut remaining = output_limit.saturating_sub(text_pages.values().map(String::len).sum());
    for (idx, &(start, end)) in ranges.iter().enumerate() {
        if cancel() {
            return Err(Failure::new(FailureKind::Cancelled, "已停止转换，未发布输出").into());
        }
        let name = format!("ocr-{start}-{end}.pdf");
        let sub_pdf = work.path().join(&name);
        if extract_page_subset(&bytes, &qpdf_input, total_u32, start, end, &sub_pdf, cancel).is_err()
        {
            return Ok(SelectiveOutcome::FallbackToFull);
        }
        let sub_md = work.path().join(format!("ocr-{start}-{end}.md"));
        let seg_started = Instant::now();
        report(Attempt {
            segment_status: None,
            segment: Some(sag_protocol::ConversionSegment {
                current: idx + 1,
                total: ranges.len(),
                start_page: start,
                end_page: end,
            }),
            phase: Some("selective_ocr".into()),
            engine: "Docling".into(),
            elapsed_ms: 0,
            error: None,
        });
        match session.convert(&sub_pdf, &sub_md, cancel) {
            Ok(()) => {
                let Some(text) = super::pdf_segments::read_cached(&sub_md, output_limit as u64)? else {
                    return Ok(SelectiveOutcome::FallbackToFull);
                };
                let body = super::pdf_segments::segment_body(&text, &name, ".sag-pdf-selective-");
                if body.trim().is_empty() {
                    return Ok(SelectiveOutcome::FallbackToFull);
                }
                remaining = remaining.checked_sub(body.len()).ok_or_else(|| {
                    Failure::new(FailureKind::Memory, "PDF 合并正文超过配置的大小限制")
                })?;
                ocr_results.insert(start, (end, body.to_owned()));
                report(Attempt {
                    segment_status: None,
                    segment: Some(sag_protocol::ConversionSegment {
                        current: idx + 1,
                        total: ranges.len(),
                        start_page: start,
                        end_page: end,
                    }),
                    phase: None,
                    engine: "Docling".into(),
                    elapsed_ms: seg_started.elapsed().as_millis() as u64,
                    error: None,
                });
            }
            Err(error) => {
                // Propagate cancellation, memory limits, or missing component directly;
                // other parse errors fall back to the full Docling path.
                if cancel()
                    || crate::docling::component_missing(&error)
                    || super::resource_failure(&error)
                {
                    return Err(error);
                }
                return Ok(SelectiveOutcome::FallbackToFull);
            }
        }
    }

    let merged = splice_markdown(total_u32, &text_pages, &ocr_results, output_limit)?;
    if merged.trim().is_empty() {
        return Ok(SelectiveOutcome::FallbackToFull);
    }
    let temp = tempfile::NamedTempFile::new_in(parent)?.into_temp_path();
    fs::write(&temp, merged)?;
    if cancel() {
        return Err(Failure::new(FailureKind::Cancelled, "已停止转换，未发布输出").into());
    }
    temp.persist(output).map_err(|e| e.error)?;
    Ok(SelectiveOutcome::Converted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn multi_page_pdf(page_texts: &[Option<&str>]) -> Vec<u8> {
        use lopdf::{dictionary, Document, Object, Stream};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font = doc.add_object(
            dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"},
        );
        let mut kids: Vec<Object> = vec![];
        for text in page_texts {
            let (stream, resources) = match text {
                Some(t) => (
                    doc.add_object(Stream::new(
                        dictionary! {},
                        format!("BT /F1 12 Tf 20 30 Td ({t}) Tj ET").into_bytes(),
                    )),
                    dictionary! {"Font" => dictionary!{"F1" => font}},
                ),
                None => {
                    let scan = doc.add_object(Stream::new(
                        dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => 2,
                            "Height" => 2, "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8},
                        vec![255, 40, 80, 255],
                    ));
                    (
                        doc.add_object(Stream::new(dictionary! {}, b"q 200 0 0 100 0 0 cm /Scan Do Q".to_vec())),
                        dictionary! {"XObject" => dictionary! {"Scan" => scan}},
                    )
                }
            };
            let page = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 200.into(), 100.into()],
                "Contents" => stream,
                "Resources" => resources,
            });
            kids.push(page.into());
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => page_texts.len() as i64,
            }),
        );
        let catalog = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages_id});
        doc.trailer.set("Root", catalog);
        let mut out = vec![];
        doc.save_to(&mut out).unwrap();
        out
    }

    #[test]
    fn group_page_ranges_merges_contiguous_and_caps_span() {
        assert_eq!(group_page_ranges(&[12, 45, 46, 47, 300, 12], 50), vec![(12, 12), (45, 47), (300, 300)]);
        assert_eq!(group_page_ranges(&[1, 2, 3, 4, 5], 2), vec![(1, 2), (3, 4), (5, 5)]);
        assert!(group_page_ranges(&[], 50).is_empty());
    }

    #[test]
    fn lopdf_subset_extracts_exact_sparse_pages() {
        let bytes = multi_page_pdf(&[
            Some("Chapter one text"),
            None,
            Some("Chapter three text"),
            None,
            Some("Chapter five text"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("subset.pdf");
        extract_page_subset(&bytes, &dir.path().join("unused.pdf"), 5, 2, 2, &dest, &|| false)
            .unwrap();
        let loaded = lopdf::Document::load(&dest).unwrap();
        assert_eq!(loaded.get_pages().len(), 1);

        let dest2 = dir.path().join("subset2.pdf");
        extract_page_subset(&bytes, &dir.path().join("unused.pdf"), 5, 3, 5, &dest2, &|| false)
            .unwrap();
        let loaded2 = lopdf::Document::load(&dest2).unwrap();
        assert_eq!(loaded2.get_pages().len(), 3);
    }

    #[test]
    fn splice_markdown_interleaves_native_text_and_ocr_in_page_order() {
        let mut text = BTreeMap::new();
        text.insert(1, "Page one native".into());
        text.insert(4, "Page four native".into());
        let mut ocr = BTreeMap::new();
        ocr.insert(2, (3, "Pages two and three OCR".into()));
        let merged = splice_markdown(4, &text, &ocr, 1024 * 1024).unwrap();
        let p1 = merged.find("Page one native").unwrap();
        let p23 = merged.find("Pages two and three OCR").unwrap();
        let p4 = merged.find("Page four native").unwrap();
        assert!(p1 < p23 && p23 < p4);
        assert!(merged.contains("<!-- source-pages:1-1 -->"));
        assert!(merged.contains("<!-- source-pages:2-3 -->"));
        assert!(merged.contains("<!-- source-pages:4-4 -->"));
    }

    #[test]
    fn selective_ocr_drops_the_temporary_link_and_preserves_document_links() {
        let header = "[ocr-2-2.pdf](<../.sag-pdf-selective-test/ocr-2-2.pdf>)";
        let content = "[figure](<assets/figure.png>)\n\nPage two";
        let segment = format!("{header}\n\n{content}");
        let body = super::super::pdf_segments::segment_body(&segment, "ocr-2-2.pdf", ".sag-pdf-selective-");
        assert_eq!(body, content);
        let author_link = "[ocr-2-2.pdf](<docs/ocr-2-2.pdf>)\n\nPage two";
        assert_eq!(super::super::pdf_segments::segment_body(author_link, "ocr-2-2.pdf", ".sag-pdf-selective-"), author_link);
    }

    #[test]
    fn selective_ocr_keeps_native_pages_immediately_after_scanned_pages() {
        let dir = tempfile::tempdir().unwrap();
        let docling = Docling::new(dir.path());
        let source = dir.path().join("guide.pdf");
        let output = dir.path().join("guide.md");
        for scan in [0, 1] {
            let mut pages = [Some("The handbook contains five chapters."),
                Some("Read the installation guide before starting."), Some("The appendix lists available options.")];
            pages[scan] = None;
            fs::write(&source, multi_page_pdf(&pages)).unwrap();

            // Observe the range the production converter hands to Docling. No model
            // is installed in this directory, so execution stops just after selection.
            let mut ranges = vec![];
            let result = try_convert(&source, &output, &docling, &Settings::default(), &|| false, &mut |attempt| {
                if let Some(segment) = attempt.segment {
                    ranges.push((segment.start_page, segment.end_page));
                }
            });
            let page_number = scan as u32 + 1;
            assert_eq!(ranges, [(page_number, page_number)]);
            assert!(result.is_err_and(|error| crate::docling::component_missing(&error)));
        }
    }

    #[test]
    fn all_text_and_pure_scan_pdfs_fall_back_to_full_pipeline() {
        let dir = tempfile::tempdir().unwrap();
        let docling = Docling::new(&dir.path().join("missing-docling"));
        let settings = Settings::default();

        let text_source = dir.path().join("manual.pdf");
        let text_output = dir.path().join("manual.md");
        fs::write(
            &text_source,
            multi_page_pdf(&[
                Some("Page one evidence"),
                Some("Page two evidence"),
                Some("Page three evidence"),
            ]),
        )
        .unwrap();
        let outcome =
            try_convert(&text_source, &text_output, &docling, &settings, &|| false, &mut |_| {})
                .unwrap();
        assert!(matches!(outcome, SelectiveOutcome::FallbackToFull));
        assert!(!text_output.exists());

        let scan_source = dir.path().join("scan.pdf");
        let scan_output = dir.path().join("scan.md");
        fs::write(&scan_source, multi_page_pdf(&[None, None, None])).unwrap();
        let outcome =
            try_convert(&scan_source, &scan_output, &docling, &settings, &|| false, &mut |_| {})
                .unwrap();
        assert!(matches!(outcome, SelectiveOutcome::FallbackToFull));
        assert!(!scan_output.exists());
    }
}
