use super::*;
use files::{folded, Local};
use std::collections::BTreeSet;
use transfer::{Entry, Meta, Tracked};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Review {
    pub paths: Vec<String>,
    pub token: String,
    pub incoming: bool,
    #[serde(default)]
    pub outgoing: Vec<String>,
    pub uncertain: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Confirmation<'a> {
    pub token: &'a str,
    pub keep: bool,
}
pub(super) enum Decision {
    Review(Review),
    Refresh,
    Ready {
        gone: BTreeSet<String>,
        preserve: BTreeSet<String>,
    },
}

pub(super) struct Inventory<'a> {
    pub base: &'a BTreeMap<String, Tracked>,
    pub local: &'a BTreeMap<String, &'a Local>,
    pub current: &'a BTreeMap<String, (Entry, Meta)>,
    pub deleted: &'a BTreeMap<String, Entry>,
    pub skipped: &'a [Issue],
}

impl Record {
    pub(super) fn check_root(&self) -> Result<()> {
        let root = self
            .info
            .path
            .as_ref()
            .ok_or_else(|| anyhow!("not_bound"))?;
        ensure!(
            root.symlink_metadata().is_ok_and(|m| m.is_dir())
                && self.root_id.as_ref() == Some(&files::identity(root)?),
            "folder_unavailable"
        );
        Ok(())
    }
}
impl FolderSync {
    pub(super) fn deletions(
        &self,
        r: &Record,
        epoch: i64,
        head: &mut i64,
        inventory: Inventory<'_>,
        confirmation: Option<Confirmation<'_>>,
    ) -> Result<Decision> {
        let Inventory {
            base,
            local,
            current,
            deleted,
            skipped,
        } = inventory;
        let root = r.info.path.as_deref().unwrap();
        let mut gone = BTreeSet::new();
        let ids: BTreeSet<_> = local.values().map(|f| &f.identity).collect();
        let mut removed = Vec::new();
        let mut unknown = Vec::new();
        for (eid, item) in base {
            let path = folded(&item.path);
            let here = local.get(&path).copied();
            if skipped.iter().any(|issue| {
                issue.reason != "missing_image" && Path::new(&item.path).starts_with(&issue.path)
            }) {
                continue;
            }
            if let Some(tomb) = deleted.get(eid) {
                removed.push((item, here, Some(tomb)));
            } else if !current.contains_key(eid) {
                // A full refresh after tombstones expired cannot prove a delete.
                unknown.push((item, here, Some(&item.entry)));
            } else if r.is_writer()
                && here.is_none()
                && !ids.contains(&item.identity)
                && current
                    .get(eid)
                    .is_some_and(|(entry, _)| entry.version == item.entry.version)
            {
                removed.push((item, None, None))
            }
        }
        // Never remove an encrypted parent of a surviving entry. Its other
        // children might have been edited or added while this device was offline.
        let candidates: BTreeSet<_> = removed
            .iter()
            .filter(|(_, _, t)| t.is_none())
            .map(|(v, _, _)| v.entry.eid.as_str())
            .collect();
        let mut preserve = BTreeSet::new();
        for (eid, (_, meta)) in current {
            if candidates.contains(eid.as_str()) {
                continue;
            }
            let mut parent = &meta.parent;
            while candidates.contains(parent.as_str()) && preserve.insert(parent.clone()) {
                parent = &current[parent].1.parent;
            }
        }
        removed.retain(|(item, _, _)| !preserve.contains(&item.entry.eid));
        let uncertain = !unknown.is_empty();
        if uncertain {
            removed = unknown;
        }
        let count = removed
            .iter()
            .filter(|(i, _, _)| i.entry.kind == "file")
            .count();
        let total = base.values().filter(|v| v.entry.kind == "file").count();
        if uncertain
            || count >= 20
            || count > 0 && count == total
            || confirmation.is_some() && !removed.is_empty()
        {
            let affected = removed
                .iter()
                .map(|(item, file, tomb)| {
                    (
                        &item.entry.eid,
                        item.entry.version,
                        &item.path,
                        file.map(|v| &v.hash),
                        tomb.map(|v| &v.sig),
                    )
                })
                .collect::<Vec<_>>();
            let token = digest(serde_json::to_vec(&(
                &r.info.sid,
                epoch,
                uncertain,
                affected,
            ))?);
            if confirmation.map(|c| c.token) != Some(token.as_str()) {
                return Ok(Decision::Review(Review {
                    token,
                    uncertain,
                    paths: removed.iter().map(|(v, _, _)| v.path.clone()).collect(),
                    outgoing: removed
                        .iter()
                        .filter(|(_, _, t)| t.is_none())
                        .map(|(v, _, _)| v.path.clone())
                        .collect(),
                    incoming: removed.iter().any(|(_, _, t)| t.is_some()),
                }));
            }
        }
        let keep = uncertain && confirmation.is_some_and(|v| v.keep);
        removed.sort_by_key(|(item, _, _)| std::cmp::Reverse(item.path.matches('/').count()));
        for (item, here, tomb) in removed {
            r.check_root()?;
            let sid = &r.info.sid;
            let eid = &item.entry.eid;
            self.step(sid, "delete", &item.path, 0, 1)?;
            if let Some(tomb) = tomb {
                if let Some(file) = here.filter(|_| !keep) {
                    ensure!(
                        file.dir == (item.entry.kind == "dir") && file.path == item.path,
                        "name_collision"
                    );
                    let target = files::checked(root, &file.path)?;
                    let keep_dir = file.dir && fs::read_dir(&target)?.next().transpose()?.is_some();
                    if !file.dir {
                        if item.meta.hash != file.hash {
                            self.keep_conflict(r, tomb, file)?
                        }
                        ensure!(
                            digest(files::read(root, &file.path)?) == file.hash,
                            "local_changed"
                        );
                    }
                    if !keep_dir {
                        self.check_write(sid, root, &item.path)?;
                        (self.recycle)(&target)?;
                        self.event(sid, "applied", &item.path);
                        gone.insert(folded(&item.path));
                    }
                }
            } else {
                ensure!(!root.join(&item.path).try_exists()?, "local_changed");
                let sig = signature(
                    &r.device.seed,
                    &[
                        "entry",
                        sid,
                        eid,
                        &item.entry.version.to_string(),
                        "deleted",
                        &epoch.to_string(),
                        "0",
                        &public(&r.device.seed),
                        "",
                        &digest([]),
                        "",
                    ],
                );
                self.commit(r,&id()?,head,json!({"op":"commit","eid":eid,"base":item.entry.version,"kind":"deleted","epoch":epoch,
 "object_epoch":0,"oid":"","meta":"","hashes":[],"sig":sig}))?;
            }
            let mut db = self.conn()?;
            let tx = db.transaction()?;
            tx.execute(
                "UPDATE copies SET kind='old',stamp=?3 WHERE sid=?1 AND eid=?2 AND kind='base'",
                params![sid, eid, (self.clock)()],
            )?;
            tx.execute("DELETE FROM tracked WHERE sid=? AND eid=?", [sid, eid])?;
            tx.commit()?;
        }
        // Re-evaluate the remaining entries before any ordinary changes. A
        // missing deletion marker and an active tombstone can occur together.
        if uncertain {
            return Ok(Decision::Refresh);
        }
        Ok(Decision::Ready { gone, preserve })
    }
}
