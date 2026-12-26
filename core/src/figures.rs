//! Local figure assets extracted while converting a document.
//!
//! Parsers hand pictures to a [`FigureCollector`] and leave an invisible
//! `<!--sag-figure:ID-->` marker in the Markdown. When the whole document is
//! assembled, [`FigureCollector::finalize`] resolves each marker to a line
//! number, strips it, and writes a pending manifest. [`publish`] makes that
//! manifest current together with the converted text, so a half-finished
//! conversion never changes what an existing document shows. Retrieval then
//! attaches the figures that overlap a candidate's line ranges, which lets a
//! citation show the picture it came from.
use anyhow::{ensure, Context, Result};
use regex::Regex;
use sag_protocol::types::FigureRef;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

pub const FIGURE_DIRECTORY: &str = ".sag-figures";
const ASSET_DIRECTORY: &str = "assets";
const MANIFEST: &str = "figures.json";
const PENDING: &str = "figures.pending.json";
/// Written by the Docling runner next to the pictures it exports.
const CATALOG_FILE: &str = "figures.json";
const MANIFEST_VERSION: u32 = 1;
const MAX_FIGURE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_CAPTION_SCAN_BYTES: u64 = 16 * 1024 * 1024;
/// The largest single picture the answer view or a note may copy.
pub const MAX_ASSET_BYTES: u64 = MAX_FIGURE_BYTES;
const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
const MAX_FIGURES: usize = 4_000;
pub const MAX_PER_CANDIDATE: usize = 12;
/// An image that appears this often is page furniture such as a logo, not evidence.
const REPEATED_DECORATION: usize = 3;
const MIN_SIDE: u32 = 48;
const MAX_ASPECT: u32 = 10;
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg"];

static MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<!--\s*sag-figure:([A-Za-z0-9_-]+)\s*-->").expect("figure marker pattern")
});
static PAGE_MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<!--\s*source-page:(\d+)\s*-->").expect("page marker pattern")
});
pub(crate) static MARKDOWN_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"!\[([^\]]*)\]\(\s*<?([^)\s>]+)>?(?:\s+["'][^"']*["'])?\s*\)"#)
        .expect("markdown image pattern")
});
static HTML_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<img\b[^>]*\bsrc\s*=\s*["']([^"']+)["']"#).expect("html image pattern")
});
static ASSET_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^assets/fig-[0-9a-f]{16}\.(?:png|jpg|gif|webp|svg)$").expect("asset name pattern")
});
static CAPTION_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:#{1,6}\s+)?(?:figure|fig\.?|chart|diagram|scheme|plate|图|插图|附图)\s*[A-Za-z0-9]+(?:[-.]\d+)*(?:\s*[:：.\-—–\s]\s*.*)?$",
    )
    .expect("caption line pattern")
});

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFigure {
    pub id: String,
    /// Relative to the document's figure directory, for example `assets/fig-0123456789abcdef.png`.
    pub asset: String,
    #[serde(default)]
    pub caption: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// 1-based line of the placeholder in the converted text; 0 means the whole document.
    #[serde(default)]
    pub line: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub figures: Vec<ManifestFigure>,
}

#[derive(Deserialize)]
struct Catalog {
    #[serde(default)]
    figures: Vec<CatalogFigure>,
}
#[derive(Deserialize)]
struct CatalogFigure {
    hash: String,
    #[serde(default)]
    caption: String,
    #[serde(default)]
    page: Option<u32>,
    #[serde(default)]
    repeats: usize,
}

#[derive(Clone, Debug)]
struct Entry {
    asset: String,
    caption: String,
    page: Option<u32>,
    /// Set for images that belong to the whole document and carry no marker.
    line: Option<usize>,
}
#[derive(Default)]
struct State {
    entries: HashMap<String, Entry>,
    order: Vec<String>,
    bytes: u64,
}

/// Shared by every parser attempt that contributes to one converted document.
pub struct FigureCollector {
    output: PathBuf,
    state: Mutex<State>,
}

impl FigureCollector {
    /// `output` is the final converted path; the figures live beside it.
    pub fn new(output: &Path) -> Result<Arc<Self>> {
        figure_directory(output)?;
        Ok(Arc::new(Self {
            output: output.to_path_buf(),
            state: Mutex::new(State::default()),
        }))
    }

    /// Stores one picture and returns its id, or `None` when it is not worth keeping.
    pub fn add_bytes(
        &self,
        bytes: &[u8],
        extension: &str,
        caption: &str,
        page: Option<u32>,
    ) -> Result<Option<String>> {
        self.add(bytes, extension, caption, page, None)
    }

    /// An image that is the document itself, such as a photo or a scanned page.
    pub fn add_document_image(
        &self,
        bytes: &[u8],
        extension: &str,
        caption: &str,
    ) -> Result<Option<String>> {
        self.add(bytes, extension, caption, None, Some(0))
    }

    fn add(
        &self,
        bytes: &[u8],
        extension: &str,
        caption: &str,
        page: Option<u32>,
        line: Option<usize>,
    ) -> Result<Option<String>> {
        let Some(extension) = normalize_extension(extension) else {
            return Ok(None);
        };
        if bytes.is_empty() || bytes.len() as u64 > MAX_FIGURE_BYTES || !plausible_size(bytes) {
            return Ok(None);
        }
        let id = format!("{:x}", Sha256::digest(bytes))[..16].to_owned();
        let asset = format!("{ASSET_DIRECTORY}/fig-{id}.{extension}");
        let mut state = self.state.lock().expect("figure state poisoned");
        if !state.entries.contains_key(&id) {
            if state.entries.len() >= MAX_FIGURES
                || state.bytes.saturating_add(bytes.len() as u64) > MAX_TOTAL_BYTES
            {
                return Ok(None);
            }
            let path = asset_path(&figure_directory(&self.output)?, &asset);
            if !path.is_file() {
                write_atomic(&path, bytes)?;
            }
            state.bytes += bytes.len() as u64;
            state.order.push(id.clone());
            state.entries.insert(
                id.clone(),
                Entry { asset, caption: String::new(), page: None, line: None },
            );
        }
        let entry = state.entries.get_mut(&id).expect("figure entry exists");
        if entry.caption.trim().is_empty() {
            entry.caption = clean_caption(caption);
        }
        if entry.page.is_none() {
            entry.page = page;
        }
        if line.is_some() {
            entry.line = line;
        }
        Ok(Some(id))
    }

    /// Restores the figures of a cached part. Assets that no longer exist, or
    /// names that do not look like ours, are skipped instead of failing the part.
    pub fn register_manifest(&self, manifest: &Manifest) {
        let Ok(dir) = figure_directory(&self.output) else { return };
        let mut state = self.state.lock().expect("figure state poisoned");
        for figure in &manifest.figures {
            let path = asset_path(&dir, &figure.asset);
            if !asset_name_ok(&figure.asset)
                || !fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file())
            {
                continue;
            }
            if !state.entries.contains_key(&figure.id) {
                // Cached parts obey the same bounds as a fresh conversion.
                let size = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
                if state.entries.len() >= MAX_FIGURES
                    || state.bytes.saturating_add(size) > MAX_TOTAL_BYTES
                {
                    continue;
                }
                state.bytes += size;
                state.order.push(figure.id.clone());
                state.entries.insert(
                    figure.id.clone(),
                    Entry {
                        asset: figure.asset.clone(),
                        caption: figure.caption.clone(),
                        page: figure.page,
                        line: None,
                    },
                );
            }
        }
    }

    /// Moves pictures a parser exported under `root` into this document's
    /// figures and replaces their links with a placeholder plus a marker.
    ///
    /// `page_offset` converts a split PDF's page numbers back to the original.
    /// Links that do not point into `root` are left untouched.
    pub fn localize_images(&self, markdown: &str, root: &Path, page_offset: u32) -> String {
        let Ok(root) = root.canonicalize() else {
            return markdown.to_owned();
        };
        let catalog = read_catalog(&root);
        let mut output = String::with_capacity(markdown.len());
        let mut last = 0;
        for capture in MARKDOWN_IMAGE.captures_iter(markdown) {
            let whole = capture.get(0).expect("whole match");
            let alt = capture.get(1).map_or("", |value| value.as_str());
            let Some(path) =
                exported_file(&root, capture.get(2).map_or("", |value| value.as_str()))
            else {
                continue;
            };
            output.push_str(&markdown[last..whole.start()]);
            last = whole.end();
            let described = path_hash(&path).and_then(|hash| catalog.get(hash));
            if described.is_some_and(|entry| entry.repeats >= REPEATED_DECORATION) {
                continue;
            }
            let caption = described
                .map(|entry| entry.caption.as_str())
                .filter(|value| !value.trim().is_empty())
                .or_else(|| {
                    Some(alt).filter(|value| {
                        !value.trim().is_empty() && !value.trim().eq_ignore_ascii_case("image")
                    })
                })
                .map(clean_caption)
                .unwrap_or_default();
            let page = described
                .and_then(|entry| entry.page)
                .map(|page| page.saturating_add(page_offset));
            let extension = path.extension().and_then(|value| value.to_str()).unwrap_or("");
            let id = fs::read(&path)
                .ok()
                .and_then(|bytes| self.add_bytes(&bytes, extension, &caption, page).ok().flatten());
            match id {
                Some(id) => output.push_str(&format!("[图片：{caption}]<!--sag-figure:{id}-->")),
                None => output.push_str(&format!("[图片：{caption}]")),
            }
        }
        output.push_str(&markdown[last..]);
        output
    }

    fn resolve(&self, markdown: &str) -> (String, Manifest) {
        let mut located: HashMap<String, (usize, Option<u32>)> = HashMap::new();
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut cleaned = String::with_capacity(markdown.len());
        let mut page: Option<u32> = None;
        for (index, line) in markdown.split_inclusive('\n').enumerate() {
            if let Some(found) = PAGE_MARKER.captures(line) {
                page = found[1].parse().ok();
            }
            for capture in MARKER.captures_iter(line) {
                let id = capture[1].to_owned();
                *counts.entry(id.clone()).or_default() += 1;
                located.entry(id).or_insert((index + 1, page));
            }
            cleaned.push_str(&MARKER.replace_all(line, ""));
        }
        let cleaned_lines: Vec<&str> = cleaned.lines().collect();
        let state = self.state.lock().expect("figure state poisoned");
        let mut figures = vec![];
        for id in &state.order {
            let Some(entry) = state.entries.get(id) else { continue };
            let found = located.get(id).copied();
            let Some(line) = found.map(|(line, _)| line).or(entry.line) else { continue };
            if entry.line.is_none() && counts.get(id).copied().unwrap_or(0) >= REPEATED_DECORATION {
                continue;
            }
            let caption = if entry.caption.trim().is_empty() && line > 0 {
                infer_nearby_caption(&cleaned_lines, line).unwrap_or_default()
            } else {
                entry.caption.clone()
            };
            figures.push(ManifestFigure {
                id: id.clone(),
                asset: entry.asset.clone(),
                caption,
                page: entry.page.or(found.and_then(|(_, page)| page)),
                line,
            });
        }
        (cleaned, Manifest { version: MANIFEST_VERSION, figures })
    }

    /// The figures named by one part of a split document, for its cache entry.
    pub fn part_manifest(&self, markdown: &str) -> Manifest {
        self.resolve(markdown).1
    }

    /// Resolves the markers of the finished text, strips them, and writes the
    /// pending manifest. Nothing is current until [`publish`].
    pub fn finalize(&self, markdown: &str) -> Result<String> {
        let (cleaned, manifest) = self.resolve(markdown);
        let dir = figure_directory(&self.output)?;
        if manifest.figures.is_empty() && !dir.exists() {
            return Ok(cleaned);
        }
        let pending = dir.join(PENDING);
        if pending.exists() {
            fs::remove_file(&pending)?;
        }
        write_atomic(&pending, &serde_json::to_vec(&manifest)?)?;
        Ok(cleaned)
    }
}

pub fn figure_directory(output: &Path) -> Result<PathBuf> {
    let parent = output.parent().context("转换输出缺少父目录")?;
    let name = output.file_name().context("转换输出缺少文件名")?;
    let root = parent.join(FIGURE_DIRECTORY);
    if let Ok(meta) = fs::symlink_metadata(&root) {
        ensure!(
            meta.is_dir() && !meta.file_type().is_symlink(),
            "图片目录不能是符号链接"
        );
    }
    Ok(root.join(name))
}

// Only the active manifest and the assets it owns belong to a copied document.
pub(crate) fn stage_copy(from: &Path, to: &Path) -> Result<Option<(tempfile::TempDir, PathBuf)>> {
    let source = figure_directory(from)?;
    if !source.try_exists()? { return Ok(None); }
    ensure!(source.symlink_metadata()?.is_dir(), "图片目录不能是符号链接");
    let record = source.join(MANIFEST);
    if !record.try_exists()? { return Ok(None); }
    ensure!(record.symlink_metadata()?.is_file(), "图片清单不能是符号链接");
    let manifest = read_manifest(from)?.context("缺少图片清单")?;
    let dest = figure_directory(to)?;
    let parent = dest.parent().unwrap();
    fs::create_dir_all(parent)?;
    let staged = tempfile::tempdir_in(parent)?;
    fs::create_dir(staged.path().join("assets"))?;
    for figure in &manifest.figures {
        ensure!(asset_name_ok(&figure.asset), "图片路径无效");
        let file = asset_path(&source, &figure.asset);
        ensure!(file.canonicalize()? == file && file.is_file(), "图片不能是符号链接");
        fs::copy(&file, asset_path(staged.path(), &figure.asset))?;
    }
    fs::write(staged.path().join(MANIFEST), serde_json::to_vec(&manifest)?)?;
    Ok(Some((staged, dest)))
}

pub fn has_manifest(output: &Path) -> bool {
    figure_directory(output).is_ok_and(|dir| dir.join(MANIFEST).is_file())
}

pub fn read_manifest(output: &Path) -> Result<Option<Manifest>> {
    let raw = match fs::read(figure_directory(output)?.join(MANIFEST)) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    Ok(Some(serde_json::from_slice(&raw).context("图片清单格式无效")?))
}

/// Makes the manifest written by `finalize` current and drops assets it no longer names.
pub fn publish(output: &Path) -> Result<()> {
    let dir = figure_directory(output)?;
    let raw = match fs::read(dir.join(PENDING)) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let manifest: Manifest = serde_json::from_slice(&raw).context("图片清单格式无效")?;
    if manifest.figures.is_empty() {
        remove_directory(&dir);
        return Ok(());
    }
    let current = dir.join(MANIFEST);
    if cfg!(windows) && current.exists() {
        // Windows does not replace an existing file with rename.
        fs::remove_file(&current)?;
    }
    // Elsewhere rename replaces the manifest atomically, with no gap.
    fs::rename(dir.join(PENDING), current)?;
    // Pruning is housekeeping; the manifest is already current.
    prune_assets(&dir, &manifest);
    Ok(())
}

/// Forgets every figure of a converted document that is being deleted.
pub fn remove(output: &Path) {
    if let Ok(dir) = figure_directory(output) {
        remove_directory(&dir);
    }
}

fn remove_directory(dir: &Path) {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => {
            let _ = fs::remove_file(dir);
        }
        Ok(meta) if meta.is_dir() => {
            let _ = fs::remove_dir_all(dir);
        }
        _ => {}
    }
}

fn prune_assets(dir: &Path, manifest: &Manifest) {
    let keep: HashSet<&str> = manifest.figures.iter().map(|figure| figure.asset.as_str()).collect();
    let Ok(entries) = fs::read_dir(dir.join(ASSET_DIRECTORY)) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let relative = format!("{ASSET_DIRECTORY}/{name}");
        if keep.contains(relative.as_str()) || !asset_name_ok(&relative) {
            continue;
        }
        if entry.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Figures of a converted document that overlap the given 1-based line ranges.
pub fn manifest_figures(output: &Path, ranges: &[(usize, usize)]) -> Result<Vec<FigureRef>> {
    Ok(manifest_figures_with_limit(output, ranges, MAX_PER_CANDIDATE)?.into_iter().map(|(_, f)| f).collect())
}

pub(crate) fn manifest_figures_with_limit(output: &Path, ranges: &[(usize, usize)], limit: usize) -> Result<Vec<(usize, FigureRef)>> {
    let Some(manifest) = read_manifest(output)? else {
        return Ok(vec![]);
    };
    let dir = figure_directory(output)?;
    let mut figures = vec![];
    let mut seen = HashSet::new();
    let mut document_lines: Option<Vec<String>> = None;
    for figure in manifest.figures {
        let within = figure.line == 0
            || ranges.iter().any(|&(start, end)| figure.line >= start && figure.line <= end);
        if !within || !asset_name_ok(&figure.asset) || !seen.insert(figure.id.clone()) {
            continue;
        }
        let path = asset_path(&dir, &figure.asset);
        if !fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file()) {
            continue;
        }
        let mut caption = figure.caption;
        if caption.trim().is_empty() && figure.line > 0 {
            let lines = document_lines.get_or_insert_with(|| {
                if fs::metadata(output).is_ok_and(|meta| meta.len() <= MAX_CAPTION_SCAN_BYTES) {
                    fs::read_to_string(output)
                        .map(|text| text.lines().map(str::to_owned).collect())
                        .unwrap_or_default()
                } else {
                    vec![]
                }
            });
            if !lines.is_empty() {
                let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
                if let Some(inferred) = infer_nearby_caption(&refs, figure.line) {
                    caption = inferred;
                }
            }
        }
        figures.push((figure.line, FigureRef {
            id: figure.id,
            path: path.to_string_lossy().into_owned(),
            caption,
            page: figure.page,
        }));
        if figures.len() >= limit {
            break;
        }
    }
    Ok(figures)
}

/// Local images that a Markdown or HTML source file refers to inside the given 1-based line ranges.
///
/// Chunked candidate text strips image destinations so opaque paths never enter search indexes;
/// reading the cited source lines recovers those images and infers adjacent captions.
pub fn source_figures(
    document: &Path,
    ranges: &[(usize, usize)],
    converted: bool,
) -> Vec<FigureRef> {
    let Some(max_end) = ranges.iter().map(|&(_, end)| end).max().filter(|&end| end > 0) else {
        return vec![];
    };
    if !fs::metadata(document).is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_CAPTION_SCAN_BYTES) {
        return vec![];
    }
    let Ok(text) = fs::read_to_string(document) else {
        return vec![];
    };
    let parent = document.parent().unwrap_or_else(|| Path::new("."));
    let lines: Vec<&str> = text.lines().collect();
    let mut figures: Vec<FigureRef> = vec![];
    let mut seen_paths = HashSet::new();
    let mut seen_ids = HashSet::new();
    let mut fenced = false;
    let mut page: Option<u32> = None;
    for (index, line) in lines.iter().take(max_end).enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some(found) = PAGE_MARKER.captures(line) {
            page = found[1].parse().ok();
        }
        let line_no = index + 1;
        if !ranges.iter().any(|&(start, end)| line_no >= start && line_no <= end) {
            continue;
        }
        let mut found: Vec<(String, String)> = vec![];
        for capture in MARKDOWN_IMAGE.captures_iter(line) {
            found.push((capture[1].to_owned(), capture[2].to_owned()));
        }
        for capture in HTML_IMAGE.captures_iter(line) {
            found.push((String::new(), capture[1].to_owned()));
        }
        for (alt, raw) in found {
            let Some(path) = local_image_path(parent, &raw) else { continue };
            let key = path.to_string_lossy().into_owned();
            if !seen_paths.insert(key.clone()) {
                continue;
            }
            let bytes = fs::metadata(&path)
                .ok()
                .filter(|meta| meta.is_file() && meta.len() > 0 && meta.len() <= MAX_FIGURE_BYTES)
                .and_then(|_| fs::read(&path).ok());
            if converted {
                if let Some(bytes) = bytes.as_deref() {
                    if !plausible_size(bytes) {
                        continue;
                    }
                }
            }
            let id = match bytes.as_deref() {
                Some(bytes) => format!("{:x}", Sha256::digest(bytes))[..16].to_owned(),
                None => format!("{:x}", Sha256::digest(key.as_bytes()))[..16].to_owned(),
            };
            if !seen_ids.insert(id.clone()) {
                continue;
            }
            let alt_trimmed = alt.trim();
            let caption = if !alt_trimmed.is_empty() && !alt_trimmed.eq_ignore_ascii_case("image") {
                clean_caption(alt_trimmed)
            } else if let Some(inferred) = infer_nearby_caption(&lines, line_no) {
                inferred
            } else if converted {
                String::new()
            } else {
                path.file_stem()
                    .map(|value| value.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            figures.push(FigureRef { id, path: key, caption, page });
            if figures.len() >= MAX_PER_CANDIDATE {
                return figures;
            }
        }
    }
    figures
}

/// Local images that a Markdown or HTML passage refers to directly.
pub fn content_figures(document: &Path, content: &str) -> Vec<FigureRef> {
    content_figures_with_limit(document, content, MAX_PER_CANDIDATE).into_iter().map(|(_, mut figure)| {
        if figure.caption.is_empty() {
            figure.caption = Path::new(&figure.path).file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        }
        figure
    }).collect()
}

pub(crate) fn content_figures_with_limit(document: &Path, content: &str, limit: usize) -> Vec<(usize, FigureRef)> {
    let parent = document.parent().unwrap_or_else(|| Path::new("."));
    let mut figures: Vec<(usize, FigureRef)> = vec![];
    let mut seen = HashSet::new();
    let mut fenced = false;
    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let mut found: Vec<(String, String)> = vec![];
        for capture in MARKDOWN_IMAGE.captures_iter(line) {
            found.push((capture[1].to_owned(), capture[2].to_owned()));
        }
        for capture in HTML_IMAGE.captures_iter(line) {
            found.push((String::new(), capture[1].to_owned()));
        }
        for (caption, raw) in found {
            let Some(path) = local_image_path(parent, &raw) else { continue };
            let key = path.to_string_lossy().into_owned();
            if !seen.insert(key.clone()) {
                continue;
            }
            figures.push((index + 1, FigureRef {
                id: format!("{:x}", Sha256::digest(key.as_bytes()))[..16].to_owned(),
                path: key,
                caption: clean_caption(&caption),
                page: None,
            }));
            if figures.len() >= limit {
                return figures;
            }
        }
    }
    figures
}

pub(crate) fn local_image_path(parent: &Path, raw: &str) -> Option<PathBuf> {
    let raw = raw.trim().trim_matches(['<', '>']);
    let lowered = raw.to_ascii_lowercase();
    if raw.is_empty()
        || raw.starts_with('#')
        || raw.starts_with("//")
        || ["http:", "https:", "data:", "javascript:", "mailto:", "file:"]
            .iter()
            .any(|scheme| lowered.starts_with(scheme))
    {
        return None;
    }
    let raw = raw.split(['#', '?']).next().unwrap_or(raw);
    let decoded = percent_decode(raw);
    let candidate = Path::new(&decoded);
    let path = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        join_relative(parent, &decoded)
    };
    let path = path.canonicalize().ok()?;
    (path.is_file() && allowed_extension(&path)).then_some(path)
}

/// Joins a POSIX-style relative asset path (`assets/fig-...`) onto `dir` using
/// platform path components so Windows verbatim (`\\?\`) paths never contain `/`.
fn asset_path(dir: &Path, asset: &str) -> PathBuf {
    let mut path = dir.to_path_buf();
    for segment in asset.split('/') {
        if !segment.is_empty() {
            path.push(segment);
        }
    }
    path
}

/// Joins a Markdown/HTML relative image path onto `base` component-by-component
/// so Windows verbatim (`\\?\`) paths resolve `/` and `..` cleanly.
fn join_relative(base: &Path, relative: &str) -> PathBuf {
    let mut path = base.to_path_buf();
    for segment in relative.split(['/', '\\']) {
        match segment {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            part => path.push(part),
        }
    }
    path
}

fn infer_nearby_caption(lines: &[&str], line_1based: usize) -> Option<String> {
    let index = line_1based.checked_sub(1)?;
    let is_ignorable = |line: &str| {
        let trimmed = line.trim();
        trimmed.is_empty()
            || PAGE_MARKER.is_match(trimmed)
            || MARKDOWN_IMAGE.is_match(trimmed)
            || HTML_IMAGE.is_match(trimmed)
    };
    let extract = |line: &str| -> Option<String> {
        let trimmed = line
            .trim()
            .trim_start_matches('#')
            .trim()
            .trim_matches(|c| c == '*' || c == '_')
            .trim();
        if trimmed.len() > 260 || !CAPTION_LINE.is_match(trimmed) {
            return None;
        }
        let cleaned = clean_caption(trimmed);
        (!cleaned.is_empty()).then_some(cleaned)
    };
    let has_image_above = |caption_index: usize| -> bool {
        for offset in 1..=3 {
            let Some(pos) = caption_index.checked_sub(offset) else { break };
            let Some(line) = lines.get(pos) else { continue };
            let trimmed = line.trim();
            if trimmed.is_empty() || PAGE_MARKER.is_match(trimmed) {
                continue;
            }
            return MARKDOWN_IMAGE.is_match(trimmed) || HTML_IMAGE.is_match(trimmed);
        }
        false
    };
    // Datasheets often place "FIGURE N: ..." immediately above the image.
    let mut above: Option<(usize, String)> = None;
    for offset in 1..=3 {
        let Some(pos) = index.checked_sub(offset) else { break };
        let Some(line) = lines.get(pos) else { continue };
        if is_ignorable(line) {
            continue;
        }
        if let Some(caption) = extract(line) {
            above = Some((pos, caption));
        }
        break;
    }
    // Papers and articles often place "Figure N: ..." / "图 N ..." below the image.
    let mut below: Option<String> = None;
    for offset in 1..=3 {
        let Some(line) = lines.get(index + offset) else { break };
        if is_ignorable(line) {
            continue;
        }
        if let Some(caption) = extract(line) {
            below = Some(caption);
        }
        break;
    }
    match (above, below) {
        // When consecutive bottom-captioned figures appear back-to-back, the caption
        // above belongs to the preceding image, so prefer this image's own bottom caption.
        (Some((pos, _)), Some(below)) if has_image_above(pos) => Some(below),
        (Some((_, above)), _) => Some(above),
        (None, below) => below,
    }
}

/// A file a parser wrote inside `root`; only its name is trusted, never its directory.
fn exported_file(root: &Path, raw: &str) -> Option<PathBuf> {
    let decoded = percent_decode(raw.trim().trim_matches(['<', '>']));
    let name = Path::new(&decoded).file_name()?.to_owned();
    let path = root.join(name).canonicalize().ok()?;
    (path.starts_with(root) && path.is_file() && allowed_extension(&path)).then_some(path)
}

/// Docling names exported pictures `image_<index>_<sha256>.<ext>`.
fn path_hash(path: &Path) -> Option<&str> {
    path.file_stem()?.to_str()?.rsplit('_').next()
}

fn read_catalog(root: &Path) -> HashMap<String, CatalogFigure> {
    let Ok(raw) = fs::read(root.join(CATALOG_FILE)) else {
        return HashMap::new();
    };
    serde_json::from_slice::<Catalog>(&raw)
        .map(|catalog| {
            catalog.figures.into_iter().map(|figure| (figure.hash.clone(), figure)).collect()
        })
        .unwrap_or_default()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_value(bytes[index + 1]), hex_value(bytes[index + 2])) {
                out.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    (byte as char).to_digit(16).map(|value| value as u8)
}

fn clean_caption(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()
}

fn asset_name_ok(value: &str) -> bool {
    ASSET_NAME.is_match(value)
}

/// The canonical extension of a picture the answer view can display.
pub fn asset_extension(path: &Path) -> Option<&'static str> {
    normalize_extension(path.extension()?.to_str()?)
}

fn normalize_extension(value: &str) -> Option<&'static str> {
    match value.trim_start_matches('.').to_ascii_lowercase().as_str() {
        "png" => Some("png"),
        "jpg" | "jpeg" => Some("jpg"),
        "gif" => Some("gif"),
        "webp" => Some("webp"),
        "svg" => Some("svg"),
        _ => None,
    }
}

fn allowed_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| IMAGE_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(value)))
}

/// Icons and divider rules are not evidence; unreadable headers get the benefit of the doubt.
fn plausible_size(bytes: &[u8]) -> bool {
    match image_dimensions(bytes) {
        Some((width, height)) => {
            width >= MIN_SIDE
                && height >= MIN_SIDE
                && width.max(height) <= width.min(height).saturating_mul(MAX_ASPECT)
        }
        None => true,
    }
}

fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() > 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        return Some((width, height));
    }
    if bytes.len() > 10 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        let width = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
        let height = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
        return Some((width, height));
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut index = 2;
        while index + 9 < bytes.len() {
            if bytes[index] != 0xFF {
                index += 1;
                continue;
            }
            let marker = bytes[index + 1];
            if marker == 0xFF {
                index += 1;
                continue;
            }
            if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                let height = u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]) as u32;
                let width = u16::from_be_bytes([bytes[index + 7], bytes[index + 8]]) as u32;
                return Some((width, height));
            }
            if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
                index += 2;
                continue;
            }
            let length = u16::from_be_bytes([bytes[index + 2], bytes[index + 3]]) as usize;
            index += 2 + length.max(2);
        }
    }
    None
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path.parent().context("图片路径缺少父目录")?;
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

pub const SNAPSHOT_DIRECTORY: &str = "figures";

/// Removes figure markers from text, leaving the surrounding Markdown intact.
pub fn strip_markers(text: &str) -> String {
    MARKER.replace_all(text, "").into_owned()
}

/// Copies a figure into the app data directory, so a saved conversation keeps
/// showing it after its source document is converted again or removed.
pub fn snapshot(data_dir: &Path, figure: &FigureRef) -> Option<FigureRef> {
    let source = Path::new(&figure.path);
    let extension = normalize_extension(source.extension()?.to_str()?)?;
    let meta = fs::metadata(source).ok()?;
    if !meta.is_file() || meta.len() > MAX_FIGURE_BYTES {
        return None;
    }
    let bytes = fs::read(source).ok()?;
    let name = format!("{}.{extension}", &format!("{:x}", Sha256::digest(&bytes))[..32]);
    let target = data_dir.join(SNAPSHOT_DIRECTORY).join(name);
    if !target.is_file() {
        write_atomic(&target, &bytes).ok()?;
    }
    Some(FigureRef { path: target.to_string_lossy().into_owned(), ..figure.clone() })
}

/// The canonical path of a private snapshot, if `path` really is one.
pub fn snapshot_path(data_dir: &Path, path: &Path) -> Option<PathBuf> {
    let root = data_dir.join(SNAPSHOT_DIRECTORY).canonicalize().ok()?;
    let path = path.canonicalize().ok()?;
    (path.starts_with(&root) && path.is_file()).then_some(path)
}

pub fn clear_snapshots(data_dir: &Path) {
    remove_directory(&data_dir.join(SNAPSHOT_DIRECTORY));
}

/// Drops private snapshots no remaining conversation refers to.
pub fn retain_snapshots(data_dir: &Path, keep: &HashSet<PathBuf>) {
    let dir = data_dir.join(SNAPSHOT_DIRECTORY);
    let Ok(entries) = fs::read_dir(&dir) else { return };
    // An answer still being written stores its snapshots before the conversation
    // row; a grace period keeps a concurrent cleanup from deleting them.
    let cutoff = std::time::SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(600));
    for entry in entries.flatten() {
        let path = entry.path();
        if cutoff.is_some_and(|cutoff| {
            entry.metadata().and_then(|meta| meta.modified()).is_ok_and(|modified| modified > cutoff)
        }) {
            continue;
        }
        let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
        if !keep.contains(&path) && !keep.contains(&canonical) {
            let _ = fs::remove_file(path);
        }
    }
}

/// A header-only PNG: enough for size checks, distinct per `salt`.
#[cfg(test)]
pub(crate) fn test_png(width: u32, height: u32, salt: u8) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&13u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&[8, 2, 0, 0, 0, salt, salt, salt, salt]);
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(dir: &tempfile::TempDir) -> PathBuf {
        let output = dir.path().join(".sag-converted/report.pdf.md");
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        output
    }

    #[test]
    fn collector_dedupes_assets_and_ignores_tiny_or_stretched_images() {
        let dir = tempfile::tempdir().unwrap();
        let output = output(&dir);
        let collector = FigureCollector::new(&output).unwrap();
        let big = test_png(300, 200, 1);
        let id = collector.add_bytes(&big, "png", "Figure one", Some(3)).unwrap().unwrap();
        assert_eq!(collector.add_bytes(&big, "PNG", "Duplicate", None).unwrap().unwrap(), id);
        assert!(collector.add_bytes(&test_png(20, 20, 2), "png", "icon", None).unwrap().is_none());
        assert!(collector.add_bytes(&test_png(900, 60, 3), "png", "rule", None).unwrap().is_none());
        assert!(collector.add_bytes(&big, "exe", "payload", None).unwrap().is_none());
        assert!(collector.add_bytes(&[], "png", "empty", None).unwrap().is_none());
        let asset = figure_directory(&output).unwrap().join(format!("assets/fig-{id}.png"));
        assert_eq!(fs::read(asset).unwrap(), big);
    }

    #[test]
    fn markers_become_lines_and_pages_and_publish_replaces_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let output = output(&dir);
        let collector = FigureCollector::new(&output).unwrap();
        let id = collector
            .add_bytes(&test_png(300, 200, 1), "png", "  Figure\none ", None)
            .unwrap()
            .unwrap();
        let text = format!("intro\n<!-- source-page:7 -->\n\n[图片：Figure one]<!--sag-figure:{id}-->\nafter\n");
        let cleaned = collector.finalize(&text).unwrap();
        assert!(!cleaned.contains("sag-figure"));
        assert_eq!(cleaned.lines().count(), text.lines().count());
        assert!(read_manifest(&output).unwrap().is_none(), "nothing is current before publish");
        publish(&output).unwrap();
        let manifest = read_manifest(&output).unwrap().unwrap();
        assert_eq!(manifest.figures.len(), 1);
        assert_eq!(manifest.figures[0].line, 4);
        assert_eq!(manifest.figures[0].page, Some(7));
        assert_eq!(manifest.figures[0].caption, "Figure one");
        assert!(!figure_directory(&output).unwrap().join(PENDING).exists());
    }

    #[test]
    fn publish_prunes_assets_the_new_manifest_no_longer_names() {
        let dir = tempfile::tempdir().unwrap();
        let output = output(&dir);
        let collector = FigureCollector::new(&output).unwrap();
        let first = collector.add_bytes(&test_png(300, 200, 1), "png", "A", None).unwrap().unwrap();
        let second = collector.add_bytes(&test_png(300, 200, 2), "png", "B", None).unwrap().unwrap();
        collector
            .finalize(&format!("a<!--sag-figure:{first}-->\nb<!--sag-figure:{second}-->"))
            .unwrap();
        publish(&output).unwrap();
        let figures = figure_directory(&output).unwrap();
        assert!(figures.join(format!("assets/fig-{second}.png")).is_file());

        let next = FigureCollector::new(&output).unwrap();
        let kept = next.add_bytes(&test_png(300, 200, 1), "png", "A", None).unwrap().unwrap();
        assert_eq!(kept, first);
        next.finalize(&format!("only<!--sag-figure:{kept}-->")).unwrap();
        publish(&output).unwrap();
        assert!(figures.join(format!("assets/fig-{first}.png")).is_file());
        assert!(!figures.join(format!("assets/fig-{second}.png")).exists());

        let empty = FigureCollector::new(&output).unwrap();
        empty.finalize("plain text").unwrap();
        publish(&output).unwrap();
        assert!(!figures.exists(), "a document without figures keeps no directory");
    }

    #[test]
    fn a_document_that_never_had_figures_gets_no_directory() {
        let dir = tempfile::tempdir().unwrap();
        let output = output(&dir);
        let collector = FigureCollector::new(&output).unwrap();
        assert_eq!(collector.finalize("body\n<!--sag-figure:missing-->").unwrap(), "body\n");
        publish(&output).unwrap();
        assert!(!figure_directory(&output).unwrap().exists());
    }

    #[test]
    fn repeated_page_furniture_is_dropped_but_document_images_stay() {
        let dir = tempfile::tempdir().unwrap();
        let output = output(&dir);
        let collector = FigureCollector::new(&output).unwrap();
        let logo = collector.add_bytes(&test_png(300, 200, 1), "png", "Logo", None).unwrap().unwrap();
        let photo = collector
            .add_document_image(&test_png(300, 200, 2), "png", "photo")
            .unwrap()
            .unwrap();
        let text = format!(
            "p1 <!--sag-figure:{logo}-->\np2 <!--sag-figure:{logo}-->\np3 <!--sag-figure:{logo}-->\n"
        );
        collector.finalize(&text).unwrap();
        publish(&output).unwrap();
        let manifest = read_manifest(&output).unwrap().unwrap();
        assert_eq!(manifest.figures.iter().map(|figure| figure.id.as_str()).collect::<Vec<_>>(), [photo.as_str()]);
        assert_eq!(manifest.figures[0].line, 0);
    }

    #[test]
    fn manifest_figures_follow_candidate_lines_and_document_images_always_apply() {
        let dir = tempfile::tempdir().unwrap();
        let output = output(&dir);
        let collector = FigureCollector::new(&output).unwrap();
        let first = collector.add_bytes(&test_png(300, 200, 1), "png", "First", Some(1)).unwrap().unwrap();
        let second = collector.add_bytes(&test_png(300, 200, 2), "png", "Second", Some(9)).unwrap().unwrap();
        collector.add_document_image(&test_png(300, 200, 3), "png", "Whole").unwrap().unwrap();
        collector
            .finalize(&format!("a\n<!--sag-figure:{first}-->\nc\nd\n<!--sag-figure:{second}-->\n"))
            .unwrap();
        publish(&output).unwrap();
        let near = manifest_figures(&output, &[(1, 3)]).unwrap();
        assert_eq!(near.iter().map(|figure| figure.caption.as_str()).collect::<Vec<_>>(), ["First", "Whole"]);
        assert_eq!(near[0].page, Some(1));
        assert!(Path::new(&near[0].path).is_file());
        let far = manifest_figures(&output, &[(9, 9)]).unwrap();
        assert_eq!(far.iter().map(|figure| figure.caption.as_str()).collect::<Vec<_>>(), ["Whole"]);
        assert!(manifest_figures(&dir.path().join(".sag-converted/other.md"), &[(1, 9)]).unwrap().is_empty());
    }

    #[test]
    fn localize_images_uses_the_parser_catalog_and_page_offset() {
        let dir = tempfile::tempdir().unwrap();
        let output = output(&dir);
        let staging = dir.path().join("work space/figures");
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("image_000000_aaaa.png"), test_png(300, 200, 1)).unwrap();
        fs::write(staging.join("image_000001_bbbb.png"), test_png(300, 200, 2)).unwrap();
        fs::write(
            staging.join("figures.json"),
            r#"{"figures":[{"hash":"aaaa","caption":"收入趋势","page":3,"repeats":1},{"hash":"bbbb","caption":"","page":1,"repeats":4}]}"#,
        )
        .unwrap();
        let markdown = "前文\n\n![Image](sagfig/image_000000_aaaa.png)\n\n![Image](sagfig/image_000001_bbbb.png)\n\n![外链](https://example.com/a.png)\n";
        let collector = FigureCollector::new(&output).unwrap();
        let localized = collector.localize_images(markdown, &staging, 49);
        assert!(localized.contains("[图片：收入趋势]<!--sag-figure:"));
        assert!(!localized.contains("sagfig/"), "exported links never survive: {localized}");
        assert!(localized.contains("![外链](https://example.com/a.png)"));
        assert_eq!(localized.matches("sag-figure:").count(), 1, "repeated logos are dropped");
        collector.finalize(&localized).unwrap();
        publish(&output).unwrap();
        let manifest = read_manifest(&output).unwrap().unwrap();
        assert_eq!(manifest.figures.len(), 1);
        assert_eq!(manifest.figures[0].caption, "收入趋势");
        assert_eq!(manifest.figures[0].page, Some(52));
    }

    #[test]
    fn localize_images_without_a_catalog_keeps_alt_text_and_never_trusts_directories() {
        let dir = tempfile::tempdir().unwrap();
        let output = output(&dir);
        let staging = dir.path().join("figures");
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("image_000000_cccc.png"), test_png(300, 200, 4)).unwrap();
        fs::write(dir.path().join("secret.png"), test_png(300, 200, 5)).unwrap();
        let markdown = format!(
            "![架构图](image_000000_cccc.png)\n![Image](../secret.png)\n![Image]({}/image_000000_cccc.png)",
            staging.display()
        );
        let collector = FigureCollector::new(&output).unwrap();
        let localized = collector.localize_images(&markdown, &staging, 0);
        assert!(localized.starts_with("[图片：架构图]<!--sag-figure:"));
        assert!(localized.contains("![Image](../secret.png)"), "{localized}");
        assert_eq!(localized.matches("sag-figure:").count(), 2);
    }

    #[test]
    fn registering_a_cached_manifest_skips_missing_assets_and_unsafe_names() {
        let dir = tempfile::tempdir().unwrap();
        let output = output(&dir);
        let first = FigureCollector::new(&output).unwrap();
        let id = first.add_bytes(&test_png(300, 200, 1), "png", "Kept", None).unwrap().unwrap();
        let manifest = Manifest {
            version: 1,
            figures: vec![
                ManifestFigure { id: id.clone(), asset: format!("assets/fig-{id}.png"), caption: "Kept".into(), page: Some(2), line: 0 },
                ManifestFigure { id: "gone".into(), asset: "assets/fig-0000000000000000.png".into(), ..Default::default() },
                ManifestFigure { id: "evil".into(), asset: "../../outside.png".into(), ..Default::default() },
            ],
        };
        let fresh = FigureCollector::new(&output).unwrap();
        fresh.register_manifest(&manifest);
        fresh.finalize(&format!("x<!--sag-figure:{id}--><!--sag-figure:gone--><!--sag-figure:evil-->")).unwrap();
        publish(&output).unwrap();
        let listed = read_manifest(&output).unwrap().unwrap();
        assert_eq!(listed.figures.len(), 1);
        assert_eq!(listed.figures[0].page, Some(2));
    }

    #[test]
    fn markdown_content_images_skip_external_missing_and_code_fences() {
        let dir = tempfile::tempdir().unwrap();
        let document = dir.path().join("guide.md");
        fs::write(&document, "").unwrap();
        fs::create_dir_all(dir.path().join("img")).unwrap();
        fs::write(dir.path().join("img/logo.png"), b"png").unwrap();
        let content = "![Logo](img/logo.png)\n![Web](https://example.com/a.png)\n![Missing](img/missing.png)\n```\n![Code](img/logo.png)\n```\n<img src='img/logo.png'>";
        let figures = content_figures(&document, content);
        assert_eq!(figures.len(), 1);
        assert_eq!(figures[0].caption, "Logo");
        assert_eq!(Path::new(&figures[0].path), dir.path().join("img/logo.png").canonicalize().unwrap());
    }

    #[test]
    fn content_images_decode_escapes_and_reject_unsupported_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let document = dir.path().join("guide.md");
        fs::write(&document, "").unwrap();
        fs::write(dir.path().join("图.png"), b"png").unwrap();
        fs::write(dir.path().join("payload.exe"), b"no").unwrap();
        let figures = content_figures(&document, "![x](%E5%9B%BE.png#w=200)\n![y](payload.exe)\n![z](%ZZ.png)");
        assert_eq!(figures.len(), 1);
        assert!(figures[0].path.ends_with("图.png"));
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("%E4%B8%AD%"), "中%");
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_figure_directory_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let output = output(&dir);
        std::os::unix::fs::symlink(dir.path().join("elsewhere"), output.parent().unwrap().join(FIGURE_DIRECTORY)).unwrap();
        assert!(FigureCollector::new(&output).is_err());
        assert!(read_manifest(&output).is_err());
    }

    #[test]
    fn image_dimensions_read_png_jpeg_and_gif_headers() {
        assert_eq!(image_dimensions(&test_png(300, 200, 0)), Some((300, 200)));
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[0x2C, 0x01, 0xC8, 0x00, 0, 0, 0, 0]);
        assert_eq!(image_dimensions(&gif), Some((300, 200)));
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        jpeg.extend_from_slice(b"JFIF\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00");
        jpeg.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0xC8, 0x01, 0x2C, 0x03]);
        jpeg.extend_from_slice(&[0; 12]);
        assert_eq!(image_dimensions(&jpeg), Some((300, 200)));
        assert_eq!(image_dimensions(b"not an image"), None);
    }

    #[test]
    fn retaining_snapshots_drops_copies_no_conversation_cites() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let snapshot_dir = data.join(SNAPSHOT_DIRECTORY);
        fs::create_dir_all(&snapshot_dir).unwrap();
        for name in ["keep.png", "drop.png"] {
            let path = snapshot_dir.join(name);
            fs::write(&path, b"png").unwrap();
            let file = fs::File::options().write(true).open(&path).unwrap();
            let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
            file.set_times(fs::FileTimes::new().set_modified(old)).unwrap();
        }
        let keep: HashSet<PathBuf> = [snapshot_dir.join("keep.png")].into_iter().collect();
        retain_snapshots(data, &keep);
        assert!(snapshot_dir.join("keep.png").is_file());
        assert!(!snapshot_dir.join("drop.png").exists());
    }

    #[test]
    fn snapshots_copy_figures_into_the_data_directory_once() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let source = dir.path().join("figure.png");
        fs::write(&source, test_png(300, 200, 1)).unwrap();
        let figure = FigureRef {
            id: "a".into(),
            path: source.to_string_lossy().into_owned(),
            caption: "Chart".into(),
            page: Some(2),
        };
        let first = snapshot(&data, &figure).unwrap();
        assert_eq!(first, snapshot(&data, &figure).unwrap());
        assert_eq!((first.caption.as_str(), first.page), ("Chart", Some(2)));
        assert_ne!(first.path, figure.path);
        assert!(snapshot_path(&data, Path::new(&first.path)).is_some());
        assert!(snapshot_path(&data, &source).is_none());
        assert!(snapshot_path(&data, &data.join("figures/../../figure.png")).is_none());
        fs::remove_file(&source).unwrap();
        assert!(Path::new(&first.path).is_file(), "the copy outlives the original");
        let missing = FigureRef { path: dir.path().join("missing.png").to_string_lossy().into_owned(), ..figure };
        assert!(snapshot(&data, &missing).is_none());
        clear_snapshots(&data);
        assert!(!data.join("figures").exists());
    }

    #[test]
    fn canonicalized_paths_work_for_manifest_and_content_figures() {
        let dir = tempfile::tempdir().unwrap();
        let converted = dir.path().join(".sag-converted");
        fs::create_dir_all(&converted).unwrap();
        // On Windows, canonicalize() produces a verbatim `\\?\` path where `/` fails Win32 calls.
        let output = converted.canonicalize().unwrap().join("report.pdf.md");
        let collector = FigureCollector::new(&output).unwrap();
        let id = collector
            .add_bytes(&test_png(300, 200, 9), "png", "", Some(4))
            .unwrap()
            .unwrap();
        let markdown = format!(
            "FIGURE 15-1: EUSART TRANSMIT BLOCK DIAGRAM\n\n![](images/page_1.jpg)<!--sag-figure:{id}-->\n\nBody text\n"
        );
        let cleaned = collector.finalize(&markdown).unwrap();
        fs::write(&output, &cleaned).unwrap();
        publish(&output).unwrap();

        let listed = manifest_figures(&output, &[(1, 5)]).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].caption, "FIGURE 15-1: EUSART TRANSMIT BLOCK DIAGRAM");
        assert!(Path::new(&listed[0].path).is_file());
        #[cfg(windows)]
        assert!(
            !listed[0].path.contains('/'),
            "resolved asset path uses native separators: {}",
            listed[0].path
        );

        // Existing manifests with empty captions also recover adjacent figure headings from the document.
        let mut empty_caption = read_manifest(&output).unwrap().unwrap();
        empty_caption.figures[0].caption.clear();
        fs::write(
            figure_directory(&output).unwrap().join(MANIFEST),
            serde_json::to_vec(&empty_caption).unwrap(),
        )
        .unwrap();
        let recovered = manifest_figures(&output, &[(3, 3)]).unwrap();
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].caption, "FIGURE 15-1: EUSART TRANSMIT BLOCK DIAGRAM");

        // Cached part restoration also succeeds with canonicalized verbatim paths.
        let fresh = FigureCollector::new(&output).unwrap();
        fresh.register_manifest(&empty_caption);
        fresh.finalize(&format!("x\n<!--sag-figure:{id}-->\n")).unwrap();
        publish(&output).unwrap();
        assert_eq!(read_manifest(&output).unwrap().unwrap().figures.len(), 1);

        // Relative Markdown images (including `../`) resolve cleanly under canonicalized paths.
        let sub = dir.path().join("docs").join("sub");
        let img = dir.path().join("docs").join("img");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir_all(&img).unwrap();
        let doc = sub.canonicalize().unwrap().join("guide.md");
        fs::write(&doc, "").unwrap();
        fs::write(img.join("diagram.png"), b"png").unwrap();
        let found = content_figures(&doc, "![Diagram](../img/diagram.png)");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].caption, "Diagram");
    }

    #[test]
    fn source_figures_recover_images_and_captions_from_cited_line_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let converted = dir.path().join(".sag-converted");
        let assets = converted.join(".sag-mineru-assets/pkg/images");
        fs::create_dir_all(&assets).unwrap();
        let fig_bytes = test_png(400, 300, 7);
        let tiny_bytes = test_png(16, 16, 8);
        fs::write(assets.join("page_591_image_10.png"), &fig_bytes).unwrap();
        fs::write(assets.join("tiny_icon.png"), &tiny_bytes).unwrap();
        let doc = converted.join("book.pdf.md");
        fs::write(
            &doc,
            concat!(
                "<!-- source-page:555 -->\n",
                "Intro text about Fig. 18.40.\n",
                "\n",
                "![](.sag-mineru-assets/pkg/images/page_591_image_10.png)\n",
                "\n",
                "Figure 18.40 NMOS drivers.\n",
                "\n",
                "![](.sag-mineru-assets/pkg/images/tiny_icon.png)\n",
                "\n",
                "```\n",
                "![](.sag-mineru-assets/pkg/images/page_591_image_10.png)\n",
                "```\n",
            ),
        )
        .unwrap();

        let found = source_figures(&doc, &[(2, 9)], true);
        assert_eq!(found.len(), 1, "tiny icons are skipped for converted documents: {found:?}");
        assert_eq!(found[0].caption, "Figure 18.40 NMOS drivers.");
        assert_eq!(found[0].page, Some(555));
        let expected_id = format!("{:x}", Sha256::digest(&fig_bytes))[..16].to_owned();
        assert_eq!(found[0].id, expected_id);

        assert!(source_figures(&doc, &[(10, 12)], true).is_empty(), "fenced code images are skipped");
    }
}
