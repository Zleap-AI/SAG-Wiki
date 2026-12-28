use super::*;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::BTreeSet,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

/// Independent of the knowledge-base index. A fresh comparison after restart
/// catches changes made while the app was closed or the drive disconnected.
pub struct Monitor<'a> {
    client: &'a FolderSync,
    watcher: RecommendedWatcher,
    changes: Receiver<notify::Result<notify::Event>>,
    paths: BTreeMap<String, PathBuf>,
    dirty: BTreeMap<String, Instant>,
}
impl FolderSync {
    pub fn monitor(&self) -> Result<Monitor<'_>> {
        let (tx, changes) = mpsc::channel();
        let watcher = notify::recommended_watcher(tx)?;
        let mut monitor = Monitor {
            client: self,
            watcher,
            changes,
            paths: BTreeMap::new(),
            dirty: BTreeMap::new(),
        };
        monitor.refresh()?;
        Ok(monitor)
    }
    fn pending_files(&self, sid: &str, root: &Path) -> Result<Vec<String>> {
        let scan = files::scan(root)?;
        let mut tracked: BTreeMap<_, _> = self
            .tracked(sid)?
            .into_values()
            .map(|v| (v.path, v.meta.hash))
            .collect();
        let mut pending = BTreeSet::new();
        for f in scan.items {
            if tracked.remove(&f.path).as_ref() != Some(&f.hash) {
                pending.insert(f.path);
            }
        }
        for path in tracked.into_keys() {
            if !scan
                .skipped
                .iter()
                .any(|s| Path::new(&path).starts_with(&s.path))
            {
                pending.insert(path);
            }
        }
        Ok(pending.into_iter().collect())
    }
}
impl Monitor<'_> {
    fn refresh(&mut self) -> Result<()> {
        let mut next = BTreeMap::new();
        for space in self.client.spaces()? {
            if let Some(path) = space.path {
                if (space.manager || space.mode == Mode::Two)
                    && self.client.read(&space.sid)?.check_root().is_ok()
                {
                    next.insert(space.sid, path);
                }
            }
        }
        for (sid, path) in &self.paths {
            if next.get(sid) != Some(path) {
                if let Err(e) = self.watcher.unwatch(path) {
                    if path.try_exists()? {
                        return Err(e.into());
                    }
                }
                self.dirty.remove(sid);
            }
        }
        for (sid, path) in &next {
            if self.paths.get(sid) != Some(path) {
                self.watcher.watch(path, RecursiveMode::Recursive)?;
                self.dirty.insert(sid.clone(), Instant::now());
            }
        }
        self.paths = next;
        Ok(())
    }
    pub fn poll(&mut self) -> Result<Vec<String>> {
        self.refresh()?;
        for event in self.changes.try_iter() {
            let event = event?;
            if event.kind.is_access() {
                continue;
            }
            for (sid, path) in &self.paths {
                if event.need_rescan() || event.paths.iter().any(|p| p.starts_with(path)) {
                    self.dirty.insert(sid.clone(), Instant::now());
                }
            }
        }
        let mut changed = Vec::new();
        let stable: Vec<_> = self
            .dirty
            .iter()
            .filter(|(sid, t)| {
                t.elapsed() >= Duration::from_millis(1200) && self.client.progress(sid).is_none()
            })
            .map(|(sid, _)| sid.clone())
            .collect();
        for sid in stable {
            let queue = self.client.pending_files(&sid, &self.paths[&sid])?;
            let plan = self.client.plan(&sid)?;
            if plan.queue != queue || plan.waiting == queue.is_empty() {
                self.client.change_plan(&sid, |p| {
                    p.waiting = !queue.is_empty();
                    p.queue = queue;
                })?;
                changed.push(sid.clone());
            }
            self.dirty.remove(&sid);
        }
        Ok(changed)
    }
}
