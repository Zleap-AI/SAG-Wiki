//! Statistics for deep retrieval over a strict subset of indexed documents.
use super::*;
use tokio_util::sync::CancellationToken;

pub(crate) struct ScopedStatistics {
    pub(super) version: i64,
    pub(super) documents: Arc<str>,
    pub(crate) chunks: usize,
    tokens: i64,
    ranges: Vec<(i64, i64)>,
    // Body-only expansion and all-column BM25 count different matching rows.
    counts: Mutex<IndexMap<String, usize>>,
}

pub(crate) struct ScopedRank<'a> {
    pub(super) corpus: &'a ScopedStatistics,
    pub(super) stats: Vec<u8>,
}

impl Store {
    pub(crate) fn scoped_statistics(
        &self,
        version: i64,
        scope: SearchScope<'_>,
        references: &[String],
        cancel: &CancellationToken,
    ) -> Result<Option<Arc<ScopedStatistics>>> {
        if scope.paths().is_empty() && !scope.files_only() {
            return Ok(None);
        }
        let mut slot = self.query_reader(0)?;
        let tx = slot.as_mut().unwrap().transaction()?;
        check_version(&tx, version)?;
        let Some(documents) = self.scope_document_ids(&tx, version, scope, references)? else {
            return Ok(None); // A selection covering the whole index uses native FTS5 stats.
        };
        {
            let mut cache = self.query_cache.lock().unwrap();
            if cache.refresh(version) {
                if let Some(stats) = cache.scoped.get(&documents) {
                    return Ok(Some(stats.clone()));
                }
            }
        }
        let stats = Arc::new(ScopedStatistics::load(
            &tx,
            version,
            documents.clone(),
            cancel,
        )?);
        tx.commit()?;
        let limit = self.runtime_settings().corpus_cache_entries;
        let mut cache = self.query_cache.lock().unwrap();
        if cache.version == Some(version) {
            cache.scoped.insert(documents, stats.clone());
            while cache.scoped.len() > limit {
                cache.scoped.shift_remove_index(0);
            }
        }
        Ok(Some(stats))
    }
}

fn check_version(db: &Connection, expected: i64) -> Result<()> {
    let actual: i64 = db.query_row("SELECT version FROM metadata WHERE id=1", [], |r| r.get(0))?;
    if actual != expected {
        bail!("索引已更新，请重新查询");
    }
    Ok(())
}

// Each range costs a separate FTS seek. Cap the number of seeks per phrase
// and switch to exact set filtering when edits fragment the selected rows.
const MAX_RANGES: usize = 8;
const MEMBERS: &str =
    "SELECT id FROM chunks WHERE document_id IN (SELECT value FROM json_each(?1))";

impl ScopedStatistics {
    fn load(
        db: &Connection,
        version: i64,
        documents: Arc<str>,
        cancel: &CancellationToken,
    ) -> Result<Self> {
        let mut query = db.prepare(&format!(
            "SELECT rowid,sag_tokens(chunk_fts) FROM chunk_fts WHERE rowid IN ({MEMBERS}) ORDER BY rowid"
        ))?;
        let mut rows = query.query([documents.as_ref()])?;
        let mut ranges: Vec<(i64, i64)> = Vec::new();
        let mut chunks = 0;
        let mut tokens = 0;
        while let Some(row) = rows.next()? {
            if cancel.is_cancelled() {
                bail!("已停止");
            }
            let id: i64 = row.get(0)?;
            chunks += 1;
            tokens += row.get::<_, i64>(1)?;
            let fragmented = ranges.len() > MAX_RANGES;
            match ranges.last_mut() {
                Some((_, end)) if id == *end + 1 => *end = id,
                _ if !fragmented => ranges.push((id, id)),
                _ => {}
            }
        }
        Ok(Self {
            version,
            documents,
            chunks,
            tokens,
            ranges,
            counts: Mutex::default(),
        })
    }

    fn count(&self, db: &Connection, expression: &str) -> Result<usize> {
        if self.ranges.len() > MAX_RANGES {
            let mut stmt = db.prepare_cached(&format!(
                "SELECT count(*) FROM chunk_fts WHERE chunk_fts MATCH ?2 AND +rowid IN ({MEMBERS})"
            ))?;
            return Ok(stmt.query_row(params![self.documents.as_ref(), expression], |r| r.get(0))?);
        }
        let mut stmt = db.prepare_cached(
            "SELECT count(*) FROM chunk_fts WHERE chunk_fts MATCH ?1 AND rowid BETWEEN ?2 AND ?3",
        )?;
        let mut count = 0;
        for &(lo, hi) in &self.ranges {
            count += stmt.query_row(params![expression, lo, hi], |r| r.get::<_, usize>(0))?;
        }
        Ok(count)
    }

    pub(crate) fn frequencies(
        &self,
        store: &Store,
        terms: &[String],
        body: bool,
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, usize>> {
        let mut results = HashMap::new();
        let mut missing = Vec::new();
        {
            let counts = self.counts.lock().unwrap();
            for term in terms {
                let quoted = text::quote(term);
                let expression = if body {
                    format!("body : {quoted}")
                } else {
                    quoted
                };
                if let Some(&count) = counts.get(&expression) {
                    results.insert(term.clone(), count);
                } else {
                    missing.push((term, expression));
                }
            }
        }
        if missing.is_empty() {
            return Ok(results);
        }
        let runtime = store.runtime_settings();
        let workers = missing.len().min(runtime.query_workers);
        let batches = thread::scope(|threads| {
            let handles: Vec<_> = (0..workers)
                .map(|worker| {
                    let missing = &missing;
                    threads.spawn(move || -> Result<Vec<_>> {
                        let mut slot = store.query_reader(worker)?;
                        let tx = slot.as_mut().unwrap().transaction()?;
                        check_version(&tx, self.version)?;
                        let mut batch = Vec::new();
                        for (term, expression) in missing.iter().skip(worker).step_by(workers) {
                            if cancel.is_cancelled() {
                                bail!("已停止");
                            }
                            batch.push((*term, expression, self.count(&tx, expression)?));
                        }
                        tx.commit()?;
                        Ok(batch)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("frequency worker panicked"))
                .collect::<Result<Vec<_>>>()
        })?;
        let mut counts = self.counts.lock().unwrap();
        for (term, expression, count) in batches.into_iter().flatten() {
            results.insert(term.clone(), count);
            counts.insert(expression.clone(), count);
        }
        let excess = counts.len().saturating_sub(runtime.query_cache_entries);
        counts.drain(..excess);
        Ok(results)
    }

    // Match sag_rank.c's blob layout and phrase order. The extra required
    // filter appended per expansion list must not contribute to its score.
    pub(crate) fn rank(
        &self,
        store: &Store,
        phrases: &[String],
        cancel: &CancellationToken,
    ) -> Result<ScopedRank<'_>> {
        let mut stats = Vec::new();
        if self.chunks > 0 {
            let counts = self.frequencies(store, phrases, false, cancel)?;
            let total = self.chunks as f64;
            stats.extend_from_slice(&(self.tokens as f64 / total).to_ne_bytes());
            for phrase in phrases {
                let hits = counts[phrase] as f64;
                let idf = ((total - hits + 0.5) / (hits + 0.5)).ln();
                let weight = if idf <= 0.0 { 1e-6 } else { idf };
                stats.extend_from_slice(&weight.to_ne_bytes());
            }
        }
        Ok(ScopedRank {
            corpus: self,
            stats,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragmented_selection_counts_phrases_once_and_separates_fields() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store::open(&tmp.path().join("index.sqlite"))?;
        let root = tmp.path().join("docs");
        fs::create_dir(&root)?;
        let root = store.add_root(&root)?;
        let mut files = vec![];
        for n in 0..(MAX_RANGES + 2) * 2 {
            let path = Path::new(&root).join(if n == 2 {
                "new york.txt".to_string()
            } else {
                format!("{n}.txt")
            });
            // Each new file appends one chunk. Only every other one is selected.
            let body = match n {
                0 => "New York and New York",
                2 => "London",
                _ if n % 2 == 0 => "York New",
                _ => "New York",
            };
            fs::write(&path, body)?;
            store.update_paths(&root, std::slice::from_ref(&path), |_| {})?;
            if n % 2 == 0 {
                files.push(path_text(&path)?);
            }
        }
        let version = store.version()?;
        let cancel = CancellationToken::new();
        let selected = SearchScope::Files(&files);
        let stats = store
            .scoped_statistics(version, selected, &[], &cancel)?
            .unwrap();
        assert!(stats.ranges.len() > MAX_RANGES);
        assert_eq!(stats.chunks, files.len());
        let terms = ["new york".to_string()];
        assert_eq!(
            stats.frequencies(&store, &terms, false, &cancel)?["new york"],
            2
        );
        assert_eq!(
            stats.frequencies(&store, &terms, true, &cancel)?["new york"],
            1
        );
        let cached = store
            .scoped_statistics(version, selected, &[], &cancel)?
            .unwrap();
        assert!(Arc::ptr_eq(&stats, &cached));
        let rank = stats.rank(&store, &terms, &cancel)?;
        store.remove_indexed(&files[0])?;
        assert!(store
            .candidate_query_with_rank("\"new york\"", None, selected, &[], &[], 10, Some(&rank))
            .is_err());
        Ok(())
    }
}
