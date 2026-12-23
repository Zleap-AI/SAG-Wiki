use super::*;
use crate::index_status::IndexLane;

// A destination can appear between validation and the move. Never replace it.
pub(crate) fn move_exclusive(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(not(windows))]
    {
        use rustix::fs::{renameat_with, RenameFlags, CWD};
        renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide = |path: &Path| path.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
        let (from, to) = (wide(from), wide(to));
        // Both paths are NUL-terminated and live for the duration of the call.
        if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

impl Store {
    // A drag always starts with siblings. Rewrite references once for the entire selection.
    pub(crate) fn move_entries(&self, paths: &[PathBuf], folder: &Path, data_dir: &Path) -> Result<(String, Vec<PathBuf>)> {
        let parent = paths.first().and_then(|p| p.parent()).context("请选择要添加的文件")?;
        let data = data_dir.canonicalize()?;
        let home = dirs::home_dir();
        let dest = self.authorize(folder)?;
        if dest != folder || !dest.is_dir() || crate::docling::in_output(folder) || dest == parent {
            bail!("无法移动到此文件夹")
        }
        let (_, root) = self.path_in_registered_root(dest)?;
        let (_, old_root) = self.path_in_registered_root(parent.to_owned())?;
        let mut names = HashSet::new();
        let mut targets = Vec::with_capacity(paths.len());
        for path in paths {
            if path.parent() != Some(parent) || self.authorize(path)? != *path
                || path == Path::new(&old_root) || folder.starts_with(path)
                || data.starts_with(path) || home.as_ref().is_some_and(|h| h.starts_with(path))
                || crate::docling::in_output(path) || !(path.is_file() || path.is_dir()) {
                bail!("无法移动到此文件夹")
            }
            let name = path.file_name().context("文件名无效")?;
            let target = folder.join(name);
            if !names.insert(name) || target.try_exists()? || target.is_symlink() || self.is_excluded(&target)? {
                bail!("已存在同名文件或文件夹")
            }
            targets.push(target);
        }
        let _storage = self.conversion_storage_access.read().unwrap();
        let settings = self.settings()?;
        let mut db = self.connection();
        let tx = db.transaction()?;
        for owner in [&old_root, &root] {
            if [IndexLane::Primary, IndexLane::Enhancement].iter().any(|lane| self.indexing.is_active(owner, *lane)) {
                bail!("请等待索引完成后再移动")
            }
        }
        let relocate = |path: &Path| {
            let relative = path.strip_prefix(parent).ok()?;
            names.contains(relative.iter().next()?).then(|| folder.join(relative))
        };
        // Converted Markdown and its figures live outside the source folder.
        // Move only owned artifacts, in the same rollback group as their sources.
        let mut derived = HashMap::new();
        {
            let mut query = tx.prepare("SELECT source,output,output_hash FROM conversions WHERE root=? AND valid=1")?;
            let mut rows = query.query([&old_root])?;
            while let Some(row) = rows.next()? {
                let source = PathBuf::from(row.get::<_, String>(0)?);
                let Some(dest) = relocate(&source) else { continue };
                let old = self.conversion_path(Path::new(&old_root), &source, &settings)?;
                if path_text(&old)? != row.get::<_,String>(1)? || !old.is_file()
                    || crate::docling::fingerprint(&old)? != row.get::<_,String>(2)? { continue; }
                let new = self.conversion_path(Path::new(&root), &dest, &settings)?;
                let images = crate::figures::figure_directory(&old)?;
                if images.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                    derived.insert(images, crate::figures::figure_directory(&new)?);
                }
                derived.insert(old, new);
            }
        }
        let prefix = path_text(parent)?;
        crate::data_directory::rewrite_references(&tx, Some(&prefix), relocate)?;
        if !derived.is_empty() {
            let cache = self.conversion_directory(Path::new(&old_root), &settings.conversion_storage);
            crate::data_directory::rewrite_references(&tx, Some(&path_text(&cache)?), |path| {
                if let Some(new) = derived.get(path) { return Some(new.clone()); }
                // References to figures point inside the moved figure directory.
                let parent = path.parent()?.parent()?;
                derived.get(parent).map(|dest| dest.join(path.strip_prefix(parent).unwrap()))
            })?;
        }
        for new in derived.values() {
            fs::create_dir_all(new.parent().unwrap())?;
            let path = path_text(new)?;
            tx.execute("UPDATE documents SET root=? WHERE path=?", params![root,path])?;
            tx.execute("UPDATE index_issues SET root=? WHERE path=?", params![root,path])?;
            tx.execute("INSERT OR IGNORE INTO pending_search_refresh SELECT id FROM documents WHERE path=?", [path])?;
        }
        for target in &targets {
            let value = path_text(target)?;
            let prefix = format!("{value}{}", std::path::MAIN_SEPARATOR);
            if old_root != root {
                for (table, key) in [("documents","path"), ("root_exclusions","path"), ("index_issues","path"),
                    ("conversions","source"), ("conversion_states","source"), ("conversion_failures","source")] {
                    tx.execute(&format!("UPDATE {table} SET root=?1 WHERE root=?2 AND ({key}=?3 OR instr({key},?4)=1)"),
                        params![root, old_root, value, prefix])?;
                }
            }
            tx.execute("INSERT OR IGNORE INTO pending_search_refresh SELECT id FROM documents WHERE path=?1 OR instr(path,?2)=1", params![value,prefix])?;
        }
        let mut moved = Vec::new();
        let result = (|| -> Result<()> {
            for (path, target) in paths.iter().zip(&targets).chain(&derived) {
                move_exclusive(path, target)?;
                moved.push((path, target));
            }
            tx.commit()?;
            Ok(())
        })();
        if let Err(error) = result {
            for (path, target) in moved.into_iter().rev() {
                move_exclusive(target, path)
                    .with_context(|| format!("{error} · {}", target.display()))?;
            }
            return Err(error);
        }
        *self.folder_times.lock().unwrap() = Default::default();
        Ok((root, targets))
    }
}
