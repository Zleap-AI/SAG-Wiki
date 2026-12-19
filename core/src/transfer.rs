//! Cross-computer knowledge base export and import.
//!
//! `export` packages a consistent snapshot of the SQLite index, the chat
//! attachments and, optionally, the original documents and API credentials into
//! a single ZIP archive. `import` restores such an archive into an empty data
//! directory and rewrites every stored absolute path to the new locations, so
//! the existing index stays valid without re-indexing.

use anyhow::{bail, ensure, Context, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use sag_protocol::types::{ConversionStorage, Settings};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::{Component, Path, PathBuf};

const FORMAT_VERSION: u32 = 1;
const MANIFEST_NAME: &str = "manifest.json";
const DATA_PREFIX: &str = "data/";
const FILES_PREFIX: &str = "files/";
const SQLITE: &str = "sag.sqlite";
const CREDENTIALS: &str = "credentials.json";
const HTTP_API: &str = "http-api.json";
const ATTACHMENTS: &str = sag_protocol::photo::ATTACHMENT_DIRECTORY;
const OUTPUT_DIRECTORY: &str = crate::docling::OUTPUT_DIRECTORY;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportOptions {
    /// Bundle the original documents referenced by the index.
    pub include_files: bool,
    /// Bundle `credentials.json` and `http-api.json` (API keys).
    pub include_secrets: bool,
    /// Bundle cached document conversion outputs.
    pub include_converted: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self { include_files: true, include_secrets: false, include_converted: false }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub created_at: i64,
    pub source_data_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_data_dir_alias: Option<String>,
    pub includes_files: bool,
    pub includes_secrets: bool,
    pub includes_converted: bool,
    /// Number of valid cached conversions on the source computer.
    #[serde(default)]
    pub conversions: usize,
    pub conversion_storage: ConversionStorage,
    pub roots: Vec<ManifestRoot>,
    pub entries: Vec<ManifestEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManifestRoot {
    /// Absolute root path on the source computer.
    pub source: String,
    pub name: String,
    /// Single directory name under `files/` for this root; empty when original files are not bundled.
    #[serde(default)]
    pub archive: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExportSummary {
    pub output: String,
    pub roots: usize,
    pub files: usize,
    /// Number of API credential files actually present in the archive.
    pub secrets: usize,
    pub archive_bytes: u64,
    pub includes_files: bool,
    pub includes_converted: bool,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ImportOptions {
    /// Target data directory. It must not exist or be an empty folder.
    pub data_dir: PathBuf,
    /// Where bundled original documents are restored. Required when the archive contains files.
    pub files_dir: Option<PathBuf>,
    /// Restore credentials carried by the archive. Without it they are skipped.
    pub include_secrets: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ImportSummary {
    pub data_dir: String,
    pub roots: usize,
    pub files: usize,
    pub files_dir: Option<String>,
    pub restored_secrets: bool,
    pub skipped_secrets: bool,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ArchiveRoot {
    pub name: String,
    pub source: String,
    /// Directory name under `files/` in the archive; empty without original files.
    pub archive: String,
    pub files: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct ArchiveInfo {
    pub roots: Vec<ArchiveRoot>,
    pub files: usize,
    pub secrets: usize,
    pub conversions: usize,
    pub includes_files: bool,
    pub includes_converted: bool,
    pub created_at: i64,
    pub archive_bytes: u64,
}

/// Read an archive's manifest and structure without extracting or changing anything.
pub fn inspect(archive: &Path) -> Result<ArchiveInfo> {
    let archive = absolute(archive)?;
    let archive = archive.canonicalize().with_context(|| format!("无法打开归档：{}", archive.display()))?;
    ensure!(archive.is_file(), "归档不是文件：{}", archive.display());
    let file = File::open(&archive).context("无法打开归档")?;
    let mut zip = zip::ZipArchive::new(file).context("不是有效的 ZIP 归档")?;
    let manifest = read_manifest(&mut zip)?;
    validate_archive(&mut zip, &manifest)?;
    let secrets = manifest
        .entries
        .iter()
        .filter(|entry| entry.path == format!("data/{CREDENTIALS}") || entry.path == format!("data/{HTTP_API}"))
        .count();
    let roots = manifest
        .roots
        .iter()
        .map(|root| {
            let prefix = format!("{FILES_PREFIX}{}/", root.archive);
            let files = if root.archive.is_empty() {
                0
            } else {
                manifest.entries.iter().filter(|entry| entry.path.starts_with(&prefix)).count()
            };
            ArchiveRoot { name: root.name.clone(), source: root.source.clone(), archive: root.archive.clone(), files }
        })
        .collect::<Vec<_>>();
    Ok(ArchiveInfo {
        roots,
        files: manifest.entries.iter().filter(|entry| entry.path.starts_with(FILES_PREFIX)).count(),
        secrets,
        conversions: manifest.conversions,
        includes_files: manifest.includes_files,
        includes_converted: manifest.includes_converted,
        created_at: manifest.created_at,
        archive_bytes: fs::metadata(&archive)?.len(),
    })
}

/// Default archive file name with a local timestamp.
pub fn default_export_file_name() -> String {
    format!("sag-export-{}.zip", chrono::Local::now().format("%Y%m%d-%H%M%S"))
}

#[derive(Clone, Debug)]
struct RootPair {
    old_text: String,
    old_path: PathBuf,
    new_text: String,
    new_path: PathBuf,
}

struct Remap {
    old_data: Vec<PathBuf>,
    new_data: PathBuf,
    roots: Vec<RootPair>,
    converted_buckets: bool,
}

/// `Path::join("")` appends a trailing separator on Windows; keep exact root
/// and data-directory paths unchanged instead of adding one.
fn remap_join(base: &Path, relative: &Path) -> PathBuf {
    if relative.as_os_str().is_empty() {
        base.to_path_buf()
    } else {
        base.join(relative)
    }
}

impl Remap {
    fn map(&self, path: &Path) -> Option<PathBuf> {
        for root in &self.roots {
            if let Ok(relative) = path.strip_prefix(&root.old_path) {
                return Some(remap_join(&root.new_path, relative));
            }
        }
        for old_data in &self.old_data {
            if let Ok(relative) = path.strip_prefix(old_data) {
                if self.converted_buckets {
                    if let Ok(rest) = relative.strip_prefix(OUTPUT_DIRECTORY) {
                        if let Some(first) = rest.components().next() {
                            let name = first.as_os_str().to_string_lossy();
                            for root in &self.roots {
                                if crate::store::hash(root.old_text.as_bytes()).as_str() == name.as_ref() {
                                    let new_hash = crate::store::hash(root.new_text.as_bytes());
                                    let tail = rest.strip_prefix(first).ok()?;
                                    let bucket = self.new_data.join(OUTPUT_DIRECTORY).join(new_hash);
                                    return Some(remap_join(&bucket, tail));
                                }
                            }
                        }
                    }
                }
                return Some(remap_join(&self.new_data, relative));
            }
        }
        None
    }
}

fn absolute(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

fn is_regular(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|metadata| metadata.file_type().is_file())
}

fn safe_component(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':', '\0'])
}

/// Case-insensitive on Windows because the filesystem is; the archive was
/// written by `export`, which sanitizes names itself.
fn archive_dir_name(name: &str, used: &mut BTreeSet<String>) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let base = if trimmed.is_empty() { "root".to_owned() } else { trimmed.to_owned() };
    let mut candidate = base.clone();
    let mut index = 2;
    while !used.insert(candidate.clone()) {
        candidate = format!("{base}-{index}");
        index += 1;
    }
    candidate
}

fn relative_zip_path(relative: &Path) -> Result<String> {
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str().context("路径包含不支持的字符")?.to_owned()),
            _ => bail!("路径格式无效：{}", relative.display()),
        }
    }
    Ok(parts.join("/"))
}

fn walk_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(dir).follow_links(false).into_iter() {
        let entry = entry.with_context(|| format!("无法读取目录：{}", dir.display()))?;
        if entry.file_type().is_symlink() {
            continue;
        }
        if entry.file_type().is_file() {
            files.push(entry.path().to_path_buf());
        }
    }
    files.sort();
    Ok(files)
}

fn read_settings_from(db: &Connection) -> Result<Settings> {
    let value: Option<String> = db
        .query_row("SELECT value FROM preferences WHERE id=1", [], |row| row.get(0))
        .optional()?;
    Ok(match value {
        Some(text) => serde_json::from_str(&text).context("设置数据无效")?,
        None => Settings::default(),
    })
}

fn table_exists(db: &Connection, name: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [name],
        |row| row.get(0),
    )?)
}

fn table_column(db: &Connection, table: &str, column: &str) -> Result<Vec<String>> {
    if !table_exists(db, table)? {
        return Ok(Vec::new());
    }
    let mut query = db.prepare(&format!("SELECT {column} FROM {table} WHERE {column} IS NOT NULL"))?;
    let rows = query.query_map([], |row| row.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

struct SourceEntry {
    archive: String,
    source: PathBuf,
    size: u64,
}

struct ExportCollector {
    entries: Vec<SourceEntry>,
    names: BTreeSet<String>,
    warnings: Vec<String>,
}

impl ExportCollector {
    fn push(&mut self, archive: String, source: PathBuf, size: u64) -> Result<()> {
        ensure!(self.names.insert(archive.clone()), "导出条目冲突：{archive}");
        self.entries.push(SourceEntry { archive, source, size });
        Ok(())
    }
}

fn write_source<W: Write + Seek>(zip: &mut zip::ZipWriter<W>, archive: &str, source: &Path, size: u64) -> Result<ManifestEntry> {
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(size >= u32::MAX as u64);
    zip.start_file(archive, options)?;
    let mut file = File::open(source).with_context(|| format!("无法读取文件：{}", source.display()))?;
    let mut hash = Sha256::new();
    let mut written = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        zip.write_all(&buffer[..count])?;
        written += count as u64;
    }
    Ok(ManifestEntry {
        path: archive.to_owned(),
        size: written,
        sha256: format!("{:x}", hash.finalize()),
    })
}

pub fn export(data: &Path, output: &Path, options: &ExportOptions) -> Result<ExportSummary> {
    let raw_data = absolute(data)?;
    let data = raw_data.canonicalize().with_context(|| format!("无法读取数据目录：{}", data.display()))?;
    ensure!(data.is_dir(), "数据目录不存在：{}", data.display());
    let database = data.join(SQLITE);
    ensure!(is_regular(&database), "数据目录缺少数据库文件：{}", database.display());

    let output = absolute(output)?;
    let file_name = output.file_name().context("无效的输出路径")?.to_os_string();
    let parent = output.parent().context("无效的输出路径")?;
    fs::create_dir_all(parent).context("无法创建输出目录")?;
    let parent = parent.canonicalize()?;
    ensure!(!parent.starts_with(&data), "导出文件不能位于数据目录内");
    let output = parent.join(file_name);
    ensure!(!output.try_exists().unwrap_or(false), "目标文件已存在：{}", output.display());

    // VACUUM INTO produces a consistent single-file snapshot without stopping a
    // running service or blocking its WAL writers.
    let snapshot_dir = tempfile::tempdir().context("无法创建临时目录")?;
    let snapshot = snapshot_dir.path().join(SQLITE);
    {
        let db = Connection::open(&database).context("无法打开数据库")?;
        db.execute("VACUUM INTO ?1", [crate::store::path_text(&snapshot)?]).context("无法创建数据库快照")?;
    }

    let mut collector = ExportCollector { entries: Vec::new(), names: BTreeSet::new(), warnings: Vec::new() };
    let mut manifest_roots = Vec::new();
    let (settings, roots, documents, conversions, notes) = {
        let db = Connection::open_with_flags(&snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let settings = read_settings_from(&db)?;
        let mut query = db.prepare("SELECT path, name FROM roots ORDER BY rowid")?;
        let roots = query
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let documents = table_column(&db, "documents", "path")?;
        let conversions = table_column(&db, "conversions", "source")?;
        let notes = table_column(&db, "notes", "path")?;
        (settings, roots, documents, conversions, notes)
    };

    let library_converted = options.include_converted && matches!(settings.conversion_storage, ConversionStorage::Library);
    if options.include_converted && matches!(settings.conversion_storage, ConversionStorage::Custom { .. }) {
        collector.warnings.push("自定义转换目录中的转换缓存不支持导出，导入后会重新生成".into());
    }
    let mut used_names = BTreeSet::new();

    for (root_path, name) in &roots {
        let archive = if options.include_files { archive_dir_name(name, &mut used_names) } else { String::new() };
        let root = Path::new(root_path);
        if !archive.is_empty() {
            let mut candidates = BTreeSet::new();
            for item in documents.iter().chain(conversions.iter()).chain(notes.iter()) {
                let candidate = Path::new(item);
                if candidate.starts_with(root) && !crate::docling::in_output(candidate) {
                    candidates.insert(item.clone());
                }
            }
            // Library-mode conversion outputs live inside the folder tree.
            let converted_dir = root.join(OUTPUT_DIRECTORY);
            if library_converted && converted_dir.is_dir() && !converted_dir.is_symlink() {
                for file in walk_files(&converted_dir)? {
                    let relative = file.strip_prefix(root).context("转换缓存路径无效")?;
                    let zip_relative = relative_zip_path(relative)?;
                    let archive_path = format!("{FILES_PREFIX}{archive}/{zip_relative}");
                    let size = fs::metadata(&file)?.len();
                    collector.push(archive_path, file, size)?;
                }
            }
            for item in candidates {
                let path = PathBuf::from(&item);
                match fs::symlink_metadata(&path) {
                    Ok(metadata) if metadata.file_type().is_file() => {}
                    Ok(_) => {
                        collector.warnings.push(format!("跳过非普通文件：{}", path.display()));
                        continue;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        collector.warnings.push(format!("原文件不存在，已跳过：{}", path.display()));
                        continue;
                    }
                    Err(error) => return Err(error).with_context(|| format!("无法读取文件：{}", path.display())),
                }
                let Ok(relative) = path.strip_prefix(root) else { continue };
                let zip_relative = relative_zip_path(relative)?;
                let archive_path = format!("{FILES_PREFIX}{archive}/{zip_relative}");
                let size = fs::metadata(&path)?.len();
                collector.push(archive_path, path, size)?;
            }
        }
        manifest_roots.push(ManifestRoot { source: root_path.clone(), name: name.clone(), archive });
    }

    let push_tree = |collector: &mut ExportCollector, prefix: &str, dir: &Path| -> Result<()> {
        if !dir.is_dir() || dir.is_symlink() {
            return Ok(());
        }
        for file in walk_files(dir)? {
            let relative = file.strip_prefix(dir).context("缓存路径无效")?;
            let zip_relative = relative_zip_path(relative)?;
            let size = fs::metadata(&file)?.len();
            collector.push(format!("{prefix}/{zip_relative}"), file, size)?;
        }
        Ok(())
    };

    push_tree(&mut collector, &format!("data/{ATTACHMENTS}"), &data.join(ATTACHMENTS))?;
    if options.include_converted && matches!(settings.conversion_storage, ConversionStorage::AppData) {
        push_tree(&mut collector, &format!("data/{OUTPUT_DIRECTORY}"), &data.join(OUTPUT_DIRECTORY))?;
    }
    let mut secret_files = 0usize;
    if options.include_secrets {
        for name in [CREDENTIALS, HTTP_API] {
            let path = data.join(name);
            if is_regular(&path) {
                let size = fs::metadata(&path)?.len();
                collector.push(format!("data/{name}"), path, size)?;
                secret_files += 1;
            }
        }
        if secret_files == 0 {
            collector.warnings.push("未找到可导出的密钥文件（credentials.json / http-api.json）".into());
        }
    }
    let snapshot_size = fs::metadata(&snapshot)?.len();
    collector.push(format!("data/{SQLITE}"), snapshot.clone(), snapshot_size)?;

    // Write entries first while hashing their exact bytes, then the manifest
    // that describes them. ZIP readers do not depend on entry order.
    let staged = tempfile::NamedTempFile::new_in(&parent).context("无法创建输出文件")?;
    let manifest;
    {
        let mut file = staged.reopen()?;
        let mut zip = zip::ZipWriter::new(&mut file);
        let mut manifest_entries = Vec::with_capacity(collector.entries.len());
        for entry in &collector.entries {
            manifest_entries.push(write_source(&mut zip, &entry.archive, &entry.source, entry.size)?);
        }
        manifest_entries.sort_by(|left, right| left.path.cmp(&right.path));
        manifest = Manifest {
            format: FORMAT_VERSION,
            created_at: crate::store::now(),
            source_data_dir: crate::store::path_text(&data)?,
            source_data_dir_alias: {
                let alias = crate::store::path_text(&raw_data)?;
                (Path::new(&alias) != data.as_path()).then_some(alias)
            },
            includes_files: options.include_files,
            includes_secrets: secret_files > 0,
            includes_converted: options.include_converted,
            conversions: conversions.len(),
            conversion_storage: settings.conversion_storage.clone(),
            roots: manifest_roots,
            entries: manifest_entries,
        };
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(MANIFEST_NAME, options)?;
        serde_json::to_writer_pretty(&mut zip, &manifest).context("无法写入归档清单")?;
        zip.finish()?;
        file.sync_all()?;
    }
    staged.persist_noclobber(&output).map_err(|error| {
        if error.error.kind() == std::io::ErrorKind::AlreadyExists {
            anyhow::anyhow!("目标文件已存在：{}", output.display())
        } else {
            anyhow::Error::from(error.error).context("无法写入导出文件")
        }
    })?;
    let archive_bytes = fs::metadata(&output)?.len();
    let files = manifest.entries.iter().filter(|entry| entry.path.starts_with(FILES_PREFIX)).count();
    Ok(ExportSummary {
        output: crate::store::path_text(&output)?,
        roots: manifest.roots.len(),
        files,
        secrets: secret_files,
        archive_bytes,
        includes_files: manifest.includes_files,
        includes_converted: manifest.includes_converted,
        warnings: collector.warnings,
    })
}

fn safe_zip_name(name: &str) -> bool {
    if name.is_empty() || name.starts_with('/') || name.contains(['\\', ':', '\0']) {
        return false;
    }
    name.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

fn read_manifest(archive: &mut zip::ZipArchive<File>) -> Result<Manifest> {
    let mut entry = archive.by_name(MANIFEST_NAME).context("归档缺少 manifest.json，不是 SAG 导出文件")?;
    let mut text = String::new();
    entry.read_to_string(&mut text).context("无法读取归档清单")?;
    let manifest: Manifest = serde_json::from_str(&text).context("归档清单格式无效")?;
    ensure!(manifest.format == FORMAT_VERSION, "不支持的归档格式版本：{}", manifest.format);
    Ok(manifest)
}

fn validate_archive(archive: &mut zip::ZipArchive<File>, manifest: &Manifest) -> Result<()> {
    let mut expected = BTreeMap::new();
    for entry in &manifest.entries {
        ensure!(safe_zip_name(&entry.path), "归档清单包含不安全的路径：{}", entry.path);
        ensure!(
            entry.path.starts_with(DATA_PREFIX) || entry.path.starts_with(FILES_PREFIX),
            "归档清单包含未知条目：{}",
            entry.path
        );
        expected.insert(entry.path.as_str(), entry);
    }
    ensure!(
        expected.contains_key(format!("data/{SQLITE}").as_str()),
        "归档缺少数据库文件 data/{SQLITE}"
    );
    let mut archive_names = BTreeSet::new();
    for root in &manifest.roots {
        if root.archive.is_empty() {
            continue;
        }
        ensure!(safe_component(&root.archive), "归档清单中的原文件目录名称无效：{}", root.archive);
        ensure!(archive_names.insert(root.archive.clone()), "归档清单中的原文件目录重复：{}", root.archive);
    }
    let mut seen = BTreeSet::new();
    for name in archive.file_names().map(str::to_owned).collect::<Vec<_>>() {
        if name == MANIFEST_NAME {
            continue;
        }
        ensure!(safe_zip_name(&name), "归档包含不安全的路径：{name}");
        ensure!(expected.contains_key(name.as_str()), "归档包含未在清单中登记的文件：{name}");
        ensure!(seen.insert(name.clone()), "归档包含重复文件：{name}");
    }
    for path in expected.keys() {
        ensure!(seen.contains(*path), "归档缺少清单登记的文件：{path}");
    }
    Ok(())
}

fn prepare_files_dir(dir: &Path, manifest: &Manifest, data_dir: &Path) -> Result<PathBuf> {
    let dir = absolute(dir)?;
    fs::create_dir_all(&dir).context("无法创建原文件存放目录")?;
    let dir = dir.canonicalize().context("无法打开原文件存放目录")?;
    ensure!(dir.is_dir(), "原文件存放位置不是文件夹：{}", dir.display());
    ensure!(
        !dir.starts_with(data_dir) && !data_dir.starts_with(&dir),
        "原文件存放目录不能与数据目录相同或互相包含"
    );
    for root in &manifest.roots {
        if root.archive.is_empty() {
            continue;
        }
        let dest = dir.join(&root.archive);
        ensure!(!dest.try_exists().unwrap_or(false), "目标原文件目录已存在：{}", dest.display());
    }
    Ok(dir)
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn move_dir(from: &Path, to: &Path) -> Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_dir(from, to).with_context(|| format!("无法复制到 {}", to.display()))?;
    fs::remove_dir_all(from)?;
    Ok(())
}

fn rewrite_database(database: &Path, remap: &Remap, warnings: &mut Vec<String>) -> Result<()> {
    let mut db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .context("无法打开导入的数据库")?;
    let tx = db.transaction()?;
    tx.execute_batch("PRAGMA defer_foreign_keys=ON")?;
    crate::data_directory::rewrite_references(&tx, None, |path| remap.map(path))?;
    if let Some(text) = tx
        .query_row("SELECT value FROM preferences WHERE id=1", [], |row| row.get::<_, String>(0))
        .optional()?
    {
        let mut settings: Settings = serde_json::from_str(&text).context("导入的设置数据无效")?;
        if let ConversionStorage::Custom { directory } = &settings.conversion_storage {
            if !Path::new(directory).is_dir() {
                warnings.push(format!("自定义转换目录在新电脑不可用：{directory}，已恢复为默认保存位置"));
                settings.conversion_storage = ConversionStorage::default();
                let updated = serde_json::to_string(&settings)?;
                tx.execute("UPDATE preferences SET value=? WHERE id=1", [updated])?;
            }
        }
    }
    tx.execute("UPDATE roots SET status='pending', error=NULL", [])?;
    tx.commit()?;
    let check: String = db.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
    ensure!(check == "ok", "导入后数据库校验失败：{check}");
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    db.close().map_err(|(_, error)| error)?;
    Ok(())
}

pub fn import(archive_path: &Path, options: &ImportOptions) -> Result<ImportSummary> {
    let archive_path = absolute(archive_path)?;
    let archive_path = archive_path.canonicalize().with_context(|| format!("无法打开归档：{}", archive_path.display()))?;
    ensure!(archive_path.is_file(), "归档不是文件：{}", archive_path.display());
    let file = File::open(&archive_path).context("无法打开归档")?;
    let mut archive = zip::ZipArchive::new(file).context("不是有效的 ZIP 归档")?;
    let manifest = read_manifest(&mut archive)?;
    validate_archive(&mut archive, &manifest)?;

    let data_input = absolute(&options.data_dir)?;
    let existing = data_input.try_exists().unwrap_or(false);
    if existing {
        ensure!(data_input.is_dir(), "目标数据目录不是文件夹：{}", data_input.display());
        ensure!(
            fs::read_dir(&data_input)?.next().is_none(),
            "目标数据目录必须为空文件夹：{}",
            data_input.display()
        );
    }
    let created_dir = !existing;
    if created_dir {
        fs::create_dir_all(&data_input).context("无法创建目标数据目录")?;
    }
    let data_dir = data_input.canonicalize().context("无法打开目标数据目录")?;

    let result = (|| -> Result<ImportSummary> {
        let _lock = crate::cli_service::lock_instance(&data_dir)?;
        import_locked(&mut archive, &manifest, &data_dir, options)
    })();
    if result.is_err() {
        let _ = fs::remove_file(data_dir.join("cli-instance.lock"));
        if created_dir {
            let _ = fs::remove_dir_all(&data_dir);
        }
    }
    result
}

fn import_locked(
    archive: &mut zip::ZipArchive<File>,
    manifest: &Manifest,
    data_dir: &Path,
    options: &ImportOptions,
) -> Result<ImportSummary> {
    let mut warnings: Vec<String> = Vec::new();
    let needs_files = manifest.roots.iter().any(|root| !root.archive.is_empty());
    ensure!(
        manifest.includes_files || !needs_files,
        "归档清单与内容不一致：包含原文件目录但未标记原文件"
    );
    let files_dir = match (&options.files_dir, needs_files) {
        (Some(dir), true) => Some(prepare_files_dir(dir, manifest, data_dir)?),
        (Some(_), false) => {
            warnings.push("归档不包含原文件，已忽略 --files-dir".into());
            None
        }
        (None, true) => bail!("归档包含原文件，请通过 --files-dir 指定原文件的存放目录"),
        (None, false) => None,
    };

    let parent = data_dir.parent().context("目标数据目录不能是磁盘根目录")?;
    let staging = tempfile::tempdir_in(parent).context("无法在目标位置创建临时目录")?;
    let staging_data = staging.path().join("data");
    fs::create_dir_all(&staging_data)?;
    if files_dir.is_some() {
        fs::create_dir_all(staging.path().join("files"))?;
    }

    let mut credential_bytes: Option<Vec<u8>> = None;
    let mut http_api_bytes: Option<Vec<u8>> = None;
    let mut skipped_secrets = false;
    for entry in &manifest.entries {
        let is_secret = entry.path == format!("data/{CREDENTIALS}") || entry.path == format!("data/{HTTP_API}");
        if is_secret && !options.include_secrets {
            skipped_secrets = true;
            continue;
        }
        let mut zip_file = archive.by_name(&entry.path).with_context(|| format!("归档缺少文件：{}", entry.path))?;
        let mut buffer = [0u8; 64 * 1024];
        let mut hash = Sha256::new();
        let mut size = 0u64;
        if is_secret {
            let mut bytes = Vec::new();
            loop {
                let count = zip_file.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                size += count as u64;
                hash.update(&buffer[..count]);
                bytes.extend_from_slice(&buffer[..count]);
            }
            verify_entry(entry, size, &hash)?;
            if entry.path == format!("data/{CREDENTIALS}") {
                credential_bytes = Some(bytes);
            } else {
                http_api_bytes = Some(bytes);
            }
        } else {
            let dest = staging.path().join(&entry.path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&dest).with_context(|| format!("无法写入文件：{}", dest.display()))?;
            loop {
                let count = zip_file.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                size += count as u64;
                hash.update(&buffer[..count]);
                out.write_all(&buffer[..count])?;
            }
            out.sync_all()?;
            verify_entry(entry, size, &hash)?;
        }
    }
    ensure!(is_regular(&staging_data.join(SQLITE)), "归档缺少数据库文件 data/{SQLITE}");

    let mut root_pairs = Vec::new();
    if let Some(dir) = &files_dir {
        for root in &manifest.roots {
            if root.archive.is_empty() {
                continue;
            }
            let new_path = dir.join(&root.archive);
            let new_text = crate::store::path_text(&new_path)?;
            root_pairs.push(RootPair {
                old_text: root.source.clone(),
                old_path: PathBuf::from(&root.source),
                new_text,
                new_path,
            });
        }
    }
    let old_data_canonical = PathBuf::from(&manifest.source_data_dir);
    let mut old_data = vec![old_data_canonical.clone()];
    if let Some(alias) = &manifest.source_data_dir_alias {
        let alias_path = PathBuf::from(alias);
        if alias_path != old_data_canonical {
            old_data.push(alias_path);
        }
    }
    let converted_buckets = manifest.includes_converted
        && matches!(manifest.conversion_storage, ConversionStorage::AppData)
        && !root_pairs.is_empty();
    if converted_buckets {
        let converted = staging_data.join(OUTPUT_DIRECTORY);
        for root in &root_pairs {
            let old_hash = crate::store::hash(root.old_text.as_bytes());
            let new_hash = crate::store::hash(root.new_text.as_bytes());
            if old_hash == new_hash {
                continue;
            }
            let from = converted.join(&old_hash);
            if from.is_dir() {
                let to = converted.join(&new_hash);
                ensure!(!to.try_exists().unwrap_or(false), "转换缓存目录冲突：{}", to.display());
                fs::rename(&from, &to)?;
            }
        }
    }
    let remap = Remap { old_data, new_data: data_dir.to_path_buf(), roots: root_pairs, converted_buckets };
    rewrite_database(&staging_data.join(SQLITE), &remap, &mut warnings)?;

    let mut placed_data: Vec<PathBuf> = Vec::new();
    let mut placed_roots: Vec<PathBuf> = Vec::new();
    let mut placed_secrets: Vec<PathBuf> = Vec::new();
    let publish = (|| -> Result<()> {
        for entry in fs::read_dir(&staging_data)? {
            let entry = entry?;
            let target = data_dir.join(entry.file_name());
            ensure!(!target.try_exists().unwrap_or(false), "目标数据目录已有文件：{}", target.display());
            fs::rename(entry.path(), &target).with_context(|| format!("无法写入 {}", target.display()))?;
            placed_data.push(target);
        }
        if let Some(dir) = &files_dir {
            let staged_files = staging.path().join("files");
            for root in &manifest.roots {
                if root.archive.is_empty() {
                    continue;
                }
                let target = dir.join(&root.archive);
                let source = staged_files.join(&root.archive);
                if source.is_dir() {
                    move_dir(&source, &target)?;
                } else {
                    fs::create_dir_all(&target)?;
                }
                placed_roots.push(target);
            }
        }
        if let Some(bytes) = &credential_bytes {
            let path = data_dir.join(CREDENTIALS);
            crate::http_api::write_private(&path, bytes)?;
            placed_secrets.push(path);
        }
        if let Some(bytes) = &http_api_bytes {
            let temp = tempfile::NamedTempFile::new_in(data_dir)?;
            {
                let mut file = temp.as_file();
                file.write_all(bytes)?;
                file.sync_all()?;
            }
            let path = data_dir.join(HTTP_API);
            crate::http_api::copy_relocated_config(temp.path(), &path, |path| remap.map(path))?;
            placed_secrets.push(path);
        }
        Ok(())
    })();
    if let Err(error) = publish {
        for path in placed_secrets.iter().chain(placed_roots.iter().rev()).chain(placed_data.iter().rev()) {
            if path.is_dir() {
                let _ = fs::remove_dir_all(path);
            } else {
                let _ = fs::remove_file(path);
            }
        }
        return Err(error);
    }

    if !manifest.includes_files {
        warnings.push("归档不包含原文件，知识库文件夹保留原电脑路径；可在新电脑重新添加文件夹或移除旧条目".into());
    }
    if skipped_secrets {
        warnings.push("归档包含 API 密钥，未指定 --include-secrets，已跳过".into());
    }
    if manifest.conversions > 0 && !manifest.includes_converted {
        warnings.push("归档未包含转换缓存，导入后首次打开已转换文档时会自动重新转换".into());
    }
    let files = manifest.entries.iter().filter(|entry| entry.path.starts_with(FILES_PREFIX)).count();
    Ok(ImportSummary {
        data_dir: crate::store::path_text(data_dir)?,
        roots: manifest.roots.len(),
        files,
        files_dir: files_dir.as_ref().map(|dir| dir.to_string_lossy().into_owned()),
        restored_secrets: !placed_secrets.is_empty(),
        skipped_secrets,
        warnings,
    })
}

fn verify_entry(entry: &ManifestEntry, size: u64, hash: &Sha256) -> Result<()> {
    ensure!(size == entry.size, "归档文件大小与清单不一致：{}", entry.path);
    let digest = format!("{:x}", hash.clone().finalize());
    ensure!(digest == entry.sha256, "归档文件校验失败：{}", entry.path);
    Ok(())
}

