//! Main knowledge-base data is queried read-only. Sync does not depend on the index watcher.
use super::*;

fn canonical_root(path: PathBuf) -> Result<PathBuf> {
    match path.canonicalize() {
        Ok(actual) => Ok(actual),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(path),
        Err(e) => Err(e.into()),
    }
}
impl FolderSync {
    fn library_db(&self) -> Result<Option<Connection>> {
        let path = self
            .db
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("sag.sqlite");
        if !path.try_exists()? {
            return Ok(None);
        }
        Ok(Some(Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?))
    }
    pub(super) fn check_publication(&self, folder: &Path) -> Result<()> {
        if let Some(db) = self.library_db()? {
            if db.table_exists(None, "published_sites")? {
                let mut q=db.prepare("SELECT folder_path FROM published_sites WHERE NOT coalesce(json_extract(sync_progress,'$.remoteRemoved'),0)")?;
                for row in q.query_map([], |row| row.get::<_, String>(0))? {
                    let site = canonical_root(PathBuf::from(row?))?;
                    ensure!(
                        !folder.starts_with(&site) && !site.starts_with(folder),
                        "published_overlap"
                    );
                }
            }
        }
        Ok(())
    }
    pub(super) fn check_write(&self, sid: &str, root: &Path, path: &str) -> Result<()> {
        let r = self.read(sid)?;
        ensure!(r.info.path.as_deref() == Some(root), "folder_unavailable");
        r.check_root()?;
        if let Some(db) = self.library_db()? {
            let full = root.join(path);
            let mut q = db.prepare("SELECT path FROM drafts")?;
            for row in q.query_map([], |row| row.get::<_, String>(0))? {
                ensure!(
                    !canonical_root(PathBuf::from(row?))?.starts_with(&full),
                    "unsaved_draft"
                );
            }
        }
        Ok(())
    }
}
