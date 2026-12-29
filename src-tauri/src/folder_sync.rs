use crate::{error, CommandResult};
use sag_folder_sync::FolderSync;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{State, WebviewWindow};

pub struct Desktop {
    home: PathBuf,
    workers: std::sync::OnceLock<()>,
    session: Mutex<Option<Arc<FolderSync>>>,
    inspection: Mutex<Option<String>>,
}
impl Desktop {
    pub fn new(home: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            home,
            workers: Default::default(),
            session: Mutex::new(None),
            inspection: Mutex::new(None),
        })
    }
    #[cfg(test)]
    pub(super) fn isolated(home: PathBuf, session: FolderSync) -> Arc<Self> {
        Arc::new(Self {
            home,
            workers: Default::default(),
            session: Mutex::new(Some(Arc::new(session))),
            inspection: Mutex::new(None),
        })
    }
    fn client<R: tauri::Runtime>(
        &self,
        window: &WebviewWindow<R>,
    ) -> anyhow::Result<Arc<FolderSync>> {
        let mut session = self.session.lock().unwrap();
        if let Some(c) = session.as_ref() {
            return Ok(c.clone());
        }
        let keys = dirs::data_local_dir()
            .ok_or_else(|| anyhow::anyhow!("local_key_unavailable"))?
            .join("com.sag.desktop.sync-keys");
        let window = window.clone();
        let client = FolderSync::open_local(&self.home, &keys, "https://sag.wiki", || {
            // Only pre-migration libraries with encrypted records call this.
            let bytes = keyring::Entry::new("com.sag.desktop.private-sync", "local-folders")
                .and_then(|entry| entry.get_secret())
                .map_err(|_| anyhow::anyhow!("key_store_unavailable"))?;
            bytes
                .try_into()
                .map_err(|_| anyhow::anyhow!("key_store_unavailable"))
        })?
        .with_progress(move |event| {
            if let Err(err) =
                tauri::Emitter::emit_to(&window, "main", "folder-sync-progress", event)
            {
                eprintln!("folder-sync-progress: {err}")
            }
        });
        let c = Arc::new(client);
        *session = Some(c.clone());
        Ok(c)
    }
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    List,
    ForgetRevoked {
        sid: String,
    },
    ExportCopy {
        sid: String,
        cid: String,
    },
    ExportRecovery {
        sid: String,
        pass: String,
    },
    Recover {
        path: PathBuf,
        pass: String,
    },
    History {
        sid: String,
    },
    Compare {
        sid: String,
        cid: String,
    },
    Preview {
        sid: String,
        cid: String,
    },
    Resolve {
        sid: String,
        cid: String,
        choice: sag_folder_sync::Resolution,
        expected: i64,
    },
    Restore {
        expected: i64,
        sid: String,
        cid: String,
    },
    KeepMissing {
        sid: String,
        token: String,
    },
    ConfirmDeletions {
        sid: String,
        token: String,
    },
    Status {
        sid: String,
    },
    Configure {
        sid: String,
        manual: bool,
        paused: bool,
    },
    Available,
    UpdateNote {
        sid: String,
        device: String,
        note: String,
    },
    CancelInvite {
        sid: String,
        iid: String,
    },
    Revoke {
        sid: String,
        device: String,
    },
    Close {
        sid: String,
    },
    Leave {
        sid: String,
    },
    Relocate {
        sid: String,
        path: PathBuf,
    },
    Inspect {
        path: PathBuf,
        id: String,
    },
    CancelInspect {
        id: String,
    },
    Create {
        path: PathBuf,
        mode: sag_folder_sync::Mode,
    },
    Sync {
        sid: String,
    },
    Invite {
        sid: String,
        ttl: i64,
        note: String,
    },
    Join {
        directory: PathBuf,
        link: String,
        code: String,
    },
    Suggest {
        directory: PathBuf,
        sid: String,
    },
    Bind {
        sid: String,
        directory: PathBuf,
        name: String,
    },
}
fn version(client: &FolderSync, sid: &str, cid: &str) -> anyhow::Result<sag_folder_sync::Version> {
    client
        .history(sid)?
        .into_iter()
        .chain(client.conflicts(sid)?)
        .find(|v| v.id == cid)
        .ok_or_else(|| anyhow::anyhow!("history_missing"))
}
fn list(client: &FolderSync) -> anyhow::Result<Value> {
    let mut rows = Vec::new();
    for space in client.spaces()? {
        let mut row = serde_json::to_value(&space)?;
        let sid = &space.sid;
        let (files, bytes) = client.usage(sid)?;
        row["plan"] = serde_json::to_value(client.plan(sid)?)?;
        row["progress"] = serde_json::to_value(client.progress(sid))?;
        row["missing"] = json!(client.missing(sid)?);
        row["conflicts"] = json!(client.conflicts(sid)?.len());
        row["files"] = json!(files);
        row["bytes"] = json!(bytes);
        rows.push(row)
    }
    for space in client.archives()? {
        let mut row = serde_json::to_value(&space)?;
        row["archived"] = json!(true);
        rows.push(row);
    }
    Ok(Value::Array(rows))
}

fn save_file<R: tauri::Runtime>(
    window: &WebviewWindow<R>,
    name: &str,
) -> anyhow::Result<Option<PathBuf>> {
    use tauri_plugin_dialog::DialogExt;
    #[cfg(test)]
    if let Some(selected) = tauri::Manager::try_state::<PathBuf>(window) {
        return Ok(Some(selected.join(name)));
    }
    Ok(window
        .dialog()
        .file()
        .set_file_name(name)
        .blocking_save_file()
        .map(|file| file.into_path())
        .transpose()?)
}
#[tauri::command]
pub async fn folder_sync<R: tauri::Runtime>(
    window: WebviewWindow<R>,
    desktop: State<'_, Arc<Desktop>>,
    request: Request,
) -> CommandResult<Value> {
    if window.label() != "main" {
        return Err("desktop_only".into());
    }
    let desktop = desktop.inner().clone();
    // Register before queuing the scan. Closing an older dialog must not cancel a newer scan.
    match &request {
        Request::Inspect { id, .. } => *desktop.inspection.lock().unwrap() = Some(id.clone()),
        Request::CancelInspect { id } => {
            desktop
                .inspection
                .lock()
                .unwrap()
                .take_if(|current| current == id);
            return Ok(Value::Null);
        }
        _ => {}
    }
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<Value> {
        if matches!(request, Request::List)
            && !desktop
                .home
                .join("private-sync/folders.sqlite")
                .try_exists()?
        {
            return Ok(json!([]));
        }
        let client = desktop.client(&window)?;
        let compare = matches!(request, Request::Compare { .. });
        match request {
            Request::List => {
                desktop.workers.get_or_init(|| {
                    let alive = Arc::downgrade(&desktop);
                    client.start_background(move || alive.strong_count() > 0);
                });
                list(&client)
            }
            Request::ForgetRevoked { sid } => Ok(json!(client.forget_revoked(&sid)?)),
            Request::ExportCopy { sid, cid } => {
                let v = version(&client, &sid, &cid)?;
                let name = std::path::Path::new(&v.path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| anyhow::anyhow!("invalid_path"))?;
                let Some(path) = save_file(&window, name)? else {
                    return Ok(Value::Null);
                };
                client.export_copy(&sid, &cid, &path)?;
                Ok(json!(path))
            }
            Request::ExportRecovery { sid, pass } => {
                let Some(path) = save_file(&window, "SAG Wiki.sagrecovery")? else {
                    return Ok(Value::Null);
                };
                anyhow::ensure!(
                    path.extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("sagrecovery")),
                    "invalid_extension"
                );
                client.export_recovery(&sid, &pass, &path)?;
                Ok(json!(path))
            }
            Request::Recover { path, pass } => Ok(json!(client.recover(&path, &pass)?)),
            Request::History { sid } => {
                Ok(json!({"history":client.history(&sid)?,"conflicts":client.conflicts(&sid)?}))
            }
            Request::Compare { sid, cid } | Request::Preview { sid, cid } => {
                use base64::{engine::general_purpose::STANDARD, Engine};
                let version = version(&client, &sid, &cid)?;
                let data = if compare {
                    let Some(data) = client.comparison(&sid, &cid)? else {
                        return Ok(Value::Null);
                    };
                    data
                } else {
                    client.preview(&sid, &cid)?
                };
                let ext = std::path::Path::new(&version.path)
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let mime = match ext.as_str() {
                    "md" | "markdown" => return Ok(json!({"text":String::from_utf8(data)?})),
                    "png" => "image/png",
                    "jpeg" | "jpg" => "image/jpeg",
                    "webp" => "image/webp",
                    "gif" => "image/gif",
                    _ => anyhow::bail!("unsupported_format"),
                };
                Ok(json!({"image":format!("data:{mime};base64,{}",STANDARD.encode(data))}))
            }
            Request::Resolve {
                sid,
                cid,
                choice,
                expected,
            } => Ok(json!(client.resolve(&sid, &cid, choice, expected)?)),
            Request::Restore { sid, cid, expected } => {
                Ok(json!(client.restore(&sid, &cid, expected)?))
            }
            Request::KeepMissing { sid, token } => Ok(json!(client.keep_missing(&sid, &token)?)),
            Request::ConfirmDeletions { sid, token } => {
                Ok(json!(client.confirm_deletions(&sid, &token)?))
            }
            Request::Status { sid } => Ok(json!(client.status(&sid)?)),
            Request::Configure {
                sid,
                manual,
                paused,
            } => Ok(json!(client.configure(&sid, manual, paused)?)),
            Request::Available => Ok(json!(client.available()?)),
            Request::UpdateNote { sid, device, note } => {
                Ok(json!(client.update_note(&sid, &device, &note)?))
            }
            Request::CancelInvite { sid, iid } => Ok(json!(client.cancel_invite(&sid, &iid)?)),
            Request::Revoke { sid, device } => Ok(json!(client.revoke(&sid, &device)?)),
            Request::Close { sid } => Ok(json!(client.close(&sid)?)),
            Request::Leave { sid } => Ok(json!(client.leave(&sid)?)),
            Request::Relocate { sid, path } => Ok(json!(client.relocate(&sid, &path)?)),
            Request::CancelInspect { .. } => unreachable!(),
            Request::Inspect { path, id } => {
                let report = client.inspect_cancellable(&path, || {
                    desktop.inspection.lock().unwrap().as_ref() != Some(&id)
                });
                desktop
                    .inspection
                    .lock()
                    .unwrap()
                    .take_if(|current| current == &id);
                Ok(json!(report?))
            }
            Request::Create { path, mode } => Ok(json!(client.create(&path, mode)?)),
            Request::Sync { sid } => Ok(json!(client.sync(&sid)?)),
            Request::Invite { sid, ttl, note } => Ok(json!(client.invite(&sid, ttl, &note)?)),
            Request::Join {
                link,
                code,
                directory,
            } => {
                client.check_destination(&directory)?;
                Ok(json!(client.join(&link, &code)?))
            }
            Request::Suggest { directory, sid } => {
                let cloud = client.check_destination(&directory)?;
                let space = client
                    .spaces()?
                    .into_iter()
                    .find(|s| s.sid == sid)
                    .ok_or_else(|| anyhow::anyhow!("not_joined"))?;
                let mut name = space.name.clone();
                anyhow::ensure!(
                    std::path::Path::new(&name).file_name() == Some(std::ffi::OsStr::new(&name)),
                    "invalid_path"
                );
                let mut i = 2;
                while directory.join(&name).try_exists()? {
                    name = format!("{} ({i})", space.name);
                    i += 1
                }
                Ok(json!({"name":name,"cloud":cloud}))
            }
            Request::Bind {
                sid,
                directory,
                name,
            } => {
                anyhow::ensure!(
                    std::path::Path::new(&name).file_name() == Some(std::ffi::OsStr::new(&name)),
                    "invalid_path"
                );
                Ok(json!(client.bind(&sid, &directory.join(name))?))
            }
        }
    })
    .await
    .map_err(error)?
    .map_err(error)
}
