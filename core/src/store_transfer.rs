// Transfer an existing index only for the exact bytes delivered to the destination.
// FTS5 is contentless. Replay its terms from the stored byte spans, without running
// document segmentation, vocabulary extraction or file conversion again.
use super::*;

impl Store {
    pub(crate) fn reuse_transfers(
        &self,
        root: &str,
        sources: &[PathBuf],
        targets: &[PathBuf],
        moving: bool,
    ) -> Result<Vec<PathBuf>> {
        let _storage = self.conversion_storage_access.read().unwrap();
        let settings = self.settings()?;
        let base = Path::new(root);
        let mut rules = crate::folder_index::Rules::new(base, &settings)?;
        let mut ignore = ignore_rules::matcher(base);
        let excluded = self.index_exclusions(base)?;
        let mut remaining = Vec::new();
        let mut ownership = HashSet::new();
        for (source, target) in sources.iter().zip(targets) {
            for item in walkdir::WalkDir::new(target)
                .into_iter()
                .filter_entry(|item| {
                    !crate::docling::in_output(item.path()) && !item.file_type().is_symlink()
                })
            {
                let item = item?;
                if !item.file_type().is_file() {
                    continue;
                }
                let to = item.path();
                let from = if to == target {
                    source.clone()
                } else {
                    source.join(to.strip_prefix(target)?)
                };
                if ignore_rules::is_rule_file(to) {
                    remaining.push(to.to_owned());
                    continue;
                }
                let blocked = excluded.iter().any(|path| to.starts_with(path))
                    || to.strip_prefix(base)?.components().any(|part| {
                        settings
                            .excluded
                            .iter()
                            .any(|name| part.as_os_str() == name.as_str())
                    })
                    || text::in_hidden_directory(base, to, false)
                    || self.is_private_attachment(to)
                    || ignore_rules::is_ignored(&mut ignore, to, false)?;
                let options = rules.file(to)?;
                let converted = crate::conversion::should_convert(to, options, &settings);
                if blocked || (!converted && !Self::indexable_path(to, options, &settings)) {
                    if moving {
                        let path = path_text(to)?;
                        let indexed: bool = self.connection().query_row(
                            "SELECT EXISTS(SELECT 1 FROM documents WHERE path=?1 UNION ALL SELECT 1 FROM conversions WHERE source=?1 AND valid=1)",
                            [&path],|row|row.get(0))?;
                        if indexed {
                            self.remove_indexed_under(root, to)?;
                        }
                    }
                    continue;
                }
                if to.canonicalize()? != to {
                    remaining.push(to.to_owned());
                    continue;
                }
                let reused = if converted {
                    self.transfer_conversion(root, &from, to, moving, &settings, &mut ownership)?
                } else {
                    self.transfer_text(
                        root,
                        if moving { to } else { &from },
                        to,
                        moving,
                        &settings,
                    )?
                };
                if !reused {
                    remaining.push(to.to_owned());
                }
            }
        }
        for owner in ownership {
            self.save_conversion_ownership_from(&self.connection(), &owner, &settings)?;
        }
        *self.folder_times.lock().unwrap() = Default::default();
        Ok(remaining)
    }

    fn transfer_text(
        &self,
        root: &str,
        source: &Path,
        target: &Path,
        moving: bool,
        settings: &Settings,
    ) -> Result<bool> {
        let from = path_text(source)?;
        let to = path_text(target)?;
        let original: Option<(i64,String)> = self.connection().query_row(
            "SELECT id,hash FROM documents WHERE path=?1 AND hash<>'' AND mtime<>0
             AND NOT EXISTS(SELECT 1 FROM index_issues WHERE path=?1)
             AND (?2 OR NOT EXISTS(SELECT 1 FROM pending_search_refresh WHERE document_id=documents.id))",
            params![from,moving], |row| Ok((row.get(0)?,row.get(1)?))).optional()?;
        let Some((id, expected)) = original else {
            return Ok(false);
        };
        let metadata = fs::metadata(target)?;
        let mtime = metadata.modified()?.duration_since(UNIX_EPOCH)?.as_nanos() as i64;
        let runtime = &settings.runtime;
        let reserved = preparation_reservation_with_runtime(target, runtime);
        let _permit = self.text_preparation.reserve_with_limit(
            reserved,
            runtime.text_preparation_mib * 1024 * 1024,
            || false,
        )?;
        let bytes = read_text_input(target, metadata.len(), reserved, runtime)?;
        if hash(&bytes) != expected {
            return Ok(false);
        }
        let body = body(target, &bytes)?;
        if body.len() > runtime.max_decoded_text_mib * 1024 * 1024 {
            return Ok(false);
        }
        let tables = text::table::parse(&body, target);
        let name = target.file_name().unwrap().to_string_lossy();
        let title = text::index_text(
            target
                .strip_prefix(root)
                .ok()
                .and_then(Path::to_str)
                .unwrap_or(&name),
        );
        let mut db = self.connection();
        let tx = db.transaction()?;
        if Self::path_excluded(&tx, &to)?
            || !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM documents WHERE id=?1 AND path=?2 AND hash=?3)",
                params![id, from, expected],
                |row| row.get::<_, bool>(0),
            )?
        {
            return Ok(false);
        }
        let dest = if moving {
            tx.execute(
                "UPDATE documents SET mtime=?,size=? WHERE id=?",
                params![mtime, metadata.len(), id],
            )?;
            tx.execute(
                "DELETE FROM pending_search_refresh WHERE document_id=?",
                [id],
            )?;
            id
        } else {
            if tx.execute(
                "INSERT OR IGNORE INTO documents(root,path,name,hash,mtime,size) VALUES(?,?,?,?,?,?)",
                params![root, to, name, expected, mtime, metadata.len()],
            )? == 0 { return Ok(false); }
            let dest = tx.last_insert_rowid();
            tx.execute("INSERT INTO retrieval_vocabulary SELECT ?1,terms FROM retrieval_vocabulary WHERE document_id=?2",params![dest,id])?;
            tx.execute("INSERT INTO explore_summaries SELECT ?1,hash,algorithm,terms FROM explore_summaries WHERE document_id=?2",params![dest,id])?;
            Self::index_note_tx(&tx, dest, &to, &expected, &body)?;
            dest
        };
        {
            let mut query =
                tx.prepare("SELECT id,heading,spans FROM chunks WHERE document_id=? ORDER BY id")?;
            let mut rows = query.query([id])?;
            let mut write_fts =
                tx.prepare("INSERT INTO chunk_fts(rowid,title,heading,body) VALUES(?,?,?,?)")?;
            let mut update_chunk = tx.prepare(if moving {
                "DELETE FROM chunk_fts WHERE rowid=?1"
            } else {
                "INSERT INTO chunks(document_id,heading,ranges,start_line,end_line,spans)
                 SELECT ?2,heading,ranges,start_line,end_line,spans FROM chunks WHERE id=?1"
            })?;
            while let Some(row) = rows.next()? {
                let chunk: i64 = row.get(0)?;
                let heading: String = row.get(1)?;
                let spans: Vec<SourceSpan> = serde_json::from_str(&row.get::<_, String>(2)?)?;
                if spans.is_empty()
                    || spans
                        .iter()
                        .any(|s| body.get(s.start_byte..s.end_byte).is_none())
                {
                    return Ok(false);
                }
                // The stored span identifies the data rows. The searchable passage also
                // includes their table header and inherited labels.
                let table_rows = match spans.as_slice() {
                    [span] => {
                        text::table::Table::find(&tables, span.start_byte).and_then(|table| {
                            table
                                .exact_rows(span.start_byte, span.end_byte)
                                .map(|rows| table.index_content(&body, rows))
                        })
                    }
                    _ => None,
                };
                let content = table_rows.unwrap_or_else(|| text::source_content(&body, &spans));
                let rowid = if moving {
                    update_chunk.execute([chunk])?;
                    chunk
                } else {
                    update_chunk.execute([chunk, dest])?;
                    tx.last_insert_rowid()
                };
                write_fts.execute(params![
                    rowid,
                    title,
                    text::index_text(&heading),
                    text::index_text(&content)
                ])?;
            }
        }
        tx.execute("UPDATE metadata SET version=version+1", [])?;
        tx.commit()?;
        Ok(true)
    }
}

impl Store {
    fn transfer_conversion(
        &self,
        root: &str,
        source: &Path,
        target: &Path,
        moving: bool,
        settings: &Settings,
        ownership: &mut HashSet<String>,
    ) -> Result<bool> {
        let (_, old_root) = self.path_in_registered_root(source.to_owned())?;
        let output = self.conversion_path(Path::new(root), target, settings)?;
        let original = if moving {
            ownership.insert(old_root);
            ownership.insert(root.to_owned());
            output.clone()
        } else {
            self.conversion_path(Path::new(&old_root), source, settings)?
        };
        let key = path_text(if moving { target } else { source })?;
        let cached: Option<(String, String)> = self.connection().query_row(
            "SELECT source_hash,output_hash FROM conversions WHERE source=?1 AND output=?2 AND valid=1
             AND NOT EXISTS(SELECT 1 FROM conversion_states WHERE source=?1 AND status<>'complete')
             AND NOT EXISTS(SELECT 1 FROM conversion_failures WHERE source=?1)",
            params![key, path_text(&original)?], |row| Ok((row.get(0)?,row.get(1)?)),
        ).optional()?;
        let Some((identity, signature)) = cached else {
            return Ok(false);
        };
        let content = crate::docling::fingerprint(target)?;
        let engine = crate::conversion::identity(target, settings);
        let expected = if engine.is_empty() {
            content.clone()
        } else {
            format!("{engine}:{content}")
        };
        if identity.rsplit(':').next() != Some(content.as_str())
            || !(identity == expected
                || crate::conversion::local_ocr::matches_cached_hash(target, settings, &identity))
            || !original.is_file()
            || crate::docling::fingerprint(&original)? != signature
        {
            return Ok(false);
        }
        if !moving {
            if output.try_exists()? || Self::path_excluded(&self.connection(), &key)? {
                return Ok(false);
            }
            let parent = output.parent().unwrap();
            fs::create_dir_all(parent)?;
            let staged = tempfile::NamedTempFile::new_in(parent)?;
            fs::copy(&original, staged.path())?;
            if crate::docling::fingerprint(staged.path())? != signature {
                return Ok(false);
            }
            let figures = crate::figures::stage_copy(&original, &output)?;
            let stat = fs::metadata(target)?;
            let mtime = stat.modified()?.duration_since(UNIX_EPOCH)?.as_nanos() as i64;
            let mut db = self.connection();
            let tx = db.transaction()?;
            if tx.execute("INSERT OR IGNORE INTO conversions(source,root,source_hash,output,output_hash,valid,mtime,size)
                VALUES(?,?,?,?,?,1,?,?)",params![path_text(target)?,root,identity,path_text(&output)?,signature,mtime,stat.len()])?==0{return Ok(false)}
            staged.persist_noclobber(&output).map_err(|e| e.error)?;
            if let Some((dir, dest)) = figures {
                if let Err(error) = move_exclusive(dir.path(), &dest) {
                    fs::remove_file(&output)?;
                    return Err(error.into());
                }
            }
            tx.commit()?;
            ownership.insert(root.to_owned());
        }
        self.transfer_text(root, &original, &output, moving, settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::setup;

    fn ids(store: &Store, path: &Path) -> (i64, i64) {
        store.connection().query_row("SELECT d.id,c.id FROM documents d JOIN chunks c ON c.document_id=d.id WHERE d.path=? ORDER BY c.id LIMIT 1",[path.to_str().unwrap()],|r|Ok((r.get(0)?,r.get(1)?))).unwrap()
    }
    fn matches(store: &Store, term: &str) -> Vec<String> {
        store.connection().prepare("SELECT DISTINCT d.path FROM chunk_fts f JOIN chunks c ON c.id=f.rowid JOIN documents d ON d.id=c.document_id WHERE chunk_fts MATCH ? ORDER BY d.path").unwrap()
            .query_map([term],|r|r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }
    #[test]
    fn transfer_copy_and_cut_keep_independent_searchable_chunks() -> Result<()> {
        let (dir, store, root) = setup();
        let key = path_text(&root)?;
        let src = root.join("original");
        let dest = root.join("pastparent/duplicate");
        fs::create_dir(&src)?;
        let a = src.join("manual.md");
        let b = dest.join("manual.md");
        fs::write(
            &a,
            "# Guide\n\nuniquephrase 新能源汽车\n\n| skuheader | fieldheader |\n| --- | --- |\n| skuvalue | fieldvalue |",
        )?;
        store.scan(&key, |_| {})?;
        let original = ids(&store, &a);
        let before_table = matches(&store, "body:skuvalue AND body:skuheader");
        assert_eq!(before_table, vec![path_text(&a)?]);
        fs::create_dir_all(&dest)?;
        fs::copy(&a, &b)?;
        assert!(store
            .reuse_transfers(&key, &[src], &[dest.clone()], false)?
            .is_empty());
        let copied = ids(&store, &b);
        assert_ne!(copied.0, original.0);
        assert_ne!(copied.1, original.1);
        assert_eq!(matches(&store, "uniquephrase").len(), 2);
        assert_eq!(matches(&store, "body:skuvalue AND body:skuheader").len(), 2);
        assert_eq!(matches(&store, "title:duplicate"), vec![path_text(&b)?]);
        assert_eq!(matches(&store, "title:original"), vec![path_text(&a)?]);
        assert_eq!(matches(&store, "title:pastparent"), vec![path_text(&b)?]);
        let other = root.with_file_name("other");
        fs::create_dir(&other)?;
        store.add_root(&other)?;
        let folder = other.join("finalfolder");
        fs::create_dir(&folder)?;
        let (owner, targets) =
            store.move_entries(&[dest.clone()], &folder, &dir.path().join("app"))?;
        assert!(store
            .reuse_transfers(&owner, &[dest], &targets, true)?
            .is_empty());
        let moved = targets[0].join("manual.md");
        assert_eq!(ids(&store, &moved), copied);
        assert!(matches(&store, "title:pastparent").is_empty());
        assert_eq!(
            matches(&store, "title:finalfolder"),
            vec![path_text(&moved)?]
        );
        assert_eq!(matches(&store, "uniquephrase").len(), 2);
        assert_eq!(matches(&store, "body:skuvalue AND body:skuheader").len(), 2);
        store.update_paths_basic(&owner, &targets, |_| {})?;
        assert_eq!(ids(&store, &moved), copied);
        fs::write(&a, "editedonly")?;
        store.update_paths_basic(&key, &[a.clone()], |_| {})?;
        assert_eq!(matches(&store, "uniquephrase"), vec![path_text(&moved)?]);
        assert_eq!(matches(&store, "editedonly"), vec![path_text(&a)?]);
        Ok(())
    }

    #[test]
    fn transfer_respects_destination_and_reindexes_only_missing_or_changed_content() -> Result<()> {
        let (_dir, store, root) = setup();
        let key = path_text(&root)?;
        let original = root.join("draft.md");
        fs::write(&original, "yesterday")?;
        store.scan(&key, |_| {})?;
        let dest = root.join("dest");
        fs::create_dir(&dest)?;
        fs::write(dest.join(".sagignore"), "ignored.md\n")?;
        let ignored = dest.join("ignored.md");
        fs::copy(&original, &ignored)?;
        assert!(store
            .reuse_transfers(&key, &[original.clone()], &[ignored], false)?
            .is_empty());
        let changed = dest.join("draft.md");
        fs::write(&original, "today")?;
        fs::copy(&original, &changed)?;
        let pending = store.reuse_transfers(&key, &[original], &[changed.clone()], false)?;
        assert_eq!(pending, vec![changed.clone()]);
        store.update_paths_basic(&key, &pending, |_| {})?;
        assert_eq!(matches(&store, "today"), vec![path_text(&changed)?]);
        assert_eq!(matches(&store, "yesterday").len(), 1);
        Ok(())
    }

    #[test]
    fn transfer_mixed_selection_only_queues_unindexed_files() -> Result<()> {
        let (dir, store, root) = setup();
        let key = path_text(&root)?;
        let file = root.join("report.rtf");
        let new = root.join("new.md");
        fs::write(&file, br"{\rtf1\ansi visiblemarker}")?;
        store.scan(&key, |_| {})?;
        fs::write(&new, "newmarker")?;
        let copy = root.join("report (2).rtf");
        let pending = root.join("new (2).md");
        fs::copy(&file, &copy)?;
        fs::copy(&new, &pending)?;
        let remaining =
            store.reuse_transfers(&key, &[file, new], &[copy.clone(), pending.clone()], false)?;
        assert_eq!(remaining, vec![pending]);
        assert_eq!(store.search_files("visiblemarker", &[], 10)?.len(), 2);

        let hidden = root.join("hidden");
        fs::create_dir(&hidden)?;
        fs::write(hidden.join(".sagignore"), "*.rtf\n")?;
        let (owner, targets) =
            store.move_entries(&[copy.clone()], &hidden, &dir.path().join("app"))?;
        assert!(store
            .reuse_transfers(&owner, &[copy], &targets, true)?
            .is_empty());
        assert!(targets[0].is_file());
        assert_eq!(store.search_files("visiblemarker", &[], 10)?.len(), 1);
        Ok(())
    }

    #[test]
    fn transfer_converted_document_keeps_owned_output_and_figures() -> Result<()> {
        let (dir, store, root) = setup();
        let key = path_text(&root)?;
        let settings = store.settings()?;
        let a = root.join("manual.pdf");
        let b = root.join("duplicate.pdf");
        fs::write(&a, "fixture PDF content")?;
        let output = store.conversion_path(&root, &a, &settings)?;
        fs::create_dir_all(output.parent().unwrap())?;
        fs::write(&output, "# Cached\n\nrareconversiontoken")?;
        let figures = crate::figures::figure_directory(&output)?;
        fs::create_dir_all(figures.join("assets"))?;
        let asset = "assets/fig-0123456789abcdef.png";
        fs::write(figures.join(asset), b"fixture")?;
        fs::write(
            figures.join("figures.json"),
            serde_json::to_vec(
                &serde_json::json!({"version":1,"figures":[{"id":"1","asset":asset,"line":1}]}),
            )?,
        )?;
        let identity = crate::conversion::identity(&a, &settings);
        let content = crate::docling::fingerprint(&a)?;
        let identity = if identity.is_empty() {
            content
        } else {
            format!("{identity}:{content}")
        };
        store.connection().execute(
            "INSERT INTO conversions(source,root,source_hash,output,output_hash) VALUES(?,?,?,?,?)",
            params![
                path_text(&a)?,
                key,
                identity,
                path_text(&output)?,
                crate::docling::fingerprint(&output)?
            ],
        )?;
        store.index_file(&key, &output, settings.retrieval.chunk_chars)?;
        fs::copy(&a, &b)?;
        assert!(store
            .reuse_transfers(&key, &[a.clone()], &[b.clone()], false)?
            .is_empty());
        let duplicate = store.conversion_path(&root, &b, &settings)?;
        let copy_ids = ids(&store, &duplicate);
        assert_ne!(copy_ids.0, ids(&store, &output).0);
        fs::remove_file(&a)?;
        fs::remove_file(&output)?;
        fs::remove_dir_all(figures)?;
        let folder = root.join("moved");
        fs::create_dir(&folder)?;
        let (owner, targets) =
            store.move_entries(&[b.clone()], &folder, &dir.path().join("app"))?;
        assert!(store
            .reuse_transfers(&owner, &[b], &targets, true)?
            .is_empty());
        let moved = store.conversion_path(&root, &targets[0], &settings)?;
        assert!(!duplicate.exists());
        assert_eq!(ids(&store, &moved), copy_ids);
        assert_eq!(
            fs::read(crate::figures::figure_directory(&moved)?.join(asset))?,
            b"fixture"
        );
        assert_eq!(
            matches(&store, "title:moved AND rareconversiontoken"),
            vec![path_text(&moved)?]
        );
        store.update_paths_basic(&key, &targets, |_| {})?;
        assert_eq!(ids(&store, &moved), copy_ids);
        Ok(())
    }
}
