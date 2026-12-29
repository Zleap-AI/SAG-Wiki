#[path = "store_quick.rs"]
mod quick;
#[path = "store_scoped.rs"]
mod scoped;
pub(crate) use scoped::{ScopedRank, ScopedStatistics};
#[path = "store_notes.rs"]
mod notes_index;
#[path = "store_retry.rs"]
mod retry_index;
#[path = "store_reindex.rs"]
mod reindex_files;
#[path = "store_progressive.rs"]
mod progressive;
#[path = "store_conversion_storage.rs"]
mod conversion_storage;
#[path = "store_names.rs"]
mod file_names;
#[path = "store_folder_times.rs"]
mod folder_times;
#[path = "store_move.rs"]
mod moves;
#[path = "store_transfer.rs"]
mod transfer;
pub(crate) use moves::move_exclusive;
use crate::{ignore_rules, text, types::*};
use crate::index_status::IndexOutcome;
use anyhow::{bail, Context, Result};
use indexmap::IndexMap;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::{
    collections::{hash_map::Entry as MapEntry, BTreeMap, HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, RwLock},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

// This is an application allocation budget, not a promise about exact OS RSS.
// Leave room for source/decoded strings, chunk metadata, tokenization and vocabulary.
const TEXT_PREPARATION_BUDGET: usize = 512 * 1024 * 1024;
const SEARCH_PAGE_SIZE: usize = 20;
const QUICK_RERANK_LIMIT: usize = 100;
// Persisted by walk_entry so file-only recovery can distinguish directory errors.
const DIRECTORY_READ_ERROR_PREFIX: &str = "无法读取目录：";
const WATCH_LIMIT_ERROR: &str = "max_files_watch";
const MIN_TEXT_PREPARATION_BYTES: usize = 64 * 1024 * 1024;
const INDEX_WRITE_BATCH_FILES: usize = 32;
#[cfg(test)]
const MAX_TEXT_INPUT_BYTES: usize = 16 * 1024 * 1024;

struct PreparationBudget {
    limit: usize,
    used: Mutex<usize>,
    released: Condvar,
}
struct PreparationPermit {
    budget: Arc<PreparationBudget>,
    bytes: usize,
}
impl PreparationBudget {
    fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self { limit, used: Mutex::new(0), released: Condvar::new() })
    }
    fn reserve(self: &Arc<Self>, bytes: usize, cancelled: impl Fn() -> bool) -> Result<PreparationPermit> {
        self.reserve_with_limit(bytes, self.limit, cancelled)
    }
    fn try_reserve_with_limit(self: &Arc<Self>, bytes: usize, limit: usize) -> Option<PreparationPermit> {
        let mut used = self.used.lock().expect("text preparation budget poisoned");
        if *used > limit - bytes { return None; }
        *used += bytes;
        Some(PreparationPermit { budget: self.clone(), bytes })
    }
    fn reserve_with_limit(self: &Arc<Self>, bytes: usize, limit: usize, cancelled: impl Fn() -> bool) -> Result<PreparationPermit> {
        anyhow::ensure!(bytes <= limit, "文本准备预算不足");
        let mut used = self.used.lock().expect("text preparation budget poisoned");
        loop {
            if cancelled() { bail!("索引已停止") }
            if *used <= limit - bytes {
                *used += bytes;
                return Ok(PreparationPermit { budget: self.clone(), bytes });
            }
            used = self.released.wait_timeout(used, Duration::from_millis(50)).unwrap().0;
        }
    }
}
impl PreparationPermit {
    fn split(&mut self, bytes: usize) -> Self {
        self.bytes -= bytes;
        Self { budget: self.budget.clone(), bytes }
    }
}
impl Drop for PreparationPermit {
    fn drop(&mut self) {
        *self.budget.used.lock().expect("text preparation budget poisoned") -= self.bytes;
        self.budget.released.notify_all();
    }
}
#[cfg(test)]
fn preparation_reservation(path: &Path) -> usize { preparation_reservation_with_runtime(path, &Default::default()) }
fn preparation_reservation_with_runtime(path: &Path, runtime: &sag_protocol::runtime::RuntimeSettings) -> usize {
    let bytes = fs::metadata(path).map_or(0, |metadata| metadata.len().min((runtime.max_text_input_mib * 1024 * 1024) as u64) as usize);
    (bytes.saturating_mul(16) + 16 * 1024 * 1024).clamp(MIN_TEXT_PREPARATION_BYTES, runtime.text_preparation_mib * 1024 * 1024)
}
fn preparation_retry_reservation(
    result: &Result<Option<PreparedFile>>, reserved: usize, runtime: &sag_protocol::runtime::RuntimeSettings,
) -> Option<usize> {
    // Preparation can use up to half the reservation. Reserve enough to reach
    // the configured per-file limit, subject to the shared budget.
    let larger = runtime.text_preparation_mib.min(2 * runtime.max_prepared_text_mib) * 1024 * 1024;
    let error = result.as_ref().err()?.downcast_ref::<text::ResourceLimit>()?;
    (larger > reserved && matches!(error, text::ResourceLimit::Preparation(_))).then_some(larger)
}
fn read_text_input(read_path: &Path, size: u64, reserved: usize, runtime: &sag_protocol::runtime::RuntimeSettings) -> Result<Vec<u8>> {
    if size > (runtime.max_text_input_mib * 1024 * 1024) as u64 {
        return Err(text::ResourceLimit::Fixed(format!("索引正文输入不得超过 {} MiB", runtime.max_text_input_mib)).into());
    }
    let admitted_input = (reserved.saturating_sub(16 * 1024 * 1024) / 16).min(runtime.max_text_input_mib * 1024 * 1024);
    // A growing file must not turn a small reservation into a large allocation.
    // The largest reservation is capped at the full budget, so keep its explicit input cap.
    let admitted_input = if reserved == (runtime.text_preparation_mib * 1024 * 1024) { runtime.max_text_input_mib * 1024 * 1024 } else { admitted_input };
    if size > admitted_input as u64 {
        return Err(text::ResourceLimit::Fixed("文件在准备期间增大，请重新索引以重新分配预算".into()).into());
    }
    // Bound the read too: the file may grow after metadata was checked.
    let mut bytes = Vec::with_capacity(size as usize);
    fs::File::open(read_path)?.take(admitted_input as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > admitted_input {
        return Err(text::ResourceLimit::Fixed("文件在准备期间增大，请重新索引以重新分配预算".into()).into());
    }
    Ok(bytes)
}
struct PreparedChunk {
    chunk: text::Chunk,
    heading: String,
    content: String,
}
struct PreparedFile {
    permit: Option<PreparationPermit>,
    retained_bytes: usize,
    path: String,
    name: String,
    fingerprint: String,
    mtime: i64,
    size: i64,
    title: String,
    chunks: Vec<PreparedChunk>,
    explore_terms: Vec<DocumentTerm>,
    retrieval_terms: HashSet<String>,
    /// Kept only for notes and for files that notes cite, so anchors can be
    /// verified inside the same transaction that indexes the new content.
    note_body: Option<String>,
}
// Content hash, modification time and size identify an accepted document generation.
type IndexedVersion = (String, i64, i64);
struct DirectoryScan {
    files: Vec<PathBuf>,
    indexed: HashMap<String, Option<IndexedVersion>>,
}
struct EnhancementLease {
    sources: Arc<Mutex<HashMap<String,Vec<(String,String,String)>>>>,
    root: String,
    control: Option<crate::index_status::IndexControl>,
}
impl Drop for EnhancementLease {
    fn drop(&mut self) {
        self.sources.lock().unwrap().remove(&self.root);
        if let Some(control)=&self.control { control.finish(&self.root); }
    }
}
pub struct Store {
    pub indexing: crate::index_status::IndexControl,
    pub(crate) docling: Arc<crate::docling::Docling>,
    attachment_backups: Arc<Vec<PathBuf>>,
    db: Arc<Mutex<Connection>>,
    query_readers: Arc<Vec<Mutex<Option<Connection>>>>,
    query_path: PathBuf,
    runtime: Arc<RwLock<sag_protocol::runtime::RuntimeSettings>>,
    query_cache: Arc<Mutex<QueryCache>>,
    names: Arc<Mutex<HashMap<PathBuf, Arc<file_names::Snapshot>>>>,
    folder_times: Arc<Mutex<folder_times::Cache>>,
    text_preparation: Arc<PreparationBudget>,
    enhancement_sources: Arc<Mutex<HashMap<String, Vec<(String, String, String)>>>>,
    deferred_refresh: Arc<Mutex<HashSet<String>>>,
    conversion_storage_access: Arc<RwLock<()>>,
}
#[cfg(test)]
const QUERY_CACHE_ENTRIES: usize = 256;

#[derive(Clone, Copy)]
pub(crate) enum SearchScope<'a> {
    Paths(&'a [String]),
    Files(&'a [String]),
    // The bundled help index filters by language but ranks across languages.
    Help(&'a [String]),
}
impl<'a> SearchScope<'a> {
    pub(crate) fn paths(self) -> &'a [String] {
        match self { Self::Paths(paths) | Self::Files(paths) | Self::Help(paths) => paths }
    }
    pub(crate) fn files_only(self) -> bool { matches!(self, Self::Files(_)) }
    pub(crate) fn contains(self, path: &Path) -> bool {
        self.paths().iter().any(|allowed| {
            if self.files_only() { path == Path::new(allowed) } else { path.starts_with(allowed) }
        })
    }
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct CorpusScope {
    scope: Vec<String>,
    files_only: bool,
    references: Vec<String>,
}

// Resolve exact indexed files as a set. Only directory scopes need prefix
// matching; scanning a selected-file list for every document is quadratic.
const SCOPE_DOCUMENT_IDS_SQL: &str = "WITH requested_files AS MATERIALIZED (
        SELECT value AS path FROM json_each(?1) WHERE value NOT IN (SELECT value FROM json_each(?3))
    ), files AS MATERIALIZED (
        SELECT id,path FROM documents WHERE path IN (SELECT path FROM requested_files)
        UNION
        SELECT d.id,cv.source FROM conversions cv JOIN documents d ON d.path=cv.output
        WHERE ?4=0 AND cv.valid=1 AND cv.source IN (SELECT path FROM requested_files)
    ), directories AS MATERIALIZED (
        SELECT value AS path FROM json_each(?1) WHERE ?4=0 AND value NOT IN (SELECT path FROM files)
    )
    SELECT d.id FROM documents d
    WHERE d.id IN (SELECT id FROM files)
        OR (?4=0 AND (d.path IN (SELECT value FROM json_each(?2))
            OR d.path IN (SELECT output FROM conversions WHERE valid=1 AND source IN (SELECT value FROM json_each(?2)))))
        OR EXISTS(SELECT 1 FROM directories s WHERE
            instr(replace(d.path,char(92),'/')||'/',rtrim(replace(s.path,char(92),'/'),'/')||'/')=1
            OR EXISTS(SELECT 1 FROM conversions cv WHERE cv.output=d.path AND cv.valid=1
                AND instr(replace(cv.source,char(92),'/')||'/',rtrim(replace(s.path,char(92),'/'),'/')||'/')=1))
    ORDER BY d.id";

#[derive(Clone, Hash, PartialEq, Eq)]
struct CandidateQuery {
    scoped_rank: bool,
    expression: String,
    required: Option<String>,
    scope: Vec<String>,
    files_only: bool,
    references: Vec<String>,
    excluded: Vec<i64>,
    limit: usize,
}

#[derive(Clone, Hash, PartialEq, Eq)]
pub(crate) struct JevResultKey {
    pub result_mode: crate::retrieval::ResultMode,
    pub query: String,
    pub scope: Vec<String>,
    pub files_only: bool,
    pub references: Vec<String>,
    pub jev_url: String,
    pub jev_model: String,
    pub jev_mapping: Option<crate::types::JevMapping>,
    pub jev_auth_mode: ModelAuthMode,
    pub jev_key_hash: String,
    pub candidate_k: usize,
    pub seed_k: usize,
    pub expansion_term_limit: usize,
    pub max_hops: usize,
    pub top_k: usize,
    pub early_exit_bits: Option<u64>,
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct QuickQuery {
    query: String,
    directories: Vec<String>,
    exclude: Vec<String>,
    page: usize,
    page_size: usize,
    roots: Vec<String>,
    removed: Vec<String>,
    show_hidden: bool,
    skipped: Vec<String>,
}

// Only the ordering and indexed offsets are reusable. Never cache file contents or grants.
struct QuickRanking {
    rows: Vec<(Option<Candidate>, Option<Entry>)>,
    total: usize,
    sources: Vec<std::sync::Weak<file_names::Snapshot>>,
}

#[derive(Default)]
struct QueryCache {
    version: Option<i64>,
    entries: IndexMap<CandidateQuery, Vec<Candidate>>,
    quick: IndexMap<QuickQuery, Arc<QuickRanking>>,
    jev_results: IndexMap<JevResultKey, (Vec<Candidate>, Vec<crate::retrieval::Trace>)>,
    hits: usize,
    misses: usize,
    rank_stats: IndexMap<String, Vec<u8>>,
    frequencies: HashMap<String, usize>,
    corpora: IndexMap<CorpusScope, Arc<crate::sag2_v10::TitleIndex>>,
    scoped: IndexMap<Arc<str>, Arc<ScopedStatistics>>,
    scope_documents: IndexMap<CorpusScope, Option<Arc<str>>>,
}

impl QueryCache {
    fn refresh(&mut self, version: i64) -> bool {
        if self.version.is_some_and(|current| version < current) { return false; }
        if self.version != Some(version) {
            self.entries.clear();
            self.quick.clear();
            self.jev_results.clear();
            self.rank_stats.clear();
            self.frequencies.clear();
            self.corpora.clear();
            self.scope_documents.clear();
            self.scoped.clear();
            self.version = Some(version);
        }
        true
    }
    fn get(&mut self, version: i64, key: &CandidateQuery) -> Option<Vec<Candidate>> {
        if !self.refresh(version) {
            self.misses += 1;
            return None;
        }
        if let Some(rows) = self.entries.shift_remove(key) {
            self.hits += 1;
            self.entries.insert(key.clone(), rows.clone());
            Some(rows)
        } else {
            self.misses += 1;
            None
        }
    }

    #[cfg(test)]
    fn insert(&mut self, version: i64, key: CandidateQuery, rows: Vec<Candidate>) { self.insert_with_limit(version, key, rows, QUERY_CACHE_ENTRIES) }
    fn insert_with_limit(&mut self, version: i64, key: CandidateQuery, rows: Vec<Candidate>, limit: usize) {
        // A reader of an older snapshot must not replace a newer cache generation.
        if self.version == Some(version) {
            self.entries.insert(key, rows);
            while self.entries.len() > limit {
                self.entries.shift_remove_index(0);
            }
        }
    }
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}
pub fn path_text(path: &Path) -> Result<String> {
    Ok(path.to_str().context("路径包含不支持的字符")?.to_owned())
}
pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn body(path: &Path, bytes: &[u8]) -> Result<String> {
    Ok(crate::document_text::read(path, bytes)?)
}
struct IndexedSource {
    body: String,
    tables: Vec<text::table::Table>,
}

fn candidate_from_row(
    r: &rusqlite::Row<'_>,
    order: usize,
    documents: &mut HashMap<i64, Option<IndexedSource>>,
) -> Result<Option<Candidate>> {
    hydrate_candidate(candidate_metadata(r, order)?, documents)
}

fn candidate_metadata(r: &rusqlite::Row<'_>, order: usize) -> Result<Candidate> {
    Ok(Candidate {
            previous_score: None,
            table_row: false,
        id: r.get(0)?,
        document_id: r.get(1)?,
        path: r.get(2)?,
        source_path: r.get(11)?,
        title: r.get(3)?,
        heading: r.get(4)?,
        content: String::new(),
        start_line: r.get::<_, i64>(5)? as usize,
        end_line: r.get::<_, i64>(6)? as usize,
        source_ranges: serde_json::from_str(&r.get::<_, String>(7)?)?,
        source_spans: serde_json::from_str(&r.get::<_, String>(10)?)?,
        figures: vec![],
        bm25: r.get(8)?,
        score: 0.,
        order,
        hash: r.get(9)?,
    })
}

/// Loads the current source text for a candidate's document.
///
/// A document whose file is unreadable (unmounted drive, permission change)
/// or whose content no longer matches the indexed hash is skipped rather
/// than failing the whole query: one stale file must not hide every other
/// result. The watcher or a manual refresh brings the index back in sync.
/// Reads a document only when its content still matches the indexed hash.
fn read_indexed_source(path: &str, expected: &str) -> Option<String> {
    let raw = match fs::read(path) {
        Ok(raw) => raw,
        Err(error) => {
            eprintln!("跳过无法读取的原文件：{path}：{error}");
            return None;
        }
    };
    if hash(&raw) != expected {
        eprintln!("跳过已修改但尚未重新索引的文件：{path}");
        return None;
    }
    match body(Path::new(path), &raw) {
        Ok(text) => Some(text),
        Err(error) => {
            eprintln!("跳过无法解码的原文件：{path}：{error}");
            None
        }
    }
}
fn hydrate_candidate(
    mut candidate: Candidate,
    documents: &mut HashMap<i64, Option<IndexedSource>>,
) -> Result<Option<Candidate>> {
    let source = match documents.entry(candidate.document_id) {
        MapEntry::Occupied(entry) => entry.into_mut(),
        MapEntry::Vacant(entry) => entry.insert(read_indexed_source(&candidate.path, &candidate.hash).map(|body| {
            let tables = text::table::parse(&body, Path::new(&candidate.path));
            IndexedSource { body, tables }
        })),
    };
    let Some(IndexedSource { body: source, tables }) = source else { return Ok(None) };
    if let [span] = candidate.source_spans.as_slice() {
        if let Some(table) = text::table::Table::find(tables, span.start_byte) {
            if let Some(rows) = table.exact_rows(span.start_byte, span.end_byte) {
                candidate.content = table.content(source, rows);
                return Ok(Some(candidate));
            }
        }
    }
    candidate.content = if !candidate.source_spans.is_empty() {
        text::source_content(source, &candidate.source_spans)
    } else {
        let lines: Vec<&str> = source
            .split('\n')
            .map(|l| l.trim_end_matches('\r'))
            .collect();
        candidate.source_ranges
            .iter()
            .map(|(s, e)| lines[s - 1..*e].join("\n"))
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    Ok(Some(candidate))
}
fn related_chat_answer(
    connection: &Connection,
    expression: &str,
    question: &Candidate,
    documents: &mut HashMap<i64, Option<IndexedSource>>,
) -> Result<Option<Candidate>> {
    let Some(source) = documents.get(&question.document_id).and_then(Option::as_ref) else {
        return Ok(None);
    };
    let (Some(first), Some(last)) = (question.source_spans.first(), question.source_spans.last()) else {
        return Ok(None);
    };
    let Some(answer) = crate::chat_import::answer_range_for_question(&source.body, first.start_byte..last.end_byte) else {
        return Ok(None);
    };
    let bounds = text::Lines::new(&source.body).span(&source.body, answer.start, answer.end);
    // Keep the document's original score and position. Within the answer use
    // the best matching existing passage, or its first passage on a zero match.
    let mut statement = connection.prepare_cached("WITH passages AS MATERIALIZED (
        SELECT id,start_line FROM chunks WHERE document_id=?2 AND start_line>=?3 AND end_line<=?4
    ), matching AS MATERIALIZED (
        SELECT p.id,bm25(chunk_fts,2,2,1) AS score
        FROM chunk_fts JOIN passages p ON p.id=chunk_fts.rowid WHERE chunk_fts MATCH ?1
    )
    SELECT c.id,d.id,d.path,d.name,c.heading,c.start_line,c.end_line,c.ranges,?5,d.hash,c.spans,?6
    FROM passages p JOIN chunks c ON c.id=p.id JOIN documents d ON d.id=c.document_id
    LEFT JOIN matching m ON m.id=p.id
    ORDER BY m.score IS NULL,m.score,p.start_line,c.id")?;
    let mut rows = statement.query(params![expression, question.document_id, bounds.start_line,
        bounds.end_line, question.bm25, question.source_path.as_deref()])?;
    while let Some(row) = rows.next()? {
        let candidate = candidate_metadata(row, question.order)?;
        if !candidate.source_spans.is_empty() && candidate.source_spans.iter()
            .all(|span| span.start_byte >= answer.start && span.end_byte <= answer.end)
        {
            return hydrate_candidate(candidate, documents);
        }
    }
    Ok(None)
}

unsafe extern "C" {
    fn sag_register_rank(db: *mut rusqlite::ffi::sqlite3) -> std::os::raw::c_int;
}
fn register_rank(connection: &Connection) -> Result<()> {
    // Registration is synchronous and the connection outlives its FTS callbacks.
    let code = unsafe { sag_register_rank(connection.handle()) };
    if code != rusqlite::ffi::SQLITE_OK {
        return Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None).into());
    }
    connection.pragma_update(None, "mmap_size", 2_147_483_648_i64)?;
    Ok(())
}
fn is_official_update_repository(value: &str) -> bool {
    reqwest::Url::parse(value.trim()).is_ok_and(|url| {
        url.scheme() == "https" && url.host_str() == Some("github.com")
            && url.port().is_none() && url.username().is_empty() && url.password().is_none()
            && url.path().trim_matches('/').split_once('/').is_some_and(|(owner, repo)| {
                owner.eq_ignore_ascii_case("Zleap-AI")
                    && repo.strip_suffix(".git").unwrap_or(repo).eq_ignore_ascii_case("SAG-Wiki")
            })
    })
}

fn follows_official_update_language(config: &UpdateSettings) -> bool {
    config.follow_language && config.website_url == OFFICIAL_UPDATE_MANIFEST
        && is_official_update_repository(&config.github_url)
}

pub(crate) const INDEX_SCHEMA_VERSION: i64 = 13;

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_location(path, &sag_protocol::data_directory_config()?)
    }
    pub(crate) fn open_with_location(path: &Path, location_file: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut db = Connection::open(path)?;
        // Check before journal setup, CREATE/ALTER statements or data migrations:
        // an older application must leave a newer database untouched.
        let schema_version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if schema_version == 0 {
            // Some old stores have no saved preferences. Remember their layout before
            // schema setup makes them indistinguishable from a new installation.
            let existing: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='roots')", [], |row| row.get(0))?;
            if existing {
                db.execute_batch("CREATE TABLE IF NOT EXISTS preferences(id INTEGER PRIMARY KEY CHECK(id=1),value TEXT NOT NULL);
                    INSERT OR IGNORE INTO preferences VALUES(1,'{\"conversion_storage\":{\"mode\":\"library\"}}');")?;
            }
        }
        anyhow::ensure!(schema_version <= INDEX_SCHEMA_VERSION, "索引数据库版本 {schema_version} 高于当前支持的版本 {INDEX_SCHEMA_VERSION}，请使用更新版本的应用");
        register_rank(&db)?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;
 CREATE TABLE IF NOT EXISTS roots(path TEXT PRIMARY KEY,name TEXT NOT NULL,status TEXT NOT NULL DEFAULT 'pending',error TEXT);
 CREATE TABLE IF NOT EXISTS chat_imports(identity TEXT PRIMARY KEY,path TEXT NOT NULL,output_hash TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS custom_skill_files(name TEXT PRIMARY KEY,files TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS agent_artifact_settings(id INTEGER PRIMARY KEY CHECK(id=1), value TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS agent_artifact_items(id TEXT PRIMARY KEY, stamp TEXT NOT NULL, digest TEXT, path TEXT, archive_digest TEXT);
 CREATE TABLE IF NOT EXISTS online_sources(id TEXT PRIMARY KEY, config TEXT NOT NULL, next_at INTEGER);
 CREATE TABLE IF NOT EXISTS online_items(source TEXT NOT NULL REFERENCES online_sources(id) ON DELETE CASCADE, id TEXT NOT NULL, version TEXT NOT NULL, files TEXT NOT NULL, PRIMARY KEY(source,id));
 CREATE TABLE IF NOT EXISTS online_api_records(
   entry INTEGER PRIMARY KEY AUTOINCREMENT,
   source TEXT NOT NULL REFERENCES online_sources(id) ON DELETE CASCADE,
   day TEXT NOT NULL, dedup_key TEXT, fields TEXT, markdown TEXT
 );
 CREATE INDEX IF NOT EXISTS online_api_pending ON online_api_records(source,entry) WHERE fields IS NOT NULL;
 CREATE UNIQUE INDEX IF NOT EXISTS online_api_dedup ON online_api_records(source,day,dedup_key) WHERE dedup_key IS NOT NULL;
 CREATE TABLE IF NOT EXISTS online_api_writes(
   source TEXT REFERENCES online_sources(id) ON DELETE CASCADE,
   day TEXT, before_hash TEXT, after_hash TEXT NOT NULL, entries TEXT NOT NULL,
   PRIMARY KEY(source,day)
 );
 CREATE TABLE IF NOT EXISTS online_runs(id INTEGER PRIMARY KEY, source TEXT NOT NULL REFERENCES online_sources(id) ON DELETE CASCADE, started INTEGER NOT NULL, finished INTEGER, result TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS chat_import_schedules(source TEXT PRIMARY KEY,enabled INTEGER NOT NULL,time TEXT NOT NULL,source_root TEXT,include_tools INTEGER NOT NULL,configured_at INTEGER NOT NULL,last_run_at INTEGER,last_run TEXT,interval_minutes INTEGER);
 CREATE TABLE IF NOT EXISTS root_watch_errors(root TEXT PRIMARY KEY REFERENCES roots(path) ON DELETE CASCADE,error TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS root_exclusions(path TEXT PRIMARY KEY,root TEXT NOT NULL REFERENCES roots(path) ON DELETE CASCADE);
 CREATE TABLE IF NOT EXISTS index_issues(path TEXT PRIMARY KEY,root TEXT NOT NULL REFERENCES roots(path) ON DELETE CASCADE,error TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS index_history(id INTEGER PRIMARY KEY AUTOINCREMENT,path TEXT NOT NULL,name TEXT NOT NULL,started_at INTEGER NOT NULL,finished_at INTEGER NOT NULL,completed INTEGER NOT NULL,total INTEGER NOT NULL,status TEXT NOT NULL,error TEXT);
 CREATE TABLE IF NOT EXISTS conversions(source TEXT PRIMARY KEY,root TEXT NOT NULL REFERENCES roots(path) ON DELETE CASCADE,source_hash TEXT NOT NULL,output TEXT NOT NULL,output_hash TEXT NOT NULL,valid INTEGER NOT NULL DEFAULT 1);
 CREATE TABLE IF NOT EXISTS conversion_states(source TEXT PRIMARY KEY,root TEXT NOT NULL REFERENCES roots(path) ON DELETE CASCADE,status TEXT NOT NULL,error TEXT);
 CREATE INDEX IF NOT EXISTS conversion_states_root ON conversion_states(root);
 CREATE INDEX IF NOT EXISTS conversion_states_pending ON conversion_states(root,source) WHERE status IN ('basic','enhancing','awaiting_ocr','awaiting_conversion');
 CREATE TABLE IF NOT EXISTS conversion_failures(source TEXT PRIMARY KEY,root TEXT NOT NULL REFERENCES roots(path) ON DELETE CASCADE,source_hash TEXT NOT NULL,error TEXT NOT NULL,mtime INTEGER,size INTEGER);
 CREATE INDEX IF NOT EXISTS conversion_failures_root ON conversion_failures(root);
 CREATE INDEX IF NOT EXISTS conversions_output ON conversions(output);
 CREATE INDEX IF NOT EXISTS index_issues_root ON index_issues(root);
 CREATE TABLE IF NOT EXISTS documents(id INTEGER PRIMARY KEY AUTOINCREMENT,root TEXT NOT NULL,path TEXT UNIQUE NOT NULL,name TEXT NOT NULL,hash TEXT NOT NULL,mtime INTEGER NOT NULL,size INTEGER NOT NULL DEFAULT 0);
 CREATE TABLE IF NOT EXISTS chunks(id INTEGER PRIMARY KEY AUTOINCREMENT,document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,heading TEXT NOT NULL,ranges TEXT NOT NULL,start_line INTEGER NOT NULL,end_line INTEGER NOT NULL,spans TEXT NOT NULL DEFAULT '[]');
 CREATE INDEX IF NOT EXISTS chunks_doc ON chunks(document_id);
 CREATE INDEX IF NOT EXISTS docs_root ON documents(root);
 CREATE VIRTUAL TABLE IF NOT EXISTS chunk_fts USING fts5(title,heading,body,content='',contentless_delete=1);
 CREATE VIRTUAL TABLE IF NOT EXISTS chunk_vocab USING fts5vocab(chunk_fts,'col');
 CREATE TABLE IF NOT EXISTS preferences(id INTEGER PRIMARY KEY CHECK(id=1),value TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS conversations(id TEXT PRIMARY KEY,title TEXT NOT NULL,messages TEXT NOT NULL,updated INTEGER NOT NULL,deleted INTEGER NOT NULL DEFAULT 0);
 CREATE INDEX IF NOT EXISTS conversation_history ON conversations(deleted,coalesce(json_extract(messages,'$[0].help'),0),updated DESC,id,title);
 CREATE TABLE IF NOT EXISTS drafts(path TEXT PRIMARY KEY,value TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS metadata(id INTEGER PRIMARY KEY CHECK(id=1),version INTEGER NOT NULL);
 CREATE TABLE IF NOT EXISTS pending_search_refresh(document_id INTEGER PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE);
 CREATE TABLE IF NOT EXISTS retrieval_titles(document_id INTEGER PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,name TEXT NOT NULL,terms TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS retrieval_vocabulary(document_id INTEGER PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,terms TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS explore_summaries(document_id INTEGER PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,hash TEXT NOT NULL,algorithm INTEGER NOT NULL,terms TEXT NOT NULL);
 INSERT OR IGNORE INTO metadata VALUES(1,0);
")?;
        db.execute_batch(notes_index::SCHEMA)?;
        db.execute_batch(crate::scheduled::SCHEMA)?;
        let has_dismissed: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('scheduled_results') WHERE name='dismissed')",
            [], |row| row.get(0),
        )?;
        if !has_dismissed {
            db.execute("ALTER TABLE scheduled_results ADD COLUMN dismissed INTEGER NOT NULL DEFAULT 0", [])?;
        }
        let has_size: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('documents') WHERE name='size')",
            [],
            |r| r.get(0),
        )?;
        let has_file_log: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('index_history') WHERE name='file_log')",
            [], |r| r.get(0),
        )?;
        if !has_file_log {
            db.execute("ALTER TABLE index_history ADD COLUMN file_log TEXT", [])?;
        }
        let has_summary: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('index_history') WHERE name='summary')",
            [], |row| row.get(0),
        )?;
        if !has_summary {
            db.execute("ALTER TABLE index_history ADD COLUMN summary TEXT", [])?;
        }
        let has_conversion_mtime: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('conversions') WHERE name='mtime')",
            [], |r| r.get(0),
        )?;
        if !has_conversion_mtime {
            db.execute_batch("ALTER TABLE conversions ADD COLUMN mtime INTEGER; ALTER TABLE conversions ADD COLUMN size INTEGER;")?;
        }
        if !has_size {
            db.execute(
                "ALTER TABLE documents ADD COLUMN size INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        let has_spans: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('chunks') WHERE name='spans')",
            [],
            |r| r.get(0),
        )?;
        if !has_spans {
            db.execute_batch("BEGIN; ALTER TABLE chunks ADD COLUMN spans TEXT NOT NULL DEFAULT '[]'; DELETE FROM chunk_fts; DELETE FROM chunks; UPDATE documents SET hash=''; UPDATE metadata SET version=version+1; COMMIT;")?;
        }
        let stores_body: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('documents') WHERE name='body')",
            [],
            |r| r.get(0),
        )?;
        if stores_body {
            db.execute_batch("BEGIN;
                DROP TABLE chunk_vocab;
                DROP TABLE chunk_fts;
                DELETE FROM chunks;
                ALTER TABLE documents DROP COLUMN body;
                CREATE VIRTUAL TABLE chunk_fts USING fts5(title,heading,body,content='',contentless_delete=1);
                CREATE VIRTUAL TABLE chunk_vocab USING fts5vocab(chunk_fts,'col');
                UPDATE documents SET hash='';
                UPDATE roots SET status='pending',error=NULL;
                UPDATE metadata SET version=version+1;
                COMMIT;
                VACUUM;")?;
        }
        if schema_version > 0 && schema_version < 7 {
            db.execute_batch("BEGIN; DELETE FROM chunk_fts; DELETE FROM chunks; UPDATE documents SET hash=''; UPDATE roots SET status='pending',error=NULL; UPDATE metadata SET version=version+1; COMMIT;")?;
        }
        if schema_version < 12 && db.query_row(
            "SELECT EXISTS(SELECT 1 FROM documents WHERE lower(path) GLOB '*.html' OR lower(path) GLOB '*.htm' OR lower(path) GLOB '*.md' OR lower(path) GLOB '*.markdown')",
            [], |row| row.get::<_, bool>(0),
        )? {
            // Refresh document indexes for table slicing and embedded-resource filtering.
            // Source files and indexes for other file types remain intact.
            db.execute_batch("BEGIN;
                CREATE TEMP TABLE resource_refresh AS SELECT id FROM documents WHERE lower(path) GLOB '*.html' OR lower(path) GLOB '*.htm' OR lower(path) GLOB '*.md' OR lower(path) GLOB '*.markdown';
                DELETE FROM chunk_fts WHERE rowid IN (SELECT id FROM chunks WHERE document_id IN (SELECT id FROM resource_refresh));
                DELETE FROM chunks WHERE document_id IN (SELECT id FROM resource_refresh);
                DELETE FROM retrieval_vocabulary WHERE document_id IN (SELECT id FROM resource_refresh);
                DELETE FROM explore_summaries WHERE document_id IN (SELECT id FROM resource_refresh);
                UPDATE documents SET hash='' WHERE id IN (SELECT id FROM resource_refresh);
                UPDATE roots SET status='pending',error=NULL WHERE path IN (SELECT root FROM documents WHERE id IN (SELECT id FROM resource_refresh));
                DROP TABLE resource_refresh;
                UPDATE metadata SET version=version+1;
                PRAGMA user_version=12;
                COMMIT;")?;
        }
        if schema_version < INDEX_SCHEMA_VERSION {
            // Keep the previous search results available until each replacement is committed.
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
            if version < 13 {
                tx.execute("INSERT OR IGNORE INTO pending_search_refresh SELECT id FROM documents", [])?;
                tx.execute("UPDATE roots SET status='pending' WHERE status='ready'", [])?;
                tx.pragma_update(None, "user_version", INDEX_SCHEMA_VERSION)?;
            }
            tx.commit()?;
        }
        let storage = if schema_version == 0 { ConversionStorage::AppData } else { ConversionStorage::Library };
        let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let has_import_interval: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('chat_import_schedules') WHERE name='interval_minutes')",
            [], |row| row.get(0),
        )?;
        if !has_import_interval {
            transaction.execute("ALTER TABLE chat_import_schedules ADD COLUMN interval_minutes INTEGER", [])?;
        }
        transaction.execute("INSERT OR IGNORE INTO preferences VALUES(1,?)", [serde_json::json!({"conversion_storage":storage,"update_source_migrated":true}).to_string()])?;
        let mut saved: String = transaction.query_row("SELECT value FROM preferences WHERE id=1", [], |row| row.get(0))?;
        let mut preferences: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&saved)?;
        if preferences.get("update_source_migrated").and_then(serde_json::Value::as_bool) != Some(true) {
            if let Some(config) = preferences.get_mut("updates") {
                let previous: UpdateSettings = serde_json::from_value(config.clone())?;
                if matches!(previous.source, UpdateSource::Github)
                    && is_official_update_repository(&previous.github_url)
                    && matches!(previous.website_url.trim(), "" | OFFICIAL_UPDATE_MANIFEST)
                {
                    config["source"] = "github".into();
                    config["website_url"] = OFFICIAL_UPDATE_MANIFEST.into();
                    config["follow_language"] = true.into();
                }
            } else {
                preferences.insert("updates".into(), serde_json::to_value(UpdateSettings {
                    source: UpdateSource::Github,
                    ..UpdateSettings::default()
                })?);
            }
            preferences.insert("update_source_migrated".into(), true.into());
            saved = serde_json::to_string(&preferences)?;
            transaction.execute("UPDATE preferences SET value=? WHERE id=1", [&saved])
                .context("无法保存更新源迁移结果")?;
        }
        let previous: Settings = serde_json::from_str(&saved)?;
        transaction.commit()?;
        let store = Self::from_connection(path, db, location_file)?;
        store.remove_indexed_attachments()?;
        if previous.retrieval_version < crate::sag2_v10::VERSION {
            let updated = store.settings()?;
            if previous.retrieval.chunk_chars != updated.retrieval.chunk_chars {
                store.invalidate_index()?;
            }
            store.save_settings(&updated)?;
        }
        *store.runtime.write().expect("runtime settings poisoned") = store.settings()?.runtime;
        Ok(store)
    }
    /// Attach a local reader without creating or migrating the daemon's database.
    #[cfg(test)]
    pub(crate) fn open_read_only(path: &Path) -> Result<Self> {
        Self::open_read_only_with_location(path, &sag_protocol::data_directory_config()?)
    }
    pub(crate) fn open_read_only_with_location(path: &Path, location_file: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .context("无法只读打开索引，请先通过 SAG Wiki 或 sag add 建立索引")?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        anyhow::ensure!(version == INDEX_SCHEMA_VERSION,
            "索引版本 {version} 与当前版本 {INDEX_SCHEMA_VERSION} 不兼容，请先使用匹配版本的 SAG Wiki 打开索引");
        register_rank(&db)?;
        db.busy_timeout(Duration::from_secs(5))?;
        let store = Self::from_connection(path, db, location_file)?;
        anyhow::ensure!(store.indexed_attachment_subtrees(&store.connection())?.is_empty(),
            "旧索引包含聊天照片资料，请先使用 SAG Wiki 以可写方式打开索引以完成清理");
        *store.runtime.write().expect("runtime settings poisoned") = store.settings()?.runtime;
        Ok(store)
    }
    fn from_connection(path: &Path, db: Connection, location_file: &Path) -> Result<Self> {
        // Slots are cheap; open read connections only when a configured worker is used.
        // Scoped statistics use slots 1..=64 so fast search can always use slot 0.
        let query_readers = Arc::new((0..=64).map(|_| Mutex::new(None)).collect());
        let mut attachment_backups = crate::data_directory::known_attachment_paths(&db, location_file)?;
        // A previously recorded mount or library root may now be a symlink.
        let resolved = attachment_backups.iter().filter_map(|path| path.canonicalize().ok()).collect::<Vec<_>>();
        attachment_backups.extend(resolved);
        attachment_backups.sort();
        attachment_backups.dedup();
        Ok(Self {
            indexing: crate::index_status::IndexControl::default(),
            docling: Arc::new(crate::docling::Docling::new(&path.canonicalize()?.parent().unwrap())),
            attachment_backups: Arc::new(attachment_backups),
            db: Arc::new(Mutex::new(db)),
            query_readers,
            query_path: path.to_path_buf(),
            runtime: Arc::new(RwLock::new(Default::default())),
            query_cache: Arc::new(Mutex::new(QueryCache::default())),
            names: Arc::default(),
            folder_times: Arc::default(),
            text_preparation: PreparationBudget::new(TEXT_PREPARATION_BUDGET),
            enhancement_sources: Arc::new(Mutex::new(HashMap::new())),
            deferred_refresh: Arc::new(Mutex::new(HashSet::new())),
            conversion_storage_access: Arc::new(RwLock::new(())),
        })
    }
    /// A separate progress lane over the same database, parser pool and budgets.
    pub(crate) fn fork_for_enhancement(&self) -> Self {
        Self {
            indexing: self.indexing.for_lane(crate::index_status::IndexLane::Enhancement),
            docling: self.docling.clone(),
            attachment_backups: self.attachment_backups.clone(),
            db: self.db.clone(),
            query_readers: self.query_readers.clone(),
            query_path: self.query_path.clone(),
            runtime: self.runtime.clone(),
            query_cache: self.query_cache.clone(),
            names: self.names.clone(),
            folder_times: self.folder_times.clone(),
            text_preparation: self.text_preparation.clone(),
            enhancement_sources: self.enhancement_sources.clone(),
            deferred_refresh: self.deferred_refresh.clone(),
            conversion_storage_access: self.conversion_storage_access.clone(),
        }
    }
    fn query_reader(&self, index: usize) -> Result<MutexGuard<'_, Option<Connection>>> {
        let mut slot = self.query_readers[index].lock().expect("query reader mutex poisoned");
        if slot.is_none() {
            let reader = Connection::open_with_flags(&self.query_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            register_rank(&reader)?;
            reader.busy_timeout(Duration::from_secs(5))?;
            *slot = Some(reader);
        }
        Ok(slot)
    }
    fn runtime_settings(&self) -> sag_protocol::runtime::RuntimeSettings { self.runtime.read().expect("runtime settings poisoned").clone() }
    pub fn connection(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().expect("database mutex poisoned")
    }
    pub fn version(&self) -> Result<i64> {
        Ok(self
            .connection()
            .query_row("SELECT version FROM metadata WHERE id=1", [], |r| r.get(0))?)
    }
    pub fn settings(&self) -> Result<Settings> {
        let value: Option<String> = self
            .connection()
            .query_row("SELECT value FROM preferences WHERE id=1", [], |r| r.get(0))
            .optional()?;
        let mut settings = match value {
            Some(v) => {
                let mut settings: Settings = serde_json::from_str(&v)?;
                if settings.retrieval_version < crate::sag2_v10::VERSION {
                    let r = &settings.retrieval;
                    if r.candidate_k == 50 && r.seed_k == 10 && r.max_hops == 1 && r.expansion_term_limit == 20 && r.top_k == 10 && r.chunk_chars == 1000 {
                        settings.retrieval = Retrieval::default();
                    }
                    settings.retrieval.max_hops = settings.retrieval.max_hops.min(2);
                    settings.retrieval_version = crate::sag2_v10::VERSION;
                }
                settings
            },
            None => Settings::default(),
        };
        if follows_official_update_language(&settings.updates) {
            settings.updates.source = UpdateSource::Website;
        }
        // A hosted provider is switched on by its saved key; the local provider
        // parses with a command on this machine and never has one.
        settings.mineru.enabled = matches!(settings.document_parser, None | Some(DocumentParser::Mineru))
            && (settings.mineru.provider == sag_protocol::mineru::MineruProvider::Local
                || crate::mineru::has_key(self.docling.data_directory(), &settings.mineru)?);
        // The proxy password is kept with the model keys and only attached in memory.
        settings.model_proxy = settings.model_proxy
            .with_stored_password(crate::models::proxy_password(self.docling.data_directory())?);
        Ok(settings)
    }
    pub fn validate_settings(s: &Settings) -> Result<()> {
        s.runtime.validate().map_err(anyhow::Error::msg)?;
        crate::model_http::validate_proxy(&s.model_proxy)?;
        if s.answer.auth_mode != ModelAuthMode::Bearer {
            bail!("问答模型需要 API Key 鉴权；无需鉴权选项仅适用于 Jev")
        }
        anyhow::ensure!(s.search_summary_sources > 0, "自动问答参考数量必须大于 0");
        anyhow::ensure!(s.search_summary_model.is_empty() || s.answer.models.contains(&s.search_summary_model), "总结模型必须从可选问答模型中选择");
        anyhow::ensure!(s.document_parser != Some(DocumentParser::Vision)
            || (!s.document_parser_model.is_empty() && s.answer.models.contains(&s.document_parser_model)), "解析模型必须从可选问答模型中选择");
        anyhow::ensure!(!s.photo_vision
            || (!s.document_parser_model.is_empty() && s.answer.models.contains(&s.document_parser_model)), "照片解析模型必须从可选问答模型中选择");
        if !sag_protocol::locales::supports_interface_language(&s.language) {
            bail!("不支持的界面语言")
        }
        if s.max_tool_calls > 100 {
            bail!("每轮工具调用上限应为 0–100，0 表示不限制")
        }
        let mut ids = HashSet::new();
        for server in &s.mcp_servers {
            crate::mcp::validate(server)?;
            if server.id == crate::local_tools::ID || !ids.insert(&server.id) {
                bail!("MCP 服务 ID 重复")
            }
        }
        crate::skills::validate(s)?;
        for profile in s.model_profiles.values() {
            if profile.mcp_servers.iter().any(|id| !ids.contains(id))
                || profile.mcp_tools.keys().any(|id| id != crate::sag_mcp::ID && id != crate::local_tools::ID && !ids.contains(id))
            {
                bail!("模型绑定的 MCP 服务不存在")
            }
            if profile.mcp_tools.get(crate::sag_mcp::ID).is_some_and(|tools| tools.iter().any(|tool| !crate::sag_mcp::NAMES.contains(&tool.as_str()))) {
                bail!("模型绑定了未知的 SAG 工具")
            }
            if profile.mcp_tools.get(crate::local_tools::ID).is_some_and(|tools| tools.iter().any(|name| !crate::local_tools::NAMES.contains(&name.as_str()))) {
                bail!("模型绑定了未知的本地工具")
            }
        }
        if !(1..=64).contains(&s.index_workers) {
            bail!("索引并行数应为 1–64")
        }
        if !(1..=16).contains(&s.conversion_workers) {
            bail!("转换并行数应为 1–16")
        }
        let r = &s.retrieval;
        if !(10..=100).contains(&r.candidate_k)
            || !(1..=20).contains(&r.seed_k)
            || !(1..=500).contains(&r.expansion_term_limit)
            || r.max_hops > 2
            || !(1..=100).contains(&r.top_k)
            || !(400..=12000).contains(&r.chunk_chars)
        {
            bail!("检索参数超出允许范围")
        }
        for m in [&s.answer, &s.jev] {
            if let Some(headers) = &m.headers {
                crate::models::validate_model_headers(headers)?;
            }
            let u = reqwest::Url::parse(&m.url).context("接口地址无效")?;
            if !matches!(u.scheme(), "http" | "https") || m.model.trim().is_empty() {
                bail!("请填写 HTTP(S) 接口地址与模型名称")
            }
        }
        if (1..4096).contains(&s.answer_context_tokens) {
            bail!("回答上下文预算请填 0 或至少 4096 tokens")
        }
        if !(10..=600).contains(&s.timeout_secs) {
            bail!("超时应为 10–600 秒")
        }
        Ok(())
    }
    // Only touch the server that issued the request. A name can be shared by
    // several services, and the connection may have been edited while waiting.
    pub(crate) fn mcp_confirmation_required(&self, server: &McpServer, always_allow: bool) -> Result<bool> {
        let db = self.connection();
        let (index, raw): (usize, String) = db.query_row(
            "SELECT item.key, item.value FROM preferences, json_each(preferences.value, '$.mcp_servers') AS item
             WHERE preferences.id=1 AND item.value->>'id'=?1",
            [&server.id], |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?.context("绑定的 MCP 服务不存在")?;
        let saved: McpServer = serde_json::from_str(&raw)?;
        anyhow::ensure!(saved.transport == server.transport && saved.url == server.url &&
            saved.command == server.command && saved.args == server.args, "MCP 服务连接已更改，请重新提问");
        if always_allow {
            db.execute("UPDATE preferences SET value=json_set(value, ?1, json('false')) WHERE id=1",
                [format!("$.mcp_servers[{index}].require_confirmation")])?;
        }
        Ok(saved.require_confirmation && !always_allow)
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        Self::validate_settings(s)?;
        let current = self.settings()?.conversion_storage;
        let _storage = if current != s.conversion_storage {
            Some(self.conversion_storage_access.try_write()
                .map_err(|_| anyhow::anyhow!("请等待当前索引完成，再更改转换结果存放位置"))?)
        } else { None };
        let _unchanged_storage = _storage.is_none().then(|| self.conversion_storage_access.read().unwrap());
        let previous = self.settings()?;
        anyhow::ensure!(_storage.is_some() || previous.conversion_storage == s.conversion_storage,
            "转换结果存放位置已更改，请重新打开设置");
        let mut settings = s.clone();
        // A settings payload without the field came from an older client; keep
        // what is stored. An explicit empty map still clears the headers.
        if settings.answer.headers.is_none() {
            settings.answer.headers = previous.answer.headers.clone();
        }
        if settings.jev.headers.is_none() {
            settings.jev.headers = previous.jev.headers.clone();
        }
        let migration = if _storage.is_some() {
            settings.conversion_storage = self.validate_conversion_storage(&settings.conversion_storage)?;
            self.prepare_conversion_migration(&previous.conversion_storage, &settings.conversion_storage)?
        } else { Vec::new() };
        // Older CLIs discard the locale policy fields when rewriting preferences.
        // Persist the recognizable GitHub defaults so reopening can restore the policy.
        if follows_official_update_language(&settings.updates) {
            settings.updates.source = UpdateSource::Github;
        }
        // A typed proxy password goes to credentials.json; the preferences row never stores it.
        // Turning authentication off sends an empty password, which removes the stored one;
        // a cleared username on its own keeps it, so a slip never discards a secret.
        settings.model_proxy.url = settings.model_proxy.url.trim().to_owned();
        settings.model_proxy.username = settings.model_proxy.username.trim().to_owned();
        settings.model_proxy.bypass = settings.model_proxy.bypass.trim().to_owned();
        let data_dir = self.docling.data_directory();
        let typed = settings.model_proxy.password.as_deref();
        if settings.model_proxy.username.is_empty() {
            if settings.model_proxy.mode == ProxyMode::Custom && typed.is_some_and(|value| !value.is_empty()) {
                bail!("请填写代理用户名")
            }
            if typed == Some("") && previous.model_proxy.has_password {
                crate::models::save_proxy_password(data_dir, None)?;
            }
        } else if let Some(password) = typed.filter(|value| !value.is_empty()) {
            crate::models::save_proxy_password(data_dir, Some(password))?;
        }
        settings.model_proxy.password = None;
        settings.model_proxy.stored_password = None;
        let mut db = self.connection();
        let transaction = db.transaction()?;
        crate::skills::save(&transaction, &mut settings.custom_skills, &previous.custom_skills)?;
        transaction.execute("INSERT INTO preferences VALUES(1,json_set(?, '$.update_source_migrated', json('true'))) ON CONFLICT(id) DO UPDATE SET value=excluded.value",[serde_json::to_string(&settings)?])?;
        if previous.file_types != s.file_types || previous.excluded != s.excluded || previous.convert_other_formats != s.convert_other_formats || previous.conversion_formats != s.conversion_formats {
            transaction.execute("UPDATE metadata SET version=version+1", [])?;
        }
        self.commit_conversion_migration(transaction, migration)?;
        *self.runtime.write().expect("runtime settings poisoned") = s.runtime.clone();
        self.clear_jev_cache();
        Ok(())
    }
    pub fn roots(&self) -> Result<Vec<Root>> {
        let c = self.connection();
        let mut q=c.prepare("SELECT path,name,status,error,(SELECT COUNT(*) FROM documents d WHERE d.root=r.path) FROM roots r ORDER BY rowid")?;
        let rows = q
            .query_map([], |r| {
                Ok(Root {
                    path: r.get(0)?,
                    name: r.get(1)?,
                    status: r.get(2)?,
                    error: r.get(3)?,
                    count: r.get::<_, i64>(4)? as usize,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
    pub fn indexed_file_count(&self, directory: &Path) -> Result<usize> {
        let path = path_text(directory)?;
        let prefix = format!("{}{}", path.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
        Ok(self.connection().query_row(
            // Converted documents live under .sag-converted; count them by their source path.
            "SELECT COUNT(*) FROM documents d WHERE d.path=?1 OR instr(d.path,?2)=1
               OR EXISTS(SELECT 1 FROM conversions c WHERE c.output=d.path AND c.valid=1
                         AND (c.source=?1 OR instr(c.source,?2)=1))",
            params![path, prefix], |row| row.get::<_, i64>(0),
        )? as usize)
    }
    pub fn folder_index_options(&self, directory: &Path) -> Result<FolderIndexOptions> {
        let directory = self.authorize(directory)?;
        if !directory.is_dir() { bail!("请选择文件夹") }
        let root = self.roots()?.into_iter().find(|root| directory.starts_with(&root.path)).unwrap();
        let mut rules = crate::folder_index::Rules::new(Path::new(&root.path), &self.settings()?)?;
        Ok(rules.directory(&directory)?.clone())
    }
    pub fn save_folder_index_options(&self, path: &Path, options: &FolderIndexOptions, rebuild: bool) -> Result<String> {
        let path = self.authorize(path)?;
        if !path.is_dir() { bail!("请选择文件夹") }
        let previous = self.folder_index_options(&path)?;
        if options.convert_other_formats
            && (!previous.convert_other_formats || previous.conversion_formats != options.conversion_formats)
        {
            self.docling.require_formats(&crate::conversion::local_formats(&options.conversion_formats,&self.settings()?))?;
        }
        let root = self.roots()?.into_iter().find(|root| path.starts_with(&root.path)).unwrap().path;
        let mut db = self.connection();
        let tx = db.transaction()?;
        let status: String = tx.query_row("SELECT status FROM roots WHERE path=?", [&root], |row| row.get(0))?;
        if status == "pending" || status == "indexing" || self.indexing.status().tasks.iter().any(|task|task.path==root) { bail!("此文件夹正在索引，请完成后再修改索引设置") }
        crate::folder_index::write(&path, options)?;
        if rebuild {
            Self::remove_indexed_under_tx(&tx, &root, &path)?;
        }
        tx.execute("UPDATE roots SET status='pending',error=NULL WHERE path=?", [&root])?;
        tx.commit()?;
        Ok(root)
    }
    pub fn prepare_reindex(&self) -> Result<Vec<String>> {
        let upgrade_ocr = self.docling.has_profile(sag_protocol::DoclingProfile::Documents)
            || self.settings()?.mineru.enabled;
        let mut db = self.connection();
        let tx = db.transaction()?;
        let busy: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM roots WHERE status IN ('pending','indexing'))",
            [], |row| row.get(0),
        )?;
        if busy || !self.indexing.status().tasks.is_empty() { bail!("正在索引，请等待当前任务完成") }
        let roots = {
            let mut query = tx.prepare("SELECT path FROM roots ORDER BY rowid")?;
            let rows = query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
            rows
        };
        tx.execute("UPDATE roots SET status='pending'", [])?;
        // An explicit reindex asks to retry files whose remembered failure has not
        // otherwise expired.
        tx.execute("DELETE FROM conversion_failures", [])?;
        // Explicitly upgrade system OCR with the available document parser while
        // keeping its searchable output until the enhancement is published.
        if upgrade_ocr {
            tx.execute("INSERT INTO conversion_states(source,root,status)
                SELECT source,root,'awaiting_ocr' FROM conversions WHERE valid=1 AND source_hash GLOB 'local-ocr-v1:*'
                ON CONFLICT(source) DO UPDATE SET status=excluded.status,error=NULL", [])?;
        }
        tx.commit()?;
        Ok(roots)
    }
    fn reclaim_storage(&self, db: &Connection) -> Result<()> {
        // Finish active read snapshots before reclaiming pages and truncating WAL.
        let _readers: Vec<_> = self.query_readers.iter()
            .map(|reader| reader.lock().expect("query reader mutex poisoned"))
            .collect();
        db.execute_batch("VACUUM;").context("数据已删除，但数据库空间回收失败")?;
        let busy: i64 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
        if busy != 0 { bail!("数据已删除，但数据库日志仍在使用，请稍后再次清除以完成清理") }
        Ok(())
    }
    pub fn remove_all_roots(&self) -> Result<()> {
        let _storage = self.conversion_storage_access.read().unwrap();
        let mut db = self.connection();
        let tx = db.transaction()?;
        let busy: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM roots WHERE status IN ('pending','indexing'))",
            [], |row| row.get(0),
        )?;
        if busy || !self.indexing.status().tasks.is_empty() { bail!("正在索引，请等待当前任务完成后再移除所有文件夹") }
        tx.execute_batch("DELETE FROM chunk_fts;
            DELETE FROM documents;
            DELETE FROM index_issues;
            DELETE FROM roots;
            UPDATE metadata SET version=version+1;")?;
        tx.commit()?;
        self.reclaim_storage(&db)
    }
    pub fn clear_all_data(&self) -> Result<()> {
        let _storage = self.conversion_storage_access.read().unwrap();
        let mut db = self.connection();
        db.execute_batch("PRAGMA secure_delete=ON;")?;
        let tx = db.transaction()?;
        let busy: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM roots WHERE status IN ('pending','indexing'))",
            [], |row| row.get(0),
        )?;
        if busy || !self.indexing.status().tasks.is_empty() { bail!("正在索引，请等待当前任务完成后再清除所有数据") }
        tx.execute_batch("DELETE FROM conversations;
            DELETE FROM index_history;
            DELETE FROM drafts;
            DELETE FROM preferences;
            DELETE FROM chat_imports;
            DELETE FROM agent_artifact_settings;
            DELETE FROM agent_artifact_items;
            DELETE FROM online_sources;
            DELETE FROM chat_import_schedules;
            DELETE FROM scheduled_inputs;
            DELETE FROM scheduled_tasks;
            DELETE FROM scheduled_templates;
            DELETE FROM scheduled_results;
            INSERT INTO preferences VALUES(1,'{\"conversion_storage\":{\"mode\":\"app_data\"},\"update_source_migrated\":true}');
            DELETE FROM chunk_fts;
            DELETE FROM documents;
            DELETE FROM index_issues;
            DELETE FROM roots;
            UPDATE metadata SET version=version+1;")?;
        tx.commit()?;
        *self.runtime.write().expect("runtime settings poisoned") = Default::default();
        sag_protocol::photo::clear_attachments(self.docling.data_directory())?;
        self.clear_tool_results()?;
        self.reclaim_storage(&db)
    }
    pub fn excluded_directories(&self) -> Result<Vec<String>> {
        let db = self.connection();
        let mut query = db.prepare("SELECT path FROM root_exclusions ORDER BY path")?;
        let paths = query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(paths)
    }
    pub(crate) fn attachment_directory(&self) -> PathBuf {
        let path = self.docling.data_directory().join(sag_protocol::photo::ATTACHMENT_DIRECTORY);
        path.canonicalize().unwrap_or(path)
    }
    fn private_attachment_paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        std::iter::once(self.attachment_directory()).chain(self.attachment_backups.iter().cloned())
    }
    fn is_private_attachment(&self, path: &Path) -> bool {
        self.private_attachment_paths().any(|private| path.starts_with(private))
    }
    // A previously registered root can now be reached through a symlink. Walkers
    // and index rows still use its registered path, rather than its current target.
    pub(crate) fn attachment_subtrees(&self, root: &Path) -> Vec<PathBuf> {
        let actual = root.canonicalize().unwrap_or_else(|_| root.to_owned());
        self.private_attachment_paths().filter_map(|private| {
            if actual.starts_with(&private) { Some(root.to_owned()) }
            else { private.strip_prefix(&actual).ok().map(|relative| root.join(relative)) }
        }).collect()
    }
    fn index_exclusions(&self, root: &Path) -> Result<Vec<String>> {
        let mut excluded = self.excluded_directories()?;
        for subtree in self.attachment_subtrees(root) { excluded.push(path_text(&subtree)?); }
        Ok(excluded)
    }
    fn indexed_attachment_subtrees(&self, db: &Connection) -> Result<Vec<(String, PathBuf)>> {
        let roots = db.prepare("SELECT path FROM roots")?.query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut dirty = Vec::new();
        for root in roots {
            let registered = Path::new(&root);
            for subtree in self.attachment_subtrees(registered) {
                let path = path_text(&subtree)?;
                let prefix = format!("{}{}", path.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
                if subtree == registered || db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM documents WHERE root=?1 AND (path=?2 OR instr(path,?3)=1))
                     OR EXISTS(SELECT 1 FROM conversions AS c WHERE root=?1 AND (source=?2 OR instr(source,?3)=1)
                        AND (valid=1 OR EXISTS(SELECT 1 FROM documents WHERE path=c.output)))
                     OR EXISTS(SELECT 1 FROM index_issues WHERE root=?1 AND (path=?2 OR instr(path,?3)=1))
                     OR EXISTS(SELECT 1 FROM conversion_states WHERE root=?1 AND (source=?2 OR instr(source,?3)=1))
                     OR EXISTS(SELECT 1 FROM conversion_failures WHERE root=?1 AND (source=?2 OR instr(source,?3)=1))
                     OR EXISTS(SELECT 1 FROM note_sources WHERE state!='missing' AND (path=?2 OR instr(path,?3)=1))",
                    params![root, path, prefix], |row| row.get::<_, bool>(0),
                )? {
                    dirty.push((root.clone(), subtree));
                }
            }
        }
        Ok(dirty)
    }
    fn remove_indexed_attachments(&self) -> Result<()> {
        let mut db = self.connection();
        let tx = db.transaction()?;
        for (root, subtree) in self.indexed_attachment_subtrees(&tx)? {
            Self::remove_indexed_under_tx(&tx, &root, &subtree)?;
            if subtree == Path::new(&root) {
                tx.execute("DELETE FROM roots WHERE path=?", [&root])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn restore_removed_file(&self, path: &Path) -> Result<String> {
        let canonical = path.canonicalize().context("无法打开这个文件")?;
        self.include_file(path, canonical, true)
    }
    fn include_file(&self, path: &Path, canonical: PathBuf, require_exclusion: bool) -> Result<String> {
        anyhow::ensure!(!self.is_private_attachment(&canonical), "聊天照片不能添加到知识库");
        anyhow::ensure!(path.symlink_metadata()?.is_file() && !crate::docling::in_output(&canonical), "请选择原文件路径");
        let requested: PathBuf = path.components().collect();
        let requested_text = path_text(&requested)?;
        let fallback = (!require_exclusion)
            .then(|| self.path_in_registered_root(canonical.clone()))
            .transpose()?;
        let mut db = self.connection();
        let tx = db.transaction()?;
        let exact_root: Option<String> = tx.query_row(
            "SELECT root FROM root_exclusions WHERE path=?",
            [&requested_text],
            |row| row.get(0),
        ).optional()?;
        let (value, root) = if let Some(root) = exact_root {
            // The listed exclusion belongs to this registered path even if
            // the symlink's destination has since been registered separately.
            let relative = requested.strip_prefix(&root)?;
            anyhow::ensure!(Path::new(&root).canonicalize()?.join(relative) == canonical, "请选择原文件路径");
            (requested_text, root)
        } else {
            let (indexed, root) = fallback.context("只能恢复已移除的文件")?;
            (path_text(&indexed)?, root)
        };
        let restored_root: Option<String> = tx.query_row(
            "DELETE FROM root_exclusions WHERE path=? RETURNING root",
            [&value],
            |row| row.get(0),
        ).optional()?;
        anyhow::ensure!(!Self::path_excluded(&tx, &value)?, "请先重新添加已移除的上级目录");
        tx.commit()?;
        Ok(restored_root.unwrap_or(root))
    }
    fn path_excluded(db: &Connection, path: &str) -> Result<bool> {
        Ok(db.prepare_cached("SELECT EXISTS(SELECT 1 FROM root_exclusions e WHERE e.path=?1 OR instr(?1,e.path || ?2)=1 OR EXISTS(SELECT 1 FROM conversions cv WHERE cv.output=?1 AND (cv.source=e.path OR instr(cv.source,e.path || ?2)=1)))")?.query_row(
            params![path,std::path::MAIN_SEPARATOR.to_string()], |row| row.get(0))?)
    }
    pub fn is_excluded(&self, path: &Path) -> Result<bool> {
        if self.is_private_attachment(path) { return Ok(true); }
        Self::path_excluded(&self.connection(), &path_text(path)?)
    }
    // Scoped searches resolve many paths. Avoid recounting every root's documents per file.
    pub(crate) fn registered_root_paths(&self) -> Result<Vec<String>> {
        let connection = self.connection();
        let mut query = connection.prepare_cached("SELECT path FROM roots ORDER BY rowid")?;
        let paths = query.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(paths)
    }
    pub fn authorize(&self, path: &Path) -> Result<PathBuf> {
        self.authorize_path(path, false)
    }
    pub(crate) fn authorize_path(&self, path: &Path, allow_excluded_item: bool) -> Result<PathBuf> {
        let canonical = path
            .canonicalize()
            .with_context(|| format!("路径不可用：{}", path.display()))?;
        anyhow::ensure!(!self.is_private_attachment(&canonical), "聊天照片不属于知识库");
        let roots = self.registered_root_paths()?;
        let mut allowed = roots.iter().any(|root| canonical.starts_with(root));
        // A converted Markdown file can survive invalidation on disk. Reading it
        // requires a current, authorized source even when storage is inside a root.
        let converted_markdown = crate::docling::converted_markdown(&canonical) && canonical.is_file();
        if !allowed || converted_markdown {
            if let Some(source) = self.conversion_source(&canonical)? {
                anyhow::ensure!(!crate::docling::in_output(&source), "原文件路径不可用");
                self.authorize(&source)?;
                anyhow::ensure!(!self.is_excluded(&canonical)?, "此路径已从知识库移除，请先重新添加");
                return Ok(canonical);
            }
            anyhow::ensure!(!converted_markdown, "转换正文没有可访问的有效来源");
        }
        if !allowed {
            for root in &roots {
                let actual = match Path::new(root).canonicalize() {
                    Ok(path) => path,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error).with_context(|| format!("路径不可用：{root}")),
                };
                if let Ok(relative) = canonical.strip_prefix(actual) {
                    if self.is_excluded(&Path::new(root).join(relative))? {
                        bail!("此路径已从知识库移除，请先重新添加")
                    }
                    allowed = true;
                    break;
                }
            }
        }
        if !allowed {
            bail!("该路径不在已添加的文件夹内")
        };
        // Desktop Reveal and Trash may target the excluded item itself,
        // but it must never reach into an excluded directory.
        let check = if allow_excluded_item {
            canonical.parent().unwrap_or(&canonical)
        } else {
            &canonical
        };
        if self.is_excluded(check)? { bail!("此路径已从知识库移除，请先重新添加") }
        Ok(canonical)
    }
    // Preserve the path namespace used by an index created before a root became a symlink.
    pub(crate) fn indexed_path(&self, path: &Path) -> Result<PathBuf> {
        let canonical = self.authorize(path)?;
        if self.conversion_source(&canonical)?.is_some() { return Ok(canonical); }
        self.path_in_registered_root(canonical).map(|(path, _)| path)
    }
    pub(crate) fn path_in_registered_root(&self, canonical: PathBuf) -> Result<(PathBuf, String)> {
        let roots = self.registered_root_paths()?;
        if let Some(root) = roots.iter().find(|root| canonical.starts_with(root)) {
            return Ok((canonical, root.clone()));
        }
        for root in roots {
            let actual = match Path::new(&root).canonicalize() {
                Ok(path) => path,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error).with_context(|| format!("路径不可用：{root}")),
            };
            if let Ok(relative) = canonical.strip_prefix(actual) {
                return Ok((Path::new(&root).join(relative), root));
            }
        }
        bail!("目录已从知识库移除")
    }
    pub fn add_root(&self, path: &Path) -> Result<String> {
        let _storage = self.conversion_storage_access.read().unwrap();
        let requested = path;
        self.check_add_symlink(requested)?;
        let path = path.canonicalize().context("无法打开这个文件夹")?;
        anyhow::ensure!(!self.is_private_attachment(&path), "聊天照片不能添加到知识库");
        anyhow::ensure!(!crate::docling::in_output(&path), "转换结果目录不能添加为资料文件夹");
        if let ConversionStorage::Custom { directory } = self.settings()?.conversion_storage {
            anyhow::ensure!(!Path::new(&directory).join(crate::docling::OUTPUT_DIRECTORY).starts_with(&path),
                "资料文件夹不能包含自定义转换结果目录");
        }
        if path.is_file() {
            return self.include_file(requested, path, false);
        }
        anyhow::ensure!(path.is_dir(), "请选择文件或文件夹");
        let value = path_text(&path)?;
        let mut db = self.connection();
        let tx = db.transaction()?;
        let roots: Vec<String> = {
            let mut query = tx.prepare("SELECT path FROM roots ORDER BY rowid")?;
            let rows = query.query_map([], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        if let Some(root) = roots.iter().find(|root| path.starts_with(root)) {
            tx.execute("DELETE FROM root_exclusions WHERE path=?", [&value])?;
            if Self::path_excluded(&tx, &value)? { bail!("请先重新添加已移除的上级目录") }
            tx.commit()?;
            return Ok(root.clone());
        };
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        tx.execute(
            "INSERT INTO roots(path,name) VALUES(?,?)",
            params![value, name],
        )?;
        for root in roots
            .iter()
            .filter(|root| Path::new(root).starts_with(&path))
        {
            tx.execute(
                "UPDATE documents SET root=? WHERE root=?",
                params![value, root],
            )?;
            tx.execute("UPDATE index_issues SET root=? WHERE root=?", params![value, root])?;
            tx.execute("UPDATE conversion_failures SET root=? WHERE root=?", params![value, root])?;
            tx.execute("UPDATE root_exclusions SET root=? WHERE root=?", params![value, root])?;
            tx.execute("DELETE FROM roots WHERE path=?", [root])?;
        }
        tx.commit()?;
        Ok(value)
    }
    pub(crate) fn check_add_symlink(&self, path: &Path) -> Result<()> {
        if path.is_symlink() {
            let requested: PathBuf = path.components().collect();
            anyhow::ensure!(!self.is_excluded(&requested)?, "请选择原文件路径");
        }
        Ok(())
    }
    pub fn mark_root_pending(&self, root: &str) -> Result<()> {
        self.connection().execute("UPDATE roots SET status='pending',error=NULL WHERE path=?", [root])?;
        Ok(())
    }
    pub(crate) fn rename_entry(&self, path: &Path, name: &str, data_dir: &Path, file: bool) -> Result<(String, String)> {
        let name = crate::scheduled::folder_name(name).map_err(|e| if file { anyhow::anyhow!("文件名无效") } else { e })?;
        let valid_kind = if file { path.is_file() } else { path.is_dir() };
        if self.authorize(path)? != path || !valid_kind || crate::docling::in_output(path)
            || path.parent().is_none() || data_dir.canonicalize()?.starts_with(path)
            || dirs::home_dir().is_some_and(|home| home.starts_with(path))
        {
            bail!("无法重命名此文件或文件夹")
        }
        let target = path.with_file_name(name);
        let target_text = path_text(&target)?;
        let root = self.roots()?.into_iter().find(|r| path.starts_with(&r.path)).context("此路径不在知识库中")?;
        let _storage = self.conversion_storage_access.read().unwrap();
        let mut db = self.connection();
        let tx = db.transaction()?;
        use crate::index_status::IndexLane;
        if [IndexLane::Primary, IndexLane::Enhancement].iter().any(|lane| self.indexing.is_active(&root.path, *lane)) {
            bail!("请等待索引完成后再重命名")
        }
        if target.try_exists()? || target.is_symlink() || Self::path_excluded(&tx, &target_text)? {
            bail!("已存在同名文件或文件夹")
        }
        tx.execute_batch("PRAGMA defer_foreign_keys=ON")?;
        crate::data_directory::rewrite_references(&tx, Some(&path_text(path)?), |current| {
            let suffix = current.strip_prefix(path).ok()?;
            Some(if suffix.as_os_str().is_empty() { target.clone() } else { target.join(suffix) })
        })?;
        let watch_root = if Path::new(&root.path) == path {
            tx.execute("UPDATE roots SET name=? WHERE path=?", params![name, target_text])?;
            target_text.clone()
        } else {
            if file {
                tx.execute("UPDATE documents SET name=? WHERE path=?", params![name, target_text])?;
            }
            // Relative folder names contribute to the full-text title.
            let prefix = format!("{}{}", target_text, std::path::MAIN_SEPARATOR);
            tx.execute("INSERT OR IGNORE INTO pending_search_refresh SELECT id FROM documents WHERE path=?1 OR instr(path,?2)=1", params![target_text, prefix])?;
            root.path
        };
        move_exclusive(path, &target)?;
        if let Err(error) = tx.commit() {
            move_exclusive(&target, path).with_context(|| format!("数据库更新失败：{error}，无法恢复原名称"))?;
            return Err(error.into());
        }
        *self.folder_times.lock().unwrap() = Default::default();
        Ok((target_text, watch_root))
    }
    pub fn remove_path(&self, path: &Path) -> Result<()> {
        self.remove_path_with(path, Removal::Exclude, || Ok(()))
    }
    // A failed filesystem move leaves the index transaction uncommitted.
    pub(crate) fn remove_path_with(
        &self,
        path: &Path,
        mode: Removal,
        before_commit: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let value = path_text(path)?;
        let roots = self.roots()?;
        if mode != Removal::Clear && roots.iter().any(|root| root.path == value) { return self.remove_root_with(&value, before_commit); }
        let _storage = self.conversion_storage_access.read().unwrap();
        let root = roots.iter().find(|root| path.starts_with(&root.path)).context("此路径不在知识库中")?;
        if !path.is_dir() && !path.is_file() { bail!("只能移除知识库中的文件或文件夹") }
        let mut db = self.connection();
        let tx = db.transaction()?;
        if mode == Removal::Exclude && Self::path_excluded(&tx, &value)? { bail!("此路径已从知识库移除") }
        let prefix = format!("{}{}", value.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
        tx.execute("DELETE FROM root_exclusions WHERE instr(path,?1)=1", [&prefix])?;
        if mode == Removal::Exclude {
            tx.execute("INSERT INTO root_exclusions(path,root) VALUES(?,?)", params![value,root.path])?;
        } else {
            tx.execute("DELETE FROM root_exclusions WHERE path=?", [&value])?;
        }
        Self::remove_indexed_under_tx(&tx, &root.path, path)?;
        tx.execute("UPDATE metadata SET version=version+1", [])?;
        before_commit()?;
        if let Some(sources)=self.enhancement_sources.lock().unwrap().get(&root.path).cloned() {
            if sources.iter().any(|(source,_,_)|Path::new(source).starts_with(path)) {
                self.indexing.cancel_lane(&root.path,crate::index_status::IndexLane::Enhancement);
                self.deferred_refresh.lock().unwrap().insert(root.path.clone());
            }
        }
        tx.commit()?;
        drop(db);
        if root.status == "partial" { self.finish_indexing(&root.path)?; }
        Ok(())
    }
    pub fn remove_root(&self, path: &str) -> Result<()> {
        self.remove_root_with(path, || Ok(()))
    }
    fn remove_root_with(&self, path: &str, before_commit: impl FnOnce() -> Result<()>) -> Result<()> {
        let _storage = self.conversion_storage_access.read().unwrap();
        let settings = self.settings()?;
        let mut c = self.connection();
        let tx = c.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM roots WHERE path=?)",
            [path],
            |r| r.get(0),
        )?;
        if !exists {
            bail!("只能移除已添加的顶层文件夹")
        };
        // Snapshot the latest completed/basic ownership under the writer lock
        // before cascading mappings. Intermediate enhancement turns deliberately
        // avoid rewriting the whole journal for every document.
        self.save_conversion_ownership_from(&tx, path, &settings)?;
        tx.execute("DELETE FROM chunk_fts WHERE rowid IN (SELECT c.id FROM chunks c JOIN documents d ON d.id=c.document_id WHERE d.root=?)",[path])?;
        tx.execute("DELETE FROM documents WHERE root=?", [path])?;
        tx.execute("DELETE FROM roots WHERE path=?", [path])?;
        Self::mark_note_sources_removed_tx(&tx, path, true)?;
        tx.execute("UPDATE metadata SET version=version+1", [])?;
        before_commit()?;
        self.indexing.cancel_root(path);
        tx.commit()?;
        self.indexing.cancel_root(path);
        Ok(())
    }
    pub fn entries(&self, path: &Path, show_hidden: bool) -> Result<Vec<Entry>> {
        self.directory_entries(path, show_hidden, false)
    }
    pub(crate) fn folder_properties(&self, path: &Path, cancelled: impl Fn() -> bool) -> Result<(u64, usize, usize)> {
        let root = self.authorize(path)?;
        anyhow::ensure!(root.is_dir(), "请选择文件夹");
        let excluded: HashSet<_> = self.excluded_directories()?.into_iter().map(PathBuf::from)
            .chain(self.private_attachment_paths()).collect();
        let mut bytes = 0;
        let mut files = 0;
        let mut folders = 0;
        let entries = walkdir::WalkDir::new(root).min_depth(1).follow_root_links(false)
            .into_iter().filter_entry(|entry| !excluded.contains(entry.path()));
        for entry in entries {
            if cancelled() { bail!("已停止") }
            let entry = entry?;
            if entry.file_type().is_dir() {
                folders += 1;
            } else if entry.file_type().is_file() {
                if crate::docling::converted_markdown(entry.path()) && self.authorize(entry.path()).is_err() {
                    continue;
                }
                bytes += entry.metadata()?.len();
                files += 1;
            }
        }
        Ok((bytes, files, folders))
    }
    pub(crate) fn directory_entries(&self, path: &Path, show_hidden: bool, include_removed: bool) -> Result<Vec<Entry>> {
        let path = self.authorize(path)?;
        let mut entries = vec![];
        for item in fs::read_dir(path)? {
            let item = item?;
            let name = item.file_name().to_string_lossy().to_string();
            if !show_hidden && name.starts_with('.') {
                continue;
            };
            let ty = item.file_type()?;
            // The desktop browser may show a removed child for restoration. Opening it
            // still requires authorization, and private attachments are never listed.
            if ty.is_dir() && (if include_removed { self.is_private_attachment(&item.path()) } else { self.is_excluded(&item.path())? }) {
                continue;
            }
            if ty.is_file() && crate::docling::converted_markdown(&item.path()) && self.authorize(&item.path()).is_err() { continue; }
            if ty.is_dir() || ty.is_symlink() || ty.is_file() {
                let (modified_ms, size) = if ty.is_file() || ty.is_dir() {
                    let metadata = match item.metadata() {
                        Ok(metadata) => metadata,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(e) => return Err(e.into()),
                    };
                    (metadata.modified()?.duration_since(UNIX_EPOCH).ok().map(|d| d.as_millis() as u64),
                     ty.is_file().then_some(metadata.len()))
                } else {
                    (None, None)
                };
                entries.push(Entry {
                    path: path_text(&item.path())?,
                    name,
                    directory: ty.is_dir(),
                    symlink: ty.is_symlink(),
                    modified_ms,
                    size,
                })
            }
        }
        entries.sort_by(|a, b| {
            b.directory
                .cmp(&a.directory)
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(entries)
    }
    pub fn document(&self, path: &Path) -> Result<Document> {
        Ok(self.matching_document(path, |_| true)?.unwrap())
    }
    pub(crate) fn read_indexed_lines(
        &self,
        path: &Path,
        start_line: usize,
        limit: usize,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<sag_protocol::ReadOutput> {
        anyhow::ensure!(start_line > 0, "start_line 必须从 1 开始");
        anyhow::ensure!(
            (1..=sag_protocol::READ_MAX_LINES).contains(&limit),
            "limit 必须在 1 到 {} 之间",
            sag_protocol::READ_MAX_LINES
        );
        anyhow::ensure!(self.authorize(path)? == path && path.is_file(), "请选择已索引的文件");
        let indexed = self.indexed_path(path)?;
        let exists: bool = self.connection().query_row(
            "SELECT EXISTS(SELECT 1 FROM documents WHERE path=?)",
            [path_text(&indexed)?],
            |row| row.get(0),
        )?;
        anyhow::ensure!(exists, "文件尚未索引或已从知识库移除");
        let source_path = self.conversion_source(path)?.as_deref().map(path_text).transpose()?;
        let (raw, _permit) = self.matching_input(path, &self.runtime_settings(), || cancel.is_cancelled())?;
        let body = crate::document_text::read_borrowed(path, &raw)?;
        let lines = text::Lines::new(&body);
        let total_lines = lines.spans.len()
            - usize::from(lines.spans.last() == Some(&(body.len(), body.len())));
        let start = start_line - 1;
        anyhow::ensure!(start < total_lines || (start == 0 && total_lines == 0),
            "start_line 超出文件行数 {total_lines}");

        // Bound escaped JSON as well. Each original byte can occupy up to six bytes in JSON.
        const PAGE_BYTES: usize = 64 * 1024;
        let offset = lines.spans[start].0;
        let mut end = start;
        let mut stop = offset;
        while end < total_lines.min(start.saturating_add(limit)) {
            let next = lines.spans.get(end + 1).map_or(body.len(), |line| line.0);
            if next - offset > PAGE_BYTES {
                anyhow::ensure!(end > start, "第 {start_line} 行超过 64 KiB，无法按整行返回");
                break;
            }
            stop = next;
            end += 1;
        }
        anyhow::ensure!(!cancel.is_cancelled(), "已停止");
        anyhow::ensure!(self.authorize(path)? == path, "文件路径已变化，请重新搜索");
        Ok(sag_protocol::ReadOutput {
            path: path_text(path)?,
            source_path,
            start_line,
            end_line: (end > start).then_some(end),
            total_lines,
            next_start_line: (end < total_lines).then_some(end + 1),
            content: body[offset..stop].to_owned(),
        })
    }
    /// Read-only preview. Never enqueue indexing or hand files to a configured remote parser.
    pub(crate) fn preview_document(&self, path: &Path, cancel: impl Fn() -> bool) -> Result<String> {
        let source = self.authorize(path)?;
        anyhow::ensure!(source.is_file() && crate::anydoc::handles(&source), "不支持此文件格式");
        let dir = tempfile::tempdir()?;
        let output = dir.path().join("preview.md");
        match crate::anydoc::convert_with_runtime(&source, &output, &self.runtime_settings(), cancel)? {
            crate::anydoc::Outcome::Converted => Ok(fs::read_to_string(output)?),
            crate::anydoc::Outcome::NeedsOcr(_) => anyhow::bail!("扫描件需要图片识别组件"),
        }
    }
    pub(crate) fn clear_jev_cache(&self) {
        self.query_cache
            .lock()
            .expect("query cache mutex poisoned")
            .jev_results
            .clear();
    }
    pub(crate) fn cached_jev_result(
        &self,
        version: i64,
        key: &JevResultKey,
    ) -> Option<(Vec<Candidate>, Vec<crate::retrieval::Trace>)> {
        let mut cache = self.query_cache.lock().expect("query cache mutex poisoned");
        if !cache.refresh(version) {
            return None;
        }
        if let Some(entry) = cache.jev_results.shift_remove(key) {
            cache.jev_results.insert(key.clone(), entry.clone());
            Some(entry)
        } else {
            None
        }
    }
    pub(crate) fn cache_jev_result(
        &self,
        version: i64,
        key: JevResultKey,
        results: Vec<Candidate>,
        trace: Vec<crate::retrieval::Trace>,
    ) {
        let limit = self.runtime_settings().query_cache_entries.max(1);
        let mut cache = self.query_cache.lock().expect("query cache mutex poisoned");
        if cache.refresh(version) && cache.version == Some(version) {
            cache.jev_results.insert(key, (results, trace));
            while cache.jev_results.len() > limit {
                cache.jev_results.shift_remove_index(0);
            }
        }
    }
    pub(crate) fn has_valid_conversion(&self, source: &Path) -> Result<bool> {
        Ok(self.connection().query_row(
            "SELECT EXISTS(SELECT 1 FROM conversions WHERE source=? AND valid=1)",
            [path_text(source)?], |row| row.get(0),
        )?)
    }
    pub(crate) fn matching_input(&self, path: &Path, runtime: &sag_protocol::runtime::RuntimeSettings, cancelled: impl Fn() -> bool) -> Result<(Vec<u8>, impl Drop)> {
        let reserved = preparation_reservation_with_runtime(path, runtime);
        let permit = self.text_preparation.reserve_with_limit(reserved, runtime.text_preparation_mib * 1024 * 1024, cancelled)?;
        let bytes = read_text_input(path, fs::metadata(path)?.len(), reserved, runtime)?;
        Ok((bytes, permit))
    }
    pub(crate) fn valid_conversion_map(&self) -> Result<HashMap<PathBuf, PathBuf>> {
        let db = self.connection();
        let mut query = db.prepare("SELECT source, output FROM conversions WHERE valid=1")?;
        let rows = query
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut map = HashMap::with_capacity(rows.len());
        for (source, output) in rows {
            map.insert(PathBuf::from(source), PathBuf::from(output));
        }
        Ok(map)
    }
    pub(crate) fn document_path(&self, path: &Path) -> Result<PathBuf> {
        let path = self.authorize(path)?;
        if !crate::docling::is_source(&path) {
            return Ok(path);
        }
        let output: Option<String> = self.connection().query_row("SELECT output FROM conversions WHERE source=? AND valid=1", [path_text(&path)?], |row| row.get(0)).optional()?;
        self.authorize(Path::new(&output.context("请启用对应文件类型并完成转换后查看文档")?))
    }
    pub(crate) fn matching_document(&self, path: &Path, matches: impl FnOnce(&str) -> bool) -> Result<Option<Document>> {
        let path = self.document_path(path)?;
        let raw = fs::read(&path)?;
        let body = crate::document_text::read_borrowed(&path, &raw)?;
        if !matches(&body) { return Ok(None); }
        let id = self
            .connection()
            .query_row(
                "SELECT id FROM documents WHERE path=?",
                [path_text(&path)?],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0);
        Ok(Some(Document {
            id,
            path: path_text(&path)?,
            source_path: self.conversion_source(&path)?.as_deref().map(path_text).transpose()?,
            name: path.file_name().unwrap().to_string_lossy().into(),
            body: body.into_owned(),
            hash: hash(&raw),
        }))
    }
    // Use the original document for scope checks, including external conversion storage.
    pub(crate) fn scoped_outputs(&self, selected: &[String]) -> Result<Vec<String>> {
        let db = self.connection();
        let mut query = db.prepare("SELECT d.path, COALESCE(c.source,d.path) FROM documents d
            LEFT JOIN conversions c ON c.output=d.path WHERE c.source IS NULL OR c.valid=1 ORDER BY d.path")?;
        let mut rows = query.query([])?;
        let mut paths = Vec::new();
        while let Some(row) = rows.next()? {
            let source = Path::new(row.get_ref(1)?.as_str()?);
            if selected.iter().any(|dir| source.starts_with(dir)) {
                paths.push(row.get(0)?);
            }
        }
        Ok(paths)
    }
    pub fn files(&self) -> Result<Vec<FileInfo>> {
        let c = self.connection();
        let mut q = c.prepare("SELECT d.id,d.path,d.name,COALESCE(s.status,'complete'),s.error,c.source FROM documents d LEFT JOIN conversions c ON c.output=d.path LEFT JOIN conversion_states s ON s.source=c.source WHERE c.source IS NULL OR c.valid=1 ORDER BY d.name,d.path")?;
        let rows = q
            .query_map([], |r| {
                Ok(FileInfo {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    source_path: r.get(5)?,
                    name: r.get(2)?,
                    index_status: Some(r.get(3)?),
                    index_error: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
    pub fn save_document(
        &self,
        path: &Path,
        content: &str,
        expected_hash: Option<&str>,
    ) -> Result<Document> {
        if !text::is_markdown(path) {
            bail!("请输入有效的 .md 文件名")
        }
        let target = self.save_text(path, content, expected_hash)?;
        self.document(&target)
    }
    pub(crate) fn save_text(&self, path: &Path, content: &str, expected_hash: Option<&str>) -> Result<PathBuf> {
        let _storage = self.conversion_storage_access.read().unwrap();
        let parent = if expected_hash.is_some() && self.conversion_source(path)?.is_some() {
            self.authorize(path)?.parent().unwrap().to_path_buf()
        } else {
            self.authorize(path.parent().context("缺少父文件夹")?)?
        };
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .context("文件名无效")?;
        let stem = name.split('.').next().unwrap().to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.ends_with(['1', '2', '3', '4', '5', '6', '7', '8', '9']));
        if name.is_empty()
            || reserved
            || name.contains(['/', '\\', ':', '\0', '?', '*', '<', '>', '|', '"'])
            || name.trim_end_matches([' ', '.']) != name
        {
            bail!("请输入有效的 .md 文件名")
        }
        let target = parent.join(name);
        let old = match expected_hash {
            Some(expected) => {
                let p = self.authorize(&target)?;
                let bytes = fs::read(p)?;
                if hash(&bytes) != expected {
                    bail!("文件已被其他程序修改。请先重新读取，当前编辑内容已保留。")
                };
                Some(bytes)
            }
            None => {
                if target.try_exists()? {
                    return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "同名文件已存在，请修改文件名").into());
                };
                None
            }
        };
        let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
        let mut output = normalized;
        let mut original_text = None;
        if let Some(bytes) = &old {
            let decoded = crate::document_text::decode(bytes)?;
            if decoded.body == content {
                return Ok(target);
            }
            if decoded.body.contains("\r\n") {
                output = output.replace('\n', "\r\n")
            };
            original_text = Some(decoded);
        }
        let output = match original_text {
            Some(decoded) => decoded.encode(&output)?,
            None => output.into_bytes(),
        };
        if target
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            bail!("请在系统文件管理器中打开符号链接，应用不会替换链接")
        };
        let mut temp = tempfile::NamedTempFile::new_in(&parent)?;
        if old.is_some() {
            temp.as_file()
                .set_permissions(fs::metadata(&target)?.permissions())?;
        }
        temp.write_all(&output)?;
        temp.as_file().sync_all()?;
        if let Some(bytes) = &old {
            if hash(&fs::read(&target)?) != hash(bytes) {
                bail!("保存前检测到外部修改，未覆盖原文件")
            };
            temp.persist(&target).map_err(|e| e.error)?;
        } else {
            temp.persist_noclobber(&target).map_err(|e| e.error)?;
        }
        Ok(target)
    }
    fn root_status(&self, path: &str, status: &str, error: Option<&str>) -> Result<()> {
        self.connection().execute(
            "UPDATE roots SET status=?,error=? WHERE path=?",
            params![status, error, path],
        )?;
        Ok(())
    }
    pub(crate) fn set_watch_error(&self, root: &str, error: Option<&notify::Error>) -> Result<()> {
        let db = self.connection();
        match error {
            Some(error) => {
                let detail = if matches!(error.kind, notify::ErrorKind::MaxFilesWatch) { WATCH_LIMIT_ERROR.into() } else { error.to_string() };
                db.execute("INSERT INTO root_watch_errors(root,error) SELECT path,?2 FROM roots WHERE path=?1 ON CONFLICT(root) DO UPDATE SET error=excluded.error", params![root,detail])?;
            },
            None => { db.execute("DELETE FROM root_watch_errors WHERE root=?", [root])?; },
        }
        Ok(())
    }
    pub(crate) fn record_watch_limit(&self, root: &str) -> Result<()> {
        self.set_watch_error(root, Some(&notify::Error::new(notify::ErrorKind::MaxFilesWatch)))?;
        let settled: bool = self.connection().query_row(
            "SELECT EXISTS(SELECT 1 FROM roots WHERE path=? AND status IN ('ready','partial'))", [root], |row| row.get(0),
        )?;
        if settled { self.reconcile_finished_root(root)?; }
        Ok(())
    }
    fn finish_indexing(&self, root: &str) -> Result<()> {
        // A failed primary scan (unmounted root or invalid rules) remains an
        // error even if another lane finishes successfully. A new primary
        // attempt explicitly clears it in begin_indexing before retrying.
        let failed:bool=self.connection().query_row("SELECT EXISTS(SELECT 1 FROM roots WHERE path=? AND status='error')",[root],|row|row.get(0))?;
        if failed { return Ok(()); }
        if self.indexing.status().tasks.iter().filter(|task|task.path==root).count()>1 {
            return self.root_status(root,"indexing",None);
        }
        let issues = {
            let db = self.connection();
            let mut query = db.prepare("SELECT path,error FROM index_issues WHERE root=? ORDER BY path")?;
            let rows = query.query_map([root], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let watch_error: Option<String> = self.connection().query_row(
            "SELECT error FROM root_watch_errors WHERE root=?", [root], |row| row.get(0),
        ).optional()?;
        if issues.is_empty() && watch_error.is_none() && self.has_pending_enhancement(root)? {
            self.root_status(root, "pending", None)
        } else if issues.is_empty() && watch_error.is_none() {
            self.root_status(root, "ready", None)
        } else {
            let mut details = if issues.is_empty() { String::new() } else { format!("未能索引 {} 个文件\n\n{}", issues.len(), issues.into_iter()
                .map(|(path, error)| format!("{path}\n{error}")).collect::<Vec<_>>().join("\n\n")) };
            if let Some(error) = watch_error {
                if !details.is_empty() { details.push_str("\n\n"); }
                if error == WATCH_LIMIT_ERROR || error == "OS file watch limit reached."
                    || (error.starts_with("OS file watch limit reached. about [") && error.ends_with(']')) {
                    details.push_str(crate::indexer::WATCH_LIMIT_HINT);
                } else {
                    details.push_str(&format!("文件监听失败，自动更新受限；请在索引设置中重建索引以重试。\n{error}"));
                }
            }
            self.root_status(root, "partial", Some(&details))
        }
    }
    pub fn scan_basic(&self, root: &str, progress: impl Fn(IndexProgress)) -> Result<usize> {
        self.scan_with_mode(root, false, progress)
    }
    /// Complete a bounded batch using the configured conversion worker count.
    /// Service runs this through a shared Store
    /// handle with its own control lane, so primary ingestion remains available.
    pub fn enhance(&self, root: &str, progress: impl Fn(IndexProgress)) -> Result<usize> {
        let _storage = self.conversion_storage_access.read().unwrap();
        if !Path::new(root).is_dir() {
            self.root_status(root,"error",Some("文件夹不可用，请检查磁盘或重新添加"))?;
            bail!("文件夹不可用，请检查磁盘或重新添加");
        }
        let settings = self.settings()?;
        let candidates:Vec<String> = {
            let db=self.connection();
            let mut query=db.prepare("SELECT source FROM conversion_states WHERE root=?1 AND status IN ('basic','enhancing','awaiting_ocr','awaiting_conversion') ORDER BY source LIMIT ?2")?;
            let rows=query.query_map(params![root,settings.conversion_workers as i64],|row|row.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let mut sources=Vec::new();
        let mut snapshots=Vec::new();
        for source in candidates {
            let path = Path::new(&source);
            let eligible = path.is_file() && self.authorize(path).is_ok()
                && fs::symlink_metadata(path).is_ok_and(|meta| !meta.file_type().is_symlink())
                && crate::conversion::should_convert(path, crate::folder_index::Rules::new(Path::new(root), &settings)?.file(path)?, &settings)
                && !ignore_rules::is_ignored(&mut ignore_rules::matcher(Path::new(root)), path, false)?;
            if !eligible {
                self.connection().execute("DELETE FROM conversion_states WHERE source=?", [&source])?;
                self.connection().execute("UPDATE conversions SET valid=0 WHERE source=?", [&source])?;
                self.remove_indexed(&path_text(&self.conversion_path(Path::new(root),path,&settings)?)?)?;
                continue;
            }
            snapshots.push((source.clone(),crate::docling::fingerprint(path)?,crate::conversion::identity(path,&settings)));
            sources.push(PathBuf::from(source));
        }
        if sources.is_empty() { self.reconcile_finished_root(root)?; return Ok(0); }
        self.enhancement_sources.lock().unwrap().insert(root.into(),snapshots);
        let mut _lease = EnhancementLease {sources:self.enhancement_sources.clone(),root:root.into(),control:None};
        if !self.indexing.try_begin(root) { return Ok(0); }
        _lease.control=Some(self.indexing.clone());
        if !self.begin_indexing(root)? { self.indexing.finish(root); return Ok(0); }
        let started_at = now();
        let result = (|| -> Result<usize> {
            self.indexing.checkpoint_root(root)?;
            let issues = self.convert_sources_mode(root, Path::new(root), &sources, &settings, false, &|p| { self.indexing.progress(root,p.count,p.total); progress(p); }, 1)?;
            for (path,error) in issues { self.connection().execute("INSERT INTO index_issues(path,root,error) VALUES(?,?,?) ON CONFLICT(path) DO UPDATE SET root=excluded.root,error=excluded.error", params![path,root,error])?; }
            Ok(sources.len())
        })();
        match &result {
            Ok(_) => self.finish_indexing(root)?,
            Err(error) if !self.indexing.cancelled(root) => self.root_status(root,"error",Some(&error.to_string()))?,
            Err(_) => {},
        }
        let saved = self.record_index_history(root, started_at);
        self.indexing.finish(root);
        self.reconcile_finished_root(root)?;
        saved?;
        result
    }
    pub(crate) fn pending_enhancement_roots(&self) -> Result<Vec<String>> {
        let db=self.connection();
        let mut query=db.prepare("SELECT r.path FROM roots r WHERE r.status!='error' AND EXISTS(SELECT 1 FROM conversion_states s WHERE s.root=r.path AND s.status IN ('basic','enhancing','awaiting_ocr','awaiting_conversion') LIMIT 1) ORDER BY r.path")?;
        let roots=query.query_map([],|row|row.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let deferred=self.deferred_refresh.lock().unwrap();
        Ok(roots.into_iter().filter(|root| !deferred.contains(root)).collect())
    }
    pub(crate) fn needs_deferred_refresh(&self,root:&str)->bool { self.deferred_refresh.lock().unwrap().contains(root) }
    pub(crate) fn complete_deferred_refresh(&self,root:&str) {
        if !self.indexing.is_active(root,crate::index_status::IndexLane::Enhancement) { self.deferred_refresh.lock().unwrap().remove(root); }
    }
    fn reconcile_finished_root(&self,root:&str)->Result<()> {
        if !self.indexing.status().tasks.iter().any(|task|task.path==root)
            && self.roots()?.iter().any(|registered|registered.path==root) { self.finish_indexing(root)?; }
        Ok(())
    }
    fn cancel_enhancement_source(&self,root:&str,source:&str) {
        if self.enhancement_sources.lock().unwrap().get(root).is_some_and(|active|active.iter().any(|item|item.0==source))
            && self.indexing.is_active(root,crate::index_status::IndexLane::Enhancement) {
            self.deferred_refresh.lock().unwrap().insert(root.into());
            self.indexing.cancel_lane(root,crate::index_status::IndexLane::Enhancement);
        }
    }
    pub(super) fn defer_active_enhancement(&self,root:&str,source:&Path,settings:&Settings)->Result<bool> {
        let active=self.enhancement_sources.lock().unwrap().get(root).cloned()
            .and_then(|inputs|inputs.into_iter().find(|item|Path::new(&item.0)==source));
        let Some((active_source,input_hash,identity))=active else { return Ok(false) };
        if Path::new(&active_source)!=source || !self.indexing.is_active(root,crate::index_status::IndexLane::Enhancement) { return Ok(false); }
        self.connection().execute("INSERT OR IGNORE INTO conversion_states(source,root,status,error) SELECT source,root,'basic',NULL FROM conversions WHERE source=? AND source_hash LIKE 'basic-%'",[&active_source])?;
        let changed=crate::docling::fingerprint(source).map_or(true,|hash|hash!=input_hash);
        let cancelled=self.indexing.for_lane(crate::index_status::IndexLane::Enhancement).cancelled(root);
        if changed || cancelled || crate::conversion::identity(source,settings)!=identity {
            self.cancel_enhancement_source(root,&active_source);
            if changed {
                let current:Option<String>=self.connection().query_row("SELECT source_hash FROM conversions WHERE source=?",[&active_source],|row|row.get(0)).optional()?;
                if current.as_deref().and_then(|hash|hash.rsplit(':').next())==Some(input_hash.as_str()) {
                    self.connection().execute("UPDATE conversions SET valid=0 WHERE source=?",[&active_source])?;
                    self.remove_indexed(&path_text(&self.conversion_path(Path::new(root),source,&settings)?)?)?;
                }
            }
        }
        Ok(true)
    }
    pub fn scan(&self, root: &str, progress: impl Fn(IndexProgress)) -> Result<usize> {
        self.scan_with_mode(root, true, progress)
    }
    fn scan_with_mode(&self, root: &str, enhance: bool, progress: impl Fn(IndexProgress)) -> Result<usize> {
        let _storage = self.conversion_storage_access.read().unwrap();
        if !self.begin_indexing(root)? { return Ok(0); }
        let started_at = now();
        self.indexing.begin(root);
        let result = self.indexing.checkpoint_root(root).and_then(|_| self.scan_inner_mode(root, Path::new(root), false, enhance, |p| { self.indexing.progress(root, p.count, p.total); progress(p) }));
        match &result {
            Ok(_) => self.finish_indexing(root)?,
            Err(e) if !self.indexing.cancelled(root) => self.root_status(root, "error", Some(&e.to_string()))?,
            Err(_) => {},
        };
        let saved = self.record_index_history(root, started_at);
        self.indexing.finish(root);
        self.reconcile_finished_root(root)?;
        saved?;
        result
    }
    pub fn update_paths_basic(&self, root: &str, paths: &[PathBuf], progress: impl Fn(IndexProgress)) -> Result<usize> {
        self.update_paths_mode(root,paths,false,progress)
    }
    pub fn update_paths(&self, root: &str, paths: &[PathBuf], progress: impl Fn(IndexProgress)) -> Result<usize> {
        self.update_paths_mode(root,paths,true,progress)
    }
    fn update_paths_mode(&self, root: &str, paths: &[PathBuf], enhance: bool, progress: impl Fn(IndexProgress)) -> Result<usize> {
        let _storage = self.conversion_storage_access.read().unwrap();
        if !self.begin_indexing(root)? { return Ok(0); }
        let started_at = now();
        self.indexing.begin(root);
        let result = self.indexing.checkpoint_root(root).and_then(|_| self.update_paths_inner(root, paths, enhance, |p| { self.indexing.progress(root, p.count, p.total); progress(p) }));
        match &result {
            Ok(_) => self.finish_indexing(root)?,
            Err(error) if !self.indexing.cancelled(root) => self.root_status(root, "error", Some(&error.to_string()))?,
            Err(_) => {},
        }
        let saved = self.record_index_history(root, started_at);
        self.indexing.finish(root);
        self.reconcile_finished_root(root)?;
        saved?;
        result
    }
    fn record_index_history(&self, root: &str, started_at: i64) -> Result<()> {
        let task = self.indexing.task(root);
        let db = self.connection();
        let (name, status, error): (String, String, Option<String>) = db.query_row(
            "SELECT name,status,error FROM roots WHERE path=?", [&task.path],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        let concurrent_status = if status=="indexing" {
            if db.query_row("SELECT EXISTS(SELECT 1 FROM index_issues WHERE root=?)",[root],|row|row.get::<_,bool>(0))? { "partial" } else { "ready" }
        } else { &status };
        let status = if self.indexing.cancelled(root) { "stopped" } else { concurrent_status };
        let mut files = self.indexing.log(root);
        let mut source_query = db.prepare("SELECT source FROM conversions WHERE output=?")?;
        for file in &mut files {
            if let Some(source) = source_query.query_row([&file.path], |row| row.get::<_, String>(0)).optional()? {
                file.path = source;
            }
        }
        let raw = files.iter().map(serde_json::to_string).collect::<serde_json::Result<Vec<_>>>()?.join("\n");
        let (completed, total) = self.indexing.indexed(root);
        let summary = task.summary.as_ref().map(serde_json::to_string).transpose()?;
        db.execute("INSERT INTO index_history(path,name,started_at,finished_at,completed,total,status,error,file_log,summary) VALUES(?,?,?,?,?,?,?,?,?,?)",
            params![task.path, name, started_at, now(), completed, total, status, error, raw, summary])?;
        Ok(())
    }
    pub fn index_history_log(&self, id: i64) -> Result<sag_protocol::IndexHistoryLog> {
        let raw = self.connection().query_row("SELECT file_log FROM index_history WHERE id=?", [id], |row| row.get(0))?;
        Ok(sag_protocol::IndexHistoryLog { raw })
    }
    pub fn authorize_index_history_file(&self, id: i64, path: &str) -> Result<PathBuf> {
        let log = self.index_history_log(id)?;
        let mut found = false;
        if let Some(raw) = log.raw {
            for line in raw.lines() {
                let file: sag_protocol::IndexFileLog = serde_json::from_str(line)?;
                found |= file.path == path;
            }
        }
        if !found { bail!("文件不在该次索引记录中") }
        let path = self.authorize(Path::new(path))?;
        if !path.is_file() { bail!("原文件已不存在") }
        Ok(path)
    }
    pub fn index_history(&self) -> Result<Vec<sag_protocol::IndexHistory>> {
        let db = self.connection();
        let mut query = db.prepare("SELECT id,path,name,started_at,finished_at,completed,total,status,error,summary FROM index_history ORDER BY id DESC LIMIT 100")?;
        let records = query.query_map([], |row| Ok(sag_protocol::IndexHistory {
            id: row.get(0)?, path: row.get(1)?, name: row.get(2)?, started_at: row.get(3)?,
            finished_at: row.get(4)?, completed: row.get(5)?, total: row.get(6)?, status: row.get(7)?, error: row.get(8)?,
            summary: row.get::<_, Option<String>>(9)?.map(|raw| serde_json::from_str(&raw)
                .map_err(|error| rusqlite::Error::FromSqlConversionFailure(9, rusqlite::types::Type::Text, Box::new(error)))).transpose()?,
        }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(records)
    }
    pub fn clear_index_history(&self) -> Result<()> {
        self.connection().execute("DELETE FROM index_history", [])?;
        Ok(())
    }
    fn begin_indexing(&self, root: &str) -> Result<bool> {
        Ok(self.connection().execute(
            "UPDATE roots SET status='indexing',error=NULL WHERE path=?",
            [root],
        )? > 0)
    }
    fn record_index_outcome(&self, root: &str, path: &Path, changed: bool) -> Result<()> {
        let failed: bool = self.connection().query_row(
            "SELECT EXISTS(SELECT 1 FROM index_issues WHERE path=?)", [path_text(path)?], |row| row.get(0),
        )?;
        self.indexing.record_file(root, path, if failed { IndexOutcome::Failed }
            else if changed { IndexOutcome::Updated } else { IndexOutcome::Reused });
        Ok(())
    }
    fn accept_prepared(&self, root: &str, path: &Path, prepared: Option<PreparedFile>) -> Result<()> {
        let changed = if let Some(file) = prepared {
            let mut db = self.connection();
            let tx = db.transaction()?;
            let changed = Self::write_prepared(&tx, root, file)?;
            tx.commit()?;
            changed
        } else { false };
        self.record_index_outcome(root, path, changed)
    }
    fn update_paths_inner(&self, root: &str, paths: &[PathBuf], enhance: bool, progress: impl Fn(IndexProgress)) -> Result<usize> {
        let settings = self.settings()?;
        if !Path::new(root).is_dir() {
            bail!("文件夹不可用，请检查磁盘或重新添加")
        }
        let excluded = self.index_exclusions(Path::new(root))?;
        if paths.iter().any(|path| path.starts_with(root) && ignore_rules::is_rule_file(path)
            && !excluded.iter().any(|directory| path.starts_with(directory))) {
            let directory = if paths.len() == 1 { paths[0].parent().unwrap() } else { Path::new(root) };
            return self.scan_inner_mode(root, directory, true, enhance, progress);
        }
        let mut rules = crate::folder_index::Rules::new(Path::new(root), &settings)?;
        for path in paths.iter().filter(|path| path.starts_with(root) && !crate::docling::in_output(path)) {
            if excluded.iter().any(|directory| path.starts_with(directory)) { continue; }
            let options = rules.file(path)?;
            let converted_descendants = if path.is_dir() || !path.exists() {
                let source = path_text(path)?;
                let prefix = format!("{}{}", source.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
                self.connection().query_row("SELECT EXISTS(SELECT 1 FROM conversions WHERE root=?1 AND (source=?2 OR instr(source,?3)=1))", params![root,source,prefix], |row| row.get::<_, bool>(0))?
            } else { false };
            let new_documents = path.is_dir()
                && !self.conversion_files(Path::new(root), path, &settings, &excluded)?.0.is_empty();
            if crate::conversion::should_convert(path, options, &settings) || converted_descendants || new_documents {
                return self.scan_inner_mode(root, Path::new(root), true, enhance, progress);
            }

        }
        let mut ignore = ignore_rules::matcher(Path::new(root));
        let private: Vec<_> = self.private_attachment_paths().collect();
        enum Work { Directory(DirectoryScan), File(PathBuf), Remove(PathBuf) }
        let mut work = Vec::new();
        let mut total = 0;
        for path in paths {
            if excluded.iter().any(|directory| path.starts_with(directory)) { continue; }
            let Ok(relative) = path.strip_prefix(root) else { continue; };
            if relative.components().any(|part| settings.excluded.iter().any(|name| part.as_os_str() == name.as_str())) { continue; }
            if text::in_hidden_directory(Path::new(root), path, false) {
                work.push(Work::Remove(path.clone()));
                total += 1;
                continue;
            }
            let metadata = match fs::symlink_metadata(path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    work.push(Work::Remove(path.clone()));
                    total += 1;
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            let skip = ignore_rules::is_ignored(&mut ignore, path, metadata.is_dir())?
                || metadata.file_type().is_symlink() || text::in_hidden_directory(Path::new(root), path, metadata.is_dir());
            if skip || {
                let actual = path.canonicalize()?;
                !actual.starts_with(root) || private.iter().any(|directory| actual.starts_with(directory))
            } {
                work.push(Work::Remove(path.clone()));
                total += 1;
            } else if metadata.is_dir() {
                let files = self.index_files(Path::new(root), path, &settings, &excluded, None)?;
                total += files.files.len().max(1);
                work.push(Work::Directory(files));
            } else if metadata.is_file() && Self::indexable_path(path, rules.file(path)?, &settings)
                && (!crate::docling::in_output(path) || self.conversion_outputs()?.contains(&path_text(path)?)) {
                work.push(Work::File(path.clone()));
                total += 1;
            } else {
                work.push(Work::Remove(path.clone()));
                total += 1;
            }
        }
        let mut count = 0;
        let mut completed = 0;
        progress(IndexProgress { count: 0, total });
        self.indexing.phase(root, "indexing", total);
        for item in work {
            self.indexing.checkpoint_root(root)?;
            match item {
                Work::Directory(files) => {
                    count += self.scan_directory(root, &files, &settings, true, None, |p| progress(IndexProgress { count: completed + p.count, total }))?;
                    completed += files.files.len().max(1);
                }
                Work::File(path) => {
                    let result = self.indexing.file(root, &path, || self.prepare_file_with_runtime(root, &path, settings.retrieval.chunk_chars, true, &settings.runtime));
                    self.accept_prepared(root, &path, self.prepared_or_issue(root, &path, result)?)?;
                    count += 1;
                    completed += 1;
                }
                Work::Remove(path) => {
                    count += self.remove_indexed_under(root, &path)?;
                    completed += 1;
                }
            }
            progress(IndexProgress { count: completed, total });
        }
        Ok(count)
    }
    fn remove_indexed_under(&self, root: &str, path: &Path) -> Result<usize> {
        let mut db = self.connection();
        let tx = db.transaction()?;
        let source = path_text(path)?;
        let prefix = format!("{}{}", source.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
        let targets = {
            let mut query = tx.prepare("SELECT DISTINCT d.path FROM documents d LEFT JOIN conversions c ON c.output=d.path WHERE d.root=?1 AND (d.path=?2 OR instr(d.path,?3)=1 OR c.source=?2 OR instr(c.source,?3)=1)")?;
            let targets = query.query_map(params![root, source, prefix], |row| row.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            targets
        };
        let removed = Self::remove_indexed_under_tx(&tx, root, path)?;
        tx.commit()?;
        for target in targets { self.indexing.record_file(root, Path::new(&target), IndexOutcome::Updated); }
        Ok(removed)
    }
    fn remove_indexed_under_tx(tx: &rusqlite::Transaction<'_>, root: &str, path: &Path) -> Result<usize> {
        let source = path_text(path)?;
        let prefix = format!("{}{}", source.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
        let outputs = {
            let mut query = tx.prepare("SELECT output FROM conversions WHERE root=?1 AND (source=?2 OR instr(source,?3)=1)")?;
            let values = query.query_map(params![root,source,prefix], |row| row.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            values
        };
        for output in outputs { Self::remove_indexed_under_tx(tx, root, Path::new(&output))?; }
        tx.execute("UPDATE conversions SET valid=0 WHERE root=?1 AND (source=?2 OR instr(source,?3)=1)", params![root,source,prefix])?;
        let path = source;
        let prefix = format!("{}{}", path.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
        tx.execute("DELETE FROM chunk_fts WHERE rowid IN (SELECT c.id FROM chunks c JOIN documents d ON d.id=c.document_id WHERE d.root=?1 AND (d.path=?2 OR instr(d.path,?3)=1))", params![root,path,prefix])?;
        let removed = tx.execute("DELETE FROM documents WHERE root=?1 AND (path=?2 OR instr(path,?3)=1)", params![root,path,prefix])?;
        tx.execute("DELETE FROM index_issues WHERE root=?1 AND (path=?2 OR instr(path,?3)=1)", params![root,path,prefix])?;
        tx.execute("DELETE FROM conversion_failures WHERE root=?1 AND (source=?2 OR instr(source,?3)=1)", params![root,path,prefix])?;
        tx.execute("DELETE FROM conversion_states WHERE root=?1 AND (source=?2 OR instr(source,?3)=1)", params![root,path,prefix])?;
        Self::mark_note_sources_removed_tx(tx, &path, true)?;
        if removed > 0 { tx.execute("UPDATE metadata SET version=version+1", [])?; }
        Ok(removed)
    }
    fn scan_inner_mode(&self, root: &str, directory: &Path, verify: bool, enhance: bool, progress: impl Fn(IndexProgress)) -> Result<usize> {
        let settings = self.settings()?;
        if !Path::new(root).is_dir() {
            bail!("文件夹不可用，请检查磁盘或重新添加")
        };
        let excluded = self.index_exclusions(Path::new(root))?;
        let files = self.index_files(Path::new(root), directory, &settings, &excluded, Some(false))?;
        let count = self.scan_directory(root, &files, &settings, verify, Some(false), &progress)?;
        let (sources, convert) = self.conversion_files(Path::new(root), directory, &settings, &excluded)?;
        if convert {
            self.convert_sources_mode(root, directory, &sources, &settings, true, &progress, 2)?;
            self.publish_basic_sources(root, &sources, &settings, &progress)?;
        }
        let issues = if convert && enhance { self.convert_sources(root, directory, &sources, &settings, true, &progress)? } else { vec![] };
        let files = self.index_files(Path::new(root), directory, &settings, &excluded, Some(true))?;
        let converted_count = self.scan_directory(root, &files, &settings, false, Some(true), progress)?;
        for (path, error) in issues {
            self.connection().execute("INSERT INTO index_issues(path,root,error) VALUES(?,?,?) ON CONFLICT(path) DO UPDATE SET root=excluded.root,error=excluded.error", params![path,root,error])?;
        }
        Ok(count + converted_count)
    }
    fn conversion_outputs(&self) -> Result<HashSet<String>> {
        let db = self.connection();
        let mut query = db.prepare("SELECT output FROM conversions WHERE valid=1")?;
        let rows = query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
    pub(crate) fn indexable_path(path: &Path, options: &FolderIndexOptions, settings: &Settings) -> bool {
        if crate::docling::in_output(path) {
            text::is_markdown(path) && crate::conversion::should_convert(&path.with_extension(""), options, settings)
        } else if crate::docling::is_source(path) {
            false
        } else if let Some(extensions) = &options.extensions {
            path.extension().and_then(|extension| extension.to_str())
                .is_some_and(|extension| extensions.iter().any(|selected| selected.eq_ignore_ascii_case(extension)))
        } else {
            text::is_indexable(path, &options.file_types)
        }
    }
    fn conversion_files(&self, root: &Path, directory: &Path, settings: &Settings, excluded: &[String]) -> Result<(Vec<PathBuf>, bool)> {
        let excluded = excluded.to_vec();
        let names = settings.excluded.clone();
        let target = directory.to_path_buf();
        let mut rules = crate::folder_index::Rules::new(root, settings)?;
        let mut builder = ignore_rules::builder(root);
        builder.filter_entry(move |entry| !excluded.iter().any(|path| entry.path().starts_with(path))
            && (entry.depth() == 0 || (entry.path().starts_with(&target) || target.starts_with(entry.path()))
            && !crate::docling::in_output(entry.path())
            && !names.iter().any(|name| entry.file_name() == name.as_str())
            && !(entry.file_type().is_some_and(|kind| kind.is_dir()) && entry.file_name().as_encoded_bytes().starts_with(b"."))));
        let mut files = vec![];
        for entry in builder.build() {
            self.indexing.checkpoint_root(&root.to_string_lossy())?;
            let Some(entry) = self.walk_entry(root, entry)? else { continue };
            if let Some(error) = entry.error() { bail!("无法读取项目忽略规则：{error}") }
            if entry.file_type().is_some_and(|kind| kind.is_dir()) { rules.directory(entry.path())?; }
            if entry.path().starts_with(directory) && entry.file_type().is_some_and(|kind| kind.is_file())
                && crate::docling::is_source(entry.path()) && !crate::docling::is_pem_key(entry.path())?
                && crate::conversion::should_convert(entry.path(), rules.file(entry.path())?, settings) {
                files.push(entry.into_path());
            }
        }
        let convert = rules.converts_files() || !files.is_empty();
        Ok((files, convert))
    }
    fn conversion_tools(&self, profile: sag_protocol::DoclingProfile) -> String {
        let component = if !self.docling.has_profile(profile) { "missing" } else {
            match profile {
                sag_protocol::DoclingProfile::Documents => crate::docling_component::VERSION,
                sag_protocol::DoclingProfile::Media => crate::docling_component::MEDIA_VERSION,
            }
        };
        let splitter = if crate::mineru::splitter_path().is_file() { "qpdf" } else { "missing" };
        format!("component={component}:splitter={splitter}")
    }
    fn convert_sources(&self, root: &str, directory: &Path, sources: &[PathBuf], settings: &Settings, prune: bool, progress: &impl Fn(IndexProgress)) -> Result<Vec<(String,String)>> {
        self.convert_sources_mode(root, directory, sources, settings, prune, progress, 0)
    }
    fn convert_sources_mode(&self, root: &str, directory: &Path, sources: &[PathBuf], settings: &Settings, prune: bool, progress: &impl Fn(IndexProgress), mode: u8) -> Result<Vec<(String,String)>> {
        /// The stored source hash for a content hash (or a previously stored
        /// hash, whose last segment is the content hash) under this identity.
        fn hash_for_identity(hash: &str, identity: &str) -> String {
            let content = hash.rsplit(':').next().unwrap_or(hash);
            if identity.is_empty() { content.into() } else { format!("{identity}:{content}") }
        }
        let one = mode == 1;
        let workers = settings.conversion_workers;
        let mut issues = vec![];
        let mut rules = crate::folder_index::Rules::new(Path::new(root), settings)?;
        // Keep ownership beside the derived files so removing/re-adding a library
        // can reuse them without mistaking user files for disposable output.
        let metadata_path = self.conversion_path(Path::new(root), &Path::new(root).join(".ownership"), settings)?
            .parent().unwrap().join(".sag-converted.json");
        if metadata_path.symlink_metadata().is_ok_and(|metadata| metadata.file_type().is_symlink()) {
            bail!(".sag-converted 转换记录不能是符号链接")
        }
        if !one {
        if metadata_path.is_file() {
            let records: std::collections::BTreeMap<String,(String,String)> = serde_json::from_slice(&fs::read(&metadata_path)?)
                .context("无法读取 .sag-converted 转换记录")?;
            for (relative, (source_hash, output_hash)) in records {
                let source = Path::new(root).join(relative);
                let output = self.conversion_path(Path::new(root), &source, settings)?;
                if !crate::docling::is_source(&source) {
                    bail!("转换记录包含无效的原文件路径")
                }
                self.connection().execute("INSERT OR IGNORE INTO conversions(source,root,source_hash,output,output_hash) VALUES(?,?,?,?,?)",
                    params![path_text(&source)?,root,source_hash,path_text(&output)?,output_hash])?;
            }
        }
        let sources_set: HashSet<_> = sources.iter().map(|path| path_text(path)).collect::<Result<_>>()?;
        if prune {
        let previous = {
            let db = self.connection();
            let scope = path_text(directory)?;
            let prefix = format!("{}{}", scope.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
            let mut query = db.prepare("SELECT source,output,output_hash FROM conversions WHERE root=?1 AND (source=?2 OR instr(source,?3)=1)")?;
            let rows = query.query_map(params![root,scope,prefix], |row| Ok((row.get::<_, String>(0)?,row.get::<_, String>(1)?,row.get::<_, String>(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        for (source, output, output_hash) in previous {
            self.indexing.checkpoint_root(root)?;
            let options = rules.file(Path::new(&source))?;
            if sources_set.contains(&source) { continue; }
            self.cancel_enhancement_source(root,&source);
            if !crate::conversion::should_convert(Path::new(&source), options, settings) { continue; }
            let path = Path::new(&output);
            // Delete only our unchanged derivative; user-edited Markdown is preserved.
            if path.is_file() && crate::docling::fingerprint(path)? == output_hash {
                fs::remove_file(path)?;
                crate::figures::remove(path);
            }
            self.connection().execute("DELETE FROM conversion_states WHERE source=?", [&source])?;
            self.connection().execute("DELETE FROM conversions WHERE source=?", [&source])?;
            self.remove_indexed(&output)?;
        }
        let stale_failures: Vec<String> = {
            let db = self.connection();
            let scope = path_text(directory)?;
            let prefix = format!("{}{}", scope.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
            let mut query = db.prepare("SELECT source FROM conversion_failures WHERE root=?1 AND (source=?2 OR instr(source,?3)=1)")?;
            let rows = query.query_map(params![root,scope,prefix], |row| row.get::<_, String>(0))?
                .filter(|row| row.as_ref().is_ok_and(|source| !sources_set.contains(source)))
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        for source in stale_failures {
            self.connection().execute("DELETE FROM conversion_failures WHERE source=?", [&source])?;
        }
        }
        if prune {
        let stale_states: Vec<String> = {
            let db = self.connection();
            let scope = path_text(directory)?;
            let prefix = format!("{}{}", scope.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
            let mut query = db.prepare("SELECT source FROM conversion_states WHERE root=?1 AND (source=?2 OR instr(source,?3)=1)")?;
            let rows = query.query_map(params![root,scope,prefix], |row| row.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        for source in stale_states {
            if !sources_set.contains(&source) { self.connection().execute("DELETE FROM conversion_states WHERE source=?", [&source])?; }
        }
        }
        }
        if mode == 2 { return Ok(issues); }
        if !sources.is_empty() {
            self.indexing.phase(root, if one { "enhancing" } else { "converting" }, sources.len());
            progress(IndexProgress { count: 0, total: sources.len() });
        }
        // Installed tools decide whether a remembered failure can still reproduce,
        // so resolve them once per scan instead of per source.
        let document_tools = self.conversion_tools(sag_protocol::DoclingProfile::Documents);
        let media_tools = self.conversion_tools(sag_protocol::DoclingProfile::Media);
        let (document_tools, media_tools) = (document_tools.as_str(), media_tools.as_str());
        let next = std::sync::atomic::AtomicUsize::new(0);
        thread::scope(|scope| -> Result<()> {
            let (tx, rx) = std::sync::mpsc::channel();
            let mut handles = Vec::new();
            for _ in 0..workers.min(sources.len()) {
                let tx = tx.clone();
                let next = &next;
                handles.push(scope.spawn(move || -> Result<()> {
                    loop {
                        self.indexing.checkpoint_root(root)?;
                        let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if index >= sources.len() { break; }
                        let source = &sources[index];
                        let source_text = path_text(source)?;
                        let mut converted = false;
                        let mut previous_usable = false;
                        let mut remembered_previous = false;
                        let mut unchanged_previous = None;
                        let mut failure_hash = None;
                        let mut stat = None;
                        let mut expected_record = None;
                        let result = (|| -> Result<bool> {
                            let output = self.conversion_path(Path::new(root), source, &settings)?;
                            let metadata = fs::metadata(source)?;
                            let mtime = metadata.modified()?.duration_since(UNIX_EPOCH)?.as_nanos() as i64;
                            let size = metadata.len() as i64;
                            stat = Some((mtime, size));
                            let local_ocr_eligible = crate::conversion::local_ocr::enabled(source, settings, &self.docling);
                            let identity=crate::conversion::identity(source,settings);
                            let profile = crate::docling::required_profile(source);
                            let tools = if profile == sag_protocol::DoclingProfile::Media { media_tools } else { document_tools };
                            let failure_identity=crate::conversion::failure_identity(source,settings,tools);
                            let previous: Option<(String,String,bool,Option<i64>,Option<i64>)> = self.connection().query_row(
                                "SELECT source_hash,output_hash,valid,mtime,size FROM conversions WHERE source=?", [&source_text],
                                |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?))).optional()?;
                            expected_record=previous.as_ref().map(|(hash,_,_,_,_)|hash.clone());
                            let reuse_local_ocr = if previous.as_ref().is_some_and(|(hash, ..)|
                                crate::conversion::local_ocr::matches_cached_hash(source, settings, hash)) {
                                !self.local_ocr_upgrade_pending(&source_text)?
                            } else { false };
                            // Like text files, an unchanged mtime and size stand in for the
                            // content hash so a routine scan does not read every source again.
                            if let Some((previous_source, _, true, Some(previous_mtime), Some(previous_size))) = &previous {
                                if *previous_mtime == mtime && *previous_size == size && output.exists()
                                    && (hash_for_identity(previous_source, &identity) == *previous_source || reuse_local_ocr) {
                                    return Ok(true);
                                }
                            }
                            let usable_previous = || previous.as_ref().is_some_and(|(_, previous_output, valid, _, _)| {
                                *valid && output.exists()
                                    && crate::docling::fingerprint(&output).is_ok_and(|hash| hash == *previous_output)
                            });
                            // A remembered failure means the same source failed under the same
                            // engine, component and conversion budgets. Report it instead of
                            // repeating an expensive conversion on every scan; the key changes
                            // after an upgrade, an install, a settings change or a new file.
                            // A still valid earlier conversion of the same content stays indexed.
                            // Cached failures can return before normal source/output checks.
                            // Initialize preservation for any owned previous result; the
                            // post-attempt source fingerprint check still gates its reuse.
                            if let Some((previous_source, previous_output, true, _, _)) = &previous {
                                if output.is_file() {
                                    unchanged_previous = Some(previous_source.rsplit(':').next().unwrap_or(previous_source).to_owned());
                                    previous_usable = crate::docling::fingerprint(&output)? == *previous_output;
                                }
                            }
                            let remembered = |hash: Option<&str>| -> Result<Option<String>> {
                                Ok(match hash {
                                    Some(hash) => self.connection().query_row(
                                        "SELECT error FROM conversion_failures WHERE source=?1 AND source_hash=?2", params![&source_text, hash],
                                        |row| row.get(0)).optional()?,
                                    None => self.connection().query_row(
                                        "SELECT source_hash,error FROM conversion_failures WHERE source=?1 AND mtime=?2 AND size=?3", params![&source_text, mtime, size],
                                        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))).optional()?
                                        .filter(|(hash, _)| hash_for_identity(hash, &failure_identity) == *hash)
                                        .map(|(_, error)| error),
                                })
                            };
                            if let Some(error) = remembered(None)? {
                                remembered_previous = usable_previous();
                                bail!("{error}")
                            }
                            let source_content_hash = crate::docling::fingerprint(source)?;
                            let mut source_hash = hash_for_identity(&source_content_hash, &identity);
                            let local_source_hash = local_ocr_eligible.then(|| {
                                crate::conversion::local_ocr::source_hash(
                                    &source_content_hash,
                                    &crate::conversion::local_ocr::identity(),
                                )
                            });
                            let remembered_hash = hash_for_identity(&source_content_hash, &failure_identity);
                            failure_hash = Some(remembered_hash.clone());
                            if let Some(error) = remembered(Some(&remembered_hash))? {
                                remembered_previous = usable_previous();
                                bail!("{error}")
                            }
                            if let Some((previous_source, previous_output, valid, _, _)) = &previous {
                                if output.exists() {
                                    let previous_content = previous_source.rsplit(':').next().unwrap_or(previous_source);
                                    if *valid && previous_content == source_content_hash {
                                        unchanged_previous = Some(source_content_hash.clone());
                                    }
                                    let output_unchanged = crate::docling::fingerprint(&output)? == *previous_output;
                                    previous_usable = *valid && output_unchanged;
                                    if !output_unchanged {
                                        bail!("转换文件已被手动修改，未覆盖：{}", output.display())
                                    }
                                    // Scope toggles mark owned results invalid without
                                    // changing their contents. Restore an exact current
                                    // identity after validating source and output; only
                                    // valid results may adopt a compatible legacy key.
                                    if reuse_local_ocr && previous_content == source_content_hash {
                                        self.connection().execute("UPDATE conversions SET valid=1,mtime=?2,size=?3 WHERE source=?1", params![&source_text, mtime, size])?;
                                        return Ok(true);
                                    }
                                    if previous_source == &source_hash || *valid && previous_content == source_content_hash
                                        && crate::conversion::compatible_success_hash(source, settings, previous_source).as_ref() == Some(&source_hash) {
                                        self.connection().execute("UPDATE conversions SET valid=1,source_hash=?4,mtime=?2,size=?3 WHERE source=?1", params![&source_text, mtime, size, &source_hash])?;
                                        return Ok(true);
                                    }
                                }
                            } else if output.exists() { bail!("转换位置已有文件，未覆盖：{}", output.display()) }
                            fs::create_dir_all(output.parent().unwrap())?;
                            // Keep the same parent as the final Markdown: Docling derives
                            // relative source links from directory depth, not the file name.
                            let mut staged = tempfile::Builder::new().prefix(".sag-pending-").suffix(".md")
                                .tempfile_in(output.parent().unwrap())?.into_temp_path();
                            let mut local_staged = None;
                            let retry: bool = self.connection().query_row("SELECT EXISTS(SELECT 1 FROM index_issues WHERE path=?)", [&source_text], |row| row.get(0))?;
                            let is_pdf = source.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"));
                            let is_mixed_pdf = is_pdf && previous.as_ref().is_some_and(|(hash,_,_,_,_)| hash.starts_with("basic-v1:"));
                            let enhanced = is_mixed_pdf
                                || (is_pdf && previous.as_ref().is_some_and(|(hash, ..)| hash.starts_with("local-ocr-v1:")))
                                || (is_pdf && self.connection().query_row("SELECT EXISTS(SELECT 1 FROM conversion_states WHERE source=? AND status='awaiting_ocr')", [&source_text], |row| row.get::<_,bool>(0))?);
                            // A failed upgrade should retain an identical, verified system OCR
                            // result without recognizing the same pages again.
                            let can_run_local_ocr = local_source_hash.is_some()
                                && (!previous_usable || expected_record != local_source_hash);
                            self.conversion_state(&source_text, root, "enhancing", None)?;
                            self.indexing.file_attempt(root, source, retry, || {
                                let cancel = || self.indexing.cancelled(root);
                                let report = |attempt| self.indexing.conversion_attempt(root,source,attempt);
                                let result = if enhanced {
                                    let result = if is_mixed_pdf {
                                        crate::conversion::convert_enhanced_selective_with_figures(source, &staged, &output, &self.docling, settings, cancel, report)
                                    } else {
                                        crate::conversion::convert_enhanced_with_figures(source, &staged, &output, &self.docling, settings, cancel, report)
                                    };
                                    result.map_err(|error| {
                                        let message = format!("PDF OCR/表格增强失败：{error:#}");
                                        error.context(message)
                                    })
                                } else {
                                    crate::conversion::convert_with_figures(source, &staged, &output, &self.docling, settings, cancel, report)
                                };
                                if result.is_ok() || !can_run_local_ocr {
                                    return result;
                                }
                                let error = result.unwrap_err();
                                if !crate::conversion::should_try_document_ocr(&error) || cancel() {
                                    return Err(error);
                                }
                                let path = tempfile::Builder::new()
                                    .prefix(".sag-local-ocr-")
                                    .suffix(".md")
                                    .tempfile_in(output.parent().unwrap())?
                                    .into_temp_path();
                                match crate::conversion::local_ocr::convert_pdf(
                                    source, &path, settings, &cancel, report,
                                ) {
                                    Ok(crate::conversion::local_ocr::Outcome::Converted) => {
                                        local_staged = Some(path);
                                        Ok(())
                                    }
                                    Ok(crate::conversion::local_ocr::Outcome::TooManyPages { pages, total }) => {
                                        Err(error.context(format!(
                                            "扫描页过多（{pages}/{total} 页），请安装 Docling 后重试"
                                        )))
                                    }
                                    Ok(crate::conversion::local_ocr::Outcome::Unsupported) => {
                                        Err(error.context("当前系统不支持 Windows 系统 OCR，请安装 Docling"))
                                    }
                                    Ok(crate::conversion::local_ocr::Outcome::Fallback) => Err(error),
                                    Err(local_error) => Err(anyhow::anyhow!(
                                        "本地 OCR 失败：{local_error:#}；原转换错误：{error:#}"
                                    )),
                                }
                            })?;
                            if let Some(local) = local_staged {
                                staged = local;
                                source_hash = local_source_hash.expect("local OCR identity");
                            }
                            converted = true;
                            // Pause between conversion and acceptance without retaining an
                            // "active file" entry or a database lock.
                            self.indexing.checkpoint_root(root)?;
                            if let Err(error) = self.publish_converted_file(root, source, &source_hash, &source_content_hash, (mtime, size), &output, staged,
                                previous.as_ref().map(|(_, hash, _, _, _)| hash.as_str()), settings.retrieval.chunk_chars, &settings.runtime) {
                                // Keep successful history stages stable; add a failed entry
                                // only when acceptance rejects an otherwise converted file.
                                self.indexing.file(root, source, || Err::<(), _>(error))?;
                            }
                            Ok(false)
                        })();
                        let source_unchanged = unchanged_previous.as_ref().is_some_and(|hash|
                            crate::docling::fingerprint(source).is_ok_and(|current| &current == hash));
                        let source_changed = result.is_err() && source.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pdf")) && failure_hash.as_ref().or(unchanged_previous.as_ref()).is_some_and(|hash| crate::docling::fingerprint(source).is_ok_and(|current| Some(current.as_str()) != hash.rsplit(':').next()));
                        let preserve_previous = !source_changed && (remembered_previous || source_unchanged || previous_usable && result.as_ref().err().is_some_and(crate::conversion::resource_failure) || converted || result.as_ref().err().is_some_and(|error| error.is::<std::io::Error>()));
                        tx.send((source_text, result, preserve_previous, stat, failure_hash, expected_record))?;
                    }
                    Ok(())
                }));
            }
            drop(tx);
            for (index, (source, result, preserve_previous, stat, failure_hash, expected_record)) in rx.into_iter().enumerate() {
                if let Err(error) = result {
                    let current:Option<String>=self.connection().query_row("SELECT source_hash FROM conversions WHERE source=?",[&source],|row|row.get(0)).optional()?;
                    if current.is_some() && current!=expected_record { continue; }
                    if !Path::new(&source).is_file() || self.is_excluded(Path::new(&source))? { continue; }
                    let current_settings=self.settings()?;
                    let mut current_rules=crate::folder_index::Rules::new(Path::new(root),&current_settings)?;
                    if !crate::conversion::should_convert(Path::new(&source),current_rules.file(Path::new(&source))?,&current_settings)
                        || ignore_rules::is_ignored(&mut ignore_rules::matcher(Path::new(root)),Path::new(&source),false)? {
                        self.connection().execute("DELETE FROM conversion_states WHERE source=?",[&source])?;
                        continue;
                    }
                    self.conversion_state(&source, root, "enhancement_failed", Some(&error.to_string()))?;
                    if preserve_previous && error.is::<rusqlite::Error>() { return Err(error); }
                    if !preserve_previous {
                        // Backend failure still invalidates evidence for the changed source.
                        self.connection().execute("UPDATE conversions SET valid=0 WHERE source=?", [&source])?;
                        let output = self.conversion_path(Path::new(root), Path::new(&source), &settings)?;
                        self.remove_indexed(&path_text(&output)?)?;
                    }
                    // Removing stale evidence is an index update, not a
                    // successful recovery of the conversion that just failed.
                    if !self.indexing.cancelled(root) {
                        self.indexing.record_file(root, &self.conversion_path(Path::new(root), Path::new(&source), &settings)?, IndexOutcome::Failed);
                    }
                    // Remember every failure under the identity that produced it, so a
                    // later scan reports it without parsing the source again. Cancelled
                    // runs are not remembered: the file was never evaluated.
                    if let Some(source_hash) = failure_hash.filter(|_| !self.indexing.cancelled(root)) {
                        let (mtime, size) = match stat {
                            Some((mtime, size)) => (Some(mtime), Some(size)),
                            None => (None, None),
                        };
                        self.connection().execute("INSERT INTO conversion_failures(source,root,source_hash,error,mtime,size) VALUES(?,?,?,?,?,?) ON CONFLICT(source) DO UPDATE SET root=excluded.root,source_hash=excluded.source_hash,error=excluded.error,mtime=excluded.mtime,size=excluded.size",
                            params![&source, root, source_hash, error.to_string(), mtime, size])?;
                    }
                    issues.push((source, error.to_string()));
                } else {
                    self.conversion_state(&source, root, "complete", None)?;
                    if result.unwrap() {
                    let output = self.conversion_path(Path::new(root), Path::new(&source), &settings)?;
                    self.accept_prepared(root, &output, self.prepare_indexed_file(root, &output, settings.retrieval.chunk_chars, false, &settings.runtime)?)?;
                    if !prune {
                        // The normal native scan retires source issues before
                        // conversions. Selective recovery skips that sweep, so
                        // clear the source only after its cached output was accepted.
                        // prepare_indexed_file reports recoverable read failures
                        // as output issues rather than Err. An unchanged result
                        // is accepted only when that output remains indexed and healthy.
                        self.connection().execute(
                            "DELETE FROM index_issues WHERE root=?1 AND path=?2
                             AND EXISTS(SELECT 1 FROM documents WHERE root=?1 AND path=?3)
                             AND NOT EXISTS(SELECT 1 FROM index_issues WHERE root=?1 AND path=?3)",
                            params![root,source,path_text(&output)?],
                        )?;
                    }
                }
                }
                progress(IndexProgress { count: index + 1, total: sources.len() });
            }
            for handle in handles { handle.join().expect("conversion worker panicked")?; }
            Ok(())
        })?;
        if !one || !self.has_pending_enhancement(root)? { self.save_conversion_ownership(root)?; }
        Ok(issues)
    }
    fn publish_converted_file(&self, root: &str, source: &Path, source_hash: &str, source_content_hash: &str, source_stat: (i64, i64), output: &Path,
        staged: tempfile::TempPath, previous_hash: Option<&str>, max_chars: usize, runtime: &sag_protocol::runtime::RuntimeSettings) -> Result<()> {
        let current_settings=self.settings()?;
        let mut current_rules=crate::folder_index::Rules::new(Path::new(root),&current_settings)?;
        anyhow::ensure!(self.authorize(source).is_ok()
            && crate::conversion::should_convert(source,current_rules.file(source)?, &current_settings)
            && !ignore_rules::is_ignored(&mut ignore_rules::matcher(Path::new(root)),source,false)?,
            "原文件已移出当前索引范围，未发布转换输出");
        let prepared = self.prepare_file_with_retry(root, output, &staged, max_chars, true, runtime)?
            .context("转换文件准备未生成完整索引")?;
        self.indexing.checkpoint_root(root)?;
        if crate::docling::fingerprint(source)? != source_content_hash {
            bail!("转换期间原文件发生变化，请重新索引")
        }
        let backup = if output.exists() {
            if previous_hash != Some(crate::docling::fingerprint(output)?.as_str()) {
                self.connection().execute("UPDATE conversions SET valid=0 WHERE source=?", [path_text(source)?])?;
                bail!("转换文件已被手动修改，未覆盖：{}", output.display())
            }
            let backup = tempfile::Builder::new().prefix(".sag-previous-").suffix(".md")
                .tempfile_in(output.parent().unwrap())?.into_temp_path();
            fs::copy(output, &backup)?;
            Some(backup)
        } else { None };
        let output_hash = prepared.fingerprint.clone();
        let mut published = false;
        let outcome = (|| -> Result<()> {
            let mut db = self.connection();
            let tx = db.transaction()?;
            anyhow::ensure!(!Self::path_excluded(&tx, &path_text(source)?)?, "原文件已从知识库移除，未发布转换输出");
            let changed = Self::write_prepared(&tx, root, prepared)?;
            tx.execute("INSERT INTO conversions(source,root,source_hash,output,output_hash,mtime,size) VALUES(?,?,?,?,?,?,?) ON CONFLICT(source) DO UPDATE SET root=excluded.root,source_hash=excluded.source_hash,output=excluded.output,output_hash=excluded.output_hash,valid=1,mtime=excluded.mtime,size=excluded.size",
                params![path_text(source)?,root,source_hash,path_text(output)?,output_hash,source_stat.0,source_stat.1])?;
            tx.execute("DELETE FROM index_issues WHERE path=?", [path_text(source)?])?;
            tx.execute("DELETE FROM conversion_failures WHERE source=?", [path_text(source)?])?;
            if self.indexing.stopped() { bail!("索引已停止") }
            fs::rename(&staged, output)?;
            published = true;
            tx.commit()?;
            self.indexing.record_file(root, output, if changed { IndexOutcome::Updated } else { IndexOutcome::Reused });
            Ok(())
        })();
        if let Err(error) = outcome {
            if published {
                if let Some(backup) = backup {
                    if let Err(restore_error) = fs::rename(&backup, output) {
                        let recovery = backup.keep().map_err(|keep| keep.error)?;
                        return Err(error.context(format!("旧转换文件恢复失败：{restore_error}；备份保留于 {}", recovery.display())));
                    }
                } else {
                    fs::remove_file(output).context("未提交的转换文件清理失败")?;
                }
            }
            return Err(error);
        }
        // The text is current now; the pictures it refers to become current with it.
        if let Err(error) = crate::figures::publish(output) {
            eprintln!("图片清单发布失败：{}：{error:#}", output.display());
            // An old manifest beside new text would attach the wrong figures.
            crate::figures::remove(output);
        }
        Ok(())
    }
    /// Resolves one walk entry. A directory that cannot be listed (macOS privacy
    /// protection, foreign ownership, Windows ACLs) is recorded as an index issue
    /// and skipped so the rest of the folder still gets indexed.
    fn walk_entry(&self, root: &Path, entry: std::result::Result<ignore::DirEntry, ignore::Error>) -> Result<Option<ignore::DirEntry>> {
        let error = match entry {
            Ok(entry) => return Ok(Some(entry)),
            Err(error) => error,
        };
        let Some(io) = error.io_error() else { return Err(error.into()) };
        if !matches!(io.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::NotFound) {
            return Err(error.into());
        }
        let path = match &error {
            ignore::Error::WithPath { path, .. } => path.clone(),
            ignore::Error::WithDepth { err, .. } => match err.as_ref() {
                ignore::Error::WithPath { path, .. } => path.clone(),
                _ => root.to_path_buf(),
            },
            _ => root.to_path_buf(),
        };
        eprintln!("跳过无法读取的目录：{}：{io}", path.display());
        self.connection().execute(
            "INSERT INTO index_issues(path,root,error) VALUES(?,?,?) ON CONFLICT(path) DO UPDATE SET root=excluded.root,error=excluded.error",
            params![path_text(&path)?, path_text(root)?, format!("{DIRECTORY_READ_ERROR_PREFIX}{io}")],
        )?;
        Ok(None)
    }
    fn index_files(&self, root: &Path, directory: &Path, settings: &Settings, excluded: &[String], converted_only: Option<bool>) -> Result<DirectoryScan> {
        // Cleanup and converted writes may only act on the generation this scan saw.
        let indexed = {
            let c = self.connection();
            let directory = path_text(directory)?;
            let prefix = format!("{}{}", directory.trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
            let converted_directory = self.conversion_path(root, &Path::new(&directory).join(".scope"), settings)?.parent().unwrap().to_path_buf();
            let converted_prefix = format!("{}{}", converted_directory.display(), std::path::MAIN_SEPARATOR);
            let mut q = c.prepare("SELECT snapshot.path,d.hash,d.mtime,d.size FROM (SELECT path FROM documents WHERE root=?1 AND (path=?2 OR instr(path,?3)=1 OR instr(path,?4)=1) UNION SELECT path FROM index_issues WHERE root=?1 AND (path=?2 OR instr(path,?3)=1 OR instr(path,?4)=1)) snapshot LEFT JOIN documents d ON d.path=snapshot.path")?;
            let rows = q
                .query_map(params![path_text(root)?,directory,prefix,converted_prefix], |r| {
                    let hash: Option<String> = r.get(1)?;
                    let version = hash.map(|hash| Ok::<_,rusqlite::Error>((hash,r.get(2)?,r.get(3)?))).transpose()?;
                    Ok((r.get::<_,String>(0)?,version))
                })?
                .collect::<rusqlite::Result<HashMap<_,_>>>()?;
            rows
        };
        let converted = if converted_only == Some(false) { HashSet::new() } else { self.conversion_outputs()? };
        let mut rules = crate::folder_index::Rules::new(root, settings)?;
        let converted_target = self.conversion_path(root, &directory.join(".scope"), settings)?.parent().unwrap().to_path_buf();
        let external = settings.conversion_storage != ConversionStorage::Library;
        let mut files = Vec::new();
        if external && converted_only != Some(false) {
            let db = self.connection();
            let mut query = db.prepare("SELECT source,output FROM conversions WHERE root=? AND valid=1 ORDER BY source")?;
            let rows = query.query_map([path_text(root)?], |row| Ok((row.get::<_, String>(0)?,row.get::<_, String>(1)?)))?;
            for row in rows {
                let (source, output) = row?;
                let source = Path::new(&source);
                let output = PathBuf::from(output);
                if source.starts_with(directory) && !excluded.iter().any(|path| source.starts_with(path))
                    && crate::conversion::should_convert(source, rules.file(source)?, settings)
                    && self.conversion_path(root, source, settings)? == output && output.is_file()
                {
                    files.push(output);
                }
            }
            if converted_only == Some(true) { return Ok(DirectoryScan { files,indexed }); }
        }
        // The text scan never enters hidden directories. When they are visible,
        // let the first name search build a complete snapshot instead.
        let mut snapshot = (converted_only == Some(false) && directory == root && !settings.show_hidden)
            .then(|| file_names::Snapshot::new(settings, excluded));
        let collect_names = snapshot.is_some();
        let output_target = converted_target.clone();
        let target = directory.to_path_buf();
        let excluded = excluded.to_vec();
        let names = settings.excluded.clone();
        let mut builder = ignore_rules::builder(root);
        builder.filter_entry(move |entry| {
            let path = entry.path();
            (if converted_only == Some(true) { path.starts_with(&output_target) || output_target.starts_with(path) }
             else { path.starts_with(&target) || target.starts_with(path) || path.starts_with(&output_target) || output_target.starts_with(path) })
                && (!external && converted_only != Some(false) || !crate::docling::in_output(path))
                && !excluded.iter().any(|removed| path.starts_with(removed))
                && (entry.depth() == 0 || !(entry.file_type().is_some_and(|ty| ty.is_dir())
                    && entry.file_name().as_encoded_bytes().starts_with(b".")
                    && entry.file_name() != crate::docling::OUTPUT_DIRECTORY)
                    && (collect_names && entry.file_type().is_some_and(|t| t.is_file()) || !names.iter().any(|name| entry.file_name() == name.as_str())))
        });
        for entry in builder.build() {
            self.indexing.checkpoint_root(&root.to_string_lossy())?;
            let Some(entry) = self.walk_entry(root, entry)? else { snapshot = None; continue };
            if let Some(error) = entry.error() { bail!("无法读取项目忽略规则：{error}") }
            if let Some(names) = &mut snapshot { names.record(&entry); }
            if collect_names && entry.depth() > 0 && settings.excluded.iter().any(|n| entry.file_name() == n.as_str()) { continue; }
            if (entry.path().starts_with(directory) || entry.path().starts_with(&converted_target)) && entry.file_type().is_some_and(|ty| ty.is_file())
                && converted_only.is_none_or(|converted| converted == crate::docling::in_output(entry.path()))
                && Self::indexable_path(entry.path(), rules.file(entry.path())?, settings)
                && (!crate::docling::in_output(entry.path()) || converted.contains(&path_text(entry.path())?)) {
                files.push(entry.into_path());
            }
        }
        if let Some(names) = snapshot { self.save_names(root, names); }
        Ok(DirectoryScan {files,indexed})
    }
    fn scan_directory(&self, root: &str, scan: &DirectoryScan, settings: &Settings, verify: bool, converted_only: Option<bool>, progress: impl Fn(IndexProgress)) -> Result<usize> {
        let files = &scan.files;
        let indexed = &scan.indexed;
        let mut seen = HashSet::new();
        let mut count = 0;
        let total = files.len();
        let report = converted_only != Some(true) || total > 0;
        if report {
            self.indexing.phase(root, match converted_only { Some(false) => "indexing_native", Some(true) => "indexing_converted", None => "indexing" }, total);
            progress(IndexProgress { count, total });
        }
        let mut commit_batch = |batch: &mut Vec<(&PathBuf, Option<PreparedFile>)>| -> Result<()> {
            self.indexing.checkpoint_root(root)?;
            let mut changes = vec![false; batch.len()];
            if batch.iter().any(|(_, file)| file.is_some()) {
                let mut db = self.connection();
                let tx = db.transaction()?;
                for ((_, prepared), changed) in batch.iter_mut().zip(&mut changes) {
                    let Some(file) = prepared.take() else { continue };
                    if crate::docling::in_output(Path::new(&file.path)) {
                        let current: Option<IndexedVersion> = tx.query_row("SELECT hash,mtime,size FROM documents WHERE path=?", [&file.path], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?))).optional()?;
                        if current.as_ref() != indexed.get(&file.path).and_then(Option::as_ref) {
                            continue;
                        }
                    }
                    *changed = Self::write_prepared(&tx, root, file)?;
                }
                if self.indexing.cancelled(root) { bail!("文件夹索引已停止"); }
                tx.commit()?;
            }
            let previous_count = count;
            for ((path, _), changed) in batch.drain(..).zip(changes) {
                self.record_index_outcome(root, path, changed)?;
                count += 1;
            }
            if count / 20 > previous_count / 20 { progress(IndexProgress { count, total }); }
            Ok(())
        };
        let runtime = &settings.runtime;
        let budget = runtime.text_preparation_mib * 1024 * 1024;
        let max_chars = settings.retrieval.chunk_chars;
        let mut pending: Vec<(&PathBuf, Option<PreparedFile>)> = Vec::with_capacity(INDEX_WRITE_BATCH_FILES);
        let mut next = 0;
        while next < files.len() {
            self.indexing.checkpoint_root(root)?;
            // Reserve the complete window before starting it. Acquiring per-result permits
            // in workers could deadlock ordered writes behind a later completed result.
            let mut window = Vec::new();
            let mut reserved = 0;
            let mut available = budget - pending.iter().filter_map(|(_, file)| file.as_ref()?.permit.as_ref())
                .map(|permit| permit.bytes).sum::<usize>();
            while next < files.len() && window.len() < settings.index_workers {
                let bytes = preparation_reservation_with_runtime(&files[next], runtime);
                if reserved + bytes > available {
                    if !window.is_empty() { break; }
                    commit_batch(&mut pending)?;
                    available = budget;
                }
                window.push((&files[next], bytes));
                reserved += bytes;
                next += 1;
            }
            let mut permit = match self.text_preparation.try_reserve_with_limit(reserved, budget) {
                Some(permit) => permit,
                None => {
                    // Never wait for memory while holding results that could free it.
                    if !pending.is_empty() { commit_batch(&mut pending)?; }
                    self.text_preparation.reserve_with_limit(reserved, budget, || self.indexing.cancelled(root))?
                }
            };
            let mut retries = Vec::new();
            let batch = thread::scope(|scope| -> Result<_> {
                let mut handles = Vec::new();
                for (path, bytes) in window {
                    seen.insert(path_text(path)?);
                    handles.push((path, bytes, scope.spawn(move || {
                        self.indexing.file_with_deferred_retry(root, path,
                            || self.prepare_file_at_with_runtime(root, path, path, max_chars, verify, bytes, runtime),
                            |result| preparation_retry_reservation(result, bytes, runtime).is_some(),
                        )
                    })));
                }
                let mut batch = Vec::with_capacity(handles.len());
                for (path, bytes, handle) in handles {
                    let result = handle.join().expect("index worker panicked");
                    if let Some(larger) = preparation_retry_reservation(&result, bytes, runtime) {
                        retries.push((path, larger));
                    } else {
                        batch.push((path, bytes, self.prepared_or_issue(root, path, result)?));
                    }
                }
                Ok(batch)
            })?;
            // Transfer the retained data's share of the window's reservation.
            for (path, reserved, mut prepared) in batch {
                if let Some(file) = &mut prepared {
                    file.permit = Some(permit.split(file.retained_bytes.min(reserved)));
                }
                pending.push((path, prepared));
                if pending.len() == INDEX_WRITE_BATCH_FILES {
                    commit_batch(&mut pending)?;
                }
            }
            if !retries.is_empty() && !pending.is_empty() {
                commit_batch(&mut pending)?;
            }
            // A retry must wait without holding the window's reservation.
            drop(permit);
            for (path, larger) in retries {
                let result = self.indexing.file(root, path, || {
                    self.prepare_reserved_file(root, path, path, max_chars, verify, larger, runtime)
                });
                pending.push((path, self.prepared_or_issue(root, path, result)?));
                commit_batch(&mut pending)?;
            }
        }
        if !pending.is_empty() { commit_batch(&mut pending)?; }
        for (p, version) in indexed {
            self.indexing.checkpoint_root(root)?;
            if converted_only.is_some_and(|converted| converted != crate::docling::in_output(Path::new(&p))) { continue; }
            // An issue recorded for a directory the walk could not enter stays until the
            // directory becomes readable again or disappears.
            if Path::new(&p).is_dir() && fs::read_dir(&p).is_err() { continue; }
            if !seen.contains(p) {
                self.remove_indexed_if_unchanged(p, version.as_ref())?
            }
        }
        if report { progress(IndexProgress { count, total }); }
        Ok(count)
    }
    pub fn index_file(&self, root: &str, path: &Path, max_chars: usize) -> Result<bool> {
        let mut ignore = ignore_rules::matcher(Path::new(root));
        let settings = self.settings()?;
        let mut rules = crate::folder_index::Rules::new(Path::new(root), &settings)?;
        let source = self.conversion_source(path)?;
        let filter_path = source.as_deref().unwrap_or(path);
        if self.is_excluded(&filter_path.canonicalize().unwrap_or_else(|_| filter_path.to_owned()))?
            || ignore_rules::is_ignored(&mut ignore, filter_path, false)? || text::in_hidden_directory(Path::new(root), filter_path, false)
            || !Self::indexable_path(path, rules.file(filter_path)?, &settings) {
            self.remove_indexed(&path_text(path)?)?;
            return Ok(false);
        }
        let Some(file) = self.prepare_file(root, path, max_chars, false)? else {
            return Ok(false);
        };
        let mut db = self.connection();
        let tx = db.transaction()?;
        let changed = Self::write_prepared(&tx, root, file)?;
        tx.commit()?;
        Ok(changed)
    }
    fn prepare_file(&self, root: &str, path: &Path, max_chars: usize, verify: bool) -> Result<Option<PreparedFile>> {
        self.prepare_file_with_runtime(root, path, max_chars, verify, &self.runtime_settings())
    }
    fn prepare_file_with_runtime(&self, root: &str, path: &Path, max_chars: usize, verify: bool, runtime: &sag_protocol::runtime::RuntimeSettings) -> Result<Option<PreparedFile>> {
        self.prepare_file_with_retry(root, path, path, max_chars, verify, runtime)
    }
    fn prepare_file_with_retry(&self, root: &str, path: &Path, read_path: &Path, max_chars: usize, verify: bool, runtime: &sag_protocol::runtime::RuntimeSettings) -> Result<Option<PreparedFile>> {
        let reserved = preparation_reservation_with_runtime(read_path, runtime);
        let result = self.prepare_reserved_file(root, path, read_path, max_chars, verify, reserved, runtime);
        if let Some(larger) = preparation_retry_reservation(&result, reserved, runtime) {
            return self.prepare_reserved_file(root, path, read_path, max_chars, verify, larger, runtime);
        }
        result
    }
    fn prepare_reserved_file(&self, root: &str, path: &Path, read_path: &Path, max_chars: usize, verify: bool, reserved: usize, runtime: &sag_protocol::runtime::RuntimeSettings) -> Result<Option<PreparedFile>> {
        let permit = self.text_preparation.reserve_with_limit(reserved, runtime.text_preparation_mib * 1024 * 1024, || self.indexing.cancelled(root))?;
        let mut prepared = self.prepare_file_at_with_runtime(root, path, read_path, max_chars, verify, reserved, runtime)?;
        if let Some(file) = &mut prepared { file.permit = Some(permit); }
        Ok(prepared)
    }
    fn prepare_file_at_with_runtime(&self, root: &str, path: &Path, read_path: &Path, max_chars: usize, verify: bool, reserved: usize, runtime: &sag_protocol::runtime::RuntimeSettings) -> Result<Option<PreparedFile>> {
        let path_string = path_text(path)?;
        let metadata = fs::metadata(read_path)?;
        let mtime = metadata.modified()?.duration_since(UNIX_EPOCH)?.as_nanos() as i64;
        let size = metadata.len() as i64;
        let previous: Option<(i64, i64, String, bool)> = self.connection().query_row(
            "SELECT mtime,size,hash,EXISTS(SELECT 1 FROM index_issues WHERE path=documents.path) FROM documents WHERE path=? AND NOT EXISTS(SELECT 1 FROM pending_search_refresh WHERE document_id=documents.id)",
            [&path_string], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
        let unchanged = previous.as_ref().is_some_and(|(modified, length, hash, issue)|
            *modified == mtime && *length == size && !hash.is_empty() && !issue);
        if path == read_path && unchanged && !verify {
            return Ok(None);
        }
        let bytes = read_text_input(read_path, metadata.len(), reserved, runtime)?;
        let fingerprint = hash(&bytes);
        if path == read_path && previous.as_ref().is_some_and(|(_, _, hash, _)| hash == &fingerprint) {
            let mut db = self.connection();
            let tx = db.transaction()?;
            tx.execute(
                "UPDATE documents SET mtime=?,size=? WHERE path=? AND hash=?",
                params![mtime, size, path_string, fingerprint])?;
            tx.execute("DELETE FROM index_issues WHERE path=?", [&path_string])?;
            tx.commit()?;
            return Ok(None);
        }
        let body = body(path, &bytes)?;
        if body.len() > (runtime.max_decoded_text_mib * 1024 * 1024) {
            return Err(text::ResourceLimit::Fixed(format!("解码后正文不得超过 {} MiB", runtime.max_decoded_text_mib)).into());
        }
        self.indexing.checkpoint_root(root)?;
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        // Index relative path segments + file stem into FTS5 title (2x BM25 weight)
        // so directory context (e.g. hw/ip/otbn/rtl/otbn_alu.sv) boosts Hop-0 recall.
        let relative_title = path
            .strip_prefix(root)
            .ok()
            .and_then(|rel| rel.to_str())
            .unwrap_or(&name);
        let title = text::index_text(relative_title);
        let prepared_limit = (runtime.max_prepared_text_mib * 1024 * 1024).min(reserved / 2);
        let source_chunks = text::chunks_for_index(&body, max_chars, path, prepared_limit / 2)?;
        let mut used = 0usize;
        let mut chunks = Vec::with_capacity(source_chunks.len());
        for chunk in source_chunks {
            self.indexing.checkpoint_root(root)?;
            let prepared = PreparedChunk {
                heading: text::index_text(&chunk.heading),
                content: text::index_text(&chunk.content),
                chunk,
            };
            used += prepared.heading.capacity() + prepared.content.capacity() + prepared.chunk.heading.capacity()
                + prepared.chunk.content.capacity() + std::mem::size_of::<PreparedChunk>() * 2
                + prepared.chunk.spans.capacity() * std::mem::size_of::<SourceSpan>()
                + prepared.chunk.ranges.capacity() * std::mem::size_of::<(usize, usize)>();
            if used > prepared_limit {
                return Err(text::ResourceLimit::Preparation("分块和分词结果超过单文件准备预算".into()).into());
            }
            chunks.push(prepared);
        }
        let mut vocabulary = crate::sag2_v10::VocabularyBuilder::new(prepared_limit / 2);
        vocabulary.extend(&text::indexable_text(&body, path))?;
        for chunk in &chunks {
            self.indexing.checkpoint_root(root)?;
            vocabulary.extend(&chunk.chunk.content)?;
        }
        let retrieval_terms = vocabulary.finish();
        let explore_terms = text::explore_summary_bounded(path, chunks.iter().map(|chunk| (chunk.chunk.heading.as_str(), chunk.chunk.content.as_str())), prepared_limit / 2)?;
        let cited: bool = self.connection().query_row("SELECT EXISTS(SELECT 1 FROM note_sources WHERE path=?)", [&path_string], |r| r.get(0))?;
        let note_body = (crate::notes::is_note(&body) || cited).then_some(body);
        let retained_bytes = used + std::mem::size_of::<PreparedFile>() + path_string.capacity()
            + name.capacity() + fingerprint.capacity() + title.capacity()
            + note_body.as_ref().map_or(0, String::capacity)
            + explore_terms.capacity() * std::mem::size_of::<DocumentTerm>()
            + explore_terms.iter().map(|term| term.term.capacity()).sum::<usize>()
            + retrieval_terms.capacity() * 2 * (std::mem::size_of::<String>() + 1)
            + retrieval_terms.iter().map(String::capacity).sum::<usize>();
        Ok(Some(PreparedFile {
            permit: None,
            retained_bytes,
            path: path_string,
            name,
            fingerprint,
            mtime,
            size,
            title,
            chunks,
            explore_terms,
            retrieval_terms,
            note_body,
        }))
    }
    fn prepare_indexed_file(&self, root: &str, path: &Path, max_chars: usize, verify: bool, runtime: &sag_protocol::runtime::RuntimeSettings) -> Result<Option<PreparedFile>> {
        self.prepared_or_issue(root, path, self.prepare_file_with_runtime(root, path, max_chars, verify, runtime))
    }
    fn prepared_or_issue(&self, root: &str, path: &Path, result: Result<Option<PreparedFile>>) -> Result<Option<PreparedFile>> {
        match result {
            Ok(file) => Ok(file),
            Err(error) if error.is::<std::io::Error>() || error.is::<crate::document_text::DecodeError>() || error.is::<text::ResourceLimit>() => {
                let path = path_text(path)?;
                let reason = error.to_string();
                let mut db = self.connection();
                let tx = db.transaction()?;
                if Self::path_excluded(&tx, &path)? { return Ok(None); }
                // A bad update must not erase the previous complete index. Hydration still
                // verifies the source hash, so stale evidence cannot be returned as current.
                tx.execute("INSERT INTO index_issues(path,root,error) VALUES(?,?,?) ON CONFLICT(path) DO UPDATE SET root=excluded.root,error=excluded.error", params![path,root,reason])?;
                tx.commit()?;
                Ok(None)
            }
            Err(error) => Err(error.context(format!("无法索引文件：{}", path.display()))),
        }
    }
    fn write_prepared(
        tx: &rusqlite::Transaction<'_>,
        root: &str,
        file: PreparedFile,
    ) -> Result<bool> {
        let registered: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM roots WHERE path=?)",
            [root],
            |r| r.get(0),
        )?;
        if !registered {
            bail!("索引任务已取消：文件夹已移除")
        }
        if Self::path_excluded(tx, &file.path)? { return Ok(false); }
        tx.execute("DELETE FROM index_issues WHERE path=?", [&file.path])?;
        let previous: Option<(i64, String)> = tx
            .query_row(
                "SELECT id,hash FROM documents WHERE path=?",
                [&file.path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let refresh = if let Some((id, _)) = &previous {
            tx.execute("DELETE FROM pending_search_refresh WHERE document_id=?", [id])? > 0
        } else {
            false
        };
        if !refresh && previous.as_ref().is_some_and(|(_, h)| h == &file.fingerprint) {
            tx.execute(
                "UPDATE documents SET mtime=?,size=? WHERE path=?",
                params![file.mtime, file.size, file.path],
            )?;
            return Ok(false);
        }
        let id = if let Some((id, _)) = previous {
            tx.execute(
                "DELETE FROM chunk_fts WHERE rowid IN (SELECT id FROM chunks WHERE document_id=?)",
                [id],
            )?;
            tx.execute("DELETE FROM chunks WHERE document_id=?", [id])?;
            tx.execute(
                "UPDATE documents SET root=?,hash=?,mtime=?,name=?,size=? WHERE id=?",
                params![root, file.fingerprint, file.mtime, file.name, file.size, id],
            )?;
            id
        } else {
            tx.execute(
                "INSERT INTO documents(root,path,name,hash,mtime,size) VALUES(?,?,?,?,?,?)",
                params![
                    root,
                    file.path,
                    file.name,
                    file.fingerprint,
                    file.mtime,
                    file.size
                ],
            )?;
            tx.last_insert_rowid()
        };
        tx.execute("INSERT INTO retrieval_vocabulary(document_id,terms) VALUES(?1,?2) ON CONFLICT(document_id) DO UPDATE SET terms=excluded.terms",
            params![id, serde_json::to_string(&file.retrieval_terms)?])?;
        tx.execute("INSERT INTO explore_summaries(document_id,hash,algorithm,terms) VALUES(?1,?2,?3,?4) ON CONFLICT(document_id) DO UPDATE SET hash=excluded.hash,algorithm=excluded.algorithm,terms=excluded.terms",
            params![id, file.fingerprint, text::EXPLORE_SUMMARY_VERSION, serde_json::to_string(&file.explore_terms)?])?;
        for prepared in file.chunks {
            let chunk = prepared.chunk;
            let start = chunk.ranges.first().unwrap().0;
            let end = chunk.ranges.last().unwrap().1;
            tx.execute("INSERT INTO chunks(document_id,heading,ranges,start_line,end_line,spans) VALUES(?,?,?,?,?,?)",
                params![id,chunk.heading,serde_json::to_string(&chunk.ranges)?,start,end,serde_json::to_string(&chunk.spans)?])?;
            let chunk_id = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO chunk_fts(rowid,title,heading,body) VALUES(?,?,?,?)",
                params![chunk_id, file.title, prepared.heading, prepared.content],
            )?;
        }
        match &file.note_body {
            Some(body) => Self::index_note_tx(tx, id, &file.path, &file.fingerprint, body)?,
            None => { tx.execute("DELETE FROM notes WHERE document_id=?", [id])?; }
        }
        tx.execute("UPDATE metadata SET version=version+1", [])?;
        Ok(true)
    }
    pub fn verify_root(&self, root: &str) -> Result<()> {
        let mut db = self.connection();
        let tx = db.transaction()?;
        tx.execute("UPDATE documents SET mtime=0 WHERE root=?", [root])?;
        tx.execute("UPDATE conversions SET mtime=NULL WHERE root=?", [root])?;
        tx.execute("UPDATE conversion_failures SET mtime=NULL WHERE root=?", [root])?;
        tx.commit()?;
        Ok(())
    }
    pub fn invalidate_index(&self) -> Result<()> {
        let mut c = self.connection();
        let tx = c.transaction()?;
        tx.execute("DELETE FROM chunk_fts", [])?;
        tx.execute("DELETE FROM chunks", [])?;
        tx.execute("UPDATE documents SET hash=''", [])?;
        tx.execute("UPDATE metadata SET version=version+1", [])?;
        tx.commit()?;
        Ok(())
    }
    pub fn remove_indexed(&self, path: &str) -> Result<()> {
        let mut db = self.connection();
        let tx = db.transaction()?;
        let root = Self::remove_indexed_tx(&tx, path)?;
        tx.commit()?;
        if let Some(root) = root { self.indexing.record_file(&root, Path::new(path), IndexOutcome::Updated); }
        Ok(())
    }
    fn remove_indexed_if_unchanged(&self, path: &str, expected: Option<&IndexedVersion>) -> Result<()> {
        let mut db = self.connection();
        let tx = db.transaction()?;
        let current: Option<IndexedVersion> = tx.query_row("SELECT hash,mtime,size FROM documents WHERE path=?", [path], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?))).optional()?;
        if current.as_ref() != expected { return Ok(()); }
        let root = Self::remove_indexed_tx(&tx, path)?;
        tx.commit()?;
        if let Some(root) = root { self.indexing.record_file(&root, Path::new(path), IndexOutcome::Updated); }
        Ok(())
    }
    fn remove_indexed_tx(tx: &rusqlite::Transaction<'_>, path: &str) -> Result<Option<String>> {
        let root = tx.query_row("SELECT root FROM documents WHERE path=?", [path], |row| row.get::<_,String>(0)).optional()?;
        tx.execute("DELETE FROM chunk_fts WHERE rowid IN (SELECT c.id FROM chunks c JOIN documents d ON d.id=c.document_id WHERE d.path=?)",[path])?;
        let removed = tx.execute("DELETE FROM documents WHERE path=?", [path])?;
        tx.execute("DELETE FROM index_issues WHERE path=?", [path])?;
        Self::mark_note_sources_removed_tx(tx, path, false)?;
        if removed > 0 { tx.execute("UPDATE metadata SET version=version+1", [])?; }
        Ok(root)
    }
    pub fn search_files(
        &self,
        query: &str,
        scope: &[String],
        limit: usize,
    ) -> Result<Vec<Candidate>> {
        Ok(self.search_files_page(query, scope, 1, limit)?.0)
    }
    pub fn search_entries(
        &self,
        query: &str,
        scope: &[String],
        page: usize,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<EntrySearch> {
        let entries = self.matching_name_entries(query, scope, cancel, &mut Vec::new())?;
        let total = entries.len();
        let page_size = SEARCH_PAGE_SIZE;
        let page = page.clamp(1, total.div_ceil(page_size).max(1));
        let entries = entries.into_iter().skip((page - 1) * page_size).take(page_size).collect();
        Ok(EntrySearch { entries, pagination: SearchPagination { total, page, page_size } })
    }
    pub fn search_quick_page(
        &self,
        query: &str,
        scope: &[String],
        page: usize,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<QuickSearchPage> {
        self.quick_search_checked(query, scope, &[], page, SEARCH_PAGE_SIZE, cancel, |_, _| true).map(|(page, _)| page)
    }

    pub(crate) fn quick_search_checked(
        &self,
        query: &str,
        directories: &[String],
        exclude: &[String],
        page: usize,
        page_size: usize,
        cancel: &tokio_util::sync::CancellationToken,
        allowed: impl Fn(&Path, Option<&Path>) -> bool,
    ) -> Result<(QuickSearchPage, bool)> {
        anyhow::ensure!(!cancel.is_cancelled(), "已停止");
        let page = page.max(1).min(i64::MAX as usize);
        let version = self.version()?;
        let settings = self.settings()?;
        let key = QuickQuery {
            query: query.to_owned(), directories: directories.to_vec(), exclude: exclude.to_vec(),
            page, page_size, roots: self.registered_root_paths()?,
            removed: self.excluded_directories()?, show_hidden: settings.show_hidden, skipped: settings.excluded,
        };
        let cached = {
            let mut cache = self.query_cache.lock().unwrap();
            cache.refresh(version);
            cache.quick.get(&key).cloned()
        };
        let expression = text::match_query(query);
        let fts = if expression.is_empty() { "\"\"".to_owned() } else { format!("{{heading body}} : ({expression})") };
        let terms = text::search_terms(query);
        let mut prepared = HashMap::new();
        let mut documents = HashMap::new();
        let ranking = match cached {
            Some(ranking) if ranking.sources.iter().all(|s| s.upgrade().is_some_and(|names| names.current())) => ranking,
            _ => {
                let (mut ranking, seeds, entries) = self.quick_ranking(&key, &fts, cancel)?;
                if seeds.len() > 1 {
                    prepared = ranking.rerank(&key, &terms, seeds, entries, &allowed, cancel, &mut documents)?;
                }
                let ranking = Arc::new(ranking);
                if !ranking.sources.is_empty() && self.version()? == version {
                    let limit = self.runtime_settings().query_cache_entries;
                    let mut cache = self.query_cache.lock().unwrap();
                    if cache.version == Some(version) {
                        cache.quick.insert(key, ranking.clone());
                        while cache.quick.len() > limit { cache.quick.shift_remove_index(0); }
                    }
                }
                ranking
            }
        };
        let mut hits = Vec::new();
        for (candidate, entry) in &ranking.rows {
            anyhow::ensure!(!cancel.is_cancelled(), "已停止");
            if let Some(c) = candidate {
                if !allowed(Path::new(&c.path), c.source_path.as_deref().map(Path::new)) { continue; }
                let result = match prepared.remove(&c.id) {
                    Some(content) => Some(Candidate { content, ..c.clone() }),
                    None => hydrate_candidate(c.clone(), &mut documents)?,
                };
                if let Some(mut result) = result {
                    result.order = hits.len();
                    if result.heading.contains("User · ") && text::is_markdown(Path::new(&result.path)) {
                        result = related_chat_answer(&self.connection(), &fts, &result, &mut documents)?.unwrap_or(result);
                    }
                    hits.push(QuickSearchHit::Candidate(result));
                    continue;
                }
            }
            if let Some(entry) = entry {
                if allowed(Path::new(&entry.path), None) {
                    hits.push(QuickSearchHit::Entry(entry.clone()));
                }
            }
        }
        anyhow::ensure!(!cancel.is_cancelled(), "已停止");
        let pagination = SearchPagination {
            total: ranking.total.saturating_sub(ranking.rows.len() - hits.len()),
            page: page.min(ranking.total.div_ceil(page_size).max(1)),
            page_size,
        };
        let more = page < ranking.total.div_ceil(page_size);
        Ok((QuickSearchPage { hits, pagination, terms }, more))
    }

    fn quick_ranking(
        &self, key: &QuickQuery, fts: &str, cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<(QuickRanking, Vec<Candidate>, Vec<Entry>)> {
        let mut sources = Vec::new();
        let mut entries = self.matching_name_entries(&key.query, &key.directories, cancel, &mut sources)?;
        let files_only = !key.exclude.is_empty();
        if files_only {
            let patterns = key.exclude.iter().map(|p| glob::Pattern::new(&p.replace('\\', "/")))
                .collect::<Result<Vec<_>, _>>()?;
            entries.retain(|entry| key.directories.iter().any(|dir| {
                Path::new(&entry.path).strip_prefix(dir).is_ok_and(|relative| {
                    !patterns.iter().any(|p| crate::cli_match::path_filter_matches(p, relative))
                })
            }));
        }
        let scope = serde_json::to_string(&self.search_scopes_excluding_each(&key.directories, &key.exclude)?)?;
        let (page, page_size) = (key.page, key.page_size);
        let paths = serde_json::to_string(&entries.iter().map(|entry| &entry.path).collect::<Vec<_>>())?;
        // Keep file counts, name-only results and the BM25 tail unchanged. The
        // first 100 passages can only reorder a prefix of the distinct files.
        let connection = self.connection();
        let mut statement = connection.prepare(
            "WITH names AS MATERIALIZED (
                SELECT CAST(key AS INTEGER) AS position,value AS path FROM json_each(?3)
            ), matched AS MATERIALIZED (
                SELECT c.id,COALESCE(cv.source,d.path) AS path,bm25(chunk_fts,2,2,1) AS score
                FROM chunk_fts JOIN chunks c ON c.id=chunk_fts.rowid
                JOIN documents d ON d.id=c.document_id
                LEFT JOIN conversions cv ON cv.output=d.path AND cv.valid=1
                WHERE chunk_fts MATCH ?1 AND CASE WHEN ?6 THEN
                    d.path IN (SELECT value FROM json_each(?2))
                ELSE json_array_length(?2)=0 OR EXISTS(
                    SELECT 1 FROM json_each(?2) s
                    WHERE instr(replace(d.path,char(92),'/')||'/',rtrim(replace(s.value,char(92),'/'),'/')||'/')=1
                    OR instr(replace(cv.source,char(92),'/')||'/',rtrim(replace(s.value,char(92),'/'),'/')||'/')=1
                ) END
            ), best AS MATERIALIZED (
                SELECT id,path,score FROM (
                    SELECT *,row_number() OVER (PARTITION BY path ORDER BY score,id) AS rank FROM matched
                ) WHERE rank=1
            ), combined AS MATERIALIZED (
                SELECT n.position,b.id,b.score FROM names n LEFT JOIN best b ON b.path=n.path
                UNION ALL
                SELECT NULL,b.id,b.score FROM best b WHERE b.path NOT IN (SELECT path FROM names)
            ), stats AS MATERIALIZED (
                SELECT count(*) AS total FROM combined
            ), bounds AS (
                SELECT (max(1,min(?4,(total+?5-1)/?5))-1)*?5 AS off FROM stats
            ), page_hits AS MATERIALIZED (
                SELECT position,id,score FROM combined
                ORDER BY id IS NULL,score,id,position
                LIMIT ?5 OFFSET (SELECT off FROM bounds)
            ), seeds AS MATERIALIZED (
                SELECT id,score FROM matched ORDER BY score,id
                LIMIT (SELECT CASE WHEN off < ?7 THEN ?7 ELSE 0 END FROM bounds)
            ), selected AS (
                SELECT position,id,score,0 AS seed FROM page_hits
                UNION ALL SELECT NULL,id,score,1 FROM seeds
            )
            SELECT c.id,d.id,d.path,d.name,c.heading,c.start_line,c.end_line,c.ranges,h.score,d.hash,c.spans,
                (SELECT source FROM conversions WHERE output=d.path AND valid=1),h.position,stats.total,h.seed
            FROM selected h LEFT JOIN chunks c ON c.id=h.id LEFT JOIN documents d ON d.id=c.document_id
            CROSS JOIN stats ORDER BY h.seed,h.id IS NULL,h.score,h.id,h.position",
        )?;
        let mut rows = statement.query(params![fts, scope, paths, page, page_size, files_only, QUICK_RERANK_LIMIT])?;
        let mut ranked = Vec::new();
        let mut seeds = Vec::new();
        let mut total = 0;
        while let Some(row) = rows.next()? {
            anyhow::ensure!(!cancel.is_cancelled(), "已停止");
            if row.get::<_, bool>(14)? {
                seeds.push(candidate_metadata(row, seeds.len())?);
                continue;
            }
            total = row.get(13)?;
            let candidate = row.get::<_, Option<i64>>(0)?.map(|_| candidate_metadata(row, ranked.len())).transpose()?;
            let entry = row.get::<_, Option<usize>>(12)?.map(|position| entries[position].clone());
            ranked.push((candidate, entry));
        }
        Ok((QuickRanking { rows: ranked, total, sources }, seeds, entries))
    }
    pub fn search_files_page(
        &self,
        query: &str,
        scope: &[String],
        page: usize,
        page_size: usize,
    ) -> Result<(Vec<Candidate>, SearchPagination)> {
        let expression = text::match_query(query);
        if expression.is_empty() {
            return Ok((vec![], SearchPagination { total: 0, page: 1, page_size }));
        }
        let mut db = self.connection();
        let connection = db.transaction()?;
        let scope = serde_json::to_string(scope)?;
        let total: usize = connection.query_row("SELECT COUNT(DISTINCT c.document_id)
            FROM chunk_fts JOIN chunks c ON c.id=chunk_fts.rowid JOIN documents d ON d.id=c.document_id
            WHERE chunk_fts MATCH ?1 AND (json_array_length(?2)=0 OR EXISTS(
                SELECT 1 FROM json_each(?2) s WHERE (instr(replace(d.path,char(92),'/')||'/',rtrim(replace(s.value,char(92),'/'),'/')||'/')=1 OR EXISTS(SELECT 1 FROM conversions cv WHERE cv.output=d.path AND cv.valid=1 AND instr(replace(cv.source,char(92),'/')||'/',rtrim(replace(s.value,char(92),'/'),'/')||'/')=1))
            ))", params![expression, scope], |r| r.get(0))?;
        let page = page.min(total.div_ceil(page_size).max(1));
        let mut statement=connection.prepare("WITH matched AS MATERIALIZED (
            SELECT c.id,c.document_id,bm25(chunk_fts,2,2,1) AS score
            FROM chunk_fts JOIN chunks c ON c.id=chunk_fts.rowid JOIN documents d ON d.id=c.document_id
            WHERE chunk_fts MATCH ?1 AND (json_array_length(?2)=0 OR EXISTS(
                SELECT 1 FROM json_each(?2) s WHERE (instr(replace(d.path,char(92),'/')||'/',rtrim(replace(s.value,char(92),'/'),'/')||'/')=1 OR EXISTS(SELECT 1 FROM conversions cv WHERE cv.output=d.path AND cv.valid=1 AND instr(replace(cv.source,char(92),'/')||'/',rtrim(replace(s.value,char(92),'/'),'/')||'/')=1))
            ))
        ), ranked AS (
            SELECT id,score,row_number() OVER (PARTITION BY document_id ORDER BY score,id) AS position FROM matched
        ), top_hits AS MATERIALIZED (
            SELECT id,score FROM ranked WHERE position=1 ORDER BY score,id LIMIT ?3 OFFSET ?4
        )
        SELECT c.id,d.id,d.path,d.name,c.heading,c.start_line,c.end_line,c.ranges,r.score,d.hash,c.spans,
            (SELECT source FROM conversions WHERE output=d.path AND valid=1)
        FROM top_hits r JOIN chunks c ON c.id=r.id JOIN documents d ON d.id=c.document_id
        ORDER BY r.score,c.id")?;
        let mut rows = statement.query(params![
            expression,
            scope,
            page_size as i64,
            ((page - 1) * page_size) as i64
        ])?;
        let mut results = vec![];
        let mut documents = HashMap::new();
        let mut skipped = 0;
        while let Some(row) = rows.next()? {
            match candidate_from_row(row, results.len(), &mut documents)? {
                Some(candidate) if candidate.heading.contains("User · ") && text::is_markdown(Path::new(&candidate.path)) => {
                    let answer = related_chat_answer(&connection, &expression, &candidate, &mut documents)?;
                    results.push(answer.unwrap_or(candidate));
                }
                Some(candidate) => results.push(candidate),
                None => skipped += 1,
            }
        }
        // Stale or unreadable files were dropped from this page; keep the count honest.
        let total = total.saturating_sub(skipped);
        Ok((results, SearchPagination { total, page, page_size }))
    }
    pub fn candidate_query(
        &self,
        expression: &str,
        required: Option<&str>,
        scope: &[String],
        references: &[String],
        excluded: &[i64],
        limit: usize,
    ) -> Result<Vec<Candidate>> {
        self.candidate_query_in_scope(expression, required, SearchScope::Paths(scope), references, excluded, limit)
    }
    pub(crate) fn candidate_query_in_scope(
        &self,
        expression: &str,
        required: Option<&str>,
        scope: SearchScope<'_>,
        references: &[String],
        excluded: &[i64],
        limit: usize,
    ) -> Result<Vec<Candidate>> {
        self.candidate_query_with_rank(expression, required, scope, references, excluded, limit, None)
    }
    pub(crate) fn candidate_query_with_rank(
        &self,
        expression: &str,
        required: Option<&str>,
        scope: SearchScope<'_>,
        references: &[String],
        excluded: &[i64],
        limit: usize,
        rank: Option<&ScopedRank<'_>>,
    ) -> Result<Vec<Candidate>> {
        let mut excluded = excluded.to_vec();
        excluded.sort_unstable();
        self.candidate_query_on(0, rank, CandidateQuery {
            scoped_rank: rank.is_some(),
            expression: expression.to_owned(),
            required: required.map(str::to_owned),
            scope: scope.paths().to_vec(),
            files_only: scope.files_only(),
            references: references.to_vec(),
            excluded,
            limit,
        })
    }

    pub fn candidate_queries(
        &self,
        expression: &str,
        required: &[String],
        scope: &[String],
        references: &[String],
        excluded: &[i64],
        limit: usize,
    ) -> Result<Vec<Vec<Candidate>>> {
        self.candidate_queries_in_scope(expression, required, SearchScope::Paths(scope), references, excluded, limit, None)
    }
    pub(crate) fn candidate_queries_in_scope(
        &self,
        expression: &str,
        required: &[String],
        scope: SearchScope<'_>,
        references: &[String],
        excluded: &[i64],
        limit: usize,
        rank: Option<&ScopedRank<'_>>,
    ) -> Result<Vec<Vec<Candidate>>> {
        let mut excluded = excluded.to_vec();
        excluded.sort_unstable();
        let workers = required.len().min(self.runtime_settings().query_workers);
        let batches = thread::scope(|threads| {
            let handles: Vec<_> = (0..workers).map(|worker| {
                let excluded = &excluded;
                threads.spawn(move || -> Result<Vec<_>> {
                    (worker..required.len()).step_by(workers).map(|position| {
                        let rows = self.candidate_query_on(worker, rank, CandidateQuery {
                            scoped_rank: rank.is_some(),
                            expression: expression.to_owned(),
                            required: Some(required[position].clone()),
                            scope: scope.paths().to_vec(),
                            files_only: scope.files_only(),
                            references: references.to_vec(),
                            excluded: excluded.clone(),
                            limit,
                        })?;
                        Ok((position, rows))
                    }).collect()
                })
            }).collect();
            handles.into_iter().map(|handle| {
                handle.join().expect("BM25 query worker panicked")
            }).collect::<Result<Vec<_>>>()
        })?;
        let mut results = vec![vec![]; required.len()];
        for batch in batches {
            for (position, rows) in batch {
                results[position] = rows;
            }
        }
        Ok(results)
    }

    fn candidate_query_on(&self, reader: usize, rank: Option<&ScopedRank<'_>>, key: CandidateQuery) -> Result<Vec<Candidate>> {
        let mut slot = self.query_reader(reader)?;
        let connection = slot.as_mut().expect("query reader initialized");
        let transaction = connection.transaction()?;
        // The version and candidates come from the same SQLite read snapshot.
        let version = transaction.query_row("SELECT version FROM metadata WHERE id=1", [], |row| row.get(0))?;
        if rank.is_some_and(|r| r.corpus.version != version) { bail!("索引已更新，请重新查询"); }
        let cached = self.query_cache.lock().expect("query cache mutex poisoned").get(version, &key);
        let metadata = if let Some(rows) = cached {
            rows
        } else {
            let rows = if let Some(rank) = rank {
                if rank.stats.is_empty() { vec![] } else {
                    Self::query_candidate_metadata(&transaction, &key, &rank.stats, Some(&rank.corpus.documents))?
                }
            } else {
                let stats = self.rank_statistics(&transaction, version, &key.expression)?;
                if stats.is_empty() { vec![] } else {
                    let scope = if key.files_only { SearchScope::Files(&key.scope) } else { SearchScope::Paths(&key.scope) };
                    let documents = self.scope_document_ids(&transaction, version, scope, &key.references)?;
                    Self::query_candidate_metadata(&transaction, &key, &stats, documents.as_deref())?
                }
            };
            self.query_cache.lock().expect("query cache mutex poisoned").insert_with_limit(version, key, rows.clone(), self.runtime_settings().query_cache_entries);
            rows
        };
        transaction.commit()?;
        drop(slot);
        let mut documents = HashMap::new();
        let mut hydrated = Vec::with_capacity(metadata.len());
        for candidate in metadata {
            if let Some(candidate) = hydrate_candidate(candidate, &mut documents)? {
                hydrated.push(candidate);
            }
        }
        for candidate in &mut hydrated {
            self.attach_figures(candidate);
        }
        Ok(hydrated)
    }

    fn rank_statistics(&self, connection: &Connection, version: i64, expression: &str) -> Result<Vec<u8>> {
        let mut cache = self.query_cache.lock().expect("query cache mutex poisoned");
        if cache.version == Some(version) {
            if let Some(stats) = cache.rank_stats.get(expression) { return Ok(stats.clone()); }
        }
        let stats = connection.query_row(
            "SELECT sag_stats(chunk_fts) FROM chunk_fts WHERE chunk_fts MATCH ? LIMIT 1",
            [expression], |row| row.get::<_, Vec<u8>>(0),
        ).optional()?.unwrap_or_default();
        if cache.version == Some(version) {
            cache.rank_stats.insert(expression.to_owned(), stats.clone());
            while cache.rank_stats.len() > self.runtime_settings().query_cache_entries { cache.rank_stats.shift_remove_index(0); }
        }
        Ok(stats)
    }

    pub(crate) fn search_scopes_excluding(&self, root: &Path, scopes: &[String], exclude: &[String]) -> Result<Vec<String>> {
        if exclude.is_empty() { return Ok(scopes.to_vec()); }
        let patterns = exclude.iter().map(|p| glob::Pattern::new(&p.replace('\\', "/")).context("排除路径通配符无效")).collect::<Result<Vec<_>>>()?;
        let db = self.connection();
        let mut query = db.prepare("SELECT d.path,COALESCE(cv.source,d.path) FROM documents d LEFT JOIN conversions cv ON cv.output=d.path AND cv.valid=1")?;
        let rows = query.query_map([], |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?;
        let mut allowed = vec![];
        for row in rows {
            let (output, source) = row?;
            let source = Path::new(&source);
            if !scopes.iter().any(|scope| source.starts_with(scope) || Path::new(&output).starts_with(scope)) { continue; }
            let relative = source.strip_prefix(root).map(Path::to_path_buf).ok().or_else(|| {
                // Converted output directories mirror the source directories,
                // but their file names have an extra .md suffix.
                Some(Path::new(&output).strip_prefix(root).ok()?.with_file_name(source.file_name()?))
            });
            let Some(relative) = relative else { continue; };
            if !patterns.iter().any(|pattern| crate::cli_match::path_filter_matches(pattern, &relative)) { allowed.push(output); }
        }
        Ok(allowed)
    }
    pub(crate) fn search_scopes_excluding_each(&self, scopes: &[String], exclude: &[String]) -> Result<Vec<String>> {
        if exclude.is_empty() { return Ok(scopes.to_vec()); }
        let mut allowed = vec![];
        for scope in scopes {
            let path = Path::new(scope);
            let base = if path.is_file() { path.parent().context("搜索路径缺少父目录")? } else { path };
            allowed.extend(self.search_scopes_excluding(base, std::slice::from_ref(scope), exclude)?);
        }
        allowed.sort(); allowed.dedup();
        Ok(allowed)
    }

    pub(crate) fn search_references_in_scopes(&self, references: &[String], scopes: &[String]) -> Result<Vec<String>> {
        if references.is_empty() { return Ok(vec![]); }
        let within_scope = |path: &str| scopes.iter().any(|scope| Path::new(path).starts_with(scope));
        let db = self.connection();
        let mut query = db.prepare("SELECT output FROM conversions WHERE source=? AND valid=1")?;
        let mut allowed = vec![];
        for reference in references {
            let included = if within_scope(reference) {
                true
            } else {
                let output: Option<String> = query.query_row([reference], |row| row.get(0)).optional()?;
                output.as_deref().is_some_and(within_scope)
            };
            if included { allowed.push(reference.clone()); }
        }
        Ok(allowed)
    }

    fn scope_document_ids(&self, connection: &Connection, version: i64, scope: SearchScope<'_>, references: &[String]) -> Result<Option<Arc<str>>> {
        let files_only = scope.files_only();
        let scope = scope.paths();
        if scope.is_empty() { return Ok(files_only.then(|| Arc::<str>::from("[]"))); }
        let key = CorpusScope { scope: scope.to_vec(), files_only, references: references.to_vec() };
        {
            let mut cache = self.query_cache.lock().expect("query cache mutex poisoned");
            if cache.refresh(version) {
                if let Some(documents) = cache.scope_documents.shift_remove(&key) {
                    cache.scope_documents.insert(key, documents.clone());
                    return Ok(documents);
                }
            }
        }
        // An old indexed file can already have become a directory while an
        // incremental update has indexed its children but not removed that row.
        let directories = scope.iter().filter(|path| !files_only && Path::new(path).is_dir()).collect::<Vec<_>>();
        let mut query = connection.prepare(SCOPE_DOCUMENT_IDS_SQL)?;
        let ids = query.query_map(params![serde_json::to_string(scope)?, serde_json::to_string(references)?, serde_json::to_string(&directories)?, files_only], |row| row.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let total: usize = connection.query_row("SELECT COUNT(*) FROM documents", [], |row| row.get(0))?;
        // A scope covering every indexed document uses the same query as all files.
        let documents = if ids.len() == total { None } else { Some(Arc::<str>::from(serde_json::to_string(&ids)?)) };
        let mut cache = self.query_cache.lock().expect("query cache mutex poisoned");
        if cache.version == Some(version) {
            cache.scope_documents.insert(key, documents.clone());
            while cache.scope_documents.len() > self.runtime_settings().corpus_cache_entries { cache.scope_documents.shift_remove_index(0); }
        }
        Ok(documents)
    }

    fn query_candidate_metadata(c: &Connection, key: &CandidateQuery, stats: &[u8], documents: Option<&str>) -> Result<Vec<Candidate>> {
        let sql = "WITH top_hits AS MATERIALIZED (
                SELECT rowid,sag_bm25(chunk_fts,?5,2,2,1) AS score FROM chunk_fts
                WHERE chunk_fts MATCH ?1
                AND rowid NOT IN (SELECT value FROM json_each(?2))
                AND (?3 IS NULL OR +rowid IN (
                    SELECT id FROM chunks WHERE document_id IN (SELECT value FROM json_each(?3))
                ))
                ORDER BY score,rowid LIMIT ?4
            )
            SELECT c.id,d.id,d.path,d.name,c.heading,c.start_line,c.end_line,c.ranges,h.score,d.hash,c.spans,
                (SELECT source FROM conversions WHERE output=d.path AND valid=1)
            FROM top_hits h JOIN chunks c ON c.id=h.rowid JOIN documents d ON d.id=c.document_id
            ORDER BY h.score,c.id";
        let expression = key.required.as_ref().map_or_else(|| key.expression.clone(), |required| format!("({}) AND ({required})", key.expression));
        let mut values: Vec<rusqlite::types::Value> = vec![
            expression.into(),
            serde_json::to_string(&key.excluded)?.into(),
            documents.map(str::to_owned).into(),
            (key.limit as i64).into(),
            stats.to_vec().into(),
        ];
        let read = |sql: &str, values: &[rusqlite::types::Value]| -> Result<Vec<Candidate>> {
            let mut query = c.prepare(sql)?;
            let mut rows = query.query(rusqlite::params_from_iter(values))?;
            let mut result = vec![];
            while let Some(row) = rows.next()? { result.push(candidate_metadata(row, result.len())?); }
            Ok(result)
        };
        if key.required.is_none() && key.limit >= 100 {
            static PHRASES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r#""(?:""|[^"])*""#).unwrap());
            let phrases: Vec<_> = PHRASES.find_iter(&key.expression).map(|m| m.as_str()).collect();
            let idfs: Vec<_> = stats.chunks_exact(8).skip(1).map(|bytes| f64::from_ne_bytes(bytes.try_into().unwrap())).collect();
            if phrases.len() >= 8 && phrases.len() == idfs.len() {
                let mut selected: Vec<_> = (0..idfs.len()).collect();
                selected.sort_by(|&a, &b| idfs[b].total_cmp(&idfs[a]).then(a.cmp(&b)));
                selected.truncate((idfs.len() as f64 * 0.55).ceil() as usize);
                let subset = selected.iter().map(|&i| phrases[i]).collect::<Vec<_>>().join(" OR ");
                let bound = 2.2 * idfs.iter().enumerate().filter(|(i, _)| !selected.contains(i)).map(|(_, idf)| idf).sum::<f64>();
                let restricted = sql.replace("ORDER BY score,rowid LIMIT ?4", "AND +rowid IN (SELECT rowid FROM chunk_fts WHERE chunk_fts MATCH ?6) ORDER BY score,rowid LIMIT ?4");
                values.push(subset.into());
                let possible = read(&restricted, &values)?;
                values.pop();
                if possible.len() == key.limit && -possible.last().unwrap().bm25 > bound { return Ok(possible); }
            }
        }
        read(sql, &values)
    }

    pub fn has_candidate_match(&self, expression: &str, scope: &[String], references: &[String], excluded: &[i64]) -> Result<bool> {
        self.has_candidate_match_in_scope(expression, SearchScope::Paths(scope), references, excluded)
    }
    pub(crate) fn has_candidate_match_in_scope(&self, expression: &str, scope: SearchScope<'_>, references: &[String], excluded: &[i64]) -> Result<bool> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let version = transaction.query_row("SELECT version FROM metadata WHERE id=1", [], |row| row.get(0))?;
        let documents = self.scope_document_ids(&transaction, version, scope, references)?;
        let found = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM chunk_fts WHERE chunk_fts MATCH ?1
                AND rowid NOT IN (SELECT value FROM json_each(?2))
                AND (?3 IS NULL OR +rowid IN (
                    SELECT id FROM chunks WHERE document_id IN (SELECT value FROM json_each(?3))
                )) LIMIT 1)",
            params![expression, serde_json::to_string(excluded)?, documents.as_deref()],
            |row| row.get(0),
        )?;
        transaction.commit()?;
        Ok(found)
    }
    pub fn reference_candidates(
        &self,
        references: &[String],
        limit: usize,
    ) -> Result<Vec<Candidate>> {
        let mut result = {
            let c = self.connection();
            let mut q=c.prepare("SELECT c.id,d.id,d.path,d.name,c.heading,c.start_line,c.end_line,c.ranges,0.0,d.hash,c.spans,
                (SELECT source FROM conversions WHERE output=d.path AND valid=1) FROM chunks c JOIN documents d ON d.id=c.document_id WHERE (d.path IN (SELECT value FROM json_each(?1)) OR d.path IN (SELECT output FROM conversions WHERE valid=1 AND source IN (SELECT value FROM json_each(?1)))) ORDER BY c.id LIMIT ?2")?;
            let mut rows = q.query(params![serde_json::to_string(references)?, limit as i64])?;
            let mut result = vec![];
            let mut documents = HashMap::new();
            while let Some(row) = rows.next()? {
                if let Some(candidate) = candidate_from_row(row, result.len(), &mut documents)? {
                    result.push(candidate);
                }
            }
            result
        };
        // authorize() locks the database again; release the query guard first.
        for candidate in &mut result {
            self.attach_figures(candidate);
        }
        Ok(result)
    }
    pub(crate) fn retrieval_titles_in_scope(
        &self,
        scope: SearchScope<'_>,
        references: &[String],
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<Arc<crate::sag2_v10::TitleIndex>> {
        let version = self.version()?;
        let key = CorpusScope { scope: scope.paths().to_vec(), files_only: scope.files_only(), references: references.to_vec() };
        {
            let mut cache = self.query_cache.lock().expect("query cache mutex poisoned");
            if cache.refresh(version) {
                if let Some(corpus) = cache.corpora.shift_remove(&key) {
                    cache.corpora.insert(key, corpus.clone());
                    return Ok(corpus);
                }
            }
        }
        use crate::sag2_v10::TitleIndex;
        let (mut rows, writable) = {
            let mut db = self.connection();
            let tx = db.transaction()?;
            let snapshot: i64 = tx.query_row("SELECT version FROM metadata WHERE id=1", [], |r| r.get(0))?;
            if snapshot != version { bail!("索引已更新，请重新查询") }
            let documents = self.scope_document_ids(&tx, snapshot, scope, references)?;
            // Read-only clients can open an index created before the title cache existed.
            let writable = !tx.is_readonly("main")?;
            let cached = writable || tx.table_exists(None, "retrieval_titles")?;
            let columns = if cached {
                "SELECT d.id,d.name,t.terms FROM documents d LEFT JOIN retrieval_titles t ON t.document_id=d.id AND t.name=d.name"
            } else {
                "SELECT d.id,d.name,NULL FROM documents d"
            };
            let mut query = tx.prepare(&format!("{columns} WHERE EXISTS(SELECT 1 FROM chunks c WHERE c.document_id=d.id)
                AND (?1 IS NULL OR d.id IN (SELECT value FROM json_each(?1)))"))?;
            let rows = query.query_map([documents.as_deref()], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))
            })?.collect::<rusqlite::Result<Vec<_>>>()?;
            drop(query);
            tx.commit()?;
            (rows, writable)
        };
        // Tokenize only new or renamed files, outside the database lock.
        let mut missing = Vec::new();
        for (i, (_, name, terms)) in rows.iter_mut().enumerate() {
            if cancel.is_cancelled() { bail!("已停止") }
            if terms.is_none() {
                *terms = Some(TitleIndex::terms(name));
                missing.push(i);
            }
        }
        if writable && !missing.is_empty() {
            let mut db = self.connection();
            let tx = db.transaction()?;
            let current: i64 = tx.query_row("SELECT version FROM metadata WHERE id=1", [], |r| r.get(0))?;
            if current != version { bail!("索引已更新，请重新查询") }
            let mut insert = tx.prepare("INSERT OR REPLACE INTO retrieval_titles(document_id,name,terms) VALUES(?,?,?)")?;
            for i in missing {
                if cancel.is_cancelled() { bail!("已停止") }
                let (id, name, terms) = &rows[i];
                insert.execute(params![id, name, terms])?;
            }
            drop(insert);
            tx.commit()?;
        }
        let corpus = Arc::new(TitleIndex::new(rows.into_iter().map(|(_, name, terms)| (name, terms.unwrap())))?);
        if cancel.is_cancelled() { bail!("已停止") }
        if self.version()? != version { bail!("索引已更新，请重新查询") }
        let mut cache = self.query_cache.lock().expect("query cache mutex poisoned");
        if cache.refresh(version) {
            cache.corpora.insert(key, corpus.clone());
            while cache.corpora.len() > self.runtime_settings().corpus_cache_entries { cache.corpora.shift_remove_index(0); }
        }
        Ok(corpus)
    }

    // Full vocabulary statistics are only needed for the reference ranking tests.
    #[cfg(test)]
    pub(crate) fn retrieval_statistics(
        &self,
        scope: &[String],
        references: &[String],
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<Arc<crate::sag2_v10::Corpus>> {
        self.retrieval_statistics_in_scope(SearchScope::Paths(scope), references, cancel)
    }
    #[cfg(test)]
    pub(crate) fn retrieval_statistics_in_scope(
        &self,
        scope: SearchScope<'_>,
        references: &[String],
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<Arc<crate::sag2_v10::Corpus>> {
        let version = self.version()?;
        let rows = {
            let mut db = self.connection();
            let tx = db.transaction()?;
            let snapshot: i64 = tx.query_row("SELECT version FROM metadata WHERE id=1", [], |r| r.get(0))?;
            if snapshot != version { bail!("索引已更新，请重新查询") }
            let documents = self.scope_document_ids(&tx, snapshot, scope, references)?;
            let mut query = tx.prepare("SELECT d.id,d.name,d.path,d.hash,v.terms,CASE WHEN v.document_id IS NULL THEN (SELECT json_group_array(json(c.spans)) FROM chunks c WHERE c.document_id=d.id) END FROM documents d LEFT JOIN retrieval_vocabulary v ON v.document_id=d.id WHERE EXISTS(SELECT 1 FROM chunks c WHERE c.document_id=d.id) AND (?1 IS NULL OR d.id IN (SELECT value FROM json_each(?1))) ORDER BY d.id")?;
            let rows = query.query_map([documents.as_deref()], |r| {
                Ok((r.get::<_, i64>(0)?,r.get::<_, String>(1)?,r.get::<_, String>(2)?,r.get::<_, String>(3)?,r.get::<_, Option<String>>(4)?,r.get::<_, Option<String>>(5)?))
            })?.collect::<rusqlite::Result<Vec<_>>>()?;
            drop(query);
            tx.commit()?;
            rows
        };
        let mut documents = Vec::with_capacity(rows.len());
        let mut missing = Vec::new();
        for (id, title, path, expected, saved, spans) in rows {
            if cancel.is_cancelled() { bail!("已停止") }
            let terms = if let Some(saved) = saved {
                serde_json::from_str(&saved)?
            } else {
                // Upgrade an existing index once; new and changed files save this during indexing.
                // A file that is unreadable or changed since indexing is left out of the statistics
                // instead of failing the query; the next index update restores it.
                let Some(source) = read_indexed_source(&path, &expected) else { continue };
                let mut terms = crate::sag2_v10::vocabulary(&text::indexable_text(&source, Path::new(&path)));
                let passages: Vec<Vec<SourceSpan>> = serde_json::from_str(&spans.unwrap())?;
                for spans in passages {
                    terms.extend(crate::sag2_v10::vocabulary(&text::source_content(&source, &spans)));
                }
                missing.push((id, serde_json::to_string(&terms)?));
                terms
            };
            documents.push((title, terms));
        }
        if cancel.is_cancelled() { bail!("已停止") }
        let corpus = Arc::new(crate::sag2_v10::Corpus::from_vocabulary(documents)?);
        {
            let mut db = self.connection();
            let tx = db.transaction()?;
            let current: i64 = tx.query_row("SELECT version FROM metadata WHERE id=1", [], |r| r.get(0))?;
            if current != version { bail!("索引已更新，请重新查询") }
            for (id, terms) in missing {
                tx.execute("INSERT INTO retrieval_vocabulary(document_id,terms) VALUES(?,?) ON CONFLICT(document_id) DO UPDATE SET terms=excluded.terms", params![id, terms])?;
            }
            tx.commit()?;
        }
        Ok(corpus)
    }

    pub fn retrieval_corpus(&self, scope: &[String], references: &[String]) -> Result<Vec<(String, String)>> {
        self.retrieval_corpus_in_scope(SearchScope::Paths(scope), references)
    }
    pub(crate) fn retrieval_corpus_in_scope(&self, scope: SearchScope<'_>, references: &[String]) -> Result<Vec<(String, String)>> {
        let rows: Vec<(String, String, String, String)> = {
            let mut db = self.connection();
            let tx = db.transaction()?;
            let version = tx.query_row("SELECT version FROM metadata WHERE id=1", [], |r| r.get(0))?;
            let documents = self.scope_document_ids(&tx, version, scope, references)?;
            let mut query = tx.prepare("SELECT d.name,d.path,d.hash,(SELECT json_group_array(json(c.spans)) FROM chunks c WHERE c.document_id=d.id) FROM documents d WHERE EXISTS(SELECT 1 FROM chunks c WHERE c.document_id=d.id) AND (?1 IS NULL OR d.id IN (SELECT value FROM json_each(?1))) ORDER BY d.id")?;
            let values = query.query_map([documents.as_deref()], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
            drop(query);
            tx.commit()?;
            values
        };
        rows.into_iter().filter_map(|(title,path,expected,spans)| {
            let source = read_indexed_source(&path, &expected)?;
            Some((|| -> Result<(String, String)> {
            let passages: Vec<Vec<SourceSpan>> = serde_json::from_str(&spans)?;
            let mut vocabulary = text::indexable_text(&source, Path::new(&path)).into_owned();
            // Count each document once, including the exact words in its indexed passages.
            // Partial source words can differ from whole-document words in saved indexes.
            for spans in passages {
                vocabulary.push('\n');
                vocabulary.push_str(&text::source_content(&source, &spans));
            }
            Ok((title, vocabulary))
            })())
        }).collect()
    }

    pub fn frequencies(&self, terms: &[String]) -> Result<HashMap<String, usize>> {
        let workers = terms.len().min(self.runtime_settings().query_workers);
        let batches = thread::scope(|threads| {
            let handles: Vec<_> = (0..workers).map(|worker| threads.spawn(move || -> Result<Vec<(String, usize)>> {
                let mut slot = self.query_reader(worker)?;
                let connection = slot.as_mut().expect("query reader initialized");
                let transaction = connection.transaction()?;
                let version: i64 = transaction.query_row("SELECT version FROM metadata WHERE id=1", [], |row| row.get(0))?;
                let mut results = vec![];
                for term in terms.iter().skip(worker).step_by(workers) {
                    let cached = {
                        let mut cache = self.query_cache.lock().expect("query cache mutex poisoned");
                        if cache.refresh(version) { cache.frequencies.get(term).copied() } else { None }
                    };
                    let count = match cached {
                        Some(count) => count,
                        None => {
                            let count = transaction.query_row("SELECT COUNT(*) FROM chunk_fts WHERE chunk_fts MATCH ?", [format!("body : {}", text::quote(term))], |row| row.get::<_, i64>(0))? as usize;
                            let mut cache = self.query_cache.lock().expect("query cache mutex poisoned");
                            if cache.version == Some(version) { cache.frequencies.insert(term.clone(), count); }
                            count
                        }
                    };
                    results.push((term.clone(), count));
                }
                transaction.commit()?;
                Ok(results)
            })).collect();
            handles.into_iter().map(|handle| handle.join().expect("frequency worker panicked")).collect::<Result<Vec<_>>>()
        })?;
        Ok(batches.into_iter().flatten().collect())
    }
    pub fn frequency(&self, term: &str) -> Result<usize> {
        Ok(self.frequencies(&[term.to_owned()])?[term])
    }
    pub fn chunk_count(&self) -> Result<usize> {
        Ok(self
            .connection()
            .query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get::<_, i64>(0))?
            as usize)
    }
    /// Adds the pictures that belong to a retrieved passage.
    ///
    /// A converted document lists the pictures that sit inside the cited lines;
    /// Markdown and HTML name their own local images. Only files inside an
    /// authorized folder are kept, so every path can be loaded by the app later.
    pub fn attach_figures(&self, candidate: &mut Candidate) {
        let path = Path::new(&candidate.path);
        let ranges = Self::figure_ranges(candidate);
        let converted = crate::docling::in_output(path)
            || self.conversion_source(path).ok().flatten().is_some();
        let found = if converted {
            let mut figures = crate::figures::manifest_figures(path, &ranges).unwrap_or_default();
            if figures.len() < crate::figures::MAX_PER_CANDIDATE {
                let mut seen_ids: HashSet<String> =
                    figures.iter().map(|figure| figure.id.clone()).collect();
                let from_source = crate::figures::source_figures(path, &ranges, true);
                let extra = if from_source.is_empty()
                    && figures.is_empty()
                    && !crate::figures::has_manifest(path)
                {
                    crate::figures::content_figures(path, &candidate.content)
                } else {
                    from_source
                };
                for figure in extra {
                    if figures.len() >= crate::figures::MAX_PER_CANDIDATE {
                        break;
                    }
                    if seen_ids.insert(figure.id.clone()) {
                        figures.push(figure);
                    }
                }
            }
            figures
        } else if text::is_markdown(path)
            || path.extension().is_some_and(|extension| {
                extension.eq_ignore_ascii_case("html") || extension.eq_ignore_ascii_case("htm")
            })
        {
            let from_source = crate::figures::source_figures(path, &ranges, false);
            if from_source.is_empty() {
                crate::figures::content_figures(path, &candidate.content)
            } else {
                from_source
            }
        } else {
            vec![]
        };
        candidate.figures = found
            .into_iter()
            .filter(|figure| {
                let path = Path::new(&figure.path);
                self.authorize(path).is_ok() || self.authorize_image(path).is_ok()
            })
            .collect();
    }
    fn figure_ranges(candidate: &Candidate) -> Vec<(usize, usize)> {
        if candidate.source_ranges.is_empty() {
            return if candidate.start_line > 0 && candidate.end_line >= candidate.start_line {
                vec![(candidate.start_line, candidate.end_line)]
            } else {
                vec![]
            };
        }
        // Bridge small internal gaps (such as 1-2 blank-line-padded image lines omitted by
        // the chunker between adjacent lines of one passage) without spanning across distant
        // spans like a table header and a far-away row.
        let mut sorted = candidate.source_ranges.clone();
        sorted.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(sorted.len());
        for (start, end) in sorted {
            if let Some(last) = merged.last_mut() {
                if start <= last.1.saturating_add(6) {
                    last.1 = last.1.max(end);
                    continue;
                }
            }
            merged.push((start, end));
        }
        merged
    }
    pub fn conversation(&self, id: &str) -> Result<Conversation> {
        let (title, messages, updated): (String, String, i64) = self.connection().query_row(
            "SELECT title,messages,updated FROM conversations WHERE id=? AND deleted=0",
            [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).optional()?.context("对话不存在")?;
        Ok(Conversation {
            id: id.to_owned(), title, updated, deleted: false,
            messages: serde_json::from_str(&messages)?,
        })
    }

    pub fn conversation_page(
        &self, help: bool, offset: usize, limit: Option<usize>, query: Option<&str>,
    ) -> Result<Vec<ConversationSummary>> {
        // All turns in a conversation have the same scope. The covering index
        // lets ordinary pages skip the messages column entirely.
        let reader = self.query_reader(0)?;
        let db = reader.as_ref().unwrap();
        let terms: Vec<_> = query.unwrap_or_default().split_whitespace().map(str::to_lowercase).collect();
        let scope = "FROM conversations WHERE deleted=0 AND coalesce(json_extract(messages,'$[0].help'),0)=? ORDER BY updated DESC,id";
        let mut out = Vec::new();
        if terms.is_empty() {
            let mut stmt = db.prepare(&format!("SELECT id,title,updated {scope} LIMIT ? OFFSET ?"))?;
            let mut rows = stmt.query(params![help, limit.map(i64::try_from).transpose()?.unwrap_or(-1), offset])?;
            while let Some(row) = rows.next()? {
                out.push(ConversationSummary {
                    id: row.get(0)?, title: row.get(1)?, updated: row.get(2)?, snippet: None,
                });
            }
            return Ok(out);
        }

        #[derive(serde::Deserialize)]
        struct Turn { question: String, answer: String }
        let mut stmt = db.prepare(&format!("SELECT id,title,updated,messages {scope}"))?;
        let mut rows = stmt.query([help])?;
        let mut skipped = 0;
        while let Some(row) = rows.next()? {
            let title: String = row.get(1)?;
            let turns: Vec<Turn> = serde_json::from_str(row.get_ref(3)?.as_str()?)?;
            let content = turns.into_iter().flat_map(|m| [m.question, m.answer]).collect::<Vec<_>>().join("\n");
            let text = format!("{title}\n{content}").to_lowercase();
            if !terms.iter().all(|term| text.contains(term)) { continue }
            if skipped < offset { skipped += 1; continue }
            let lower = content.to_lowercase();
            let start = lower.find(&terms[0]).map_or(0, |i| lower[..i].chars().count().saturating_sub(32));
            let mut chars = content.chars().skip(start);
            let mut snippet: String = chars.by_ref().take(140).collect();
            if start > 0 { snippet.insert(0, '…'); }
            if chars.next().is_some() { snippet.push('…'); }
            out.push(ConversationSummary {
                id: row.get(0)?, title, updated: row.get(2)?, snippet: Some(snippet),
            });
            if Some(out.len()) == limit { break }
        }
        Ok(out)
    }

    pub fn set_conversations_deleted(&self, ids: &[String], deleted: bool) -> Result<()> {
        let mut db = self.connection();
        let tx = db.transaction()?;
        {
            let mut stmt = tx.prepare("UPDATE conversations SET deleted=? WHERE id=?")?;
            for id in ids { stmt.execute(params![deleted, id])?; }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn conversations(&self) -> Result<Vec<Conversation>> {
        let c = self.connection();
        let mut q=c.prepare("SELECT id,title,messages,updated,deleted FROM conversations WHERE deleted=0 ORDER BY updated DESC")?;
        let mut rows = q.query([])?;
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            out.push(Conversation {
                id: r.get(0)?,
                title: r.get(1)?,
                messages: serde_json::from_str(&r.get::<_, String>(2)?)?,
                updated: r.get(3)?,
                deleted: r.get(4)?,
            });
        }
        Ok(out)
    }
    pub fn put_conversation(&self, c: &Conversation) -> Result<()> {
        self.connection().execute("INSERT INTO conversations VALUES(?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET messages=excluded.messages,updated=excluded.updated",params![c.id,c.title,serde_json::to_string(&c.messages)?,c.updated,c.deleted])?;
        Ok(())
    }
    pub fn clear_conversations(&self) -> Result<()> {
        let connection = self.connection();
        connection.execute_batch("PRAGMA secure_delete=ON; DELETE FROM conversations;")?;
        sag_protocol::photo::clear_attachments(self.docling.data_directory())?;
        self.clear_tool_results()?;
        let busy: i64 = connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
        if busy != 0 {
            bail!("对话已删除，但数据库日志仍在使用，请稍后再次清空以完成清理")
        }
        Ok(())
    }
    pub fn clear_tool_results(&self) -> Result<()> {
        let directory = self.docling.data_directory().join("tool-results");
        if directory.exists() {
            fs::remove_dir_all(&directory)?;
        }
        Ok(())
    }
    pub fn cleanup_tool_results(&self, max_age: std::time::Duration) -> Result<()> {
        let directory = self.docling.data_directory().join("tool-results");
        if !directory.is_dir() {
            return Ok(());
        }
        let now = std::time::SystemTime::now();
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let path = entry.path();
            let expired = entry
                .metadata()
                .ok()
                .and_then(|metadata| metadata.modified().ok())
                .and_then(|modified| now.duration_since(modified).ok())
                .is_some_and(|age| age > max_age);
            if !expired {
                continue;
            }
            if path.is_dir() {
                let _ = fs::remove_dir_all(&path);
            } else {
                let _ = fs::remove_file(&path);
            }
        }
        Ok(())
    }
    pub fn edit_conversation(
        &self,
        id: &str,
        title: Option<&str>,
        deleted: Option<bool>,
    ) -> Result<()> {
        let c = self.connection();
        if let Some(t) = title {
            if t.trim().is_empty() {
                bail!("名称不能为空")
            };
            c.execute(
                "UPDATE conversations SET title=? WHERE id=?",
                params![t.trim(), id],
            )?;
        }
        if let Some(d) = deleted {
            c.execute(
                "UPDATE conversations SET deleted=? WHERE id=?",
                params![d, id],
            )?;
        }
        Ok(())
    }
    pub fn replace_messages(&self, id: &str, mut messages: Vec<Message>) -> Result<Conversation> {
        let mut conversation = self.conversation(id)?;
        // Summaries refer to absolute positions and content in the previous
        // transcript. Deleting, editing, reordering or restoring messages makes
        // those references unsafe; rebuild from the retained raw messages.
        for message in &mut messages {
            if let Some(context) = &mut message.context {
                context.summary = None;
            }
        }
        conversation.messages = messages;
        conversation.updated = now();
        self.put_conversation(&conversation)?;
        Ok(conversation)
    }
    pub fn put_draft(&self, draft: &Draft) -> Result<()> {
        self.connection().execute(
            "INSERT INTO drafts VALUES(?,?) ON CONFLICT(path) DO UPDATE SET value=excluded.value",
            params![draft.path, serde_json::to_string(draft)?],
        )?;
        Ok(())
    }
    pub fn drafts(&self) -> Result<Vec<Draft>> {
        let c = self.connection();
        let mut q = c.prepare("SELECT value FROM drafts")?;
        let values = q
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        values
            .into_iter()
            .map(|s| Ok(serde_json::from_str(&s)?))
            .collect()
    }
    pub fn delete_draft(&self, path: &str) -> Result<()> {
        self.connection()
            .execute("DELETE FROM drafts WHERE path=?", [path])?;
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Removal {
    Exclude,
    Delete,
    Clear,
}

#[cfg(test)]
mod tests {
    #[test]
    fn move_entries_preserves_index_exclusions_and_task_paths() {
        let (dir, store, root) = setup();
        let data = dir.path().join("app");
        let dest = root.with_file_name("archive");
        fs::create_dir(&dest).unwrap();
        store.add_root(&dest).unwrap();
        let file = root.join("report.md");
        let folder = root.join("assets");
        fs::create_dir(&folder).unwrap();
        fs::write(&file, "text").unwrap();
        fs::write(folder.join("a.md"), "a").unwrap();
        fs::write(folder.join("private.md"), "private").unwrap();
        store.remove_path(&folder.join("private.md")).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let before = store.files().unwrap();
        let task = serde_json::json!({"sources":[folder],"output":root});
        store.connection().execute("INSERT INTO scheduled_tasks(id,config) VALUES('t',?)", [task.to_string()]).unwrap();
        let paths = [file.clone(), folder.clone()];
        assert!(store.move_entries(&paths, &folder, &data).is_err());
        assert!(store.move_entries(&paths, &data, &data).is_err());
        fs::write(dest.join("assets"), "existing").unwrap();
        assert!(store.move_entries(&paths, &dest, &data).is_err());
        assert!(file.exists() && folder.exists());
        assert_eq!(fs::read_to_string(dest.join("assets")).unwrap(), "existing");
        fs::remove_file(dest.join("assets")).unwrap();
        let (owner, moved) = store.move_entries(&paths, &dest, &data).unwrap();
        assert_eq!(Path::new(&owner), dest);
        assert_eq!(moved, vec![dest.join("report.md"),dest.join("assets")]);
        assert!(!file.exists() && !folder.exists());
        assert_eq!(fs::read_to_string(dest.join("assets/a.md")).unwrap(), "a");
        assert!(store.is_excluded(&dest.join("assets/private.md")).unwrap());
        let after = store.files().unwrap();
        assert_eq!(after.len(), 2);
        for item in before {
            let updated = after.iter().find(|f| f.id == item.id).unwrap();
            assert_eq!(Path::new(&updated.path), dest.join(Path::new(&item.path).strip_prefix(&root).unwrap()));
        }
        let task: String = store.connection().query_row("SELECT config FROM scheduled_tasks WHERE id='t'", [], |r|r.get(0)).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&task).unwrap()["sources"][0], dest.join("assets").to_str().unwrap());
        store.move_entries(&[dest.join("report.md")], &dest.join("assets"), &data).unwrap();
        assert!(dest.join("assets/report.md").exists());
    }

    #[test]
    fn rename_file_keeps_index_and_rejects_overwrites() {
        let (dir, store, root) = setup();
        let file = root.join("old.md");
        fs::write(&file, "example").unwrap();
        fs::write(root.join("taken.md"), "other").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let id = store.files().unwrap().into_iter().find(|f| f.name == "old.md").unwrap().id;
        for bad in ["../outside", "taken.md", ""] {
            assert!(store.rename_entry(&file, bad, dir.path(), true).is_err());
        }
        let (target, watch) = store.rename_entry(&file, "report.md", dir.path(), true).unwrap();
        assert!(!file.exists());
        assert_eq!(fs::read_to_string(&target).unwrap(), "example");
        store.update_paths(&watch, &[PathBuf::from(&target)], |_| {}).unwrap();
        let record = store.files().unwrap().into_iter().find(|f| f.id == id).unwrap();
        assert_eq!((record.name.as_str(), record.path), ("report.md", target));
        let entry = store.entries(&root, false).unwrap().into_iter().find(|e| e.name == "report.md").unwrap();
        assert_eq!(entry.size, Some(7));
        assert!(entry.modified_ms.is_some());
    }
    #[test]
    fn rename_folder_keeps_index_and_scheduled_paths() {
        let (dir, store, root) = setup();
        let child = root.join("项目");
        let sibling = root.join("项目二");
        for folder in [&child, &sibling] {
            fs::create_dir(folder).unwrap();
            fs::write(folder.join("a.md"), "example").unwrap();
        }
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let file = store.files().unwrap().into_iter().find(|f| Path::new(&f.path).starts_with(&child)).unwrap();
        let task = serde_json::json!({"sources":[child, sibling], "output":root});
        store.connection().execute("INSERT INTO scheduled_tasks(id,config) VALUES('t',?)", [task.to_string()]).unwrap();
        store.connection().execute("INSERT INTO scheduled_inputs VALUES('t',?,'hash')", [&file.path]).unwrap();
        store.connection().execute("INSERT INTO scheduled_results(path,task,title,created,excerpt) VALUES(?,'t','title',1,'')", [&file.path]).unwrap();
        for bad in ["../outside", "项目二", "", "."] {
            assert!(store.rename_entry(&child, bad, dir.path(), false).is_err());
            assert!(child.join("a.md").is_file());
        }
        let (target, watch) = store.rename_entry(&child, "archive", dir.path(), false).unwrap();
        assert_eq!(watch, path_text(&root).unwrap());
        store.update_paths(&watch, &[PathBuf::from(target)], |_| {}).unwrap();
        assert!(store.has_candidate_match("title:archive", &[], &[], &[]).unwrap());
        let (target, watch) = store.rename_entry(&root, "library", dir.path(), false).unwrap();
        assert_eq!(target, watch);
        let renamed = PathBuf::from(target);
        let new_file = renamed.join("archive/a.md");
        assert_eq!(store.roots().unwrap()[0].name, "library");
        assert!(new_file.is_file() && !root.exists());
        assert_eq!(store.files().unwrap().iter().find(|f| f.id == file.id).unwrap().path, path_text(&new_file).unwrap());
        assert!(store.authorize(&new_file).is_ok());
        let db = store.connection();
        let config: String = db.query_row("SELECT config FROM scheduled_tasks", [], |r| r.get(0)).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&config).unwrap(),
            serde_json::json!({"sources":[renamed.join("archive"),renamed.join("项目二")],"output":renamed}));
        for table in ["scheduled_inputs", "scheduled_results"] {
            let path: String = db.query_row(&format!("SELECT path FROM {table}"), [], |r| r.get(0)).unwrap();
            assert_eq!(path, path_text(&new_file).unwrap());
        }
    }

    #[test]
    fn trash_file_and_folder_exclusions_are_cleared_only_after_a_successful_move() {
        let (dir, store, root) = setup();
        let path = root.join("report.md");
        fs::write(&path, "# Report").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        store.remove_path(&path).unwrap();
        assert!(store.authorize(&path).is_err());
        assert_eq!(store.authorize_path(&path, true).unwrap(), path);
        let result = store.remove_path_with(&path, Removal::Delete, || bail!("Trash unavailable"));
        assert_eq!(result.unwrap_err().to_string(), "Trash unavailable");
        assert!(path.is_file() && store.is_excluded(&path).unwrap());

        let moved = dir.path().join("moved.md");
        store.remove_path_with(&path, Removal::Delete, || Ok(fs::rename(&path, &moved)?)).unwrap();
        assert!(store.excluded_directories().unwrap().is_empty());
        fs::write(&path, "# New report").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.files().unwrap().len(), 1);
        assert!(store.authorize_path(&moved, true).is_err());

        let folder = root.join("excluded");
        fs::create_dir(&folder).unwrap();
        let child = folder.join("private.md");
        fs::write(&child, "private").unwrap();
        store.remove_path(&folder).unwrap();
        assert!(store.authorize_path(&child, true).is_err());
        assert!(store.authorize(&folder).is_err());
        assert_eq!(store.authorize_path(&folder, true).unwrap(), folder);
        let nested = folder.join("nested");
        fs::create_dir(&nested).unwrap();
        assert!(store.authorize_path(&nested, true).is_err());
        assert!(store.remove_path_with(&folder, Removal::Delete, || bail!("Trash unavailable")).is_err());
        assert!(child.is_file() && store.is_excluded(&folder).unwrap());
        let moved = dir.path().join("moved-folder");
        store.remove_path_with(&folder, Removal::Delete, || Ok(fs::rename(&folder, &moved)?)).unwrap();
        assert!(moved.join("private.md").is_file());
        assert!(!store.is_excluded(&folder).unwrap());
    }

    #[test]
    fn trash_folder_keeps_index_on_move_failure_and_removes_it_on_success() {
        for is_root in [true, false] {
            let (dir, store, root) = setup();
            let folder = if is_root { root.clone() } else { root.join("nested") };
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("original.md"), "# Original\n\nStill on disk.").unwrap();
            store.scan(root.to_str().unwrap(), |_| {}).unwrap();
            assert_eq!(store.files().unwrap().len(), 1);

            let result = store.remove_path_with(&folder, Removal::Delete, || bail!("Trash unavailable"));
            assert_eq!(result.unwrap_err().to_string(), "Trash unavailable");
            assert_eq!(store.files().unwrap().len(), 1);
            assert!(store.authorize(&folder).is_ok());
            assert!(folder.join("original.md").is_file());

            let moved = dir.path().join("moved");
            store.remove_path_with(&folder, Removal::Delete, || Ok(fs::rename(&folder, &moved)?)).unwrap();
            assert!(!folder.exists());
            assert!(moved.join("original.md").is_file());
            assert!(store.files().unwrap().is_empty());
            assert_eq!(store.roots().unwrap().is_empty(), is_root);
        }
    }

    #[test]
    fn removing_a_root_wakes_paused_scan_and_update_entries() {
        for update in [false,true] {
            let dir=tempfile::tempdir().unwrap();let folder=dir.path().join("library");std::fs::create_dir(&folder).unwrap();
            let store=std::sync::Arc::new(super::Store::open(&dir.path().join("index.sqlite")).unwrap());let root=store.add_root(&folder).unwrap();
            store.indexing.set_paused(true);
            let worker=store.clone();let worker_root=root.clone();let (tx,rx)=std::sync::mpsc::channel();
            let thread=std::thread::spawn(move||{let result=if update {worker.update_paths(&worker_root,&[],|_|{})}else{worker.scan(&worker_root,|_|{})};tx.send(result.is_err()).unwrap();});
            let deadline=std::time::Instant::now()+std::time::Duration::from_secs(2);
            while store.indexing.status().tasks.is_empty() && std::time::Instant::now()<deadline {std::thread::sleep(std::time::Duration::from_millis(5));}
            let started=!store.indexing.status().tasks.is_empty();
            store.remove_root(&root).unwrap();
            let cancelled=rx.recv_timeout(std::time::Duration::from_secs(1));
            // Always release and join the worker, including when this regression fails.
            store.indexing.set_paused(false);thread.join().unwrap();
            assert!(started,"indexing did not reach its paused entry");
            assert_eq!(cancelled,Ok(true),"removed root stayed blocked at the paused entry (update={update})");
            assert!(store.indexing.status().tasks.is_empty());assert!(folder.is_dir());
        }
    }

    #[test]
    fn removed_root_cancels_file_preparation_while_other_roots_remain_available() {
        let dir=tempfile::tempdir().unwrap();let folder=dir.path().join("library");std::fs::create_dir(&folder).unwrap();
        let store=super::Store::open(&dir.path().join("index.sqlite")).unwrap();let root=store.add_root(&folder).unwrap();
        let path=folder.join("a.md");std::fs::write(&path,"# Text\nContent").unwrap();
        store.indexing.begin(&root);store.remove_root(&root).unwrap();
        // Exercise the preparation checkpoints independently of budget admission.
        let runtime=store.runtime_settings();let reserved=preparation_reservation_with_runtime(&path,&runtime);
        assert!(store.prepare_file_at_with_runtime(&root,&path,&path,512,true,reserved,&runtime).is_err());
        assert!(store.prepare_file_with_runtime(&root,&path,512,true,&runtime).is_err());
        assert!(!store.indexing.cancelled("other"));assert!(store.indexing.checkpoint_root("other").is_ok());
        store.indexing.finish(&root);
    }

    #[test]
    fn removing_root_cancels_only_its_active_indexing_task() {
        let dir=tempfile::tempdir().unwrap();let folder=dir.path().join("library");std::fs::create_dir(&folder).unwrap();
        let store=super::Store::open(&dir.path().join("index.sqlite")).unwrap();let root=store.add_root(&folder).unwrap();
        store.indexing.begin(&root);store.remove_root(&root).unwrap();assert!(store.indexing.cancelled(&root));assert!(store.roots().unwrap().is_empty());assert!(folder.is_dir());
        store.indexing.finish(&root);
    }

    use super::*;
    #[test]
    fn runtime_snapshot_survives_settings_change_between_watcher_files() {
        let (_dir, store, root) = setup();
        let first = root.join("first.txt");
        let second = root.join("second.txt");
        let contents = format!("snapshotmarker\n{}", "valid text contents.\n".repeat(55000));
        assert!(contents.len() > 1024 * 1024);
        fs::write(&first, &contents).unwrap();
        fs::write(&second, &contents).unwrap();
        let mut settings = store.settings().unwrap();
        settings.runtime.max_text_input_mib = 2;
        settings.runtime.conversion_output_mib = 2;
        store.save_settings(&settings).unwrap();
        store.update_paths(root.to_str().unwrap(), &[first, second.clone()], |progress| {
            if progress.count == 1 {
                let mut lower = store.settings().unwrap();
                lower.runtime.max_text_input_mib = 1;
                lower.runtime.conversion_output_mib = 1;
                store.save_settings(&lower).unwrap();
            }
        }).unwrap();
        let issues: usize = store.connection().query_row("SELECT count(*) FROM index_issues", [], |row| row.get(0)).unwrap();
        assert_eq!(issues, 0, "remaining files must retain the task's startup limits");
        assert_eq!(store.files().unwrap().len(), 2);
        store.update_paths(root.to_str().unwrap(), &[second], |_| {}).unwrap();
        let issues: usize = store.connection().query_row("SELECT count(*) FROM index_issues", [], |row| row.get(0)).unwrap();
        assert_eq!(issues, 1, "the next task must use the newly saved lower limit");
    }

    #[cfg(unix)]
    #[test]
    fn runtime_snapshot_survives_settings_change_before_cached_conversion_acceptance() {
        let (_dir, store, root) = converted_text_fixture();
        let source = root.join("cached.eml");
        fs::write(&source, format!("snapshotmarker\n{}", "valid text contents.\n".repeat(55000))).unwrap();
        let mut settings = store.settings().unwrap();
        settings.runtime.max_text_input_mib = 2;
        settings.runtime.conversion_output_mib = 2;
        store.save_settings(&settings).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let output = crate::docling::output_path(&root, &source).unwrap();
        store.remove_indexed(&path_text(&output).unwrap()).unwrap();
        let changed = std::cell::Cell::new(false);
        let accepted_during_conversion = std::cell::Cell::new(false);
        store.scan(root.to_str().unwrap(), |progress| {
            if progress.count == 1 && store.indexing.task(root.to_str().unwrap()).stage == "converting" {
                accepted_during_conversion.set(store.files().unwrap().len() == 1);
            }
            if progress.count == 0 && store.indexing.task(root.to_str().unwrap()).stage == "converting" && !changed.replace(true) {
                let mut lower = store.settings().unwrap();
                lower.runtime.max_text_input_mib = 1;
                lower.runtime.conversion_output_mib = 1;
                store.save_settings(&lower).unwrap();
            }
        }).unwrap();
        assert!(changed.get());
        assert!(accepted_during_conversion.get(), "cached output must be searchable before the conversion phase finishes");
        let issues: usize = store.connection().query_row("SELECT count(*) FROM index_issues", [], |row| row.get(0)).unwrap();
        assert_eq!(issues, 0, "cache acceptance must retain the task's startup limits");
        assert_eq!(store.files().unwrap().len(), 1);
    }

    #[test]
    fn configured_query_workers_open_readers_lazily() {
        let (_dir, store, _notes) = setup();
        assert!(store.query_readers.iter().all(|reader| reader.lock().unwrap().is_none()));
        let mut settings = store.settings().unwrap();
        settings.runtime.query_workers = 1;
        store.save_settings(&settings).unwrap();
        store.frequencies(&["alpha".into(), "beta".into()]).unwrap();
        assert_eq!(store.query_readers.iter().filter(|reader| reader.lock().unwrap().is_some()).count(), 1);
        assert_eq!(store.runtime_settings().query_workers, 1);
    }

    pub(super) fn setup() -> (tempfile::TempDir, Store, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let notes = dir.path().join("notes");
        fs::create_dir(&notes).unwrap();
        let db = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        let mut settings = db.settings().unwrap();
        settings.conversion_storage = ConversionStorage::Library;
        db.save_settings(&settings).unwrap();
        db.add_root(&notes).unwrap();
        let notes = notes.canonicalize().unwrap();
        (dir, db, notes)
    }
    #[test]
    fn folder_times_include_unindexed_descendants_and_invalidate_only_changed_branches() {
        let (_dir, store, root) = setup();
        let deep = root.join("a/nested");
        let other = root.join("b");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir(&other).unwrap();
        let write = |path: &Path, seconds| {
            fs::File::create(path).unwrap()
                .set_times(fs::FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(seconds)))
                .unwrap();
        };
        let times = |hidden| {
            let mut rows = store.entries(&root, hidden).unwrap();
            store.fill_folder_times(&mut rows, hidden).unwrap();
            rows.into_iter().map(|row| row.modified_ms).collect::<Vec<_>>()
        };
        let change = |path: &Path| store.invalidate_folder_times(&Ok(
            notify::Event::new(notify::EventKind::Any).add_path(path.to_owned())
        ));
        let file = deep.join("cover.png");
        let sibling = other.join("doc.md");
        write(&root.join("a/old.md"), 10);
        write(&deep.join(".hidden"), 90);
        write(&file, 30);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&deep, other.join("link")).unwrap();
        assert_eq!(times(false), [Some(30000), None]);
        write(&file, 40);
        write(&sibling, 50);
        assert_eq!(times(false), [Some(30000), None]); // hits, including the empty folder
        change(&file);
        assert_eq!(times(false), [Some(40000), None]);
        change(&sibling);
        assert_eq!(times(false), [Some(40000), Some(50000)]);
        fs::remove_file(&file).unwrap();
        change(&file);
        assert_eq!(times(false), [Some(10000), Some(50000)]);
        assert_eq!(times(true), [Some(90000), Some(50000)]);
        store.remove_path(&deep).unwrap();
        assert_eq!(times(true), [Some(10000), Some(50000)]);
    }

    #[test]
    fn folder_properties_count_nested_files_and_empty_folders_without_following_links() {
        let (dir, store, root) = setup();
        let nested = root.join("photos/empty");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("photos/photo.png"), [0; 12]).unwrap();
        fs::write(root.join("notes.md"), "123").unwrap();
        fs::write(root.join("file.bin"), [0; 5]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.path(), root.join("link")).unwrap();
        assert_eq!(store.folder_properties(&root, || false).unwrap(), (20, 3, 2));
        assert_eq!(store.folder_properties(&nested, || false).unwrap(), (0, 0, 0));
        assert!(store.folder_properties(dir.path(), || false).is_err());
        assert!(store.folder_properties(&root.join("file.bin"), || false).is_err());
        store.remove_path(&root.join("photos")).unwrap();
        assert_eq!(store.folder_properties(&root, || false).unwrap(), (8, 2, 0));
        assert!(store.folder_properties(&nested, || false).is_err());
        assert_eq!(store.folder_properties(&root, || true).unwrap_err().to_string(), "已停止");
    }

    #[test]
    fn directory_entries_include_unindexed_file_times_in_name_order() {
        let (_dir, store, root) = setup();
        for (name, seconds) in [("a.md", 1_700_000_000), ("b.png", 1_700_000_060)] {
            fs::File::create(root.join(name)).unwrap()
                .set_times(fs::FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(seconds)))
                .unwrap();
        }
        let entries = store.entries(&root, false).unwrap();
        assert_eq!(entries[0].name, "a.md");
        assert_eq!(entries[0].modified_ms, Some(1_700_000_000_000));
        assert_eq!(entries[1].modified_ms, Some(1_700_000_060_000));
    }

    #[test]
    fn quick_search_opens_the_indexed_reply_from_the_same_chat_turn() {
        let (_dir, store, root) = setup();
        let chat = root.join("moved-transcript.md");
        let transcript = concat!(
            "# Conversation\n\nCodex · search-suite\n\n",
            "## User · 2026-01-01T00:00:00Z\n\nFind quartzmarker.\n\n",
            "## Assistant · 2026-01-01T00:00:01Z\n\nProgress message.\n\n",
            "## Tool · 2026-01-01T00:00:02Z\n\nTool output.\n\n",
            "## Assistant · 2026-01-01T00:00:03Z\n\nThe approved answer is in the archive.\n\n",
            "## User · 2026-01-01T00:00:04Z\n\nQuestion with noanswerneedle.\n\n",
            "## User · 2026-01-01T00:00:05Z\n\nAnother question.\n\n",
            "## Assistant · 2026-01-01T00:00:06Z\n\nUnrelated answer.\n"
        );
        fs::write(&chat, transcript).unwrap();
        let notes = root.join("ordinary-notes.md");
        fs::write(&notes, transcript.replace("Codex · search-suite", "Notes")).unwrap();
        let normal = root.join("manual.md");
        fs::write(&normal, "# Normal result\n\nquartzmarker in ordinary notes.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let count_before = store.chunk_count().unwrap();

        let hits = store.search_files("quartzmarker", &[], 10).unwrap();
        let reply = hits.iter().find(|hit| Path::new(&hit.path) == chat).unwrap();
        assert_eq!(reply.content.trim(), "The approved answer is in the archive.");
        assert_eq!(text::source_content(transcript, &reply.source_spans).trim(), reply.content.trim());
        assert!(hits.iter().find(|hit| Path::new(&hit.path) == notes).unwrap().content.contains("quartzmarker"));
        assert!(hits.iter().any(|hit| Path::new(&hit.path) == normal));

        let unanswered = store.search_files("noanswerneedle", &[path_text(&chat).unwrap()], 10).unwrap();
        assert_eq!(unanswered[0].content.trim(), "Question with noanswerneedle.");
        assert_eq!(store.chunk_count().unwrap(), count_before);
    }

    #[test]
    fn search_exclude_paths_filter_before_candidate_limit() {
        let (_dir, store, root) = setup();
        fs::create_dir(root.join("archive")).unwrap();
        fs::write(root.join("keep.md"), "needle retained").unwrap();
        fs::write(root.join("archive/old.md"), "needle needle needle excluded").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let scopes = vec![path_text(&root).unwrap()];
        for pattern in ["archive/**", "archive/"] {
            let allowed = store.search_scopes_excluding(&root, &scopes, &[pattern.into()]).unwrap();
            assert_eq!(allowed, vec![path_text(&root.join("keep.md")).unwrap()]);
            let candidates = store.candidate_query(&text::match_query("needle"), None, &allowed, &[], &[], 1).unwrap();
            assert_eq!(candidates.len(), 1);
            assert!(candidates[0].content.contains("retained"));
        }
        assert!(store.search_scopes_excluding(&root, &scopes, &["**".into()]).unwrap().is_empty());
        assert!(store.search_scopes_excluding(&root, &scopes, &["[".into()]).is_err());
    }

    #[test]
    fn search_exclusions_preserve_converted_file_and_directory_scopes() {
        let (_dir, store, root) = setup();
        let source = root.join("nested/report.csv");
        let output = crate::docling::output_path(&root, &source).unwrap();
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        fs::write(&source, "name,value\nretained,1\n").unwrap();
        fs::write(&output, "needle converted evidence").unwrap();
        let prepared = store.prepare_file(root.to_str().unwrap(), &output, 512, false).unwrap().unwrap();
        {
            let mut db = store.connection();
            let tx = db.transaction().unwrap();
            Store::write_prepared(&tx, root.to_str().unwrap(), prepared).unwrap();
            tx.execute("INSERT INTO conversions(source,root,source_hash,output,output_hash) VALUES(?,?,?,?,?)",
                params![path_text(&source).unwrap(), path_text(&root).unwrap(), "fixture", path_text(&output).unwrap(), crate::docling::fingerprint(&output).unwrap()]).unwrap();
            tx.commit().unwrap();
        }
        let output_path = path_text(&output).unwrap();
        for selected in [&source, &output, output.parent().unwrap(), &root.join(".sag-converted")] {
            let scopes = vec![path_text(selected).unwrap()];
            for pattern in ["*.zip", "*.md"] {
                let allowed = store.search_scopes_excluding_each(&scopes, &[pattern.into()]).unwrap();
                assert_eq!(allowed, vec![output_path.clone()], "scope={selected:?}, pattern={pattern}");
                let hits = store.candidate_query(&text::match_query("needle"), None, &allowed, &[], &[], 1).unwrap();
                assert_eq!(hits.len(), 1);
            }
            assert!(store.search_scopes_excluding_each(&scopes, &["*.csv".into()]).unwrap().is_empty());
        }
        let output_root = vec![path_text(&root.join(".sag-converted")).unwrap()];
        assert!(store.search_scopes_excluding_each(&output_root, &["nested/**".into()]).unwrap().is_empty());
    }

    #[test]
    fn search_scope_file_sets_use_bounded_sql_work() {
        let (_dir, store, root) = setup();
        let mut db = store.connection();
        let tx = db.transaction().unwrap();
        let mut selected = vec![];
        for index in 0..1000 {
            let path = path_text(&root.join(format!("file{index:04}.md"))).unwrap();
            tx.execute("INSERT INTO documents(id,root,path,name,hash,mtime) VALUES(?,?,?,?,?,0)",
                params![index + 1, path_text(&root).unwrap(), path, "fixture", "fixture"]).unwrap();
            if index % 2 == 0 { selected.push(path); }
        }
        let reference = path_text(&root.join("original.csv")).unwrap();
        tx.execute("INSERT INTO conversions(source,root,source_hash,output,output_hash) VALUES(?,?,?,?,?)",
            params![reference, path_text(&root).unwrap(), "fixture", path_text(&root.join("file0999.md")).unwrap(), "fixture"]).unwrap();
        let mut query = tx.prepare(SCOPE_DOCUMENT_IDS_SQL).unwrap();
        let ids = query.query_map(params![serde_json::to_string(&selected).unwrap(), serde_json::to_string(&[reference]).unwrap(), "[]", false], |row| row.get::<_, i64>(0)).unwrap()
            .collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(ids, (1..=1000).filter(|id| id % 2 == 1 || *id == 1000).collect::<Vec<_>>());
        // Count SQLite operations rather than elapsed time, so slower CI hosts
        // still catch the per-document scan of the complete selected-file list.
        let steps = query.get_status(rusqlite::StatementStatus::VmStep);
        assert!(steps < 200_000, "selected-file filtering used {steps} SQLite operations");
    }

    #[test]
    fn search_scopes_keep_mixed_files_directories_references_and_empty_corpora() {
        let (_dir, store, root) = setup();
        let directory = root.join("selected");
        fs::create_dir(&directory).unwrap();
        for relative in ["selected/first.md", "selected/second.md", "single.md", "converted.md", "outside.md"] {
            fs::write(root.join(relative), "needle evidence").unwrap();
        }
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let source = path_text(&root.join("original.csv")).unwrap();
        let output = path_text(&root.join("converted.md")).unwrap();
        store.connection().execute("INSERT INTO conversions(source,root,source_hash,output,output_hash) VALUES(?,?,?,?,?)",
            params![source, path_text(&root).unwrap(), "fixture", output, "fixture"]).unwrap();
        let scope = vec![path_text(&directory).unwrap(), path_text(&root.join("single.md")).unwrap(), source];
        let references = vec![output];
        let expression = text::match_query("needle");
        let hits = store.candidate_query(&expression, None, &scope, &references, &[], 10).unwrap();
        let mut names = hits.iter().map(|hit| Path::new(&hit.path).file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        names.sort();
        assert_eq!(names, ["converted.md", "first.md", "second.md", "single.md"]);
        let mut corpus_names = store.retrieval_corpus(&scope, &references).unwrap().into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        corpus_names.sort();
        assert_eq!(corpus_names, names);
        let empty = vec![path_text(&root.join("missing")).unwrap()];
        assert!(store.candidate_query(&expression, None, &empty, &[], &[], 10).unwrap().is_empty());
        assert!(store.retrieval_corpus(&empty, &[]).unwrap().is_empty());
        store.retrieval_statistics(&empty, &[], &tokio_util::sync::CancellationToken::new()).unwrap();
        assert_eq!(store.retrieval_corpus(&[], &[]).unwrap().len(), 5);
        // A separate Store can update the same database; cached scope IDs must
        // follow its metadata version instead of preserving the old corpus.
        let added = directory.join("added.md");
        fs::write(&added, "needle fresh evidence").unwrap();
        let other = Store::open(&store.query_path).unwrap();
        other.index_file(root.to_str().unwrap(), &added, 512).unwrap();
        assert_eq!(store.candidate_query(&expression, None, &scope, &references, &[], 10).unwrap().len(), 5);
        assert_eq!(store.retrieval_corpus(&scope, &references).unwrap().len(), 5);
    }

    #[test]
    fn search_scope_keeps_children_when_an_indexed_file_becomes_a_directory() {
        let (_dir, store, root) = setup();
        let path = root.join("changed.md");
        fs::write(&path, "old file evidence").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        let child = path.join("child.md");
        fs::write(&child, "needle child evidence").unwrap();
        store.index_file(root.to_str().unwrap(), &child, 512).unwrap();
        let scope = vec![path_text(&path).unwrap()];
        let hits = store.candidate_query(&text::match_query("needle"), None, &scope, &[], &[], 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, path_text(&child).unwrap());
        let corpus = store.retrieval_corpus(&scope, &[]).unwrap();
        assert_eq!(corpus.len(), 1);
        assert_eq!(corpus[0].0, "child.md");
    }

    #[test]
    fn search_exclusion_file_whitelist_cannot_become_a_directory_scope() {
        let (_dir, store, root) = setup();
        let allowed = root.join("allowed.md");
        let outside = root.join("outside.md");
        fs::write(&allowed, "needle original evidence").unwrap();
        fs::write(&outside, "needle outside evidence").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let selected = vec![path_text(&allowed).unwrap()];
        let whitelist = store.search_scopes_excluding(&root, &selected, &["**/private.md".into()]).unwrap();
        assert_eq!(whitelist, selected);
        fs::remove_file(&allowed).unwrap();
        fs::create_dir(&allowed).unwrap();
        let child = allowed.join("private.md");
        fs::write(&child, "needle excluded child evidence").unwrap();
        store.index_file(root.to_str().unwrap(), &child, 512).unwrap();
        let source = path_text(&root.join("outside.csv")).unwrap();
        store.connection().execute("INSERT INTO conversions(source,root,source_hash,output,output_hash) VALUES(?,?,?,?,?)",
            params![source, path_text(&root).unwrap(), "fixture", path_text(&outside).unwrap(), "fixture"]).unwrap();
        let references = vec![source, path_text(&outside).unwrap()];
        let expression = text::match_query("needle");
        // The same path is a valid user-selected directory now. Populate the
        // normal-scope caches first: exact whitelists must never reuse them.
        assert_eq!(store.candidate_query(&expression, None, &selected, &references, &[], 10).unwrap().len(), 2);
        assert_eq!(store.retrieval_corpus(&selected, &references).unwrap().len(), 2);
        store.retrieval_statistics(&selected, &references, &tokio_util::sync::CancellationToken::new()).unwrap();
        let exact = SearchScope::Files(&whitelist);
        assert!(store.candidate_query_in_scope(&expression, None, exact, &references, &[], 10).unwrap().is_empty());
        assert!(store.retrieval_corpus_in_scope(exact, &references).unwrap().is_empty());
        store.retrieval_statistics_in_scope(exact, &references, &tokio_util::sync::CancellationToken::new()).unwrap();
        // Empty exact scopes and deleted whitelist entries also stay closed.
        store.remove_indexed(&path_text(&allowed).unwrap()).unwrap();
        for files in [&whitelist[..], &[][..]] {
            let exact = SearchScope::Files(files);
            assert!(store.candidate_query_in_scope(&expression, None, exact, &references, &[], 10).unwrap().is_empty());
            assert!(store.retrieval_corpus_in_scope(exact, &references).unwrap().is_empty());
        }
    }
    #[cfg(unix)]
    fn converted_text_fixture() -> (tempfile::TempDir, Store, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let (dir, store, root) = setup();
        let home = dir.path().join("app/docling");
        fs::create_dir_all(home.join("bin")).unwrap();
        let binary = home.join("bin/docling");
        fs::write(&binary, r#"#!/bin/sh
set -eu
source="$1"
shift
output=''
while [ "$#" -gt 0 ]; do
  if [ "$1" = '--output-file' ]; then shift; output="$1"; fi
  shift
done
cat "$source" > "$output"
"#).unwrap();
        fs::set_permissions(binary, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(home.join("ready"), "2.140.0").unwrap();
        let mut settings = store.settings().unwrap();
        settings.convert_other_formats = true;
        store.save_settings(&settings).unwrap();
        (dir, store, root)
    }

    #[cfg(unix)]
    fn failing_conversion_fixture() -> (tempfile::TempDir, Store, PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let (dir, store, root) = setup();
        let home = dir.path().join("app/docling");
        fs::create_dir_all(home.join("bin")).unwrap();
        let calls = home.join("bin/calls");
        let binary = home.join("bin/docling");
        fs::write(&binary, format!("#!/bin/sh\nset -eu\necho call >> \"{}\"\nexit 1\n", calls.display())).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(home.join("ready"), "2.140.0").unwrap();
        let mut settings = store.settings().unwrap();
        settings.convert_other_formats = true;
        store.save_settings(&settings).unwrap();
        (dir, store, root, calls)
    }

    #[cfg(unix)]
    fn conversion_calls(calls: &Path) -> usize {
        fs::read_to_string(calls).map_or(0, |text| text.lines().count())
    }

    #[cfg(unix)]
    #[test]
    fn retry_failed_regression_history_counts_converted_and_mixed_targets() {
        for include_native in [false, true] {
            let (_dir, store, root) = converted_text_fixture();
            let source = root.join("recovered.eml");
            let native = root.join("recovered.txt");
            fs::write(&source, "original converted evidence").unwrap();
            if include_native { fs::write(&native, "original native evidence").unwrap(); }
            store.scan(root.to_str().unwrap(), |_| {}).unwrap();
            fs::write(&source, "recovered converted evidence with new content").unwrap();
            let mut targets = vec![source];
            if include_native { targets.push(native); }
            for target in &targets {
                store.connection().execute("INSERT INTO index_issues(path,root,error) VALUES(?,?,?)", params![path_text(target).unwrap(),path_text(&root).unwrap(),"previous failure"]).unwrap();
            }
            store.root_status(root.to_str().unwrap(), "partial", Some("previous failures")).unwrap();
            for (root, paths) in store.prepare_failed_reindex().unwrap() { store.retry_failed_indexes(&root, &paths, |_| {}).unwrap(); }
            assert_eq!(store.failed_index_count().unwrap(), 0);
            let history = store.index_history().unwrap();
            let expected = if include_native { 2 } else { 1 };
            assert_eq!((history[0].completed, history[0].total), (expected, expected), "converted retries must be included (mixed={include_native})");
        }
    }

    #[test]
    fn retry_failed_regression_retires_replaced_file_without_touching_children_or_directory_issues() {
        for directory_issue in [false, true] {
            let (_dir, store, root) = setup();
            let source = root.join("broken.txt");
            fs::write(&source, [0xff,0xfe,0xff]).unwrap();
            store.scan(root.to_str().unwrap(), |_| {}).unwrap();
            assert_eq!(store.failed_index_count().unwrap(), 1);
            fs::remove_file(&source).unwrap();
            fs::create_dir(&source).unwrap();
            let child = source.join("healthy.md");
            fs::write(&child, "healthy child must remain searchable").unwrap();
            store.index_file(root.to_str().unwrap(), &child, 512).unwrap();
            let before: String = store.connection().query_row("SELECT hash FROM documents WHERE path=?", [path_text(&child).unwrap()], |row| row.get(0)).unwrap();
            let directory = root.join("unreadable-directory");
            if directory_issue {
                fs::create_dir(&directory).unwrap();
                store.walk_entry(&root, Err(ignore::Error::WithPath {
                    path: directory.clone(),
                    err: Box::new(ignore::Error::Io(std::io::Error::from(std::io::ErrorKind::PermissionDenied))),
                })).unwrap();
            }
            assert_eq!(store.failed_index_count().unwrap(), 1, "the replaced file remains a cleanup target; genuine directory failures do not");
            let work = store.prepare_failed_reindex().unwrap();
            assert_eq!(work, vec![(path_text(&root).unwrap(), vec![source.clone()])]);
            for (root, paths) in work { store.retry_failed_indexes(&root, &paths, |_| {}).unwrap(); }
            let db = store.connection();
            assert!(!db.query_row("SELECT EXISTS(SELECT 1 FROM index_issues WHERE path=?)", [path_text(&source).unwrap()], |row| row.get::<_, bool>(0)).unwrap());
            assert_eq!(db.query_row("SELECT hash FROM documents WHERE path=?", [path_text(&child).unwrap()], |row| row.get::<_, String>(0)).unwrap(), before);
            assert_eq!(db.query_row("SELECT EXISTS(SELECT 1 FROM index_issues WHERE path=?)", [path_text(&directory).unwrap()], |row| row.get::<_, bool>(0)).unwrap(), directory_issue);
            drop(db);
            assert_eq!(store.failed_index_count().unwrap(), 0);
            assert_eq!(store.roots().unwrap()[0].status, if directory_issue { "partial" } else { "ready" });
        }
    }

    #[cfg(unix)]
    #[test]
    fn retry_failed_indexes_retries_cached_failures_without_touching_healthy_files() {
        let (_dir, store, root, calls) = failing_conversion_fixture();
        let healthy = root.join("healthy.txt");
        fs::write(&healthy, "original healthy searchable text").unwrap();
        let failed = root.join("broken.eml");
        fs::write(&failed, "broken converted source").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(conversion_calls(&calls), 1);
        let before: String = store.connection().query_row("SELECT hash FROM documents WHERE path=?", [path_text(&healthy).unwrap()], |row| row.get(0)).unwrap();
        // Detect an accidental full scan: this healthy file must retain its old index.
        fs::write(&healthy, "changed healthy text that must not be reindexed").unwrap();
        assert_eq!(store.failed_index_count().unwrap(), 1);
        let work = store.prepare_failed_reindex().unwrap();
        assert_eq!(work, vec![(root.to_string_lossy().into_owned(), vec![failed.clone()])]);
        assert!(store.prepare_failed_reindex().is_err(), "pending work must reject a second click");
        for (root, paths) in work {
            store.retry_failed_indexes(&root, &paths, |_| {}).unwrap();
        }
        assert_eq!(conversion_calls(&calls), 2, "cached failure must actually be retried");
        let indexed: String = store.connection().query_row("SELECT hash FROM documents WHERE path=?", [path_text(&healthy).unwrap()], |row| row.get(0)).unwrap();
        assert_eq!(indexed, before);
        assert_eq!(store.failed_index_count().unwrap(), 1, "failed retry must remain actionable");
    }

    #[test]
    fn index_status_reports_all_actionable_failed_files_with_reasons() {
        let (_dir, store, root) = setup();
        for name in ["first.txt", "second.txt"] {
            fs::write(root.join(name), [0xff, 0xfe, 0xff]).unwrap();
        }
        fs::write(root.join("healthy.md"), "healthy content").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let status = serde_json::to_value(store.index_status().unwrap()).unwrap();
        let failures = status["failed_documents"].as_array().expect("failed file details are required");
        assert_eq!(failures.len(), 2);
        for (failure, name) in failures.iter().zip(["first.txt", "second.txt"]) {
            assert_eq!(failure["path"], root.join(name).to_string_lossy().as_ref());
            assert_eq!(failure["root"], root.to_string_lossy().as_ref());
            assert!(!failure["error"].as_str().unwrap().is_empty());
        }
        assert_eq!(status["failed_files"], 2);
    }

    #[test]
    fn retry_failed_indexes_recovers_native_failures_and_drops_deleted_or_excluded_targets() {
        let (_dir, store, root) = setup();
        let root_text = root.to_str().unwrap();
        let recovered = root.join("recovered.txt");
        let removed = root.join("removed.txt");
        let excluded = root.join("node_modules/skip.txt");
        fs::write(&recovered, "recovered native text").unwrap();
        store.scan(root_text, |_| {}).unwrap();
        fs::create_dir_all(excluded.parent().unwrap()).unwrap();
        fs::write(&excluded, "excluded text").unwrap();
        for path in [&recovered, &removed, &excluded] {
            store.connection().execute("INSERT INTO index_issues(path,root,error) VALUES(?,?,?)", params![path_text(path).unwrap(), root_text, "previous read failure"]).unwrap();
        }
        store.root_status(root_text, "partial", Some("previous failures")).unwrap();
        let work = store.prepare_failed_reindex().unwrap();
        for (root, paths) in work { store.retry_failed_indexes(&root, &paths, |_| {}).unwrap(); }
        assert_eq!(store.failed_index_count().unwrap(), 0);
        let db = store.connection();
        assert_eq!(db.query_row("SELECT count(*) FROM index_issues", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
        assert_eq!(db.query_row("SELECT count(*) FROM documents WHERE path=?", [path_text(&excluded).unwrap()], |row| row.get::<_, i64>(0)).unwrap(), 0);
        assert_eq!(db.query_row("SELECT status FROM roots WHERE path=?", [root_text], |row| row.get::<_, String>(0)).unwrap(), "ready");
    }

    #[cfg(unix)]
    #[test]
    fn retry_failed_indexes_preserves_unselected_converted_files() {
        let (_dir, store, root) = converted_text_fixture();
        let healthy = root.join("healthy.eml");
        let recovered = root.join("recovered.eml");
        fs::write(&healthy, "healthy converted evidence").unwrap();
        fs::write(&recovered, "previous converted evidence").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let output = crate::docling::output_path(&root, &healthy).unwrap();
        let before = fs::read(&output).unwrap();
        fs::write(&healthy, "healthy source has changed but is outside retry scope").unwrap();
        fs::write(&recovered, "recovered converted evidence").unwrap();
        store.connection().execute("INSERT INTO index_issues(path,root,error) VALUES(?,?,?)", params![path_text(&recovered).unwrap(),path_text(&root).unwrap(),"previous conversion failure"]).unwrap();
        store.root_status(root.to_str().unwrap(), "partial", Some("conversion failed")).unwrap();
        for (root, paths) in store.prepare_failed_reindex().unwrap() { store.retry_failed_indexes(&root, &paths, |_| {}).unwrap(); }
        assert_eq!(fs::read(&output).unwrap(), before);
        let healthy_valid: bool = store.connection().query_row("SELECT valid FROM conversions WHERE source=?", [path_text(&healthy).unwrap()], |row| row.get(0)).unwrap();
        assert!(healthy_valid);
        assert_eq!(store.failed_index_count().unwrap(), 0);
        let recovered_text = fs::read_to_string(crate::docling::output_path(&root, &recovered).unwrap()).unwrap();
        assert!(recovered_text.contains("recovered converted evidence"));
        assert!(!recovered_text.contains("previous converted evidence"));
    }

    #[test]
    fn retry_failed_indexes_ignores_directory_and_watcher_failures_and_rejects_pause() {
        let (_dir, store, root) = setup();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        store.connection().execute("INSERT INTO index_issues(path,root,error) VALUES(?,?,?)", params![path_text(&root).unwrap(),path_text(&root).unwrap(),"directory unavailable"]).unwrap();
        store.root_status(root.to_str().unwrap(), "partial", Some("directory unavailable")).unwrap();
        assert_eq!(store.failed_index_count().unwrap(), 0);
        assert!(store.prepare_failed_reindex().unwrap().is_empty());
        store.indexing.set_paused(true);
        assert!(store.prepare_failed_reindex().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn retry_failed_indexes_clears_source_issue_after_cached_output_is_accepted() {
        let (_dir, store, root) = converted_text_fixture();
        let source = root.join("restored.eml");
        fs::write(&source, "original converted evidence").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        // A previous attempt failed; restoring the original bytes lets the
        // retry reuse its valid output rather than invoking conversion again.
        store.connection().execute("INSERT INTO index_issues(path,root,error) VALUES(?,?,?)", params![path_text(&source).unwrap(),path_text(&root).unwrap(),"previous attempt failed"]).unwrap();
        store.root_status(root.to_str().unwrap(), "partial", Some("previous attempt failed")).unwrap();
        for (root, paths) in store.prepare_failed_reindex().unwrap() { store.retry_failed_indexes(&root, &paths, |_| {}).unwrap(); }
        assert_eq!(store.failed_index_count().unwrap(), 0);
        assert_eq!(store.roots().unwrap()[0].status, "ready");
    }

    #[cfg(unix)]
    #[test]
    fn retry_failed_indexes_keeps_source_issue_if_cached_output_cannot_be_indexed() {
        let (_dir, store, root) = converted_text_fixture();
        let source = root.join("unreadable-output.eml");
        fs::write(&source, "original converted evidence").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        // A malformed UTF-16 BOM makes output acceptance fail after selecting
        // the cached conversion. Its source must not be reported as recovered.
        fs::write(crate::docling::output_path(&root, &source).unwrap(), [0xff,0xfe,0xff]).unwrap();
        store.connection().execute("INSERT INTO index_issues(path,root,error) VALUES(?,?,?)", params![path_text(&source).unwrap(),path_text(&root).unwrap(),"previous attempt failed"]).unwrap();
        store.root_status(root.to_str().unwrap(), "partial", Some("previous attempt failed")).unwrap();
        for (root, paths) in store.prepare_failed_reindex().unwrap() { store.retry_failed_indexes(&root, &paths, |_| {}).unwrap(); }
        let source_issue: bool = store.connection().query_row("SELECT EXISTS(SELECT 1 FROM index_issues WHERE path=?)", [path_text(&source).unwrap()], |row| row.get(0)).unwrap();
        assert!(source_issue, "output acceptance failure must retain the source failure");
        assert_eq!(store.failed_index_count().unwrap(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn remembered_conversion_failure_is_not_reparsed_every_scan() {
        let (_dir, store, root, calls) = failing_conversion_fixture();
        let source = root.join("report.eml");
        fs::write(&source, "unparsableconvertedevidence.").unwrap();
        assert_eq!(store.scan(root.to_str().unwrap(), |_| {}).unwrap(), 0);
        assert_eq!(conversion_calls(&calls), 1);
        // A routine scan reports the remembered error instead of converting again.
        assert_eq!(store.scan(root.to_str().unwrap(), |_| {}).unwrap(), 0);
        assert_eq!(
            conversion_calls(&calls),
            1,
            "a known failure must not be parsed again"
        );
        // A budget that can turn the conversion into a success retries the file.
        let mut settings = store.settings().unwrap();
        settings.runtime.docling_timeout_secs += 300;
        store.save_settings(&settings).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(
            conversion_calls(&calls),
            2,
            "a changed budget must retry the file"
        );
        // An explicit reindex asks for a fresh attempt.
        store.prepare_reindex().unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(
            conversion_calls(&calls),
            3,
            "an explicit reindex must retry the file"
        );
    }

    #[cfg(unix)]
    #[test]
    fn converted_text_resource_failure_preserves_readable_previous_markdown_and_index() {
        let (_dir, store, root) = converted_text_fixture();
        fs::create_dir(root.join("nested")).unwrap();
        let source = root.join("nested/report.eml");
        fs::write(&source, "previousconvertedevidence.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let output = crate::docling::output_path(&root, &source).unwrap();
        let previous = fs::read(&output).unwrap();
        assert!(std::str::from_utf8(&previous).unwrap().contains("../../nested/report.eml"));
        let previous_hash = hash(&previous);
        fs::File::create(&source).unwrap().set_len(MAX_TEXT_INPUT_BYTES as u64 + 1).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "partial");
        assert!(fs::read(&output).unwrap() == previous, "a rejected replacement must not overwrite the source of the usable index");
        let saved: String = store.connection().query_row("SELECT hash FROM documents WHERE path=?", [output.to_str().unwrap()], |row| row.get(0)).unwrap();
        assert_eq!(saved, previous_hash);
        let candidates = store.search_files("previousconvertedevidence", &[source.to_str().unwrap().to_owned()], 10).unwrap();
        assert_eq!(candidates.len(), 1);
        assert!(candidates[0].content.contains("previousconvertedevidence"));
        assert_eq!(candidates[0].path, output.to_str().unwrap());
        assert_eq!(store.document(&source).unwrap().body.as_bytes(), previous);
        assert_eq!(*store.text_preparation.used.lock().unwrap(), 0);
        let names: Vec<_> = fs::read_dir(output.parent().unwrap()).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["report.eml.md"]);
    }

    #[cfg(unix)]
    #[test]
    fn converted_text_database_failure_rolls_back_markdown_and_index_together() {
        let (_dir, store, root) = converted_text_fixture();
        let source = root.join("report.eml");
        fs::write(&source, "previousconvertedevidence.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let output = crate::docling::output_path(&root, &source).unwrap();
        let previous = fs::read(&output).unwrap();
        let previous_hash = hash(&previous);
        fs::write(&source, "replacementconvertedevidence.").unwrap();
        store.connection().execute_batch("CREATE TRIGGER reject_converted BEFORE INSERT ON chunks BEGIN SELECT RAISE(ABORT,'controlled converted write failure'); END;").unwrap();
        assert!(store.scan(root.to_str().unwrap(), |_| {}).is_err());
        assert_eq!(fs::read(&output).unwrap(), previous);
        let saved: String = store.connection().query_row("SELECT hash FROM documents WHERE path=?", [output.to_str().unwrap()], |row| row.get(0)).unwrap();
        assert_eq!(saved, previous_hash);
        assert_eq!(store.search_files("previousconvertedevidence", &[], 10).unwrap().len(), 1);
        assert_eq!(*store.text_preparation.used.lock().unwrap(), 0);
        store.connection().execute_batch("DROP TRIGGER reject_converted;").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.search_files("replacementconvertedevidence", &[], 10).unwrap().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn converted_text_commit_failure_restores_the_published_markdown() {
        let (_dir, store, root) = converted_text_fixture();
        let source = root.join("report.eml");
        fs::write(&source, "previousconvertedevidence.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let output = crate::docling::output_path(&root, &source).unwrap();
        let previous = fs::read(&output).unwrap();
        let previous_hash = hash(&previous);
        fs::write(&source, "replacementconvertedevidence.").unwrap();
        store.connection().execute_batch("CREATE TABLE deferred_gate(value TEXT REFERENCES roots(path) DEFERRABLE INITIALLY DEFERRED);
            CREATE TRIGGER reject_conversion_commit AFTER UPDATE ON conversions BEGIN INSERT INTO deferred_gate VALUES('controlled-missing-root'); END;").unwrap();
        assert!(store.scan(root.to_str().unwrap(), |_| {}).is_err());
        assert!(fs::read(&output).unwrap() == previous);
        let saved: String = store.connection().query_row("SELECT hash FROM documents WHERE path=?", [output.to_str().unwrap()], |row| row.get(0)).unwrap();
        assert_eq!(saved, previous_hash);
        assert_eq!(store.search_files("previousconvertedevidence", &[source.to_str().unwrap().to_owned()], 10).unwrap().len(), 1);
        assert_eq!(*store.text_preparation.used.lock().unwrap(), 0);
        assert!(fs::read_dir(output.parent().unwrap()).unwrap().all(|entry| !entry.unwrap().file_name().to_string_lossy().starts_with(".sag-p")));
    }

    #[cfg(unix)]
    #[test]
    fn converted_text_cancel_during_paused_acceptance_removes_staging_and_keeps_old_markdown() {
        let (dir, store, root) = converted_text_fixture();
        let source = root.join("report.eml");
        fs::write(&source, "previousconvertedevidence.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let output = crate::docling::output_path(&root, &source).unwrap();
        let previous = fs::read(&output).unwrap();
        let bin = dir.path().join("app/docling/bin");
        fs::write(bin.join("docling"), r#"#!/bin/sh
set -eu
source="$1"
shift
output=''
while [ "$#" -gt 0 ]; do
  if [ "$1" = '--output-file' ]; then shift; output="$1"; fi
  shift
done
cat "$source" > "$output"
touch "$(dirname "$0")/started"
while [ ! -f "$(dirname "$0")/release" ]; do sleep 0.02; done
"#).unwrap();
        fs::write(&source, "replacementconvertedevidence.").unwrap();
        thread::scope(|scope| {
            let task = scope.spawn(|| store.scan(root.to_str().unwrap(), |_| {}));
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while !bin.join("started").exists() {
                assert!(std::time::Instant::now() < deadline);
                thread::sleep(Duration::from_millis(10));
            }
            store.indexing.set_paused(true);
            fs::write(bin.join("release"), "").unwrap();
            loop {
                let staged = fs::read_dir(output.parent().unwrap()).unwrap().filter_map(|entry| {
                    let path = entry.ok()?.path();
                    path.file_name()?.to_string_lossy().starts_with(".sag-pending-").then_some(path)
                }).any(|path| fs::read_to_string(path).is_ok_and(|text| text.contains("replacementconvertedevidence")));
                if staged { break; }
                assert!(std::time::Instant::now() < deadline);
                thread::sleep(Duration::from_millis(10));
            }
            assert!(fs::read(&output).unwrap() == previous);
            assert_eq!(store.search_files("previousconvertedevidence", &[], 10).unwrap().len(), 1);
            store.indexing.stop();
            assert!(task.join().unwrap().is_err());
        });
        assert!(fs::read(&output).unwrap() == previous);
        assert_eq!(*store.text_preparation.used.lock().unwrap(), 0);
        assert!(fs::read_dir(output.parent().unwrap()).unwrap().all(|entry| !entry.unwrap().file_name().to_string_lossy().starts_with(".sag-p")));
    }

    #[test]
    fn converted_text_legacy_media_manifest_reuses_transcripts_without_a_media_runtime() {
        let (dir, store, root) = setup();
        let mut settings = store.settings().unwrap();
        settings.convert_other_formats = true;
        store.save_settings(&settings).unwrap();
        let mut records = std::collections::BTreeMap::new();
        for (relative, evidence) in [("recording.mp3", "audiocachedevidence."), ("recording.mp4", "videocachedevidence.")] {
            let source = root.join(relative);
            fs::write(&source, "old media original").unwrap();
            let output = crate::docling::output_path(&root, &source).unwrap();
            fs::create_dir_all(output.parent().unwrap()).unwrap();
            fs::write(&output, evidence).unwrap();
            records.insert(relative, (crate::docling::fingerprint(&source).unwrap(), crate::docling::fingerprint(&output).unwrap()));
        }
        let metadata = root.join(".sag-converted/.sag-converted.json");
        fs::write(&metadata, serde_json::to_vec(&records).unwrap()).unwrap();
        let root_text = root.to_str().unwrap();
        // Both first import and remove/re-add must reuse owned transcripts without a converter.
        for _ in 0..2 {
            store.scan(root_text, |_| {}).unwrap();
            assert_eq!(store.connection().query_row("SELECT COUNT(*) FROM conversions WHERE valid=1", [], |row| row.get::<_, usize>(0)).unwrap(), 2);
            let saved: std::collections::BTreeMap<String, (String, String)> = serde_json::from_slice(&fs::read(&metadata).unwrap()).unwrap();
            for (relative, evidence) in [("recording.mp3", "audiocachedevidence"), ("recording.mp4", "videocachedevidence")] {
                let source = root.join(relative);
                let output = crate::docling::output_path(&root, &source).unwrap();
                assert_eq!(fs::read_to_string(&source).unwrap(), "old media original");
                assert_eq!(fs::read_to_string(&output).unwrap(), format!("{evidence}."));
                assert_eq!(&saved[relative], &records[relative]);
                let candidates = store.search_files(evidence, &[source.to_string_lossy().into_owned()], 5).unwrap();
                assert_eq!(candidates.len(), 1);
                assert!(candidates[0].content.contains(evidence));
            }
            store.remove_root(root_text).unwrap();
            store.add_root(&root).unwrap();
        }
        assert!(!dir.path().join("app/docling").exists(), "scanning cached media must never install a component");
        // Media support must never bypass traversal or unknown-extension validation.
        for relative in ["../outside.mp3", "unsupported.xyz"] {
            let invalid = std::collections::BTreeMap::from([(relative, ("source", "output"))]);
            fs::write(&metadata, serde_json::to_vec(&invalid).unwrap()).unwrap();
            assert!(store.scan(root_text, |_| {}).is_err());
            assert_eq!(fs::read_to_string(root.join(".sag-converted/recording.mp3.md")).unwrap(), "audiocachedevidence.");
        }
    }

    #[test]
    fn mineru_completed_output_is_reused_after_reopening() {
        let (dir, store, root) = setup();
        let mut settings = store.settings().unwrap();
        settings.convert_other_formats = true;
        settings.mineru.enabled = true;
        store.save_settings(&settings).unwrap();
        let source = root.join("cached.pdf");
        // Invalid input and no API key: any attempt to convert again must fail.
        fs::write(&source, "already processed source fixture").unwrap();
        let output = crate::docling::output_path(&root, &source).unwrap();
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        let body = "cachedcaption\n![figure](.sag-mineru-assets/hash/images/a.png)";
        fs::write(&output, body).unwrap();
        let image = output.parent().unwrap().join(".sag-mineru-assets/hash/images/a.png");
        fs::create_dir_all(image.parent().unwrap()).unwrap();
        fs::write(&image, b"image fixture").unwrap();
        let identity = format!("{}:{}", crate::conversion::identity(&source, &settings), crate::docling::fingerprint(&source).unwrap());
        store.connection().execute("INSERT INTO conversions(source,root,source_hash,output,output_hash,valid) VALUES(?,?,?,?,?,1)", params![path_text(&source).unwrap(),path_text(&root).unwrap(),identity,path_text(&output).unwrap(),crate::docling::fingerprint(&output).unwrap()]).unwrap();
        let modified = fs::metadata(&output).unwrap().modified().unwrap();
        drop(store);
        for _ in 0..2 {
            let reopened = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
            reopened.scan(root.to_str().unwrap(), |_| {}).unwrap();
            assert_eq!(fs::metadata(&output).unwrap().modified().unwrap(), modified);
            assert_eq!(fs::read_to_string(&output).unwrap(), body);
            assert_eq!(fs::read(&image).unwrap(), b"image fixture");
            assert_eq!(reopened.search_files("cachedcaption", &[], 5).unwrap().len(), 1, "files={:?}; status={:?}; roots={:?}", reopened.files().unwrap(), reopened.index_status().unwrap(), reopened.roots().unwrap());
        }
    }

    #[test]
    fn removed_file_stays_excluded_and_can_be_restored_without_changing_local_data() {
        let (dir, store, root) = setup();
        let removed = root.join("removed.txt");
        let kept = root.join("kept.txt");
        fs::write(&removed, "sharedmarker removedcontent").unwrap();
        fs::write(&kept, "sharedmarker keptcontent").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let scoped = store.search_files("sharedmarker", &[path_text(&removed).unwrap()], 10).unwrap();
        assert_eq!(scoped.len(), 1);
        assert_eq!(scoped[0].path, path_text(&removed).unwrap());
        store.remove_path(&removed).unwrap();
        assert_eq!(fs::read_to_string(&removed).unwrap(), "sharedmarker removedcontent");
        assert!(store.document(&removed).is_err());
        assert!(store.entries(&root, true).unwrap().iter().any(|entry| entry.path == path_text(&removed).unwrap()));
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        store.update_paths(root.to_str().unwrap(), &[removed.clone()], |_| {}).unwrap();
        let matches = store.search_files("sharedmarker", &[], 10).unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].path, path_text(&kept).unwrap());
        let reopened = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        assert!(reopened.is_excluded(&removed).unwrap());
        assert_eq!(reopened.add_root(&removed).unwrap(), path_text(&root).unwrap());
        reopened.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(reopened.search_files("sharedmarker", &[], 10).unwrap().len(), 2);
        assert_eq!(reopened.roots().unwrap().len(), 1);
        assert_eq!(fs::read_to_string(&removed).unwrap(), "sharedmarker removedcontent");
    }
    #[cfg(unix)]
    #[test]
    fn restore_file_keeps_its_registered_path_when_the_link_target_is_also_registered() {
        let (dir, store, root) = setup();
        let source = root.join("source.md");
        let other = root.join("other.md");
        fs::write(&source, "source").unwrap();
        fs::write(&other, "other").unwrap();
        let actual = dir.path().canonicalize().unwrap().join("moved");
        fs::rename(&root, &actual).unwrap();
        std::os::unix::fs::symlink(&actual, &root).unwrap();

        store.remove_path(&source).unwrap();
        store.add_root(&actual).unwrap();
        assert_eq!(store.restore_removed_file(&source).unwrap(), path_text(&root).unwrap());
        assert!(!store.is_excluded(&source).unwrap());
        let canonical_source = actual.join("source.md");
        store.remove_path(&canonical_source).unwrap();
        assert!(store.restore_removed_file(&source).is_err());
        assert!(store.is_excluded(&canonical_source).unwrap());
        assert_eq!(store.add_root(&source).unwrap(), path_text(&actual).unwrap());
        assert!(!store.is_excluded(&canonical_source).unwrap());

        store.remove_path(&source).unwrap();
        let target = actual.join("other.md");
        store.remove_path(&target).unwrap();
        fs::remove_file(&source).unwrap();
        std::os::unix::fs::symlink(&target, &source).unwrap();
        assert!(store.restore_removed_file(&source).is_err());
        assert!(store.add_root(&source).is_err());
        assert!(store.is_excluded(&source).unwrap());
        assert!(store.is_excluded(&target).unwrap());

        fs::remove_file(&source).unwrap();
        std::os::unix::fs::symlink(&actual, &source).unwrap();
        assert!(store.add_root(&source).is_err());
        assert!(store.is_excluded(&source).unwrap());
    }

    #[test]
    fn remove_all_roots_clears_indexes_and_preserves_files_history_and_settings() {
        let (_dir, store, root) = setup();
        let source = root.join("source.txt");
        fs::write(&source, "uniquetoken original document").unwrap();
        assert!(store.remove_all_roots().is_err());
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let expression = text::match_query("uniquetoken");
        assert_eq!(store.candidate_query(&expression, None, &[], &[], &[], 10).unwrap().len(), 1);
        store.put_conversation(&Conversation {id:"kept".into(), title:"history".into(), messages:vec![], updated:now(), deleted:false}).unwrap();
        store.put_draft(&Draft {path:source.to_str().unwrap().into(), name:"source.txt".into(), body:"unsaved draft".into(), hash:"original".into(), is_new:false}).unwrap();
        let settings = serde_json::to_value(store.settings().unwrap()).unwrap();
        store.remove_all_roots().unwrap();
        assert!(store.roots().unwrap().is_empty());
        assert!(store.files().unwrap().is_empty());
        assert_eq!(store.chunk_count().unwrap(), 0);
        assert!(store.candidate_query(&expression, None, &[], &[], &[], 10).unwrap().is_empty());
        assert_eq!(store.conversations().unwrap()[0].id, "kept");
        assert_eq!(store.drafts().unwrap()[0].body, "unsaved draft");
        assert_eq!(serde_json::to_value(store.settings().unwrap()).unwrap(), settings);
        assert_eq!(fs::read_to_string(&source).unwrap(), "uniquetoken original document");
        // A file event queued before removal cannot recreate an index.
        assert_eq!(store.update_paths(root.to_str().unwrap(), &[source.clone()], |_| {}).unwrap(), 0);
        assert_eq!(store.scan(root.to_str().unwrap(), |_| {}).unwrap(), 0);
        store.add_root(&root).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.search_files("uniquetoken", &[], 10).unwrap().len(), 1);
        store.root_status(root.to_str().unwrap(), "indexing", None).unwrap();
        assert!(store.remove_all_roots().is_err());
        assert_eq!(store.files().unwrap().len(), 1);
    }
    #[test]
    fn clear_all_data_resets_settings_and_drafts_and_preserves_sources() {
        let (_dir, store, root) = setup();
        let source = root.join("source.txt");
        fs::write(&source, "original source text").unwrap();
        store.put_conversation(&Conversation { id:"hidden".into(),title:"history".into(),messages:vec![],updated:now(),deleted:true }).unwrap();
        let mut settings = store.settings().unwrap();
        settings.answer.model = "custom-model".into();
        settings.answer.models = vec!["custom-model".into()];
        store.save_settings(&settings).unwrap();
        store.put_draft(&Draft {path:source.to_str().unwrap().into(),name:"source.txt".into(),body:"unsaved draft".into(),hash:"original".into(),is_new:false}).unwrap();
        assert!(store.clear_all_data().is_err());
        let count: i64 = store.connection().query_row("SELECT count(*) FROM conversations", [], |row| row.get(0)).unwrap();
        assert_eq!(count, 1, "indexing failure must not delete conversations");
        assert_eq!(store.settings().unwrap().answer.model, "custom-model");
        assert_eq!(store.drafts().unwrap().len(), 1);
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        store.clear_all_data().unwrap();
        assert!(store.roots().unwrap().is_empty());
        assert!(store.files().unwrap().is_empty());
        assert_eq!(store.chunk_count().unwrap(), 0);
        let count: i64 = store.connection().query_row("SELECT count(*) FROM conversations", [], |row| row.get(0)).unwrap();
        assert_eq!(count, 0);
        assert_eq!(serde_json::to_value(store.settings().unwrap()).unwrap(), serde_json::to_value(Settings::default()).unwrap());
        assert!(store.drafts().unwrap().is_empty());
        assert_eq!(fs::read_to_string(&source).unwrap(), "original source text");
    }
    #[test]
    fn clearing_files_reclaims_sqlite_and_wal_space_without_changing_local_files() {
        for clear_everything in [false, true] {
            let (dir, store, root) = setup();
            let source = root.join("原始文档.md");
            let contents: String = (0..12_000).map(|i| format!("\n\n第 {i} 项记录。evidence{i} describes the original project requirements, release process and access permissions." )).collect();
            fs::write(&source, contents.as_bytes()).unwrap();
            let attachment = root.join("原始附件.bin");
            fs::write(&attachment, [0, 255, 1, 128, 42]).unwrap();
            let originals = [(source.clone(), hash(&fs::read(&source).unwrap())), (attachment.clone(), hash(&fs::read(&attachment).unwrap()))];
            store.scan(root.to_str().unwrap(), |_| {}).unwrap();
            assert!(!store.search_files("evidence42", &[], 5).unwrap().is_empty());
            store.put_conversation(&Conversation {id:"kept".into(),title:"history".into(),messages:vec![],updated:now(),deleted:false}).unwrap();
            let database = dir.path().join("app/db.sqlite");
            let wal = dir.path().join("app/db.sqlite-wal");
            let checkpoint: i64 = store.connection().query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0)).unwrap();
            assert_eq!(checkpoint, 0);
            let before = fs::metadata(&database).unwrap().len();
            assert!(before > 1_000_000, "fixture must allocate a substantial index: {before}");
            if clear_everything { store.clear_all_data().unwrap(); } else { store.remove_all_roots().unwrap(); }
            let after = fs::metadata(&database).unwrap().len();
            let wal_after = fs::metadata(&wal).unwrap().len();
            eprintln!("clear_all_data={clear_everything}: SQLite {before} -> {after} bytes, WAL {wal_after} bytes");
            assert!(after < before / 4, "clearing must return disk space immediately: {before} -> {after}");
            assert_eq!(wal_after, 0, "clearing must truncate the WAL while the application remains open");
            assert!(store.files().unwrap().is_empty());
            assert_eq!(store.chunk_count().unwrap(), 0);
            assert_eq!(store.conversations().unwrap().len(), if clear_everything { 0 } else { 1 });
            for (path, fingerprint) in &originals { assert_eq!(hash(&fs::read(path).unwrap()), *fingerprint); }
            let integrity: String = store.connection().query_row("PRAGMA integrity_check", [], |row| row.get(0)).unwrap();
            assert_eq!(integrity, "ok");
            store.add_root(&root).unwrap();
            store.scan(root.to_str().unwrap(), |_| {}).unwrap();
            assert!(!store.search_files("evidence42", &[], 5).unwrap().is_empty());
        }
    }

    #[test]
    fn converted_media_missing_profile_preserves_owned_and_hand_edited_markdown() {
        let (dir, store, root) = setup();
        let mut settings = store.settings().unwrap();
        settings.convert_other_formats = true;
        store.save_settings(&settings).unwrap();
        let source = root.join("recording.mp3");
        fs::write(&source, "original media").unwrap();
        let output = crate::docling::output_path(&root, &source).unwrap();
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        fs::write(&output, "ownedtranscriptevidence.").unwrap();
        let records = std::collections::BTreeMap::from([("recording.mp3", (crate::docling::fingerprint(&source).unwrap(), crate::docling::fingerprint(&output).unwrap()))]);
        let ownership = output.parent().unwrap().join(".sag-converted.json");
        let previous_records = serde_json::to_vec(&records).unwrap();
        fs::write(&ownership, &previous_records).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.search_files("ownedtranscriptevidence", &[], 5).unwrap().len(), 1);
        fs::write(&source, "changed media").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(fs::read_to_string(&output).unwrap(), "ownedtranscriptevidence.");
        assert_eq!(fs::read(&ownership).unwrap(), previous_records);
        assert!(store.search_files("ownedtranscriptevidence", &[], 5).unwrap().is_empty(), "a previous transcript must not stand in for a changed source");
        fs::write(&output, "my hand edited transcript").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(fs::read_to_string(&output).unwrap(), "my hand edited transcript");
        assert_eq!(fs::read(&ownership).unwrap(), previous_records);
        assert!(store.search_files("hand edited transcript", &[], 5).unwrap().is_empty());
        assert!(!dir.path().join("app/docling").exists(), "failed media scans must never install a component");
    }

    #[test]
    fn new_settings_use_zleap_jev_and_keep_saved_provider() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.sqlite");
        let store = Store::open(&path).unwrap();
        let mut settings = store.settings().unwrap();
        assert_eq!(settings.jev.url, "https://api.zleap.com/v1");
        assert!(!settings.jev.use_full_url);
        assert_eq!(settings.jev.model, "Zev-1");
        assert_eq!(crate::models::endpoint(&settings.jev, true), "https://api.zleap.com/v1/systemone");
        assert!(!settings.jev.has_key);
        assert_eq!(settings.jev.auth_mode, crate::types::ModelAuthMode::Bearer);

        settings.jev.url = "https://openrouter.ai/api/alpha/decisions".into();
        settings.jev.use_full_url = true;
        settings.jev.model = "typesafe/jev-1.13".into();
        settings.jev.jev_mapping = Some(serde_json::from_value(serde_json::json!({
            "list":"/rows","id":"/id","mode":"score","value":"/score"
        })).unwrap());
        store.save_settings(&settings).unwrap();
        drop(store);
        let saved = Store::open(&path).unwrap().settings().unwrap();
        assert_eq!(saved.jev.url, settings.jev.url);
        assert!(saved.jev.use_full_url);
        assert_eq!(saved.jev.model, settings.jev.model);
        assert_eq!(saved.jev.jev_mapping, settings.jev.jev_mapping);
    }
    #[test]
    fn native_ranking_matches_sqlite_with_pruning_filters_and_new_versions() {
        let (_dir, store, root) = setup();
        let rare = ["rareone", "raretwo", "rarethree", "rarefour", "rarefive"];
        let common = ["commonone", "commontwo", "commonthree", "commonfour"];
        for i in 0..160 {
            let body = format!("{} {}", common.join(" "), if i < 120 { rare.join(" ").repeat(8) } else { String::new() });
            fs::write(root.join(format!("{i}.txt")), body).unwrap();
        }
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let expression = rare.iter().chain(common.iter()).map(|term| text::quote(term)).collect::<Vec<_>>().join(" OR ");
        for required in [None, Some("\"rareone\"")] {
            let actual = store.candidate_query(&expression, required, &[], &[], &[1, 3], 100).unwrap();
            let db = store.connection();
            let sql = format!("SELECT rowid,bm25(chunk_fts,2,2,1) AS score FROM chunk_fts WHERE chunk_fts MATCH ?1 AND rowid NOT IN (1,3) {} ORDER BY score,rowid LIMIT 100", if required.is_some() { "AND +rowid IN (SELECT rowid FROM chunk_fts WHERE chunk_fts MATCH ?2)" } else { "" });
            let mut statement = db.prepare(&sql).unwrap();
            let values: Vec<&str> = if let Some(term) = required { vec![&expression, term] } else { vec![&expression] };
            let expected: Vec<(i64, f64)> = statement.query_map(rusqlite::params_from_iter(values), |row| Ok((row.get(0)?, row.get(1)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap();
            assert_eq!(actual.iter().map(|row| (row.id, row.bm25)).collect::<Vec<_>>(), expected);
        }
        assert_eq!(store.frequency("rareone").unwrap(), 120);
        let subset = vec![path_text(&root.join("130.txt")).unwrap()];
        assert!(!store.has_candidate_match("\"rareone\"", &subset, &[], &[]).unwrap());
        assert!(store.has_candidate_match("\"rareone\"", &subset, &[path_text(&root.join("0.txt")).unwrap()], &[]).unwrap());
        fs::write(root.join("130.txt"), "rareone commonone").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.frequency("rareone").unwrap(), 121);
        assert!(store.has_candidate_match("\"rareone\"", &subset, &[], &[]).unwrap());
    }

    #[test]
    fn v10_startup_rebuilds_changed_chunk_defaults_and_preserves_files() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("upgrade.sqlite");
        let files = dir.path().join("files");
        std::fs::create_dir(&files).unwrap();
        let source = files.join("note.txt");
        std::fs::write(&source,"upgrade evidence ".repeat(400)).unwrap();
        let store = Store::open(&database).unwrap();
        let root = store.add_root(&files).unwrap();
        store.scan(&root, |_| {}).unwrap();
        let mut old = serde_json::to_value(Settings::default()).unwrap();
        old.as_object_mut().unwrap().remove("retrieval_version");
        old["retrieval"] = serde_json::json!({"candidate_k":50,"seed_k":10,"max_hops":1,"expansion_term_limit":20,"top_k":10,"chunk_chars":1000});
        store.connection().execute("UPDATE preferences SET value=? WHERE id=1", [old.to_string()]).unwrap();
        drop(store);
        let reopened = Store::open(&database).unwrap();
        assert_eq!(reopened.settings().unwrap().retrieval.chunk_chars,512);
        assert_eq!(reopened.chunk_count().unwrap(),0);
        assert!(source.is_file());
        reopened.scan(&root, |_| {}).unwrap();
        let count = reopened.chunk_count().unwrap();
        assert!(count>0);
        drop(reopened);
        let stable = Store::open(&database).unwrap();
        assert_eq!(stable.chunk_count().unwrap(),count);
    }

    #[test]
    fn chunk_layout_upgrade_rebuilds_old_indexes_without_changing_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.sqlite");
        let root = dir.path().join("files");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("note.md"), "# Keep\nOriginal source remains.").unwrap();
        let store = Store::open(&path).unwrap();
        let root_key = store.add_root(&root).unwrap();
        store.scan(&root_key, |_| {}).unwrap();
        let mut settings = store.settings().unwrap();
        settings.retrieval.chunk_chars = 900;
        store.save_settings(&settings).unwrap();
        store.connection().pragma_update(None, "user_version", 6).unwrap();
        drop(store);
        let upgraded = Store::open(&path).unwrap();
        assert_eq!(upgraded.chunk_count().unwrap(), 0);
        assert_eq!(upgraded.roots().unwrap()[0].status, "pending");
        assert_eq!(upgraded.settings().unwrap().retrieval.chunk_chars, 900);
        upgraded.scan(&root_key, |_| {}).unwrap();
        assert_eq!(upgraded.search_files("Original", &[], 5).unwrap().len(), 1);
        drop(upgraded);
        assert_eq!(Store::open(&path).unwrap().chunk_count().unwrap(), 1);
    }

    #[test]
    fn v10_migrates_old_defaults_and_preserves_custom_settings() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("settings.sqlite")).unwrap();
        let mut old = serde_json::to_value(Settings::default()).unwrap();
        old.as_object_mut().unwrap().remove("retrieval_version");
        old["jev"]["url"] = serde_json::json!("https://existing.example/decisions");
        old["retrieval"] = serde_json::json!({"candidate_k":50,"seed_k":10,"max_hops":1,"expansion_term_limit":20,"top_k":10,"chunk_chars":1000});
        store.connection().execute("UPDATE preferences SET value=? WHERE id=1", [old.to_string()]).unwrap();
        let upgraded = store.settings().unwrap();
        assert_eq!(upgraded.retrieval_version, 10);
        assert_eq!(upgraded.retrieval.candidate_k, 50);
        assert_eq!(upgraded.retrieval.max_hops, 1);
        assert_eq!(upgraded.jev.url, "https://existing.example/decisions");
        old["retrieval"]["candidate_k"] = serde_json::json!(70);
        store.connection().execute("UPDATE preferences SET value=? WHERE id=1", [old.to_string()]).unwrap();
        assert_eq!(store.settings().unwrap().retrieval.candidate_k, 70);
        assert_eq!(store.settings().unwrap().retrieval.max_hops, 1);
    }

    #[test]
    fn update_source_migration_preserves_legacy_configuration_and_runs_once() {
        use serde_json::json;
        let official = OFFICIAL_UPDATE_GITHUB;
        let cases = [
            (None, true),
            (Some(json!({})), true),
            (Some(json!({"source":"github","github_url":official,"website_url":""})), true),
            (Some(json!({"source":"github","github_url":"https://github.com/zleap-ai/sag-wiki.git/","website_url":OFFICIAL_UPDATE_MANIFEST})), true),
            (Some(json!({"github_url":"https://github.com/customer/SAG-Wiki"})), false),
            (Some(json!({"github_url":"https://github.com/Zleap-AI/SAG-Wiki-fork"})), false),
            (Some(json!({"github_url":"https://github.com.example.org/Zleap-AI/SAG-Wiki"})), false),
            (Some(json!({"github_url":"https://github.com/Zleap-AI/SAG-Wiki/releases"})), false),
            (Some(json!({"website_url":"https://example.com/custom.json"})), false),
            (Some(json!({"source":"website","website_url":"https://example.com/custom.json"})), false),
            (Some(json!({"source":"website","website_url":OFFICIAL_UPDATE_MANIFEST})), false),
            (Some(json!({"source":"github","github_url":official,"website_url":"https://example.com/custom.json"})), false),
        ];
        for (previous, migrate) in cases {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("settings.sqlite");
            let store = Store::open(&path).unwrap();
            let mut preferences = json!({"language":"en", "theme":"dark", "retrieval_version":crate::sag2_v10::VERSION,
                "jev":{"url":"https://example.com/model"}, "future_preference":{"value":true}});
            if let Some(previous) = &previous { preferences["updates"] = previous.clone(); }
            store.connection().execute("UPDATE preferences SET value=? WHERE id=1", [preferences.to_string()]).unwrap();
            drop(store);

            let store = Store::open(&path).unwrap();
            let settings = store.settings().unwrap();
            let raw: String = store.connection().query_row("SELECT value FROM preferences WHERE id=1", [], |row| row.get(0)).unwrap();
            let mut raw: serde_json::Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(raw.as_object_mut().unwrap().remove("update_source_migrated"), Some(json!(true)));
            if migrate {
                assert!(settings.updates.follow_language);
                assert!(matches!(settings.updates.source, UpdateSource::Website));
                assert_eq!(settings.updates.website_url, OFFICIAL_UPDATE_MANIFEST);
                assert_eq!(settings.updates.github_url, previous.as_ref().and_then(|value| value["github_url"].as_str()).unwrap_or(official));
            } else {
                assert_eq!(raw["updates"], previous.unwrap());
                assert!(!settings.updates.follow_language);
                assert_eq!(matches!(settings.updates.source, UpdateSource::Website), raw["updates"]["source"] == "website");
            }
            raw.as_object_mut().unwrap().remove("updates");
            preferences.as_object_mut().unwrap().remove("updates");
            assert_eq!(raw, preferences);
            store.connection().execute_batch("CREATE TRIGGER forbid_repeat_migration BEFORE UPDATE ON preferences BEGIN SELECT RAISE(ABORT, 'migration repeated'); END;").unwrap();
            drop(store);
            assert_eq!(Store::open(&path).unwrap().settings().unwrap().updates.follow_language, migrate);
        }

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.sqlite");
        let store = Store::open(&path).unwrap();
        let mut settings = store.settings().unwrap();
        assert!(settings.updates.follow_language);
        assert_eq!(settings.updates.website_url, OFFICIAL_UPDATE_MANIFEST);
        settings.language = "en".into();
        store.save_settings(&settings).unwrap();
        assert!(store.settings().unwrap().updates.follow_language);
        // An older CLI rewrites preferences using only the fields it understands.
        store.connection().execute(
            "UPDATE preferences SET value=json_set(
                json_remove(value, '$.updates.follow_language', '$.update_source_migrated'),
                '$.jev.model', 'legacy-cli-model'
            ) WHERE id=1", [],
        ).unwrap();
        drop(store);

        let store = Store::open(&path).unwrap();
        let mut settings = store.settings().unwrap();
        assert!(settings.updates.follow_language, "the old CLI must not disable language-based updates");
        assert!(matches!(settings.updates.source, UpdateSource::Website));
        assert_eq!(settings.language, "en");
        assert_eq!(settings.jev.model, "legacy-cli-model");
        settings.updates = serde_json::from_value(json!({"source":"github","github_url":official})).unwrap();
        store.save_settings(&settings).unwrap();
        store.connection().execute_batch("CREATE TRIGGER forbid_extra_update BEFORE UPDATE ON preferences BEGIN SELECT RAISE(ABORT, 'unexpected write'); END;").unwrap();
        drop(store);
        let reopened = Store::open(&path).unwrap().settings().unwrap();
        assert!(matches!(reopened.updates.source, UpdateSource::Github));
        assert!(!reopened.updates.follow_language);
        assert_eq!(reopened.language, "en");
    }

    #[test]
    fn update_source_migration_reports_write_failure_without_marking_completion() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.sqlite");
        let store = Store::open(&path).unwrap();
        let old = r#"{"updates":{"source":"github"}}"#;
        store.connection().execute("UPDATE preferences SET value=? WHERE id=1", [old]).unwrap();
        store.connection().execute_batch("CREATE TRIGGER reject_migration BEFORE UPDATE ON preferences BEGIN SELECT RAISE(ABORT, 'migration blocked'); END;").unwrap();
        drop(store);
        let error = Store::open(&path).err().expect("failed migration must prevent startup");
        assert!(error.to_string().contains("无法保存更新源迁移结果"));
        assert!(format!("{error:#}").contains("migration blocked"));
        let saved: String = Connection::open(&path).unwrap().query_row("SELECT value FROM preferences WHERE id=1", [], |row| row.get(0)).unwrap();
        assert_eq!(saved, old);
    }

    #[test]
    fn interface_language_persists_and_old_settings_default_to_chinese() {
        let (_dir, store, _) = setup();
        let mut settings = store.settings().unwrap();
        assert_eq!(settings.language, "zh-CN");
        settings.language = "en".into();
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap().language, "en");
        for language in ["ja", "zh-TW", "ko", "es"] {
            settings.language = language.into();
            store.save_settings(&settings).unwrap();
            assert_eq!(store.settings().unwrap().language, language);
        }
        settings.language = "unsupported".into();
        assert!(store.save_settings(&settings).is_err());
        assert_eq!(store.settings().unwrap().language, "es");
        let mut legacy = serde_json::to_value(Settings::default()).unwrap();
        legacy.as_object_mut().unwrap().remove("language");
        let restored: Settings = serde_json::from_value(legacy).unwrap();
        assert_eq!(restored.language, "zh-CN");
    }
    #[test]
    fn model_headers_survive_settings_without_the_field_and_clear_when_empty() {
        let (_dir, store, _) = setup();
        let mut headers = std::collections::BTreeMap::new();
        headers.insert("x-opencode-session".to_string(), "sag-wiki".to_string());
        let mut settings = store.settings().unwrap();
        settings.answer.headers = Some(headers.clone());
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap().answer.headers, Some(headers.clone()));

        // An older client omits the field entirely; the stored map stays.
        let mut older = store.settings().unwrap();
        older.answer.headers = None;
        store.save_settings(&older).unwrap();
        assert_eq!(store.settings().unwrap().answer.headers, Some(headers));

        // The settings UI sends an explicit empty map when the user clears it.
        let mut cleared = store.settings().unwrap();
        cleared.answer.headers = Some(std::collections::BTreeMap::new());
        store.save_settings(&cleared).unwrap();
        assert_eq!(store.settings().unwrap().answer.headers, Some(std::collections::BTreeMap::new()));
    }
    #[test]
    fn search_summary_reference_count_defaults_to_ten_and_has_no_fixed_maximum() {
        let (dir, store, _) = setup();
        let mut settings = store.settings().unwrap();
        assert_eq!(settings.search_summary_sources, 10);
        for count in [1, 100, 100_000] {
            settings.search_summary_sources = count;
            store.save_settings(&settings).unwrap();
            assert_eq!(store.settings().unwrap().search_summary_sources, count);
        }
        let reopened = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        assert_eq!(reopened.settings().unwrap().search_summary_sources, 100_000);
        settings.search_summary_sources = 0;
        assert!(store.save_settings(&settings).is_err());
        let restored: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(restored.search_summary_sources, 10);
    }
    #[test]
    fn context_budget_above_128000_persists_without_an_upper_limit() {
        let (dir, store, _) = setup();
        let mut settings = store.settings().unwrap();
        for budget in [65_536, 0, 4096, 131_072, 200_000, 1_048_576] {
            settings.answer_context_tokens = budget;
            store.save_settings(&settings).unwrap();
            assert_eq!(store.settings().unwrap().answer_context_tokens, budget);
        }
        let reopened = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        assert_eq!(reopened.settings().unwrap().answer_context_tokens, 1_048_576);
        settings.answer_context_tokens = 4095;
        assert!(store.save_settings(&settings).is_err());
    }
    #[test]
    fn model_profiles_and_tool_limit_persist_and_validate() {
        let (_dir, store, _) = setup();
        let mut settings = store.settings().unwrap();
        assert_eq!(settings.max_tool_calls, 20);
        settings.mcp_servers.push(McpServer {
            id: "wiki".into(),
            name: "Wiki".into(),
            url: "https://example.com/mcp".into(),
            ..Default::default()
        });
        settings.model_profiles.insert(
            "first".into(),
            ModelProfile {
                system_prompt: "中文".into(),
                reasoning_effort: Some(ReasoningEffort::Low),
                sag2_enabled: false,
                markdown_writing_enabled: false,
                enabled_skills: vec![],
                mcp_servers: vec!["wiki".into()],
                mcp_tools: [("wiki".into(), vec!["read_wiki_structure".into()])].into(),
            },
        );
        settings
            .model_profiles
            .insert("second".into(), ModelProfile::default());
        settings.max_tool_calls = 7;
        store.save_settings(&settings).unwrap();
        let saved = store.settings().unwrap();
        assert_eq!(saved.max_tool_calls, 7);
        assert_eq!(saved.model_profiles["first"].system_prompt, "中文");
        assert_eq!(
            saved.model_profiles["first"].reasoning_effort,
            Some(ReasoningEffort::Low)
        );
        assert!(!saved.model_profiles["first"].sag2_enabled);
        assert!(!saved.model_profiles["first"].markdown_writing_enabled);
        assert!(saved.model_profiles["second"].markdown_writing_enabled);
        assert!(saved.model_profiles["second"].sag2_enabled);
        assert!(saved.model_profiles["second"].mcp_servers.is_empty());
        assert_eq!(
            saved.model_profiles["first"].mcp_tools["wiki"],
            vec!["read_wiki_structure"]
        );
        settings.max_tool_calls = 0;
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap().max_tool_calls, 0);
        settings.max_tool_calls = 101;
        assert!(store.save_settings(&settings).is_err());
        settings.max_tool_calls = 3;
        settings.mcp_servers.clear();
        assert!(store.save_settings(&settings).is_err());
        assert_eq!(store.settings().unwrap().max_tool_calls, 0);
    }
    #[test]
    fn conversation_pages_keep_history_separate_and_search_unloaded_answers() -> Result<()> {
        let (_dir, store, _) = setup();
        let message: Message = serde_json::from_value(serde_json::json!({
            "question":"原始问题", "answer":"内容", "evidence":[], "model":"test", "scope":[],
            "references":[], "status":"complete", "error":null, "retrieval_question":"secret"
        }))?;
        for i in 0..1002 {
            let mut turn = message.clone();
            turn.help = i == 1001;
            if i == 0 { turn.answer = "中文 Tracing".into(); }
            store.put_conversation(&Conversation {
                id: format!("c{i:04}"), title: format!("讨论 {i}"), updated: i / 2,
                deleted: i == 1000, messages: vec![turn],
            })?;
        }
        let first = store.conversation_page(false, 0, Some(30), None)?;
        assert_eq!(first.len(), 30);
        assert!(serde_json::to_value(&first[0])?.get("messages").is_none());
        let mut ids = Vec::new();
        for offset in (0..1000).step_by(30) {
            ids.extend(store.conversation_page(false, offset, Some(30), None)?.into_iter().map(|row| row.id));
        }
        assert_eq!(ids.len(), 1000);
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 1000);
        assert_eq!(store.conversation_page(true, 0, None, None)?.len(), 1);
        let found = store.conversation_page(false, 0, Some(30), Some("讨论 TRACING"))?;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].snippet.as_deref(), Some("原始问题\n中文 Tracing"));
        assert_eq!(store.conversation(&found[0].id)?.messages[0].answer, "中文 Tracing");
        assert!(store.conversation_page(false, 0, Some(30), Some("secret"))?.is_empty());
        store.set_conversations_deleted(&ids, true)?;
        assert!(store.conversation("c0000").is_err());
        assert!(store.conversation_page(false, 0, None, None)?.is_empty());
        store.set_conversations_deleted(&ids, false)?;
        assert_eq!(store.conversation_page(false, 0, None, None)?.len(), 1000);
        Ok(())
    }

    #[test]
    fn clearing_conversations_removes_hidden_history_and_database_log_bytes() {
        let (dir, store, _) = setup();
        let secret = "PURGE_HISTORY_PAYLOAD_7c9d4e";
        let message: Message = serde_json::from_value(serde_json::json!({
            "question": secret, "answer": secret, "reasoning": secret, "evidence": [],
            "model":"test", "scope":[], "references":[], "status":"complete",
            "error":secret, "retrieval_question":secret,
            "tool_calls":[{"id":"call", "query":secret, "source_count":0,"result":{"text":secret}}]
        })).unwrap();
        for (id, deleted) in [("visible", false), ("hidden", true)] {
            store.put_conversation(&Conversation {id:id.into(),title:secret.into(),messages:vec![message.clone()],updated:now(),deleted}).unwrap();
        }
        let settings = store.settings().unwrap();
        let roots = store.roots().unwrap();
        store.clear_conversations().unwrap();
        assert!(store.conversations().unwrap().is_empty());
        assert_eq!(store.connection().query_row("SELECT COUNT(*) FROM conversations",[],|row|row.get::<_,i64>(0)).unwrap(),0);
        for file in ["db.sqlite", "db.sqlite-wal"] {
            let path = dir.path().join("app").join(file);
            if path.exists() { assert!(!fs::read(path).unwrap().windows(secret.len()).any(|bytes|bytes==secret.as_bytes())); }
        }
        assert_eq!(store.roots().unwrap().len(), roots.len());
        assert_eq!(store.settings().unwrap().answer.model, settings.answer.model);
    }

    #[test]
    fn clearing_conversations_removes_tool_results() {
        let (_dir, store, _) = setup();
        let directory = store.docling.data_directory().join("tool-results").join("c1");
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("0123456789abcdef.json"), "result").unwrap();
        store.clear_conversations().unwrap();
        assert!(!directory.exists());
    }

    #[test]
    fn cleanup_tool_results_removes_expired_files() {
        let (_dir, store, _) = setup();
        let directory = store.docling.data_directory().join("tool-results").join("c1");
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("0123456789abcdef.json"), "result").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        store
            .cleanup_tool_results(std::time::Duration::from_millis(1))
            .unwrap();
        assert!(!directory.exists());
    }

    #[test]
    fn mcp_call_details_survive_history_storage() {
        let (_dir, store, _) = setup();
        let message:Message=serde_json::from_value(serde_json::json!({"question":"test","answer":"failed","evidence":[],"model":"test","scope":[],"references":[],"status":"complete","error":null,"retrieval_question":"test","tool_calls":[{"id":"tool-1","query":"{\"path\":\"sample.txt\"}","source_count":0,"server_name":"local","tool_name":"read","is_error":true,"denied":false,"result":{"isError":true,"content":[{"type":"text","text":"Missing: sample.txt"}]},"error":"Missing: sample.txt"}]})).unwrap();
        store
            .put_conversation(&Conversation {
                id: "mcp-history".into(),
                title: "MCP history".into(),
                messages: vec![message],
                updated: now(),
                deleted: false,
            })
            .unwrap();
        let history = store.conversations().unwrap();
        let record = &history[0].messages[0].tool_calls[0];
        assert_eq!(record.error.as_deref(), Some("Missing: sample.txt"));
        assert_eq!(
            record.result.as_ref().unwrap()["content"][0]["text"],
            "Missing: sample.txt"
        );
        let legacy: ToolCallRecord = serde_json::from_value(
            serde_json::json!({"id":"old","query":"query","source_count":0}),
        )
        .unwrap();
        assert!(legacy.result.is_none());
        assert!(legacy.error.is_none());
    }
    #[test]
    fn delete_and_restore_message_keeps_the_rest_of_the_conversation() {
        let (_dir, store, _) = setup();
        let message = Message {
            help: false,
            created_at: Some(1_792_368_300_000),
            question: "第一问".into(),
            answer: "第一答".into(),
            reasoning: String::new(),
            reasoning_blocks: vec![],
            evidence: vec![],
            model: "test".into(),
            scope: vec![],
            references: vec![],
            status: "complete".into(),
            error: None,
            retrieval_question: "第一问".into(),
            tool_calls: vec![],
            context: None,
            images: vec![],
            image_data: vec![],
            note_path: None,
        };
        let mut next = message.clone();
        next.question = "第二问".into();
        let original = Conversation {
            id: "message-test".into(),
            title: "保留的标题".into(),
            messages: vec![message, next.clone()],
            updated: now(),
            deleted: false,
        };
        store.put_conversation(&original).unwrap();
        let edited = store.replace_messages(&original.id, vec![next]).unwrap();
        assert_eq!(edited.title, original.title);
        assert_eq!(edited.messages.len(), 1);
        assert_eq!(edited.messages[0].question, "第二问");
        store
            .replace_messages(&original.id, original.messages)
            .unwrap();
        let restored = store.conversations().unwrap();
        assert_eq!(restored[0].messages.len(), 2);
        assert_eq!(restored[0].messages[0].answer, "第一答");
        assert_eq!(restored[0].messages[0].created_at, Some(1_792_368_300_000));
        assert!(store.replace_messages("missing", vec![]).is_err());
    }
    #[test]
    fn remove_never_deletes_source() {
        let (_d, s, n) = setup();
        let file = n.join("one.md");
        fs::write(&file, "# Heading\n\nRetained content").unwrap();
        s.scan(n.to_str().unwrap(), |_| {}).unwrap();
        s.remove_root(n.to_str().unwrap()).unwrap();
        assert_eq!(
            fs::read_to_string(file).unwrap(),
            "# Heading\n\nRetained content"
        );
        assert_eq!(s.chunk_count().unwrap(), 0);
    }
    #[test]
    fn preserves_no_change_bytes_and_crlf() {
        let (_d, s, n) = setup();
        let f = n.join("x.md");
        let bytes = b"\xef\xbb\xbf# Hello\r\n\r\nText\r\n";
        fs::write(&f, bytes).unwrap();
        let d = s.document(&f).unwrap();
        s.save_document(&f, &d.body, Some(&d.hash)).unwrap();
        assert_eq!(fs::read(&f).unwrap(), bytes);
        s.save_document(&f, "# Hello\n\nChanged\n", Some(&d.hash))
            .unwrap();
        assert_eq!(
            fs::read(&f).unwrap(),
            b"\xef\xbb\xbf# Hello\r\n\r\nChanged\r\n"
        );
    }
    #[test]
    fn conflict_and_duplicate_preserve_file() {
        let (_d, s, n) = setup();
        let f = n.join("x.md");
        fs::write(&f, "old").unwrap();
        let d = s.document(&f).unwrap();
        fs::write(&f, "external").unwrap();
        assert!(s.save_document(&f, "mine", Some(&d.hash)).is_err());
        assert!(s.save_document(&f, "mine", None).is_err());
        assert_eq!(fs::read_to_string(&f).unwrap(), "external");
    }
    #[test]
    fn cannot_read_sibling_prefix_or_save_outside() {
        let (d, s, n) = setup();
        let outside = d.path().join("notes2");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("x.md"), "private").unwrap();
        assert!(s.document(&outside.join("x.md")).is_err());
        assert!(s.save_document(&outside.join("new.md"), "x", None).is_err());
        assert!(s.save_document(&n.join("../escape.md"), "x", None).is_err());
    }
    #[test]
    fn parent_add_deduplicates_roots() {
        let (d, s, n) = setup();
        s.add_root(d.path()).unwrap();
        assert_eq!(s.roots().unwrap().len(), 1);
        s.add_root(&n).unwrap();
        assert_eq!(s.roots().unwrap().len(), 1);
    }
    #[test]
    fn range_filter_before_limit() {
        let (_d, s, n) = setup();
        let a = n.join("a");
        let b = n.join("b");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("one.md"), "unique matching term").unwrap();
        fs::write(b.join("two.md"), "unique matching term").unwrap();
        s.scan(n.to_str().unwrap(), |_| {}).unwrap();
        let hits = s
            .candidate_query(
                &text::match_query("unique"),
                None,
                &[path_text(&b).unwrap()],
                &[],
                &[],
                1,
            )
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert!(Path::new(&hits[0].path).starts_with(b));
    }
    #[test]
    fn local_search_returns_files_not_repeated_chunks_and_keeps_scope() {
        let (_d, s, n) = setup();
        let a = n.join("a");
        let b = n.join("b");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("many.md"), "octx alpha data\n\n".repeat(100)).unwrap();
        fs::write(a.join("single.md"), "octx beta").unwrap();
        fs::write(b.join("outside.md"), "octx").unwrap();
        for path in [a.join("many.md"), a.join("single.md"), b.join("outside.md")] {
            s.index_file(n.to_str().unwrap(), &path, 100).unwrap();
        }
        let hits = s
            .search_files("octx", &[path_text(&a).unwrap()], 100)
            .unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|c| Path::new(&c.path).starts_with(&a)));
        assert!(hits[0].bm25 <= hits[1].bm25);
        assert_eq!(
            s.search_files("octx", &[path_text(&b).unwrap()], 1)
                .unwrap()
                .len(),
            1
        );
        assert!(s.search_files("", &[], 100).unwrap().is_empty());
    }
    #[test]
    fn name_search_finds_unindexed_files_and_empty_directories_within_scope() {
        let (dir, store, root) = setup();
        let finance = root.join("finance");
        fs::create_dir_all(finance.join("BudgetArchive")).unwrap();
        fs::write(finance.join("budget-2026.zip"), []).unwrap();
        fs::write(root.join("budget-outside.zip"), []).unwrap();
        fs::write(root.join(".budget-hidden"), []).unwrap();
        fs::write(finance.join(".sagignore"), "budget-ignored.zip\n").unwrap();
        fs::write(finance.join("budget-ignored.zip"), []).unwrap();
        fs::write(dir.path().join("budget-unregistered.zip"), []).unwrap();
        let cancel = tokio_util::sync::CancellationToken::new();
        let scope = [path_text(&finance).unwrap()];
        let result = store.search_entries("uDGeT", &scope, 1, &cancel).unwrap();
        assert_eq!(result.pagination.total, 2);
        assert_eq!(result.entries.len(), 2);
        assert!(result.entries.iter().any(|item| item.name == "BudgetArchive" && item.directory));
        assert!(result.entries.iter().any(|item| item.name == "budget-2026.zip" && !item.directory));
        assert_eq!(store.search_entries("udget", &[], 1, &cancel).unwrap().entries.len(), 3);
        for number in 0..205 {
            fs::write(finance.join(format!("budget-page-{number:03}.zip")), []).unwrap();
        }
        let last = store.search_entries("udget", &[], 99, &cancel).unwrap();
        assert_eq!((last.pagination.total, last.pagination.page, last.pagination.page_size), (208, 11, 20));
        assert_eq!(last.entries.len(), 8);
        assert!(last.entries.iter().any(|entry| entry.name == "budget-page-204.zip"));
        let quick = store.search_quick_page("udget", &[], 11, &cancel).unwrap();
        assert_eq!(quick.pagination.total, 208);
        assert_eq!(quick.hits.len(), 8);
        cancel.cancel();
        assert!(store.search_entries("udget", &[], 1, &cancel).is_err());
    }
    #[test]
    fn quick_ranking_reuses_offsets_but_rereads_content_and_tracks_unindexed_names() {
        let (_dir, store, root) = setup();
        let file = root.join("plan.md");
        fs::write(&file, "uniqueneedle old value").unwrap();
        store.index_file(root.to_str().unwrap(), &file, 100).unwrap();
        let cancel = tokio_util::sync::CancellationToken::new();
        let search = || store.search_quick_page("uniqueneedle", &[], 1, &cancel).unwrap();
        assert_eq!(search().hits.len(), 1);
        let cached = || store.query_cache.lock().unwrap().quick.values().next().unwrap().clone();
        let first = cached();
        assert!(first.rows[0].0.as_ref().unwrap().content.is_empty());
        assert_eq!(search().hits.len(), 1);
        assert!(Arc::ptr_eq(&first, &cached()));
        fs::write(&file, "different content before reindex").unwrap();
        assert!(search().hits.is_empty());
        fs::write(&file, "uniqueneedle updated content").unwrap();
        store.index_file(root.to_str().unwrap(), &file, 100).unwrap();
        assert!(matches!(&search().hits[0], QuickSearchHit::Candidate(c) if c.content.contains("updated")));
        assert!(!Arc::ptr_eq(&first, &cached()));
        let image = root.join("uniqueneedle.png");
        fs::write(&image, []).unwrap();
        assert_eq!(search().hits.len(), 2);
        fs::remove_file(&image).unwrap();
        assert_eq!(search().hits.len(), 1);
        cancel.cancel();
        assert!(store.search_quick_page("uniqueneedle", &[], 1, &cancel).is_err());
    }

    #[test]
    fn search_quick_page_merges_names_and_content_before_pagination() {
        let (_dir, store, root) = setup();
        let directory = root.join("selected");
        fs::create_dir(&directory).unwrap();
        fs::create_dir(directory.join("budget")).unwrap();
        for id in 0..20 {
            fs::write(directory.join(format!("budget-{id:02}.zip")), []).unwrap();
        }
        let both = directory.join("budget-note.md");
        let body_only = directory.join("plan.md");
        let outside = root.join("outside.md");
        for path in [&both, &body_only, &outside] {
            fs::write(path, "A budget for next year.\n\nThe budget covers equipment.").unwrap();
            store.index_file(root.to_str().unwrap(), path, 100).unwrap();
        }
        let name_only = directory.join("budget-title-only.md");
        fs::write(&name_only, "# Equipment inventory\n\nChairs and desks.").unwrap();
        store.index_file(root.to_str().unwrap(), &name_only, 100).unwrap();
        let scope = [path_text(&directory).unwrap()];
        let cancel = tokio_util::sync::CancellationToken::new();
        let first = store.search_quick_page("budget", &scope, 1, &cancel).unwrap();
        assert_eq!(first.pagination.total, 24);
        assert_eq!(first.hits.len(), 20);
        let [QuickSearchHit::Candidate(a), QuickSearchHit::Candidate(b), ..] = &first.hits[..] else {
            panic!("expected the two content matches before the name matches");
        };
        assert_eq!(HashSet::from([Path::new(&a.path), Path::new(&b.path)]), HashSet::from([both.as_path(), body_only.as_path()]));
        assert!(a.content.contains("budget") && b.content.contains("budget") && a.bm25 <= b.bm25);
        assert!(matches!(&first.hits[2], QuickSearchHit::Entry(entry) if entry.directory && entry.name == "budget"));
        assert!(first.hits[2..].iter().all(|hit| matches!(hit, QuickSearchHit::Entry(_))));
        let second = store.search_quick_page("budget", &scope, 99, &cancel).unwrap();
        assert_eq!(second.pagination.page, 2);
        assert!(matches!(&second.hits[..], [
            QuickSearchHit::Entry(a), QuickSearchHit::Entry(b), QuickSearchHit::Entry(c), QuickSearchHit::Entry(d)
        ] if a.name == "budget-17.zip" && b.name == "budget-18.zip" && c.name == "budget-19.zip"
            && d.name == "budget-title-only.md"));
        fs::create_dir(directory.join("!!")).unwrap();
        let punctuation = store.search_quick_page("!!", &scope, 1, &cancel).unwrap();
        assert!(matches!(&punctuation.hits[..], [QuickSearchHit::Entry(entry)] if entry.name == "!!"));
        cancel.cancel();
        assert!(store.search_quick_page("budget", &scope, 1, &cancel).is_err());
    }

    #[test]
    fn fast_search_paginates_all_files_in_stable_order_and_keeps_scope() {
        let (_dir, store, root) = setup();
        let selected = root.join("selected");
        let other = root.join("other");
        fs::create_dir(&selected).unwrap();
        fs::create_dir(&other).unwrap();
        let content = "paginationmarker repeated matching paragraph.\n\n".repeat(8);
        for index in 0..235 {
            let path = if index < 123 { &selected } else { &other }.join(format!("{index:03}.md"));
            fs::write(&path, &content).unwrap();
            store.index_file(root.to_str().unwrap(), &path, 100).unwrap();
        }
        let expected=store.search_files("paginationmarker",&[],300).unwrap();
        assert_eq!(expected.len(),235);
        let mut actual=vec![];
        for page in 1..=12 {
            let (items,meta)=store.search_files_page("paginationmarker",&[],page,20).unwrap();
            assert_eq!((meta.total,meta.page,meta.page_size),(235,page,20));
            assert_eq!(items.len(),if page==12 {15} else {20});
            actual.extend(items);
        }
        assert_eq!(actual.iter().map(|c|c.id).collect::<Vec<_>>(),expected.iter().map(|c|c.id).collect::<Vec<_>>());
        assert_eq!(actual.iter().map(|c|&c.path).collect::<HashSet<_>>().len(),235);
        let (scoped,meta)=store.search_files_page("paginationmarker",&[path_text(&selected).unwrap()],7,20).unwrap();
        assert_eq!((meta.total,meta.page,scoped.len()),(123,7,3));
        assert!(scoped.iter().all(|c|Path::new(&c.path).starts_with(&selected)));
        let (last,meta)=store.search_files_page("paginationmarker",&[],99,20).unwrap();
        assert_eq!((meta.page,last.len()),(12,15));
        for c in &actual {assert_eq!(fs::read_to_string(&c.path).unwrap(),content);}
        let (empty,meta)=store.search_files_page("nohitmarker",&[],2,20).unwrap();
        assert!(empty.is_empty());assert_eq!((meta.total,meta.page),(0,1));
    }
    #[test]
    fn incremental_scan_and_explicit_recheck() {
        let (_d, s, n) = setup();
        let f = n.join("a.md");
        fs::write(&f, "first unique").unwrap();
        let root = n.to_str().unwrap();
        assert!(s.index_file(root, &f, 2200).unwrap());
        let version = s.version().unwrap();
        assert!(!s.index_file(root, &f, 2200).unwrap());
        s.verify_root(root).unwrap();
        assert!(!s.index_file(root, &f, 2200).unwrap());
        assert_eq!(s.version().unwrap(), version);
        fs::write(&f, "second different content").unwrap();
        assert!(s.index_file(root, &f, 2200).unwrap());
        assert!(s.version().unwrap() > version);
    }
    #[test]
    fn scan_synchronizes_modified_renamed_and_deleted_files() {
        let (_dir, store, root) = setup();
        let changed = root.join("changed.md");
        let untouched = root.join("untouched.txt");
        fs::write(&changed, "quartzbefore").unwrap();
        fs::write(&untouched, "Original unchanged content.\r\n").unwrap();
        let original = fs::read(&untouched).unwrap();
        let root_path = root.to_str().unwrap();
        store.scan(root_path, |_| {}).unwrap();
        let untouched_id = store.document(&untouched).unwrap().id;
        assert_eq!(store.search_files("quartzbefore", &[], 10).unwrap().len(), 1);

        fs::write(&changed, "berylafter with updated content").unwrap();
        store.scan(root_path, |_| {}).unwrap();
        assert!(store.search_files("quartzbefore", &[], 10).unwrap().is_empty());
        assert_eq!(store.search_files("berylafter", &[], 10).unwrap().len(), 1);

        let directory = root.join("nested");
        fs::create_dir(&directory).unwrap();
        let renamed = directory.join("renamed.md");
        fs::rename(&changed, &renamed).unwrap();
        store.scan(root_path, |_| {}).unwrap();
        let hits = store.search_files("berylafter", &[], 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, path_text(&renamed).unwrap());
        assert!(!store.files().unwrap().iter().any(|file| file.path == path_text(&changed).unwrap()));

        fs::remove_file(&renamed).unwrap();
        store.scan(root_path, |_| {}).unwrap();
        assert!(store.search_files("berylafter", &[], 10).unwrap().is_empty());
        assert_eq!(store.files().unwrap().len(), 1);
        assert_eq!(store.document(&untouched).unwrap().id, untouched_id);
        assert_eq!(fs::read(&untouched).unwrap(), original);
    }
    #[test]
    fn references_include_files_without_keyword_overlap() {
        let (_d, s, n) = setup();
        let f = n.join("a.md");
        fs::write(&f, "Only a completely different subject.").unwrap();
        s.scan(n.to_str().unwrap(), |_| {}).unwrap();
        let refs = vec![path_text(&f).unwrap()];
        let hits = s.reference_candidates(&refs, 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, refs[0]);
    }

    #[test]
    fn saved_partial_passages_have_ranking_statistics() {
        let (_dir, store, root) = setup();
        let path = root.join("partial.md");
        let source = "嵌套文件夹内容列表的第一行提供完整信息。";
        fs::write(&path, source).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        // A saved pre-fix index can start inside a continuous word.
        let span = text::Lines::new(source).span(source, "嵌套".len(), source.len());
        store.connection().execute("UPDATE chunks SET spans=?", [serde_json::to_string(&vec![span]).unwrap()]).unwrap();
        let mut candidates = store.reference_candidates(&[path_text(&path).unwrap()], 10).unwrap();
        assert_eq!(candidates[0].content, "文件夹内容列表的第一行提供完整信息。");
        candidates[0].score = 0.9;
        let corpus = crate::sag2_v10::Corpus::new(&store.retrieval_corpus(&[], &[]).unwrap()).unwrap();
        corpus.diversify(&mut candidates);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].score, 0.9);
    }

    #[test]
    fn title_cache_survives_restart_and_reuses_unchanged_names_within_scope() -> Result<()> {
        let (dir, store, root) = setup();
        let database = dir.path().join("app/db.sqlite");
        let path = root.join("Café.md");
        fs::write(&path, "alpha")?;
        fs::write(root.join("Cafe.md"), "beta")?;
        store.scan(root.to_str().unwrap(), |_| {})?;
        let selected = [path_text(&path)?];
        let cancel = tokio_util::sync::CancellationToken::new();
        let repair = |store: &Store, scope| -> Result<String> {
            let index = store.retrieval_titles_in_scope(scope, &[], &cancel)?;
            index.repair("cafe.md", |term| Ok(term == text::tokenize("Café.md").join(" ")))
        };
        let exact = SearchScope::Files(&selected);
        assert_eq!(repair(&store, exact)?, "café.md");
        assert_eq!(repair(&store, SearchScope::Paths(&[]))?, "cafe.md");
        drop(store);
        let store = Store::open(&database)?;
        store.connection().execute_batch("CREATE TEMP TRIGGER no_rewrite BEFORE INSERT ON retrieval_titles
            BEGIN SELECT RAISE(ABORT,'unchanged title rewritten'); END;")?;
        assert_eq!(repair(&store, exact)?, "café.md");
        fs::write(&path, "changed content")?;
        fs::remove_file(root.join("Cafe.md"))?;
        store.scan(root.to_str().unwrap(), |_| {})?;
        assert_eq!(repair(&store, SearchScope::Paths(&[]))?, "café.md");
        assert_eq!(store.connection().query_row("SELECT count(*) FROM retrieval_titles", [], |r| r.get::<_, usize>(0))?, 1);
        store.connection().execute_batch("DROP TABLE retrieval_titles")?;
        drop(store);
        let legacy = Store::open_read_only(&database)?;
        assert_eq!(repair(&legacy, exact)?, "café.md");
        Ok(())
    }

    #[test]
    fn retrieval_statistics_preserve_ranking_and_scope_and_upgrade_existing_indexes() {
        let (dir, store, root) = setup();
        let a = root.join("a");
        let b = root.join("b");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        let path = a.join("Café.md");
        fs::write(&path, "# 配置 → 检索\n嵌套文件夹内容列表的第一行提供完整信息。\nStraße CAFÉ alpha evidence.").unwrap();
        fs::write(b.join("other.md"), "alpha shared evidence. beta unique information.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let cancel = tokio_util::sync::CancellationToken::new();
        for scope in [vec![], vec![path_text(&a).unwrap()], vec![path_text(&b).unwrap()]] {
            let original = crate::sag2_v10::Corpus::new(&store.retrieval_corpus(&scope, &[]).unwrap()).unwrap();
            let cached = store.retrieval_statistics(&scope, &[], &cancel).unwrap();
            let mut expected = store.candidate_query(&text::match_query("alpha"), None, &scope, &[], &[], 100).unwrap();
            for candidate in &mut expected { candidate.score = 0.8; }
            let mut actual = expected.clone();
            original.diversify(&mut expected);
            cached.diversify(&mut actual);
            assert_eq!(serde_json::to_value(actual).unwrap(), serde_json::to_value(expected).unwrap());
        }
        // Simulate a pre-upgrade index, including a passage beginning inside a word.
        let source = fs::read_to_string(&path).unwrap();
        let start = source.find("文件夹").unwrap();
        let span = text::Lines::new(&source).span(&source, start, source.len());
        store.connection().execute("UPDATE chunks SET spans=? WHERE document_id=(SELECT id FROM documents WHERE path=?)", params![serde_json::to_string(&vec![span]).unwrap(), path_text(&path).unwrap()]).unwrap();
        store.connection().execute("DELETE FROM retrieval_vocabulary", []).unwrap();
        drop(store);
        let database = dir.path().join("app/db.sqlite");
        let store = Store::open(&database).unwrap();
        let corpus = store.retrieval_statistics(&[], &[], &cancel).unwrap();
        let mut candidates = store.reference_candidates(&[path_text(&path).unwrap()], 10).unwrap();
        candidates[0].score = 0.9;
        corpus.diversify(&mut candidates);
        let document_count: usize = store.connection().query_row("SELECT COUNT(*) FROM retrieval_vocabulary", [], |r| r.get(0)).unwrap();
        assert_eq!(document_count, 2);
        // The backfilled statistics must also survive a restart without original file reads.
        drop(store);
        fs::remove_file(&path).unwrap();
        let reopened = Store::open(&database).unwrap();
        reopened.retrieval_statistics(&[], &[], &cancel).unwrap();
    }

    #[test]
    fn plain_text_sentences_use_the_chunk_target() {
        let (_dir, store, root) = setup();
        let path = root.join("sentences.txt");
        fs::write(&path, "每个完整句子都需要保留。".repeat(100)).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let candidates = store.reference_candidates(&[path_text(&path).unwrap()], 100).unwrap();
        assert!(candidates.len() > 2);
        assert!(candidates.iter().all(|candidate| candidate.content.ends_with('。') && candidate.content.encode_utf16().count() <= 512));
    }

    #[test]
    fn source_code_and_partial_lines_round_trip_without_writes() {
        let (_d, s, n) = setup();
        let mut settings = s.settings().unwrap();
        settings.file_types.code = true;
        s.save_settings(&settings).unwrap();
        let source = format!(
            "# Python comment\r\n{}\r\nsecret_value = 1234\r\n",
            "variable = '文本'; ".repeat(600)
        );
        let f = n.join("module.py");
        fs::write(&f, &source).unwrap();
        s.scan(n.to_str().unwrap(), |_| {}).unwrap();
        assert!(s
            .entries(&n, true)
            .unwrap()
            .iter()
            .any(|e| e.name == "module.py"));
        let items = s
            .reference_candidates(&[path_text(&f).unwrap()], 100)
            .unwrap();
        assert!(items.len() > 2);
        for c in items {
            assert!(!c.source_spans.is_empty());
            assert_eq!(
                c.content,
                c.source_spans
                    .iter()
                    .map(|sp| &source[sp.start_byte..sp.end_byte])
                    .collect::<Vec<_>>()
                    .join("\n\n")
            );
        }
        assert!(s
            .save_document(&f, "replacement", Some(&hash(source.as_bytes())))
            .is_err());
        assert_eq!(fs::read_to_string(f).unwrap(), source);
    }
    #[test]
    fn empty_documents_remain_visible() {
        let (_d, s, n) = setup();
        fs::write(n.join("blank.md"), "").unwrap();
        s.scan(n.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(s.files().unwrap().len(), 1);
        assert_eq!(s.chunk_count().unwrap(), 0);
    }

    #[test]
    fn parallel_scan_preserves_rows_ranking_and_incremental_updates() {
        let (dir, serial, root) = setup();
        for i in 0..40 {
            fs::write(
                root.join(format!("{i:02}.md")),
                format!(
                    "# 文档 {i}\n\nAlpha evidence 中文。\n\n{}",
                    "Other facts. ".repeat(i + 1)
                ),
            )
            .unwrap();
        }
        let parallel = Store::open(&dir.path().join("parallel.sqlite")).unwrap();
        let root = root.to_str().unwrap();
        parallel.add_root(Path::new(root)).unwrap();
        let mut settings = Settings::default();
        settings.index_workers = 1;
        serial.save_settings(&settings).unwrap();
        settings.index_workers = 8;
        parallel.save_settings(&settings).unwrap();
        assert_eq!(serial.scan(root, |_| {}).unwrap(), 40);
        assert_eq!(parallel.scan(root, |_| {}).unwrap(), 40);
        for query in [
            "SELECT json_array(id,document_id,heading,ranges,start_line,end_line,spans) FROM chunks ORDER BY id",
            "SELECT json_array(term,col,doc,cnt) FROM chunk_vocab ORDER BY term,col",
        ] {
            let rows = |store: &Store| -> Vec<String> {
                store.connection().prepare(query).unwrap()
                    .query_map([], |row| row.get(0)).unwrap()
                    .collect::<rusqlite::Result<_>>().unwrap()
            };
            assert_eq!(rows(&serial), rows(&parallel));
        }
        let query = text::match_query("Alpha 中文 evidence");
        let left = serial
            .candidate_query(&query, None, &[], &[], &[], 100)
            .unwrap();
        let right = parallel
            .candidate_query(&query, None, &[], &[], &[], 100)
            .unwrap();
        assert_eq!(
            serde_json::to_value(left).unwrap(),
            serde_json::to_value(right).unwrap()
        );
        let version = parallel.version().unwrap();
        settings.index_workers = 14;
        parallel.save_settings(&settings).unwrap();
        parallel.scan(root, |_| {}).unwrap();
        assert_eq!(parallel.version().unwrap(), version);
        fs::write(Path::new(root).join("00.md"), "Changed alpha evidence").unwrap();
        parallel.scan(root, |_| {}).unwrap();
        assert_eq!(parallel.version().unwrap(), version + 1);
    }

    #[test]
    fn bounded_text_scan_commits_completed_files_before_preparing_the_whole_batch() {
        let (_dir, store, root) = setup();
        let mut settings = store.settings().unwrap();
        settings.index_workers = 1;
        store.save_settings(&settings).unwrap();
        for i in 0..40 {
            fs::write(root.join(format!("{i:02}.txt")), "incremental evidence.").unwrap();
        }
        let observed = std::cell::Cell::new(false);
        store.scan(root.to_str().unwrap(), |progress| {
            if progress.total == 40 && progress.count == INDEX_WRITE_BATCH_FILES {
                let written: usize = store.connection().query_row("SELECT COUNT(*) FROM documents", [], |row| row.get(0)).unwrap();
                assert_eq!(written, INDEX_WRITE_BATCH_FILES);
                observed.set(true);
            }
        }).unwrap();
        assert!(observed.get());
    }

    #[test]
    fn bounded_text_scan_commits_when_pending_results_fill_the_preparation_budget() {
        let (_dir, store, root) = setup();
        let mut settings = store.settings().unwrap();
        settings.runtime.text_preparation_mib = 64;
        settings.runtime.max_prepared_text_mib = 64;
        store.save_settings(&settings).unwrap();
        for i in 0..22 {
            fs::write(root.join(format!("{i:02}.txt")), "incremental evidence.").unwrap();
        }
        let observed = std::cell::Cell::new(false);
        assert_eq!(store.scan(root.to_str().unwrap(), |progress| {
            if progress.count == 20 {
                assert_eq!(store.files().unwrap().len(), 20);
                observed.set(true);
            }
        }).unwrap(), 22);
        assert!(observed.get());
        assert_eq!(*store.text_preparation.used.lock().unwrap(), 0);
    }

    #[test]
    fn failed_index_batch_keeps_its_old_index_and_resumes_after_reopen() {
        let (dir, store, root) = setup();
        let root = root.to_str().unwrap();
        let mut settings = store.settings().unwrap();
        settings.index_workers = 4;
        store.save_settings(&settings).unwrap();
        let total = INDEX_WRITE_BATCH_FILES + 6;
        for i in 0..total {
            fs::write(Path::new(root).join(format!("{i:02}.txt")), "refreshmarker").unwrap();
        }
        store.scan(root, |_| {}).unwrap();
        let version = store.version().unwrap();
        store.connection().execute_batch("
            INSERT INTO pending_search_refresh SELECT id FROM documents;
            CREATE TEMP TRIGGER fail_refresh BEFORE UPDATE ON documents
            WHEN (SELECT count(*) FROM pending_search_refresh) = 4
            BEGIN SELECT RAISE(ABORT, 'test batch write failure'); END;
        ").unwrap();

        let error = store.scan(root, |_| {}).unwrap_err();
        assert!(error.to_string().contains("test batch write failure"));
        let pending: usize = store.connection().query_row(
            "SELECT count(*) FROM pending_search_refresh", [], |row| row.get(0)
        ).unwrap();
        assert_eq!(pending, 6, "only the first batch should be committed");
        assert_eq!(store.version().unwrap(), version + INDEX_WRITE_BATCH_FILES as i64);
        assert_eq!(store.search_files("refreshmarker", &[], total).unwrap().len(), total);
        drop(store);

        let reopened = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        reopened.scan(root, |_| {}).unwrap();
        let pending: usize = reopened.connection().query_row(
            "SELECT count(*) FROM pending_search_refresh", [], |row| row.get(0)
        ).unwrap();
        assert_eq!(pending, 0);
        assert_eq!(reopened.version().unwrap(), version + total as i64);
        assert_eq!(reopened.search_files("refreshmarker", &[], total).unwrap().len(), total);
    }

    #[test]
    fn bounded_text_indexes_a_long_policy_title_with_many_paragraphs() {
        let (_dir, store, root) = setup();
        let path = root.join("customs-policy.md");
        let source = format!("# {}\r\n\r\n{}\r\ncustomsfinalmarker\r\n",
            "海关".repeat(332),
            "第十条 进出境旅客应当按照规定向海关如实申报。\r\n\r\n".repeat(2488));
        fs::write(&path, &source).unwrap();
        assert_eq!(store.scan(root.to_str().unwrap(), |_| {}).unwrap(), 1);
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        assert_eq!(store.search_files("customsfinalmarker", &[], 10).unwrap().len(), 1);
        assert_eq!(fs::read_to_string(path).unwrap(), source);
        assert_eq!(*store.text_preparation.used.lock().unwrap(), 0);
    }

    #[test]
    fn bounded_text_reserves_eight_small_files_and_queues_the_next() {
        let (_dir, _store, root) = setup();
        let path = root.join("small.md");
        fs::write(&path, "Short document.").unwrap();
        let reserved = preparation_reservation(&path);
        assert_eq!(reserved, 64 * 1024 * 1024);
        assert_eq!(TEXT_PREPARATION_BUDGET, 512 * 1024 * 1024);
        let budget = PreparationBudget::new(TEXT_PREPARATION_BUDGET);
        let mut permits: Vec<_> = (0..8).map(|_| budget.reserve(reserved, || false).unwrap()).collect();
        let (waiting_tx, waiting_rx) = std::sync::mpsc::channel();
        let (admitted_tx, admitted_rx) = std::sync::mpsc::channel();
        let pending = budget.clone();
        let worker = thread::spawn(move || {
            let announced = std::sync::atomic::AtomicBool::new(false);
            let permit = pending.reserve(reserved, || {
                if !announced.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    waiting_tx.send(()).unwrap();
                }
                false
            }).unwrap();
            admitted_tx.send(()).unwrap();
            permit
        });
        waiting_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(admitted_rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)));
        drop(permits.pop());
        admitted_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let last = worker.join().unwrap();
        assert_eq!(*budget.used.lock().unwrap(), TEXT_PREPARATION_BUDGET);
        drop(permits);
        drop(last);
        assert_eq!(*budget.used.lock().unwrap(), 0);
    }

    #[test]
    fn bounded_text_scan_retries_a_file_after_releasing_the_parallel_window() {
        let (_dir, store, root) = setup();
        let root_text = root.to_str().unwrap();
        let path = root.join("long-heading.md");
        let paragraph = format!("{}.\n\n", "ordinary searchable text ".repeat(12));
        let source = format!("# {}\n\n{}\nretryfinalmarker", "h".repeat(14500), paragraph.repeat(1250));
        fs::write(&path, &source).unwrap();
        for number in 0..7 {
            fs::write(root.join(format!("small-{number}.txt")), "small file").unwrap();
        }
        let runtime = store.runtime_settings();
        let reserved = preparation_reservation_with_runtime(&path, &runtime);
        assert_eq!(reserved, MIN_TEXT_PREPARATION_BYTES);
        let result = store.prepare_file_at_with_runtime(root_text, &path, &path, 512, true, reserved, &runtime);
        assert!(matches!(
            result.as_ref().err().and_then(|error| error.downcast_ref::<text::ResourceLimit>()),
            Some(text::ResourceLimit::Preparation(_))
        ));

        assert_eq!(store.scan(root_text, |_| {}).unwrap(), 8);
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        assert_eq!(store.search_files("retryfinalmarker", &[], 10).unwrap().len(), 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        assert_eq!(*store.text_preparation.used.lock().unwrap(), 0);

        let id = store.index_history().unwrap()[0].id;
        let raw = store.index_history_log(id).unwrap().raw.unwrap();
        let logs: Vec<sag_protocol::IndexFileLog> = raw.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        let attempts: Vec<_> = logs.iter().filter(|row| row.path == path.to_string_lossy()).collect();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].status, "completed");
    }

    #[test]
    fn bounded_text_resource_failure_preserves_the_previous_index_and_reports_an_issue() {
        let (_dir, store, root) = setup();
        let path = root.join("large.txt");
        fs::write(&path, "previous evidence marker.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let before: (i64, String, usize) = store.connection().query_row(
            "SELECT id,hash,(SELECT COUNT(*) FROM chunks WHERE document_id=documents.id) FROM documents WHERE path=?",
            [path.to_str().unwrap()], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        // A sparse file exercises the input limit without allocating oversized text.
        fs::File::create(&path).unwrap().set_len(MAX_TEXT_INPUT_BYTES as u64 + 1).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let state = &store.roots().unwrap()[0];
        assert_eq!(state.status, "partial");
        assert!(state.error.as_ref().unwrap().contains("资源上限"));
        let after: (i64, String, usize) = store.connection().query_row(
            "SELECT id,hash,(SELECT COUNT(*) FROM chunks WHERE document_id=documents.id) FROM documents WHERE path=?",
            [path.to_str().unwrap()], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        assert_eq!(after, before);
        fs::write(&path, "recovered bounded evidence.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        assert_eq!(store.search_files("recovered", &[], 10).unwrap().len(), 1);
    }

    #[test]
    fn bounded_text_resource_failure_is_recorded_as_failed_in_history() {
        let (_dir, store, root) = setup();
        let path = root.join("long.txt");
        fs::File::create(&path).unwrap().set_len(MAX_TEXT_INPUT_BYTES as u64 + 1).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let id = store.index_history().unwrap()[0].id;
        let raw = store.index_history_log(id).unwrap().raw.unwrap();
        let logs: Vec<sag_protocol::IndexFileLog> = raw.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].status, "failed");
        assert!(logs[0].error.as_ref().unwrap().contains("资源上限"));
    }

    #[test]
    fn bounded_text_decode_failure_preserves_the_previous_index() {
        let (_dir, store, root) = setup();
        let path = root.join("broken.txt");
        fs::write(&path, "previous evidence marker.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let before: (String, usize) = store.connection().query_row(
            "SELECT hash,(SELECT COUNT(*) FROM chunks WHERE document_id=documents.id) FROM documents WHERE path=?",
            [path.to_str().unwrap()], |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let after: Option<(String, usize)> = store.connection().query_row(
            "SELECT hash,(SELECT COUNT(*) FROM chunks WHERE document_id=documents.id) FROM documents WHERE path=?",
            [path.to_str().unwrap()], |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional().unwrap();
        assert_eq!(after, Some(before));
        assert_eq!(store.roots().unwrap()[0].status, "partial");
    }

    #[test]
    fn bounded_text_restoring_the_previous_source_clears_the_failure_issue() {
        let (_dir, store, root) = setup();
        let path = root.join("restored.txt");
        fs::write(&path, "original restore marker.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "partial");
        fs::write(&path, "original restore marker.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        assert_eq!(store.search_files("restore", &[], 10).unwrap().len(), 1);
    }

    #[test]
    fn bounded_text_input_cap_rejects_a_sparse_file_before_reading_it() {
        let (_dir, store, root) = setup();
        let path = root.join("too-large.txt");
        fs::File::create(&path).unwrap().set_len(MAX_TEXT_INPUT_BYTES as u64 + 1).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "partial");
        assert!(store.roots().unwrap()[0].error.as_ref().unwrap().contains("16 MiB"));
        assert_eq!(store.chunk_count().unwrap(), 0);
        assert_eq!(*store.text_preparation.used.lock().unwrap(), 0);
    }

    #[test]
    fn bounded_text_cancel_releases_the_window_and_keeps_only_committed_files() {
        let (_dir, store, root) = setup();
        let mut settings = store.settings().unwrap();
        settings.index_workers = 1;
        store.save_settings(&settings).unwrap();
        for i in 0..40 {
            fs::write(root.join(format!("{i:02}.txt")), "cancel bounded evidence.").unwrap();
        }
        let result = store.scan(root.to_str().unwrap(), |progress| {
            if progress.total == 40 && progress.count == INDEX_WRITE_BATCH_FILES { store.indexing.stop(); }
        });
        assert!(result.unwrap_err().to_string().contains("停止"));
        let written: usize = store.connection().query_row("SELECT COUNT(*) FROM documents", [], |row| row.get(0)).unwrap();
        assert_eq!(written, INDEX_WRITE_BATCH_FILES);
        assert_eq!(*store.text_preparation.used.lock().unwrap(), 0);
        let _permit = store.text_preparation.reserve(TEXT_PREPARATION_BUDGET, || false).unwrap();
    }

    #[test]
    fn bounded_text_writer_error_rolls_back_a_document_and_releases_the_budget() {
        let (_dir, store, root) = setup();
        let path = root.join("old.txt");
        fs::write(&path, "previous evidence.").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let before: (String, i64) = store.connection().query_row(
            "SELECT hash,(SELECT id FROM chunks WHERE document_id=documents.id LIMIT 1) FROM documents WHERE path=?",
            [path.to_str().unwrap()], |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        fs::write(&path, "replacement evidence.").unwrap();
        store.connection().execute_batch("CREATE TRIGGER reject_chunk BEFORE INSERT ON chunks BEGIN SELECT RAISE(ABORT,'controlled write failure'); END;").unwrap();
        assert!(store.scan(root.to_str().unwrap(), |_| {}).is_err());
        let after: (String, i64) = store.connection().query_row(
            "SELECT hash,(SELECT id FROM chunks WHERE document_id=documents.id LIMIT 1) FROM documents WHERE path=?",
            [path.to_str().unwrap()], |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        assert_eq!(after, before);
        assert_eq!(*store.text_preparation.used.lock().unwrap(), 0);
        store.connection().execute_batch("DROP TRIGGER reject_chunk;").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.search_files("replacement", &[], 10).unwrap().len(), 1);
    }

    #[test]
    fn bounded_text_budget_wait_is_cancellable_and_permits_release_on_error() {
        let budget = PreparationBudget::new(10);
        let first = budget.reserve(7, || false).unwrap();
        let result = budget.reserve(4, || true);
        assert!(result.is_err());
        assert_eq!(*budget.used.lock().unwrap(), 7);
        drop(first);
        let second = budget.reserve(10, || false).unwrap();
        assert_eq!(*budget.used.lock().unwrap(), 10);
        drop(second);
        assert_eq!(*budget.used.lock().unwrap(), 0);
    }

    #[test]
    fn parallel_queries_preserve_every_score_order_and_cache_only_metadata() {
        let (_dir, store, root) = setup();
        for i in 0..32 {
            fs::write(root.join(format!("{i:02}.txt")), format!(
                "anchor alpha {} marker{}", if i % 2 == 0 { "beta" } else { "gamma" }, i % 17
            )).unwrap();
        }
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let terms: Vec<String> = ["alpha".to_owned(), "beta".to_owned(), "gamma".to_owned()]
            .into_iter().chain((0..17).map(|i| format!("marker{i}")))
            .map(|term| text::quote(&term)).collect();
        let expression = terms.join(" OR ");
        let expected: Vec<_> = terms.iter().map(|term| {
            store.candidate_query(&expression, Some(term), &[], &[], &[2, 1], 10).unwrap()
        }).collect();
        store.query_cache.lock().unwrap().entries.clear();
        let actual = store.candidate_queries(&expression, &terms, &[], &[], &[1, 2], 10).unwrap();
        assert_eq!(serde_json::to_value(&actual).unwrap(), serde_json::to_value(&expected).unwrap());
        let hits_before = store.query_cache.lock().unwrap().hits;
        let repeated = store.candidate_queries(&expression, &terms, &[], &[], &[2, 1], 10).unwrap();
        assert_eq!(serde_json::to_value(repeated).unwrap(), serde_json::to_value(expected).unwrap());
        let cache = store.query_cache.lock().unwrap();
        assert_eq!(cache.hits - hits_before, terms.len());
        assert!(cache.entries.values().flatten().all(|candidate| candidate.content.is_empty()));
        drop(cache);
        assert!(store.candidate_queries("\"unterminated", &terms, &[], &[], &[], 10).is_err());
    }

    #[test]
    fn query_cache_distinguishes_scope_references_required_terms_and_limit() {
        let (_dir, store, root) = setup();
        let first = root.join("first.txt");
        let second = root.join("second.txt");
        fs::write(&first, "alpha common").unwrap();
        fs::write(&second, "beta common").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let expression = text::match_query("alpha beta common");
        let scope = vec![path_text(&first).unwrap()];
        let references = vec![path_text(&second).unwrap()];
        let all = store.candidate_query(&expression, None, &[], &[], &[], 100).unwrap();
        let one = store.candidate_query(&expression, None, &scope, &[], &[], 100).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].path, scope[0]);
        assert_eq!(store.candidate_query(&expression, None, &scope, &references, &[], 100).unwrap().len(), 2);
        assert_eq!(store.candidate_query(&expression, None, &[], &[], &[], 1).unwrap().len(), 1);
        assert_eq!(store.candidate_query(&expression, Some("\"alpha\""), &[], &[], &[], 100).unwrap().len(), 1);
        assert_eq!(store.candidate_query(&expression, None, &[], &[], &[all[0].id], 100).unwrap().len(), 1);
        let misses = store.query_cache.lock().unwrap().misses;
        let mut copy = store.candidate_query(&expression, None, &[], &[], &[], 100).unwrap();
        copy[0].bm25 = 12345.;
        assert_eq!(serde_json::to_value(store.candidate_query(&expression, None, &[], &[], &[], 100).unwrap()).unwrap(), serde_json::to_value(all).unwrap());
        assert_eq!(store.query_cache.lock().unwrap().misses, misses);
    }

    #[test]
    fn scoped_queries_keep_directory_boundaries_and_refresh_after_index_changes() {
        let (dir, store, root) = setup();
        let first = root.join("first.txt");
        fs::write(&first, "alpha evidence").unwrap();
        let root_path = path_text(&root).unwrap();
        store.scan(&root_path, |_| {}).unwrap();
        let scope = vec![root_path.clone()];
        let expression = text::match_query("alpha");
        let scoped = store.candidate_query(&expression, None, &scope, &[], &[], 10).unwrap();
        let all = store.candidate_query(&expression, None, &[], &[], &[], 10).unwrap();
        assert_eq!(serde_json::to_value(&scoped).unwrap(), serde_json::to_value(&all).unwrap());

        let sibling = root.with_file_name(format!("{}-other", root.file_name().unwrap().to_string_lossy()));
        fs::create_dir(&sibling).unwrap();
        let second = sibling.join("second.txt");
        fs::write(&second, "alpha outside evidence").unwrap();
        let writer = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        let sibling_path = writer.add_root(&sibling).unwrap();
        writer.scan(&sibling_path, |_| {}).unwrap();
        let only_first = store.candidate_query(&expression, None, &scope, &[], &[], 10).unwrap();
        assert_eq!(only_first.len(), 1);
        assert_eq!(only_first[0].path, path_text(&first).unwrap());
        let references = vec![path_text(&second).unwrap()];
        assert_eq!(store.candidate_query(&expression, None, &scope, &references, &[], 10).unwrap().len(), 2);

        let added = root.join("added.txt");
        fs::write(&added, "alpha added evidence").unwrap();
        writer.scan(&root_path, |_| {}).unwrap();
        assert_eq!(store.candidate_query(&expression, None, &scope, &[], &[], 10).unwrap().len(), 2);
        writer.remove_indexed(&path_text(&first).unwrap()).unwrap();
        let terms = vec![expression.clone()];
        let remaining = store.candidate_queries(&expression, &terms, &scope, &[], &[], 10).unwrap();
        assert_eq!(remaining[0].len(), 1);
        assert_eq!(remaining[0][0].path, path_text(&added).unwrap());
        let missing = vec![path_text(&root.join("missing")).unwrap()];
        assert!(!store.has_candidate_match(&expression, &missing, &[], &[]).unwrap());
        assert!(store.candidate_query(&expression, None, &missing, &[], &[], 10).unwrap().is_empty());
    }

    #[test]
    fn query_cache_refreshes_after_another_store_updates_or_removes_documents() {
        let (dir, store, root) = setup();
        let source = root.join("source.txt");
        fs::write(&source, "alpha original source").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let expression = text::match_query("alpha");
        assert_eq!(store.candidate_query(&expression, None, &[], &[], &[], 100).unwrap().len(), 1);
        fs::write(&source, "beta replacement source").unwrap();
        // Even a cache hit must validate the original file; a changed file is left out.
        assert!(store.candidate_query(&expression, None, &[], &[], &[], 100).unwrap().is_empty());
        let writer = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        writer.update_paths(root.to_str().unwrap(), &[source.clone()], |_| {}).unwrap();
        assert!(store.candidate_query(&expression, None, &[], &[], &[], 100).unwrap().is_empty());
        let beta = text::match_query("beta");
        assert_eq!(store.candidate_query(&beta, None, &[], &[], &[], 100).unwrap()[0].content, "beta replacement source");
        writer.remove_indexed(source.to_str().unwrap()).unwrap();
        assert!(store.candidate_query(&beta, None, &[], &[], &[], 100).unwrap().is_empty());
    }

    #[test]
    fn query_cache_is_bounded_and_older_readers_cannot_replace_newer_generation() {
        let mut cache = QueryCache::default();
        let mut key = CandidateQuery { scoped_rank: false, expression: "alpha".into(), required: None,
            scope: vec![], files_only: false, references: vec![], excluded: vec![], limit: 0 };
        for limit in 0..=QUERY_CACHE_ENTRIES {
            key.limit = limit;
            assert!(cache.get(1, &key).is_none());
            cache.insert(1, key.clone(), vec![]);
        }
        assert_eq!(cache.entries.len(), QUERY_CACHE_ENTRIES);
        key.limit = 0;
        assert!(!cache.entries.contains_key(&key));
        key.limit = 1;
        assert!(cache.get(1, &key).is_some());
        key.limit = QUERY_CACHE_ENTRIES + 1;
        cache.insert(1, key.clone(), vec![]);
        key.limit = 2;
        assert!(!cache.entries.contains_key(&key));
        cache.get(2, &key);
        cache.insert(2, key.clone(), vec![]);
        assert!(cache.get(1, &key).is_none());
        cache.insert(1, key, vec![]);
        assert_eq!(cache.version, Some(2));
        assert_eq!(cache.entries.len(), 1);
    }

    #[test]
    fn unchanged_events_skip_text_preparation_and_refresh_file_metadata() {
        let (_dir, store, root) = setup();
        let path = root.join("unchanged.md");
        fs::write(&path, "# Guide\nStable searchable content.").unwrap();
        store.index_file(root.to_str().unwrap(), &path, 512).unwrap();
        let version = store.version().unwrap();
        let modified = UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        fs::File::options().write(true).open(&path).unwrap()
            .set_times(fs::FileTimes::new().set_modified(modified)).unwrap();
        assert!(store.prepare_file(root.to_str().unwrap(), &path, 512, true).unwrap().is_none());
        let saved: i64 = store.connection().query_row(
            "SELECT mtime FROM documents WHERE path=?", [path_text(&path).unwrap()], |row| row.get(0),
        ).unwrap();
        assert_eq!(saved, 1_700_000_000_000_000_000);
        store.update_paths(root.to_str().unwrap(), &[path], |_| {}).unwrap();
        assert_eq!(store.version().unwrap(), version);
        assert_eq!(store.search_files("searchable", &[], 10).unwrap().len(), 1);
    }

    #[test]
    fn manual_reindex_checks_all_roots_and_preserves_unchanged_chunks() {
        let (dir, store, root) = setup();
        let other = dir.path().join("other");
        fs::create_dir(&other).unwrap();
        let other = other.canonicalize().unwrap();
        store.add_root(&other).unwrap();
        let stable = root.join("stable.md");
        let changed = other.join("changed.md");
        fs::write(&stable, "stablemarker original text").unwrap();
        fs::write(&changed, "beforemarker").unwrap();
        for path in [&root, &other] { store.scan(path.to_str().unwrap(), |_| {}).unwrap(); }
        let stable_chunk = store.search_files("stablemarker", &[], 10).unwrap()[0].id;
        let modified = fs::metadata(&changed).unwrap().modified().unwrap();
        fs::write(&changed, "afterxmarker").unwrap();
        std::fs::File::options().write(true).open(&changed).unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(modified)).unwrap();
        let roots = store.prepare_reindex().unwrap();
        assert_eq!(roots.len(), 2);
        assert!(store.roots().unwrap().iter().all(|root| root.status == "pending"));
        assert!(store.prepare_reindex().is_err());
        assert_eq!(store.search_files("stablemarker", &[], 10).unwrap()[0].id, stable_chunk);
        for (index, root) in roots.into_iter().enumerate() {
            crate::indexer::apply_request(&store, crate::indexer::IndexRequest::Scan { root, verify: true }, |_| {}).unwrap();
            if index == 0 { assert!(store.prepare_reindex().is_err()); }
        }
        assert!(store.roots().unwrap().iter().all(|root| root.status == "ready"));
        assert_eq!(store.search_files("stablemarker", &[], 10).unwrap()[0].id, stable_chunk);
        assert_eq!(store.search_files("afterxmarker", &[], 10).unwrap().len(), 1);
        assert_eq!(fs::read_to_string(&stable).unwrap(), "stablemarker original text");
        assert_eq!(fs::read_to_string(&changed).unwrap(), "afterxmarker");
        assert_eq!(store.prepare_reindex().unwrap().len(), 2);
    }

    #[test]
    fn file_type_choices_default_to_documents_and_update_only_selected_indexes() {
        let (dir, store, root) = setup();
        let root_path = root.to_str().unwrap();
        let defaults: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(defaults.file_types, FileTypes { markdown: true, text: true, code: false, config: false });
        let partial: Settings = serde_json::from_str(r#"{"file_types":{"code":true}}"#).unwrap();
        assert!(partial.file_types.code);
        assert!(partial.file_types.markdown && partial.file_types.text && !partial.file_types.config);

        let names = ["notes.md", "notes.rst", "main.py", "page.HTML", "Makefile", "settings.json"];
        for name in names {
            fs::write(root.join(name), format!("filetypemarker {name}")).unwrap();
        }
        store.scan(root_path, |_| {}).unwrap();
        assert_eq!(store.search_files("filetypemarker", &[], 20).unwrap().len(), 2);
        let note_id = store.document(&root.join("notes.md")).unwrap().id;
        let mut settings = store.settings().unwrap();
        settings.file_types.code = true;
        settings.file_types.config = true;
        store.save_settings(&settings).unwrap();
        store.scan(root_path, |_| {}).unwrap();
        assert_eq!(store.search_files("filetypemarker", &[], 20).unwrap().len(), 6);
        settings.file_types.code = false;
        store.save_settings(&settings).unwrap();
        store.scan(root_path, |_| {}).unwrap();
        assert_eq!(store.search_files("filetypemarker", &[], 20).unwrap().len(), 3);
        assert_eq!(store.document(&root.join("notes.md")).unwrap().id, note_id);
        assert_eq!(store.entries(&root, true).unwrap().len(), 6);
        for name in ["main.py", "page.HTML", "Makefile"] {
            assert!(!store.index_file(root_path, &root.join(name), 1000).unwrap());
            store.update_paths(root_path, &[root.join(name)], |_| {}).unwrap();
        }
        assert_eq!(store.files().unwrap().len(), 3);
        drop(store);
        let store = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        assert!(!store.settings().unwrap().file_types.code);
        assert!(store.settings().unwrap().file_types.config);
        settings.file_types.code = true;
        store.save_settings(&settings).unwrap();
        store.scan(root_path, |_| {}).unwrap();
        assert_eq!(store.search_files("filetypemarker", &[], 20).unwrap().len(), 6);
        assert_eq!(store.document(&root.join("notes.md")).unwrap().id, note_id);
        for name in names {
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), format!("filetypemarker {name}"));
        }
        settings.file_types = FileTypes { markdown: false, text: false, code: false, config: false };
        store.save_settings(&settings).unwrap();
        store.scan(root_path, |_| {}).unwrap();
        assert!(store.files().unwrap().is_empty());
        assert_eq!(store.entries(&root, true).unwrap().len(), 6);
    }

    #[test]
    fn index_worker_setting_defaults_persists_and_validates() {
        let (_dir, store, _) = setup();
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.index_workers, 8);
        settings.index_workers = 14;
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap().index_workers, 14);
        for workers in [0, 65] {
            settings.index_workers = workers;
            assert!(store.save_settings(&settings).is_err());
        }
    }

    #[test]
    fn rtf_search_uses_visible_text_and_exact_citations_without_changing_source() {
        let (_dir, store, root) = setup();
        let path = root.join("中文资料.RTF");
        let bytes = br"{\rtf1\ansi\ansicpg1252\uc1{\fonttbl{\f0 metadataonlyfont;}}{\info{\title metadataonlytitle}}\f0\b Release\b0\par \u26143?\u27827? rtfmarker LYRA-73492\par caf\'e9 \u-10179?\u-8704?}";
        fs::write(&path, bytes).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let results = store.search_files("rtfmarker", &[], 10).unwrap();
        assert_eq!(results.len(), 1);
        let doc = store.document(&path).unwrap();
        assert!(doc.body.contains("**Release**"));
        assert!(doc.body.contains("星河 rtfmarker LYRA-73492"));
        assert!(doc.body.contains("café 😀"));
        let hit = &results[0];
        assert_eq!(hit.content, hit.source_spans.iter().map(|s| &doc.body[s.start_byte..s.end_byte]).collect::<Vec<_>>().join("\n\n"));
        assert!(store.search_files("metadataonlytitle metadataonlyfont", &[], 10).unwrap().is_empty());
        assert!(store.save_document(&path, "do not write", Some(&doc.hash)).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn long_rtf_citations_and_incremental_changes_use_the_same_body() {
        let (_dir, store, root) = setup();
        let path = root.join("long.rtf");
        let original = format!("章节一\n{} rtfdeepmarker RELEASE-73492 {}\n章节二", "长段落😀。".repeat(1200), "结尾文字。".repeat(200));
        let encoded = original.encode_utf16().map(|unit| {
            if unit == 10 { "\\par\n".to_owned() } else { format!("\\u{}?", unit as i16) }
        }).collect::<String>();
        let bytes = format!("{{\\rtf1\\ansi\\uc1 {encoded}}}");
        fs::write(&path, &bytes).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let doc = store.document(&path).unwrap();
        assert!(doc.body.contains(original.lines().nth(1).unwrap()));
        let results = store.search_files("rtfdeepmarker", &[], 10).unwrap();
        assert_eq!(results.len(), 1);
        let hit = &results[0];
        assert!(hit.content.contains("RELEASE-73492"));
        for span in &hit.source_spans {
            assert_eq!(&doc.body[span.start_byte..span.end_byte], hit.content);
            assert_eq!(span.start_line, doc.body[..span.start_byte].bytes().filter(|byte| *byte == b'\n').count() + 1);
            let line_start = doc.body[..span.start_byte].rfind('\n').map_or(0, |index| index + 1);
            assert_eq!(span.start_column, doc.body[line_start..span.start_byte].chars().count() + 1);
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), bytes);

        fs::write(&path, br"{\rtf1\ansi updatedrtfmarker}").unwrap();
        store.update_paths(root.to_str().unwrap(), &[path.clone()], |_| {}).unwrap();
        assert!(store.search_files("rtfdeepmarker", &[], 10).unwrap().is_empty());
        assert_eq!(store.search_files("updatedrtfmarker", &[], 10).unwrap().len(), 1);
        let renamed = root.join("renamed.rtf");
        fs::rename(&path, &renamed).unwrap();
        store.update_paths(root.to_str().unwrap(), &[path, renamed.clone()], |_| {}).unwrap();
        assert_eq!(store.search_files("updatedrtfmarker", &[], 10).unwrap()[0].path, crate::docling::output_path(&root, &renamed).unwrap().to_str().unwrap());
        fs::remove_file(&renamed).unwrap();
        store.update_paths(root.to_str().unwrap(), &[renamed], |_| {}).unwrap();
        assert!(store.search_files("updatedrtfmarker", &[], 10).unwrap().is_empty());
    }

    #[test]
    fn encoded_documents_keep_search_previews_and_citations_aligned() {
        let (_dir, store, root) = setup();
        let cases = [
            (encoding_rs::UTF_16LE, "", "中文文档与原文引用，支持长段落。", true),
            (encoding_rs::UTF_16BE, "", "中文文档与原文引用，支持长段落。", true),
            (encoding_rs::GB18030, "", "中文文档与原文引用，支持长段落。", false),
            (encoding_rs::BIG5, "# coding: big5\n", "中文文件與原文引用，支援長段落。", false),
            (encoding_rs::SHIFT_JIS, "# coding: shift_jis\n", "日本語の文章と引用を正確に表示します。", false),
            (encoding_rs::WINDOWS_1252, "<meta charset=windows-1252>\n", "Résumé café déjà vu. ", false),
        ];
        for (i, (encoding, header, sentence, bom)) in cases.into_iter().enumerate() {
            let content = format!("{header}\n{}\n\nencodingmarker{i} {}", sentence.repeat(300), sentence.repeat(10));
            let bytes = if encoding == encoding_rs::UTF_16LE {
                [vec![0xff, 0xfe], content.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat()
            } else if encoding == encoding_rs::UTF_16BE {
                [vec![0xfe, 0xff], content.encode_utf16().flat_map(u16::to_be_bytes).collect()].concat()
            } else {
                let (bytes, _, errors) = encoding.encode(&content);
                assert!(!errors);
                assert!(!bom);
                bytes.into_owned()
            };
            let path = root.join(format!("encoded-{i}.txt"));
            fs::write(&path, &bytes).unwrap();
            store.scan(root.to_str().unwrap(), |_| {}).unwrap();
            assert_eq!(store.document(&path).unwrap().body, content, "{}", encoding.name());
            let results = store.search_files(&format!("encodingmarker{i}"), &[], 10).unwrap();
            let hit = results.iter().find(|hit| hit.path == path.to_str().unwrap()).unwrap();
            let cited = hit.source_spans.iter().map(|span| &content[span.start_byte..span.end_byte]).collect::<Vec<_>>().join("\n\n");
            assert_eq!(hit.content, cited);
            assert!(hit.content.contains(&format!("encodingmarker{i}")));
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn saving_encoded_markdown_preserves_encoding_and_rejects_unmappable_characters() {
        let (_dir, store, root) = setup();
        for (i, encoding) in [encoding_rs::UTF_16LE, encoding_rs::UTF_16BE, encoding_rs::BIG5].into_iter().enumerate() {
            let content = "# coding: big5\r\n\r\n原文內容\r\n";
            let bytes = if encoding == encoding_rs::UTF_16LE {
                [vec![0xff, 0xfe], content.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat()
            } else if encoding == encoding_rs::UTF_16BE {
                [vec![0xfe, 0xff], content.encode_utf16().flat_map(u16::to_be_bytes).collect()].concat()
            } else {
                encoding.encode(content).0.into_owned()
            };
            let path = root.join(format!("encoded-{i}.md"));
            fs::write(&path, &bytes).unwrap();
            let document = store.document(&path).unwrap();
            store.save_document(&path, content, Some(&document.hash)).unwrap();
            assert_eq!(fs::read(&path).unwrap(), bytes);
            let edited = content.replace("原文內容", "追加內容");
            let saved = store.save_document(&path, &edited, Some(&document.hash)).unwrap();
            assert_eq!(saved.body, edited);
            let output = fs::read(&path).unwrap();
            if encoding == encoding_rs::BIG5 {
                assert_eq!(output, encoding.encode(&edited).0.as_ref());
                assert!(store.save_document(&path, "# coding: big5\n😀", Some(&saved.hash)).is_err());
                assert_eq!(fs::read(&path).unwrap(), output);
            } else {
                assert_eq!(&output[..2], &bytes[..2]);
            }
        }
    }

    #[test]
    fn progress_counts_only_files_in_the_current_index_task() {
        let (_dir, store, root) = setup();
        let a = root.join("a.txt");
        let removed = root.join("removed.txt");
        fs::write(&a, "original").unwrap();
        fs::write(&removed, "removed").unwrap();
        let updates = std::cell::RefCell::new(Vec::new());
        store.scan(root.to_str().unwrap(), |p| updates.borrow_mut().push(p)).unwrap();
        assert_eq!(updates.borrow().first(), Some(&IndexProgress { count: 0, total: 2 }));
        assert_eq!(updates.borrow().last(), Some(&IndexProgress { count: 2, total: 2 }));
        fs::write(&a, "changedmarker").unwrap();
        fs::remove_file(&removed).unwrap();
        let sub = root.join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("first.txt"), "first").unwrap();
        fs::write(sub.join("second.txt"), "second").unwrap();
        fs::write(root.join("unrelated.txt"), "unrelatedmarker").unwrap();
        updates.borrow_mut().clear();
        store.update_paths(root.to_str().unwrap(), &[a, removed, sub], |p| updates.borrow_mut().push(p)).unwrap();
        let updates = updates.into_inner();
        assert_eq!(updates.first(), Some(&IndexProgress { count: 0, total: 4 }));
        assert_eq!(updates.last(), Some(&IndexProgress { count: 4, total: 4 }));
        assert!(updates.windows(2).all(|p| p[0].count <= p[1].count && p[0].total == p[1].total));
        assert!(store.search_files("unrelatedmarker", &[], 10).unwrap().is_empty());
    }

    #[test]
    fn hidden_subdirectories_are_skipped_in_scans_and_path_updates() {
        let (_dir, store, root) = setup();
        let hidden = root.join(".cache/nested");
        fs::create_dir_all(&hidden).unwrap();
        let hidden_file = hidden.join("secret.md");
        fs::write(&hidden_file, "hiddenmarker").unwrap();
        fs::write(root.join("visible.md"), "visiblemarker").unwrap();
        fs::write(root.join(".note.md"), "dotfilemarker").unwrap();
        let mut settings = store.settings().unwrap();
        settings.show_hidden = true;
        store.save_settings(&settings).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert!(store.search_files("hiddenmarker", &[], 10).unwrap().is_empty());
        assert_eq!(store.search_files("visiblemarker", &[], 10).unwrap().len(), 1);
        assert_eq!(store.search_files("dotfilemarker", &[], 10).unwrap().len(), 1);
        store.update_paths(root.to_str().unwrap(), &[hidden_file, root.join(".cache")], |_| {}).unwrap();
        assert!(store.search_files("hiddenmarker", &[], 10).unwrap().is_empty());
        let visible = root.join("visible");
        fs::rename(root.join(".cache"), &visible).unwrap();
        store.update_paths(root.to_str().unwrap(), &[root.join(".cache"), visible.clone()], |_| {}).unwrap();
        assert_eq!(store.search_files("hiddenmarker", &[], 10).unwrap().len(), 1);
        fs::rename(&visible, root.join(".cache")).unwrap();
        store.update_paths(root.to_str().unwrap(), &[visible, root.join(".cache")], |_| {}).unwrap();
        assert!(store.search_files("hiddenmarker", &[], 10).unwrap().is_empty());
    }

    #[test]
    fn adding_a_parent_removes_previously_indexed_hidden_subdirectories() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("files");
        let hidden = parent.join(".hidden");
        fs::create_dir_all(&hidden).unwrap();
        let source = hidden.join("source.md");
        fs::write(&source, "legacyhiddenmarker").unwrap();
        fs::write(hidden.join("broken.txt"), [0xff, 0xfe, 0x00]).unwrap();
        let store = Store::open(&dir.path().join("app/index.sqlite")).unwrap();
        let explicit_root = store.add_root(&hidden).unwrap();
        store.scan(&explicit_root, |_| {}).unwrap();
        assert_eq!(store.search_files("legacyhiddenmarker", &[], 10).unwrap().len(), 1);
        assert_eq!(store.roots().unwrap()[0].status, "partial");
        let parent_root = store.add_root(&parent).unwrap();
        store.scan(&parent_root, |_| {}).unwrap();
        assert!(store.search_files("legacyhiddenmarker", &[], 10).unwrap().is_empty());
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        assert!(store.roots().unwrap()[0].error.is_none());
        assert_eq!(fs::read_to_string(source).unwrap(), "legacyhiddenmarker");
    }

    #[test]
    fn parallel_scan_continues_after_invalid_document_and_tracks_recovery() {
        let (_dir, store, root) = setup();
        let path = root.join("broken.txt");
        let bytes = [0xff, 0xfe, 0x00];
        fs::write(&path, bytes).unwrap();
        for i in 0..270 {
            fs::write(root.join(format!("valid-{i:03}.txt")), format!("indexvalidmarker document {i}")).unwrap();
        }
        assert!(store.scan(root.to_str().unwrap(), |_| {}).is_ok());
        let state = &store.roots().unwrap()[0];
        assert_eq!(state.status, "partial");
        assert!(state.error.as_ref().unwrap().contains(path.to_str().unwrap()));
        assert!(state.error.as_ref().unwrap().contains("编码"));
        assert_eq!(store.search_files("indexvalidmarker", &[], 300).unwrap().len(), 270);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let other = root.join("later.txt");
        fs::write(&other, "latermarker").unwrap();
        store.update_paths(root.to_str().unwrap(), &[other], |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "partial");
        fs::write(&path, "recoveredmarker").unwrap();
        store.update_paths(root.to_str().unwrap(), &[path.clone()], |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        assert_eq!(store.search_files("recoveredmarker", &[], 10).unwrap().len(), 1);
        fs::write(&path, bytes).unwrap();
        store.update_paths(root.to_str().unwrap(), &[path.clone()], |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "partial");
        // A changed file is left out of results instead of failing the whole search,
        // and the reported total excludes it.
        let (hits, pagination) = store.search_files_page("recoveredmarker", &[], 1, 10).unwrap();
        assert!(hits.is_empty());
        assert_eq!(pagination.total, 0);
        fs::remove_file(&path).unwrap();
        store.update_paths(root.to_str().unwrap(), &[path], |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "ready");
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_subdirectory_is_reported_and_the_rest_of_the_folder_is_indexed() {
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc::geteuid() } == 0 { return; }
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let store = Store::open(&temp.path().join("index.sqlite")).unwrap();
        let root_text = store.add_root(&root).unwrap();
        fs::write(root.join("open.md"), "readablemarker").unwrap();
        let locked = root.join("locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("inside.md"), "lockedmarker").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let result = store.scan(&root_text, |_| {});
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        result.unwrap();
        assert_eq!(store.search_files("readablemarker", &[], 10).unwrap().len(), 1);
        let state = &store.roots().unwrap()[0];
        assert_eq!(state.status, "partial");
        assert!(state.error.as_ref().unwrap().contains("locked"), "{:?}", state.error);
        // Once the directory becomes readable again a rescan clears the issue.
        store.scan(&root_text, |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        assert_eq!(store.search_files("lockedmarker", &[], 10).unwrap().len(), 1);
    }
    #[cfg(unix)]
    #[test]
    fn an_unreadable_sagignore_never_widens_what_gets_indexed() {
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc::geteuid() } == 0 { return; }
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let store = Store::open(&temp.path().join("index.sqlite")).unwrap();
        let root_text = store.add_root(&root).unwrap();
        let private = root.join("private");
        fs::create_dir(&private).unwrap();
        fs::write(private.join("salary.md"), "salarymarker").unwrap();
        fs::write(private.join("notes.md"), "notesmarker").unwrap();
        let rules = private.join(".sagignore");
        fs::write(&rules, "salary.md\n").unwrap();
        store.scan(&root_text, |_| {}).unwrap();
        assert!(store.search_files("salarymarker", &[], 10).unwrap().is_empty());
        assert_eq!(store.search_files("notesmarker", &[], 10).unwrap().len(), 1);
        // The rules file becomes unreadable while the directory stays readable.
        fs::set_permissions(&rules, fs::Permissions::from_mode(0o000)).unwrap();
        let full = store.scan(&root_text, |_| {});
        let partial = store.update_paths(&root_text, &[private.join("salary.md")], |_| {});
        fs::set_permissions(&rules, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(full.is_err(), "a full scan must fail closed when a rules file cannot be read");
        assert!(partial.is_err(), "a targeted update must fail closed when a rules file cannot be read");
        assert!(store.search_files("salarymarker", &[], 10).unwrap().is_empty());
    }
    #[test]
    fn file_index_issues_persist_and_clear_when_the_directory_is_excluded() {
        let (dir, store, root) = setup();
        let mut settings = store.settings().unwrap();
        settings.file_types.code = true;
        store.save_settings(&settings).unwrap();
        let dependency = root.join("dependencies");
        fs::create_dir(&dependency).unwrap();
        let file = dependency.join("fixture.py");
        fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        drop(store);
        let store = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        assert!(store.roots().unwrap()[0].error.as_ref().unwrap().contains(file.to_str().unwrap()));
        let mut settings = store.settings().unwrap();
        settings.excluded.push("dependencies".into());
        store.save_settings(&settings).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        assert!(store.roots().unwrap()[0].error.is_none());
        assert_eq!(fs::read(file).unwrap(), [0xff, 0xfe, 0x00]);
    }

    #[test]
    fn database_errors_still_fail_the_indexing_task() {
        let (_dir, store, root) = setup();
        fs::write(root.join("valid.txt"), "valid text").unwrap();
        store.connection().execute("DROP TABLE documents", []).unwrap();
        assert!(store.scan(root.to_str().unwrap(), |_| {}).is_err());
        let db = store.connection();
        let status: String = db.query_row("SELECT status FROM roots", [], |row| row.get(0)).unwrap();
        assert_eq!(status, "error");
        let issues: i64 = db.query_row("SELECT COUNT(*) FROM index_issues", [], |row| row.get(0)).unwrap();
        assert_eq!(issues, 0);
    }

    #[test]
    fn external_index_does_not_store_original_or_tokenized_text() {
        let (_dir, store, root) = setup();
        let file = root.join("source.txt");
        let source = "External original text with searchable evidence.";
        fs::write(&file, source).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let db = store.connection();
        let has_body: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('documents') WHERE name='body')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!has_body);
        let stored_text: Option<String> = db
            .query_row("SELECT body FROM chunk_fts LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stored_text, None);
        drop(db);
        let hits = store
            .candidate_query(&text::match_query("searchable"), None, &[], &[], &[], 100)
            .unwrap();
        assert_eq!(hits[0].content, source);
    }

    #[test]
    fn html_image_data_never_enters_search_or_retrieval_vocabulary() {
        let (_dir, store, root) = setup();
        let mut settings = store.settings().unwrap();
        settings.file_types.code = true;
        store.save_settings(&settings).unwrap();
        let path = root.join("page.html");
        let source = "<h1>beforemarker</h1><img src=\"data:image/png;base64,imagepayloadmarker\" alt=\"图像说明\"><p>aftermarker 正常正文</p>";
        fs::write(&path, source).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert!(store.search_files("imagepayloadmarker", &[], 10).unwrap().is_empty());
        for query in ["beforemarker", "aftermarker", "正常正文", "图像说明"] {
            let hits = store.candidate_query(&text::match_query(query), None, &[], &[], &[], 10).unwrap();
            assert!(!hits.is_empty(), "missing {query}");
            assert!(hits.iter().all(|hit| !hit.content.contains("imagepayloadmarker")));
        }
        let vocabulary: String = store.connection().query_row("SELECT terms FROM retrieval_vocabulary", [], |row| row.get(0)).unwrap();
        assert!(!vocabulary.contains("imagepayloadmarker"));
        assert!(store.retrieval_corpus(&[], &[]).unwrap().iter().all(|(_, text)| !text.contains("imagepayloadmarker")));
        store.connection().execute("DELETE FROM retrieval_vocabulary", []).unwrap();
        store.retrieval_statistics(&[], &[], &tokio_util::sync::CancellationToken::new()).unwrap();
        let vocabulary: String = store.connection().query_row("SELECT terms FROM retrieval_vocabulary", [], |row| row.get(0)).unwrap();
        assert!(!vocabulary.contains("imagepayloadmarker"));
        assert_eq!(store.document(&path).unwrap().body, source);
        assert_eq!(fs::read_to_string(path).unwrap(), source);
    }

    #[test]
    fn embedded_resource_upgrade_reindexes_documents_once() {
        let (dir, store, root) = setup();
        let old_path = root.join("page.txt");
        let html_path = root.join("page.html");
        fs::write(&old_path, "<p>bodymarker</p><img src='data:image/png;base64,imagepayloadmarker'>").unwrap();
        fs::write(root.join("keep.txt"), "unaffectedmarker").unwrap();
        let mut settings = store.settings().unwrap();
        settings.file_types.code = true;
        settings.retrieval.chunk_chars = 900;
        store.save_settings(&settings).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.search_files("imagepayloadmarker", &[], 10).unwrap().len(), 1);
        let keep_id = store.search_files("unaffectedmarker", &[], 10).unwrap()[0].id;
        fs::rename(&old_path, &html_path).unwrap();
        store.connection().execute("UPDATE documents SET path=?,name='page.html' WHERE path=?", params![path_text(&html_path).unwrap(),path_text(&old_path).unwrap()]).unwrap();
        store.connection().pragma_update(None, "user_version", 7).unwrap();
        drop(store);
        let upgraded = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        assert!(upgraded.search_files("imagepayloadmarker", &[], 10).unwrap().is_empty());
        assert_eq!(upgraded.search_files("unaffectedmarker", &[], 10).unwrap()[0].id, keep_id);
        assert_eq!(upgraded.chunk_count().unwrap(), 1);
        assert_eq!(upgraded.settings().unwrap().retrieval.chunk_chars, 900);
        assert_eq!(upgraded.roots().unwrap()[0].status, "pending");
        upgraded.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(upgraded.search_files("bodymarker", &[], 10).unwrap().len(), 1);
        assert!(upgraded.search_files("imagepayloadmarker", &[], 10).unwrap().is_empty());
        let count = upgraded.chunk_count().unwrap();
        drop(upgraded);
        let reopened = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        assert_eq!(reopened.chunk_count().unwrap(), count);
        assert_eq!(reopened.roots().unwrap()[0].status, "ready");
    }

    #[test]
    fn figures_attach_to_converted_and_markdown_passages_inside_authorized_folders() {
        let (dir, store, root) = setup();
        let candidate = |path: &Path, content: &str, ranges: Vec<(usize, usize)>| Candidate {
            id: 1, document_id: 1, path: path.to_string_lossy().into_owned(), source_path: None, title: "t".into(), heading: String::new(),
            content: content.into(), start_line: 1, end_line: 1, source_ranges: ranges, source_spans: vec![],
            figures: vec![], bm25: 0., score: 0., previous_score: None, table_row: false, order: 0, hash: String::new(),
        };
        // A converted document lists the pictures that sit inside the cited lines.
        let output = root.join(".sag-converted/report.pdf.md");
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        let collector = crate::figures::FigureCollector::new(&output).unwrap();
        let id = collector.add_bytes(&crate::figures::test_png(300, 200, 1), "png", "趋势", Some(2)).unwrap().unwrap();
        let marked = format!("line one\n[图片：趋势]<!--sag-figure:{id}-->\nline three\nline four\n");
        fs::write(&output, collector.finalize(&marked).unwrap()).unwrap();
        crate::figures::publish(&output).unwrap();
        let mut near = candidate(&output, "line one", vec![(1, 3)]);
        store.attach_figures(&mut near);
        assert_eq!(near.figures.len(), 1);
        assert_eq!((near.figures[0].caption.as_str(), near.figures[0].page), ("趋势", Some(2)));
        let mut far = candidate(&output, "line four", vec![(4, 4)]);
        store.attach_figures(&mut far);
        assert!(far.figures.is_empty());
        // Bridge small internal gaps when the chunker omits a bare image line inside a passage.
        let mut bridged = candidate(&output, "line one\nline three", vec![(1, 1), (3, 3)]);
        store.attach_figures(&mut bridged);
        assert_eq!(bridged.figures.len(), 1);
        assert_eq!(bridged.figures[0].caption, "趋势");
        // Markdown names its own images; files outside the knowledge folders are dropped.
        fs::create_dir_all(root.join("img")).unwrap();
        fs::write(root.join("img/logo.png"), b"png").unwrap();
        fs::write(dir.path().join("outside.png"), b"png").unwrap();
        let guide = root.join("guide.md");
        let mut markdown = candidate(&guide, "![Logo](img/logo.png)\n![Outside](../outside.png)", vec![(1, 2)]);
        store.attach_figures(&mut markdown);
        assert_eq!(markdown.figures.len(), 1);
        assert_eq!(markdown.figures[0].caption, "Logo");
        let mut code = candidate(&root.join("main.rs"), "![Logo](img/logo.png)", vec![(1, 1)]);
        store.attach_figures(&mut code);
        assert!(code.figures.is_empty());
    }

    #[test]
    fn attach_figures_bridges_blank_line_padded_images_and_recovers_missing_manifest_entries() {
        let (_dir, store, root) = setup();
        let source_pdf = root.join("book.pdf");
        fs::write(&source_pdf, b"%PDF-1.4\n").unwrap();
        let converted_dir = root.join(".sag-converted");
        let assets = converted_dir.join(".sag-mineru-assets/deadbeef/images");
        fs::create_dir_all(&assets).unwrap();
        let fig1 = crate::figures::test_png(400, 300, 1);
        let fig2 = crate::figures::test_png(400, 300, 2);
        fs::write(assets.join("page_591_a.png"), &fig1).unwrap();
        fs::write(assets.join("page_591_b.png"), &fig2).unwrap();

        let output = converted_dir.join("book.pdf.md");
        // Write a partial manifest containing only fig1, omitting fig2 (simulating a truncated manifest).
        let collector = crate::figures::FigureCollector::new(&output).unwrap();
        let id1 = collector.add_bytes(&fig1, "png", "Figure 18.40a Bootstrapped inverter.", None).unwrap().unwrap();
        let marked = format!(
            concat!(
                "Figure 18.40a shows an NMOS bootstrapped inverter.\n",
                "\n",
                "![](.sag-mineru-assets/deadbeef/images/page_591_a.png)<!--sag-figure:{id1}-->\n",
                "\n",
                "(a) Bootstrapped inverter\n",
                "\n",
                "![](.sag-mineru-assets/deadbeef/images/page_591_b.png)\n",
                "\n",
                "Figure 18.40 NMOS drivers.\n",
            ),
            id1 = id1
        );
        let cleaned = collector.finalize(&marked).unwrap();
        fs::write(&output, &cleaned).unwrap();
        crate::figures::publish(&output).unwrap();
        // Register the conversion so authorize_image accepts .sag-mineru-assets under .sag-converted.
        let source_canonical = source_pdf.canonicalize().unwrap();
        let output_canonical = output.canonicalize().unwrap();
        store.connection().execute(
            "INSERT INTO conversions (source, root, source_hash, output, output_hash, valid, mtime, size) VALUES (?1, ?2, 's', ?3, 'o', 1, 0, 1)",
            params![path_text(&source_canonical).unwrap(), path_text(&root).unwrap(), path_text(&output_canonical).unwrap()],
        ).unwrap();

        // Chunker strips image lines, leaving a gap of 4 between text lines (1->5 and 5->9).
        let mut passage = Candidate {
            id: 1,
            document_id: 1,
            path: path_text(&output_canonical).unwrap(),
            source_path: Some(path_text(&source_canonical).unwrap()),
            title: "book.pdf.md".into(),
            heading: "NMOS Clock Driver".into(),
            content: "Figure 18.40a shows an NMOS bootstrapped inverter.\n\n(a) Bootstrapped inverter\n\nFigure 18.40 NMOS drivers.".into(),
            start_line: 1,
            end_line: 9,
            source_ranges: vec![(1, 1), (5, 5), (9, 9)],
            source_spans: vec![],
            figures: vec![],
            bm25: 0.,
            score: 0.,
            previous_score: None,
            table_row: false,
            order: 0,
            hash: String::new(),
        };
        store.attach_figures(&mut passage);
        assert_eq!(passage.figures.len(), 2, "both manifest and fallback figures attach without duplicates: {:?}", passage.figures);
        assert_eq!(passage.figures[0].caption, "Figure 18.40a Bootstrapped inverter.");
        assert_eq!(passage.figures[1].caption, "Figure 18.40 NMOS drivers.");

        // Real chunked plain Markdown also recovers its image even though chunking stripped the link.
        fs::create_dir_all(root.join("pics")).unwrap();
        fs::write(root.join("pics/driver.png"), &fig2).unwrap();
        let note = root.join("driver.md");
        fs::write(&note, "Intro paragraph.\n\n![Driver Schematic](pics/driver.png)\n\nClosing caption.\n").unwrap();
        let chunks = text::chunks_for_file(&fs::read_to_string(&note).unwrap(), 512, &note);
        assert!(!chunks[0].content.contains("pics/driver.png"), "chunker strips image destination");
        let mut md_candidate = Candidate {
            id: 2,
            document_id: 2,
            path: path_text(&note.canonicalize().unwrap()).unwrap(),
            source_path: None,
            title: "driver.md".into(),
            heading: String::new(),
            content: chunks[0].content.clone(),
            start_line: chunks[0].ranges.first().map_or(1, |r| r.0),
            end_line: chunks[0].ranges.last().map_or(1, |r| r.1),
            source_ranges: chunks[0].ranges.clone(),
            source_spans: vec![],
            figures: vec![],
            bm25: 0.,
            score: 0.,
            previous_score: None,
            table_row: false,
            order: 0,
            hash: String::new(),
        };
        store.attach_figures(&mut md_candidate);
        assert_eq!(md_candidate.figures.len(), 1);
        assert_eq!(md_candidate.figures[0].caption, "Driver Schematic");
    }

    #[test]
    fn reference_candidates_attach_figures_without_deadlocking() {
        let (dir, store, root) = setup();
        let output = root.join(".sag-converted/report.pdf.md");
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        let collector = crate::figures::FigureCollector::new(&output).unwrap();
        let id = collector
            .add_bytes(&crate::figures::test_png(300, 200, 1), "png", "趋势", Some(2))
            .unwrap()
            .unwrap();
        let marked = format!("line one\n[图片：趋势]<!--sag-figure:{id}-->\nline three\n");
        fs::write(&output, collector.finalize(&marked).unwrap()).unwrap();
        crate::figures::publish(&output).unwrap();
        let output_text = path_text(&output).unwrap();
        let body = fs::read(&output).unwrap();
        let digest = hash(&body);
        let size = body.len() as i64;
        {
            let connection = store.connection();
            connection.execute(
                "INSERT INTO documents (root,path,name,hash,mtime,size) VALUES (?,?,?,?,?,?)",
                params![path_text(&root).unwrap(), output_text, "report.pdf.md", digest, 0i64, size],
            ).unwrap();
            let document = connection.last_insert_rowid();
            connection.execute(
                "INSERT INTO chunks (document_id,heading,ranges,start_line,end_line,spans) VALUES (?,?,?,?,?,?)",
                params![document, "", "[[1,3]]", 1i64, 3i64, "[]"],
            ).unwrap();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            tx.send(store.reference_candidates(&[output_text], 10)).unwrap();
        });
        let result = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("reference_candidates deadlocked while attaching figures")
            .unwrap();
        worker.join().unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].figures.len(), 1);
        assert_eq!(result[0].figures[0].caption, "趋势");
        drop(dir);
    }

    #[test]
    fn search_hydrates_html_table_and_formula_with_original_source_spans() {
        let (_dir, store, root) = setup();
        let mut settings = store.settings().unwrap();
        settings.file_types.code = true;
        store.save_settings(&settings).unwrap();
        let row = "<tr><td><strong>tablemarker</strong></td><td>37</td></tr>";
        let html = format!("<h1>Report</h1><table><tr><th>Item</th><th>Count</th></tr>{row}</table>");
        fs::write(root.join("report.html"), &html).unwrap();
        let formula = format!("$$\n\\text{{formulastart}} + {}\n\n+ \\text{{formulaend}}\n$$", " x +".repeat(170));
        let markdown = format!("Before.\n\n{formula}\n\nAfter.");
        fs::write(root.join("formula.md"), &markdown).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();

        let tables = store.search_files("tablemarker", &[], 10).unwrap();
        assert_eq!(tables.len(), 1);
        let table = &tables[0];
        assert!(table.content.contains("<th>Count</th>"));
        assert!(table.content.contains(row));
        assert_eq!(text::source_content(&html, &table.source_spans), row);

        let formulas = store.search_files("formulaend", &[], 10).unwrap();
        assert_eq!(formulas.len(), 1);
        assert_eq!(formulas[0].content, formula);
        assert_eq!(text::source_content(&markdown, &formulas[0].source_spans), formula);
    }

    #[test]
    fn markdown_resource_upgrade_clears_old_payloads_and_keeps_original_files() {
        let (dir, store, root) = setup();
        let old_path = root.join("legacy.txt");
        let markdown_path = root.join("legacy.md");
        let body = "正文marker\n<svg><text>svgpayloadmarker</text></svg>\n![图片说明](data:image/png;base64,imagepayloadmarker)\n[附件](data:application/pdf;base64,attachmentpayloadmarker)";
        fs::write(&old_path, body).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(store.search_files("imagepayloadmarker", &[], 10).unwrap().len(), 1);
        fs::rename(&old_path, &markdown_path).unwrap();
        store.connection().execute("UPDATE documents SET path=?,name='legacy.md' WHERE path=?", params![path_text(&markdown_path).unwrap(),path_text(&old_path).unwrap()]).unwrap();
        store.connection().pragma_update(None, "user_version", 8).unwrap();
        drop(store);
        let upgraded = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        upgraded.scan(root.to_str().unwrap(), |_| {}).unwrap();
        for marker in ["imagepayloadmarker", "svgpayloadmarker", "attachmentpayloadmarker"] {
            assert!(upgraded.search_files(marker, &[], 10).unwrap().is_empty(), "retained {marker}");
            assert!(upgraded.candidate_query(&text::match_query(marker), None, &[], &[], &[], 10).unwrap().is_empty());
        }
        assert_eq!(upgraded.search_files("正文marker", &[], 10).unwrap().len(), 1);
        assert_eq!(fs::read_to_string(&markdown_path).unwrap(), body);
        let count = upgraded.chunk_count().unwrap();
        drop(upgraded);
        let reopened = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        assert_eq!(reopened.chunk_count().unwrap(), count);
        assert_eq!(reopened.roots().unwrap()[0].status, "ready");
    }

    #[test]
    fn external_index_checks_source_changes_and_reads_only_selected_files() {
        let (_dir, store, root) = setup();
        let best = root.join("best.txt");
        let other = root.join("other.txt");
        fs::write(&best, "needle needle needle").unwrap();
        fs::write(&other, format!("needle {}", "filler ".repeat(50))).unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let expression = text::match_query("needle");
        assert_eq!(
            store
                .candidate_query(&expression, None, &[], &[], &[], 1)
                .unwrap()[0]
                .path,
            path_text(&best).unwrap()
        );
        fs::remove_file(&other).unwrap();
        assert_eq!(
            store
                .candidate_query(&expression, None, &[], &[], &[], 1)
                .unwrap()
                .len(),
            1
        );
        // The removed file drops out of a wider query without failing it.
        assert_eq!(
            store
                .candidate_query(&expression, None, &[], &[], &[], 100)
                .unwrap()
                .len(),
            1
        );
        fs::write(&best, "modified needle").unwrap();
        assert!(store
            .candidate_query(&expression, None, &[], &[], &[], 1)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn legacy_index_migration_preserves_user_data_and_reindexes_sources() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("notes");
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let file = root.join("legacy.txt");
        let source = "Legacy document with migration evidence.";
        fs::write(&file, source).unwrap();
        let path = dir.path().join("legacy.sqlite");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(r#"CREATE TABLE roots(path TEXT PRIMARY KEY,name TEXT NOT NULL,status TEXT NOT NULL DEFAULT 'pending',error TEXT);
            CREATE TABLE documents(id INTEGER PRIMARY KEY AUTOINCREMENT,root TEXT NOT NULL,path TEXT UNIQUE NOT NULL,name TEXT NOT NULL,body TEXT NOT NULL,hash TEXT NOT NULL,mtime INTEGER NOT NULL,size INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE preferences(id INTEGER PRIMARY KEY CHECK(id=1),value TEXT NOT NULL);
            INSERT INTO preferences VALUES(1,'{"language":"en"}');
            CREATE TABLE conversations(id TEXT PRIMARY KEY,title TEXT NOT NULL,messages TEXT NOT NULL,updated INTEGER NOT NULL,deleted INTEGER NOT NULL DEFAULT 0);
            INSERT INTO conversations VALUES('kept','Saved conversation','[]',1,0);
            CREATE TABLE drafts(path TEXT PRIMARY KEY,value TEXT NOT NULL);
            PRAGMA user_version=3;"#).unwrap();
        old.execute(
            "INSERT INTO roots VALUES(?,'notes','ready',NULL)",
            [path_text(&root).unwrap()],
        )
        .unwrap();
        old.execute(
            "INSERT INTO documents VALUES(1,?,?,'legacy.txt',?,?,0,0)",
            params![
                path_text(&root).unwrap(),
                path_text(&file).unwrap(),
                source,
                hash(source.as_bytes())
            ],
        )
        .unwrap();
        let draft = Draft {
            path: path_text(&file).unwrap(),
            name: "legacy.txt".into(),
            body: "Unsaved changes".into(),
            hash: hash(source.as_bytes()),
            is_new: false,
        };
        old.execute(
            "INSERT INTO drafts VALUES(?,?)",
            params![draft.path, serde_json::to_string(&draft).unwrap()],
        )
        .unwrap();
        drop(old);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.settings().unwrap().language, "en");
        assert_eq!(
            store.conversations().unwrap()[0].title,
            "Saved conversation"
        );
        assert_eq!(store.drafts().unwrap()[0].body, "Unsaved changes");
        assert_eq!(store.files().unwrap()[0].path, path_text(&file).unwrap());
        assert_eq!(store.roots().unwrap()[0].status, "pending");
        assert_eq!(store.chunk_count().unwrap(), 0);
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert_eq!(
            store
                .candidate_query(&text::match_query("migration"), None, &[], &[], &[], 100)
                .unwrap()[0]
                .content,
            source
        );
        assert_eq!(fs::read_to_string(file).unwrap(), source);
        drop(store);
        let reopened = Store::open(&path).unwrap();
        assert!(reopened.chunk_count().unwrap() > 0);
        assert_eq!(reopened.roots().unwrap()[0].status, "ready");
    }

    fn mixed_scan_pdf(path: &std::path::Path) {
        use lopdf::{dictionary, Document, Object, Stream};
        let mut document = Document::with_version("1.5");
        let pages = document.new_object_id();
        let font = document.add_object(
            dictionary! {"Type"=>"Font", "Subtype"=>"Type1", "BaseFont"=>"Helvetica"},
        );
        let text = document.add_object(Stream::new(
            dictionary! {},
            b"BT /F1 12 Tf 20 30 Td (localbasictext) Tj ET".to_vec(),
        ));
        let text_page = document.add_object(dictionary! {
            "Type"=>"Page",
            "Parent"=>pages,
            "MediaBox"=>vec![0.into(),0.into(),200.into(),100.into()],
            "Contents"=>text,
            "Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}},
        });
        let blank_page = document.add_object(dictionary! {
            "Type"=>"Page",
            "Parent"=>pages,
            "MediaBox"=>vec![0.into(),0.into(),200.into(),100.into()],
            "Resources"=>dictionary!{},
        });
        document.objects.insert(
            pages,
            Object::Dictionary(dictionary! {
                "Type"=>"Pages",
                "Kids"=>vec![blank_page.into(), text_page.into()],
                "Count"=>2,
            }),
        );
        let catalog = document.add_object(dictionary! {"Type"=>"Catalog", "Pages"=>pages});
        document.trailer.set("Root", catalog);
        document.save(path).unwrap();
    }

    #[test]
    fn local_ocr_preserves_text_after_a_scanned_page() {
        use crate::conversion::local_ocr::{PageSource, PdfPageSource};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mixed.pdf");
        mixed_scan_pdf(&path);
        let pages = PdfPageSource::new(&path).unwrap().pages().unwrap();
        assert_eq!(pages.iter().map(|p| (p.page, p.needs_ocr)).collect::<Vec<_>>(), [(1, true), (2, false)]);
        assert!(pages[1].markdown.contains("localbasictext"));
    }

    #[test]
    fn local_ocr_auto_retries_an_off_failure_only_on_windows() {
        let _test_lock = crate::conversion::local_ocr::test_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("files");
        fs::create_dir(&root).unwrap();
        mixed_scan_pdf(&root.join("mixed.pdf"));
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let mut settings = store.settings().unwrap();
        settings.convert_other_formats = true;
        settings.conversion_formats = Some(vec!["pdf".into()]);
        settings.local_ocr = Some(sag_protocol::types::LocalOcr::Off);
        store.save_settings(&settings).unwrap();
        let key = store.add_root(&root).unwrap();
        store.scan_basic(&key, |_| {}).unwrap();
        assert!(!store
            .search_files("localbasictext", &[], 10)
            .unwrap()
            .is_empty());
        let _render = crate::conversion::local_ocr::set_test_render(|_| Ok(vec![1, 2, 3]));
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = calls.clone();
        let _guard = crate::conversion::local_ocr::set_test_recognizer(move |_| {
            counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok("localscanocr".into())
        });
        store.enhance(&key, |_| {}).unwrap();
        assert_eq!(store.files().unwrap()[0].index_status.as_deref(), Some("enhancement_failed"));
        settings.local_ocr = Some(sag_protocol::types::LocalOcr::Auto);
        store.save_settings(&settings).unwrap();
        store.scan_basic(&key, |_| {}).unwrap();
        store.enhance(&key, |_| {}).unwrap();
        if !cfg!(windows) {
            assert_eq!(store.files().unwrap()[0].index_status.as_deref(), Some("enhancement_failed"));
            assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 0);
            return;
        }
        drop(store);
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        store.scan_basic(&key, |_| {}).unwrap();
        assert_eq!(store.enhance(&key, |_| {}).unwrap(), 0);
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert!(!store
            .search_files("localscanocr", &[], 10)
            .unwrap()
            .is_empty());
        assert_eq!(
            store.files().unwrap()[0].index_status.as_deref(),
            Some("complete")
        );
    }

    #[cfg(unix)]
    #[test]
    fn local_ocr_cached_text_survives_restart_and_upgrades_only_on_explicit_reindex() {
        use std::os::unix::fs::PermissionsExt;
        let _test_lock = crate::conversion::local_ocr::test_lock();
        let (dir, store, root) = setup();
        let key = path_text(&root).unwrap();
        let source = root.join("mixed.pdf");
        mixed_scan_pdf(&source);
        store.scan_basic(&key, |_| {}).unwrap();

        // Seed the same owned Markdown and index record that the OCR worker publishes.
        let settings = store.settings().unwrap();
        let output = store.conversion_path(&root, &source, &settings).unwrap();
        let staged = tempfile::NamedTempFile::new_in(output.parent().unwrap()).unwrap().into_temp_path();
        fs::write(&staged, "localbasictext cachedocrtext").unwrap();
        let content = crate::docling::fingerprint(&source).unwrap();
        let cached = crate::conversion::local_ocr::source_hash(&content, &crate::conversion::local_ocr::identity());
        let previous = crate::docling::fingerprint(&output).unwrap();
        let stat = fs::metadata(&source).unwrap();
        let mtime = stat.modified().unwrap().duration_since(UNIX_EPOCH).unwrap().as_nanos() as i64;
        store.publish_converted_file(&key, &source, &cached, &content, (mtime, stat.len() as i64),
            &output, staged, Some(&previous), settings.retrieval.chunk_chars, &settings.runtime).unwrap();
        store.conversion_state(&path_text(&source).unwrap(), &key, "complete", None).unwrap();
        drop(store);
        let store = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        let has = |term| !store.search_files(term, &[], 10).unwrap().is_empty();
        store.scan_basic(&key, |_| {}).unwrap();
        assert_eq!(store.enhance(&key, |_| {}).unwrap(), 0);
        assert!(has("cachedocrtext"));
        store.prepare_reindex().unwrap();
        store.verify_root(&key).unwrap();
        store.scan(&key, |_| {}).unwrap();
        assert!(has("cachedocrtext"));

        let bin = dir.path().join("app/docling/bin");
        fs::create_dir_all(&bin).unwrap();
        let parser = bin.join("docling");
        fs::write(&parser, "#!/bin/sh\nwhile [ \"$1\" != '--output-file' ]; do shift; done\nprintf 'doclingupgradedtext' > \"$2\"\n").unwrap();
        fs::set_permissions(&parser, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(bin.parent().unwrap().join("ready"), "2.140.0").unwrap();
        store.scan(&key, |_| {}).unwrap();
        assert!(has("cachedocrtext"));
        assert!(!has("doclingupgradedtext"));
        store.prepare_reindex().unwrap();
        store.verify_root(&key).unwrap();
        store.scan_basic(&key, |_| {}).unwrap();
        assert!(has("cachedocrtext"));
        assert_eq!(store.enhance(&key, |_| {}).unwrap(), 1);
        assert!(has("doclingupgradedtext"));
        assert!(!has("cachedocrtext"));
    }

    #[test]
    fn local_ocr_off_keeps_the_existing_failure_path_and_basic_text() {
        let _test_lock = crate::conversion::local_ocr::test_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("files");
        fs::create_dir(&root).unwrap();
        mixed_scan_pdf(&root.join("mixed.pdf"));
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let mut settings = store.settings().unwrap();
        settings.convert_other_formats = true;
        settings.conversion_formats = Some(vec!["pdf".into()]);
        settings.local_ocr = Some(sag_protocol::types::LocalOcr::Off);
        store.save_settings(&settings).unwrap();
        let key = store.add_root(&root).unwrap();
        store.scan_basic(&key, |_| {}).unwrap();
        assert!(!store
            .search_files("localbasictext", &[], 10)
            .unwrap()
            .is_empty());
        let _render = crate::conversion::local_ocr::set_test_render(|_| {
            panic!("local OCR must not render when disabled")
        });
        let _guard = crate::conversion::local_ocr::set_test_recognizer(|_| {
            panic!("local OCR must not recognize when disabled")
        });
        store.enhance(&key, |_| {}).unwrap();
        assert_eq!(
            store.files().unwrap()[0].index_status.as_deref(),
            Some("enhancement_failed")
        );
        assert!(!store
            .search_files("localbasictext", &[], 10)
            .unwrap()
            .is_empty());
    }
}
