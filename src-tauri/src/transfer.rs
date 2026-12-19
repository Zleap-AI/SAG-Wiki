//! Knowledge base export and import between computers.
//!
//! The desktop links the shared `sag` CLI for this, like data-directory
//! migration: export reads a database snapshot while the service keeps
//! running, and import restores an archive into a new data directory, makes it
//! the active location and restarts the app into it.

use crate::data_directory::environment_override;
use crate::{error, stop_background, AppState, CommandResult};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::State;

fn parse_output(output: std::process::Output, action: &str) -> CommandResult<Value> {
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail = detail.trim();
        return Err(format!(
            "{action}失败：{}",
            if detail.is_empty() { "未知错误" } else { detail }
        ));
    }
    serde_json::from_slice::<Value>(&output.stdout)
        .map_err(|error| format!("{action}结果无法解析：{error}"))
}

/// Read an archive's summary so the UI can ask for the right destinations and options.
#[tauri::command]
pub(crate) async fn inspect_archive(
    archive: PathBuf,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Value> {
    let binary = state.service_binary.clone();
    let output = tauri::async_runtime::spawn_blocking(move || {
        sag_client::run_captured(
            std::process::Command::new(binary)
                .args(["import", "--info", "--json"])
                .arg(archive),
        )
    })
    .await
    .map_err(error)?
    .map_err(error)?;
    parse_output(output, "读取归档")
}

/// Export the current knowledge base. Works while the service is running.
#[tauri::command]
pub(crate) async fn export_knowledge_base(
    output: PathBuf,
    include_files: bool,
    include_converted: bool,
    include_secrets: bool,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Value> {
    let binary = state.service_binary.clone();
    let data_dir = state.data_dir.clone();
    let output = tauri::async_runtime::spawn_blocking(move || {
        let mut command = std::process::Command::new(binary);
        command
            .arg("export")
            .arg("--json")
            .arg("--output")
            .arg(&output)
            .arg("--data-dir")
            .arg(&data_dir);
        if !include_files {
            command.arg("--no-files");
        }
        if include_converted {
            command.arg("--include-converted");
        }
        if include_secrets {
            command.arg("--include-secrets");
        }
        sag_client::run_captured(&mut command)
    })
    .await
    .map_err(error)?
    .map_err(error)?;
    parse_output(output, "导出")
}

/// Import an archive into an empty data directory, then restart into it.
#[tauri::command]
pub(crate) async fn import_knowledge_base(
    archive: PathBuf,
    data_dir: PathBuf,
    files_dir: Option<PathBuf>,
    include_secrets: bool,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Value> {
    if environment_override() {
        return Err("数据位置由环境变量指定，请移除 SAG_DATA_DIR / SAG_DESKTOP_DATA_DIR 后重启再导入".into());
    }
    // Reserve shutdown before yielding, preventing concurrent migration or import requests.
    if state.quitting.swap(true, Ordering::Relaxed) {
        return Err("SAG 正在退出或迁移数据".into());
    }
    let result = async {
        stop_background(&state).await?;
        let binary = state.service_binary.clone();
        let output = tauri::async_runtime::spawn_blocking(move || {
            let mut command = std::process::Command::new(binary);
            command
                .arg("import")
                .arg("--json")
                .arg("--data-dir")
                .arg(&data_dir)
                .arg(&archive);
            if let Some(dir) = files_dir {
                command.arg("--files-dir").arg(dir);
            }
            if include_secrets {
                command.arg("--include-secrets");
            }
            sag_client::run_captured(&mut command)
        })
        .await
        .map_err(error)?
        .map_err(error)?;
        let summary = parse_output(output, "导入")?;
        state.app.request_restart();
        Ok::<Value, String>(summary)
    }
    .await;
    if result.is_err() {
        state.quitting.store(false, Ordering::Relaxed);
    }
    result
}
