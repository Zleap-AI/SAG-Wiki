use super::*;
use std::sync::atomic::AtomicBool;

/// Writes a minimal uncompressed CHM (ITSF v3, one PMGL block, every entry in
/// section 0) so tests need no binary fixture.
pub(crate) fn chm(files: &[(&str, &[u8])]) -> Vec<u8> {
    chm_declaring(files, &[])
}

/// Like [`chm`], but `declared` overrides the directory length of named entries.
fn chm_declaring(files: &[(&str, &[u8])], declared: &[(&str, u64)]) -> Vec<u8> {
    const BLOCK: usize = 0x2000;
    let cword = |mut value: u64| {
        let mut groups = vec![(value & 0x7f) as u8];
        value >>= 7;
        while value > 0 {
            groups.push((value & 0x7f) as u8 | 0x80);
            value >>= 7;
        }
        groups.reverse();
        groups
    };
    let mut files: Vec<_> = files.to_vec();
    files.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    let (mut entries, mut data) = (vec![], vec![]);
    for (path, bytes) in &files {
        entries.extend(cword(path.len() as u64));
        entries.extend(path.as_bytes());
        entries.extend(cword(0));
        entries.extend(cword(data.len() as u64));
        let length = declared.iter().find(|(name, _)| name == path).map_or(bytes.len() as u64, |(_, length)| *length);
        entries.extend(cword(length));
        data.extend_from_slice(bytes);
    }
    assert!(0x14 + entries.len() <= BLOCK, "test CHM must fit one directory block");
    let directory_offset = 0x60u64;
    let directory_len = (0x54 + BLOCK) as u64;
    let mut out = vec![0u8; 0x60];
    out[0..4].copy_from_slice(b"ITSF");
    out[4..8].copy_from_slice(&3u32.to_le_bytes());
    out[8..12].copy_from_slice(&0x60u32.to_le_bytes());
    out[0x48..0x50].copy_from_slice(&directory_offset.to_le_bytes());
    out[0x50..0x58].copy_from_slice(&directory_len.to_le_bytes());
    out[0x58..0x60].copy_from_slice(&(directory_offset + directory_len).to_le_bytes());
    let mut itsp = vec![0u8; 0x54];
    itsp[0..4].copy_from_slice(b"ITSP");
    itsp[4..8].copy_from_slice(&1u32.to_le_bytes());
    itsp[8..12].copy_from_slice(&0x54u32.to_le_bytes());
    itsp[0x10..0x14].copy_from_slice(&(BLOCK as u32).to_le_bytes());
    itsp[0x1c..0x20].copy_from_slice(&(-1i32).to_le_bytes());
    itsp[0x20..0x24].copy_from_slice(&0i32.to_le_bytes());
    out.extend(itsp);
    let mut block = vec![0u8; BLOCK];
    block[0..4].copy_from_slice(b"PMGL");
    block[4..8].copy_from_slice(&((BLOCK - 0x14 - entries.len()) as u32).to_le_bytes());
    block[0x0c..0x10].copy_from_slice(&(-1i32).to_le_bytes());
    block[0x10..0x14].copy_from_slice(&(-1i32).to_le_bytes());
    block[0x14..0x14 + entries.len()].copy_from_slice(&entries);
    out.extend(block);
    out.extend(data);
    out
}

/// `#SYSTEM` records: contents file, default topic, title and locale.
fn system(contents: Option<&str>, topic: Option<&str>, title: &[u8], lcid: u32) -> Vec<u8> {
    system_bytes(contents.map(str::as_bytes), topic.map(str::as_bytes), title, lcid)
}

fn system_bytes(contents: Option<&[u8]>, topic: Option<&[u8]>, title: &[u8], lcid: u32) -> Vec<u8> {
    let mut out = 3u32.to_le_bytes().to_vec();
    let mut record = |code: u16, data: &[u8]| {
        out.extend(code.to_le_bytes());
        out.extend((data.len() as u16).to_le_bytes());
        out.extend(data);
    };
    let text = |value: &[u8]| [value, b"\0"].concat();
    if let Some(contents) = contents {
        record(0, &text(contents));
    }
    if let Some(topic) = topic {
        record(2, &text(topic));
    }
    record(3, &text(title));
    let mut locale = lcid.to_le_bytes().to_vec();
    locale.extend([0u8; 24]);
    record(4, &locale);
    out
}

fn convert(bytes: Vec<u8>) -> String {
    convert_with(bytes, &Default::default()).unwrap()
}

fn convert_with(bytes: Vec<u8>, runtime: &sag_protocol::runtime::RuntimeSettings) -> Result<String, Failure> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.chm");
    std::fs::write(&path, bytes).unwrap();
    let epub = epub(&path, runtime, &AtomicBool::new(false))?;
    Ok(list_fences(&anydoc::to_markdown_bytes(&epub, anydoc::Format::Epub).unwrap()))
}

fn headings(markdown: &str) -> Vec<&str> {
    markdown.lines().filter(|line| line.starts_with('#')).collect()
}

const HHC: &str = r#"<HTML><BODY>
<OBJECT type="text/site properties"><param name="Window Styles" value="0x800025"></OBJECT>
<UL><LI><OBJECT type="text/sitemap"><param name="Name" value="Users Manual"><param name="Local" value="Contents.html"></OBJECT>
<UL>
<LI><OBJECT type="text/sitemap"><param name="Local" value="Chapter4.html#"><param name="Name" value="Chapter 4: Scripting Reference"></OBJECT>
<UL>
<LI><OBJECT type="text/sitemap"><param name="Local" value="Section4.9.html#4.9"><param name="Name" value="Instructions"></OBJECT>
<UL>
<LI><OBJECT type="text/sitemap"><param name="Local" value="Section4.9.html#4.9.1"><param name="Name" value="Basic Instructions"></OBJECT>
</UL>
<LI><OBJECT type="text/sitemap"><param name="Name" value="Plug-ins"></OBJECT>
<UL>
<LI><OBJECT type="text/sitemap"><param name="Local" value="plugins\Usage.html"><param name="Name" value="Using Plug-ins"></OBJECT>
</UL>
</UL>
</UL></UL></BODY></HTML>"#;

fn manual() -> Vec<u8> {
    chm(&[
        ("/#SYSTEM", &system(Some("toc.hhc"), Some("Contents.html"), b"Users Manual", 0x0409)),
        ("/toc.hhc", HHC.as_bytes()),
        ("/Contents.html", b"<html><body><h1>Users Manual</h1><p>Welcome text.</p></body></html>"),
        ("/Chapter4.html", b"<html><body><h1>Chapter 4: Scripting Reference</h1><p>Chapter intro.</p></body></html>"),
        ("/Section4.9.html", br##"<html><head><title>Instructions</title><script>alert('x')</script></head><body>
<p><a href='Section4.8.html'>Previous</a> | <a href='Contents.html'>Contents</a></p>
<a name="4.9"></a><h2>4.9 Instructions</h2>
<a name="4.9.1"></a><h3>4.9.1 Basic Instructions</h3>
<a name="4.9.1.10"></a><h4>4.9.1.10 SetOutPath</h4><pre>outpath<br>second line</pre>
<p>Sets the output path. See <a href="ms-its:book.chm::/Chapter4.html">chapter 4</a> and <a href="#4.9.1">basics</a>.</p>
<p><img src="shot.png" alt="Output dialog"> <a href="download.zip">archive</a> <a href="https://nsis.sourceforge.io/">site</a>
<a href="javascript:void(0)">script link</a></p><iframe src="ad.html">frame text</iframe></body></html>"##),
        ("/plugins/Usage.html", b"<html><body><h3>Plug-in usage</h3><p>Call plug-ins.</p><h4>Unloading</h4></body></html>"),
        ("/Unlisted.html", b"<html><head><title>Appendix page</title></head><body><p>Only reachable here.</p></body></html>"),
    ])
}

#[test]
fn table_of_contents_orders_pages_and_maps_levels_to_headings() {
    let markdown = convert(manual());
    assert_eq!(
        headings(&markdown),
        [
            "# Users Manual",
            // The lone root collapses into the book title; its heading moves below it.
            "## Users Manual",
            "## Chapter 4: Scripting Reference",
            "### 4.9 Instructions",
            "#### 4.9.1 Basic Instructions",
            "##### 4.9.1.10 SetOutPath",
            // A folder node without a page becomes a section heading for its children.
            "### Plug-ins",
            // A heading that does not match the table of contents keeps the entry's name.
            "#### Using Plug-ins",
            "##### Plug-in usage",
            "###### Unloading",
            // Pages the table of contents never lists still appear, after it.
            "## Appendix page",
        ],
        "{markdown}"
    );
    // Fragment entries for an already placed page add nothing.
    assert_eq!(markdown.matches("4.9.1 Basic Instructions").count(), 1, "{markdown}");
}

#[test]
fn pages_become_clean_text_with_only_readable_links() {
    let markdown = convert(manual());
    assert!(markdown.contains("outpath\nsecond line"), "line breaks inside <pre> survive: {markdown}");
    assert!(!markdown.contains("alert"), "scripts are dropped: {markdown}");
    assert!(!markdown.contains("frame text"), "frames are dropped: {markdown}");
    assert!(markdown.contains("Output dialog") && !markdown.contains("shot.png"), "images keep only alt text: {markdown}");
    assert!(markdown.contains("archive") && !markdown.contains("download.zip"), "non-page resources lose their link: {markdown}");
    assert!(markdown.contains("[site](https://nsis.sourceforge.io/)"), "web links stay: {markdown}");
    assert!(markdown.contains("script link") && !markdown.contains("javascript:"), "{markdown}");
    assert!(markdown.contains("[chapter 4](#chapter4-html-xhtml)"), "ms-its links point at the converted page: {markdown}");
    assert!(markdown.contains("[basics](#section4-9-html-xhtml-4-9-1)"), "{markdown}");
}

#[test]
fn without_a_table_of_contents_pages_follow_links_from_the_default_topic() {
    let markdown = convert(chm(&[
        ("/#SYSTEM", &system(None, Some("docs/index.htm"), b"Help", 0x0409)),
        ("/docs/index.htm", br#"<!DOCTYPE HTML><html><head><title>Quick Reference</title><meta charset="utf-8"><link href="a.css" rel="stylesheet"></head><body><h1>Version 2</h1><p><a href="Zeta.htm">Zeta</a> <a href="lib/Send.htm#SendInput">Send</a></p></body></html>"#),
        ("/docs/Zeta.htm", b"<html><body><h1>Zeta page</h1><p><a href='Alpha.htm'>Alpha</a></p></body></html>"),
        ("/docs/lib/Send.htm", b"<html><body><h1>Send / SendInput</h1><p>Sends keys.</p></body></html>"),
        ("/docs/Alpha.htm", b"<html><body><h1>Alpha page</h1></body></html>"),
        ("/docs/Orphan.htm", b"<html><head><title>Orphan | Help</title></head><body><p>Unlinked text.</p></body></html>"),
    ]));
    assert_eq!(
        headings(&markdown),
        ["# Help", "## Version 2", "## Zeta page", "## Send / SendInput", "## Alpha page", "## Orphan | Help"],
        "{markdown}"
    );
    assert!(markdown.contains("Unlinked text."));
}

#[test]
fn legacy_metadata_names_select_the_declared_contents_and_default_topic() {
    let (contents, _, _) = encoding_rs::GBK.encode("目录.hhc");
    let (topic, _, _) = encoding_rs::GBK.encode("引导.htm");
    let toc = |path: &str| format!(
        r#"<ul><li><object type="text/sitemap"><param name="Name" value="Start"><param name="Local" value="{path}"></object></li></ul>"#
    );
    let fallback = b"<h1>Fallback page</h1><p>Fallback content.</p>";
    let start = b"<h1>Start</h1><p>Start content.</p>";
    let metadata = system_bytes(Some(&contents), None, b"Help", 0x0804);
    let markdown = convert(chm(&[
        ("/#SYSTEM", &metadata),
        ("/0.hhc", toc("index.htm").as_bytes()),
        ("/目录.hhc", toc("引导.htm").as_bytes()),
        ("/index.htm", fallback),
        ("/引导.htm", start),
    ]));
    assert!(markdown.find("Start content.").unwrap() < markdown.find("Fallback content.").unwrap(), "{markdown}");

    let metadata = system_bytes(None, Some(&topic), b"Help", 0x0804);
    let markdown = convert(chm(&[
        ("/#SYSTEM", &metadata),
        ("/index.htm", fallback),
        ("/引导.htm", start),
    ]));
    assert!(markdown.find("Start content.").unwrap() < markdown.find("Fallback content.").unwrap(), "{markdown}");
}

#[test]
fn links_to_other_archives_keep_their_text_without_matching_local_topics() {
    let mut metadata = system(None, None, b"Help", 0x0409);
    let compiled = b"original-name\0";
    metadata.extend(6u16.to_le_bytes());
    metadata.extend((compiled.len() as u16).to_le_bytes());
    metadata.extend(compiled);
    let markdown = convert(chm(&[
        ("/#SYSTEM", &metadata),
        ("/index.htm", br#"<h1>Start</h1>
            <p><a href="ms-its:other.chm::/z.htm">Another book</a>
            <a href="ms-its:https://example.com/BOOK.CHM::/z.htm">Remote book</a>
            <a href="https://example.com/BOOK.CHM::/z.htm">Web page</a>
            <a href="mk:@MSITStore:C:\Help\BOOK.CHM::/a.htm">This book</a>
            <a href="original-name.chm::/a.htm">Original name</a></p>"#),
        ("/a.htm", b"<h1>Local first topic</h1>"),
        ("/z.htm", b"<h1>Local last topic</h1>"),
    ]));
    assert!(markdown.contains("Another book") && !markdown.contains("[Another book]"), "{markdown}");
    assert!(markdown.contains("Remote book") && !markdown.contains("[Remote book]"), "{markdown}");
    assert!(markdown.contains("[Web page](https://example.com/BOOK.CHM::/z.htm)"), "{markdown}");
    assert!(markdown.contains("[This book](#a-htm-xhtml)"), "{markdown}");
    assert!(markdown.contains("[Original name](#a-htm-xhtml)"), "{markdown}");
    assert_eq!(headings(&markdown), ["# Help", "## Start", "## Local first topic", "## Local last topic"]);
}

#[test]
fn legacy_code_pages_follow_the_help_project_locale() {
    let (gbk_title, _, _) = encoding_rs::GBK.encode("中文帮助");
    let (gbk_page, _, _) = encoding_rs::GBK.encode("<html><body><h1>热键</h1><p>定义与使用</p></body></html>");
    let markdown = convert(chm(&[
        ("/#SYSTEM", &system(None, Some("index.htm"), &gbk_title, 0x0804)),
        ("/index.htm", &gbk_page),
    ]));
    assert!(markdown.starts_with("# 中文帮助") || markdown.contains("\n# 中文帮助"), "{markdown}");
    assert!(markdown.contains("## 热键") && markdown.contains("定义与使用"), "{markdown}");

    let (big5_page, _, _) = encoding_rs::BIG5.encode("<html><body><h1>說明</h1><p>繁體中文內容</p></body></html>");
    let markdown = convert(chm(&[("/#SYSTEM", &system(None, None, b"Help", 0x0404)), ("/index.htm", &big5_page)]));
    assert!(markdown.contains("繁體中文內容"), "{markdown}");

    // Single-byte project code pages apply too (Russian locale, no declaration).
    let (russian, _, _) = encoding_rs::WINDOWS_1251.encode("<html><body><p>Справочник</p></body></html>");
    let markdown = convert(chm(&[("/#SYSTEM", &system(None, None, b"Help", 0x0419)), ("/index.htm", &russian)]));
    assert!(markdown.contains("Справочник"), "{markdown}");

    // A UTF-8 title stays UTF-8 even when the project locale is GBK.
    let markdown = convert(chm(&[("/#SYSTEM", &system(None, None, "统一码标题".as_bytes(), 0x0804)), ("/index.htm", b"<p>x</p>")]));
    assert!(markdown.starts_with("# 统一码标题") || markdown.contains("\n# 统一码标题"), "{markdown}");

    // A page's own declaration wins over the project code page.
    let (cyrillic, _, _) = encoding_rs::WINDOWS_1251.encode("<html><head><meta http-equiv='Content-Type' content='text/html; charset=windows-1251'></head><body><p>Справка</p></body></html>");
    let markdown = convert(chm(&[("/#SYSTEM", &system(None, None, b"Help", 0x0804)), ("/index.htm", &cyrillic)]));
    assert!(markdown.contains("Справка"), "{markdown}");
}

#[test]
fn deep_tables_of_contents_stop_at_h6() {
    let mut hhc = String::from("<ul>");
    let mut files: Vec<(String, Vec<u8>)> = vec![];
    for depth in 1..=8 {
        hhc.push_str(&format!(r#"<li><object type="text/sitemap"><param name="Name" value="Level {depth}"><param name="Local" value="p{depth}.htm"></object><ul>"#));
        files.push((format!("/p{depth}.htm"), format!("<html><body><p>Body {depth}</p></body></html>").into_bytes()));
    }
    hhc.push_str(&"</ul>".repeat(9));
    let mut owned: Vec<(&str, &[u8])> = files.iter().map(|(path, bytes)| (path.as_str(), bytes.as_slice())).collect();
    owned.push(("/toc.hhc", hhc.as_bytes()));
    let markdown = convert(chm(&owned));
    // Level 1 is the lone root (no heading); deeper levels clamp at H6.
    assert_eq!(
        headings(&markdown),
        ["# book", "## Level 2", "### Level 3", "#### Level 4", "##### Level 5", "###### Level 6", "###### Level 7", "###### Level 8"],
        "{markdown}"
    );
}

#[test]
fn limits_apply_before_pages_are_decompressed() {
    let pages: Vec<(String, Vec<u8>)> = (0..3).map(|n| (format!("/p{n}.htm"), b"<p>x</p>".to_vec())).collect();
    let files: Vec<(&str, &[u8])> = pages.iter().map(|(path, bytes)| (path.as_str(), bytes.as_slice())).collect();
    let mut runtime = sag_protocol::runtime::RuntimeSettings::default();
    runtime.max_document_pages = 2;
    let failure = convert_with(chm(&files), &runtime).err().unwrap();
    assert_eq!(failure.kind, FailureKind::Memory);
    assert!(failure.message.contains("3 > 2"), "{}", failure.message);

    // The declared length is charged before anything is decompressed or allocated.
    let mut runtime = sag_protocol::runtime::RuntimeSettings::default();
    runtime.conversion_output_mib = 1;
    let bomb = chm_declaring(&[("/big.htm", b"<p>x</p>")], &[("/big.htm", MIN_BUDGET_MIB * 1024 * 1024 + 1)]);
    let failure = convert_with(bomb, &runtime).err().unwrap();
    assert_eq!(failure.kind, FailureKind::Memory);
    assert!(failure.message.contains("64 MiB"), "{}", failure.message);
}

#[test]
fn directory_keeps_pages_and_the_preferred_sitemap_within_its_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.chm");
    let files: &[(&str, &[u8])] = &[
        ("/index.htm", b"<p>Start</p>"),
        ("/image.png", b"image"),
        ("/guide/site.map", b"<ul></ul>"),
        ("/guide/toc.hhc", b"<ul></ul>"),
        ("/a.hhc", b"<ul></ul>"),
        ("/z.hhc", b"<ul></ul>"),
    ];
    std::fs::write(&path, chm(files)).unwrap();
    let mut chm = ChmFile::open(&path).unwrap();
    let stop = AtomicBool::new(false);
    let mut reader = Reader { chm: &mut chm, left: 4096, written: 0, budget: 4096, stop: &stop };
    let (pages, toc) = reader.directory(1, &[]).unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].path, "/index.htm");
    assert_eq!(toc.unwrap().path, "/a.hhc");
    let declared = ["/guide/site.map".to_owned(), "/a.hhc".to_owned()];
    assert_eq!(reader.directory(1, &declared).unwrap().1.unwrap().path, "/guide/site.map");

    // Even the entries for unused resources count toward directory work.
    let retained_and_sitemaps = files.iter().filter(|(path, _)| *path != "/image.png")
        .map(|(path, _)| size_of::<Entry>() + path.len()).sum::<usize>();
    reader.budget = (size_of::<usize>() + retained_and_sitemaps) as u64;
    assert_eq!(reader.directory(1, &[]).unwrap_err().kind, FailureKind::Memory);
    reader.budget += (size_of::<Entry>() + "/image.png".len()) as u64;
    assert!(reader.directory(1, &[]).is_ok());
    stop.store(true, Ordering::Relaxed);
    assert_eq!(reader.directory(1, &[]).unwrap_err().kind, FailureKind::Cancelled);
}

#[test]
fn section_names_keep_the_first_unused_suffix_among_page_names() {
    let mut names = PartNames::default();
    assert_eq!(names.unique("section-2"), "section-2.xhtml");
    assert_eq!(names.unique("section"), "section.xhtml");
    assert_eq!(names.unique("section"), "section-3.xhtml");
    assert_eq!(names.unique("section"), "section-4.xhtml");
    assert_eq!(names.unique("section-3"), "section-3-2.xhtml");
}

#[test]
fn a_page_and_a_toc_section_share_the_serialized_xhtml_allowance() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.chm");
    let html = "<p>Start</p>";
    std::fs::write(&path, chm(&[("/index.htm", html.as_bytes())])).unwrap();
    let mut chm = ChmFile::open(&path).unwrap();
    let entry = chm.find("/index.htm").unwrap();
    let stop = AtomicBool::new(false);
    let catalog = Catalog { index: HashMap::new(), parts: vec![], archive_names: vec![] };
    let page_len = normalize(html, &entry.path, &catalog, 1, None).xhtml.len();
    let group = section(1, "Tools & tips");
    let total = (page_len + group.len()) as u64;
    let mut reader = Reader { chm: &mut chm, left: 4096, written: 0, budget: total - 1, stop: &stop };
    reader.page(&entry, &catalog, &Hints::new(None, None), 1, None).unwrap();
    assert_eq!(reader.section(1, "Tools & tips").unwrap_err().kind, FailureKind::Memory);
    assert_eq!(reader.written, page_len as u64);
    reader.budget = total;
    assert_eq!(reader.section(1, "Tools & tips").unwrap(), group);
    assert_eq!(reader.written, total);
}

#[test]
fn unreadable_archives_and_stops_fail_with_typed_errors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.chm");
    std::fs::write(&path, b"not a help file").unwrap();
    let failure = epub(&path, &Default::default(), &AtomicBool::new(false)).err().unwrap();
    assert_eq!(failure.kind, FailureKind::Compatibility);
    assert!(failure.message.contains("CHM 帮助文档无法读取"), "{}", failure.message);

    std::fs::write(&path, chm(&[("/toc.hhc", b"<ul></ul>")])).unwrap();
    let failure = epub(&path, &Default::default(), &AtomicBool::new(false)).err().unwrap();
    assert!(failure.message.contains("没有可读取的 HTML 页面"), "{}", failure.message);

    std::fs::write(&path, chm(&[("/index.htm", b"<p>text</p>")])).unwrap();
    let failure = epub(&path, &Default::default(), &AtomicBool::new(true)).err().unwrap();
    assert_eq!(failure.kind, FailureKind::Cancelled);
}

#[test]
fn references_resolve_like_a_help_viewer() {
    assert_eq!(resolve("/docs/lib/", "../static/a%20b.png").path, "/docs/static/a b.png");
    assert_eq!(resolve("/", "mk:@MSITStore:C:\\Help\\x.chm::/Dir\\Page.HTM#Top").path, "/dir/page.htm");
    assert_eq!(resolve("/a/", "ms-its:x.chm::/b.htm#frag").fragment.as_deref(), Some("frag"));
    assert_eq!(resolve("/a/", "../../../c.htm").path, "/c.htm");
    assert_eq!(scheme("C:\\file.htm"), None);
    assert_eq!(scheme("javascript:void(0)").as_deref(), Some("javascript"));
    assert!(same_name("4.9 Instructions", "Instructions"));
    assert!(same_name("热键(鼠标, 控制器和键盘快捷键)", "热键"));
    assert!(!same_name("A", "Appendix"));
    assert_eq!(part_base("/docs/lib/Send.htm"), "docs-lib-send-htm");
    assert_eq!(part_base("/热键.htm"), "htm");
    assert_eq!(part_base("/2024.htm"), "p-2024-htm");
}

#[test]
fn code_in_list_items_keeps_later_headings_out_of_code() {
    let markdown = convert(chm(&[(
        "/index.htm",
        b"<h1>Guide</h1><ul><li><pre>first := 1</pre><p>Note.</p></li><li><p>Then:</p><pre>second := 2</pre></li></ul>\
<ol><li><pre>third := 3</pre></li></ol><h2>After the list</h2><pre>x := 1\n\nMsgBox x</pre><h2>Last</h2><p>End.</p>",
    )]));
    assert!(markdown.contains("-\n  ```\n  first := 1\n  ```"), "{markdown}");
    assert!(markdown.contains("1.\n   ```\n   third := 3"), "{markdown}");
    let headings: Vec<String> = crate::text::chunks(&markdown, 400).into_iter().map(|chunk| chunk.heading).collect();
    assert!(headings.iter().any(|heading| heading.ends_with("After the list")), "{headings:?}");
    assert!(headings.iter().any(|heading| heading.ends_with("Last")), "{headings:?}");
    // Fences that already start their line, and lines inside fences, stay as they are.
    let plain = "```\n- ```not a fence\n```\n\n- text\n";
    assert_eq!(list_fences(plain), plain);
    assert_eq!(list_fences("- ```js\r\ncode\r\n  ```\r\n"), "-\n  ```js\r\ncode\r\n  ```\r\n");
    assert_eq!(list_fences("- ```x``` inline"), "- ```x``` inline");
}

/// Local acceptance against real manuals: `SAG_CHM_SAMPLES=<dir> cargo test chm_samples -- --ignored`.
#[test]
#[ignore]
fn chm_samples() {
    let Some(dir) = std::env::var_os("SAG_CHM_SAMPLES") else { return };
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("chm")) {
            continue;
        }
        let started = std::time::Instant::now();
        let epub = epub(&path, &Default::default(), &AtomicBool::new(false)).unwrap();
        let markdown = list_fences(&anydoc::to_markdown_bytes(&epub, anydoc::Format::Epub).unwrap());
        let out = std::env::temp_dir().join(format!("{}.md", path.file_name().unwrap().to_string_lossy()));
        std::fs::write(&out, &markdown).unwrap();
        println!(
            "{}: {} bytes, {} headings, {:?} -> {}",
            path.display(),
            markdown.len(),
            headings(&markdown).len(),
            started.elapsed(),
            out.display()
        );
    }
}
