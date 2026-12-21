use crate::{error, stop_background, AppState, CommandResult};
use std::{path::PathBuf, sync::{atomic::Ordering, Arc}};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

fn environment_override() -> bool {
    std::env::var_os("SAG_DATA_DIR").is_some() || std::env::var_os("SAG_DESKTOP_DATA_DIR").is_some()
}

pub(crate) fn recover_at_startup(app: &AppHandle, cause: String) {
    let chinese = sag_protocol::locales::default_interface_language() == "zh-CN";
    let (title, message, choose, quit) = if chinese {
        ("应用数据目录不可用", "请重新连接原磁盘，或选择包含现有 SAG 数据库的文件夹，例如迁移时保留的旧目录。选用旧目录会恢复到备份时的状态。", "选择数据目录", "退出")
    } else {
        ("Application data folder unavailable", "Reconnect the original drive, or choose a folder containing an existing SAG database, such as the retained backup. Choosing the backup restores its earlier state.", "Choose data folder", "Quit")
    };
    let handle = app.clone();
    app.dialog().message(format!("{message}\n\n{cause}"))
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(choose.into(), quit.into()))
        .show(move |select| {
            if !select {
                handle.exit(0);
                return;
            }
            let app = handle.clone();
            handle.dialog().file().set_title(choose).pick_folder(move |folder| {
                let Some(folder) = folder else {
                    app.exit(0);
                    return;
                };
                tauri::async_runtime::spawn_blocking(move || {
                    let result = (|| -> anyhow::Result<()> {
                        let directory = folder.into_path()?;
                        let binary = crate::cli_commands::cli_source(&app).map_err(anyhow::Error::msg)?;
                        let output = sag_client::run_captured(std::process::Command::new(binary)
                            .args(["service", "recover", "--directory"]).arg(directory))?;
                        anyhow::ensure!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr).trim());
                        Ok(())
                    })();
                    match result {
                        Ok(()) => app.request_restart(),
                        Err(err) => recover_at_startup(&app, error(err)),
                    }
                });
            });
        });
}

#[derive(serde::Serialize)]
pub(crate) struct DataDirectory {
    directory: PathBuf,
    environment_override: bool,
}

#[tauri::command]
pub(crate) fn get_data_directory(state: State<'_, Arc<AppState>>) -> DataDirectory {
    DataDirectory { directory: state.data_dir.clone(), environment_override: environment_override() }
}

#[tauri::command]
pub(crate) async fn migrate_data_directory(directory: PathBuf, state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    if environment_override() {
        return Err("数据位置由环境变量指定，请移除 SAG_DATA_DIR / SAG_DESKTOP_DATA_DIR 后重启再调整".into());
    }
    // Reserve shutdown before yielding, preventing concurrent migration requests.
    if state.quitting.swap(true, Ordering::Relaxed) {
        return Err("SAG 正在退出或迁移数据".into());
    }
    let result = async {
        stop_background(&state).await?;
        let source = state.data_dir.clone();
        let binary = state.service_binary.clone();
        let output = tauri::async_runtime::spawn_blocking(move || {
            sag_client::run_captured(std::process::Command::new(binary)
                .args(["service", "migrate", "--source"]).arg(source)
                .arg("--destination").arg(directory))
        }).await.map_err(error)?.map_err(error)?;
        if !output.status.success() {
            return Err(format!("迁移失败：{}", String::from_utf8_lossy(&output.stderr).trim()));
        }
        state.app.request_restart();
        Ok(())
    }.await;
    if result.is_err() {
        state.quitting.store(false, Ordering::Relaxed);
    }
    result
}

#[tauri::command]
pub(crate) async fn library_backup(
    window: tauri::Window,
    state: State<'_, Arc<AppState>>,
    mut request: serde_json::Value,
) -> CommandResult<serde_json::Value> {
    if window.label() != "main" {
        return Err("只能在主窗口备份或恢复".into());
    }
    let action = request["action"].as_str().ok_or("无效的备份操作")?;
    let restore = action == "restore";
    if action == "export" {
        let app = state.app.clone();
        let file = tauri::async_runtime::spawn_blocking(move || {
            app.dialog().file().add_filter("SAG Wiki", &["sagbackup"])
                .set_file_name("SAG Wiki.sagbackup").blocking_save_file()
        }).await.map_err(error)?;
        let Some(file) = file else { return Ok(serde_json::Value::Null); };
        let path = file.into_path().map_err(error)?;
        if path.extension().is_none_or(|ext| !ext.eq_ignore_ascii_case("sagbackup")) {
            return Err("请选择 .sagbackup 文件".into());
        }
        request["path"] = serde_json::json!(path);
    } else if !matches!(action, "preview" | "restore") {
        return Err("无效的备份操作".into());
    }
    if restore {
        if environment_override() {
            return Err("数据位置由环境变量指定，请移除 SAG_DATA_DIR / SAG_DESKTOP_DATA_DIR 后重启再恢复".into());
        }
        if state.quitting.swap(true, Ordering::Relaxed) {
            return Err("SAG 正在退出或迁移数据".into());
        }
        stop_background(&state).await?;
    }
    let binary = state.service_binary.clone();
    let data = state.data_dir.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let output = sag_client::run_with_input(
            std::process::Command::new(binary).args(["service","backup","--data-dir"]).arg(data),
            &serde_json::to_vec(&request).map_err(error)?
        ).map_err(error)?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
        serde_json::from_slice(&output.stdout).map_err(error)
    }).await.map_err(error).and_then(|result| result);
    if restore {
        if result.is_ok() { state.app.request_restart(); }
        else { state.quitting.store(false, Ordering::Relaxed); }
    }
    result
}
