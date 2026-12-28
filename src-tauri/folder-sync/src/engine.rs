use super::*;
use transfer::{Entry, Meta, Tracked};
use unicode_normalization::UnicodeNormalization;

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
pub struct Report {
    pub review: Option<Review>,
    pub sent: usize,
    pub received: usize,
    pub skipped: Vec<Issue>,
    pub references: BTreeMap<String, Vec<String>>,
}

fn resolve(entries: &BTreeMap<String, (Entry, Meta)>, m: &Meta) -> Result<String> {
    let mut names = vec![m.name.as_str()];
    let mut parent = m.parent.as_str();
    while !parent.is_empty() {
        let (entry, owner) = entries
            .get(parent)
            .ok_or_else(|| anyhow!("parent_missing"))?;
        ensure!(entry.kind == "dir" && names.len() <= 128, "invalid_path");
        parent = &owner.parent;
        names.push(&owner.name)
    }
    names.reverse();
    Ok(names.join("/"))
}
impl FolderSync {
    pub fn bind(&self, sid: &str, path: &Path) -> Result<Space> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        let _binding = self.bindings.lock().unwrap();
        let mut record = self.read(sid)?;
        ensure!(record.info.path.is_none(), "already_joined");
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow!("invalid_path"))?;
        files::component(filename)?;
        let target = path
            .parent()
            .ok_or_else(|| anyhow!("invalid_path"))?
            .canonicalize()?
            .join(filename);
        self.check_binding(&target, None)?;
        if let Err(e) = fs::create_dir(&target) {
            match e.kind() {
                std::io::ErrorKind::AlreadyExists => bail!("name_collision"),
                std::io::ErrorKind::PermissionDenied => bail!("directory_readonly"),
                _ => return Err(e.into()),
            }
        }
        record.root_id = Some(files::identity(&target)?);
        record.info.path = Some(target);
        self.save(&record)
    }
    pub(super) fn tracked(&self, sid: &str) -> Result<BTreeMap<String, Tracked>> {
        let db = self.conn()?;
        let mut query = db.prepare("SELECT eid,record FROM tracked WHERE sid=?1")?;
        let mut rows = query.query([sid])?;
        let mut values = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let eid: String = row.get(0)?;
            let data: Vec<u8> = row.get(1)?;
            values.insert(
                eid.clone(),
                serde_json::from_slice(&unseal(
                    &self.local,
                    &format!("tracked/{sid}/{eid}"),
                    &data,
                )?)?,
            );
        }
        Ok(values)
    }
    fn record_item(
        &self,
        sid: &str,
        root: &Path,
        item: &Tracked,
        body: Option<&[u8]>,
        install: Option<(&Path, Option<&str>)>,
    ) -> Result<()> {
        let eid = &item.entry.eid;

        let mut db = self.conn()?;
        let tx = db.transaction()?;
        if let Some(data) = body {
            ensure!(digest(data) == item.meta.hash, "local_changed");
            self.archive(&tx, sid, item, data)?;
        } else if item.entry.kind == "file" {
            self.move_baseline(&tx, sid, item)?;
        }
        if let Some((root, expected)) = install {
            self.check_write(sid, root, &item.path)?;
            files::install(root, &item.path, body.unwrap(), expected)?;
        }
        let mut tracked = item.clone();
        tracked.identity = files::identity(&files::checked(root, &item.path)?)?;
        let bytes = seal(
            &self.local,
            &format!("tracked/{sid}/{eid}"),
            &serde_json::to_vec(&tracked)?,
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO tracked(sid,eid,record) VALUES (?1,?2,?3)",
            params![sid, eid, bytes],
        )?;

        tx.commit()?;
        if install.is_some() {
            self.event(sid, "applied", &item.path);
        }
        Ok(())
    }
    pub fn relocate(&self, sid: &str, root: &Path) -> Result<Space> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        let _binding = self.bindings.lock().unwrap();
        let mut record = self.read(sid)?;
        ensure!(self.progress(sid).is_none(), "already_running");
        ensure!(root.symlink_metadata()?.is_dir(), "folder_unavailable");
        let dest = root.canonicalize()?;
        self.check_binding(&dest, Some(sid))?;
        ensure!(
            record.root_id.as_ref() == Some(&files::identity(&dest)?),
            "wrong_folder"
        );
        record.info.path = Some(dest);
        self.save(&record)
    }
    pub(super) fn run(
        &self,
        sid: &str,
        confirmation: Option<deletions::Confirmation<'_>>,
    ) -> Result<Report> {
        let status = self.status(sid)?;
        let r = self.read(sid)?;
        let root = r.info.path.as_deref().ok_or_else(|| anyhow!("not_bound"))?;

        r.check_root()?;
        let scan = files::scan(root)?;
        let mut report = Report {
            skipped: scan.skipped,
            references: scan.references,
            ..Report::default()
        };
        let base = self.tracked(sid)?;
        let mut deleted = BTreeMap::new();
        let mut current = BTreeMap::new();
        let (mut head, snapshot) = self.snapshot(&r)?;
        for (id, entry) in snapshot {
            if let Some(old) = base.get(&id) {
                ensure!(
                    entry.version > old.entry.version
                        || entry.version == old.entry.version && entry.sig == old.entry.sig,
                    "invalid_proof"
                );
            }
            if let Some(meta) = entry.check(&r)? {
                current.insert(id, (entry, meta));
            } else {
                deleted.insert(id, entry);
            }
        }
        let mut by_path = BTreeMap::new();
        let mut remote = Vec::new();
        for (id, (e, m)) in &current {
            let path = resolve(&current, m)?;
            ensure!(
                by_path.insert(files::folded(&path), id.clone()).is_none(),
                "name_collision"
            );
            remote.push(Tracked {
                identity: String::new(),
                entry: e.clone(),
                meta: m.clone(),
                path,
            });
        }
        remote.sort_by_key(|v| files::rank(&v.path, v.entry.kind == "dir"));
        let local: BTreeMap<_, _> = scan
            .items
            .iter()
            .map(|f| (files::folded(&f.path), f))
            .collect();
        let (mut remote_moved, preserve) = match self.deletions(
            &r,
            status.epoch,
            &mut head,
            deletions::Inventory {
                base: &base,
                local: &local,
                current: &current,
                deleted: &deleted,
                skipped: &report.skipped,
            },
            confirmation,
        )? {
            deletions::Decision::Review(review) => {
                report.review = Some(review);
                return Ok(report);
            }
            deletions::Decision::Refresh => return self.run(sid, None),
            deletions::Decision::Ready { gone, preserve } => (gone, preserve),
        };
        // Renaming a directory moves its children on disk before their own entries run.
        let mut moved_parents = BTreeMap::<String, String>::new();
        for item in remote {
            let old = base.get(&item.entry.eid);
            if let Some(old) = old {
                // A locally deleted source cannot be renamed. Receive the new path
                // normally so an unsubmitted delete never wins over a remote rename.
                if old.path != item.path && local.contains_key(&files::folded(&old.path)) {
                    let bytes = if old.entry.oid != item.entry.oid {
                        Some(self.download(&r, &item)?)
                    } else {
                        None
                    };
                    let source = moved_parents
                        .get(&old.meta.parent)
                        .map(|parent| format!("{parent}/{}", old.meta.name))
                        .unwrap_or_else(|| old.path.clone());
                    // An editor's atomic save replaces the inode. Only move the regular file
                    // observed in this scan, then recheck its digest before replacing it.
                    let scanned = local.get(&files::folded(&old.path)).copied();
                    let expected = match scanned {
                        Some(file)
                            if !file.dir && item.entry.kind == "file" && file.path == old.path =>
                        {
                            &file.identity
                        }
                        _ => &old.identity,
                    };
                    let from = root.join(&source);
                    let to = files::checked(root, &item.path)?;
                    if from != to && from.try_exists()? {
                        let from = files::checked(root, &source)?;
                        ensure!(&files::identity(&from)? == expected, "local_changed");
                        self.check_write(sid, root, &source)?;
                        self.check_write(sid, root, &item.path)?;
                        files::relocate(&from, &to)?;
                        self.event(sid, "applied", &item.path);
                    }
                    ensure!(&files::identity(&to)? == expected, "name_collision");
                    if item.entry.kind == "dir" {
                        moved_parents.insert(item.entry.eid.clone(), item.path.clone());
                    }
                    remote_moved.insert(files::folded(&old.path));
                    if let Some(bytes) = bytes {
                        let file = local
                            .get(&files::folded(&old.path))
                            .or_else(|| local.get(&files::folded(&item.path)))
                            .ok_or_else(|| anyhow!("local_changed"))?;
                        if file.hash != old.meta.hash && file.hash != item.meta.hash {
                            let mut keep = (*file).clone();
                            keep.path = item.path.clone();
                            self.keep_conflict(&r, &item.entry, &keep)?;
                        }
                        self.record_item(
                            sid,
                            root,
                            &item,
                            Some(&bytes),
                            Some((root, Some(&file.hash))),
                        )?;
                        report.received += 1;
                    } else {
                        self.record_item(sid, root, &item, None, None)?;
                    }
                    continue;
                }
                if old.path == item.path
                    && old.entry.version == item.entry.version
                    && !preserve.contains(&item.entry.eid)
                {
                    continue;
                }
            }
            let here = local.get(&files::folded(&item.path));
            if let Some(file) = here {
                if file.hash == item.meta.hash && file.dir == (item.entry.kind == "dir") {
                    let body = if file.dir {
                        None
                    } else {
                        Some(files::read(root, &file.path)?)
                    };
                    self.record_item(sid, root, &item, body.as_deref(), None)?;
                    continue;
                }
                ensure!(
                    !file.dir && item.entry.kind == "file" && file.path == item.path,
                    "name_collision"
                );
                if !old.is_some_and(|v| v.meta.hash == file.hash) {
                    self.keep_conflict(&r, &item.entry, file)?;
                }
            }
            if item.entry.kind == "dir" {
                self.check_write(sid, root, &item.path)?;
                fs::create_dir(files::checked(root, &item.path)?)?;
                self.event(sid, "applied", &item.path);
                self.record_item(sid, root, &item, None, None)?;
            } else {
                let bytes = self.download(&r, &item)?;
                self.record_item(
                    sid,
                    root,
                    &item,
                    Some(&bytes),
                    Some((root, here.map(|v| v.hash.as_str()))),
                )?;
                report.received += 1;
            }
        }
        if r.is_writer() {
            let renamed: BTreeMap<_, _> = moved_parents
                .iter()
                .map(|(eid, path)| (base[eid].path.as_str(), path))
                .collect();
            let identities: BTreeMap<_, _> = base
                .values()
                .filter(|old| !local.contains_key(&files::folded(&old.path)))
                .map(|old| (&old.identity, old))
                .collect();
            for file in &scan.items {
                if remote_moved.contains(&files::folded(&file.path)) {
                    continue;
                }
                // Unsynced descendants moved with the directory after the scan.
                // The longest renamed prefix also handles nested directory moves.
                let moved;
                let file = if let Some(path) = file.path.rmatch_indices('/').find_map(|(i, _)| {
                    renamed
                        .get(&file.path[..i])
                        .map(|parent| format!("{parent}{}", &file.path[i..]))
                }) {
                    moved = files::Local {
                        path,
                        ..file.clone()
                    };
                    &moved
                } else {
                    file
                };
                let folded = files::folded(&file.path);
                let previous = if let Some(eid) = by_path.get(&folded) {
                    let Some(old) = base.get(eid) else { continue };
                    if current[eid].0.version != old.entry.version
                        || (old.meta.hash == file.hash && old.path.nfc().eq(file.path.nfc()))
                    {
                        continue;
                    }
                    ensure!(file.dir == (old.entry.kind == "dir"), "local_changed");
                    Some(old)
                } else if let Some(old) = identities.get(&file.identity) {
                    ensure!(
                        current
                            .get(&old.entry.eid)
                            .is_some_and(|(v, _)| v.version == old.entry.version),
                        "revision_conflict"
                    );
                    Some(*old)
                } else {
                    None
                };
                let parent = if let Some((parent, _)) = folded.rsplit_once('/') {
                    by_path
                        .get(parent)
                        .ok_or_else(|| anyhow!("parent_missing"))?
                        .clone()
                } else {
                    String::new()
                };
                if let Some(old) = previous {
                    if old.meta.parent == parent
                        && old.meta.name == file.path.rsplit('/').next().unwrap()
                        && old.meta.hash == file.hash
                    {
                        let mut item = old.clone();
                        item.path = file.path.clone();
                        self.record_item(sid, root, &item, None, None)?;
                        by_path.insert(folded, item.entry.eid);
                        continue;
                    }
                }
                let (item, body) =
                    self.upload(&r, parent, file, status.epoch, previous, &mut head)?;
                self.record_item(sid, root, &item, body.as_deref(), None)?;
                by_path.insert(folded, item.entry.eid);
                if body.is_some() {
                    report.sent += 1;
                }
            }
        }
        Ok(report)
    }
}
