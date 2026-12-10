use crate::{
    store::Store,
    types::{Root, Settings},
};
use anyhow::Result;
use notify::{event::ModifyKind, Event, EventKind};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

pub(crate) const WATCH_LIMIT_HINT: &str = "文件监听失败：已达到 Linux inotify 监听上限，自动更新受限。请调大 fs.inotify.max_user_watches（例如 sudo sysctl fs.inotify.max_user_watches=524288），然后重启 SAG 后台服务。";

#[derive(Debug)]
pub enum IndexRequest {
    SyncWatches,
    WatchLimit { root: String },
    Enhance { root: String },
    ResetWatch { root: String },
    Scan { root: String, verify: bool },
    Paths { root: String, paths: Vec<PathBuf> },
    RetryFailed { root: String, paths: Vec<PathBuf> },
    /// Explicit reindex of selected files; survives coalescing like a retry.
    Reindex { root: String, paths: Vec<PathBuf> },
}

pub fn queue_scan(store: &Store, scan: &mpsc::Sender<IndexRequest>, root: String) -> Result<()> {
    // Readiness must include queued work, before the worker starts its scan.
    store.mark_root_pending(&root)?;
    scan.send(IndexRequest::Scan { root, verify: false })?;
    Ok(())
}

/// 递归监视器由索引工作线程在扫描开始前挂载，调用方不必等待目录树规模。
pub fn add_root(store: &Store, scan: &mpsc::Sender<IndexRequest>, path: &std::path::Path) -> Result<String> {
    let root = store.add_root(path)?;
    scan.send(IndexRequest::ResetWatch { root: root.clone() })?;
    queue_scan(store, scan, root.clone())?;
    Ok(root)
}

pub fn event_requests(event: &Event, roots: &[Root], settings: &Settings) -> Vec<IndexRequest> {
    if !settings.watch {
        return vec![];
    }
    if event.need_rescan() {
        return roots
            .iter()
            .filter(|root| {
                event.paths.is_empty() || event.paths.iter().any(|p| p.starts_with(&root.path))
            })
            .map(|root| IndexRequest::Scan {
                root: root.path.clone(),
                verify: true,
            })
            .collect();
    }
    if matches!(event.kind, EventKind::Access(_)) {
        return vec![];
    }
    roots
        .iter()
        .filter_map(|root| {
            let rules: Vec<_> = event.paths.iter().filter(|path| path.starts_with(&root.path) && crate::ignore_rules::is_rule_file(path)).cloned().collect();
            if !rules.is_empty() {
                return Some(IndexRequest::Paths { root: root.path.clone(), paths: rules });
            }
            let paths: Vec<_> = event
                .paths
                .iter()
                .filter(|path| {
                    // Directory permissions and attributes do not change indexed content.
                    !(matches!(event.kind, EventKind::Modify(ModifyKind::Metadata(_)))
                        && path.is_dir())
                        && !crate::text::in_hidden_directory(std::path::Path::new(&root.path), path, path.is_dir())
                        && path.strip_prefix(&root.path).is_ok_and(|relative| {
                            !relative.components().any(|part| {
                                settings
                                    .excluded
                                    .iter()
                                    .any(|name| part.as_os_str() == name.as_str())
                            })
                        })
                })
                .cloned()
                .collect();
            (!paths.is_empty()).then(|| IndexRequest::Paths {
                root: root.path.clone(),
                paths,
            })
        })
        .collect()
}

pub fn coalesce(requests: impl IntoIterator<Item = IndexRequest>) -> Vec<IndexRequest> {
    let mut roots = BTreeMap::<String, (Option<bool>, BTreeSet<PathBuf>)>::new();
    let mut sync_watches = false;
    let mut watch_limits = BTreeSet::new();
    let mut resets = BTreeSet::new();
    let mut retries = BTreeMap::<String, BTreeSet<PathBuf>>::new();
    let mut reindexes = BTreeMap::<String, BTreeSet<PathBuf>>::new();
    let mut enhancements = BTreeSet::new();
    for request in requests {
        match request {
            IndexRequest::SyncWatches => sync_watches = true,
            IndexRequest::WatchLimit { root } => { watch_limits.insert(root); },
            IndexRequest::Enhance { root } => { enhancements.insert(root); },
            IndexRequest::ResetWatch { root } => { resets.insert(root); },
            IndexRequest::RetryFailed { root, paths } => { retries.entry(root).or_default().extend(paths); },
            IndexRequest::Reindex { root, paths } => { reindexes.entry(root).or_default().extend(paths); },
            IndexRequest::Scan { root, verify } => {
                let state = roots.entry(root).or_default();
                state.0 = Some(state.0.unwrap_or(false) || verify);
                state.1.clear();
            }
            IndexRequest::Paths { root, paths } => {
                let state = roots.entry(root).or_default();
                if state.0.is_none() {
                    state.1.extend(paths);
                }
            }
        }
    }
    let mut batch: Vec<_> = roots
        .into_iter()
        .map(|(root, (scan, paths))| match scan {
            Some(verify) => IndexRequest::Scan { root, verify },
            None => {
                let mut minimal: Vec<PathBuf> = vec![];
                for path in paths {
                    if !minimal.iter().any(|parent| path.starts_with(parent)) {
                        minimal.push(path);
                    }
                }
                IndexRequest::Paths {
                    root,
                    paths: minimal,
                }
            }
        })
        .collect();
    batch.splice(0..0, resets.into_iter().map(|root| IndexRequest::ResetWatch { root }));
    batch.splice(0..0, watch_limits.into_iter().map(|root| IndexRequest::WatchLimit { root }));
    if sync_watches { batch.insert(0, IndexRequest::SyncWatches); }
    // Explicit recovery must survive coalescing with watcher events or scans.
    batch.extend(retries.into_iter().map(|(root, paths)| IndexRequest::RetryFailed { root, paths: paths.into_iter().collect() }));
    batch.extend(reindexes.into_iter().map(|(root, paths)| IndexRequest::Reindex { root, paths: paths.into_iter().collect() }));
    batch.extend(enhancements.into_iter().map(|root| IndexRequest::Enhance { root }));
    batch
}

pub fn receive_batch(
    receiver: &mpsc::Receiver<IndexRequest>,
    first: IndexRequest,
) -> Vec<IndexRequest> {
    receive_batch_with_runtime(receiver, first, &Default::default())
}
pub fn receive_batch_with_runtime(
    receiver: &mpsc::Receiver<IndexRequest>, first: IndexRequest,
    runtime: &sag_protocol::runtime::RuntimeSettings,
) -> Vec<IndexRequest> {
    // Internal enhancement turns are already coalesced and must not pay the
    // watcher debounce once per document.
    if matches!(&first, IndexRequest::Enhance { .. }) {
        return coalesce(std::iter::once(first).chain(receiver.try_iter()));
    }
    let deadline = Instant::now() + Duration::from_millis(runtime.watch_max_delay_ms);
    let mut requests = vec![first];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match receiver.recv_timeout(remaining.min(Duration::from_millis(runtime.watch_debounce_ms))) {
            Ok(request) => requests.push(request),
            Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    coalesce(requests)
}

pub fn apply_request(
    store: &Store,
    request: IndexRequest,
    progress: impl Fn(crate::types::IndexProgress),
) -> Result<usize> {
    let root = match &request {
        IndexRequest::SyncWatches | IndexRequest::ResetWatch { .. } => return Ok(0),
        IndexRequest::WatchLimit { root } | IndexRequest::Scan { root, .. } | IndexRequest::Paths { root, .. } | IndexRequest::RetryFailed { root, .. } | IndexRequest::Reindex { root, .. } | IndexRequest::Enhance { root } => root,
    };
    if !store
        .roots()?
        .iter()
        .any(|registered| &registered.path == root)
    {
        return Ok(0);
    }
    match request {
        IndexRequest::SyncWatches | IndexRequest::ResetWatch { .. } => Ok(0),
        IndexRequest::WatchLimit { root } => {
            store.record_watch_limit(&root)?;
            Ok(0)
        }
        IndexRequest::Scan { root, verify } => {
            if verify {
                store.verify_root(&root)?;
            }
            store.scan(&root, progress)
        }
        IndexRequest::Enhance { root } => store.enhance(&root, progress),
        IndexRequest::Paths { root, paths } => store.update_paths(&root, &paths, progress),
        IndexRequest::RetryFailed { root, paths } => store.retry_failed_indexes(&root, &paths, progress),
        IndexRequest::Reindex { root, paths } => store.reindex_files(&root, &paths, progress),
    }
}

/// Requeue queued work unchanged and report whether this background turn must yield.
pub(crate) fn foreground_waiting(receiver: &mpsc::Receiver<IndexRequest>, sender: &mpsc::Sender<IndexRequest>) -> Result<bool> {
    let queued: Vec<_> = receiver.try_iter().collect();
    let foreground = queued.iter().any(|request| !matches!(request, IndexRequest::Enhance { .. }));
    for request in queued { sender.send(request)?; }
    Ok(foreground)
}

pub(crate) fn apply_foreground_request(store: &Store, request: IndexRequest, progress: impl Fn(crate::types::IndexProgress)) -> Result<usize> {
    match request {
        IndexRequest::Scan { root, verify } => {
            if verify { store.verify_root(&root)?; }
            store.scan_basic(&root, progress)
        }
        IndexRequest::Paths { root, paths } => store.update_paths_basic(&root,&paths,progress),
        IndexRequest::RetryFailed { root, paths } => store.retry_failed_indexes_basic(&root, &paths, progress),
        IndexRequest::Reindex { root, paths } => store.reindex_files_basic(&root, &paths, progress),
        other => apply_request(store, other, progress),
    }
}

// Owned exclusively by the indexing worker.
pub(crate) struct RootWatcher<W> {
    watcher: W,
    roots: BTreeSet<String>,
}
impl<W: notify::Watcher> RootWatcher<W> {
    pub(crate) fn new(watcher: W) -> Self { Self { watcher, roots: BTreeSet::new() } }
    pub(crate) fn prepare(&mut self, store: &Store, root: &str, progress: impl FnOnce()) -> Result<()> {
        if self.roots.contains(root) || !std::path::Path::new(root).exists()
            || !store.roots()?.iter().any(|registered| registered.path == root) {
            return Ok(());
        }
        store.indexing.begin(root);
        store.indexing.phase(root, "preparing_watch", 0);
        progress();
        let result = self.watcher.watch(std::path::Path::new(root), notify::RecursiveMode::Recursive);
        store.indexing.finish(root);
        store.set_watch_error(root, result.as_ref().err())?;
        result?;
        self.roots.insert(root.into());
        Ok(())
    }
    pub(crate) fn reconcile(&mut self, roots: &[Root]) -> Result<()> {
        let removed: Vec<_> = self.roots.iter().filter(|path| {
            !roots.iter().any(|root| &root.path == *path) || !std::path::Path::new(path).exists()
        }).cloned().collect();
        for path in removed { self.reset(&path)?; }
        Ok(())
    }
    pub(crate) fn reset(&mut self, root: &str) -> Result<()> {
        if self.roots.contains(root) {
            match self.watcher.unwatch(std::path::Path::new(root)) {
                Ok(()) => {},
                // The native backend may already have discarded a deleted root.
                Err(error) if matches!(error.kind, notify::ErrorKind::WatchNotFound | notify::ErrorKind::PathNotFound) => {},
                Err(error) => return Err(error.into()),
            }
            self.roots.remove(root);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{
        AccessKind, CreateKind, DataChange, Flag, ModifyKind, RemoveKind, RenameMode,
    };
    use notify::{RecursiveMode, Watcher};
    use std::fs;

    #[derive(Default)]
    struct CountingWatcher {
        mounts: usize,
        removals: usize,
        error: Option<notify::Error>,
        inspect: Option<Box<dyn Fn()>>,
    }
    impl Watcher for CountingWatcher {
        fn new<F: notify::EventHandler>(_: F, _: notify::Config) -> notify::Result<Self> { Ok(Self::default()) }
        fn watch(&mut self, _: &std::path::Path, _: RecursiveMode) -> notify::Result<()> {
            self.mounts += 1;
            if let Some(inspect) = &self.inspect { inspect(); }
            self.error.take().map_or(Ok(()), Err)
        }
        fn unwatch(&mut self, _: &std::path::Path) -> notify::Result<()> { self.removals += 1; Ok(()) }
        fn kind() -> notify::WatcherKind { notify::WatcherKind::NullWatcher }
    }

    #[test]
    fn watch_cleanup_survives_batch_coalescing_without_creating_scan_work() {
        let batch = coalesce([IndexRequest::SyncWatches, IndexRequest::SyncWatches]);
        assert!(matches!(&batch[..], [IndexRequest::SyncWatches]));
    }

    #[test]
    fn watcher_is_reused_until_root_removal_and_failed_mounts_can_retry() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let root = store.add_root(dir.path()).unwrap();
        let mut watcher = RootWatcher::new(CountingWatcher::default());
        watcher.prepare(&store, &root, || {}).unwrap();
        watcher.prepare(&store, &root, || panic!("already watched")).unwrap();
        assert_eq!(watcher.watcher.mounts, 1);
        store.remove_root(&root).unwrap();
        watcher.reconcile(&store.roots().unwrap()).unwrap();
        assert_eq!(watcher.watcher.removals, 1);
        // A queued scan must not mount a root removed before work started.
        watcher.prepare(&store, &root, || panic!("removed root")).unwrap();
        assert_eq!(watcher.watcher.mounts, 1);
        store.add_root(dir.path()).unwrap();
        watcher.watcher.error = Some(notify::Error::generic("mount failed"));
        assert!(watcher.prepare(&store, &root, || {}).is_err());
        assert!(store.indexing.status().tasks.is_empty());
        watcher.prepare(&store, &root, || {}).unwrap();
        watcher.prepare(&store, &root, || panic!("already watched")).unwrap();
        assert_eq!(watcher.watcher.mounts, 3);
    }

    #[test]
    fn retry_failed_survives_coalescing_with_scans_and_deduplicates_targets() {
        let target = PathBuf::from("/notes/broken.pdf");
        let batch = coalesce([
            IndexRequest::RetryFailed { root: "/notes".into(), paths: vec![target.clone(), target.clone()] },
            IndexRequest::Scan { root: "/notes".into(), verify: false },
            IndexRequest::Paths { root: "/notes".into(), paths: vec![PathBuf::from("/notes/healthy.md")] },
        ]);
        assert_eq!(batch.len(), 2);
        assert!(matches!(&batch[1], IndexRequest::RetryFailed { paths, .. } if paths == &vec![target]));
    }

    #[test]
    fn explicit_add_queues_listener_reset_before_scan() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let (tx, rx) = mpsc::channel();
        add_root(&store, &tx, dir.path()).unwrap();
        let batch = coalesce(rx.try_iter());
        assert_eq!(batch.len(), 2, "explicit add must reset stale native registration before scanning");
        assert!(matches!(&batch[0], IndexRequest::ResetWatch { .. }));
        assert!(matches!(&batch[1], IndexRequest::Scan { .. }));
    }

    #[test]
    fn explicit_reset_restores_listener_even_when_path_still_exists() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let root = store.add_root(dir.path()).unwrap();
        let mut watcher = RootWatcher::new(CountingWatcher::default());
        watcher.prepare(&store, &root, || {}).unwrap();
        watcher.reset(&root).unwrap();
        watcher.prepare(&store, &root, || {}).unwrap();
        assert_eq!(watcher.watcher.removals, 1);
        assert_eq!(watcher.watcher.mounts, 2);
    }

    #[test]
    fn failed_watch_remains_visible_after_scan_incremental_update_and_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("notes");
        fs::create_dir(&folder).unwrap();
        let file = folder.join("one.md");
        fs::write(&file, "watch failure evidence").unwrap();
        let db = dir.path().join("index.sqlite");
        let store = Store::open(&db).unwrap();
        let root = store.add_root(&folder).unwrap();
        let mut watcher = RootWatcher::new(CountingWatcher { error: Some(notify::Error::generic("mount failed")), ..Default::default() });
        assert!(watcher.prepare(&store, &root, || {}).is_err());
        store.scan(&root, |_| {}).unwrap();
        store.update_paths(&root, &[file], |_| {}).unwrap();
        assert_eq!(store.files().unwrap().len(), 1);
        let reopened = Store::open(&db).unwrap();
        let status = reopened.roots().unwrap().remove(0);
        assert_eq!(status.status, "partial");
        assert!(status.error.unwrap().contains("重建索引以重试。\nmount failed"));
        assert_eq!(reopened.index_history().unwrap()[0].status, "partial");
        drop(reopened);
        watcher.prepare(&store, &root, || {}).unwrap();
        store.scan(&root, |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "ready");
    }

    #[test]
    fn watch_quota_reports_the_remedy_on_mount_and_runtime_failure() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("notes");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("one.md"), "indexed content").unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let root = store.add_root(&folder).unwrap();
        let mut watcher = RootWatcher::new(CountingWatcher {
            error: Some(notify::Error::new(notify::ErrorKind::MaxFilesWatch)),
            ..Default::default()
        });
        assert!(watcher.prepare(&store, &root, || {}).is_err());
        store.scan_basic(&root, |_| {}).unwrap();
        let check_limit = || {
            let status = store.roots().unwrap().remove(0);
            assert_eq!(status.status, "partial");
            assert_eq!(status.count, 1);
            let message = status.error.unwrap();
            assert!(message.contains("sysctl fs.inotify.max_user_watches"));
            assert!(!message.contains("重建索引"));
        };
        check_limit();
        watcher.prepare(&store, &root, || {}).unwrap();
        store.scan_basic(&root, |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        for request in coalesce([IndexRequest::WatchLimit { root: root.clone() }]) {
            apply_foreground_request(&store, request, |_| {}).unwrap();
        }
        check_limit();
    }

    #[test]
    fn watcher_preparation_is_visible_before_mount_starts() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(Store::open(&dir.path().join("index.sqlite")).unwrap());
        let root = store.add_root(dir.path()).unwrap();
        let observed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let notified = observed.clone();
        let inspect_store = store.clone();
        let inspect_root = root.clone();
        let mut watcher = RootWatcher::new(CountingWatcher {
            inspect: Some(Box::new(move || {
                assert!(observed.load(std::sync::atomic::Ordering::SeqCst), "notify before slow mount");
                let tasks = inspect_store.indexing.status().tasks;
                assert_eq!(tasks.len(), 1);
                assert_eq!(tasks[0].path, inspect_root);
                assert_eq!(tasks[0].stage, "preparing_watch");
            })),
            ..Default::default()
        });
        watcher.prepare(&store, &root, || { notified.store(true, std::sync::atomic::Ordering::SeqCst); }).unwrap();
        assert!(store.indexing.status().tasks.is_empty());
    }

    #[test]
    fn queued_startup_scan_reports_pending_until_the_worker_finishes() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("notes");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("one.md"), "persisted evidence").unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let root = store.add_root(&folder).unwrap();
        store.scan(&root, |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        let (tx, rx) = mpsc::channel();
        queue_scan(&store, &tx, root).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "pending");
        assert_eq!(store.files().unwrap().len(), 1, "Queueing must preserve the persisted index");
        apply_request(&store, rx.recv().unwrap(), |_| {}).unwrap();
        assert_eq!(store.roots().unwrap()[0].status, "ready");
        assert_eq!(store.files().unwrap().len(), 1);
    }

    #[test]
    fn explicit_reindex_requests_survive_coalescing_with_scans_and_events() {
        let root = "/library".to_string();
        let file = PathBuf::from("/library/report.pdf");
        let batch = coalesce([
            IndexRequest::Scan { root: root.clone(), verify: false },
            IndexRequest::Paths { root: root.clone(), paths: vec![file.clone()] },
            IndexRequest::Reindex { root: root.clone(), paths: vec![file.clone()] },
        ]);
        assert!(
            batch.iter().any(|request| matches!(request, IndexRequest::Reindex { paths, .. } if paths == &[file.clone()])),
            "a reindex must not be swallowed by a scan or a watcher event: {batch:?}"
        );
    }

    fn apply(store: &Store, event: Event) -> Result<()> {
        let requests = event_requests(&event, &store.roots()?, &store.settings()?);
        for request in coalesce(requests) {
            apply_request(store, request, |_| {})?;
        }
        Ok(())
    }

    #[test]
    fn file_events_update_only_the_changed_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("files");
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let mut settings = store.settings().unwrap();
        settings.file_types.code = true;
        store.save_settings(&settings).unwrap();
        let root_text = store.add_root(&root).unwrap();
        let unrelated = root.join("unrelated.txt");
        fs::write(&unrelated, "untouched content").unwrap();
        store.scan(&root_text, |_| {}).unwrap();
        // Reading this unrelated source would fail and expose a whole-root scan.
        fs::write(&unrelated, [0xff, 0xfe]).unwrap();
        let file = root.join("changed.md");
        fs::write(&file, "alphaone").unwrap();
        apply(
            &store,
            Event::new(EventKind::Create(CreateKind::File)).add_path(file.clone()),
        )
        .unwrap();
        assert_eq!(store.search_files("alphaone", &[], 10).unwrap().len(), 1);
        let mtime = fs::metadata(&file).unwrap().modified().unwrap();
        fs::write(&file, "betatwos").unwrap();
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(mtime))
            .unwrap();
        apply(
            &store,
            Event::new(EventKind::Modify(ModifyKind::Data(DataChange::Content)))
                .add_path(file.clone()),
        )
        .unwrap();
        assert!(store.search_files("alphaone", &[], 10).unwrap().is_empty());
        assert_eq!(store.search_files("betatwos", &[], 10).unwrap().len(), 1);
        let renamed = root.join("renamed.py");
        fs::rename(&file, &renamed).unwrap();
        apply(
            &store,
            Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
                .add_path(file)
                .add_path(renamed.clone()),
        )
        .unwrap();
        assert_eq!(
            store.search_files("betatwos", &[], 10).unwrap()[0].path,
            renamed.to_str().unwrap()
        );
        fs::remove_file(&renamed).unwrap();
        apply(
            &store,
            Event::new(EventKind::Remove(RemoveKind::File)).add_path(renamed),
        )
        .unwrap();
        assert!(store.search_files("betatwos", &[], 10).unwrap().is_empty());
        assert_eq!(store.files().unwrap().len(), 1);
        assert_eq!(fs::read(unrelated).unwrap(), [0xff, 0xfe]);
    }

    #[test]
    fn directory_moves_and_atomic_saves_update_only_the_affected_subtree() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let store = Store::open(&temp.path().join("index.sqlite")).unwrap();
        let mut settings = store.settings().unwrap();
        settings.file_types.code = true;
        store.save_settings(&settings).unwrap();
        let root_text = store.add_root(&root).unwrap();
        let folder = root.join("folder");
        let sibling = root.join("folder-other");
        fs::create_dir_all(folder.join("nested")).unwrap();
        fs::create_dir(&sibling).unwrap();
        fs::write(folder.join("nested/code.rs"), "subtreetoken").unwrap();
        fs::write(sibling.join("keep.txt"), "siblingtoken").unwrap();
        store.scan(&root_text, |_| {}).unwrap();
        fs::write(sibling.join("keep.txt"), [0xff, 0xfe]).unwrap();

        let moved = root.join("moved");
        fs::rename(&folder, &moved).unwrap();
        apply(
            &store,
            Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::From))).add_path(folder),
        )
        .unwrap();
        apply(
            &store,
            Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::To))).add_path(moved.clone()),
        )
        .unwrap();
        assert_eq!(
            store.search_files("subtreetoken", &[], 10).unwrap()[0].path,
            moved.join("nested/code.rs").to_str().unwrap()
        );

        let target = moved.join("nested/code.rs");
        let replacement = moved.join("nested/.save-temp");
        fs::write(&replacement, "replacementtoken").unwrap();
        fs::rename(&replacement, &target).unwrap();
        apply(
            &store,
            Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
                .add_path(replacement)
                .add_path(target),
        )
        .unwrap();
        assert!(store
            .search_files("subtreetoken", &[], 10)
            .unwrap()
            .is_empty());
        assert_eq!(
            store
                .search_files("replacementtoken", &[], 10)
                .unwrap()
                .len(),
            1
        );

        fs::remove_dir_all(&moved).unwrap();
        apply(
            &store,
            Event::new(EventKind::Remove(RemoveKind::Folder)).add_path(moved),
        )
        .unwrap();
        assert_eq!(store.files().unwrap().len(), 1);
        assert_eq!(
            store.files().unwrap()[0].path,
            sibling.join("keep.txt").to_str().unwrap()
        );
    }

    #[test]
    fn hidden_directory_events_do_not_schedule_indexing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let store = Store::open(&root.join("index.sqlite")).unwrap();
        store.add_root(&root).unwrap();
        let hidden = root.join(".cache");
        fs::create_dir(&hidden).unwrap();
        for (kind, path) in [
            (EventKind::Create(CreateKind::Folder), hidden.clone()),
            (EventKind::Create(CreateKind::File), hidden.join("file.md")),
            (EventKind::Modify(ModifyKind::Data(DataChange::Content)), hidden.join("nested/file.md")),
        ] {
            assert!(event_requests(&Event::new(kind).add_path(path), &store.roots().unwrap(), &store.settings().unwrap()).is_empty());
        }
        assert_eq!(event_requests(&Event::new(EventKind::Create(CreateKind::File)).add_path(root.join(".note.md")), &store.roots().unwrap(), &store.settings().unwrap()).len(), 1);
    }

    #[test]
    fn event_filtering_and_batching_preserve_scope() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let store = Store::open(&root.join("index.sqlite")).unwrap();
        let root_text = store.add_root(&root).unwrap();
        let roots = store.roots().unwrap();
        let settings = store.settings().unwrap();
        let file = root.join("file.md");
        let excluded = root.join("node_modules/file.md");
        assert!(event_requests(
            &Event::new(EventKind::Access(AccessKind::Read)).add_path(file.clone()),
            &roots,
            &settings
        )
        .is_empty());
        assert!(event_requests(
            &Event::new(EventKind::Create(CreateKind::File)).add_path(excluded),
            &roots,
            &settings
        )
        .is_empty());
        assert!(event_requests(
            &Event::new(EventKind::Create(CreateKind::File))
                .add_path(root.with_extension("outside").join("file.md")),
            &roots,
            &settings
        )
        .is_empty());
        let mut disabled = settings.clone();
        disabled.watch = false;
        assert!(event_requests(
            &Event::new(EventKind::Create(CreateKind::File)).add_path(file.clone()),
            &roots,
            &disabled
        )
        .is_empty());

        let request = || IndexRequest::Paths {
            root: root_text.clone(),
            paths: vec![
                file.clone(),
                file.clone(),
                root.join("folder/child.md"),
                root.join("folder"),
            ],
        };
        let batch = coalesce([request(), request()]);
        assert!(
            matches!(&batch[..], [IndexRequest::Paths { paths, .. }] if paths == &vec![file.clone(), root.join("folder")])
        );
        let mut requests = event_requests(
            &Event::new(EventKind::Other).set_flag(Flag::Rescan),
            &roots,
            &settings,
        );
        requests.push(request());
        assert!(matches!(
            &coalesce(requests)[..],
            [IndexRequest::Scan { verify: true, .. }]
        ));
        store.remove_root(&root_text).unwrap();
        assert_eq!(apply_request(&store, request(), |_| {}).unwrap(), 0);
        assert!(store.roots().unwrap().is_empty());
    }

    #[test]
    fn unavailable_root_keeps_its_existing_index() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("files");
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let store = Store::open(&temp.path().join("index.sqlite")).unwrap();
        let root_text = store.add_root(&root).unwrap();
        let file = root.join("keep.md");
        fs::write(&file, "kepttoken").unwrap();
        store.scan(&root_text, |_| {}).unwrap();
        fs::rename(&root, temp.path().join("unavailable")).unwrap();
        assert!(apply(
            &store,
            Event::new(EventKind::Remove(RemoveKind::Folder)).add_path(root)
        )
        .is_err());
        assert_eq!(store.files().unwrap().len(), 1);
        assert_eq!(store.roots().unwrap()[0].status, "error");
    }

    #[test]
    fn coalesced_directory_events_still_verify_changed_content() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let store = Store::open(&root.join("index.sqlite")).unwrap();
        let root_text = store.add_root(&root).unwrap();
        let folder = root.join("folder");
        fs::create_dir(&folder).unwrap();
        let file = folder.join("file.md");
        fs::write(&file, "alphaone").unwrap();
        store.scan(&root_text, |_| {}).unwrap();
        let mtime = fs::metadata(&file).unwrap().modified().unwrap();
        fs::write(&file, "betatwos").unwrap();
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(mtime))
            .unwrap();
        let batch = coalesce([IndexRequest::Paths {
            root: root_text,
            paths: vec![folder, file],
        }]);
        for request in batch {
            apply_request(&store, request, |_| {}).unwrap();
        }
        assert!(store.search_files("alphaone", &[], 10).unwrap().is_empty());
        assert_eq!(store.search_files("betatwos", &[], 10).unwrap().len(), 1);
        let metadata = Event::new(EventKind::Modify(ModifyKind::Metadata(
            notify::event::MetadataKind::Permissions,
        )))
        .add_path(root);
        assert!(event_requests(
            &metadata,
            &store.roots().unwrap(),
            &store.settings().unwrap()
        )
        .is_empty());
    }

    // Exercise the real OS watcher with a private directory and database.
    #[test]
    fn native_notifications_keep_the_index_current_without_root_scans() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("files");
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let store = Store::open(&temp.path().join("index.sqlite")).unwrap();
        let mut settings = store.settings().unwrap();
        settings.file_types.code = true;
        store.save_settings(&settings).unwrap();
        let root_text = store.add_root(&root).unwrap();
        let unrelated = root.join("unrelated.txt");
        fs::write(&unrelated, "untouched content").unwrap();
        store.scan(&root_text, |_| {}).unwrap();
        fs::write(&unrelated, [0xff, 0xfe]).unwrap();
        let (tx, rx) = mpsc::channel();
        let watcher = notify::recommended_watcher(move |event| {
            tx.send(event).expect("watcher test receiver closed");
        })
        .unwrap();
        let mut watcher = RootWatcher::new(watcher);
        watcher.prepare(&store, &root_text, || {}).unwrap();
        watcher.prepare(&store, &root_text, || panic!("repeat scan must reuse watcher")).unwrap();
        let sync = || {
            let mut requests = vec![];
            let first: notify::Result<Event> = rx
                .recv_timeout(Duration::from_secs(5))
                .expect("no filesystem notification");
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut next = Some(first);
            while let Some(event) = next {
                let event = event.unwrap();
                eprintln!("native event: {event:?}");
                requests.extend(event_requests(
                    &event,
                    &store.roots().unwrap(),
                    &store.settings().unwrap(),
                ));
                assert!(
                    Instant::now() < deadline,
                    "filesystem events did not settle"
                );
                next = match rx.recv_timeout(Duration::from_millis(400)) {
                    Ok(event) => Some(event),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(error) => panic!("watcher disconnected: {error}"),
                };
            }
            assert!(!requests.is_empty(), "no applicable change paths");
            for request in coalesce(requests) {
                assert!(matches!(request, IndexRequest::Paths { .. }));
                apply_request(&store, request, |_| {}).unwrap();
            }
        };
        let file = root.join("new.md");
        fs::write(&file, "nativetoken").unwrap();
        sync();
        assert_eq!(store.search_files("nativetoken", &[], 10).unwrap().len(), 1);
        fs::write(&file, "modifiedtoken").unwrap();
        sync();
        assert!(store
            .search_files("nativetoken", &[], 10)
            .unwrap()
            .is_empty());
        assert_eq!(
            store.search_files("modifiedtoken", &[], 10).unwrap().len(),
            1
        );
        let replacement = root.join(".save-temp");
        fs::write(&replacement, "atomictoken").unwrap();
        fs::rename(&replacement, &file).unwrap();
        sync();
        assert_eq!(store.search_files("atomictoken", &[], 10).unwrap().len(), 1);
        let folder = root.join("nested");
        fs::create_dir(&folder).unwrap();
        let renamed = folder.join("renamed.rs");
        fs::rename(&file, &renamed).unwrap();
        sync();
        assert_eq!(
            store.search_files("atomictoken", &[], 10).unwrap()[0].path,
            renamed.to_str().unwrap()
        );
        let moved = root.join("moved");
        fs::rename(&folder, &moved).unwrap();
        sync();
        assert_eq!(
            store.search_files("atomictoken", &[], 10).unwrap()[0].path,
            moved.join("renamed.rs").to_str().unwrap()
        );
        fs::remove_dir_all(moved).unwrap();
        sync();
        assert!(store
            .search_files("atomictoken", &[], 10)
            .unwrap()
            .is_empty());
        assert_eq!(store.files().unwrap().len(), 1);
        assert_eq!(fs::read(unrelated).unwrap(), [0xff, 0xfe]);
        // Native backends may discard a deleted root without notifying the application.
        fs::remove_dir_all(&root).unwrap();
        fs::create_dir(&root).unwrap();
        watcher.reset(&root_text).unwrap();
        watcher.prepare(&store, &root_text, || {}).unwrap();
        fs::write(root.join("restored.md"), "restoredwatchtoken").unwrap();
        sync();
        assert_eq!(store.search_files("restoredwatchtoken", &[], 10).unwrap().len(), 1);

    }
}

#[cfg(test)]
mod progressive_queue_tests {
    use super::*;
    #[test]
    fn enhancement_drain_has_no_watcher_delay_and_prioritizes_new_foreground() {
        let (tx,rx) = mpsc::channel();
        let mut runtime = sag_protocol::runtime::RuntimeSettings::default();
        runtime.watch_debounce_ms = 1000; runtime.watch_max_delay_ms = 2000;
        let started = Instant::now();
        let batch = receive_batch_with_runtime(&rx,IndexRequest::Enhance {root:"a".into()},&runtime);
        assert!(started.elapsed()<Duration::from_millis(100));
        assert_eq!(batch.len(),1);
        tx.send(IndexRequest::Enhance {root:"b".into()}).unwrap();
        tx.send(IndexRequest::Scan {root:"c".into(),verify:false}).unwrap();
        assert!(foreground_waiting(&rx,&tx).unwrap());
        tx.send(IndexRequest::Enhance {root:"a".into()}).unwrap();
        let pending = coalesce(rx.try_iter());
        assert!(matches!(&pending[0],IndexRequest::Scan {root,..} if root=="c"));
        assert_eq!(pending.len(),3);
    }
}
