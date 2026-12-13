use super::{Entry, Store};
use anyhow::Result;
use notify::{event::ModifyKind, Event, EventKind};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::{Duration, Instant, UNIX_EPOCH},
};
use walkdir::WalkDir;

#[derive(Default)]
pub(super) struct Cache {
    generation: u64,
    show_hidden: bool,
    excluded: HashSet<PathBuf>,
    values: HashMap<PathBuf, (Instant, Option<u64>)>,
}

impl Store {
    pub(crate) fn invalidate_folder_times(&self, event: &notify::Result<Event>) {
        let mut cache = self.folder_times.lock().unwrap();
        let event = match event {
            Ok(e) if !e.need_rescan() && matches!(e.kind, EventKind::Access(_)) => return,
            Ok(e) if !e.need_rescan() && !e.paths.is_empty() => e,
            _ => {
                cache.generation += 1;
                cache.values.clear();
                return;
            }
        };
        cache.generation += 1;
        for path in &event.paths {
            for ancestor in path.ancestors() {
                cache.values.remove(ancestor);
            }
            if matches!(event.kind, EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))) {
                cache.values.retain(|dir, _| !dir.starts_with(path));
            }
        }
    }

    pub(crate) fn fill_folder_times(&self, entries: &mut [Entry], show_hidden: bool) -> Result<()> {
        let excluded: HashSet<_> = self.excluded_directories()?.into_iter().map(PathBuf::from)
            .chain(self.private_attachment_paths()).collect();
        let generation = {
            let mut cache = self.folder_times.lock().unwrap();
            if cache.show_hidden != show_hidden || cache.excluded != excluded {
                cache.generation += 1;
                cache.values.clear();
                cache.show_hidden = show_hidden;
                cache.excluded = excluded.clone();
            }
            // Recheck on the next visit even if the filesystem missed a notification.
            cache.values.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(60));
            cache.generation
        };
        for entry in entries.iter_mut().filter(|item| item.directory && !item.symlink) {
            let dir = PathBuf::from(&entry.path);
            if let Some((_, time)) = self.folder_times.lock().unwrap().values.get(&dir) {
                entry.modified_ms = *time;
                continue;
            }
            // Do not hold the cache lock during disk IO or follow directory links.
            let mut latest = None;
            let mut complete = true;
            let walker = WalkDir::new(&dir).follow_root_links(false).into_iter().filter_entry(|item| {
                (show_hidden || !item.file_name().to_string_lossy().starts_with('.'))
                    && !excluded.contains(item.path())
            });
            for item in walker {
                let modified = match item {
                    Ok(file) if file.file_type().is_file() => {
                        if crate::docling::converted_markdown(file.path()) && self.authorize(file.path()).is_err() {
                            continue;
                        }
                        std::fs::symlink_metadata(file.path()).and_then(|m| m.modified()).map_err(anyhow::Error::from)
                    }
                    Ok(_) => continue,
                    Err(error) => Err(error.into()),
                };
                match modified {
                    Ok(time) => latest = latest.max(time.duration_since(UNIX_EPOCH).ok().map(|t| t.as_millis() as u64)),
                    Err(error) => {
                        complete = false;
                        eprintln!("无法读取文件修改时间 {}：{error}", dir.display());
                    }
                }
            }
            entry.modified_ms = latest;
            let mut cache = self.folder_times.lock().unwrap();
            if complete && generation == cache.generation && cache.values.len() < 4096 {
                cache.values.insert(dir, (Instant::now(), latest));
            }
        }
        Ok(())
    }
}
