use super::*;
use sag_protocol::mineru::{MineruConfig, MineruProvider};
#[test]
fn windows_conversion_destination_is_not_held_open() {
    let dir = tempfile::tempdir().unwrap();
    #[cfg(windows)]
    {
        let held = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
        let result = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
        assert_eq!(result.persist(held.path()).unwrap_err().error.raw_os_error(), Some(5));
    }
    let destination = tempfile::NamedTempFile::new_in(dir.path()).unwrap().into_temp_path();
    let mut result = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    result.write_all(b"![figure](images/x.png)").unwrap();
    result.persist(&destination).unwrap();
    assert!(std::fs::read_to_string(&destination).unwrap().contains("![figure]"));
}
fn default_config()->MineruConfig {MineruConfig{provider:MineruProvider::Ai302,..Default::default()}}

#[test]
#[ignore = "set SAG_TEST_LARGE_PDF to a local large PDF; no upload"]
fn real_large_pdf_preparation_with_qpdf() {
    let source = PathBuf::from(std::env::var_os("SAG_TEST_LARGE_PDF").unwrap()).canonicalize().unwrap();
    let started = std::time::Instant::now();
    for page_limit in [PAGE_LIMIT, PDF_SEGMENT_PAGES] {
    let parts = prepare_with_page_limit(&source, 200 * MIB, page_limit, &RuntimeSettings::default(), &|| false).unwrap();
    let mut next = 1;
    for part in &parts {
        assert_eq!(part.start, next);
        assert!(part.end - part.start < page_limit);
        assert_eq!(lopdf::Document::load_mem(&part.bytes).unwrap().get_pages().len(), (part.end - part.start + 1) as usize);
        next = part.end + 1;
    }
    assert_eq!(next - 1, lopdf::Document::load(&source).unwrap().get_pages().len() as u32);
    assert!(started.elapsed() < Duration::from_secs(120));
    println!("real PDF page_limit={page_limit} parts={} elapsed_ms={}", parts.len(), started.elapsed().as_millis());
    }
}

#[test]
fn settings_default_disabled_and_provider_keys_are_separate() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = default_config();
    assert!(!config.enabled);
    assert_eq!(config.provider, MineruProvider::Ai302);
    save_key(dir.path(), &config, "302-secret").unwrap();
    config.provider = MineruProvider::Official;
    assert!(!has_key(dir.path(), &config).unwrap());
    save_key(dir.path(), &config, "official-secret").unwrap();
    assert_eq!(key(dir.path(), &config).unwrap(), "official-secret");
    clear_key(dir.path(), &config).unwrap();
    config.provider = MineruProvider::Ai302;
    assert_eq!(key(dir.path(), &config).unwrap(), "302-secret");
}

#[test]
fn unsupported_formats_stay_local_and_invalid_settings_fail() {
    assert!(supports(Path::new("scan.pdf")));
    assert!(supports(Path::new("slides.PPTX")));
    assert!(!supports(Path::new("code.rs")));
    assert!(!supports(Path::new("notes.md")));
    let mut config = default_config();
    config.task_timeout_secs = 0;
    assert!(config.validate().is_err());
}

#[test]
fn local_archive_layout_publishes_figures_next_to_the_markdown() {
    // MinerU 4's `mineru-kit parse --format zip` writes markdown.md, images/ and
    // the structured result; only the Markdown and figures matter for a whole file.
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in [
        ("markdown.md", b"# Result\n\n![](images/page_0_image_1.png)\n\nFigure caption.\n".as_slice()),
        ("images/page_0_image_1.png", b"figure-bytes".as_slice()),
        ("structured_content.json", br#"{"pages":[{"page_idx":0,"blocks":[]}]}"#.as_slice()),
        ("middle_json.json", br#"{"schema_version":1}"#.as_slice()),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    let archive = zip.finish().unwrap().into_inner();
    let text = archive_content_with_assets(archive, 0, 0, false, MIB, Some(dir.path()), None).unwrap();
    let link = text.split("](").nth(1).unwrap().split(')').next().unwrap();
    assert!(link.starts_with(".sag-mineru-assets/"), "{link}");
    assert_eq!(std::fs::read(dir.path().join(link)).unwrap(), b"figure-bytes");
    assert!(text.contains("Figure caption."));
}

#[test]
fn nested_archive_layout_and_canonicalized_parent_publish_figures_and_assets() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().canonicalize().unwrap();
    let output = parent.join("report.pdf.md");
    let collector = crate::figures::FigureCollector::new(&output).unwrap();
    let png = crate::figures::test_png(300, 200, 11);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in [
        ("nested/markdown.md", b"# Nested\n\nFIGURE 2-1: BLOCK DIAGRAM\n\n![](images/fig1.png)\n".as_slice()),
        ("nested/images/fig1.png", png.as_slice()),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    let archive = zip.finish().unwrap().into_inner();
    let text = archive_content_with_assets(
        archive, 0, 0, false, MIB, Some(&parent), Some(&collector),
    )
    .unwrap();
    assert!(text.contains("<!--sag-figure:"), "nested archive image must receive a figure marker: {text}");
    let cleaned = collector.finalize(&text).unwrap();
    std::fs::write(&output, &cleaned).unwrap();
    crate::figures::publish(&output).unwrap();
    let listed = crate::figures::manifest_figures(&output, &[(1, 10)]).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].caption, "FIGURE 2-1: BLOCK DIAGRAM");
    assert!(Path::new(&listed[0].path).is_file());
}

#[cfg(windows)]
#[test]
fn local_version_and_test_connection_support_windows_cmd_wrappers_and_validate_v4_command() {
    let dir = tempfile::tempdir().unwrap();
    let ok_cmd = dir.path().join("mineru-kit.cmd");
    std::fs::write(&ok_cmd, "@echo off\r\necho MinerU version: 4.2.1\r\n").unwrap();
    assert_eq!(local_version(&ok_cmd).unwrap(), "MinerU version: 4.2.1");

    let bad_cmd = dir.path().join("mineru.cmd");
    std::fs::write(&bad_cmd, "@echo off\r\necho MinerU version: 4.2.1\r\n").unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let ok_cfg = MineruConfig {
        provider: MineruProvider::Local,
        local_command: ok_cmd.display().to_string(),
        ..Default::default()
    };
    let msg = rt.block_on(test_connection(&ok_cfg, "", &ModelProxy::default())).unwrap();
    assert!(msg.contains("4.2.1"), "{msg}");

    let bad_cfg = MineruConfig {
        provider: MineruProvider::Local,
        local_command: bad_cmd.display().to_string(),
        ..Default::default()
    };
    let err = rt.block_on(test_connection(&bad_cfg, "", &ModelProxy::default())).unwrap_err();
    assert!(err.to_string().contains("mineru-kit"), "{err}");

    // Prefer executable suffixes (.exe/.cmd/.bat) over extensionless shims on Windows,
    // and resolve explicit extensionless paths too.
    let shim_dir = dir.path().join("bin");
    std::fs::create_dir_all(&shim_dir).unwrap();
    std::fs::write(shim_dir.join("mineru-kit"), "#!/bin/sh\necho shim\n").unwrap();
    std::fs::write(shim_dir.join("mineru-kit.cmd"), "@echo off\r\necho MinerU version: 4.2.1\r\n").unwrap();
    let resolved = resolve_command(&shim_dir.join("mineru-kit").display().to_string()).unwrap();
    assert_eq!(resolved, shim_dir.join("mineru-kit.cmd"));

    // Batch wrappers in directories with spaces must safely receive arguments
    // containing spaces and cmd metacharacters (`&`, `(`, `)`).
    let spaced_dir = dir.path().join("my tools");
    std::fs::create_dir_all(&spaced_dir).unwrap();
    let spaced_cmd = spaced_dir.join("mineru-kit.cmd");
    let marker = dir.path().join("echoed.txt");
    std::fs::write(
        &spaced_cmd,
        format!("@echo off\r\nsetlocal EnableDelayedExpansion\r\nset \"ARG=%~1\"\r\n>\"{}\" echo(!ARG!\r\n", marker.display()),
    )
    .unwrap();
    let tricky = "R&D Report (2026).pdf";
    let args = [std::ffi::OsString::from(tricky)];
    let mut process = local_process(&spaced_cmd, &args).unwrap();
    crate::process_supervisor::run(
        &mut process,
        crate::process_supervisor::Limits { timeout: Duration::from_secs(10), memory_bytes: None },
        &|| false,
        |_| {},
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(&marker).unwrap().trim(), tricky);
}

#[test]
fn local_settings_need_a_command_and_tier_and_never_require_a_key() {
    let mut config = MineruConfig { provider: MineruProvider::Local, ..Default::default() };
    assert!(config.validate().is_ok());
    assert_eq!(config.content_identity(), "mineru-local-v2:mineru-kit:auto:standard:auto");
    config.local_tier = "turbo".into();
    assert!(config.validate().is_err());
    config.local_tier = "flash".into();
    config.local_flavor = "v3".into();
    assert!(config.validate().is_err());
    config.local_flavor = "legacy".into();
    assert!(config.validate().is_ok());
    assert!(config.content_identity().contains(":legacy:"));
    config.local_flavor = "auto".into();
    config.local_command = "  ".into();
    assert!(config.validate().is_err());
    // A hosted version string is irrelevant locally, but the OCR mode still is.
    config.local_command = "mineru-kit".into();
    config.version = "9.9".into();
    assert!(config.validate().is_ok());
    config.parse_method = "fast".into();
    assert!(config.validate().is_err());
    // Tier and command changes must invalidate cached conversions.
    let base = MineruConfig { provider: MineruProvider::Local, ..Default::default() };
    let mut other = base.clone();
    other.local_tier = "advanced".into();
    assert_ne!(base.content_identity(), other.content_identity());
    assert!(resolve_command("definitely-not-a-real-mineru-command").is_none());
}

#[test]
#[ignore = "requires a local MinerU 4 installation (mineru-kit) on PATH"]
fn real_local_mineru_conversion_publishes_markdown_and_figures() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("sample.pdf");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/anydoc/pdf-text.pdf"),
        &source,
    ).unwrap();
    let output = dir.path().join("converted/sample.pdf.md");
    let config = MineruConfig { provider: MineruProvider::Local, local_tier: "flash".into(), ..Default::default() };
    let version = local_version(&local_command(&config).unwrap()).unwrap();
    assert!(version.to_lowercase().contains("mineru"), "{version}");
    convert_local(&source, &output, &config, &RuntimeSettings::default(), &|| false, &|_| {}, None).unwrap();
    let text = std::fs::read_to_string(&output).unwrap();
    assert!(text.contains("Fixture Document"), "{text}");
    // Figures are published beside the Markdown and referenced relatively.
    for link in text.split("](").skip(1).map(|rest| rest.split(')').next().unwrap()) {
        if link.starts_with(".sag-mineru-assets/") {
            assert!(output.parent().unwrap().join(link).is_file(), "{link}");
        }
    }
}

#[test]
fn legacy_output_directories_become_the_shared_archive_shape() {
    // MinerU 2/3 write <output>/<name>/<parse dir>/<name>.md beside images/.
    let dir = tempfile::tempdir().unwrap();
    let parse = dir.path().join("work/report/auto");
    std::fs::create_dir_all(parse.join("images")).unwrap();
    std::fs::write(parse.join("report.md"), "# Legacy\n\n![图](images/a.png)\n\n图注。\n").unwrap();
    std::fs::write(parse.join("images/a.png"), b"legacy-figure").unwrap();
    std::fs::write(parse.join("report_content_list.json"), b"[]").unwrap();
    std::fs::write(parse.join("report_middle.json"), b"{}").unwrap();
    let archive = legacy_package(&dir.path().join("work"), "report").unwrap();
    let published = dir.path().join("out");
    std::fs::create_dir_all(&published).unwrap();
    let text = archive_content_with_assets(archive, 0, 0, false, MIB, Some(&published), None).unwrap();
    let link = text.split("](").nth(1).unwrap().split(')').next().unwrap();
    assert!(link.starts_with(".sag-mineru-assets/"), "{link}");
    assert_eq!(std::fs::read(published.join(link)).unwrap(), b"legacy-figure");
    assert!(text.contains("图注。"));
    // Structured JSON stays out of the published package.
    assert!(!published.join(".sag-mineru-assets").join("report_content_list.json").exists());
}

#[test]
fn legacy_packaging_keeps_the_markdown_matching_the_source_name() {
    let dir = tempfile::tempdir().unwrap();
    let vlm = dir.path().join("work/report/vlm");
    std::fs::create_dir_all(&vlm).unwrap();
    std::fs::write(vlm.join("other.md"), "# Other\n").unwrap();
    std::fs::write(vlm.join("report.md"), "# Report\n").unwrap();
    let archive = legacy_package(&dir.path().join("work"), "report").unwrap();
    let text = archive_content_with_assets(archive, 0, 0, false, MIB, None, None).unwrap();
    assert!(text.contains("# Report"), "{text}");
}

#[test]
fn command_generations_are_detected_and_v4_requires_mineru_kit() {
    assert_eq!(version_major("MinerU version: 4.2.3"), Some(4));
    assert_eq!(version_major("mineru, version 2.5.4"), Some(2));
    assert_eq!(version_major("mineru 3.4.5"), Some(3));
    assert_eq!(version_major("unknown build"), None);
    assert!(ensure_v4_command(Path::new("/tools/mineru-kit.exe")).is_ok());
    let error = ensure_v4_command(Path::new("/tools/mineru.exe")).unwrap_err().to_string();
    assert!(error.contains("mineru-kit"), "{error}");
    let config = MineruConfig { provider: MineruProvider::Local, local_flavor: "legacy".into(), ..Default::default() };
    assert_eq!(local_flavor(Path::new("/tools/mineru.exe"), &config).unwrap(), LocalFlavor::Legacy);
    let config = MineruConfig { provider: MineruProvider::Local, local_flavor: "v4".into(), ..Default::default() };
    assert_eq!(local_flavor(Path::new("/tools/mineru-kit.exe"), &config).unwrap(), LocalFlavor::V4);
    assert!(local_flavor(Path::new("/tools/mineru.exe"), &config).is_err());
}

#[test]
fn verbatim_windows_paths_are_handed_to_the_command_in_plain_form() {
    // Python image and PDF writers reject `\\?\` paths with Invalid argument.
    assert_eq!(plain_path(Path::new(r"\\?\E:\data\report.pdf")), PathBuf::from(r"E:\data\report.pdf"));
    assert_eq!(plain_path(Path::new(r"\\?\UNC\server\share\a.pdf")), PathBuf::from(r"\\server\share\a.pdf"));
    // Ordinary paths and POSIX paths stay untouched.
    assert_eq!(plain_path(Path::new(r"E:\data\report.pdf")), PathBuf::from(r"E:\data\report.pdf"));
    assert_eq!(plain_path(Path::new("/data/report.pdf")), PathBuf::from("/data/report.pdf"));
}

#[test]
fn local_conversion_refuses_unsupported_formats_before_running_anything() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("notes.md");
    std::fs::write(&source, b"# notes").unwrap();
    let config = MineruConfig { provider: MineruProvider::Local, ..Default::default() };
    let error = convert_local(&source, &dir.path().join("out.md"), &config, &RuntimeSettings::default(), &|| false, &|_| {}, None).unwrap_err();
    assert!(error.to_string().contains("不支持"), "{error}");
}

#[test]
fn archive_markdown_preserves_relative_images() {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("full.md", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"# Result\n![figure](images/x.png)\n[web](https://example.com)")
        .unwrap();
    let archive = zip.finish().unwrap().into_inner();
    let parsed = markdown(archive).unwrap();
    assert!(parsed.contains("# Result"));
    assert!(parsed.contains("images/x.png"));
    assert!(parsed.contains("[web](https://example.com)"));
}

#[test]
fn archive_assets_survive_markdown_rename_and_isolate_segments() {
    let dir = tempfile::tempdir().unwrap();
    let make = |bytes: &[u8]| {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in [("full.md", b"# Result\n![caption](images/x.png)\n![title](./images/x.png \"title\")\n![](<images/x.png>)\n<img src='images/x.png'>\n![reference][f]\n[f]: images/x.png".as_slice()), ("images/x.png", bytes)] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.start_file("doc_content_list.json", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(br#"[{"type":"image","img_path":"images/x.png","image_caption":["Caption"],"page_idx":0}]"#).unwrap();
        zip.finish().unwrap().into_inner()
    };
    let first = archive_content_with_assets(make(b"first"), 0, 0, false, MIB, Some(dir.path()), None).unwrap();
    let second = archive_content_with_assets(make(b"second"), 0, 0, false, MIB, Some(dir.path()), None).unwrap();
    assert_ne!(first, second);
    for (text, expected) in [(&first, b"first".as_slice()), (&second, b"second".as_slice())] {
        let link = text.split("](").nth(1).unwrap().split(')').next().unwrap();
        assert_eq!(std::fs::read(dir.path().join(link)).unwrap(), expected);
        assert!(dir.path().join(link).parent().unwrap().parent().unwrap().join("full.md").exists());
        assert!(!text.contains("](./images/") && !text.contains("](images/"));
        assert_eq!(text.matches(".sag-mineru-assets/").count(), 5);
    }
    let staged = dir.path().join("pending.md");
    std::fs::write(&staged, &first).unwrap();
    std::fs::rename(staged, dir.path().join("report.pdf.md")).unwrap();
    assert_eq!(archive_content_with_assets(make(b"first"), 0, 0, false, MIB, Some(dir.path()), None).unwrap(), first);
    let split = archive_content_with_assets(make(b"first"), 201, 202, true, MIB, Some(dir.path()), None).unwrap();
    assert!(split.contains("source-page:201"));
    assert!(split.contains("Caption"));
    assert!(split.contains("![](.sag-mineru-assets/"));
}

#[test]
fn cancellation_does_not_overwrite_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("scan.pdf");
    let output = dir.path().join("out.md");
    std::fs::write(&source, b"pdf").unwrap();
    std::fs::write(&output, "previous").unwrap();
    assert!(convert(&source, &output, &default_config(), "key", &|| true).is_err());
    assert_eq!(std::fs::read_to_string(output).unwrap(), "previous");
}

fn archive(full: &str, rows: Option<Value>) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("full.md", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(full.as_bytes()).unwrap();
    if let Some(rows) = rows {
        zip.start_file(
            "doc_content_list.json",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(serde_json::to_string(&rows).unwrap().as_bytes())
            .unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn split_page_mapping_keeps_code_charts_and_drops_running_matter() {
    let rows = json!([
        {"type":"header","text":"Running header","page_idx":0},
        {"type":"footer","text":"Running footer","page_idx":0},
        {"type":"page_number","text":"- 2 -","page_idx":0},
        {"type":"text","text":"Chapter","page_idx":0},
        {"type":"code","code_caption":["Listing 1"],"code_body":"fn main() {\n    let s = \"```\";\n}","guess_lang":"rust","code_footnote":["Run it twice"],"page_idx":1},
        {"type":"chart","chart_caption":["Sales"],"chart_footnote":["Source"],"page_idx":2},
        {"type":"aside_text","text":"Margin note","page_idx":2}
    ]);
    let output = archive_content(archive("full", Some(rows)), 201, 203, true).unwrap();
    for expected in [
        "source-page:201",
        "source-page:202",
        "source-page:203",
        "Chapter",
        "Listing 1",
        "````rust\nfn main() {\n    let s = \"```\";\n}\n````",
        "Run it twice",
        "Sales",
        "Source",
        "Margin note",
    ] {
        assert!(output.contains(expected), "missing {expected} in {output}");
    }
    for dropped in ["Running header", "Running footer", "- 2 -"] {
        assert!(!output.contains(dropped), "kept {dropped} in {output}");
    }
    // A page holding only running matter keeps no anchor, so citations never point at it.
    let only_footer = archive_content(
        archive(
            "full",
            Some(json!([{"type":"footer","text":"Foot","page_idx":0},{"type":"text","text":"Body","page_idx":1}])),
        ),
        201,
        202,
        true,
    )
    .unwrap();
    assert!(!only_footer.contains("source-page:201"), "{only_footer}");
    assert!(only_footer.contains("source-page:202"), "{only_footer}");
}

#[test]
fn split_page_mapping_reads_nested_text_and_keeps_chart_and_code_details() {
    let rows = json!([
        {"type":"chart","chart_caption":[{"text":"Nested sales"}],"chart_footnote":["Source"],"page_idx":0},
        {"type":"chart","page_idx":1},
        {"type":"chart","chart_footnote":["Loose note"],"page_idx":2},
        {"type":"text","text":"Body","page_idx":3},
        {"type":"code","code_body":"print(1)","guess_lang":"objective c","page_idx":4},
        {"type":"code","code_body":"int x;","code_language":"c++ (17)","page_idx":5}
    ]);
    let output = archive_content(archive("full", Some(rows)), 201, 206, true).unwrap();
    for expected in [
        "[图片：Nested sales]",
        "Source",
        "Loose note",
        "```objective-c\nprint(1)\n```",
        "```c++-17\nint x;\n```",
    ] {
        assert!(output.contains(expected), "missing {expected} in {output}");
    }
    // A chart with no caption and no footnote keeps no anchor, so it cannot be cited.
    assert!(!output.contains("source-page:202"), "{output}");
    assert!(output.contains("source-page:203"), "{output}");
    // The caption nests its text in an object; reporting it as unreadable would be wrong.
    for page in 201..=206 {
        assert!(output.contains(&format!("source-page:{page}")) || page == 202, "missing page {page}");
    }
}

#[test]
fn empty_segment_blocks_report_their_page() {
    let error = archive_content(
        archive("full", Some(json!([{"type":"table","table_caption":["Only a caption"],"page_idx":0}]))),
        201,
        202,
        true,
    )
    .unwrap_err();
    assert!(format!("{error:#}").contains("第 201 页"), "{error:#}");
    let error = archive_content(
        archive("full", Some(json!([{"type":"equation","page_idx":1}]))),
        201,
        202,
        true,
    )
    .unwrap_err();
    assert!(format!("{error:#}").contains("第 202 页"), "{error:#}");
}

#[test]
fn split_equations_unwrap_hosted_delimiters_and_accept_latex_field() {
    let rows = json!([
        {"type":"equation","text":"$$E=mc^2$$","text_format":"latex","page_idx":0},
        {"type":"interline_equation","latex":"\\sum_{i=1}^{n} i","page_idx":0},
        {"type":"equation","text":"x^2","page_idx":0}
    ]);
    let output = archive_content(archive("full", Some(rows)), 1, 1, true).unwrap();
    assert!(output.contains("$$\nE=mc^2\n$$"), "{output}");
    assert!(output.contains("$$\n\\sum_{i=1}^{n} i\n$$"), "{output}");
    assert!(output.contains("$$\nx^2\n$$"), "{output}");
    assert!(!output.contains("$$$$"), "{output}");
}

#[test]
fn unknown_segment_types_report_type_and_page() {
    let error = archive_content(
        archive("full", Some(json!([{"type":"signature_block","page_idx":0}]))),
        201,
        203,
        true,
    )
    .unwrap_err();
    let message = format!("{error:#}");
    assert!(message.contains("signature_block"), "{message}");
    assert!(message.contains("201"), "{message}");
    // A long type is shortened so remote content cannot flood the diagnostic.
    let error = archive_content(
        archive("full", Some(json!([{"type": "x".repeat(80), "page_idx": 0}]))),
        201,
        203,
        true,
    )
    .unwrap_err();
    assert!(format!("{error:#}").len() < 200);
}

#[test]
fn split_page_mapping_preserves_lists_tables_formula_and_captions() {
    let rows = json!([
        {"type":"text","text":"Chapter","text_level":1,"page_idx":0},
        {"type":"list","list_items":["first","second"],"page_idx":0},
        {"type":"equation","text":"E=mc^2","page_idx":0},
        {"type":"table","table_caption":["Table caption"],"table_body":"<table>cells</table>","table_footnote":["Table footnote"],"page_idx":1},
        {"type":"image","image_caption":["Figure caption"],"image_footnote":["Figure footnote"],"page_idx":1}
    ]);
    let output = archive_content(archive("full", Some(rows)), 201, 202, true).unwrap();
    for expected in [
        "source-page:201",
        "source-page:202",
        "Chapter",
        "first",
        "second",
        "E=mc^2",
        "Table caption",
        "Table footnote",
        "Figure caption",
        "Figure footnote",
        "cells",
    ] {
        assert!(output.contains(expected), "missing {expected}");
    }
    assert!(archive_content(archive("full", Some(json!([]))), 201, 202, true).is_err());
    assert!(archive_content(
        archive(
            "full",
            Some(json!([{"type":"text","text":"bad","page_idx":4294967296u64}]))
        ),
        201,
        202,
        true
    )
    .is_err());
    assert_eq!(
        archive_content(archive("original full text", Some(json!([]))), 1, 2, false).unwrap(),
        "original full text"
    );
}

fn pdf(pages: u32) -> Vec<u8> {
    use lopdf::{dictionary, Document, Object};
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::<Object>::new();
    for _ in 0..pages {
        let id=doc.add_object(dictionary!{"Type"=>"Page","Parent"=>pages_id,"MediaBox"=>vec![0.into(),0.into(),100.into(),100.into()]});
        kids.push(id.into());
    }
    doc.objects.insert(
        pages_id,
        dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>pages}.into(),
    );
    let catalog = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages_id});
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

#[test]
fn large_pdf_splits_at_provider_page_limit_and_keeps_original_ranges() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("large.pdf");
    std::fs::write(&source, pdf(201)).unwrap();
    let source = source.canonicalize().unwrap();
    let parts = prepare(&source, 50 * MIB, &|| false).unwrap();
    assert_eq!(
        parts
            .iter()
            .map(|part| (part.start, part.end))
            .collect::<Vec<_>>(),
        vec![(1, 200), (201, 201)]
    );
    assert_eq!(
        lopdf::Document::load_mem(&parts[0].bytes)
            .unwrap()
            .get_pages()
            .len(),
        200
    );
    assert_eq!(
        lopdf::Document::load_mem(&parts[1].bytes)
            .unwrap()
            .get_pages()
            .len(),
        1
    );
}

struct Step {
    method: &'static str,
    path: &'static str,
    status: u16,
    body: Vec<u8>,
}
impl Step {
    fn json(method: &'static str, path: &'static str, value: Value) -> Self {
        Self {
            method,
            path,
            status: 200,
            body: serde_json::to_vec(&value).unwrap(),
        }
    }
}
struct Fixture {
    base: String,
    requests: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<usize>>,
}
impl Fixture {
    fn new(make: impl FnOnce(&str) -> Vec<Step>) -> Self {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let steps = make(&base);
        let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = requests.clone();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut steps = steps.into_iter();
            let mut count = 0;
            while !stopped.load(std::sync::atomic::Ordering::Relaxed) {
                let (mut socket, _) = match listener.accept() {
                    Ok(socket) => socket,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("{error}"),
                };
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut data = Vec::new();
                let mut byte = [0];
                while !data.ends_with(b"\r\n\r\n") {
                    socket.read_exact(&mut byte).unwrap();
                    data.push(byte[0]);
                    assert!(data.len() < 65536);
                }
                let header = String::from_utf8(data).unwrap();
                let length = header
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|length| length.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                let mut content = vec![0; length];
                socket.read_exact(&mut content).unwrap();
                let step = steps.next().expect("unexpected HTTP request");
                assert!(
                    header.starts_with(&format!("{} {} ", step.method, step.path)),
                    "{header}"
                );
                write!(socket,"HTTP/1.1 {} OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n",step.status,step.body.len()).unwrap();
                socket.write_all(&step.body).unwrap();
                seen.lock().unwrap().push(format!("{header}{}",String::from_utf8_lossy(&content)));
                count += 1;
            }
            count
        });
        Self {
            base,
            requests,
            stop,
            thread: Some(thread),
        }
    }
    fn finish(mut self, expected: usize) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(self.thread.take().unwrap().join().unwrap(), expected);
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[tokio::test]
async fn connection_probe_uses_only_the_parser_endpoint_without_upload_or_dashboard() {
    let server=Fixture::new(|_|vec![Step{method:"GET",path:"/proxy/302/v2/mineru/task",status:422,body:vec![]}]);
    let config=MineruConfig{base_url:format!("{}/proxy/",server.base),..Default::default()};
    let message=test_connection(&config,"secret", &ModelProxy::default()).await.unwrap();assert!(message.contains("尚未验证"));server.finish(1);
}

#[test]
fn configured_proxy_handles_probe_upload_poll_and_connects_to_result_storage() {
    let server = Fixture::new(|_| vec![
        Step { method: "GET", path: "http://192.0.2.10/302/v2/mineru/task", status: 422, body: vec![] },
        Step::json("POST", "http://192.0.2.10/302/upload-file", json!({"code":200,"data":"https://files.example.test/source.pdf"})),
        Step::json("POST", "http://192.0.2.10/302/v2/mineru/task", json!({"code":200,"data":{"task_id":"proxy-task"}})),
        Step::json("GET", "http://192.0.2.10/302/v2/mineru/task?task_id=proxy-task", json!({"code":200,"data":{"status":"completed","zip_url":"https://files.example.test/result.zip"}})),
        Step { method: "CONNECT", path: "files.example.test:443", status: 403, body: vec![] },
    ]);
    let proxy = ModelProxy { mode: sag_protocol::types::ProxyMode::Custom, url: server.base.clone(), ..Default::default() };
    let config = MineruConfig { base_url: "http://192.0.2.10".into(), ..Default::default() };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    assert!(runtime.block_on(test_connection(&config, "test-key", &proxy)).unwrap().contains("尚未验证"));
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("test.pdf");
    std::fs::write(&source, pdf(1)).unwrap();
    let mut phases = Vec::new();
    let observed = std::cell::RefCell::new(&mut phases);
    let error = convert_with_runtime(&source, &dir.path().join("out.md"), &config, "test-key", &RuntimeSettings::default(), &|| false, &|phase| observed.borrow_mut().push(phase.to_owned()), &proxy).unwrap_err();
    assert!(error.to_string().contains("MinerU 网络请求失败"));
    assert!(phases.iter().any(|phase| phase == "downloading"));
    assert!(server.requests.lock().unwrap().last().unwrap().to_ascii_lowercase().find("authorization:").is_none());
    server.finish(5);
}
#[tokio::test]
async fn connection_probe_auth_failure_is_redacted() {
    let server=Fixture::new(|_|vec![Step{method:"GET",path:"/302/v2/mineru/task",status:401,body:b"secret".to_vec()}]);
    let error=test_connection_at(&MineruConfig::default(),"secret",&server.base, &ModelProxy::default()).await.unwrap_err().to_string();assert!(error.contains("HTTP 401"));assert!(!error.contains("secret"));server.finish(1);
}
#[tokio::test]
async fn connection_probe_forbidden_is_not_reported_as_invalid_key() {
    let server=Fixture::new(|_|vec![Step{method:"GET",path:"/302/v2/mineru/task",status:403,body:b"sensitive".to_vec()}]);
    let error=test_connection_at(&MineruConfig::default(),"secret",&server.base, &ModelProxy::default()).await.unwrap_err().to_string();assert!(error.contains("HTTP 403"));assert!(!error.contains("sensitive"));server.finish(1);
}
#[tokio::test]
async fn enterprise_direct_markdown_is_checkpointed_without_resubmitting() {
    let server=Fixture::new(|base|vec![Step::json("POST","/302/upload-file",json!({"code":200,"data":format!("{base}/pdf")})),Step::json("POST","/302/v2/mineru/task",json!(serde_json::to_string(&json!({"data":{"markdown":"# direct result"}})).unwrap()))]);
    let dir=tempfile::tempdir().unwrap();let path=dir.path().join("task.json");let part=Part{bytes:pdf(1),start:1,end:1,name:"test.pdf".into()};let config=MineruConfig::default();
    for _ in 0..2 {let result=parse_part(&client(5, &ModelProxy::default()).unwrap(),&server.base,&part,&path,&config,"key",false,&|_|{}).await.unwrap();assert_eq!(result,"# direct result");}
    server.finish(2);
}
#[tokio::test]
async fn enterprise_poll_accepts_encoded_payload_and_downloaded_markdown() {
    let server=Fixture::new(|base|vec![Step::json("POST","/302/upload-file",json!({"code":200,"data":format!("{base}/pdf")})),Step::json("POST","/302/v2/mineru/task",json!({"data":{"taskId":"enterprise-task"}})),Step::json("GET","/302/v2/mineru/task?task_id=enterprise-task",json!(serde_json::to_string(&json!({"data":{"status":"finished","markdown_url":format!("{base}/result.md")}})).unwrap())),Step{method:"GET",path:"/result.md",status:200,body:b"# downloaded result".to_vec()}]);
    let dir=tempfile::tempdir().unwrap();let part=Part{bytes:pdf(1),start:1,end:1,name:"test.pdf".into()};let result=parse_part(&client(5, &ModelProxy::default()).unwrap(),&server.base,&part,&dir.path().join("task.json"),&MineruConfig::default(),"key",false,&|_|{}).await.unwrap();assert_eq!(result,"# downloaded result");server.finish(4);
}

#[tokio::test]
async fn opensource_upload_create_poll_download_uses_version_and_method() {
    let zip=archive("# open source result",None);
    let server=Fixture::new(|base|vec![Step::json("POST","/302/upload-file",json!({"code":200,"data":format!("{base}/document.pdf")})),Step::json("POST","/302/v2/mineru/task",json!({"code":200,"data":{"task_id":"open-task"}})),Step::json("GET","/302/v2/mineru/task?task_id=open-task",json!({"code":200,"data":{"status":"completed","zip_url":format!("{base}/result.zip")}})),Step{method:"GET",path:"/result.zip",status:200,body:zip}]);
    let dir=tempfile::tempdir().unwrap();let part=Part{name:"test.pdf".into(),bytes:pdf(1),start:1,end:1};
    let config=MineruConfig{version:"2.0".into(),parse_method:"txt".into(),..Default::default()};
    let result=parse_part(&client(5, &ModelProxy::default()).unwrap(),&server.base,&part,&dir.path().join("task.json"),&config,"key",false,&|_|{}).await.unwrap();assert!(result.contains("open source result"));
    let requests=server.requests.lock().unwrap();assert!(requests[1].contains("\"version\":\"2.0\""));assert!(requests[1].contains("\"parse_method\":\"txt\""));assert!(!requests[1].contains("model_version"));drop(requests);server.finish(4);
}

#[test]
fn official_upload_resumes_task_and_never_sends_key_to_storage() {
    let zip = archive("# parsed", None);
    let server = Fixture::new(|base| {
        vec![
            Step::json(
                "POST",
                "/file-urls/batch",
                json!({"code":0,"data":{"batch_id":"task-1","file_urls":[format!("{base}/storage")]}}),
            ),
            Step {
                method: "PUT",
                path: "/storage",
                status: 200,
                body: vec![],
            },
            Step::json(
                "GET",
                "/extract-results/batch/task-1",
                json!({"code":0,"data":{"extract_result":[{"state":"done","full_zip_url":format!("{base}/result")} ]}}),
            ),
            Step {
                method: "GET",
                path: "/result",
                status: 200,
                body: zip.clone(),
            },
            Step::json(
                "GET",
                "/extract-results/batch/task-1",
                json!({"code":0,"data":{"extract_result":[{"state":"done","full_zip_url":format!("{base}/result")} ]}}),
            ),
            Step {
                method: "GET",
                path: "/result",
                status: 200,
                body: zip.clone(),
            },
        ]
    });
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("scan.pdf");
    let output = dir.path().join("out.md");
    std::fs::write(&source, pdf(1)).unwrap();
    let config = MineruConfig {
        provider: MineruProvider::Official,
        base_url: server.base.clone(),
        ..Default::default()
    };
    convert_with_runtime(&source, &output, &config, "secret", &RuntimeSettings::default(), &|| false, &|_| {}, &ModelProxy::default()).unwrap();
    convert_with_runtime(&source, &output, &config, "secret", &RuntimeSettings::default(), &|| false, &|_| {}, &ModelProxy::default()).unwrap();
    assert!(std::fs::read_to_string(output)
        .unwrap()
        .contains("# parsed"));
    let seen = server.requests.lock().unwrap();
    for request in seen.iter() {
        if request.starts_with("PUT /storage") || request.starts_with("GET /result") {
            assert!(!request.to_lowercase().contains("authorization:"));
        } else {
            assert!(request.contains("Bearer secret"));
        }
    }
    drop(seen);
    server.finish(6);
}

#[tokio::test]
async fn timed_out_poll_can_resume_without_a_new_submission() {
    let server = Fixture::new(|base| {
        vec![
            Step::json(
                "POST",
                "/file-urls/batch",
                json!({"code":0,"data":{"batch_id":"task-2","file_urls":[format!("{base}/storage")]}}),
            ),
            Step {
                method: "PUT",
                path: "/storage",
                status: 200,
                body: vec![],
            },
            Step::json(
                "GET",
                "/extract-results/batch/task-2",
                json!({"code":0,"data":{"extract_result":[{"state":"running"}]}}),
            ),
            Step::json(
                "GET",
                "/extract-results/batch/task-2",
                json!({"code":0,"data":{"extract_result":[{"state":"done","full_zip_url":format!("{base}/result")} ]}}),
            ),
            Step {
                method: "GET",
                path: "/result",
                status: 200,
                body: archive("resumed", None),
            },
        ]
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("task.json");
    let config = MineruConfig {
        provider: MineruProvider::Official,
        ..Default::default()
    };
    let part = Part {
        bytes: pdf(1),
        start: 1,
        end: 1,
        name: "scan.pdf".into(),
    };
    let http = client(5, &ModelProxy::default()).unwrap();
    {
        let operation = parse_part(
            &http,
            &server.base,
            &part,
            &path,
            &config,
            "key",
            false,
            &|_| {},
        );
        tokio::pin!(operation);
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                tokio::select! {
                    result=&mut operation=>panic!("poll should remain running: {result:?}"),
                    _=tokio::time::sleep(Duration::from_millis(5))=>{
                        if server.requests.lock().unwrap().len()>=3 {break;}
                    }
                }
            }
        })
        .await
        .unwrap();
    }
    assert_eq!(
        read_task(&path).unwrap().unwrap().id.as_deref(),
        Some("task-2")
    );
    assert_eq!(
        parse_part(
            &http,
            &server.base,
            &part,
            &path,
            &config,
            "key",
            false,
            &|_| {},
        )
        .await
        .unwrap(),
        "resumed"
    );
    server.finish(5);
}

#[test]
fn failed_second_pdf_part_never_publishes_partial_markdown() {
    let zip = archive(
        "first",
        Some(json!([{"type":"text","text":"first","page_idx":0}])),
    );
    let server = Fixture::new(|base| {
        vec![
            Step::json(
                "POST",
                "/file-urls/batch",
                json!({"code":0,"data":{"batch_id":"first","file_urls":[format!("{base}/storage")]}}),
            ),
            Step {
                method: "PUT",
                path: "/storage",
                status: 200,
                body: vec![],
            },
            Step::json(
                "GET",
                "/extract-results/batch/first",
                json!({"code":0,"data":{"extract_result":[{"state":"done","full_zip_url":format!("{base}/result")} ]}}),
            ),
            Step {
                method: "GET",
                path: "/result",
                status: 200,
                body: zip,
            },
            Step::json(
                "POST",
                "/file-urls/batch",
                json!({"code":0,"data":{"batch_id":"second","file_urls":[format!("{base}/storage")]}}),
            ),
            Step {
                method: "PUT",
                path: "/storage",
                status: 200,
                body: vec![],
            },
            Step::json(
                "GET",
                "/extract-results/batch/second",
                json!({"code":0,"data":{"extract_result":[{"state":"failed"}]}}),
            ),
        ]
    });
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("scan.pdf");
    let output = dir.path().join("out.md");
    std::fs::write(&source, pdf(201)).unwrap();
    std::fs::write(&output, "previous").unwrap();
    let config = MineruConfig {
        provider: MineruProvider::Official,
        ..Default::default()
    };
    assert!(convert_at(&source, &output, &config, "key", &|| false, &server.base).is_err());
    assert_eq!(std::fs::read_to_string(output).unwrap(), "previous");
    server.finish(7);
}

#[test]
fn ai302_upload_and_task_protocol_roundtrip() {
    let server = Fixture::new(|base| {
        vec![
            Step::json(
                "POST",
                "/302/upload-file",
                json!({"code":200,"data":format!("{base}/hosted.pdf")}),
            ),
            Step::json(
                "POST",
                "/302/v2/mineru/task",
                json!({"code":0,"data":{"task_id":"task302"}}),
            ),
            Step::json(
                "GET",
                "/302/v2/mineru/task?task_id=task302",
                json!({"code":0,"data":{"state":"done","full_zip_url":format!("{base}/result")}}),
            ),
            Step {
                method: "GET",
                path: "/result",
                status: 200,
                body: archive("302 result", None),
            },
        ]
    });
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("scan.pdf");
    let output = dir.path().join("out.md");
    std::fs::write(&source, pdf(1)).unwrap();
    convert_at(
        &source,
        &output,
        &default_config(),
        "key",
        &|| false,
        &server.base,
    )
    .unwrap();
    assert!(std::fs::read_to_string(output)
        .unwrap()
        .contains("302 result"));
    server.finish(4);
}

#[test]
fn unconfirmed_submission_is_not_blindly_submitted_twice() {
    let server = Fixture::new(|_| {
        vec![Step {
            method: "POST",
            path: "/file-urls/batch",
            status: 500,
            body: vec![],
        }]
    });
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("scan.pdf");
    let output = dir.path().join("out.md");
    std::fs::write(&source, pdf(1)).unwrap();
    let config = MineruConfig {
        provider: MineruProvider::Official,
        ..Default::default()
    };
    assert!(convert_at(
        &source,
        &output,
        &config,
        "private-key",
        &|| false,
        &server.base
    )
    .is_err());
    let error = convert_at(
        &source,
        &output,
        &config,
        "private-key",
        &|| false,
        &server.base,
    )
    .unwrap_err();
    assert!(error.to_string().contains("避免重复提交"));
    let cache = std::fs::read_dir(dir.path().join(".sag-mineru-tasks"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(!std::fs::read_to_string(cache)
        .unwrap()
        .contains("private-key"));
    server.finish(1);
}

#[test]
fn cancellation_during_polling_does_not_publish() {
    let server = Fixture::new(|base| {
        vec![
            Step::json(
                "POST",
                "/file-urls/batch",
                json!({"code":0,"data":{"batch_id":"cancelled","file_urls":[format!("{base}/storage")]}}),
            ),
            Step {
                method: "PUT",
                path: "/storage",
                status: 200,
                body: vec![],
            },
            Step::json(
                "GET",
                "/extract-results/batch/cancelled",
                json!({"code":0,"data":{"extract_result":[{"state":"running"}]}}),
            ),
        ]
    });
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("scan.pdf");
    let output = dir.path().join("out.md");
    std::fs::write(&source, pdf(1)).unwrap();
    std::fs::write(&output, "previous").unwrap();
    let config = MineruConfig {
        provider: MineruProvider::Official,
        ..Default::default()
    };
    let cancelled = || server.requests.lock().unwrap().len() >= 3;
    let started = std::time::Instant::now();
    let error = convert_at(&source, &output, &config, "key", &cancelled, &server.base).unwrap_err();
    assert!(error.to_string().contains("已停止"));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(std::fs::read_to_string(output).unwrap(), "previous");
    server.finish(3);
}

#[test]
fn concurrent_same_source_reuses_one_submission() {
    let zip = archive("shared result", None);
    let server = Fixture::new(|base| {
        vec![
            Step::json(
                "POST",
                "/file-urls/batch",
                json!({"code":0,"data":{"batch_id":"shared","file_urls":[format!("{base}/storage")]}}),
            ),
            Step {
                method: "PUT",
                path: "/storage",
                status: 200,
                body: vec![],
            },
            Step::json(
                "GET",
                "/extract-results/batch/shared",
                json!({"code":0,"data":{"extract_result":[{"state":"done","full_zip_url":format!("{base}/result")} ]}}),
            ),
            Step {
                method: "GET",
                path: "/result",
                status: 200,
                body: zip.clone(),
            },
            Step::json(
                "GET",
                "/extract-results/batch/shared",
                json!({"code":0,"data":{"extract_result":[{"state":"done","full_zip_url":format!("{base}/result")} ]}}),
            ),
            Step {
                method: "GET",
                path: "/result",
                status: 200,
                body: zip.clone(),
            },
        ]
    });
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("scan.pdf");
    let output = dir.path().join("out.md");
    std::fs::write(&source, pdf(1)).unwrap();
    let config = MineruConfig {
        provider: MineruProvider::Official,
        concurrency: 2,
        ..Default::default()
    };
    std::thread::scope(|scope| {
        let first =
            scope.spawn(|| convert_at(&source, &output, &config, "key", &|| false, &server.base));
        let second =
            scope.spawn(|| convert_at(&source, &output, &config, "key", &|| false, &server.base));
        first.join().unwrap().unwrap();
        second.join().unwrap().unwrap();
    });
    server.finish(6);
}

#[test]
fn explicit_rate_limit_does_not_leave_an_uncertain_submission_marker() {
    let server = Fixture::new(|_| {
        vec![
            Step {
                method: "POST",
                path: "/file-urls/batch",
                status: 429,
                body: vec![],
            },
            Step {
                method: "POST",
                path: "/file-urls/batch",
                status: 429,
                body: vec![],
            },
        ]
    });
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("scan.pdf");
    let output = dir.path().join("out.md");
    std::fs::write(&source, pdf(1)).unwrap();
    let config = MineruConfig {
        provider: MineruProvider::Official,
        ..Default::default()
    };
    for _ in 0..2 {
        let error =
            convert_at(&source, &output, &config, "key", &|| false, &server.base).unwrap_err();
        assert!(error.to_string().contains("429"));
    }
    server.finish(2);
}

#[test]
fn wire_roundtrip_preserves_saved_key_status_without_serializing_the_key() {
    let config = MineruConfig {
        has_key: true,
        ..Default::default()
    };
    let encoded = serde_json::to_string(&config).unwrap();
    assert!(
        serde_json::from_str::<MineruConfig>(&encoded)
            .unwrap()
            .has_key
    );
    assert!(!encoded.contains("api_key"));
}

#[test]
fn cloud_uses_shared_configured_source_page_and_output_limits() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("large.docx");
    std::fs::write(&source, vec![0; 1024 * 1024 + 1]).unwrap();
    let mut runtime = RuntimeSettings::default();
    runtime.conversion_input_mib = 1;
    assert!(
        prepare_with_runtime(&source, 200 * MIB, &runtime, &|| false)
            .unwrap_err()
            .to_string()
            .contains("配置")
    );
    let source = dir.path().join("three.pdf");
    std::fs::write(&source, pdf(3)).unwrap();
    runtime.max_document_pages = 2;
    assert!(
        prepare_with_runtime(&source, 200 * MIB, &runtime, &|| false)
            .unwrap_err()
            .to_string()
            .contains("页数")
    );
    assert!(archive_content_with_limit(archive("too long", None), 0, 0, false, 3, None).is_err());
}

#[test]
fn placeholder_or_markup_only_results_fail_but_formula_and_table_text_survive() {
    for empty in [
        "![](images/page.png)",
        "###\n\n---",
        "<!-- source-page:1 -->\n<a id=\"page-1\"></a>",
        "<p>&nbsp;</p>",
    ] {
        assert!(
            archive_content(archive(empty, None), 1, 1, false).is_err(),
            "accepted empty body: {empty}"
        );
    }
    assert!(archive_content(
        archive(
            "ignored",
            Some(json!([{"type":"image","page_idx":0,"image_caption":[]}]))
        ),
        1,
        1,
        true
    )
    .is_err());
    for valid in [
        "$$ E=mc^2 $$",
        "<table><tr><td>42</td></tr></table>",
        "![示意图](images/figure.png)",
        "# 中文正文",
    ] {
        assert!(
            archive_content(archive(valid, None), 1, 1, false).is_ok(),
            "rejected meaningful body: {valid}"
        );
    }
}

#[test]
fn review_split_documents_serialize_shared_later_segment_before_submission() {
    use std::sync::{atomic::{AtomicBool,Ordering},mpsc};
    let dir=tempfile::tempdir().unwrap();let original=pdf(201);let mut sources=vec![];
    for (name,cover) in [("a.pdf","cover-a"),("b.pdf","cover-b")] {
        let mut document=lopdf::Document::load_mem(&original).unwrap();let first=document.get_pages()[&1];
        document.get_object_mut(first).unwrap().as_dict_mut().unwrap().set("ReviewCover",lopdf::Object::string_literal(cover));
        let mut bytes=vec![];document.save_to(&mut bytes).unwrap();let source=dir.path().join(name);std::fs::write(&source,bytes).unwrap();sources.push(source);
    }
    let a=prepare(&sources[0],50*MIB,&||false).unwrap();let b=prepare(&sources[1],50*MIB,&||false).unwrap();
    assert_ne!(a[0].bytes,b[0].bytes);assert_eq!(a[1].bytes,b[1].bytes,"fixtures must share only a later segment");
    let config=MineruConfig{provider:MineruProvider::Official,concurrency:16,..Default::default()};
    let output_a=dir.path().join("a.md");let output_b=dir.path().join("b.md");
    let stop_a=AtomicBool::new(false);let stop_b=AtomicBool::new(false);
    let (holding_tx,holding_rx)=mpsc::channel();let (ready_tx,ready_rx)=mpsc::channel();let (upload_tx,upload_rx)=mpsc::channel();
    std::thread::scope(|scope| {
        let first=scope.spawn(||convert_at_with_progress(&sources[0],&output_a,&config,"test-key",&||stop_a.load(Ordering::SeqCst),"http://127.0.0.1:1",&RuntimeSettings::default(),&|phase|{
            if phase=="uploading" {holding_tx.send(()).unwrap();while !stop_a.load(Ordering::SeqCst){std::thread::sleep(Duration::from_millis(1));}}
        }, &ModelProxy::default(), None));
        holding_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let second=scope.spawn(||convert_at_with_progress(&sources[1],&output_b,&config,"test-key",&||stop_b.load(Ordering::SeqCst),"http://127.0.0.1:1",&RuntimeSettings::default(),&|phase|{
            if phase=="preparing"{ready_tx.send(()).unwrap();}if phase=="uploading"{let _=upload_tx.send(());}
        }, &ModelProxy::default(), None));
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();let overlapped=upload_rx.recv_timeout(Duration::from_millis(500)).is_ok();
        stop_a.store(true,Ordering::SeqCst);stop_b.store(true,Ordering::SeqCst);
        assert!(first.join().unwrap().is_err());assert!(second.join().unwrap().is_err());
        assert!(!overlapped,"a shared later journal must be locked before either document can submit");
    });
}

#[test]
fn enterprise_response_variants_and_error_codes_are_classified() {
    assert_eq!(find_302_task_id(&json!({"data":"task-123"})).as_deref(),Some("task-123"));
    assert_eq!(find_302_task_id(&json!({"status":"success","data":{"id":123}})).as_deref(),Some("123"));
    assert_eq!(find_302_task_id(&json!("A0005")),None);
    assert_eq!(normalize_opensource(json!("A0005")).unwrap()["state"],"failed");
    assert_eq!(normalize_opensource(json!({"data":{"markdown":"# result"}})).unwrap()["markdown"],"# result");
}

#[tokio::test]
async fn resumed_expired_task_stops_pending_polling_but_can_recover_completed_result() {
    for state in ["pending", "running", "converting", "waiting-file", "done"] {
        let server = Fixture::new(|base| {
            let mut steps = vec![Step::json(
                "GET",
                "/extract-results/batch/old-task",
                json!({
                    "code":0,"data":{"extract_result":[{"state":state,"full_zip_url":format!("{base}/result")} ]}
                }),
            )];
            if state == "done" {
                steps.push(Step {
                    method: "GET",
                    path: "/result",
                    status: 200,
                    body: archive("# recovered", None),
                });
            }
            steps
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("task.json");
        write_task(
            &path,
            &Task {
                id: Some("old-task".into()),
                upload: None,
                uploaded: true,
                submitted_at: now() - 60,
                result: None,
            },
        )
        .unwrap();
        let config = MineruConfig {
            provider: MineruProvider::Official,
            task_timeout_secs: 10,
            ..Default::default()
        };
        let part = Part {
            bytes: pdf(1),
            start: 1,
            end: 1,
            name: "scan.pdf".into(),
        };
        let result = tokio::time::timeout(
            Duration::from_millis(500),
            parse_part(
                &client(5, &ModelProxy::default()).unwrap(),
                &server.base,
                &part,
                &path,
                &config,
                "key",
                false,
                &|_| {},
            ),
        )
        .await;
        assert!(
            result.is_ok(),
            "{state}: resumed task restarted its waiting budget"
        );
        let result = result.unwrap();
        if state == "done" {
            assert!(result.unwrap().contains("recovered"));
        } else {
            assert!(result.unwrap_err().to_string().contains("超时"));
        }
        assert!(
            read_task(&path).unwrap().is_some(),
            "keep journal to avoid duplicate submission"
        );
        server.finish(if state == "done" { 2 } else { 1 });
    }
}

#[test]
fn shared_pdf_splitter_uses_fifty_pages_and_preserves_original_ranges() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("long.pdf");
    std::fs::write(&source, pdf(201)).unwrap();
    let parts =
        prepare_pdf_segments(&source, 200 * MIB, &RuntimeSettings::default(), &|| false).unwrap();
    assert_eq!(
        parts.iter().map(|p| (p.start, p.end)).collect::<Vec<_>>(),
        [(1, 50), (51, 100), (101, 150), (151, 200), (201, 201)]
    );
    for part in parts {
        assert_eq!(
            lopdf::Document::load_mem(&part.bytes)
                .unwrap()
                .get_pages()
                .len(),
            (part.end - part.start + 1) as usize
        );
    }
}

#[test]
fn segment_cloud_results_keep_original_page_offsets() {
    let server = Fixture::new(|base| {
        vec![
            Step::json(
                "POST",
                "/file-urls/batch",
                json!({"code":0,"data":{"batch_id":"segment","file_urls":[format!("{base}/storage")]}}),
            ),
            Step {
                method: "PUT",
                path: "/storage",
                status: 200,
                body: vec![],
            },
            Step::json(
                "GET",
                "/extract-results/batch/segment",
                json!({"code":0,"data":{"extract_result":[{"state":"done","full_zip_url":format!("{base}/result")} ]}}),
            ),
            Step {
                method: "GET",
                path: "/result",
                status: 200,
                body: archive(
                    "full",
                    Some(json!([
                        {"type":"text","text":"first segment page","page_idx":0},
                        {"type":"text","text":"second segment page","page_idx":1}
                    ])),
                ),
            },
        ]
    });
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("segment.pdf");
    let output = dir.path().join("out.md");
    std::fs::write(&source, pdf(2)).unwrap();
    let config = MineruConfig {
        provider: MineruProvider::Official,
        ..Default::default()
    };
    convert_range_at_with_progress(
        &source,
        &output,
        &config,
        "key",
        &|| false,
        &server.base,
        &RuntimeSettings::default(),
        &|_| {},
        Some(51),
        None,
        &ModelProxy::default(),
        None,
    )
    .unwrap();
    let text = std::fs::read_to_string(output).unwrap();
    assert!(text.contains("source-page:51"));
    assert!(text.contains("source-page:52"));
    assert!(text.contains("id=\"page-51\""));
    assert!(!text.contains("source-page:1"));
    server.finish(4);
}

#[test]
fn shared_pdf_page_limit_remains_a_resource_failure() {
    let dir=tempfile::tempdir().unwrap();let source=dir.path().join("long.pdf");
    std::fs::write(&source,pdf(51)).unwrap();
    let runtime=RuntimeSettings{max_document_pages:50,..Default::default()};
    let error=prepare_pdf_segments(&source,200*MIB,&runtime,&||false).unwrap_err();
    assert!(crate::conversion::resource_failure(&error));
}

#[test]
fn archive_images_become_figures_for_structured_pages_and_plain_markdown() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(".sag-converted/report.pdf.md");
    let png = crate::figures::test_png(400, 300, 1);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("full.md", options).unwrap();
    zip.write_all(b"# Title\n![figure](images/a.png)\n").unwrap();
    zip.start_file("images/a.png", options).unwrap();
    zip.write_all(&png).unwrap();
    zip.start_file("doc_content_list.json", options).unwrap();
    zip.write_all(
        serde_json::to_string(&json!([
            {"type":"text","text":"Intro","page_idx":0},
            {"type":"image","img_path":"images/a.png","image_caption":["Revenue"],"page_idx":1}
        ]))
        .unwrap()
        .as_bytes(),
    )
    .unwrap();
    let archive = zip.finish().unwrap().into_inner();

    let figures = crate::figures::FigureCollector::new(&output).unwrap();
    let text = archive_content_with_limit(archive.clone(), 51, 52, true, 1 << 20, Some(&figures)).unwrap();
    assert!(text.contains("<!--sag-figure:") && text.contains("Revenue"), "{text}");
    assert_eq!(text.matches("<!--sag-figure:").count(), 1, "one marker per picture: {text}");
    assert!(text.lines().any(|line| line.contains("![](") && line.contains("<!--sag-figure:")),
        "the marker stays on the image line: {text}");
    let cleaned = figures.finalize(&text).unwrap();
    assert!(!cleaned.contains("sag-figure"));
    crate::figures::publish(&output).unwrap();
    let manifest = crate::figures::read_manifest(&output).unwrap().unwrap();
    assert_eq!(manifest.figures.len(), 1);
    assert_eq!(manifest.figures[0].page, Some(52));
    assert_eq!(manifest.figures[0].caption, "Revenue");

    let plain_output = dir.path().join(".sag-converted/plain.pdf.md");
    let again = crate::figures::FigureCollector::new(&plain_output).unwrap();
    let plain = archive_content_with_assets(
        archive.clone(), 0, 0, false, 1 << 20, Some(dir.path()), Some(&again),
    ).unwrap();
    assert!(plain.contains("<!--sag-figure:") && plain.contains(".sag-mineru-assets/"), "{plain}");

    // Without a collector nothing changes: images keep their published asset links.
    let bare = archive_content_with_assets(
        archive, 0, 0, false, 1 << 20, Some(dir.path()), None,
    ).unwrap();
    assert!(bare.contains(".sag-mineru-assets/") && !bare.contains("sag-figure"), "{bare}");
}

#[test]
fn archive_collector_skips_unreferenced_crops_and_registers_in_document_order() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(".sag-converted/book.pdf.md");
    std::fs::create_dir_all(output.parent().unwrap()).unwrap();
    let unused = crate::figures::test_png(300, 200, 1);
    let fig_a = crate::figures::test_png(300, 200, 2);
    let fig_b = crate::figures::test_png(300, 200, 3);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    // Place unreferenced crops and higher page numbers lexicographically before the first figure.
    for (name, data) in [
        ("images/page_000_unused_crop.png", unused.as_slice()),
        ("images/page_1001_second.png", fig_b.as_slice()),
        ("images/page_591_first.png", fig_a.as_slice()),
        (
            "full.md",
            concat!(
                "# Chapter 18\n\n",
                "![](images/page_591_first.png)\n\n",
                "Figure 18.40 NMOS drivers.\n\n",
                "![](images/page_1001_second.png)\n\n",
                "Figure 28.11 DNL curve.\n",
            )
            .as_bytes(),
        ),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(data).unwrap();
    }
    let archive = zip.finish().unwrap().into_inner();
    let collector = crate::figures::FigureCollector::new(&output).unwrap();
    let text = archive_content_with_assets(
        archive, 0, 0, false, MIB, Some(output.parent().unwrap()), Some(&collector),
    )
    .unwrap();
    let cleaned = collector.finalize(&text).unwrap();
    std::fs::write(&output, &cleaned).unwrap();
    crate::figures::publish(&output).unwrap();
    let manifest = crate::figures::read_manifest(&output).unwrap().unwrap();
    assert_eq!(manifest.figures.len(), 2, "unreferenced crop must not enter manifest: {manifest:?}");
    assert_eq!(manifest.figures[0].caption, "Figure 18.40 NMOS drivers.");
    assert_eq!(manifest.figures[1].caption, "Figure 28.11 DNL curve.");
}

#[test]
fn archive_assets_rewrite_nested_alt_and_space_destinations() {
    let dir = tempfile::tempdir().unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("full.md", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"# Result\n![curve [red]](images/x.png)\n![escaped \\] bracket](images/x.png)\n![](<images/my image.png>)").unwrap();
    for name in ["images/x.png", "images/my image.png"] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"image").unwrap();
    }
    let output = archive_content_with_assets(
        zip.finish().unwrap().into_inner(),
        0,
        0,
        false,
        MIB,
        Some(dir.path()),
        None,
    )
    .unwrap();
    assert_eq!(output.matches(".sag-mineru-assets/").count(), 3, "{output}");
    assert!(output.contains("curve [red]") && output.contains("escaped \\] bracket"));
    assert!(!output.contains("](images/") && !output.contains("](<images/"));
}

#[test]
fn segmented_table_images_and_empty_placeholders_preserve_content() {
    let directory = tempfile::tempdir().unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("full.md", b"Introduction\n![](images/table image.png)\nAfter table".as_slice()),
        ("images/table image.png", b"table image".as_slice()),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.start_file("part_content_list.json", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(&serde_json::to_vec(&json!([
        {"type":"text","text":"Introduction","page_idx":0},
        {"type":"table","img_path":"images/table image.png","table_caption":["Nutrition"],"table_footnote":["Source"],"page_idx":0},
        {"type":"table","table_caption":[],"table_footnote":[],"page_idx":1},
        {"type":"table","table_body":"  ","table_caption":[" "],"page_idx":1},
        {"type":"text","text":"After table","page_idx":2}
    ])).unwrap()).unwrap();
    let body = archive_content_with_assets(zip.finish().unwrap().into_inner(), 201, 203, true, MIB, Some(directory.path()), None).unwrap();
    for text in ["Introduction", "Nutrition", "Source", "After table", "source-page:201", "source-page:203"] {
        assert!(body.contains(text), "missing {text}: {body}");
    }
    assert!(!body.contains("source-page:202"), "empty placeholders must not create page evidence");
    let image = body.split("](").nth(1).unwrap().split(')').next().unwrap().trim_matches(['<','>']);
    assert_eq!(std::fs::read(directory.path().join(image)).unwrap(), b"table image");
}

#[test]
fn segmented_table_empty_results_and_caption_only_tables_remain_failures() {
    for rows in [
        json!([{"type":"table","page_idx":0}]),
        json!([{"type":"text","text":"Other text","page_idx":0},{"type":"table","img_path":"images/missing.png","table_caption":["Real table"],"page_idx":1}]),
        json!([{"type":"text","text":"Other text","page_idx":0},{"type":"table","table_caption":["Real table"],"page_idx":1}]),
    ] {
        assert!(archive_content(archive("full", Some(rows)), 201, 202, true).is_err());
    }
}

#[cfg(unix)]
#[path = "mineru_tests/full_book_retry.rs"]
mod full_book_retry;

#[test]
fn unknown_remote_status_pauses_new_parts_but_allows_journal_recovery() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let server = Fixture::new(|_| vec![Step {method:"POST",path:"/file-urls/batch",status:500,body:vec![]}]);
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("part.pdf");
    let output = root.path().join("out.md");
    std::fs::write(&source, pdf(1)).unwrap();
    let paused = AtomicBool::new(false);
    let config = MineruConfig {provider:MineruProvider::Official, ..Default::default()};
    let convert = || convert_range_at_with_progress(&source, &output, &config, "test-key", &|| false,
        &server.base, &RuntimeSettings::default(), &|_| {}, Some(1), Some(&paused), &ModelProxy::default(), None);
    assert!(convert().is_err());
    assert!(paused.load(Ordering::Acquire));
    assert!(convert().unwrap_err().to_string().contains("避免重复提交"));
    std::fs::write(&source, pdf(2)).unwrap();
    assert!(convert().unwrap_err().to_string().contains("暂停新提交"));
    assert_eq!(std::fs::read_dir(root.path().join(".sag-mineru-tasks")).unwrap().count(),1);
    server.finish(1);
}

#[test]
fn multiple_documents_finish_within_shared_provider_admission() {
    use std::sync::{Barrier, atomic::{AtomicUsize, Ordering}};
    for width in [1, 2, 4] {
    let config = MineruConfig {provider:MineruProvider::Official, concurrency:width, ..Default::default()};
    let ready = Barrier::new(3 * width);
    let active = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    std::thread::scope(|scope| {
        // Three documents each request the configured number of cloud workers.
        let mut threads = Vec::new();
        for _ in 0..(3 * width) {
            threads.push(scope.spawn(|| {
                ready.wait();
                for _ in 0..4 {
                    let _permit = admission(&config,&|| std::time::Instant::now() >= deadline).unwrap();
                    peak.fetch_max(active.fetch_add(1,Ordering::SeqCst)+1,Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(5));
                    active.fetch_sub(1,Ordering::SeqCst);
                }
            }));
        }
        for thread in threads { thread.join().unwrap(); }
    });
    assert!(peak.load(Ordering::SeqCst) <= width);
    }
}
