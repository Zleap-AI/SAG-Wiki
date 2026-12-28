use super::*;
use transfer::Tracked;
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Version {
    pub id: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_path: Option<String>,
    #[serde(default)]
    pub current_version: i64,
    pub current_modified: Option<i64>,
    pub version: i64,
    pub size: u64,
    pub time: i64,
    pub source: String,
    pub eid: String,
}
impl FolderSync {
    pub fn cleanup(&self) -> Result<()> {
        let mut db = self.conn()?;
        let tx = db.transaction()?;
        let now = (self.clock)();
        tx.execute(
            "DELETE FROM copies WHERE kind='old' AND stamp<=?",
            [now - 168 * 3600],
        )?;
        tx.execute("DELETE FROM archives WHERE NOT EXISTS (SELECT 1 FROM copies WHERE copies.sid=archives.sid)",[])?;
        tx.execute(
            "DELETE FROM intents WHERE stamp<=? AND k NOT LIKE 'recover/%'",
            [now - 86400],
        )?;
        tx.execute("DELETE FROM chunks WHERE stamp<=?", [now - 86400])?;
        tx.commit()?;
        Ok(())
    }
    fn history_key(&self, sid: &str) -> [u8; 32] {
        derive(&self.local, sid, "local/history")
    }
    pub(super) fn store_copy(
        &self,
        db: &Connection,
        sid: &str,
        kind: &str,
        ver: &Version,
        bytes: &[u8],
    ) -> Result<()> {
        let key = self.history_key(sid);
        let body = seal(&key, &format!("copy/{sid}/{}", ver.id), bytes)?;
        let meta = seal(
            &key,
            &format!("version/{sid}/{}", ver.id),
            &serde_json::to_vec(ver)?,
        )?;
        db.execute(
            "INSERT INTO copies(sid,cid,eid,kind,stamp,meta,body) VALUES (?,?,?,?,?,?,?)",
            params![sid, ver.id, ver.eid, kind, (self.clock)(), meta, body],
        )?;
        Ok(())
    }
    pub(super) fn archive(
        &self,
        db: &Connection,
        sid: &str,
        item: &Tracked,
        bytes: &[u8],
    ) -> Result<()> {
        let e = &item.entry;
        db.execute(
            "UPDATE copies SET kind='old',stamp=?3 WHERE sid=?1 AND eid=?2 AND kind='base'",
            params![sid, e.eid, (self.clock)()],
        )?;
        let ver = Self::base_version(item, id()?);
        self.store_copy(db, sid, "base", &ver, bytes)
    }
    fn base_version(item: &Tracked, id: String) -> Version {
        let e = &item.entry;
        Version {
            id,
            current_path: None,
            current_version: 0,
            current_modified: None,
            path: item.path.clone(),
            version: e.version,
            size: e.size,
            time: item.meta.modified,
            source: e.author.clone(),
            eid: e.eid.clone(),
        }
    }
    pub(super) fn move_baseline(&self, db: &Connection, sid: &str, item: &Tracked) -> Result<()> {
        let id: String = db.query_row(
            "SELECT cid FROM copies WHERE sid=? AND eid=? AND kind='base'",
            params![sid, item.entry.eid],
            |row| row.get(0),
        )?;
        let version = Self::base_version(item, id);
        let meta = seal(
            &self.history_key(sid),
            &format!("version/{sid}/{}", version.id),
            &serde_json::to_vec(&version)?,
        )?;
        db.execute(
            "UPDATE copies SET meta=? WHERE sid=? AND cid=?",
            params![meta, sid, version.id],
        )?;
        Ok(())
    }
    pub fn history(&self, sid: &str) -> Result<Vec<Version>> {
        self.copies(sid, "old")
    }
    pub(super) fn copies(&self, sid: &str, kind: &str) -> Result<Vec<Version>> {
        let db = self.conn()?;
        let mut q=db.prepare("SELECT c.cid,c.stamp,c.meta,t.record FROM copies c LEFT JOIN tracked t ON t.sid=c.sid AND t.eid=c.eid WHERE c.sid=? AND c.kind=? ORDER BY c.stamp DESC,c.rowid DESC")?;
        let mut rows = q.query([sid, kind])?;
        let mut list = Vec::new();
        while let Some(row) = rows.next()? {
            let cid: String = row.get(0)?;
            let raw: Vec<u8> = row.get(2)?;
            let mut data: Version = serde_json::from_slice(&unseal(
                &self.history_key(sid),
                &format!("version/{sid}/{cid}"),
                &raw,
            )?)?;
            if let Some(blob) = row.get::<_, Option<Vec<u8>>>(3)? {
                let item: Tracked = serde_json::from_slice(&unseal(
                    &self.local,
                    &format!("tracked/{sid}/{}", data.eid),
                    &blob,
                )?)?;
                data.current_path = Some(item.path);
                data.current_version = item.entry.version;
                data.current_modified = Some(item.meta.modified);
            }
            if kind == "old" {
                data.time = row.get(1)?;
            }
            list.push(data)
        }
        Ok(list)
    }
    pub fn preview(&self, sid: &str, cid: &str) -> Result<Vec<u8>> {
        let body: Vec<u8> = self.conn()?.query_row(
            "SELECT body FROM copies WHERE sid=? AND cid=? AND kind<>'base'",
            [sid, cid],
            |row| row.get(0),
        )?;
        unseal(&self.history_key(sid), &format!("copy/{sid}/{cid}"), &body)
    }
    pub fn comparison(&self, sid: &str, cid: &str) -> Result<Option<Vec<u8>>> {
        let conflict = self
            .conflicts(sid)?
            .into_iter()
            .find(|v| v.id == cid)
            .ok_or_else(|| anyhow!("history_missing"))?;
        let base: Option<(String, Vec<u8>)> = self
            .conn()?
            .query_row(
                "SELECT cid,body FROM copies WHERE sid=? AND eid=? AND kind='base'",
                params![sid, conflict.eid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        base.map(|(id, data)| unseal(&self.history_key(sid), &format!("copy/{sid}/{id}"), &data))
            .transpose()
    }
    pub fn export_copy(&self, sid: &str, cid: &str, path: &Path) -> Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| anyhow!("invalid_path"))?
            .canonicalize()?;
        ensure!(
            !self
                .spaces()?
                .iter()
                .any(|s| s.path.as_ref().is_some_and(|root| parent.starts_with(root))),
            "outside_required"
        );
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| anyhow!("invalid_path"))?;
        let data = self.preview(sid, cid)?;
        files::validate(name, &data)?;
        files::install(&parent, name, &data, None)
    }
    pub(super) fn restore_parents(&self, sid: &str, root: &Path, path: &str) -> Result<()> {
        for (index, _) in path.match_indices('/') {
            let parent = &path[..index];
            let dir = files::checked(root, parent)?;
            if !dir.try_exists()? {
                self.check_write(sid, root, parent)?;
                fs::create_dir(&dir)?;
            }
        }
        Ok(())
    }
    pub fn restore(&self, sid: &str, cid: &str, expected_version: i64) -> Result<()> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        ensure!(self.progress(sid).is_none(), "already_running");
        self.status_locked(sid)?;
        let record = self.read(sid)?;
        ensure!(record.is_writer(), "read_only");
        let root = record
            .info
            .path
            .as_deref()
            .ok_or_else(|| anyhow!("not_bound"))?;
        let version = self
            .history(sid)?
            .into_iter()
            .find(|e| e.id == cid)
            .ok_or_else(|| anyhow!("history_missing"))?;
        let base = self.tracked(sid)?;
        let old = base.get(&version.eid);
        ensure!(
            old.map_or(0, |v| v.entry.version) == expected_version,
            "revision_conflict"
        );
        let path = old.map_or(&version.path, |v| &v.path);
        let data = self.preview(sid, cid)?;
        files::validate(path, &data)?;
        let expected = old.map(|e| e.meta.hash.as_str());
        if old.is_none() {
            self.restore_parents(sid, root, path)?;
        }
        self.check_write(sid, root, path)?;
        files::install(root, path, &data, expected)?;
        self.event(sid, "applied", path);
        self.change_plan(sid, |p| p.waiting = true)?;
        Ok(())
    }
}

impl FolderSync {
    pub fn usage(&self, sid: &str) -> Result<(u64, u64)> {
        Ok(self.conn()?.query_row("SELECT count(*),coalesce(sum(length(body)-40),0) FROM copies WHERE sid=? AND kind='base'",[sid],|row|Ok((row.get(0)?,row.get(1)?)))?)
    }
}
