pub mod config;
pub(crate) mod images;
mod publish_images;
pub use publish_images::*;
use crate::{error, AppState};
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::Path, sync::Arc};
use tauri::{Manager, State};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Site {
    Published {
        path: String,
        owner: String,
    },
    Subscribed {
        #[serde(rename = "localPath")]
        local_path: String,
        #[serde(rename = "rssUrl")]
        rss_url: String,
        credential: Option<String>,
    },
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Record {
    id: String,
    code: String,
    #[serde(flatten)]
    site: Site,
    settings: Value,
    progress: Value,
}

fn database(window: &tauri::Window, state: &AppState) -> Result<Connection, String> {
    if window.label() != "main" {
        return Err("无权访问网站记录".into());
    }
    Connection::open_with_flags(
        state.data_dir.join("sag.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_WRITE,
    )
    .map_err(error)
}

fn load(db: &Connection) -> rusqlite::Result<Vec<Record>> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS published_sites (
            id TEXT PRIMARY KEY NOT NULL, site_id TEXT NOT NULL UNIQUE,
            management_key TEXT NOT NULL, folder_path TEXT NOT NULL,
            settings TEXT NOT NULL, sync_progress TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS subscribed_sites (
            id TEXT PRIMARY KEY NOT NULL, site_id TEXT NOT NULL UNIQUE,
            rss_url TEXT NOT NULL, read_credential TEXT, local_path TEXT NOT NULL,
            settings TEXT NOT NULL, sync_progress TEXT NOT NULL
        );",
    )?;
    let mut records = Vec::new();
    let mut published = db.prepare("SELECT id, site_id, management_key, folder_path, settings, sync_progress FROM published_sites")?;
    let mut rows = published.query([])?;
    while let Some(row) = rows.next()? {
        records.push(Record {
            id: row.get(0)?,
            code: row.get(1)?,
            site: Site::Published {
                owner: row.get(2)?,
                path: row.get(3)?,
            },
            settings: row.get(4)?,
            progress: row.get(5)?,
        });
    }
    let mut subscribed = db.prepare("SELECT id, site_id, rss_url, read_credential, local_path, settings, sync_progress FROM subscribed_sites")?;
    let mut rows = subscribed.query([])?;
    while let Some(row) = rows.next()? {
        records.push(Record {
            id: row.get(0)?,
            code: row.get(1)?,
            site: Site::Subscribed {
                rss_url: row.get(2)?,
                credential: row.get(3)?,
                local_path: row.get(4)?,
            },
            settings: row.get(5)?,
            progress: row.get(6)?,
        });
    }
    Ok(records)
}

fn store(db: &Connection, record: Record) -> rusqlite::Result<()> {
    let Record {
        id,
        code,
        site,
        settings,
        progress,
    } = record;
    match site {
        Site::Published {owner, path} => db.execute(
            "INSERT INTO published_sites (id,site_id,management_key,folder_path,settings,sync_progress)
             VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET
             folder_path=excluded.folder_path, settings=excluded.settings, sync_progress=excluded.sync_progress",
            params![id,code,owner,path,settings,progress],
        )?,
        Site::Subscribed {rss_url, credential, local_path} => db.execute(
            "INSERT INTO subscribed_sites (id,site_id,rss_url,read_credential,local_path,settings,sync_progress)
             VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO UPDATE SET
             rss_url=excluded.rss_url,read_credential=excluded.read_credential,local_path=excluded.local_path,
             settings=excluded.settings,sync_progress=excluded.sync_progress",
            params![id,code,rss_url,credential,local_path,settings,progress],
        )?,
    };
    Ok(())
}

fn delete(db: &Connection, id: &str, published: bool) -> rusqlite::Result<usize> {
    let sql = if published {
        "DELETE FROM published_sites WHERE id=?1"
    } else {
        "DELETE FROM subscribed_sites WHERE id=?1"
    };
    db.execute(sql, [id])
}

#[tauri::command]
pub fn list_sites(
    window: tauri::Window,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<Record>, String> {
    load(&database(&window, &state)?).map_err(error)
}

#[tauri::command]
pub fn save_site(
    window: tauri::Window,
    state: State<'_, Arc<AppState>>,
    record: Record,
) -> Result<(), String> {
    store(&database(&window, &state)?, record).map_err(error)
}

#[tauri::command]
pub fn delete_site(
    window: tauri::Window,
    state: State<'_, Arc<AppState>>,
    id: String,
    published: bool,
) -> Result<(), String> {
    delete(&database(&window, &state)?, &id, published)
        .map(|_| ())
        .map_err(error)
}

fn ensure_subscription_dir(dir: std::path::PathBuf) -> Result<std::path::PathBuf, String> {
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if !fs::symlink_metadata(&dir)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("订阅目录异常".into());
    }
    Ok(dir)
}

fn validate_subscription(
    window: &tauri::Window,
    channel: &str,
    folder: &str,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("无权访问订阅目录".into());
    }
    let site = channel.len() == 12
        && channel
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    if !site {
        return Err("网站无效".into());
    }
    if folder.is_empty()
        || folder.len() > 220
        || folder.starts_with('.')
        || folder.contains(['/', '\\', ':'])
        || folder.contains(char::is_control)
    {
        return Err("无效订阅目录".into());
    }
    Ok(())
}

fn subscription_root(documents: &Path) -> Result<std::path::PathBuf, String> {
    let library = ensure_subscription_dir(documents.join("sag-wiki"))?;
    ensure_subscription_dir(library.join("subscriptions"))
}

fn site_directory(root: &Path, folder: &str, channel: &str) -> Result<std::path::PathBuf, String> {
    // Keep a site's directory on re-subscribe, without mixing identical titles or user files.
    for name in [folder.to_string(), format!("{folder} ({channel})")] {
        let dir = root.join(name);
        let marker = dir.join(format!(".sag-{channel}"));
        match fs::create_dir(&dir) {
            Ok(()) => {
                fs::File::create_new(marker).map_err(error)?;
                return Ok(dir);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if fs::symlink_metadata(&dir).map_err(error)?.is_dir()
                    && marker.try_exists().map_err(error)?
                {
                    return Ok(dir);
                }
            }
            Err(e) => return Err(error(e)),
        }
    }
    Err("订阅文件夹已被占用".into())
}

#[tauri::command]
pub fn channel_folder(
    window: tauri::Window,
    channel: String,
    folder: String,
) -> Result<String, String> {
    validate_subscription(&window, &channel, &folder)?;
    let root = subscription_root(&dirs::document_dir().ok_or("无法获取文稿目录")?)?;
    Ok(site_directory(&root, &folder, &channel)?
        .to_string_lossy()
        .into_owned())
}

#[tauri::command]
pub async fn save_discover_article(
    window: tauri::Window,
    channel: String,
    name: String,
    body: String,
    origin: String,
    credential: Option<String>,
) -> Result<Value, String> {
    validate_subscription(&window, &channel, "clippings")?;
    let documents = dirs::document_dir().ok_or("无法获取文稿目录")?;
    save_clipping(
        &documents,
        &channel,
        &name,
        body,
        &origin,
        credential.as_deref(),
    )
    .await
    .map_err(error)
}

async fn save_clipping(
    documents: &Path,
    channel: &str,
    name: &str,
    body: String,
    origin: &str,
    credential: Option<&str>,
) -> anyhow::Result<Value> {
    let root = ensure_subscription_dir(documents.join("sag-wiki")).map_err(anyhow::Error::msg)?;
    let dir = ensure_subscription_dir(root.join("clippings")).map_err(anyhow::Error::msg)?;
    let (body, missing) = images::localize(&dir, body, Some((channel, origin, credential))).await?;
    // A one-off download never overwrites an existing clipping or creates a subscription.
    let saved = save(&root, "clippings", name, &body, None)?;
    Ok(serde_json::json!({"path":dir.join(saved), "missingImages":missing}))
}

#[tauri::command]
pub async fn save_channel_document(
    window: tauri::Window,
    channel: String,
    folder: String,
    local_path: String,
    name: String,
    body: String,
    previous: Option<String>,
    origin: String,
    credential: Option<String>,
) -> Result<Value, String> {
    validate_subscription(&window, &channel, &folder)?;
    let legacy = window
        .path()
        .app_local_data_dir()
        .map_err(error)?
        .join("Subscriptions");
    let root = if legacy.join(&channel).join(&folder) == Path::new(&local_path) {
        ensure_subscription_dir(ensure_subscription_dir(legacy)?.join(&channel))?
    } else {
        let root = subscription_root(&dirs::document_dir().ok_or("无法获取文稿目录")?)?;
        let dir = root.join(&folder);
        if dir != Path::new(&local_path)
            || !fs::symlink_metadata(&dir).map_err(error)?.is_dir()
            || !dir
                .join(format!(".sag-{channel}"))
                .try_exists()
                .map_err(error)?
        {
            return Err("订阅目录异常".into());
        }
        root
    };
    let dir = ensure_subscription_dir(root.join(&folder))?;
    let (body, missing) = images::localize(&dir, body, Some((&channel, &origin, credential.as_deref())))
        .await.map_err(error)?;
    let name = save(&root, &folder, &name, &body, previous.as_deref()).map_err(error)?;
    Ok(
        serde_json::json!({"name":name,"localSha256":format!("{:x}",Sha256::digest(&body)),"missingImages":missing}),
    )
}
fn save(
    root: &Path,
    channel: &str,
    name: &str,
    body: &str,
    previous: Option<&str>,
) -> anyhow::Result<String> {
    anyhow::ensure!(
        name.len() <= 240
            && !name.starts_with('.')
            && name.to_ascii_lowercase().ends_with(".md")
            && !name.contains(['/', '\\', ':'])
            && !name.contains(char::is_control)
            && body.len() <= 5 * 1024 * 1024
            && !body.contains('\0'),
        "无效 Markdown 文件"
    );
    let dir = root.join(channel);
    for part in [root, dir.as_path()] {
        fs::create_dir_all(part)?;
        anyhow::ensure!(fs::symlink_metadata(part)?.is_dir(), "订阅目录异常");
    }
    let dest = dir.join(name);
    let mut f = tempfile::NamedTempFile::new_in(&dir)?;
    f.write_all(body.as_bytes())?;
    f.as_file().sync_all()?;
    if !dest.try_exists()? {
        f.persist_noclobber(dest)?;
        return Ok(name.into());
    }
    anyhow::ensure!(fs::symlink_metadata(&dest)?.is_file(), "订阅文件异常");
    let old = fs::read(&dest)?;
    if old == body.as_bytes() {
        return Ok(name.into());
    }
    if previous.is_some_and(|v| v == format!("{:x}", Sha256::digest(&old))) {
        f.persist(dest)?;
        return Ok(name.into());
    }
    let stem = &name[..name.len() - 3];
    let hash = format!("{:x}", Sha256::digest(body));
    let mut suffix = format!("-{}.md", &hash[..12]);
    let mut number = 1;
    loop {
        // The copy becomes the next sync target and must still fit the filename limit.
        let end = stem.floor_char_boundary(240 - suffix.len());
        let copy = format!("{}{}", &stem[..end], suffix);
        let path = dir.join(&copy);
        if !path.try_exists()? {
            f.persist_noclobber(path)?;
            return Ok(copy);
        }
        if fs::symlink_metadata(&path)?.is_file() && fs::read(&path)? == body.as_bytes() {
            return Ok(copy);
        }
        number += 1;
        suffix = format!("-{}-{number}.md", &hash[..12]);
    }
}

#[tokio::test]
async fn single_article_saves_local_images_and_keeps_edits() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let clips = tmp.path().join("sag-wiki").join("clippings");
    fs::create_dir_all(clips.join("assets"))?;
    let src = "https://example.org/cover.png";
    let local = format!("assets/{:x}.png", Sha256::digest(src));
    image::RgbImage::new(2, 2).save(clips.join(&local))?;
    let download = || {
        save_clipping(
            tmp.path(),
            "ABC123ABC123",
            "示例.md",
            format!("# 示例\n\n![封面](<{src}>)"),
            "https://sag.wiki",
            None,
        )
    };
    let first = download().await?;
    assert_eq!(first["missingImages"], 0);
    let file = clips.join("示例.md");
    assert_eq!(first["path"], serde_json::json!(file));
    assert_eq!(
        fs::read_to_string(&file)?,
        format!("# 示例\n\n![封面]({local})")
    );
    assert_eq!(download().await?, first);
    fs::write(&file, "edited")?;
    assert_ne!(download().await?["path"], first["path"]);
    assert_eq!(fs::read_to_string(&file)?, "edited");
    assert!(!tmp.path().join("sag-wiki/subscriptions").exists());
    assert!(save_clipping(
        tmp.path(),
        "ABC123ABC123",
        "../outside.md",
        "x".into(),
        "https://sag.wiki",
        None
    )
    .await
    .is_err());
    Ok(())
}

#[test]
fn subscription_groups_sites_and_separates_same_titles() {
    let temp = tempfile::tempdir().unwrap();
    let root = subscription_root(temp.path()).unwrap();
    let first = site_directory(&root, "资讯", "A12345678901").unwrap();
    assert_eq!(first, temp.path().join("sag-wiki/subscriptions/资讯"));
    assert_eq!(
        site_directory(&root, "资讯", "A12345678901").unwrap(),
        first
    );
    let second = site_directory(&root, "资讯", "B12345678901").unwrap();
    assert_ne!(first, second);
    assert_eq!(
        site_directory(&root, "资讯", "B12345678901").unwrap(),
        second
    );
    fs::create_dir(root.join("已有文件")).unwrap();
    assert_ne!(
        site_directory(&root, "已有文件", "C12345678901").unwrap(),
        root.join("已有文件")
    );
    #[cfg(unix)]
    {
        let other = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(temp.path(), other.path().join("sag-wiki")).unwrap();
        assert!(subscription_root(other.path()).is_err());
    }
}

#[test]
fn subscription_keeps_local_edits() {
    let temp = tempfile::tempdir().unwrap();
    let put = |n: &str, v: &str| save(temp.path(), "test", n, v, None);
    assert!(put("../a.md", "a").is_err());
    assert!(put("a.html", "a").is_err());
    assert_eq!(put("a.md", "edited").unwrap(), "a.md");
    assert_ne!(put("a.md", "new").unwrap(), "a.md");
    assert_eq!(
        fs::read_to_string(temp.path().join("test/a.md")).unwrap(),
        "edited"
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(temp.path().join("test/a.md"), temp.path().join("test/b.md"))
            .unwrap();
        assert!(put("b.md", "b").is_err());
    }
}

#[test]
fn sites_survive_reopen_and_can_be_removed_independently() -> anyhow::Result<()> {
    use serde_json::json;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sag.sqlite");
    let db = Connection::open(&path)?;
    assert!(load(&db)?.is_empty());
    let mut website = json!({"kind":"published","id":"pub","code":"A12345678901",
        "owner":"owner-key","path":"/books","settings":{"title":"书","access":[{"token":"rss-token"}]},
        "progress":{"revision":1,"manifest":{},"checkMinute":39}});
    let sub = json!({"kind":"subscribed","id":"sub","code":"A12345678901",
        "rssUrl":"https://sag.wiki/A12345678901.xml?token=rss-token","credential":"read-key",
        "localPath":"/subscriptions/书","settings":{"title":"书"},"progress":{"revision":1}});
    store(&db, serde_json::from_value(website.clone())?)?;
    store(&db, serde_json::from_value(sub.clone())?)?;
    website["progress"]["revision"] = json!(2);
    website["settings"]["title"] = json!("新书");
    store(&db, serde_json::from_value(website.clone())?)?;
    drop(db);
    let db = Connection::open(&path)?;
    assert_eq!(serde_json::to_value(load(&db)?)?, json!([website, sub]));
    assert_eq!(delete(&db, "sub", false)?, 1);
    assert_eq!(serde_json::to_value(load(&db)?)?, json!([website]));
    assert_eq!(delete(&db, "pub", true)?, 1);
    assert!(load(&db)?.is_empty());
    Ok(())
}

#[test]
fn localized_revisions_preserve_edits() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let first = "![图](assets/a.jpg)";
    let second = "更新\n![图](assets/b.jpg)";
    let digest = |text: &str| format!("{:x}", Sha256::digest(text));
    save(dir, "test", "a.md", first, None)?;
    assert_eq!(
        save(dir, "test", "a.md", second, Some(&digest(first)))?,
        "a.md"
    );
    fs::write(dir.join("test/a.md"), "自己的修改")?;
    let incoming = save(dir, "test", "a.md", first, Some(&digest(second)))?;
    assert_eq!(fs::read_to_string(dir.join("test/a.md"))?, "自己的修改");
    let copy = dir.join("test").join(&incoming);
    assert_eq!(fs::read_to_string(&copy)?, first);
    assert_eq!(
        save(dir, "test", &incoming, second, Some(&digest(first)))?,
        incoming
    );
    assert_eq!(fs::read_to_string(&copy)?, second);
    fs::write(&copy, "副本上的修改")?;
    let retry = save(dir, "test", "a.md", first, None)?;
    assert_eq!(fs::read_to_string(&copy)?, "副本上的修改");
    assert_eq!(fs::read_to_string(dir.join("test").join(retry))?, first);
    assert_eq!(fs::read_to_string(dir.join("test/a.md"))?, "自己的修改");
    Ok(())
}

#[test]
fn long_subscription_copy_remains_syncable() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let name = format!("{}.md", "文".repeat(79));
    save(temp.path(), "test", &name, "edited", None)?;
    let copy = save(temp.path(), "test", &name, "new", None)?;
    assert_ne!(copy, name);
    let previous = format!("{:x}", Sha256::digest("new"));
    assert_eq!(
        save(temp.path(), "test", &copy, "newer", Some(&previous))?,
        copy
    );
    Ok(())
}
