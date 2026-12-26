use super::*;
use crate::{quick_search, rpc, CommandResult};
use ring::{
    aead, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use sag_protocol::{
    types::{FolderIndexOptions, McpCredentials, Root, Settings},
    Operation,
};
use serde_json::json;
use std::{collections::BTreeMap, io::Read, num::NonZeroU32, path::PathBuf};
use tauri_plugin_dialog::DialogExt;

const MAGIC: &[u8] = b"SAGCONFIG\x01";
const PLAIN: &[u8] = b"SAGCONFIG\x02";
const MAX_SIZE: u64 = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Backup {
    settings: Settings,
    answer: String,
    jev: String,
    mineru: String,
    mcp: BTreeMap<String, McpCredentials>,
    quick: quick_search::Preferences,
    gallery: bool,
    discover: bool,
    #[serde(default)]
    discover_first: bool,
    roots: BTreeMap<String, Option<FolderIndexOptions>>,
    sites: Vec<Record>,
}

// Format v1: magic/version, random salt, nonce, authenticated ciphertext and tag.
fn key(password: &str, salt: &[u8]) -> CommandResult<aead::LessSafeKey> {
    let mut bytes = [0; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(600_000).unwrap(),
        salt,
        password.as_bytes(),
        &mut bytes,
    );
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, &bytes).map_err(|_| "无法加密配置")?;
    Ok(aead::LessSafeKey::new(key))
}

fn seal(data: &Backup, password: &str) -> CommandResult<Vec<u8>> {
    let mut bytes = serde_json::to_vec(data).map_err(error)?;
    if password.is_empty() {
        // The checksum only detects accidental damage. This format contains readable keys.
        if (PLAIN.len() + 32 + bytes.len()) as u64 > MAX_SIZE {
            return Err("配置文件超过 64 MB".into());
        }
        return Ok([PLAIN, &Sha256::digest(&bytes)[..], &bytes].concat());
    }
    if password.trim().chars().count() < 8 {
        return Err("备份密码至少需要 8 个字符".into());
    }
    let mut random = [0u8; 28];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| "无法加密配置")?;
    let nonce = aead::Nonce::try_assume_unique_for_key(&random[16..]).unwrap();
    key(password, &random[..16])?
        .seal_in_place_append_tag(nonce, aead::Aad::from(MAGIC), &mut bytes)
        .map_err(|_| "无法加密配置")?;
    if (MAGIC.len() + random.len() + bytes.len()) as u64 > MAX_SIZE {
        return Err("配置文件超过 64 MB".into());
    }
    Ok([MAGIC, &random, &bytes].concat())
}

fn unseal(bytes: &mut [u8], password: &str) -> CommandResult<Backup> {
    if let Some(body) = bytes.strip_prefix(PLAIN) {
        let (checksum, plain) = body
            .split_at_checked(32)
            .ok_or("配置文件格式或版本不受支持")?;
        if checksum != &Sha256::digest(plain)[..] {
            return Err("密码错误或配置文件已损坏".into());
        }
        return serde_json::from_slice(plain).map_err(|_| "配置文件格式或版本不受支持".into());
    }
    if !bytes.starts_with(MAGIC) || bytes.len() < MAGIC.len() + 28 + 16 {
        return Err("配置文件格式或版本不受支持".into());
    }
    let (random, body) = bytes[MAGIC.len()..].split_at_mut(28);
    let nonce = aead::Nonce::try_assume_unique_for_key(&random[16..]).unwrap();
    let plain = key(password, &random[..16])?
        .open_in_place(nonce, aead::Aad::from(MAGIC), body)
        .map_err(|_| "密码错误或配置文件已损坏")?;
    serde_json::from_slice(plain).map_err(|_| "配置文件格式或版本不受支持".into())
}

fn secrets(dir: &Path) -> CommandResult<BTreeMap<String, String>> {
    match fs::read(dir.join("credentials.json")) {
        Ok(data) => serde_json::from_slice(&data).map_err(error),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(error(e)),
    }
}

async fn settings(state: &AppState) -> CommandResult<Settings> {
    let value: Settings =
        serde_json::from_value(rpc(state, Operation::GetSettings).await?).map_err(error)?;
    if let Some(e) = value.credential_error {
        return Err(e);
    }
    Ok(value)
}
async fn roots(state: &AppState) -> CommandResult<Vec<Root>> {
    serde_json::from_value(rpc(state, Operation::ListRoots).await?).map_err(error)
}

#[tauri::command]
pub async fn export_config(
    window: tauri::Window,
    state: State<'_, Arc<AppState>>,
    password: String,
    gallery: bool,
    discover: bool,
    discover_first: bool,
) -> CommandResult<bool> {
    let sites = load(&database(&window, &state)?).map_err(error)?;
    let mut settings = settings(&state).await?;
    // Skill files live in the library, outside a configuration-only export.
    settings.custom_skills.clear();
    for profile in settings.model_profiles.values_mut() { profile.enabled_skills.clear(); }
    let mut folders = BTreeMap::new();
    for Root { path, .. } in roots(&state).await? {
        let options = if Path::new(&path).is_dir() {
            Some(
                serde_json::from_value(
                    rpc(
                        &state,
                        Operation::GetFolderIndexOptions { path: path.clone() },
                    )
                    .await?,
                )
                .map_err(error)?,
            )
        } else {
            None
        };
        folders.insert(path, options);
    }
    let mut keys = secrets(&state.data_dir)?;
    let mut mcp = BTreeMap::new();
    for server in &settings.mcp_servers {
        let credentials = match keys.remove(&format!("mcp:{}", server.id)) {
            Some(v) => serde_json::from_str(&v).map_err(error)?,
            None => McpCredentials::default(),
        };
        mcp.insert(server.id.clone(), credentials);
    }
    let app = state.app.clone();
    let quick =
        serde_json::from_value(quick_search::get_quick_search(app.clone())["preferences"].take())
            .map_err(error)?;
    let data = Backup {
        answer: keys.remove("answer").unwrap_or_default(),
        jev: keys.remove("jev").unwrap_or_default(),
        mineru: keys
            .remove(settings.mineru.provider.credential_kind())
            .unwrap_or_default(),
        settings,
        quick,
        mcp,
        roots: folders,
        sites,
        gallery,
        discover,
        discover_first,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = app
            .dialog()
            .file()
            .add_filter("SAG Wiki", &["sagconfig"])
            .set_file_name("SAG Wiki.sagconfig")
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let path = path.into_path().map_err(error)?;
        if path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("sagconfig"))
        {
            return Err("请选择 .sagconfig 文件".into());
        }
        let bytes = seal(&data, &password)?;
        let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(error)?;
        temp.write_all(&bytes).map_err(error)?;
        temp.as_file().sync_all().map_err(error)?;
        temp.persist(path).map_err(error)?;
        Ok(true)
    })
    .await
    .map_err(error)?
}

#[derive(Deserialize)]
pub struct Selection {
    digest: String,
    paths: BTreeMap<String, Option<PathBuf>>,
}

fn preview(data: &Backup, digest: &str) -> Value {
    let mut paths = BTreeMap::new();
    for path in data.roots.keys() {
        paths.insert(
            path,
            json!({"path":path,"available":Path::new(path).is_dir()}),
        );
    }
    let mut subscriptions = 0;
    for site in &data.sites {
        match &site.site {
            Site::Published { path, .. } => {
                paths.insert(path,json!({"path":path,"available":Path::new(path).is_dir(),"title":site.settings["title"]}));
            }
            Site::Subscribed { .. } => subscriptions += 1,
        }
    }
    json!({"digest":digest,"folders":paths.into_values().collect::<Vec<_>>(),"published":data.sites.len()-subscriptions,"subscriptions":subscriptions,"mcp":data.mcp.len()})
}

fn new_sites(db: &Connection, sites: Vec<Record>) -> CommandResult<Vec<Record>> {
    let existing = load(db).map_err(error)?;
    Ok(sites
        .into_iter()
        .filter(|site| {
            !existing.iter().any(|old| {
                old.id == site.id
                    || old.code == site.code
                        && std::mem::discriminant(&old.site) == std::mem::discriminant(&site.site)
            })
        })
        .collect())
}

fn save_sites(db: &mut Connection, records: Vec<Record>) -> CommandResult<()> {
    let tx = db.transaction().map_err(error)?;
    for record in new_sites(&tx, records)? {
        store(&tx, record).map_err(error)?;
    }
    tx.commit().map_err(error)
}

#[tauri::command]
pub async fn import_config(
    window: tauri::Window,
    state: State<'_, Arc<AppState>>,
    path: PathBuf,
    password: String,
    selection: Option<Selection>,
) -> CommandResult<Value> {
    let mut db = database(&window, &state)?;
    let backup = tauri::async_runtime::spawn_blocking(move || -> CommandResult<_> {
        if path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("sagconfig"))
        {
            return Err("请选择 .sagconfig 文件".into());
        }
        let file = fs::File::open(path).map_err(error)?;
        let mut bytes = Vec::new();
        file.take(MAX_SIZE + 1)
            .read_to_end(&mut bytes)
            .map_err(error)?;
        if bytes.len() as u64 > MAX_SIZE {
            return Err("配置文件超过 64 MB".into());
        }
        if bytes.starts_with(MAGIC) && password.is_empty() {
            return Ok(None);
        }
        let digest = format!("{:x}", Sha256::digest(&bytes));
        Ok(Some((unseal(&mut bytes, &password)?, digest)))
    })
    .await
    .map_err(error)??;
    let Some((mut data, digest)) = backup else {
        return Ok(json!({"passwordRequired":true}));
    };
    data.sites = new_sites(&db, data.sites)?;
    let Some(selection) = selection else {
        return Ok(preview(&data, &digest));
    };
    if selection.digest != digest {
        return Err("配置文件已更改，请重新选择".into());
    }
    let mut paths = BTreeMap::new();
    for (old, new) in selection.paths {
        if let Some(path) = new {
            if !path.is_absolute() || !path.is_dir() {
                return Err(format!("路径不可用：{}", path.display()));
            }
            paths.insert(old, path);
        }
    }
    let current = settings(&state).await?;
    // Keep device-specific paths, proxy credentials and local executables on this computer.
    data.settings.custom_skills = current.custom_skills;
    for (name, profile) in &mut data.settings.model_profiles {
        profile.enabled_skills = current.model_profiles.get(name).map(|p| p.enabled_skills.clone()).unwrap_or_default();
    }
    data.settings.conversion_storage = current.conversion_storage;
    data.settings.model_proxy = current.model_proxy;
    data.settings.notes.folder = current.notes.folder;
    data.settings.chat_import_folder = current.chat_import_folder;
    data.settings.mineru.local_command = current.mineru.local_command;
    data.settings.updates = current.updates;
    let mut targets = BTreeMap::new();
    for (old, options) in data.roots {
        if let Some(path) = paths.get(&old) {
            targets.insert(path.clone(), options);
        }
    }
    let mut records = Vec::new();
    for mut record in data.sites {
        match &mut record.site {
            Site::Published { path, .. } => {
                let Some(new) = paths.get(path) else { continue };
                *path = new.to_string_lossy().into_owned();
                targets.entry(new.clone()).or_insert(None);
                // Do not infer remote deletions from a partially copied folder.
                record.progress["awaitingSync"] = json!(true);
            }
            Site::Subscribed { local_path, .. } => {
                let folder = record.settings["folder"].as_str().ok_or("无效订阅目录")?;
                let dest =
                    super::channel_folder(window.clone(), record.code.clone(), folder.into())?;
                let library = Path::new(&dest).parent().unwrap().parent().unwrap();
                targets
                    .entry(library.to_path_buf())
                    .or_insert(Some(FolderIndexOptions {
                        extensions: Some(vec!["md".into()]),
                        file_types: sag_protocol::types::FileTypes {
                            markdown: true,
                            text: false,
                            code: false,
                            config: false,
                        },
                        convert_other_formats: false,
                        conversion_formats: None,
                    }));
                record.settings["folder"] =
                    json!(Path::new(&dest).file_name().unwrap().to_string_lossy());
                *local_path = dest;
                record.progress["revision"] = json!(0);
                record.progress["manifest"] = json!({});
                record.progress["checked"] = json!(0);
            }
        }
        records.push(record);
    }
    let existing = roots(&state).await?;
    rpc(
        &state,
        Operation::SaveSettings {
            settings: data.settings,
            answer_key: data.answer,
            jev_key: data.jev,
            mineru_key: data.mineru,
            mcp_credentials: Some(data.mcp),
        },
    )
    .await?;
    quick_search::save_quick_search(state.app.clone(), data.quick)?;
    let mut known: Vec<_> = existing
        .into_iter()
        .map(|r| PathBuf::from(r.path))
        .collect();
    for (path, options) in targets {
        if known.iter().any(|root| path.starts_with(root)) {
            continue;
        }
        let text = path.to_string_lossy().into_owned();
        let op = match options {
            Some(options) if !path.join(".sagignore").exists() => Operation::AddRootWithOptions {
                path: text,
                options,
            },
            _ => Operation::AddRoot { path: text },
        };
        rpc(&state, op).await?;
        known.push(path);
    }
    save_sites(&mut db, records)?;
    Ok(json!({"gallery":data.gallery,"discover":data.discover,"discoverFirst":data.discover_first}))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Backup {
        let site = Record {
            id: "local-id".into(),
            code: "ABCDEFGHIJKL".into(),
            site: Site::Published {
                path: "/old/articles".into(),
                owner: "private-owner".into(),
            },
            settings: json!({"title":"My site"}),
            progress: json!({"revision":4}),
        };
        let sub = Record {
            id: "sub".into(),
            code: "ABCDEFGHIJKL".into(),
            site: Site::Subscribed {
                local_path: "/old/sub".into(),
                credential: Some("test-reader".into()),
                rss_url: "https://sag.wiki/ABCDEFGHIJKL.xml".into(),
            },
            settings: json!({"title":"My site","folder":"My site"}),
            progress: json!({"revision":2}),
        };
        Backup {
            settings: Settings::default(),
            answer: "test-model-key".into(),
            jev: String::new(),
            mineru: String::new(),
            quick: quick_search::Preferences::default(),
            discover: true,
            discover_first: true,
            gallery: false,
            roots: BTreeMap::new(),
            sites: vec![site, sub],
            mcp: BTreeMap::new(),
        }
    }
    #[test]
    fn encrypted_backup_round_trip_and_rejection() {
        let data = sample();
        let password = "only-a-test";
        let bytes = seal(&data, password).unwrap();
        for secret in ["private-owner", "test-reader", "test-model-key"] {
            assert!(!bytes
                .windows(secret.len())
                .any(|chunk| chunk == secret.as_bytes()));
            assert!(!preview(&data, "example").to_string().contains(secret));
        }
        let restored = unseal(&mut bytes.clone(), password).unwrap();
        assert_eq!(restored.sites, data.sites);
        assert!(restored.discover_first);
        assert_eq!(restored.answer, data.answer);
        assert!(unseal(&mut bytes.clone(), "wrong-password").is_err());
        let mut broken = bytes;
        *broken.last_mut().unwrap() ^= 1;
        assert!(unseal(&mut broken, password).is_err());
        assert!(unseal(&mut broken[..16], password).is_err());
        assert!(seal(&data, "short").is_err());
    }
    #[test]
    fn optional_password_preserves_credentials_and_detects_damage() {
        let data = sample();
        let mut bytes = seal(&data, "").unwrap();
        assert!(bytes.starts_with(PLAIN));
        let restored = unseal(&mut bytes, "").unwrap();
        assert_eq!(restored.sites, data.sites);
        assert_eq!(restored.answer, data.answer);
        *bytes.last_mut().unwrap() ^= 1;
        assert!(unseal(&mut bytes, "").is_err());
        assert!(unseal(&mut bytes[..14], "").is_err());
    }
    #[test]
    fn import_keeps_existing_credentials_and_distinct_roles() {
        let mut db = Connection::open_in_memory().unwrap();
        save_sites(&mut db, sample().sites).unwrap();
        let mut stale = sample();
        stale.sites[0].id = "another-id".into();
        stale.sites[0].site = Site::Published {
            owner: "stale".into(),
            path: "/stale".into(),
        };
        save_sites(&mut db, stale.sites).unwrap();
        assert_eq!(load(&db).unwrap(), sample().sites);
    }
}
