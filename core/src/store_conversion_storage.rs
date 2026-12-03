use super::*;
use std::io::ErrorKind;

pub(super) struct Migration {
    old: PathBuf,
    new: PathBuf,
    staged: tempfile::TempDir,
}

impl Store {
    pub(super) fn validate_conversion_storage(
        &self,
        storage: &ConversionStorage,
    ) -> Result<ConversionStorage> {
        let ConversionStorage::Custom { directory } = storage else {
            return Ok(storage.clone());
        };
        anyhow::ensure!(
            Path::new(directory).is_absolute(),
            "请选择资料文件夹之外的目录"
        );
        let path = Path::new(directory)
            .canonicalize()
            .context("无法打开所选保存目录")?;
        anyhow::ensure!(path.is_dir(), "请选择文件夹");
        let cache = path.join(crate::docling::OUTPUT_DIRECTORY);
        anyhow::ensure!(
            !crate::docling::in_output(&path)
                && !self
                    .roots()?
                    .iter()
                    .any(|root| cache.starts_with(&root.path)),
            "请选择资料文件夹之外的目录"
        );
        Ok(ConversionStorage::Custom {
            directory: path_text(&path)?,
        })
    }

    pub(super) fn conversion_directory(&self, root: &Path, storage: &ConversionStorage) -> PathBuf {
        let base = match storage {
            ConversionStorage::Library => return root.join(crate::docling::OUTPUT_DIRECTORY),
            ConversionStorage::AppData => self.docling.data_directory(),
            ConversionStorage::Custom { directory } => Path::new(directory),
        };
        base.join(crate::docling::OUTPUT_DIRECTORY)
            .join(hash(root.as_os_str().as_encoded_bytes()))
    }

    pub(super) fn conversion_path(
        &self,
        root: &Path,
        source: &Path,
        settings: &Settings,
    ) -> Result<PathBuf> {
        let directory = self.conversion_directory(root, &settings.conversion_storage);
        crate::docling::output_path_in(root, source, &directory)
    }

    pub(super) fn prepare_conversion_migration(
        &self,
        old: &ConversionStorage,
        new: &ConversionStorage,
    ) -> Result<Vec<Migration>> {
        let mut migrations = Vec::new();
        for root in self.roots()? {
            let root = Path::new(&root.path);
            let old = self.conversion_directory(root, old);
            let new = self.conversion_directory(root, new);
            if old == new {
                continue;
            }
            // Never traverse a linked managed directory during migration.
            let probe = root.join(".ownership");
            crate::docling::output_path_in(root, &probe, &old)?;
            crate::docling::output_path_in(root, &probe, &new)?;
            anyhow::ensure!(
                !new.starts_with(&old) && !old.starts_with(&new),
                "转换结果目录不能互相包含"
            );
            let parent = new.parent().unwrap();
            let metadata = match fs::symlink_metadata(&old) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    let has_results: bool = self.connection().query_row(
                        "SELECT EXISTS(SELECT 1 FROM conversions WHERE root=?)",
                        [path_text(root)?],
                        |row| row.get(0),
                    )?;
                    anyhow::ensure!(!has_results, "无法读取原转换结果目录：{}", old.display());
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            anyhow::ensure!(metadata.is_dir(), "原转换位置不是文件夹：{}", old.display());
            anyhow::ensure!(
                !new.try_exists()?,
                "目标位置已有转换结果：{}",
                new.display()
            );
            fs::create_dir_all(parent).context("无法创建转换结果目录")?;
            let staged = tempfile::tempdir_in(parent)?;
            for entry in walkdir::WalkDir::new(&old).min_depth(1) {
                let entry = entry?;
                let target = staged.path().join(entry.path().strip_prefix(&old)?);
                if entry.file_type().is_dir() {
                    fs::create_dir(&target)?;
                } else {
                    anyhow::ensure!(
                        entry.file_type().is_file(),
                        "转换目录含有无法迁移的文件：{}",
                        entry.path().display()
                    );
                    fs::copy(entry.path(), &target)?;
                }
            }
            migrations.push(Migration { old, new, staged });
        }
        Ok(migrations)
    }

    pub(super) fn commit_conversion_migration(
        &self,
        tx: rusqlite::Transaction<'_>,
        migrations: Vec<Migration>,
    ) -> Result<()> {
        for migration in &migrations {
            let old = path_text(&migration.old)?;
            let new = path_text(&migration.new)?;
            let prefix = format!("{old}{}", std::path::MAIN_SEPARATOR);
            for (table, column) in [
                ("conversions", "output"),
                ("documents", "path"),
                ("index_issues", "path"),
                ("note_sources", "path"),
            ] {
                tx.execute(&format!("UPDATE {table} SET {column}=?1||substr({column},length(?2)+1) WHERE instr({column},?3)=1"), params![new,old,prefix])?;
            }
            tx.execute(
                "UPDATE drafts SET value=json_set(value,'$.path',?1||substr(path,length(?2)+1)),
                    path=?1||substr(path,length(?2)+1) WHERE instr(path,?3)=1",
                params![new, old, prefix],
            )?;
        }
        if !migrations.is_empty() {
            tx.execute("UPDATE metadata SET version=version+1", [])?;
        }
        let mut published = Vec::new();
        let outcome = (|| -> Result<()> {
            for migration in &migrations {
                anyhow::ensure!(
                    !migration.new.try_exists()?,
                    "目标位置已有转换结果：{}",
                    migration.new.display()
                );
                fs::rename(migration.staged.path(), &migration.new)?;
                published.push(&migration.new);
            }
            tx.commit()?;
            Ok(())
        })();
        if let Err(error) = outcome {
            for new in published {
                fs::remove_dir_all(new).with_context(|| {
                    format!("{error}；请清理未完成的迁移目录 {}", new.display())
                })?;
            }
            return Err(error);
        }
        for Migration { old, new, .. } in migrations {
            // Do not discard anything added or edited outside SAG Wiki after staging.
            for entry in walkdir::WalkDir::new(&old).contents_first(true) {
                let entry = entry?;
                if entry.file_type().is_dir() {
                    if fs::read_dir(entry.path())?.next().is_none() {
                        fs::remove_dir(entry.path())?;
                    }
                } else if entry.file_type().is_file() {
                    let copied = new.join(entry.path().strip_prefix(&old)?);
                    if copied.is_file()
                        && crate::docling::fingerprint(entry.path())?
                            == crate::docling::fingerprint(&copied)?
                    {
                        fs::remove_file(entry.path())?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn conversion_source(&self, output: &Path) -> Result<Option<PathBuf>> {
        if !crate::docling::in_output(output) {
            return Ok(None);
        }
        Ok(self
            .connection()
            .query_row(
                "SELECT source FROM conversions WHERE output=? AND valid=1",
                [path_text(output)?],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .map(PathBuf::from))
    }

    pub(crate) fn authorize_image(&self, path: &Path) -> Result<PathBuf> {
        // Chat attachments live under the app data directory, not a library root.
        if let Ok(canonical) = path.canonicalize() {
            if canonical.starts_with(self.attachment_directory()) && canonical.is_file() {
                return Ok(canonical);
            }
        }
        if path
            .components()
            .any(|part| part.as_os_str() == ".sag-mineru-assets")
            && crate::docling::in_output(path)
        {
            let canonical = path.canonicalize()?;
            let path = canonical.as_path();
            let assets = path
                .ancestors()
                .find(|part| {
                    part.file_name()
                        .is_some_and(|name| name == ".sag-mineru-assets")
                })
                .context("转换配图路径无效")?;
            let parent = assets.parent().context("转换配图路径无效")?;
            let parent = if parent
                .file_name()
                .is_some_and(|name| name == ".sag-pdf-parts")
            {
                parent.parent().context("转换配图路径无效")?
            } else {
                parent
            };
            let prefix = format!("{}{}", path_text(parent)?, std::path::MAIN_SEPARATOR);
            let sources = {
                let db = self.connection();
                let mut query = db.prepare(
                    "SELECT source,output FROM conversions WHERE valid=1 AND instr(output,?)=1",
                )?;
                let rows = query
                    .query_map([prefix], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                rows
            };
            for (source, output) in sources {
                if Path::new(&output).parent() == Some(parent)
                    && self.authorize(Path::new(&source)).is_ok()
                {
                    return Ok(canonical);
                }
            }
        }
        self.authorize(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_an_index_removes_previously_indexed_private_chat_attachments() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let private = data.join(sag_protocol::photo::ATTACHMENT_DIRECTORY);
        std::fs::create_dir_all(&private).unwrap();
        let catalog = private.join("family.json");
        std::fs::write(&catalog, r#"{"name":"familyalbum"}"#).unwrap();
        let old_db = temp.path().join("old/sag.sqlite");
        let store = Store::open(&old_db).unwrap();
        let mut settings = store.settings().unwrap();
        settings.file_types.config = true;
        store.save_settings(&settings).unwrap();
        let root = store.add_root(&private).unwrap();
        store.scan_basic(&root, |_| {}).unwrap();
        assert_eq!(store.search_files("familyalbum", &[], 10).unwrap().len(), 1);
        drop(store);

        let db = data.join("sag.sqlite");
        std::fs::rename(old_db, &db).unwrap();
        assert!(Store::open_read_only(&db).err().unwrap().to_string().contains("可写"));
        let store = Store::open(&db).unwrap();
        assert!(store.search_files("familyalbum", &[], 10).unwrap().is_empty());
        assert!(store.files().unwrap().is_empty());
        assert!(store.roots().unwrap().is_empty());
        assert!(catalog.is_file());
    }
    #[test]
    fn read_only_attachment_check_requires_cleanup_for_converted_private_sources() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let live = root.join("live");
        let private = live.join(sag_protocol::photo::ATTACHMENT_DIRECTORY);
        fs::create_dir_all(&private).unwrap();
        let source = private.join("photo.jpg");
        fs::write(&source, b"stored photo").unwrap();
        let old_db = root.join("old/sag.sqlite");
        let old = Store::open(&old_db).unwrap();
        let registered = old.add_root(&root).unwrap();
        let output = crate::docling::output_path(&root, &source).unwrap();
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        fs::write(&output, "old image description").unwrap();
        old.connection().execute(
            "INSERT INTO conversions(source,root,source_hash,output,output_hash,valid) VALUES(?1,?2,'hash',?3,'hash',1)",
            params![path_text(&source).unwrap(), registered, path_text(&output).unwrap()],
        ).unwrap();
        drop(old);
        let db = live.join("sag.sqlite");
        fs::rename(old_db, &db).unwrap();
        assert!(Store::open_read_only(&db).err().unwrap().to_string().contains("可写"));
        let writer = Store::open(&db).unwrap();
        assert!(writer.conversion_source(&output).unwrap().is_none());
        assert!(output.is_file());
        let reader = Store::open_read_only(&db).unwrap();
        assert!(reader.document(&output).is_err());
        assert!(reader.entries(output.parent().unwrap(), true).unwrap().is_empty());
    }

    #[test]
    fn chat_attachments_are_authorized_for_display() {
        let directory = tempfile::tempdir().unwrap();
        let data = directory.path().join("data");
        let chat = data.join("chat-images");
        std::fs::create_dir_all(&chat).unwrap();
        let image = chat.join("0123456789abcdef0123456789abcdef.preview.jpg");
        std::fs::write(&image, b"preview").unwrap();
        let store = Store::open(&data.join("sag.sqlite")).unwrap();
        assert_eq!(
            store.authorize_image(&image).unwrap(),
            image.canonicalize().unwrap()
        );
        assert!(store
            .authorize_image(&directory.path().join("outside.jpg"))
            .is_err());
    }
}
