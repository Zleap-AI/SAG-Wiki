//! Desktop knowledge-base backups. The service helper receives secrets on stdin.
//! A bounded JSON inventory precedes the file stream. Only the inventory assigns
//! file roles. Archive paths are always relative to a role-specific directory.
use crate::{
    data_directory,
    docling::OUTPUT_DIRECTORY,
    models,
    store::{hash, path_text},
};
use age::secrecy::SecretString;
use anyhow::{ensure, Context, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use sag_protocol::{
    photo::ATTACHMENT_DIRECTORY,
    types::{ConversionStorage, Settings},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

const MAGIC: &[u8; 8] = b"SAGLIB01";
const MAX_LIST: usize = 64 * 1024 * 1024;
const KEYS: [&str; 4] = ["answer", "jev", "mineru:302", "mineru:official"];

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Request {
    Export {
        path: PathBuf,
        password: String,
        originals: bool,
        cache: bool,
        keys: bool,
    },
    Preview {
        path: PathBuf,
        password: String,
    },
    Restore {
        path: PathBuf,
        password: String,
        selection: Selection,
    },
}
#[derive(Deserialize)]
pub struct Selection {
    digest: String,
    destination: PathBuf,
    paths: BTreeMap<String, PathBuf>,
    keys: bool,
}
#[derive(Serialize, Deserialize)]
struct Folder {
    path: String,
    cache: String,
}
#[derive(Serialize, Deserialize)]
enum Area {
    Database,
    Photo,
    Document(usize),
    Conversion(usize),
}
#[derive(Serialize, Deserialize)]
struct Entry {
    area: Area,
    relative: String,
    size: u64,
    modified: SystemTime,
}
#[derive(Serialize, Deserialize)]
struct Inventory {
    data: String,
    folders: Vec<Folder>,
    originals: bool,
    cache: bool,
    documents: u64,
    conversations: u64,
    tasks: u64,
    keys: BTreeMap<String, String>,
    entries: Vec<Entry>,
}
impl Inventory {
    fn bytes(&self) -> Result<u64> {
        self.entries
            .iter()
            .try_fold(0u64, |n, e| n.checked_add(e.size).context("备份大小无效"))
    }
}
fn settings(db: &Connection) -> Result<Settings> {
    let text: Option<String> = db
        .query_row("SELECT value FROM preferences WHERE id=1", [], |r| r.get(0))
        .optional()?;
    Ok(text
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or_default())
}

// Apply the same policy before export and again before activating a restored DB.
fn sanitize(db: &Connection) -> Result<()> {
    db.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA secure_delete=ON; PRAGMA foreign_keys=ON;",
    )?;
    ensure!(
        !db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='trigger')",
            [],
            |r| r.get::<_, bool>(0)
        )?,
        "备份含不支持的数据库触发器"
    );
    let mut s = settings(db)?;
    s.mcp_servers.clear();
    for profile in s.model_profiles.values_mut() {
        profile.enabled_skills.clear();
        profile.mcp_servers.clear();
        profile.mcp_tools.retain(|id, _| id == crate::sag_mcp::ID);
    }
    s.model_proxy = Default::default();
    s.updates = Default::default();
    s.mineru.local_command = sag_protocol::mineru::MineruConfig::default().local_command;
    s.mineru.has_key = false;
    s.mineru.enabled = false;
    for model in [&mut s.answer, &mut s.jev] {
        model.has_key = false;
        model.headers = None;
        if let Ok(mut url) = reqwest::Url::parse(&model.url) {
            let _ = url.set_username("");
            let _ = url.set_password(None);
            url.set_query(None);
            url.set_fragment(None);
            model.url = url.to_string();
        }
    }
    s.conversion_storage = ConversionStorage::AppData;
    db.execute(
        "INSERT OR REPLACE INTO preferences(id,value) VALUES(1,?)",
        [serde_json::to_string(&s)?],
    )?;
    db.execute_batch("DROP TABLE IF EXISTS published_sites; DROP TABLE IF EXISTS subscribed_sites;
        DROP TABLE IF EXISTS attachment_backups;
        DROP TABLE IF EXISTS scheduled_summaries;
        DELETE FROM online_sources; DELETE FROM agent_artifact_settings;
        DELETE FROM chat_import_schedules; DELETE FROM conversations WHERE deleted<>0;
        UPDATE scheduled_tasks SET due=NULL,status='ready',config=json_set(config,'$.enabled',json('false'));
        UPDATE roots SET status='pending',error=NULL;")?;
    Ok(())
}
fn portable(path: &Path) -> Result<String> {
    let text = path_text(path)?;
    Ok(if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    })
}
fn valid_relative(s: &str) -> bool {
    s.split('/').all(|p| {
        !p.is_empty()
            && p != "."
            && p != ".."
            && !p.contains(['\\', ':', '\0'])
            && !p.ends_with([' ', '.'])
    })
}

fn export(
    data: &Path,
    out: &Path,
    password: &str,
    originals: bool,
    cache: bool,
    keys: bool,
) -> Result<Value> {
    ensure!(!keys || !password.is_empty(), "备份模型密钥需要设置密码");
    ensure!(
        password.is_empty() || password.trim().chars().count() >= 8,
        "备份密码至少需要 8 个字符"
    );
    let parent = out.parent().context("请选择保存位置")?.canonicalize()?;
    ensure!(
        !parent.starts_with(data) && !out.try_exists()?,
        "请在应用数据目录外选择新的文件名"
    );
    let _guard = sag_protocol::photo::attachment_guard(data)?;
    let temporary = tempfile::tempdir()?;
    let db_path = temporary.path().join("sag.sqlite");
    let live =
        Connection::open_with_flags(data.join("sag.sqlite"), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    live.execute("VACUUM INTO ?", [path_text(&db_path)?])?;
    let db = Connection::open(&db_path)?;
    let storage = settings(&db)?.conversion_storage;
    sanitize(&db)?;
    db.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
    let mut inventory = Inventory {
        data: portable(data)?,
        folders: vec![],
        originals,
        cache,
        documents: db.query_row("SELECT count(*) FROM documents", [], |r| r.get(0))?,
        conversations: db.query_row("SELECT count(*) FROM conversations", [], |r| r.get(0))?,
        tasks: db.query_row("SELECT count(*) FROM scheduled_tasks", [], |r| r.get(0))?,
        keys: BTreeMap::new(),
        entries: vec![],
    };
    if keys {
        for name in KEYS {
            if models::has_secret(data, name)? {
                inventory
                    .keys
                    .insert(name.into(), models::secret(data, name)?);
            }
        }
    }
    let mut files = vec![];
    let mut add = |area: Area, base: &Path, path: PathBuf| -> Result<()> {
        let relative = portable(path.strip_prefix(base)?)?;
        ensure!(
            valid_relative(&relative),
            "文件名无法跨系统迁移：{relative}"
        );
        let meta = path
            .symlink_metadata()
            .with_context(|| format!("请检查原文件是否存在：{}", path.display()))?;
        ensure!(
            meta.is_file()
                && path.canonicalize()? == base.canonicalize()?.join(path.strip_prefix(base)?),
            "文件不在备份范围内：{}",
            path.display()
        );
        inventory.entries.push(Entry {
            area,
            relative,
            size: meta.len(),
            modified: meta.modified()?,
        });
        files.push(path);
        Ok(())
    };
    // Only photos referenced by retained conversations belong in the backup.
    let photos = data.join(ATTACHMENT_DIRECTORY);
    let mut query=db.prepare("SELECT DISTINCT json_extract(i.value,'$.path') FROM conversations c,
        json_each(c.messages) m,json_each(m.value,'$.images') i WHERE json_type(i.value,'$.path')='text'")?;
    for row in query.query_map([], |r| r.get::<_, String>(0))? {
        let file = PathBuf::from(row?);
        if file.starts_with(&photos) && file.try_exists()? {
            let name = file.with_extension("json");
            add(Area::Photo, &photos, file)?;
            if name.try_exists()? {
                add(Area::Photo, &photos, name)?;
            }
        }
    }
    drop(query);
    let mut roots = db.prepare("SELECT path FROM roots ORDER BY path")?;
    for row in roots.query_map([], |r| r.get::<_, String>(0))? {
        let name = row?;
        let root = Path::new(&name);
        let idx = inventory.folders.len();
        let bucket = match &storage {
            ConversionStorage::Library => root.join(OUTPUT_DIRECTORY),
            ConversionStorage::AppData => data.join(OUTPUT_DIRECTORY).join(hash(name.as_bytes())),
            ConversionStorage::Custom { directory } => Path::new(directory)
                .join(OUTPUT_DIRECTORY)
                .join(hash(name.as_bytes())),
        };
        inventory.folders.push(Folder {
            path: portable(root)?,
            cache: portable(&bucket)?,
        });
        if originals {
            let mut q=db.prepare("SELECT path FROM documents WHERE root=?1 UNION SELECT source FROM conversions WHERE root=?1")?;
            let mut paths = BTreeSet::new();
            let mut checked = BTreeSet::new();
            for file in q.query_map([&name], |r| r.get::<_, String>(0))? {
                let path = PathBuf::from(file?);
                if path.starts_with(&bucket) || crate::docling::in_output(&path) {
                    continue;
                }
                for dir in path.ancestors().skip(1).take_while(|d| d.starts_with(root)) {
                    if !checked.insert(dir.to_path_buf()) {
                        break;
                    }
                    let ignore = dir.join(".sagignore");
                    if ignore.try_exists()? {
                        paths.insert(ignore);
                    }
                }
                paths.insert(path);
            }
            for path in paths {
                add(Area::Document(idx), root, path)?;
            }
        }
        if cache && bucket.try_exists()? {
            ensure!(!bucket.is_symlink(), "转换目录不能是符号链接");
            for file in walkdir::WalkDir::new(&bucket) {
                let file = file?;
                if file.file_type().is_file() {
                    add(Area::Conversion(idx), &bucket, file.into_path())?;
                }
            }
        }
    }
    drop(roots);
    db.close().map_err(|(_, e)| e)?;
    add(Area::Database, temporary.path(), db_path)?;
    let list = serde_json::to_vec(&inventory)?;
    ensure!(list.len() <= MAX_LIST, "备份清单过大");
    let mut output = tempfile::NamedTempFile::new_in(parent)?;
    output.write_all(MAGIC)?;
    output.write_all(&[u8::from(!password.is_empty())])?;
    let write = |dest: &mut dyn Write| -> Result<()> {
        let mut stream = zstd::Encoder::new(dest, 3)?;
        stream.include_checksum(true)?;
        stream.write_all(&(list.len() as u32).to_le_bytes())?;
        stream.write_all(&list)?;
        for (entry, path) in inventory.entries.iter().zip(files) {
            let mut file = File::open(&path)?;
            let written = io::copy(&mut file, &mut stream)?;
            ensure!(
                written == entry.size && file.metadata()?.modified()? == entry.modified,
                "备份期间文件有变化，请重试：{}",
                path.display()
            );
        }
        stream.finish()?;
        Ok(())
    };
    if password.is_empty() {
        write(output.as_file_mut())?;
    } else {
        let enc = age::Encryptor::with_user_passphrase(SecretString::from(password.to_owned()));
        let mut writer = enc.wrap_output(output.as_file_mut())?;
        write(&mut writer)?;
        writer.finish()?;
    }
    output.as_file().sync_all()?;
    output.persist_noclobber(out).map_err(|e| e.error)?;
    Ok(json!({"saved":true}))
}

fn normalize(value: &str) -> String {
    value.replace('\\', "/")
}
fn relocate(database: &Path, inv: &Inventory, paths: &[PathBuf], data: &Path) -> Result<()> {
    let mut db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.execute_batch("PRAGMA trusted_schema=OFF;")?;
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    ensure!(
        version == crate::store::INDEX_SCHEMA_VERSION,
        "索引版本不兼容，请使用相同版本恢复"
    );
    ensure!(
        db.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))? == "ok",
        "备份数据库已损坏"
    );
    sanitize(&db)?;
    ensure!(!inv.data.is_empty(), "备份数据目录无效");
    let mut prefixes = vec![(inv.data.clone(), data.to_owned())];
    let mut expected = BTreeSet::new();
    for (folder, path) in inv.folders.iter().zip(paths) {
        ensure!(
            !folder.path.is_empty()
                && !folder.cache.is_empty()
                && expected.insert(path_text(path)?),
            "资料文件夹位置重复"
        );
        prefixes.push((
            folder.cache.clone(),
            data.join(OUTPUT_DIRECTORY)
                .join(hash(path.as_os_str().as_encoded_bytes())),
        ));
        prefixes.push((folder.path.clone(), path.clone()));
    }
    prefixes.sort_by_key(|(old, _)| std::cmp::Reverse(old.len()));
    let tx = db.transaction()?;
    tx.execute_batch("PRAGMA defer_foreign_keys=ON")?;
    data_directory::rewrite_references(&tx, None, |path| {
        let raw = normalize(path.to_str()?);
        prefixes.iter().find_map(|(old, new)| {
            let relative = Path::new(&raw).strip_prefix(old).ok()?;
            if relative.as_os_str().is_empty() {
                return Some(new.clone());
            }
            valid_relative(relative.to_str()?).then(|| new.join(relative))
        })
    })?;
    let actual = tx
        .prepare("SELECT path FROM roots")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    ensure!(actual == expected, "文件夹与备份清单不一致");
    tx.commit()?;
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    db.close().map_err(|(_, e)| e)?;
    Ok(())
}

fn read_backup(
    source: &Path,
    location: &Path,
    path: &Path,
    password: &str,
    selection: Option<Selection>,
) -> Result<Value> {
    let mut input = File::open(path)?;
    let mut magic = [0; 9];
    input.read_exact(&mut magic)?;
    ensure!(
        &magic[..8] == MAGIC && magic[8] <= 1,
        "不支持的知识库备份格式"
    );
    let protected = magic[8] == 1;
    let reader: Box<dyn Read> = if protected {
        if password.is_empty() {
            ensure!(selection.is_none(), "请输入备份密码");
            return Ok(json!({"passwordRequired":true}));
        }
        let decryptor = age::Decryptor::new(input)?;
        let mut identity = age::scrypt::Identity::new(SecretString::from(password.to_owned()));
        identity.set_max_work_factor(20);
        Box::new(
            decryptor
                .decrypt(std::iter::once(&identity as &dyn age::Identity))
                .context("密码错误或备份已损坏")?,
        )
    } else {
        Box::new(input)
    };
    let mut stream = zstd::Decoder::new(reader)?;
    stream.window_log_max(27)?;
    let mut size = [0; 4];
    stream.read_exact(&mut size)?;
    let length = u32::from_le_bytes(size) as usize;
    ensure!(length <= MAX_LIST, "备份清单过大");
    let mut list = vec![0; length];
    stream.read_exact(&mut list)?;
    let digest = hash(&list);
    let inv: Inventory = serde_json::from_slice(&list)?;
    ensure!(
        protected || inv.keys.is_empty(),
        "未加密备份不能恢复模型密钥"
    );
    let bytes = inv.bytes()?;
    let Some(choice) = selection else {
        let folders=inv.folders.iter().map(|f|json!({"path":f.path,"available":Path::new(&f.path).is_absolute()&&Path::new(&f.path).is_dir()})).collect::<Vec<_>>();
        return Ok(
            json!({"digest":digest,"folders":folders,"originals":inv.originals,"cache":inv.cache,
            "documents":inv.documents,"conversations":inv.conversations,"tasks":inv.tasks,"bytes":bytes,"keys":!inv.keys.is_empty()}),
        );
    };
    ensure!(digest == choice.digest, "备份文件已更改，请重新选择");
    let parent = choice.destination.canonicalize()?;
    ensure!(
        parent.is_dir() && !parent.starts_with(source),
        "请选择应用数据目录以外的文件夹"
    );
    ensure!(bytes < fs2::available_space(&parent)?, "磁盘空间不足");
    let staged = tempfile::Builder::new()
        .prefix("SAG-Wiki-")
        .tempdir_in(&parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(staged.path(), fs::Permissions::from_mode(0o700))?;
    }
    let data = staged.path().join("data");
    fs::create_dir(&data)?;
    let mut roots = vec![];
    for folder in &inv.folders {
        let root = if inv.originals {
            let name = folder.path.rsplit('/').next().context("无效文件夹")?;
            ensure!(valid_relative(name), "备份中的文件夹名称无效");
            let base = staged.path().join("files");
            let mut dest = base.join(name);
            let mut suffix = 2;
            while dest.try_exists()? {
                dest = base.join(format!("{name}-{suffix}"));
                suffix += 1;
            }
            fs::create_dir_all(&base)?;
            fs::create_dir(&dest)?;
            dest
        } else {
            let existing = choice
                .paths
                .get(&folder.path)
                .context("请选择原文件位置")?
                .canonicalize()?;
            ensure!(
                existing.is_dir()
                    && !parent.starts_with(&existing)
                    && !existing.starts_with(source),
                "请将备份恢复到资料和应用数据目录之外"
            );
            existing
        };
        roots.push(root);
    }
    let database = data.join("sag.sqlite");
    for item in &inv.entries {
        ensure!(valid_relative(&item.relative), "无效的备份路径");
        let target = match item.area {
            Area::Database => {
                ensure!(item.relative == "sag.sqlite", "无效的数据库文件");
                database.clone()
            }
            Area::Photo => data.join(ATTACHMENT_DIRECTORY).join(&item.relative),
            Area::Document(i) => {
                ensure!(inv.originals, "备份不含原文件");
                roots
                    .get(i)
                    .context("无效的文件夹编号")?
                    .join(&item.relative)
            }
            Area::Conversion(i) => {
                ensure!(inv.cache, "备份不含转换缓存");
                let root = roots.get(i).context("无效的转换目录编号")?;
                data.join(OUTPUT_DIRECTORY)
                    .join(hash(root.as_os_str().as_encoded_bytes()))
                    .join(&item.relative)
            }
        };
        fs::create_dir_all(target.parent().context("备份路径无效")?)?;
        let mut file = File::create_new(&target)?;
        let copied = io::copy(&mut (&mut stream).take(item.size), &mut file)?;
        ensure!(copied == item.size, "备份文件不完整");
        file.set_modified(item.modified)?;
    }
    ensure!(stream.read(&mut [0])? == 0, "备份中有多余数据");
    relocate(&database, &inv, &roots, &data)?;
    if choice.keys {
        for (kind, key) in &inv.keys {
            ensure!(KEYS.contains(&kind.as_str()), "不支持的凭据类型");
            models::save_secret(&data, kind, key)?;
        }
    }
    // No files have been placed in existing roots. Never remove the new
    // directory after publishing the location, even if the helper exits early.
    let _guard = crate::cli_service::lock_instance(source)?;
    data_directory::switch_location(Some(source), &data, location)?;
    let _ = staged.keep();
    Ok(json!({"directory":data}))
}

pub fn run(data: &Path, location: &Path, request: Request) -> Result<Value> {
    let data = data.canonicalize()?;
    match request {
        Request::Export {
            path,
            password,
            originals,
            cache,
            keys,
        } => export(&data, &path, &password, originals, cache, keys),
        Request::Preview { path, password } => read_backup(&data, location, &path, &password, None),
        Request::Restore {
            path,
            password,
            selection,
        } => read_backup(&data, location, &path, &password, Some(selection)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn roundtrip_index_and_files_without_private_connections() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path().canonicalize()?;
        let data = base.join("source");
        let location = base.join("location.json");
        let root = base.join("笔记");
        fs::create_dir(&root)?;
        fs::create_dir_all(data.join(ATTACHMENT_DIRECTORY))?;
        let photo = data.join(ATTACHMENT_DIRECTORY).join("test.jpg");
        fs::write(&photo, "photo")?;
        let cache = data
            .join(OUTPUT_DIRECTORY)
            .join(hash(root.as_os_str().as_encoded_bytes()));
        fs::create_dir_all(&cache)?;
        fs::write(cache.join("parse.md"), "cache")?;
        let note = root.join("note.md");
        fs::write(&note, "# Paper\n\nBrass telescope")?;
        fs::write(root.join("private.env"), "not indexed")?;
        let store = Store::open_with_location(&data.join("sag.sqlite"), &location)?;
        let id = store.add_root(&root)?;
        store.index_file(&id, &note, 100)?;
        models::save_secret(&data, "answer", "demo-only")?;
        {
            let db = store.connection();
            db.execute_batch(
                "CREATE TABLE published_sites(management_key TEXT);
                INSERT INTO published_sites VALUES('example');
                INSERT INTO conversations VALUES('removed','removed','[]',1,1);
                INSERT INTO scheduled_tasks(id,config,due) VALUES('task','{\"enabled\":true}',1);
                INSERT INTO scheduled_summaries VALUES('task','batch','private summary',1);",
            )?;
            db.execute(
                "INSERT INTO conversations VALUES('kept','kept',?,2,0)",
                [json!([{"images":[{"path":photo}]}]).to_string()],
            )?;
        }
        let archive = base.join("library.sagbackup");
        export(&data, &archive, "", true, true, false)?;
        let info = read_backup(&data, &location, &archive, "", None)?;
        assert_eq!(info["documents"], 1);
        assert_eq!(info["conversations"], 1);
        assert_eq!(info["tasks"], 1);
        assert_eq!(info["keys"], false);
        drop(store);
        let choice = Selection {
            digest: info["digest"].as_str().unwrap().into(),
            destination: base.clone(),
            paths: BTreeMap::new(),
            keys: false,
        };
        let result = read_backup(&data, &location, &archive, "", Some(choice))?;
        let new_data = PathBuf::from(result["directory"].as_str().unwrap());
        let restored = new_data.parent().unwrap().join("files/笔记");
        assert_eq!(fs::read(restored.join("note.md"))?, fs::read(&note)?);
        assert!(!restored.join("private.env").exists());
        assert_eq!(
            fs::read(
                new_data
                    .join(OUTPUT_DIRECTORY)
                    .join(hash(restored.as_os_str().as_encoded_bytes()))
                    .join("parse.md")
            )?,
            b"cache"
        );
        assert_eq!(fs::read(new_data.join("chat-images/test.jpg"))?, b"photo");
        assert!(!new_data.join("credentials.json").exists());
        assert!(data.join("sag.sqlite").exists());
        let opened = Store::open_with_location(&new_data.join("sag.sqlite"), &location)?;
        let page = opened.search_quick_page(
            "telescope",
            &[path_text(&restored)?],
            1,
            &tokio_util::sync::CancellationToken::new(),
        )?;
        assert_eq!(page.pagination.total, 1);
        let db = opened.connection();
        assert_eq!(
            db.query_row("SELECT count(*) FROM scheduled_summaries", [], |row| row
                .get::<_, i64>(0))?,
            0
        );
        assert!(!db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='published_sites')",
            [],
            |r| r.get::<_, bool>(0)
        )?);
        assert!(db.query_row(
            "SELECT due IS NULL AND NOT json_extract(config,'$.enabled') FROM scheduled_tasks",
            [],
            |r| r.get::<_, bool>(0)
        )?);
        Ok(())
    }

    #[test]
    fn encrypted_index_only_requires_password_and_rebinds_folder() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path().canonicalize()?;
        let data = base.join("data");
        let loc = base.join("location.json");
        let archive = base.join("copy.sagbackup");
        let old = base.join("old");
        let new = base.join("new");
        fs::create_dir(&old)?;
        let store = Store::open_with_location(&data.join("sag.sqlite"), &loc)?;
        let id = store.add_root(&old)?;
        fs::write(old.join("plan.md"), "equipment")?;
        store.index_file(&id, &old.join("plan.md"), 100)?;
        drop(store);
        models::save_secret(&data, "answer", "test-key")?;
        assert!(export(&data, &archive, "", false, false, true).is_err());
        export(&data, &archive, "password", false, false, true)?;
        assert_eq!(
            read_backup(&data, &loc, &archive, "", None)?["passwordRequired"],
            true
        );
        assert!(read_backup(&data, &loc, &archive, "incorrect", None).is_err());
        let info = read_backup(&data, &loc, &archive, "password", None)?;
        assert_eq!(info["keys"], true);
        fs::rename(&old, &new)?;
        let selection = Selection {
            digest: info["digest"].as_str().unwrap().into(),
            destination: base.clone(),
            paths: BTreeMap::from([(portable(&old)?, new.clone())]),
            keys: true,
        };
        let result = read_backup(&data, &loc, &archive, "password", Some(selection))?;
        let target = Path::new(result["directory"].as_str().unwrap());
        assert_eq!(models::secret(target, "answer")?, "test-key");
        let opened = Store::open_with_location(&target.join("sag.sqlite"), &loc)?;
        assert_eq!(opened.indexed_file_count(&new)?, 1);
        assert!(!target.parent().unwrap().join("files").exists());
        Ok(())
    }

    #[test]
    fn truncated_backup_does_not_switch_database() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path().canonicalize()?;
        let data = base.join("source");
        let loc = base.join("location.json");
        drop(Store::open_with_location(&data.join("sag.sqlite"), &loc)?);
        let file = base.join("test.sagbackup");
        export(&data, &file, "", true, false, false)?;
        let info = read_backup(&data, &loc, &file, "", None)?;
        File::options()
            .write(true)
            .open(&file)?
            .set_len(file.metadata()?.len() - 4)?;
        let selection = Selection {
            digest: info["digest"].as_str().unwrap().into(),
            destination: base,
            paths: BTreeMap::new(),
            keys: false,
        };
        assert!(read_backup(&data, &loc, &file, "", Some(selection)).is_err());
        assert!(!loc.exists());
        for bad in ["../a", "/abs", "C:/dir", "a/../../b", "a\\b", "file:other"] {
            assert!(!valid_relative(bad));
        }
        Ok(())
    }
}
