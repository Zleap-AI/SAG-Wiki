use super::*;
use files::Local;
use transfer::Entry;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Resolution {
    Both,
    Mine,
    Theirs,
}

impl FolderSync {
    pub fn conflicts(&self, sid: &str) -> Result<Vec<Version>> {
        self.copies(sid, "conflict")
    }
    pub(super) fn keep_conflict(&self, r: &Record, remote: &Entry, file: &Local) -> Result<()> {
        let sid = &r.info.sid;
        let data = files::read(r.info.path.as_ref().unwrap(), &file.path)?;
        ensure!(digest(&data) == file.hash, "local_changed");
        let id = enc(derive(
            &self.local,
            sid,
            &format!("conflict/{}/{}", remote.eid, file.hash),
        ));
        let db = self.conn()?;
        if db.query_row(
            "SELECT EXISTS(SELECT 1 FROM copies WHERE sid=? AND cid=? AND kind='conflict')",
            [sid, &id],
            |row| row.get::<_, bool>(0),
        )? {
            ensure!(self.preview(sid, &id)? == data, "invalid_copy");
            return Ok(());
        }
        let ver = Version {
            id,
            path: file.path.clone(),
            current_path: None,
            current_version: 0,
            current_modified: None,
            version: remote.version,
            size: file.size,
            time: file.modified,
            source: public(&r.device.seed),
            eid: remote.eid.clone(),
        };
        self.store_copy(&db, sid, "conflict", &ver, &data)
    }
    pub fn resolve(
        &self,
        sid: &str,
        cid: &str,
        choice: Resolution,
        expected_version: i64,
    ) -> Result<()> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        ensure!(self.progress(sid).is_none(), "already_running");
        self.status_locked(sid)?;
        let record = self.read(sid)?;
        let root = record
            .info
            .path
            .as_deref()
            .ok_or_else(|| anyhow!("not_bound"))?;
        let version = self
            .conflicts(sid)?
            .into_iter()
            .find(|v| v.id == cid)
            .ok_or_else(|| anyhow!("history_missing"))?;
        let (_, remote) = self.snapshot(&record)?;
        let current = remote
            .get(&version.eid)
            .ok_or_else(|| anyhow!("revision_conflict"))?;
        current.check(&record)?;
        let tracked = self.tracked(sid)?;
        let known = tracked.get(&version.eid);
        ensure!(
            known.map_or(0, |v| v.entry.version) == expected_version,
            "revision_conflict"
        );
        ensure!(
            known.map_or(
                current.kind == "deleted" && current.version == version.version,
                |v| current.sig == v.entry.sig
            ),
            "revision_conflict"
        );
        let data = self.preview(sid, cid)?;
        match choice {
            Resolution::Theirs => {
                let temp = tempfile::tempdir_in(self.db.parent().unwrap())?;
                let name = version.path.rsplit('/').next().unwrap();
                files::component(name)?;
                let path = temp.path().join(name);
                fs::write(&path, &data)?;
                (self.recycle)(&path)?;
            }
            Resolution::Mine => {
                ensure!(record.is_writer(), "read_only");
                let path = known.map_or(&version.path, |v| &v.path);
                files::validate(path, &data)?;
                if known.is_none() {
                    self.restore_parents(sid, root, path)?;
                }
                self.check_write(sid, root, path)?;
                files::install(root, path, &data, known.map(|v| v.meta.hash.as_str()))?;
                self.event(sid, "applied", path);
            }
            Resolution::Both => {
                ensure!(record.is_writer(), "read_only");
                let (stem, ext) = version
                    .path
                    .rsplit_once('.')
                    .ok_or_else(|| anyhow!("invalid_path"))?;
                self.restore_parents(sid, root, &version.path)?;
                let mut index = 1;
                loop {
                    let rel = format!("{stem} ({index}).{ext}");
                    if !files::checked(root, &rel)?.try_exists()? {
                        self.check_write(sid, root, &rel)?;
                        files::validate(&rel, &data)?;
                        files::install(root, &rel, &data, None)?;
                        self.event(sid, "applied", &rel);
                        break;
                    }
                    index += 1
                }
            }
        }
        if !matches!(choice, Resolution::Theirs) {
            self.change_plan(sid, |p| p.waiting = true)?;
        }
        self.conn()?.execute(
            "DELETE FROM copies WHERE sid=? AND cid=? AND kind='conflict'",
            [sid, cid],
        )?;
        Ok(())
    }
}
