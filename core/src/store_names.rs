// File names include unindexed files and directories. They change independently
// of the document index, and are shared across search terms and pages.
use super::*;
use std::sync::Weak;

struct Name {
    original: Box<str>,
    lower: Option<Box<str>>,
    directory: bool,
    valid_utf8: bool,
}

#[derive(Default)]
pub(super) struct Snapshot {
    folders: HashMap<PathBuf, Vec<Name>>,
    stamps: Vec<(PathBuf, SystemTime)>,
    excluded: Vec<String>,
    skipped: Vec<String>,
    hidden: bool,
    scope: Vec<PathBuf>,
    incomplete: bool,
}

impl Snapshot {
    pub(super) fn new(settings: &Settings, excluded: &[String]) -> Self {
        Self {
            excluded: excluded.to_vec(),
            skipped: settings.excluded.clone(),
            hidden: settings.show_hidden,
            ..Self::default()
        }
    }

    pub(super) fn record(&mut self, entry: &ignore::DirEntry) {
        let Some(kind) = entry.file_type().filter(|t| t.is_dir() || t.is_file()) else {
            return;
        };
        let path = entry.path();
        if kind.is_dir() {
            for item in [
                path.to_owned(),
                path.join(".gitignore"),
                path.join(".sagignore"),
            ] {
                match item.metadata().and_then(|m| m.modified()) {
                    Ok(time) => self.stamps.push((item, time)),
                    Err(e) if item != path && e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(_) => self.incomplete = true,
                }
            }
        }
        if entry.depth() > 0
            && !self.hidden
            && entry.file_name().as_encoded_bytes().starts_with(b".")
        {
            return;
        }
        let Some(parent) = path.parent() else { return };
        let original = entry.file_name().to_string_lossy();
        let folded = original.to_lowercase();
        let item = Name {
            lower: (folded != original).then(|| folded.into_boxed_str()),
            original: original.into_owned().into_boxed_str(),
            directory: kind.is_dir(),
            valid_utf8: entry.file_name().to_str().is_some(),
        };
        if let Some(items) = self.folders.get_mut(parent) {
            items.push(item);
        } else {
            self.folders.insert(parent.to_owned(), vec![item]);
        }
    }

    pub(super) fn current(&self) -> bool {
        !self.incomplete
            && !self.stamps.is_empty()
            && self.stamps.iter().all(|(path, stamp)| {
                path.metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| t == *stamp)
            })
    }
}

impl Store {
    pub(super) fn save_names(&self, root: &Path, mut names: Snapshot) -> Arc<Snapshot> {
        for items in names.folders.values_mut() {
            items.shrink_to_fit();
        }
        let names = Arc::new(names);
        if !names.incomplete && !names.stamps.is_empty() {
            self.names
                .lock()
                .unwrap()
                .insert(root.to_owned(), names.clone());
        }
        names
    }

    fn root_names(
        &self,
        root: &Path,
        settings: &Settings,
        scope: &[PathBuf],
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<Arc<Snapshot>> {
        let excluded = self.index_exclusions(root)?;
        let cached = self.names.lock().unwrap().get(root).cloned();
        if let Some(names) = cached {
            if names.excluded == excluded
                && names.skipped == settings.excluded
                && names.hidden == settings.show_hidden
                && (names.scope.is_empty() || names.scope == scope)
                && names.current()
            {
                return Ok(names);
            }
        }
        let mut names = Snapshot::new(settings, &excluded);
        if !scope.iter().any(|dir| root.starts_with(dir)) {
            names.scope = scope.to_vec();
        }
        let filters = names.scope.clone();
        let hidden = names.hidden;
        let skipped = names.skipped.clone();
        let mut walker = ignore_rules::builder(root);
        walker.filter_entry(move |entry| {
            let path = entry.path();
            let name = entry.file_name();
            (entry.depth() == 0 || hidden || !name.as_encoded_bytes().starts_with(b"."))
                && !crate::docling::in_output(path)
                && !excluded.iter().any(|p| path.starts_with(p))
                && (entry.depth() == 0
                    || !entry.file_type().is_some_and(|k| k.is_dir())
                    || !skipped.iter().any(|s| name == s.as_str()))
                && (filters.is_empty()
                    || filters
                        .iter()
                        .any(|s| path.starts_with(s) || s.starts_with(path)))
        });
        for entry in walker.build() {
            anyhow::ensure!(!cancel.is_cancelled(), "已停止");
            let entry = match entry {
                Ok(entry) => entry,
                Err(error)
                    if error.io_error().is_some_and(|e| {
                        matches!(
                            e.kind(),
                            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::NotFound
                        )
                    }) =>
                {
                    names.incomplete = true;
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            if let Some(error) = entry.error() {
                bail!("无法读取项目忽略规则：{error}")
            }
            names.record(&entry);
        }
        Ok(self.save_names(root, names))
    }

    pub(super) fn matching_name_entries(
        &self,
        query: &str,
        scope: &[String],
        cancel: &tokio_util::sync::CancellationToken,
        sources: &mut Vec<Weak<Snapshot>>,
    ) -> Result<Vec<Entry>> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let settings = self.settings()?;
        let roots = self.registered_root_paths()?;
        self.names
            .lock()
            .unwrap()
            .retain(|path, _| roots.iter().any(|s| path == Path::new(s)));
        let scope: Vec<_> = scope.iter().map(PathBuf::from).collect();
        let mut matched = BTreeMap::new();
        for root in roots {
            anyhow::ensure!(!cancel.is_cancelled(), "已停止");
            let root = Path::new(&root);
            if !scope.is_empty()
                && !scope
                    .iter()
                    .any(|s| root.starts_with(s) || s.starts_with(root))
            {
                continue;
            }
            let names = self.root_names(root, &settings, &scope, cancel)?;
            sources.push(Arc::downgrade(&names));
            for (parent, items) in &names.folders {
                anyhow::ensure!(!cancel.is_cancelled(), "已停止");
                for item in items {
                    let folded = item.lower.as_deref().unwrap_or(&item.original);
                    let rank = if folded == query {
                        0
                    } else if folded.starts_with(&query) {
                        1
                    } else if folded.contains(&query) {
                        2
                    } else {
                        continue;
                    };
                    let path = parent.join(item.original.as_ref());
                    if !scope.is_empty() && !scope.iter().any(|s| path.starts_with(s)) {
                        continue;
                    }
                    anyhow::ensure!(item.valid_utf8, "路径包含不支持的字符");
                    let path = path_text(&path)?;
                    matched.insert(
                        (rank, folded.to_owned(), path.clone()),
                        Entry {
                            path,
                            name: item.original.to_string(),
                            directory: item.directory,
                            symlink: false,
                            modified_ms: None,
                            size: None,
                        },
                    );
                }
            }
        }
        Ok(matched.into_values().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::setup;

    #[test]
    fn name_search_shares_scan_and_tracks_nested_changes_and_rules() {
        let (_temp, store, root) = setup();
        let sub = root.join("nested");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("Shot.PNG"), []).unwrap();
        fs::write(sub.join(".sagignore"), "skip.png\n").unwrap();
        fs::write(root.join("OtherShot.png"), []).unwrap();
        fs::write(root.join(".hiddenShot.png"), []).unwrap();
        store.scan_basic(root.to_str().unwrap(), |_| {}).unwrap();
        let cached = || store.names.lock().unwrap()[&root].clone();
        let initial = cached();
        let cancel = tokio_util::sync::CancellationToken::new();
        let count = |term: &str| {
            store
                .search_entries(term, &[], 1, &cancel)
                .unwrap()
                .pagination
                .total
        };
        assert_eq!(count("shot"), 2);
        let scope = [path_text(&sub).unwrap()];
        assert_eq!(
            store
                .search_quick_page("PNG", &scope, 1, &cancel)
                .unwrap()
                .pagination
                .total,
            1
        );
        assert!(Arc::ptr_eq(&initial, &cached()));
        fs::rename(sub.join("Shot.PNG"), sub.join("new.png")).unwrap();
        assert_eq!(count("shot"), 1);
        assert_eq!(count("new.png"), 1);
        fs::write(sub.join(".sagignore"), "new.png\n").unwrap();
        assert_eq!(count("new.png"), 0);
        assert_eq!(
            store
                .search_quick_page("PNG", &scope, 1, &cancel)
                .unwrap()
                .pagination
                .total,
            0
        );
        let mut settings = store.settings().unwrap();
        settings.show_hidden = true;
        store.save_settings(&settings).unwrap();
        assert_eq!(count("shot"), 2);
    }
}
