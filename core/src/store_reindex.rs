//! Explicit reindex of selected files, healthy or not.
//!
//! A watcher event or a scan reuses an unchanged document, and a conversion is
//! reused while its cached identity still matches. Reindexing one file asks for
//! the work to happen again: the indexed text is rebuilt and a converted source
//! is parsed again with the current parser settings.
use super::*;
use std::collections::BTreeMap;

impl Store {
    /// Groups the requested files by their registered root and marks those roots
    /// pending. Fails while indexing is paused or another task is running, the
    /// same way an explicit folder reindex does.
    pub fn prepare_file_reindex(&self, paths: &[PathBuf]) -> Result<Vec<(String, Vec<PathBuf>)>> {
        if paths.is_empty() {
            bail!("请选择要重新索引的文件")
        }
        if self.indexing.status().paused {
            bail!("索引已暂停，请先继续索引")
        }
        if !self.indexing.status().tasks.is_empty() {
            bail!("正在索引，请等待当前任务完成")
        }
        let settings = self.settings()?;
        let roots = self.roots()?;
        let mut groups = BTreeMap::<String, Vec<PathBuf>>::new();
        for path in paths {
            let root = roots
                .iter()
                .filter(|root| path.starts_with(&root.path))
                .max_by_key(|root| root.path.len())
                .map(|root| root.path.clone())
                .with_context(|| format!("文件不在知识库中：{}", path.display()))?;
            if path == Path::new(&root) {
                bail!("只能重新索引知识库中的文件");
            }
            let metadata = fs::symlink_metadata(path)
                .with_context(|| format!("文件不可用：{}", path.display()))?;
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                bail!("只能重新索引知识库中的文件：{}", path.display());
            }
            let excluded = self.index_exclusions(Path::new(&root))?;
            let mut rules = crate::folder_index::Rules::new(Path::new(&root), &settings)?;
            let mut ignore = ignore_rules::matcher(Path::new(&root));
            let options = rules.file(path)?;
            let eligible = path.canonicalize()?.starts_with(&root)
                && !excluded.iter().any(|directory| path.starts_with(directory))
                && !path.strip_prefix(&root)?.components().any(|part| {
                    settings
                        .excluded
                        .iter()
                        .any(|name| part.as_os_str() == name.as_str())
                })
                && !text::in_hidden_directory(Path::new(&root), path, false)
                && !ignore_rules::is_ignored(&mut ignore, path, false)?;
            if !eligible {
                bail!("该文件不在索引范围内：{}", path.display());
            }
            let convertible = crate::conversion::should_convert(path, options, &settings)
                && !crate::docling::is_pem_key(path)?;
            if !convertible && !Self::indexable_path(path, options, &settings) {
                bail!("该文件类型不在索引范围内：{}", path.display());
            }
            let group = groups.entry(root).or_default();
            if !group.contains(path) {
                group.push(path.clone());
            }
        }
        let mut db = self.connection();
        let tx = db.transaction()?;
        let busy: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM roots WHERE status IN ('pending','indexing'))",
            [],
            |row| row.get(0),
        )?;
        if busy {
            bail!("正在索引，请等待当前任务完成")
        }
        for root in groups.keys() {
            tx.execute("UPDATE roots SET status='pending' WHERE path=?", [root])?;
        }
        tx.commit()?;
        Ok(groups.into_iter().collect())
    }

    pub fn reindex_files(
        &self,
        root: &str,
        paths: &[PathBuf],
        progress: impl Fn(IndexProgress),
    ) -> Result<usize> {
        self.reindex_files_mode(root, paths, true, progress)
    }

    pub(crate) fn reindex_files_basic(
        &self,
        root: &str,
        paths: &[PathBuf],
        progress: impl Fn(IndexProgress),
    ) -> Result<usize> {
        self.reindex_files_mode(root, paths, false, progress)
    }

    fn reindex_files_mode(
        &self,
        root: &str,
        paths: &[PathBuf],
        enhance: bool,
        progress: impl Fn(IndexProgress),
    ) -> Result<usize> {
        let _storage = self.conversion_storage_access.read().unwrap();
        if !self.begin_indexing(root)? {
            return Ok(0);
        }
        let started_at = now();
        self.indexing.begin(root);
        let result = self.indexing.checkpoint_root(root).and_then(|_| {
            self.reindex_inner(root, paths, enhance, |p| {
                self.indexing.progress(root, p.count, p.total);
                progress(p);
            })
        });
        match &result {
            Ok(_) => self.finish_indexing(root)?,
            Err(error) if !self.indexing.cancelled(root) => {
                self.root_status(root, "error", Some(&error.to_string()))?
            }
            Err(_) => {}
        }
        let saved = self.record_index_history(root, started_at);
        self.indexing.finish(root);
        self.reconcile_finished_root(root)?;
        saved?;
        result
    }

    fn reindex_inner(
        &self,
        root: &str,
        paths: &[PathBuf],
        enhance: bool,
        progress: impl Fn(IndexProgress),
    ) -> Result<usize> {
        let settings = self.settings()?;
        if !Path::new(root).is_dir() {
            bail!("文件夹不可用，请检查磁盘或重新添加")
        }
        let mut rules = crate::folder_index::Rules::new(Path::new(root), &settings)?;
        let excluded = self.index_exclusions(Path::new(root))?;
        let mut ignore = ignore_rules::matcher(Path::new(root));
        let mut sources = vec![];
        let mut native = vec![];
        for path in paths {
            self.indexing.checkpoint_root(root)?;
            if !path.starts_with(root) || path == Path::new(root) {
                bail!("只能重新索引知识库中的文件");
            }
            let metadata = fs::symlink_metadata(path)
                .with_context(|| format!("文件不可用：{}", path.display()))?;
            let options = rules.file(path)?;
            let eligible = metadata.is_file()
                && !metadata.file_type().is_symlink()
                && path.canonicalize()?.starts_with(root)
                && !excluded.iter().any(|directory| path.starts_with(directory))
                && !path.strip_prefix(root)?.components().any(|part| {
                    settings
                        .excluded
                        .iter()
                        .any(|name| part.as_os_str() == name.as_str())
                })
                && !text::in_hidden_directory(Path::new(root), path, false)
                && !ignore_rules::is_ignored(&mut ignore, path, false)?;
            if !eligible {
                bail!("该文件不在索引范围内：{}", path.display());
            }
            if crate::conversion::should_convert(path, options, &settings)
                && !crate::docling::is_pem_key(path)?
            {
                let source = path_text(path)?;
                let mut db = self.connection();
                let tx = db.transaction()?;
                // Clear source_hash alongside valid=0 so convert_sources does not
                // treat this as a scope-toggle restore when parser settings are
                // unchanged; output_hash stays intact to protect manual edits.
                // Hosted task journals are left alone so paid submissions are not
                // repeated.
                tx.execute(
                    "UPDATE conversions SET valid=0, source_hash='' WHERE root=? AND source=?",
                    params![root, source],
                )?;
                tx.execute(
                    "INSERT OR IGNORE INTO pending_search_refresh(document_id) SELECT d.id FROM documents d JOIN conversions c ON c.output=d.path WHERE c.root=? AND c.source=?",
                    params![root, source],
                )?;
                tx.execute(
                    "DELETE FROM conversion_states WHERE root=? AND source=?",
                    params![root, source],
                )?;
                tx.execute(
                    "DELETE FROM conversion_failures WHERE root=? AND source=?",
                    params![root, source],
                )?;
                tx.commit()?;
                sources.push(path.clone());
            } else if Self::indexable_path(path, options, &settings) {
                // Queue an atomic search refresh instead of removing the document
                // up front, so cancellation or read failure never erases the
                // previous healthy index.
                self.connection().execute(
                    "INSERT OR IGNORE INTO pending_search_refresh(document_id) SELECT id FROM documents WHERE path=?",
                    [path_text(path)?],
                )?;
                native.push(path.clone());
            } else {
                bail!("该文件类型不在索引范围内：{}", path.display());
            }
        }
        self.indexing.phase(root, "indexing", native.len());
        progress(IndexProgress {
            count: 0,
            total: native.len(),
        });
        for (index, path) in native.iter().enumerate() {
            self.indexing.checkpoint_root(root)?;
            let result = self.indexing.file(root, path, || {
                self.prepare_file_with_runtime(
                    root,
                    path,
                    settings.retrieval.chunk_chars,
                    true,
                    &settings.runtime,
                )
            });
            self.accept_prepared(root, path, self.prepared_or_issue(root, path, result)?)?;
            progress(IndexProgress {
                count: index + 1,
                total: native.len(),
            });
        }
        if !sources.is_empty() {
            let conversion_progress = |p: IndexProgress| {
                self.indexing.record_indexed_progress(
                    root,
                    native.len() + p.count,
                    native.len() + p.total,
                );
                progress(p);
            };
            if !enhance {
                // The foreground lane republishes basic text (indexing any
                // published output) and leaves enhanced conversion to the
                // background worker.
                self.publish_basic_sources(root, &sources, &settings, &conversion_progress)?;
                for source in &sources {
                    let output = self.conversion_path(Path::new(root), source, &settings)?;
                    self.connection().execute(
                        "DELETE FROM index_issues WHERE root=?1 AND path=?2 AND EXISTS(SELECT 1 FROM documents WHERE root=?1 AND path=?3) AND NOT EXISTS(SELECT 1 FROM index_issues WHERE root=?1 AND path=?3)",
                        params![root, path_text(source)?, path_text(&output)?],
                    )?;
                }
                self.indexing.record_indexed_progress(
                    root,
                    native.len() + sources.len(),
                    native.len() + sources.len(),
                );
                return Ok(native.len() + sources.len());
            }
            let issues = self.convert_sources(
                root,
                Path::new(root),
                &sources,
                &settings,
                false,
                &conversion_progress,
            )?;
            for (path, error) in issues {
                self.connection().execute("INSERT INTO index_issues(path,root,error) VALUES(?,?,?) ON CONFLICT(path) DO UPDATE SET root=excluded.root,error=excluded.error", params![path,root,error])?;
            }
        }
        Ok(native.len() + sources.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn setup() -> (tempfile::TempDir, Store, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("kb");
        fs::create_dir(&root).unwrap();
        let store = Store::open(&dir.path().join("app/db.sqlite")).unwrap();
        let mut settings = store.settings().unwrap();
        settings.conversion_storage = ConversionStorage::Library;
        store.save_settings(&settings).unwrap();
        store.add_root(&root).unwrap();
        (dir, store, root.canonicalize().unwrap())
    }

    fn document_id(store: &Store, path: &Path) -> Option<i64> {
        store
            .connection()
            .query_row(
                "SELECT id FROM documents WHERE path=?",
                [path_text(path).unwrap()],
                |row| row.get(0),
            )
            .optional()
            .unwrap()
    }

    fn first_chunk_id(store: &Store, path: &Path) -> Option<i64> {
        store
            .connection()
            .query_row(
                "SELECT MIN(c.id) FROM chunks c JOIN documents d ON d.id=c.document_id WHERE d.path=?",
                [path_text(path).unwrap()],
                |row| row.get(0),
            )
            .optional()
            .unwrap()
            .flatten()
    }

    #[test]
    fn reindexing_a_native_file_rebuilds_it_while_a_plain_update_reuses_it() {
        let (_dir, store, root) = setup();
        let file = root.join("note.md");
        fs::write(&file, "original searchable text").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let first_doc = document_id(&store, &file).expect("indexed");
        let first_chunk = first_chunk_id(&store, &file).expect("chunked");

        // A watcher-style update of unchanged content must stay a no-op.
        store.update_paths(root.to_str().unwrap(), &[file.clone()], |_| {}).unwrap();
        assert_eq!(document_id(&store, &file), Some(first_doc), "unchanged content must be reused");
        assert_eq!(first_chunk_id(&store, &file), Some(first_chunk), "unchanged chunks must be reused");

        // An explicit reindex rebuilds the chunks atomically even though nothing changed.
        let work = store.prepare_file_reindex(&[file.clone()]).unwrap();
        assert_eq!(work, vec![(root.to_string_lossy().into_owned(), vec![file.clone()])]);
        for (root, paths) in work {
            store.reindex_files(&root, &paths, |_| {}).unwrap();
        }
        assert!(document_id(&store, &file).is_some(), "still indexed");
        assert_ne!(
            first_chunk_id(&store, &file),
            Some(first_chunk),
            "reindex must rebuild chunks for unchanged native files"
        );
        assert!(store
            .search_files("searchable", &[], 5)
            .unwrap()
            .iter()
            .any(|hit| hit.path == path_text(&file).unwrap()));
    }

    #[test]
    fn file_reindex_rejects_paths_outside_the_library_and_busy_indexes() {
        let (_dir, store, root) = setup();
        let outside = tempfile::tempdir().unwrap();
        let stray = outside.path().join("stray.md");
        fs::write(&stray, "not in the library").unwrap();
        assert!(store.prepare_file_reindex(&[stray.clone()]).is_err());

        let file = root.join("note.md");
        fs::write(&file, "text").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        // A root left pending by a prepared reindex blocks a second request.
        let work = store.prepare_file_reindex(&[file.clone()]).unwrap();
        assert!(store.prepare_file_reindex(&[file.clone()]).is_err());
        for (root, paths) in work {
            store.reindex_files(&root, &paths, |_| {}).unwrap();
        }
        assert!(store.prepare_file_reindex(&[file]).is_ok());
    }

    #[test]
    fn reindexing_a_directory_or_missing_file_is_refused() {
        let (_dir, store, root) = setup();
        let file = root.join("note.md");
        fs::write(&file, "text").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        assert!(
            store.prepare_file_reindex(&[root.clone()]).is_err(),
            "the root itself is not a file"
        );
        let missing = root.join("gone.md");
        assert!(store.prepare_file_reindex(&[missing]).is_err());
        // Refused paths must not leave the root stuck in pending or error state.
        assert_eq!(store.roots().unwrap()[0].status, "ready");
    }

    #[test]
    fn reindexing_a_converted_source_clears_source_hash_so_unchanged_settings_still_reparse() {
        let (_dir, store, root) = setup();
        let source = root.join("report.pdf");
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/anydoc/pdf-text.pdf"),
            &source,
        )
        .unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let output = store
            .conversion_path(&root, &source, &store.settings().unwrap())
            .unwrap();
        let original_chunk = first_chunk_id(&store, &output).expect("converted pdf indexed");

        // Reindexing with identical settings must actually re-run conversion and
        // replace the chunks instead of restoring valid=1 from the cached source_hash.
        let work = store.prepare_file_reindex(&[source.clone()]).unwrap();
        for (root, paths) in work {
            store.reindex_files(&root, &paths, |_| {}).unwrap();
        }
        let rebuilt_chunk = first_chunk_id(&store, &output).expect("rebuilt pdf indexed");
        assert_ne!(rebuilt_chunk, original_chunk);
    }

    #[cfg(unix)]
    #[test]
    fn reindexing_a_converted_source_parses_it_again() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, store, root) = setup();
        let home = dir.path().join("app/docling");
        fs::create_dir_all(home.join("bin")).unwrap();
        let calls = home.join("bin/calls");
        let binary = home.join("bin/docling");
        fs::write(
            &binary,
            format!(
                "#!/bin/sh\nset -eu\necho call >> \"{}\"\nsource=\"$1\"\nshift\noutput=''\nwhile [ \"$#\" -gt 0 ]; do\n  if [ \"$1\" = '--output-file' ]; then shift; output=\"$1\"; fi\n  shift\ndone\ncat \"$source\" > \"$output\"\n",
                calls.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(home.join("ready"), "2.140.0").unwrap();
        let mut settings = store.settings().unwrap();
        settings.convert_other_formats = true;
        store.save_settings(&settings).unwrap();

        let source = root.join("mail.eml");
        fs::write(&source, "converted evidence text").unwrap();
        store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        let before = fs::read_to_string(&calls).map_or(0, |text| text.lines().count());
        assert!(before >= 1, "the first scan must convert the source");

        // An ordinary update of unchanged content keeps the cached conversion.
        store.update_paths(root.to_str().unwrap(), &[source.clone()], |_| {}).unwrap();
        let reused = fs::read_to_string(&calls).map_or(0, |text| text.lines().count());
        assert_eq!(reused, before, "unchanged converted sources must be reused");

        let work = store.prepare_file_reindex(&[source.clone()]).unwrap();
        for (root, paths) in work {
            store.reindex_files(&root, &paths, |_| {}).unwrap();
        }
        let after = fs::read_to_string(&calls).map_or(0, |text| text.lines().count());
        assert!(after > before, "reindex must parse the source again");
        assert!(store
            .search_files("evidence", &[], 5)
            .unwrap()
            .iter()
            .any(|hit| hit.content.contains("converted evidence text")));
    }
}

#[cfg(test)]
mod settings_tests {
    use super::tests::setup;
    use sag_protocol::mineru::MineruProvider;
    use sag_protocol::types::DocumentParser;

    #[test]
    fn the_local_provider_stays_enabled_without_a_key() {
        let (_dir, store, _root) = setup();
        let mut settings = store.settings().unwrap();
        settings.document_parser = Some(DocumentParser::Mineru);
        settings.mineru.provider = MineruProvider::Local;
        store.save_settings(&settings).unwrap();
        // Reading settings back must not disable a keyless local provider.
        assert!(store.settings().unwrap().mineru.enabled);

        // A hosted provider without a saved key stays disabled.
        let mut hosted = store.settings().unwrap();
        hosted.mineru.provider = MineruProvider::Official;
        store.save_settings(&hosted).unwrap();
        assert!(!store.settings().unwrap().mineru.enabled);
    }
}
