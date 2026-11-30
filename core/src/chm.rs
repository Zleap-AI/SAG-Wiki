//! CHM (Compiled HTML Help) input for the built-in converter.
//!
//! A CHM is a small website in one archive: HTML pages, a sitemap table of
//! contents (`.hhc`) and metadata in `#SYSTEM`. [`epub`] reads it with the
//! pure-Rust `libchm` reader and repackages it as an in-memory EPUB, so the
//! existing anydoc EPUB pipeline produces the Markdown:
//!
//! * pages are decoded (BOM, declared charset, UTF-8, the CHM code page from
//!   `#SYSTEM`, then detection) and re-serialized as well-formed XHTML; scripts,
//!   frames, embedded objects, styles and image sources are dropped;
//! * the `.hhc` hierarchy decides reading order and heading depth: a page's own
//!   headings move below its table-of-contents level, a lone root collapses
//!   into the catalog title, and every level is clamped to H6;
//! * without a usable `.hhc`, pages follow the default topic and then the
//!   order links reach them, each as an H2; pages nothing reaches come last so
//!   no text is lost.
//!
//! Archives are untrusted: entry lengths are charged against a decompression
//! budget before reading, the page count follows the document page limit, and
//! the worker stops between pages when the caller times out or cancels.
use crate::process_supervisor::{Failure, FailureKind};
use encoding_rs::Encoding;
use libchm::{ChmFile, ChmError, Entry, EntrySel};
use regex::Regex;
use scraper::{node::Node, Html};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet, VecDeque},
    io::Write,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        LazyLock,
    },
};

const PAGE_EXTENSIONS: &[&str] = &["htm", "html", "xhtml", "xhtm", "shtml"];
/// Elements whose whole subtree carries no readable text for the index.
const DROPPED: &[&str] = &[
    "script", "style", "template", "object", "embed", "applet", "iframe", "frame", "frameset",
    "svg", "canvas", "audio", "video", "map", "head", "link", "meta", "base", "param", "input",
];
const VOID: &[&str] = &["area", "br", "col", "hr", "img", "source", "track", "wbr"];
const KEPT_ATTRIBUTES: &[&str] = &["id", "alt", "colspan", "rowspan", "start", "lang", "dir", "scope", "headers"];
/// Deeper elements are unwrapped so serialization cannot exhaust memory with markup alone.
const MAX_DEPTH: usize = 256;
const MIN_BUDGET_MIB: u64 = 64;

/// Reads the CHM at `source` and returns it as an EPUB for anydoc.
pub(crate) fn epub(
    source: &Path,
    runtime: &sag_protocol::runtime::RuntimeSettings,
    stop: &AtomicBool,
) -> Result<Vec<u8>, Failure> {
    let mut chm = ChmFile::open(source).map_err(|error| read_error(error, None))?;
    let budget = (runtime.conversion_output_mib as u64)
        .saturating_mul(8)
        .max(MIN_BUDGET_MIB)
        .saturating_mul(1024 * 1024);
    let mut reader = Reader { chm: &mut chm, left: budget, written: 0, budget, stop };
    let entries = reader.chm.entries(EntrySel::NORMAL | EntrySel::FILES).map_err(|error| read_error(error, None))?;
    let mut pages: Vec<Entry> = entries.iter().filter(|entry| is_page(&entry.path)).cloned().collect();
    if pages.is_empty() {
        return Err(Failure::new(FailureKind::Compatibility, "CHM 中没有可读取的 HTML 页面"));
    }
    if pages.len() > runtime.max_document_pages {
        return Err(Failure::new(
            FailureKind::Memory,
            format!("CHM 页数超过配置上限（{} > {}）", pages.len(), runtime.max_document_pages),
        ));
    }
    pages.sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
    let system = reader.system()?;
    let hints = Hints::new(system.font_charset, system.lcid);
    let title = system
        .title
        .as_deref()
        .map(|raw| decode_string(raw, hints.codepage))
        .map(|title| collapse(&title))
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| source.file_stem().unwrap_or_default().to_string_lossy().into_owned());

    let mut names = HashSet::new();
    let catalog = Catalog {
        index: pages.iter().enumerate().map(|(index, entry)| (entry.path.to_lowercase(), index)).collect(),
        parts: pages.iter().map(|entry| unique(&mut names, &part_base(&entry.path))).collect(),
        archive_names: source.file_name().and_then(|name| archive_name(&name.to_string_lossy()))
            .into_iter()
            .chain(metadata_names(system.compiled_file.as_deref(), hints.codepage)
                .filter_map(|name| archive_name(&name)))
            .collect(),
    };

    let contents = metadata_names(system.contents.as_deref(), hints.codepage);
    let (toc, base) = match toc_entry(&entries, contents, &catalog) {
        Some(entry) => {
            let bytes = reader.read(&entry)?;
            (parse_toc(&decode_page(&bytes, &hints)), directory(&entry.path))
        }
        None => (vec![], "/".to_owned()),
    };
    let placed = place(&toc, &base, &catalog);
    let mut parts: Vec<Part> = vec![];
    let mut done = vec![false; pages.len()];
    if placed.iter().any(|item| matches!(item, Placed::Page { .. })) {
        for item in placed {
            match item {
                Placed::Page { index, level, name } => {
                    let page = reader.page(&pages[index], &catalog, &hints, level, name.as_deref())?;
                    parts.push(Part { name: catalog.parts[index].clone(), body: page.xhtml });
                    done[index] = true;
                }
                Placed::Section { level, name } => parts.push(Part {
                    name: unique(&mut names, "section"),
                    body: section(level, &name),
                }),
            }
        }
        // Pages the sitemap never lists still carry searchable text.
        for (index, entry) in pages.iter().enumerate().filter(|(index, _)| !done[*index]) {
            let page = reader.page(entry, &catalog, &hints, 1, None)?;
            parts.push(Part { name: catalog.parts[index].clone(), body: page.xhtml });
        }
    } else {
        // No usable sitemap: read every page once, then follow links from the default topic.
        let mut read = Vec::with_capacity(pages.len());
        for entry in &pages {
            read.push(Some(reader.page(entry, &catalog, &hints, 1, None)?));
        }
        let topics = metadata_names(system.default_topic.as_deref(), hints.codepage);
        let start = default_topic(topics, &catalog);
        let mut queue = VecDeque::from([start]);
        let mut order = Vec::with_capacity(pages.len());
        done[start] = true;
        while let Some(index) = queue.pop_front() {
            order.push(index);
            for &next in &read[index].as_ref().expect("each page is visited once").links {
                if !done[next] {
                    done[next] = true;
                    queue.push_back(next);
                }
            }
        }
        order.extend((0..pages.len()).filter(|&index| !done[index]));
        for index in order {
            let page = read[index].take().expect("each page is emitted once");
            parts.push(Part { name: catalog.parts[index].clone(), body: page.xhtml });
        }
    }
    package(&title, parts)
}

struct Reader<'a> {
    chm: &'a mut ChmFile,
    /// Decompression allowance still unspent.
    left: u64,
    /// Serialized XHTML so far; escaping can grow text, so it has its own cap.
    written: u64,
    budget: u64,
    stop: &'a AtomicBool,
}

impl Reader<'_> {
    /// Charges the declared length before decompressing, so a hostile length
    /// cannot request an allocation larger than the remaining budget.
    fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, Failure> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(Failure::new(FailureKind::Cancelled, "已停止转换，未发布输出"));
        }
        if entry.length > self.left {
            return Err(self.over_budget());
        }
        self.left -= entry.length;
        self.chm.read(entry).map_err(|error| read_error(error, Some(&entry.path)))
    }

    fn over_budget(&self) -> Failure {
        Failure::new(FailureKind::Memory, format!("CHM 解压后内容超过 {} MiB 安全上限", self.budget / 1024 / 1024))
    }

    fn system(&mut self) -> Result<System, Failure> {
        let entry = match self.chm.find("/#SYSTEM") {
            Ok(entry) => entry,
            Err(ChmError::NotFound(_)) => return Ok(System::default()),
            Err(error) => return Err(read_error(error, None)),
        };
        Ok(parse_system(&self.read(&entry)?))
    }

    fn page(&mut self, entry: &Entry, catalog: &Catalog, hints: &Hints, level: usize, name: Option<&str>) -> Result<Page, Failure> {
        let bytes = self.read(entry)?;
        let text = decode_page(&bytes, hints);
        drop(bytes);
        let page = normalize(&text, &entry.path, catalog, level, name);
        self.written += page.xhtml.len() as u64;
        if self.written > self.budget {
            return Err(self.over_budget());
        }
        Ok(page)
    }
}

/// Archive errors name the entry when one is known; I/O stays I/O.
fn read_error(error: ChmError, path: Option<&str>) -> Failure {
    match (error, path) {
        (ChmError::Io(error), _) => Failure::new(FailureKind::Io, format!("CHM 帮助文档无法读取：{error}")),
        (error, Some(path)) => Failure::new(FailureKind::Compatibility, format!("CHM 帮助文档无法读取（{path}）：{error}")),
        (error, None) => Failure::new(FailureKind::Compatibility, format!("CHM 帮助文档无法读取：{error}")),
    }
}

fn is_page(path: &str) -> bool {
    !path.starts_with("/#")
        && !path.starts_with("/$")
        && Path::new(path)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| PAGE_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(ext)))
}

// ---------------------------------------------------------------------------
// #SYSTEM metadata and text decoding

#[derive(Default)]
struct System {
    contents: Option<Vec<u8>>,
    default_topic: Option<Vec<u8>>,
    title: Option<Vec<u8>>,
    compiled_file: Option<Vec<u8>>,
    lcid: Option<u32>,
    font_charset: Option<u32>,
}

/// `#SYSTEM` is a version word followed by `{code: u16, length: u16, data}` records.
fn parse_system(bytes: &[u8]) -> System {
    let mut system = System::default();
    let mut at = 4;
    while at + 4 <= bytes.len() {
        let code = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let length = u16::from_le_bytes([bytes[at + 2], bytes[at + 3]]) as usize;
        let data = &bytes[at + 4..(at + 4 + length).min(bytes.len())];
        let string = || Some(data.split(|byte| *byte == 0).next().unwrap_or_default().to_vec()).filter(|value| !value.is_empty());
        match code {
            0 => system.contents = string(),
            2 => system.default_topic = string(),
            3 => system.title = string(),
            4 if data.len() >= 4 => system.lcid = Some(u32::from_le_bytes([data[0], data[1], data[2], data[3]])),
            // The original help filename may omit ".chm" and survive a rename.
            6 => system.compiled_file = string(),
            // Default font, e.g. "Tahoma,8,134": the last field is the Windows charset.
            16 => {
                system.font_charset = string()
                    .and_then(|font| String::from_utf8_lossy(&font).rsplit(',').next().and_then(|n| n.trim().parse().ok()))
            }
            _ => {}
        }
        at += 4 + length;
    }
    system
}

struct Hints {
    /// The ANSI code page the help project was compiled with.
    codepage: Option<&'static Encoding>,
    /// Top-level domain hint for detection, derived from the code page.
    tld: Option<&'static [u8]>,
}

impl Hints {
    fn new(font_charset: Option<u32>, lcid: Option<u32>) -> Self {
        let codepage = font_charset.and_then(charset_encoding).or_else(|| lcid.and_then(lcid_encoding));
        Hints { codepage, tld: codepage.and_then(tld_for) }
    }
}

/// Windows `*_CHARSET` values from the default font record.
fn charset_encoding(charset: u32) -> Option<&'static Encoding> {
    Some(match charset {
        128 => encoding_rs::SHIFT_JIS,
        129 => encoding_rs::EUC_KR,
        134 => encoding_rs::GBK,
        136 => encoding_rs::BIG5,
        161 => encoding_rs::WINDOWS_1253,
        162 => encoding_rs::WINDOWS_1254,
        163 => encoding_rs::WINDOWS_1258,
        177 => encoding_rs::WINDOWS_1255,
        178 => encoding_rs::WINDOWS_1256,
        186 => encoding_rs::WINDOWS_1257,
        204 => encoding_rs::WINDOWS_1251,
        222 => encoding_rs::WINDOWS_874,
        238 => encoding_rs::WINDOWS_1250,
        _ => return None,
    })
}

/// The ANSI code page Windows uses for a locale.
fn lcid_encoding(lcid: u32) -> Option<&'static Encoding> {
    match lcid & 0xffff {
        0x0804 | 0x1004 => return Some(encoding_rs::GBK),
        0x0404 | 0x0c04 | 0x1404 => return Some(encoding_rs::BIG5),
        _ => {}
    }
    Some(match lcid & 0x3ff {
        0x04 => encoding_rs::GBK,
        0x11 => encoding_rs::SHIFT_JIS,
        0x12 => encoding_rs::EUC_KR,
        0x19 | 0x22 | 0x23 | 0x02 | 0x2f | 0x3f | 0x40 | 0x44 | 0x50 => encoding_rs::WINDOWS_1251,
        0x05 | 0x0e | 0x15 | 0x18 | 0x1a | 0x1b | 0x1c | 0x24 => encoding_rs::WINDOWS_1250,
        0x08 => encoding_rs::WINDOWS_1253,
        0x1f | 0x2c | 0x43 => encoding_rs::WINDOWS_1254,
        0x0d => encoding_rs::WINDOWS_1255,
        0x01 | 0x29 | 0x20 => encoding_rs::WINDOWS_1256,
        0x25 | 0x26 | 0x27 => encoding_rs::WINDOWS_1257,
        0x2a => encoding_rs::WINDOWS_1258,
        0x1e => encoding_rs::WINDOWS_874,
        _ => encoding_rs::WINDOWS_1252,
    })
}

fn tld_for(encoding: &'static Encoding) -> Option<&'static [u8]> {
    Some(match encoding.name() {
        "GBK" => b"cn",
        "Big5" => b"tw",
        "Shift_JIS" => b"jp",
        "EUC-KR" => b"kr",
        "windows-1251" => b"ru",
        "windows-1250" => b"pl",
        "windows-1253" => b"gr",
        "windows-1254" => b"tr",
        "windows-1255" => b"il",
        "windows-1256" => b"sa",
        "windows-1257" => b"lt",
        "windows-1258" => b"vn",
        "windows-874" => b"th",
        _ => return None,
    })
}

/// `#SYSTEM` strings: UTF-8 when they are valid UTF-8 (as pages are), else the
/// project's ANSI code page.
fn decode_string(bytes: &[u8], codepage: Option<&'static Encoding>) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => codepage.unwrap_or(encoding_rs::WINDOWS_1252).decode_without_bom_handling(bytes).0.into_owned(),
    }
}

/// A legacy filename can be valid UTF-8 by accident. Try both readings against
/// the directory before falling back to an unrelated page or sitemap.
fn metadata_names<'a>(bytes: Option<&'a [u8]>, codepage: Option<&'static Encoding>) -> impl Iterator<Item = Cow<'a, str>> {
    let encoding = codepage.unwrap_or(encoding_rs::WINDOWS_1252);
    bytes.into_iter().flat_map(move |bytes| {
        let utf8 = std::str::from_utf8(bytes).ok().map(Cow::Borrowed);
        utf8.into_iter().chain(std::iter::once_with(move || encoding.decode_without_bom_handling(bytes).0))
    })
}

static DECLARED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:<meta\b[^>]*?charset\s*=\s*["']?|\A\s*<\?xml\b[^>]*?encoding\s*=\s*["'])([a-z0-9._:-]+)"#).unwrap()
});

/// Page text in the order a help viewer would trust it; never fails, since one
/// stray byte must not cost the whole catalog.
fn decode_page(bytes: &[u8], hints: &Hints) -> String {
    if let Some((encoding, bom)) = Encoding::for_bom(bytes) {
        return encoding.decode_without_bom_handling(&bytes[bom..]).0.into_owned();
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
    let declared = DECLARED
        .captures(&head)
        .and_then(|captures| Encoding::for_label_no_replacement(captures[1].as_bytes()))
        .filter(|encoding| *encoding != encoding_rs::UTF_16LE && *encoding != encoding_rs::UTF_16BE);
    if let Some(encoding) = declared {
        return encoding.decode_without_bom_handling(bytes).0.into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    // The locale's code page is what the help viewer would use. Windows-1252 is
    // also the fallback for unknown locales and accepts any byte, so Western
    // projects (often carrying GBK or Big5 pages) go to detection instead.
    if let Some(encoding) = hints.codepage.filter(|encoding| *encoding != encoding_rs::WINDOWS_1252) {
        if let Some(text) = encoding.decode_without_bom_handling_and_without_replacement(bytes) {
            return text.into_owned();
        }
    }
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    detector.feed(bytes, true);
    let guess = detector.guess(hints.tld, chardetng::Utf8Detection::Deny);
    guess.decode_without_bom_handling(bytes).0.into_owned()
}

// ---------------------------------------------------------------------------
// Table of contents

struct TocEntry {
    name: String,
    local: Option<String>,
    level: usize,
}

/// Reads sitemap objects in document order. Depth is the number of enclosing
/// lists, renumbered without gaps; a lone first root drops to level 0 so its
/// children become chapters directly under the catalog title.
fn parse_toc(text: &str) -> Vec<TocEntry> {
    let html = Html::parse_document(text);
    let mut raw = vec![];
    let mut stack = vec![(html.tree.root(), 0usize)];
    while let Some((node, depth)) = stack.pop() {
        let mut child_depth = depth;
        if let Node::Element(element) = node.value() {
            match element.name() {
                "ul" | "ol" => child_depth += 1,
                "object" if element.attr("type").is_some_and(|kind| kind.eq_ignore_ascii_case("text/sitemap")) => {
                    let (mut name, mut local) = (None, None);
                    for param in node.descendants().filter_map(|node| match node.value() {
                        Node::Element(element) if element.name() == "param" => Some(element),
                        _ => None,
                    }) {
                        let value = param.attr("value").unwrap_or_default();
                        match param.attr("name").map(str::to_ascii_lowercase).as_deref() {
                            Some("name") if name.is_none() => name = Some(collapse(value)),
                            Some("local") if local.is_none() => local = Some(value.trim().to_owned()).filter(|v| !v.is_empty()),
                            _ => {}
                        }
                    }
                    // The global-properties object sits outside every list.
                    if depth > 0 && (name.is_some() || local.is_some()) {
                        raw.push((name.unwrap_or_default(), local, depth));
                    }
                    continue;
                }
                _ => {}
            }
        }
        for child in node.children().rev() {
            stack.push((child, child_depth));
        }
    }
    let mut open: Vec<usize> = vec![];
    let mut entries: Vec<TocEntry> = raw
        .into_iter()
        .map(|(name, local, depth)| {
            while open.last().is_some_and(|&top| top >= depth) {
                open.pop();
            }
            open.push(depth);
            TocEntry { name, local, level: open.len() }
        })
        .collect();
    if entries.first().is_some_and(|first| first.level == 1) && entries.iter().filter(|entry| entry.level == 1).count() == 1 {
        for entry in &mut entries {
            entry.level -= 1;
        }
    }
    entries
}

enum Placed {
    Page { index: usize, level: usize, name: Option<String> },
    Section { level: usize, name: String },
}

/// Turns table-of-contents entries into reading order. A page is placed where
/// it first appears; later entries for it (usually in-page anchors) add
/// nothing, but their children keep their own levels. Entries without a page
/// become section headings only when they hold children.
fn place(toc: &[TocEntry], base: &str, catalog: &Catalog) -> Vec<Placed> {
    let mut placed = vec![];
    let mut seen = HashSet::new();
    for (position, entry) in toc.iter().enumerate() {
        let page = entry.local.as_deref().and_then(|local| {
            catalog.page(&resolve(base, local)).or_else(|| catalog.page(&resolve("/", local)))
        });
        let level = entry.level.min(5);
        match page {
            Some(index) if seen.insert(index) => placed.push(Placed::Page {
                index,
                level,
                name: Some(entry.name.clone()).filter(|name| !name.is_empty()),
            }),
            Some(_) => {}
            None => {
                let parent = toc.get(position + 1).is_some_and(|next| next.level > entry.level);
                if parent && level >= 1 && !entry.name.is_empty() {
                    placed.push(Placed::Section { level, name: entry.name.clone() });
                }
            }
        }
    }
    placed
}

/// The sitemap `#SYSTEM` names, else the shallowest `.hhc` in the archive.
fn toc_entry<'a>(entries: &[Entry], contents: impl Iterator<Item = Cow<'a, str>>, catalog: &Catalog) -> Option<Entry> {
    for target in contents.map(|name| resolve("/", &name)).filter(|target| catalog.is_local(target)) {
        if let Some(entry) = entries.iter().find(|entry| entry.path.to_lowercase() == target.path) {
            return Some(entry.clone());
        }
    }
    entries
        .iter()
        .filter(|entry| entry.path.to_lowercase().ends_with(".hhc"))
        .min_by_key(|entry| (entry.path.matches('/').count(), entry.path.to_lowercase()))
        .cloned()
}

fn default_topic<'a>(mut topics: impl Iterator<Item = Cow<'a, str>>, catalog: &Catalog) -> usize {
    let named = topics.find_map(|name| catalog.page(&resolve("/", &name)));
    named
        .or_else(|| {
            ["/index.htm", "/index.html", "/default.htm", "/default.html", "/contents.htm", "/contents.html"]
                .iter()
                .find_map(|path| catalog.index.get(*path).copied())
        })
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Catalog between pages

/// The book's pages: where each archive path lands and its EPUB part name.
struct Catalog {
    /// Lower-cased archive path → page index.
    index: HashMap<String, usize>,
    /// Page index → EPUB part name.
    parts: Vec<String>,
    archive_names: Vec<String>,
}

impl Catalog {
    fn is_local(&self, target: &Target) -> bool {
        target.archive.as_ref().is_none_or(|name| self.archive_names.contains(name))
    }

    fn page(&self, target: &Target) -> Option<usize> {
        if !self.is_local(target) {
            return None;
        }
        self.index.get(&target.path).copied()
    }
}

struct Target {
    /// Lower-cased absolute archive path.
    path: String,
    fragment: Option<String>,
    archive: Option<String>,
}

/// Resolves an archive reference against `base` (a directory ending in `/`).
/// Qualified help URLs retain the archive name for comparison with the catalog.
fn resolve(base: &str, reference: &str) -> Target {
    let reference = reference.trim().replace('\\', "/");
    let (archive, reference) = match archive_reference(&reference) {
        Some((archive, topic)) => {
            let archive = percent_decode(archive);
            let identity = if scheme(&archive).is_some() || archive.starts_with("//") {
                Some(archive)
            } else {
                archive_name(&archive)
            };
            (identity, topic)
        }
        None => (None, reference.as_str()),
    };
    let (rest, fragment) = match reference.split_once('#') {
        Some((rest, fragment)) => (rest, Some(fragment.to_owned()).filter(|fragment| !fragment.is_empty())),
        None => (reference, None),
    };
    let rest = rest.split('?').next().unwrap_or_default();
    let decoded = percent_decode(rest);
    let joined = if decoded.starts_with('/') { decoded } else { format!("{base}{decoded}") };
    let mut segments: Vec<&str> = vec![];
    for segment in joined.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            segment => segments.push(segment),
        }
    }
    Target { path: format!("/{}", segments.join("/")).to_lowercase(), fragment, archive }
}

fn archive_reference(reference: &str) -> Option<(&str, &str)> {
    let (name, topic) = reference.split_once("::")?;
    let lower = name.to_ascii_lowercase();
    for prefix in ["ms-its:", "its:", "mk:@msitstore:"] {
        if lower.starts_with(prefix) {
            return Some((&name[prefix.len()..], topic));
        }
    }
    (name.is_empty() || (lower.ends_with(".chm") && scheme(name).is_none())).then_some((name, topic))
}

fn archive_name(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next()?.trim().to_lowercase();
    (!name.is_empty()).then(|| name.strip_suffix(".chm").unwrap_or(&name).to_owned())
}

/// `http:`, `mailto:` and other URL schemes; a Windows drive letter is not one.
fn scheme(reference: &str) -> Option<String> {
    let (scheme, _) = reference.split_once(':')?;
    let valid = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then(|| scheme.to_ascii_lowercase())
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16);
        if bytes[at] == b'%' && at + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[at + 1]), hex(bytes[at + 2])) {
                out.push((high * 16 + low) as u8);
                at += 3;
                continue;
            }
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn directory(path: &str) -> String {
    match path.rfind('/') {
        Some(at) => path[..=at].to_owned(),
        None => "/".to_owned(),
    }
}

enum Href {
    Keep(String),
    Drop,
}

/// Internal page links point at the page's EPUB part; external web links stay;
/// script, other archives and non-page resources (images, downloads) are
/// dropped because the reader cannot open them.
fn rewrite(href: &str, base: &str, catalog: &Catalog, links: &mut Vec<usize>) -> Href {
    let href = href.trim();
    if href.is_empty() {
        return Href::Drop;
    }
    if href.starts_with('#') {
        return Href::Keep(href.to_owned());
    }
    if archive_reference(href).is_none() {
        if let Some(scheme) = scheme(href) {
            return if matches!(scheme.as_str(), "http" | "https" | "mailto" | "ftp") {
                Href::Keep(href.to_owned())
            } else {
                Href::Drop
            };
        }
    }
    let target = resolve(base, href);
    match catalog.page(&target) {
        Some(index) => {
            links.push(index);
            Href::Keep(match target.fragment {
                Some(fragment) => format!("{}#{fragment}", catalog.parts[index]),
                None => catalog.parts[index].clone(),
            })
        }
        None => Href::Drop,
    }
}

// ---------------------------------------------------------------------------
// Page normalization

struct Page {
    xhtml: String,
    /// Pages this page links to, in document order.
    links: Vec<usize>,
}

enum Action {
    Drop,
    Unwrap,
    Keep,
}

fn action(name: &str) -> Action {
    if DROPPED.contains(&name) {
        Action::Drop
    } else if matches!(name, "html" | "body" | "noscript" | "font" | "center" | "blink" | "marquee")
        || !name.starts_with(|c: char| c.is_ascii_lowercase())
        || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        Action::Unwrap
    } else {
        Action::Keep
    }
}

fn heading_level(name: &str) -> Option<usize> {
    match name.as_bytes() {
        [b'h', digit @ b'1'..=b'6'] => Some((digit - b'0') as usize),
        _ => None,
    }
}

/// Re-serializes one page as XHTML whose headings sit under `level`.
///
/// `level` 0 places the page directly under the catalog title with no heading of
/// its own. Otherwise the chapter heading is H(`level`+1): the page's first
/// heading becomes it when that heading is at the page's top level and matches
/// `name` (or no name is given), and is moved to the front; if not, a heading
/// with the name is inserted. The page's other headings keep their relative
/// depth below it.
fn normalize(text: &str, path: &str, catalog: &Catalog, level: usize, name: Option<&str>) -> Page {
    let html = Html::parse_document(text);
    let title = html
        .tree
        .root()
        .descendants()
        .find_map(|node| match node.value() {
            Node::Element(element) if element.name() == "title" => Some(collapse(&node_text(node))),
            _ => None,
        })
        .unwrap_or_default();
    let body = html.tree.root().descendants().find(|node| matches!(node.value(), Node::Element(element) if element.name() == "body"));

    let mut first = None;
    let mut top = 7;
    if let Some(body) = body {
        let mut stack = vec![body];
        while let Some(node) = stack.pop() {
            if let Node::Element(element) = node.value() {
                if node.id() != body.id() && matches!(action(element.name()), Action::Drop) {
                    continue;
                }
                if let Some(heading) = heading_level(element.name()) {
                    top = top.min(heading);
                    first.get_or_insert((node.id(), heading));
                }
            }
            stack.extend(node.children().rev());
        }
    }
    let target = level + 1;
    let reused = first.filter(|&(id, heading)| {
        level > 0 && heading == top && {
            let text = collapse(&node_text(html.tree.get(id).expect("heading is in the tree")));
            !text.is_empty() && name.is_none_or(|name| same_name(&text, name))
        }
    });
    let (shift, inserted) = match (level, reused) {
        (0, _) => (2 - top as isize, None),
        (_, Some((_, heading))) => (target as isize - heading as isize, None),
        _ => {
            let label = name
                .map(str::to_owned)
                .filter(|name| !name.is_empty())
                .or_else(|| Some(title.clone()).filter(|title| !title.is_empty()))
                .unwrap_or_else(|| Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned());
            (target as isize + 1 - top as isize, Some(label))
        }
    };
    let floor = if level == 0 { 2 } else { target.min(6) };
    let map = |heading: usize| (heading as isize + shift).clamp(floor as isize, 6) as usize;

    let mut out = xhtml_start(&title);
    let mut links = vec![];
    let base = directory(path);
    let mut writer = Writer { catalog, base: &base, links: &mut links, map: &map, out: &mut out };
    if let Some(label) = inserted {
        let tag = target.min(6);
        writer.out.push_str(&format!("<h{tag}>"));
        escape(&label, false, writer.out);
        writer.out.push_str(&format!("</h{tag}>"));
    }
    let skip = reused.map(|(id, _)| id);
    if let Some(id) = skip {
        writer.emit(html.tree.get(id).expect("heading is in the tree"), None);
    }
    if let Some(body) = body {
        for child in body.children() {
            writer.emit(child, skip);
        }
    }
    out.push_str("</body></html>");
    Page { xhtml: out, links }
}

struct Writer<'a> {
    catalog: &'a Catalog,
    base: &'a str,
    links: &'a mut Vec<usize>,
    map: &'a dyn Fn(usize) -> usize,
    out: &'a mut String,
}

enum Step<'a> {
    Open(ego_tree::NodeRef<'a, Node>, usize),
    Close(String, bool),
}

impl Writer<'_> {
    fn emit(&mut self, root: ego_tree::NodeRef<'_, Node>, skip: Option<ego_tree::NodeId>) {
        let mut stack = vec![Step::Open(root, 0)];
        let mut preformatted = 0usize;
        while let Some(step) = stack.pop() {
            let (node, depth) = match step {
                Step::Open(node, depth) => (node, depth),
                Step::Close(tag, pre) => {
                    preformatted -= usize::from(pre);
                    self.out.push_str(&format!("</{tag}>"));
                    continue;
                }
            };
            if Some(node.id()) == skip {
                continue;
            }
            let element = match node.value() {
                Node::Text(text) => {
                    escape(text, false, self.out);
                    continue;
                }
                Node::Element(element) => element,
                _ => continue,
            };
            let name = element.name();
            match action(name) {
                Action::Drop => continue,
                Action::Unwrap => {
                    stack.extend(node.children().rev().map(|child| Step::Open(child, depth)));
                    continue;
                }
                Action::Keep if depth >= MAX_DEPTH => {
                    stack.extend(node.children().rev().map(|child| Step::Open(child, depth)));
                    continue;
                }
                Action::Keep => {}
            }
            if name == "br" && preformatted > 0 {
                self.out.push('\n');
                continue;
            }
            let tag = match heading_level(name) {
                Some(level) => format!("h{}", (self.map)(level)),
                None => name.to_owned(),
            };
            self.out.push('<');
            self.out.push_str(&tag);
            if name == "math" {
                self.out.push_str(" xmlns=\"http://www.w3.org/1998/Math/MathML\"");
            }
            // `lang` and `xml:lang` share a local name; XML forbids repeating it.
            let mut written: Vec<&str> = vec![];
            for (key, value) in element.attrs() {
                let keep = match key {
                    "href" if name == "a" => match rewrite(value, self.base, self.catalog, self.links) {
                        Href::Keep(href) => Some(href),
                        Href::Drop => None,
                    },
                    "name" if name == "a" => Some(value.to_owned()),
                    "type" if matches!(name, "ol" | "ul") => Some(value.to_owned()),
                    key if KEPT_ATTRIBUTES.contains(&key) => Some(value.to_owned()),
                    _ => None,
                };
                if let Some(value) = keep.filter(|_| !written.contains(&key)) {
                    written.push(key);
                    self.out.push(' ');
                    self.out.push_str(key);
                    self.out.push_str("=\"");
                    escape(&value, true, self.out);
                    self.out.push('"');
                }
            }
            if VOID.contains(&name) {
                self.out.push_str("/>");
                continue;
            }
            self.out.push('>');
            let pre = name == "pre";
            preformatted += usize::from(pre);
            stack.push(Step::Close(tag, pre));
            stack.extend(node.children().rev().map(|child| Step::Open(child, depth + 1)));
        }
    }
}

fn node_text(node: ego_tree::NodeRef<'_, Node>) -> String {
    node.descendants()
        .filter_map(|node| match node.value() {
            Node::Text(text) => Some(&**text),
            _ => None,
        })
        .collect()
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Loose equality between a table-of-contents name and a page heading, which
/// often adds a section number ("4.9 Instructions") or a subtitle.
fn same_name(heading: &str, name: &str) -> bool {
    let (heading, name) = (collapse(heading).to_lowercase(), collapse(name).to_lowercase());
    let shorter = heading.chars().count().min(name.chars().count());
    heading == name || shorter >= 2 && (heading.contains(&name) || name.contains(&heading))
}

/// XML-escapes `text`, dropping characters XML 1.0 cannot carry.
fn escape(text: &str, attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
}

// ---------------------------------------------------------------------------
// Markdown output

static LIST_FENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^( *)((?:(?:[-+*]|\d{1,9}[.)]) +)+)(`{3,}|~{3,})(.*)$").unwrap());
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ *(`{3,}|~{3,})(.*)$").unwrap());

/// Moves a code fence that opens on a list-item line (a marker followed by a
/// fence) to its own line at the item's content column, which CommonMark
/// renders identically. Help manuals put code in list items constantly, and the
/// index chunker and the reader's splitter only recognize fences that start a
/// line: without this, the item's indented closing fence reads as an opener and
/// every heading after it is taken for code.
pub(crate) fn list_fences(markdown: &str) -> String {
    let valid = |fence: &str, info: &str| fence.starts_with('~') || !info.contains('`');
    let mut out = String::with_capacity(markdown.len() + 64);
    let mut open: Option<(char, usize)> = None;
    for line in markdown.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        if let Some((marker, length)) = open {
            if FENCE.captures(body).is_some_and(|fence| {
                fence[1].starts_with(marker) && fence[1].len() >= length && fence[2].trim().is_empty()
            }) {
                open = None;
            }
        } else if let Some(item) = LIST_FENCE.captures(body).filter(|item| valid(&item[3], &item[4])) {
            open = Some((item[3].chars().next().unwrap_or('`'), item[3].len()));
            out.push_str(&item[1]);
            out.push_str(item[2].trim_end());
            out.push('\n');
            out.push_str(&" ".repeat(item[1].len() + item[2].len()));
            out.push_str(&line[item[1].len() + item[2].len()..]);
            continue;
        } else if let Some(fence) = FENCE.captures(body).filter(|fence| valid(&fence[1], &fence[2])) {
            open = Some((fence[1].chars().next().unwrap_or('`'), fence[1].len()));
        }
        out.push_str(line);
    }
    out
}

// ---------------------------------------------------------------------------
// EPUB packaging

struct Part {
    name: String,
    body: String,
}

/// The XHTML document up to the opening `<body>`.
fn xhtml_start(title: &str) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>");
    escape(title, false, &mut out);
    out.push_str("</title></head><body>");
    out
}

fn section(level: usize, name: &str) -> String {
    let tag = (level + 1).min(6);
    let mut out = xhtml_start(name);
    out.push_str(&format!("<h{tag}>"));
    escape(name, false, &mut out);
    out.push_str(&format!("</h{tag}></body></html>"));
    out
}

/// A readable, collision-free part name: `docs/lib/Send.htm` → `docs-lib-send-htm.xhtml`.
fn part_base(path: &str) -> String {
    let mut base = String::new();
    for c in path.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c);
        } else if !base.ends_with('-') && !base.is_empty() {
            base.push('-');
        }
    }
    let base: String = base.trim_end_matches('-').chars().take(60).collect();
    let base = base.trim_end_matches('-');
    match base.chars().next() {
        None => "page".to_owned(),
        Some(c) if c.is_ascii_digit() => format!("p-{base}"),
        Some(_) => base.to_owned(),
    }
}

fn unique(names: &mut HashSet<String>, base: &str) -> String {
    let mut name = format!("{base}.xhtml");
    let mut counter = 2;
    while !names.insert(name.clone()) {
        name = format!("{base}-{counter}.xhtml");
        counter += 1;
    }
    name
}

fn package(title: &str, parts: Vec<Part>) -> Result<Vec<u8>, Failure> {
    let failed = |error: std::io::Error| Failure::new(FailureKind::Io, format!("CHM 转换失败：{error}"));
    let zipped = |error: zip::result::ZipError| Failure::new(FailureKind::Io, format!("CHM 转换失败：{error}"));
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).map_err(zipped)?;
    zip.write_all(b"application/epub+zip").map_err(failed)?;
    zip.start_file("META-INF/container.xml", stored).map_err(zipped)?;
    zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).map_err(failed)?;
    let mut opf = String::from(r#"<?xml version="1.0" encoding="UTF-8"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>"#);
    escape(title, false, &mut opf);
    opf.push_str("</dc:title></metadata><manifest>");
    for (index, part) in parts.iter().enumerate() {
        opf.push_str(&format!(r#"<item id="c{index}" href="{}" media-type="application/xhtml+xml"/>"#, part.name));
    }
    opf.push_str("</manifest><spine>");
    for index in 0..parts.len() {
        opf.push_str(&format!(r#"<itemref idref="c{index}"/>"#));
    }
    opf.push_str("</spine></package>");
    zip.start_file("content.opf", stored).map_err(zipped)?;
    zip.write_all(opf.as_bytes()).map_err(failed)?;
    for part in parts {
        zip.start_file(part.name.as_str(), stored).map_err(zipped)?;
        zip.write_all(part.body.as_bytes()).map_err(failed)?;
    }
    Ok(zip.finish().map_err(zipped)?.into_inner())
}

#[cfg(test)]
#[path = "chm_tests.rs"]
pub(crate) mod tests;
