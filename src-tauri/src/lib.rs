mod channel;
mod cli_commands;
mod data_directory;
mod share;
mod note_import;
mod media_preview;
mod folder_picker;
mod updates;
mod web_clipper;
mod quick_search;
#[cfg(windows)]
mod windows_icon;
#[path = "../../cli/src/install.rs"]
mod cli_install;
use sag_client::Client;
use sag_protocol as cli_protocol;
use sag_protocol::{self as protocol, types::*, DoclingProfile, Operation, Output, Query, ServiceEvent};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager, State,
};
type CommandResult<T> = Result<T, String>;
/// Render an error for the frontend with its full cause chain, so wrapped
/// failures keep the underlying reason (for example the OS error of a spawn).
fn error(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}
struct AppState<R: tauri::Runtime = tauri::Wry> {
    client: Mutex<Client>,
    reconnect: tokio::sync::Mutex<()>,
    app: tauri::AppHandle<R>,
    data_dir: PathBuf,
    service_binary: PathBuf,
    cli_install_error: Mutex<Option<String>>,
    quitting: AtomicBool,
}
fn emit<R: tauri::Runtime>(app: &tauri::AppHandle<R>, event: &str, payload: impl serde::Serialize + Clone) {
    if let Err(error) = app.emit(event, payload) {
        eprintln!("{event}: {error}");
    }
}
fn output_value(output: Output) -> CommandResult<serde_json::Value> {
    use Output::*;
    let value = match output {
        ChatCatalog(value) => serde_json::to_value(value).map_err(error)?,
        ChatImportSchedule(value) => serde_json::to_value(value).map_err(error)?,
        ChatPreview(value) => serde_json::to_value(value).map_err(error)?,
        ChatImports(value) => serde_json::to_value(value).map_err(error)?,
        Api(value) => value,
        Unit => serde_json::Value::Null,
        Info(value) => serde_json::to_value(value).map_err(error)?,
        Snapshot(value) => serde_json::to_value(value).map_err(error)?,
        Cli(value) => serde_json::to_value(value).map_err(error)?,
        Access(value) => serde_json::to_value(value).map_err(error)?,
        Roots(value) => serde_json::to_value(value).map_err(error)?,
        Entries(value) => serde_json::to_value(value).map_err(error)?,
        QuickSearch(value) => serde_json::to_value(value).map_err(error)?,
        EntrySearch(value) => serde_json::to_value(value).map_err(error)?,
        Files(value) => serde_json::to_value(value).map_err(error)?,
        Document(value) => serde_json::to_value(value).map_err(error)?,
        Strings(value) => serde_json::to_value(value).map_err(error)?,
        Text(value) => serde_json::to_value(value).map_err(error)?,
        Drafts(value) => serde_json::to_value(value).map_err(error)?,
        Settings(value) => serde_json::to_value(value).map_err(error)?,
        Docling(value) => serde_json::to_value(value).map_err(error)?,
        IndexStatus(value) => serde_json::to_value(value).map_err(error)?,
        IndexHistory(value) => serde_json::to_value(value).map_err(error)?,
        IndexHistoryLog(value) => serde_json::to_value(value).map_err(error)?,
        FolderIndexOptions(value) => serde_json::to_value(value).map_err(error)?,
        McpTools(value) => serde_json::to_value(value).map_err(error)?,
        Conversations(value) => serde_json::to_value(value).map_err(error)?,
        Conversation(value) => serde_json::to_value(value).map_err(error)?,
        Query(value) => serde_json::to_value(value).map_err(error)?,
        DocumentFold(value) => serde_json::to_value(value).map_err(error)?,
        SearchSummary(value) => serde_json::to_value(value).map_err(error)?,
        Overview(value) => serde_json::to_value(value).map_err(error)?,
        Graph(value) => serde_json::to_value(value).map_err(error)?,
        Neighbors(value) => serde_json::to_value(value).map_err(error)?,
        Evidence(value) => serde_json::to_value(value).map_err(error)?,
        Note(value) => serde_json::to_value(value).map_err(error)?,
        Notes(value) => serde_json::to_value(value).map_err(error)?,
    };
    Ok(value)
}
async fn rpc<R: tauri::Runtime>(state: &AppState<R>, operation: Operation) -> CommandResult<serde_json::Value> {
    if state.quitting.load(Ordering::Relaxed) {
        return Err("SAG 正在退出".into());
    }
    let mut client = state.client.lock().unwrap().clone();
    if !client.is_connected() {
        let _guard = state.reconnect.lock().await;
        if state.quitting.load(Ordering::Relaxed) {
            return Err("SAG 正在退出".into());
        }
        client = state.client.lock().unwrap().clone();
        if !client.is_connected() {
            client = sag_client::ensure(&state.data_dir, &state.service_binary)
                .await
                .map_err(error)?;
            client
                .call(Operation::Snapshot, Duration::from_secs(30))
                .await
                .map_err(error)?;
            *state.client.lock().unwrap() = client.clone();
            emit(&state.app, "data-changed", ());
            emit(&state.app, "history-changed", ());
            emit(&state.app, "settings-changed", ());
        }
    }
    if state.quitting.load(Ordering::Relaxed) {
        return Err("SAG 正在退出".into());
    }
    output_value(
        client
            .call(operation, Duration::from_secs(600))
            .await
            .map_err(error)?,
    )
}
macro_rules! remote {
    ($name:ident() => $variant:ident) => {
        #[tauri::command]
        async fn $name(state:State<'_,Arc<AppState>>)->CommandResult<serde_json::Value>{rpc(&state,Operation::$variant).await}
    };
    ($name:ident($($arg:ident:$ty:ty),+) => $variant:ident) => {
        #[tauri::command]
        async fn $name($($arg:$ty,)+state:State<'_,Arc<AppState>>)->CommandResult<serde_json::Value>{rpc(&state,Operation::$variant{$($arg),+}).await}
    };
}
/// Connects to the service once at startup to prepare the default library.
///
/// Connection failures are reported to the window instead of aborting
/// setup: a stale service record, an older daemon that is still running,
/// or a slow shutdown during upgrade must leave the user with a visible
/// error and a retry, not a silently closed application.
fn connect_on_startup(state: Arc<AppState>, fresh_library: bool) {
    tauri::async_runtime::spawn(async move {
        match rpc(&state, Operation::GetSettings).await {
            Ok(_) => {
                if fresh_library {
                    let result = async {
                        let documents = dirs::document_dir().ok_or("无法获取文稿目录")?;
                        let root = web_clipper::prepare_default_library(&documents)?;
                        rpc(&state, Operation::AddRoot { path: root.display().to_string() }).await?;
                        Ok::<(), String>(())
                    }.await;
                    if let Err(error) = result { emit(&state.app, "app-error", error); }
                }
            }
            Err(error) => eprintln!("启动时连接 SAG 服务失败：{error:#}"),
        }
    });
}
struct InterfaceLanguage {
    announced: String,
    tray: String,
}

impl InterfaceLanguage {
    fn new() -> Self {
        let default = protocol::locales::default_interface_language();
        Self {
            announced: default.into(),
            tray: default.into(),
        }
    }
}

fn apply_interface_language<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    applied_language: &Mutex<InterfaceLanguage>,
    language: String,
) {
    let refresh_tray = applied_language.lock().unwrap().tray != language;
    if refresh_tray {
        if let Some(tray) = app.tray_by_id("main") {
            match tray_menu(app, &language).and_then(|menu| tray.set_menu(Some(menu))) {
                Ok(()) => applied_language.lock().unwrap().tray.clone_from(&language),
                Err(error) => eprintln!("Could not update the tray menu: {error}"),
            }
        }
    }
    let mut applied = applied_language.lock().unwrap();
    if applied.announced != language {
        applied.announced.clone_from(&language);
        drop(applied);
        emit(app, "interface-language-changed", language);
    }
}

async fn refresh_interface_language<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    client: Client,
    applied_language: Arc<Mutex<InterfaceLanguage>>,
    mut changes: tokio::sync::watch::Receiver<()>,
) {
    while changes.changed().await.is_ok() {
        let response = client.call(Operation::GetSettings, Duration::from_secs(2)).await;
        match changes.has_changed() {
            Ok(true) => continue,
            Ok(false) => {}
            Err(_) => break,
        }
        match response {
            Ok(Output::Settings(settings)) => {
                apply_interface_language(&app, &applied_language, settings.language);
            }
            Ok(_) => eprintln!("Unexpected settings response while refreshing the interface language"),
            Err(error) => eprintln!("Could not load the interface language: {error}"),
        }
    }
}

fn forward_events<R: tauri::Runtime>(state: Arc<AppState<R>>) -> tauri::async_runtime::JoinHandle<()> {
    tauri::async_runtime::spawn(async move {
        let mut reported: Option<String> = None;
        let applied_language = Arc::new(Mutex::new(InterfaceLanguage::new()));
        loop {
            if state.quitting.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            }
            let mut client = state.client.lock().unwrap().clone();
            if !client.is_connected() {
                tokio::time::sleep(Duration::from_millis(250)).await;
                let _guard = state.reconnect.lock().await;
                client = state.client.lock().unwrap().clone();
                if !client.is_connected() {
                    // Keep trying: the user may stop an old service or the
                    // window may trigger `rpc`, which restarts it. Each
                    // distinct failure is reported once.
                    let failure = match Client::connect(&state.data_dir).await {
                        Ok(Some(connected)) => {
                            match protocol::BuildInfo::from(connected.info())
                                .check_compatible(&protocol::BuildInfo::current())
                            {
                                Ok(()) => {
                                    client = connected;
                                    *state.client.lock().unwrap() = client.clone();
                                    reported = None;
                                    None
                                }
                                Err(error) => Some(format!("{error:#}")),
                            }
                        }
                        Ok(None) => continue,
                        Err(error) => Some(format!("SAG 服务重连失败：{error:#}")),
                    };
                    if let Some(message) = failure {
                        if reported.as_deref() != Some(&message) {
                            emit(&state.app, "app-error", message.clone());
                            reported = Some(message);
                        }
                        drop(_guard);
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue;
                    }
                }
            }
            let mut events = client.subscribe();
            let language = match client.call(Operation::Snapshot, Duration::from_secs(30)).await {
                Ok(Output::Snapshot(snapshot)) => snapshot.settings.language,
                Ok(_) => {
                    emit(&state.app, "app-error", "无法恢复 SAG 状态：快照响应无效");
                    continue;
                }
                Err(error) => {
                    emit(&state.app, "app-error", format!("无法恢复 SAG 状态：{error:#}"));
                    continue;
                }
            };
            apply_interface_language(&state.app, &applied_language, language);
            let (language_refresh, changes) = tokio::sync::watch::channel(());
            let mut language_worker = tokio::task::JoinSet::new();
            language_worker.spawn(refresh_interface_language(
                state.app.clone(),
                client.clone(),
                applied_language.clone(),
                changes,
            ));
            emit(&state.app, "data-changed", ());
            emit(&state.app, "history-changed", ());
            emit(&state.app, "settings-changed", ());
            loop {
                match events.recv().await {
                    Ok(envelope) => match envelope.event {
                        ServiceEvent::DataChanged => emit(&state.app, "data-changed", ()),
                        ServiceEvent::SettingsChanged => {
                            emit(&state.app, "settings-changed", ());
                            let _ = language_refresh.send(());
                        }
                        ServiceEvent::HistoryChanged => emit(&state.app, "history-changed", ()),
                        ServiceEvent::IndexProgress(value) => {
                            emit(&state.app, "index-progress", value)
                        }
                        ServiceEvent::AppError(value) => emit(&state.app, "app-error", value),
                        ServiceEvent::QueryProgress(value) => {
                            emit(&state.app, "query-progress", value)
                        }
                        ServiceEvent::DocumentFoldProgress(value) => {
                            emit(&state.app, "document-fold-progress", value)
                        }
                        ServiceEvent::TaskPreviewDelta { id, text } => {
                            emit(&state.app, "task-preview-delta", serde_json::json!({ "id": id, "text": text }))
                        }
                        ServiceEvent::ToolApproval(value) => {
                            emit(&state.app, "tool-approval", value)
                        }
                        ServiceEvent::ServiceDisconnected(value) => {
                            emit(&state.app, "app-error", value);
                            break;
                        }
                    },
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        emit(&state.app, "data-changed", ());
                        emit(&state.app, "settings-changed", ());
                        let _ = language_refresh.send(());
                    }
                    Err(error) => {
                        emit(
                            &state.app,
                            "app-error",
                            format!("SAG 事件连接中断：{error}"),
                        );
                        break;
                    }
                }
            }
            language_worker.shutdown().await;
        }
    })
}

#[cfg(test)]
mod event_tests;
fn show_main_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    let window = app.get_webview_window("main").unwrap();
    window.show()?;
    window.unminimize()?;
    window.set_focus()
}
fn tray_menu<R: tauri::Runtime>(app: &tauri::AppHandle<R>, language: &str) -> tauri::Result<Menu<R>> {
    let labels = &protocol::locales::interface_locale(language).tray;
    let open = MenuItem::with_id(
        app,
        "sag-open",
        &labels.open,
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(
        app,
        "sag-quit",
        &labels.quit,
        true,
        None::<&str>,
    )?;
    let quick = MenuItem::with_id(app, "sag-quick-search", &labels.quick_search, true, None::<&str>)?;
    Menu::with_items(app, &[&quick, &open, &quit])
}
#[tauri::command]
fn reveal_main_window(app: tauri::AppHandle) -> CommandResult<()> {
    show_main_window(&app).map_err(error)
}
#[tauri::command]
#[cfg(target_os = "macos")]
fn quit_application(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
#[cfg(not(target_os = "macos"))]
async fn quit_application(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    if let Err(message) = stop_background(&state).await {
        show_main_window(&app).map_err(|error| format!("{message}；无法显示主窗口：{error}"))?;
        return Err(message);
    }
    app.exit(0);
    Ok(())
}

async fn stop_background<R: tauri::Runtime>(state: &AppState<R>) -> CommandResult<()> {
    // Block automatic startup/reconnect before requesting shutdown. Reuse the
    // reconnect lock so an already-starting service is stopped as well.
    state.quitting.store(true, Ordering::Relaxed);
    let result = async {
        let _guard = state.reconnect.lock().await;
        if let Some(client) = Client::connect(&state.data_dir).await.map_err(error)? {
            client
                .call(Operation::Shutdown, Duration::from_secs(10))
                .await
                .map_err(error)?;
            sag_client::wait_stopped(&state.data_dir).await.map_err(error)?;
        }
        Ok(())
    }.await;
    if result.is_err() {
        state.quitting.store(false, Ordering::Relaxed);
    }
    result
}

remote!(list_roots() => ListRoots);
remote!(list_entries(path:String,folder_times:Option<bool>) => ListEntries);
remote!(search_quick(id:String,query:String,scope:Vec<String>,page:usize) => SearchQuick);
remote!(search_entries(id:String,query:String,scope:Vec<String>,page:usize) => SearchEntries);
remote!(list_files() => ListFiles);
remote!(read_document(path:String) => ReadDocument);
remote!(preview_pdf_page(path:String,index:usize) => PreviewPdfPage);
remote!(preview_document(path:String) => PreviewDocument);
remote!(read_help_document(path:String) => ReadHelpDocument);
remote!(explore_overview(scope:String,query:String,visible:Vec<i64>) => ExploreOverview);
remote!(explore_graph(scope:String,request_id:String) => ExploreGraph);
remote!(explore_neighbors(scope:String,center_id:i64,snapshot:Option<String>,offset:usize,request_id:String) => ExploreNeighbors);
remote!(explore_evidence(scope:String,snapshot:String,source:i64,target:i64) => ExploreEvidence);
remote!(add_root(path:String) => AddRoot);
remote!(add_root_with_options(path:String,options:sag_protocol::types::FolderIndexOptions) => AddRootWithOptions);
remote!(get_folder_index_options(path:String) => GetFolderIndexOptions);
remote!(save_folder_index_options(path:String,options:sag_protocol::types::FolderIndexOptions,rebuild:bool) => SaveFolderIndexOptions);
remote!(rename_folder(path:String,name:String) => RenameFolder);
remote!(remove_root(path:String) => RemoveRoot);
remote!(trash_folder(path:String) => TrashFolder);
remote!(trash_file(path:String) => TrashFile);
remote!(clear_folder(path:String) => ClearFolder);
remote!(list_removed_directories() => RemovedDirectories);
remote!(refresh_root(path:String) => RefreshRoot);
remote!(reindex_all() => ReindexAll);
remote!(reindex_file(path:String) => ReindexFile);
remote!(import_files(root:String,paths:Vec<String>) => ImportFiles);
remote!(retry_failed_indexes() => RetryFailedIndexes);
remote!(get_index_status() => GetIndexStatus);
remote!(get_index_history() => GetIndexHistory);
remote!(get_index_history_log(id:i64) => GetIndexHistoryLog);
remote!(set_conversion_workers(workers:usize) => SetConversionWorkers);
remote!(clear_index_history() => ClearIndexHistory);
remote!(set_index_paused(paused:bool) => SetIndexPaused);
remote!(remove_all_roots() => RemoveAllRoots);
remote!(save_document(path:String,body:String,expected_hash:Option<String>) => SaveDocument);
remote!(get_chat_import_folder() => GetChatImportFolder);
remote!(online_import(action:sag_protocol::online_import::Action) => OnlineImport);
#[tauri::command]
async fn export_task_result(app: tauri::AppHandle, request: tauri::ipc::Request<'_>) -> CommandResult<()> {
    use base64::Engine;
    use tauri_plugin_dialog::DialogExt;
    let raw = request.headers().get("x-sag-name").ok_or("缺少文件名")?;
    let name = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(raw.as_bytes()).map_err(error)?).map_err(error)?;
    let ext = if name.ends_with(".zip") { "zip" } else { "md" };
    if name.contains(['/', '\\', ':']) || !name.ends_with(&format!(".{ext}")) { return Err("文件名无效".into()); }
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("文件内容无效".into()) };
    let bytes=bytes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(path) = app.dialog().file().set_file_name(name).add_filter(ext,&[ext]).blocking_save_file() {
            let path = path.into_path().map_err(error)?;
            if path.extension().and_then(|value| value.to_str()) != Some(ext) { return Err("文件扩展名无效".into()); }
            std::fs::write(path, bytes).map_err(error)?;
        }
        Ok(())
    }).await.map_err(error)?
}
remote!(scheduled_tasks(action:sag_protocol::scheduled::Action) => ScheduledTasks);
remote!(agent_artifacts(action:sag_protocol::agent_artifacts::Action) => AgentArtifacts);
#[tauri::command]
async fn choose_artifact_directory(app: tauri::AppHandle, title: String) -> CommandResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(folder) = app.dialog().file().set_title(title).blocking_pick_folder() else {
            return Ok(None);
        };
        let path = folder.into_path().map_err(error)?.canonicalize().map_err(error)?;
        Ok(Some(path.to_string_lossy().into_owned()))
    }).await.map_err(error)?
}
remote!(get_chat_import_schedule(source:sag_protocol::ChatSource) => GetChatImportSchedule);
remote!(save_chat_import_schedule(source:sag_protocol::ChatSource,schedule:sag_protocol::ChatImportSchedule) => SaveChatImportSchedule);
#[tauri::command]
async fn choose_chat_import_folder(state: State<'_, Arc<AppState>>) -> CommandResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let app = state.app.clone();
    let current: String = serde_json::from_value(rpc(&state, Operation::GetChatImportFolder).await?).map_err(error)?;
    let selected = tauri::async_runtime::spawn_blocking(move || {
        let current = PathBuf::from(current);
        let start = if current.is_dir() { current.as_path() } else { current.parent().unwrap() };
        app.dialog().file().set_directory(start).blocking_pick_folder()
    }).await.map_err(error)?;
    let Some(selected) = selected else { return Ok(None) };
    let path = selected.into_path().map_err(error)?.to_string_lossy().into_owned();
    let saved = rpc(&state, Operation::SetChatImportFolder { path }).await?;
    Ok(Some(serde_json::from_value(saved).map_err(error)?))
}
remote!(list_chat_sessions(source:sag_protocol::ChatSource,source_root:Option<String>,query:sag_protocol::ChatListQuery) => ListChatSessions);
remote!(preview_chat_import(source:sag_protocol::ChatSource,source_root:String,paths:Vec<String>,include_tools:bool) => PreviewChatImport);
remote!(import_chat_sessions(source:sag_protocol::ChatSource,source_root:String,sessions:Vec<sag_protocol::ChatSession>,include_tools:bool) => ImportChatSessions);
remote!(save_note(conversation_id:String,message_index:usize,target:Option<String>,file_name:Option<String>,expected_hash:Option<String>,remember:bool) => SaveNote);
remote!(excerpt_target(path:String,create:bool) => ExcerptTarget);
remote!(list_notes(scope:Option<String>) => ListNotes);
#[tauri::command]
async fn list_references(state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::List }).await
}
#[tauri::command]
async fn save_reference(reference: sag_protocol::reference::Reference, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::Save { reference } }).await
}
#[tauri::command]
async fn delete_reference(id: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::Delete { id } }).await
}
#[tauri::command]
async fn import_bibtex(text: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::ImportBibtex { text } }).await
}
#[tauri::command]
async fn import_ris(text: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::ImportRis { text } }).await
}
#[tauri::command]
async fn import_csl(text: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::ImportCsl { text } }).await
}
#[tauri::command]
async fn capture_reference(input: String, translate: bool, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::Capture { input, translate } }).await
}
#[tauri::command]
async fn translate_reference(id: String, lang: Option<String>, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::Translate { id, lang } }).await
}

#[tauri::command]
async fn reference_action(action: serde_json::Value, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    let action: sag_protocol::reference::Action = serde_json::from_value(action).map_err(error)?;
    rpc(&state, Operation::Reference { action }).await
}
#[tauri::command]
async fn list_collections(state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::Collections }).await
}
#[tauri::command]
async fn create_collection(name: String, parent: Option<String>, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::CreateCollection { name, parent } }).await
}
#[tauri::command]
async fn rename_collection(id: String, name: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::RenameCollection { id, name } }).await
}
#[tauri::command]
async fn delete_collection(id: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::DeleteCollection { id } }).await
}
#[tauri::command]
async fn reorder_collection(id: String, sort: i64, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::ReorderCollection { id, sort } }).await
}
#[tauri::command]
async fn item_notes(item_id: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::ItemNotes { item_id } }).await
}
#[tauri::command]
async fn attach_item_note(item_id: String, title: String, content: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::AttachItemNote { item_id, title, content } }).await
}
#[tauri::command]
async fn detach_item_note(id: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::DetachItemNote { id } }).await
}
#[tauri::command]
async fn list_annotations(item_id: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::Annotations { item_id } }).await
}
#[tauri::command]
async fn add_annotation(annotation: sag_protocol::reference::Annotation, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::AddAnnotation { annotation } }).await
}
#[tauri::command]
async fn delete_annotation(id: String, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::DeleteAnnotation { id } }).await
}
#[tauri::command]
async fn render_csl(ids: Vec<String>, style: Option<String>, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::RenderCsl { ids, style } }).await
}
#[tauri::command]
async fn export_references(format: String, ids: Vec<String>, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Reference { action: sag_protocol::reference::Action::Export { format, ids } }).await
}

remote!(get_note(path:String) => GetNote);
remote!(verify_notes(paths:Vec<String>) => VerifyNotes);
remote!(put_draft(draft:Draft) => PutDraft);
remote!(list_drafts() => ListDrafts);
remote!(delete_draft(path:String) => DeleteDraft);
remote!(get_settings() => GetSettings);
remote!(get_docling_status() => DoclingStatus);
remote!(install_docling() => InstallDocling);
remote!(import_docling_component(path:String) => ImportDoclingComponent);
remote!(install_docling_profiles(profiles:Vec<DoclingProfile>) => InstallDoclingProfiles);
remote!(install_docling_from_resource(profiles:Vec<DoclingProfile>) => InstallDoclingFromResource);
remote!(cancel_docling_install() => CancelDoclingInstall);
remote!(uninstall_docling() => UninstallDocling);
remote!(clear_model_key(kind:String) => ClearModelKey);
remote!(mineru_schema() => MineruSchema);
remote!(test_mineru(config:sag_protocol::mineru::MineruConfig,key:String,model_proxy:Option<ModelProxy>) => TestMineru);
remote!(clear_mineru_key(config:sag_protocol::mineru::MineruConfig) => ClearMineruKey);
remote!(runtime_schema() => RuntimeSchema);
remote!(test_model(kind:String,config:ModelConfig,key:String,model_proxy:Option<ModelProxy>) => TestModel);
remote!(test_proxy_connection(proxy:ModelProxy) => TestProxyConnection);
remote!(list_answer_models(config:ModelConfig,key:String,model_proxy:Option<ModelProxy>) => ListAnswerModels);
remote!(test_mcp(server:McpServer,credentials:Option<McpCredentials>) => TestMcp);
remote!(resolve_tool_approval(id:String,allow:bool) => ResolveToolApproval);
remote!(list_conversations() => ListConversations);
remote!(clear_conversations() => ClearConversations);
remote!(clear_all_data() => ClearAllData);
remote!(edit_conversation(id:String,title:Option<String>,deleted:Option<bool>) => EditConversation);
remote!(replace_messages(id:String,messages:Vec<Message>) => ReplaceMessages);
remote!(cancel_query(id:String) => CancelQuery);
remote!(run_query(query:Query) => RunQuery);
remote!(fold_document(id:String,document:sag_protocol::FoldDocument) => FoldDocument);
remote!(summarize_search(id:String,question:String,results:Vec<Candidate>) => SummarizeSearch);
remote!(load_image(path:String) => LoadImage);
remote!(get_service_info() => Info);

const CHAT_IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif"];
use sag_protocol::photo;

fn chat_image_magic(extension: &str, bytes: &[u8]) -> bool {
    match extension {
        "jpg" | "jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "webp" => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        "bmp" => bytes.starts_with(b"BM"),
        "tif" | "tiff" => bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*"),
        "heic" | "heif" => {
            bytes.len() >= 12
                && &bytes[4..8] == b"ftyp"
                && ["heic", "heix", "hevc", "hevx", "mif1", "msf1", "heim", "heis"]
                    .iter()
                    .any(|brand| &bytes[8..12] == brand.as_bytes())
        }
        _ => false,
    }
}

fn store_chat_image(
    data_dir: &Path,
    generation: photo::AttachmentGeneration,
    name: &str,
    extension: &str,
    bytes: &[u8],
) -> CommandResult<ChatImage> {
    use sha2::{Digest, Sha256};
    use image::GenericImageView;
    if bytes.len() > photo::MAX_BYTES {
        return Err("照片不得超过 20 MiB".into());
    }
    if !chat_image_magic(extension, bytes) {
        return Err("照片内容与扩展名不符".into());
    }
    // Normalize before storing so history previews stay small. HEIC is decoded
    // later by the service because the webview and image crate cannot read it.
    let (stored, extension, width, height) = if matches!(extension, "heic" | "heif") {
        (bytes.to_vec(), extension.to_owned(), 0, 0)
    } else {
        let (source_width, source_height) = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format().map_err(error)?.into_dimensions().map_err(error)?;
        photo::check_dimensions(source_width, source_height).map_err(error)?;
        let image = image::load_from_memory(bytes).map_err(|reason| format!("无法读取照片：{reason}"))?;
        let image = if source_width.max(source_height) > 1600 {
            image.resize(1600, 1600, image::imageops::FilterType::Lanczos3)
        } else {
            image
        };
        let (width, height) = image.dimensions();
        let mut output = std::io::Cursor::new(Vec::new());
        let extension = if matches!(extension, "png" | "gif" | "bmp" | "tif" | "tiff") {
            image
                .write_to(&mut output, image::ImageFormat::Png)
                .map_err(|reason| format!("无法保存照片：{reason}"))?;
            "png"
        } else {
            let rgb = image.to_rgb8();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut output, 88)
                .encode_image(&rgb)
                .map_err(|reason| format!("无法保存照片：{reason}"))?;
            "jpg"
        };
        (output.into_inner(), extension.to_owned(), width, height)
    };
    let _guard = generation.write_guard(data_dir).map_err(error)?;
    let directory = data_dir.join(photo::ATTACHMENT_DIRECTORY);
    std::fs::create_dir_all(&directory).map_err(error)?;
    let mut hasher = Sha256::new();
    hasher.update(name.as_bytes());
    hasher.update(&bytes[..bytes.len().min(4096)]);
    hasher.update(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or_default()
            .to_le_bytes(),
    );
    let stem = format!("{:x}", hasher.finalize())[..32].to_owned();
    let id = format!("{stem}.{extension}");
    let path = directory.join(&id);
    std::fs::write(&path, stored).map_err(error)?;
    std::fs::write(
        directory.join(format!("{stem}.json")),
        serde_json::json!({ "name": name }).to_string(),
    )
    .map_err(error)?;
    Ok(ChatImage {
        id,
        name: name.to_owned(),
        width,
        height,
        path: path.display().to_string(),
    })
}

#[tauri::command]
async fn save_chat_image(path: String, state: State<'_, Arc<AppState>>) -> CommandResult<ChatImage> {
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let generation = photo::AttachmentGeneration::capture(&data_dir).map_err(error)?;
        let path = PathBuf::from(path);
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
            .filter(|value| CHAT_IMAGE_EXTENSIONS.contains(&value.as_str()))
            .ok_or("请选择 JPG、PNG、WebP、GIF、BMP、TIFF 或 HEIC 照片")?;
        let bytes = photo::read_file(&path).map_err(error)?;
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("照片")
            .to_owned();
        store_chat_image(&data_dir, generation, &name, &extension, &bytes)
    }).await.map_err(error)?
}

#[tauri::command]
async fn save_chat_image_data(
    name: String,
    data: String,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<ChatImage> {
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let generation = photo::AttachmentGeneration::capture(&data_dir).map_err(error)?;
        use base64::Engine;
        let (mime, payload) = data
            .split_once(";base64,")
            .ok_or("照片数据无效")?;
        let extension = match mime.trim_start_matches("data:image/").trim() {
            "jpeg" | "jpg" => "jpg",
            "png" => "png",
            "gif" => "gif",
            "webp" => "webp",
            "bmp" => "bmp",
            "tiff" => "tiff",
            "heic" | "heif" => "heic",
            _ => return Err("不支持的聊天图片格式".into()),
        };
        if payload.len() > photo::MAX_BYTES.div_ceil(3) * 4 {
            return Err("照片不得超过 20 MiB".into());
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(payload)
            .map_err(|_| "照片数据无效".to_string())?;
        let name = if name.trim().is_empty() { "照片".to_owned() } else { name };
        store_chat_image(&data_dir, generation, &name, extension, &bytes)
    }).await.map_err(error)?
}
#[tauri::command]
async fn manage_api(action: sag_protocol::ApiAction, state: State<'_, Arc<AppState>>) -> CommandResult<serde_json::Value> {
    rpc(&state, Operation::Api { action }).await
}

#[tauri::command]
async fn save_settings(
    settings: Settings,
    answer_key: String,
    jev_key: String,
    mineru_key: Option<String>,
    mcp_credentials: Option<std::collections::BTreeMap<String, McpCredentials>>,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<serde_json::Value> {
    rpc(
        &state,
        Operation::SaveSettings {
            settings,
            answer_key,
            jev_key,
            mineru_key: mineru_key.unwrap_or_default(),
            mcp_credentials,
        },
    )
    .await
}
#[tauri::command]
async fn reveal_path(path: String, state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    let value = rpc(&state, Operation::AuthorizePath { path }).await?;
    reveal(Path::new(value.as_str().unwrap())).map_err(error)
}

#[tauri::command]
async fn open_source_file(path: String, state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    let value = rpc(&state, Operation::AuthorizePath { path }).await?;
    let path = Path::new(value.as_str().unwrap());
    if !path.is_file() { return Err("原文件不可用".into()); }
    tauri::async_runtime::spawn_blocking(move || open_local_file(Path::new(value.as_str().unwrap())))
        .await.map_err(error)?
}
#[tauri::command]
async fn reveal_docling_log(state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    let log = state.data_dir.join("docling").join("install-diagnostics.log");
    if !log.is_file() {
        return Err("尚未生成安装日志".into());
    }
    reveal(&log).map_err(error)
}
#[tauri::command]
async fn open_index_history_file(id: i64, path: String, state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    let value = rpc(&state, Operation::AuthorizeIndexHistoryFile { id, path }).await?;
    open_local_file(Path::new(value.as_str().unwrap()))
}
fn open_local_file(path: &Path) -> CommandResult<()> {
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = std::process::Command::new("xdg-open");
    if !command.arg(path).status().map_err(error)?.success() {
        return Err("无法用系统默认应用打开原文件".into());
    }
    Ok(())
}
#[tauri::command]
fn open_data_directory(state: State<Arc<AppState>>) -> CommandResult<()> {
    reveal(&state.data_dir).map_err(error)
}
#[tauri::command]
fn open_about_link(target: &str) -> CommandResult<()> {
    let url = sag_protocol::about_links::url(target).ok_or("未知的关于页面链接")?;
    open_browser_url(url)
}
#[tauri::command]
fn open_external_link(url: &str) -> CommandResult<()> {
    let url = tauri::Url::parse(url).map_err(error)?;
    if !matches!(url.scheme(), "http" | "https" | "mailto") {
        return Err("不支持的外部链接".into());
    }
    open_browser_url(url.as_str())
}
fn open_browser_url(url: &str) -> CommandResult<()> {
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = std::process::Command::new("xdg-open");
    if !command.arg(url).status().map_err(error)?.success() {
        return Err("无法在浏览器中打开链接".into());
    }
    Ok(())
}
fn internal_navigation(url: &tauri::Url, dev_url: Option<&tauri::Url>, discover_preview: bool) -> bool {
    (url.scheme() == "tauri" && url.host_str() == Some("localhost"))
        || (matches!(url.scheme(), "http" | "https") && url.host_str() == Some("tauri.localhost"))
        || (url.scheme() == "about" && matches!(url.path(), "blank" | "srcdoc"))
        || dev_url.is_some_and(|dev| url.origin() == dev.origin())
        || (url.scheme() == "https"
            && url.host_str() == Some("sag.wiki")
            && url.port().is_none()
            && url.path() == "/")
        || (discover_preview
            && url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && matches!(url.port(), Some(4175 | 4184)))
}
#[cfg(test)]
mod navigation_tests {
    use super::*;

    #[test]
    fn external_pages_cannot_replace_the_app_or_document() {
        for address in ["https://psycnet.apa.org/record/2010-07936-005", "https://example.org", "file:///tmp/index.html", "javascript:alert(1)"] {
            assert!(!internal_navigation(&tauri::Url::parse(address).unwrap(), None, false));
        }
        for address in ["tauri://localhost/", "http://tauri.localhost/index.html", "about:srcdoc#chapter", "about:blank"] {
            assert!(internal_navigation(&tauri::Url::parse(address).unwrap(), None, false));
        }
        let dev = tauri::Url::parse("http://127.0.0.1:1420").unwrap();
        assert!(internal_navigation(&dev, Some(&dev), false));
        assert!(!internal_navigation(&tauri::Url::parse("http://127.0.0.1:1433").unwrap(), Some(&dev), false));
        assert!(open_external_link("file:///tmp/index.html").is_err());
    }

    #[test]
    fn discover_allows_production_and_opt_in_local_preview() {
        let preview = tauri::Url::parse("http://127.0.0.1:4175/").unwrap();
        assert!(!internal_navigation(&preview, None, false));
        assert!(internal_navigation(&preview, None, true));
        let rss = tauri::Url::parse("http://127.0.0.1:4184/").unwrap();
        assert!(internal_navigation(&rss, None, true));
        assert!(!internal_navigation(&rss, None, false));
        let online = tauri::Url::parse("https://sag.wiki/?v=1#shared").unwrap();
        assert!(internal_navigation(&online, None, true));
        assert!(internal_navigation(&online, None, false));
        for address in ["https://sag.wiki.evil.example/", "https://sag.wiki:444/", "http://sag.wiki/", "https://sag.wiki/article", "https://127.0.0.1:4175/", "http://localhost:4175/", "http://127.0.0.1:4176/"] {
            assert!(!internal_navigation(&tauri::Url::parse(address).unwrap(), None, true));
        }
    }
}
fn reveal(path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let mut c = std::process::Command::new("open");
        if path.is_file() {
            c.arg("-R");
        }
        if !c.arg(path).status()?.success() {
            anyhow::bail!("Finder 未能打开此位置")
        }
    }
    #[cfg(target_os = "windows")]
    {
        let mut c = std::process::Command::new("explorer.exe");
        if path.is_file() {
            c.arg(format!("/select,{}", path.display()));
        } else {
            c.arg(path);
        }
        c.spawn()?;
    }
    Ok(())
}

pub fn run() {
    let discover_preview = cfg!(debug_assertions)
        && std::env::var("VITE_SAG_DISCOVER_PREVIEW").as_deref() == Ok("1");
    let builder = tauri::Builder::default();
    // Detect a second Windows launch before initializing shortcuts, the tray or service.
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        if let Err(error) = show_main_window(app) {
            emit(app, "app-error", error.to_string());
        }
    }));
    let app = builder
        .plugin(tauri::plugin::Builder::<tauri::Wry>::new("external-links")
            .on_navigation(move |webview, url| {
                let app = webview.app_handle();
                if internal_navigation(
                    url,
                    if cfg!(debug_assertions) { app.config().build.dev_url.as_ref() } else { None },
                    discover_preview,
                ) {
                    return true;
                }
                if let Err(error) = open_external_link(url.as_str()) {
                    emit(app, "app-error", error);
                }
                false
            }).build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().with_handler(quick_search::handle).build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::UpdateSession::default())
        .manage(media_preview::Previews::default())
        .register_asynchronous_uri_scheme_protocol("sag-media", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(media_preview::serve(&app.state::<media_preview::Previews>(), request));
            });
        })
        .manage(note_import::Imports::default())
        .manage(share::Shares::default())
        .setup(|app| {
            #[cfg(windows)]
            windows_icon::set_taskbar_icon(app.get_webview_window("main").unwrap().hwnd()?)?;
            tauri::async_runtime::spawn(async {
                loop {
                    if let Err(error) = sag_client::share::history() {
                        eprintln!("清理过期分享记录失败：{error:#}");
                    }
                    tokio::time::sleep(Duration::from_secs(30)).await;
                }
            });
            let data = match protocol::data_dir() {
                Ok(data) => data,
                Err(failure) => {
                    app.get_webview_window("main").unwrap().hide()?;
                    data_directory::recover_at_startup(app.handle(), error(failure));
                    return Ok(());
                }
            };
            quick_search::initialize(app.handle(), &data)?;
            let fresh_library = !data.join("sag.sqlite").try_exists()?;
            let cli_install_error = cli_commands::initialize_cli(app.handle()).err();
            let source = cli_commands::service_source(app.handle(), cli_install_error.is_none())
                .map_err(anyhow::Error::msg)?;
            // The service is connected asynchronously by `connect_on_startup`
            // and on demand by `rpc`; the tray starts with the default language.
            let language = protocol::locales::default_interface_language();
            let icon = app.default_window_icon().unwrap().clone();
            #[cfg(target_os = "macos")]
            let icon = {
                // Crop app-icon padding so the menu-bar silhouette remains readable.
                let width = icon.width() as usize;
                let height = icon.height() as usize;
                let left = width / 8;
                let top = height / 8;
                let tray_width = width - 2 * left;
                let tray_height = height - 2 * top;
                let mut rgba: Vec<u8> = icon
                    .rgba()
                    .chunks_exact(width * 4)
                    .skip(top)
                    .take(tray_height)
                    .flat_map(|row| row[left * 4..(left + tray_width) * 4].iter().copied())
                    .collect();
                for pixel in rgba.chunks_exact_mut(4) {
                    pixel[3] = (u16::from(pixel[3]) * (255 - u16::from(pixel[0])) / 255) as u8;
                    pixel[..3].fill(0);
                }
                tauri::image::Image::new_owned(rgba, tray_width as u32, tray_height as u32)
            };
            TrayIconBuilder::with_id("main")
                .icon(icon)
                .icon_as_template(cfg!(target_os = "macos"))
                .tooltip("SAG Wiki")
                .menu(&tray_menu(app.handle(), language)?)
                .show_menu_on_left_click(!cfg!(target_os = "windows"))
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "sag-quick-search" => {
                        if let Err(e) = quick_search::toggle(app) { emit(app, "app-error", e); }
                    }
                    "sag-open" => {
                        if let Err(e) = show_main_window(app) {
                            emit(app, "app-error", e.to_string());
                        }
                    }
                    "sag-quit" => emit(app, "quit-requested", ()),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    #[cfg(target_os = "windows")]
                    if matches!(
                        event,
                        tauri::tray::TrayIconEvent::Click {
                            button: tauri::tray::MouseButton::Left,
                            button_state: tauri::tray::MouseButtonState::Up,
                            ..
                        }
                    ) {
                        if let Err(e) = show_main_window(tray.app_handle()) {
                            emit(tray.app_handle(), "app-error", e.to_string());
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    let _ = (tray, event);
                })
                .build(app)?;

            let state = Arc::new(AppState {
                client: Mutex::new(Client::disconnected()),
                reconnect: tokio::sync::Mutex::new(()),
                app: app.handle().clone(),
                data_dir: data,
                service_binary: source,
                cli_install_error: Mutex::new(cli_install_error),
                quitting: AtomicBool::new(false),
            });
            app.manage(state.clone());
            connect_on_startup(state.clone(), fresh_library);
            forward_events(state);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "quick-search" {
                let restore = matches!(event, tauri::WindowEvent::CloseRequested { .. });
                if let tauri::WindowEvent::CloseRequested { api, .. } = event { api.prevent_close(); }
                if restore || matches!(event, tauri::WindowEvent::Focused(false)) {
                    if let Err(e) = quick_search::dismiss(window.app_handle(), restore) { emit(window.app_handle(), "app-error", e); }
                }
                return;
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Err(e) = window.hide() {
                    emit(window.app_handle(), "app-error", e.to_string());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            channel::config::export_config,
            channel::config::import_config,
            channel::list_sites,
            channel::save_site,
            channel::delete_site,
            channel::channel_folder,
            channel::save_channel_document,
            channel::prepare_publish_images,
            share::prepare_share, share::upload_share, share::close_share, share::receive_share,
            share::get_share_settings, share::save_share_settings, share::share_clipboard,
            share::get_share_history, share::cancel_share,
            note_import::choose_note_import_folder,
            note_import::open_full_disk_access,
            note_import::prepare_note_import,
            note_import::query_apple_notes,
            note_import::read_apple_attachment,
            note_import::write_note_import_file,
            note_import::read_note_import_files,
            note_import::finish_note_import,
            note_import::close_note_import,
            quick_search::get_quick_search,
            quick_search::save_quick_search,
            quick_search::show_quick_search,
            quick_search::hide_quick_search,
            quick_search::open_quick_search_result,
            quick_search::take_quick_search_request,
            quick_search::quick_search_main_ready,
            web_clipper::get_web_clipper,
            web_clipper::add_web_clipper_folder,
            web_clipper::export_web_clipper,
            cli_commands::get_cli_settings,
            cli_commands::save_cli_settings,
            cli_commands::install_cli_integration,
            cli_commands::download_cli_skill,
            cli_commands::test_cli_connection,
            reveal_main_window,
            quit_application,
            list_roots,
            list_entries,
            search_entries,
            search_quick,
            folder_picker::browse_folders,
            folder_picker::folder_locations,
            list_files,
            read_document,
            preview_pdf_page,
            preview_document,
            media_preview::open_media_preview,
            media_preview::close_media_preview,
            read_help_document,
            save_chat_image,
            save_chat_image_data,
            explore_overview,
            explore_graph,
            explore_neighbors,
            explore_evidence,
            add_root,
            add_root_with_options,
            get_folder_index_options,
            save_folder_index_options,
            rename_folder,
            remove_root,
            trash_folder,
            trash_file,
            clear_folder,
            list_removed_directories,
            refresh_root,
            reindex_all,
            reindex_file,
            import_files,
            retry_failed_indexes,
            get_index_status,
            get_index_history,
            get_index_history_log,
            set_conversion_workers,
            open_index_history_file,
            clear_index_history,
            set_index_paused,
            remove_all_roots,
            save_document,
            get_chat_import_folder,
            scheduled_tasks,
            export_task_result,
            agent_artifacts,
            choose_artifact_directory,
            get_chat_import_schedule,
            save_chat_import_schedule,
            choose_chat_import_folder,
            list_chat_sessions,
            preview_chat_import,
            import_chat_sessions,
            online_import,
            save_note,
            excerpt_target,
            list_notes,
            list_references,
            save_reference,
            delete_reference,
            import_bibtex,
            import_ris,
            import_csl,
            capture_reference,
            translate_reference,
            reference_action,
            list_collections,
            create_collection,
            rename_collection,
            delete_collection,
            reorder_collection,
            item_notes,
            attach_item_note,
            detach_item_note,
            list_annotations,
            add_annotation,
            delete_annotation,
            render_csl,
            export_references,

            get_note,
            verify_notes,
            put_draft,
            list_drafts,
            delete_draft,
            get_settings,
            get_docling_status,
            install_docling,
            import_docling_component,
            install_docling_profiles,
            install_docling_from_resource,
            cancel_docling_install,
            uninstall_docling,
            save_settings,
            test_model,
            list_answer_models,
            runtime_schema,
            mineru_schema,
            test_mineru,
            clear_mineru_key,
            test_mcp,
            resolve_tool_approval,
            clear_model_key,
            list_conversations,
            clear_conversations,
            clear_all_data,
            edit_conversation,
            replace_messages,
            cancel_query,
            run_query,
            summarize_search,
            fold_document,
            reveal_path,
            open_source_file,
            reveal_docling_log,
            open_data_directory,
            data_directory::get_data_directory,
            data_directory::migrate_data_directory,
            data_directory::library_backup,
            open_about_link,
            open_external_link,
            updates::check_app_update,
            test_proxy_connection,
            updates::download_app_update,
            updates::install_app_update,
            load_image,
            get_service_info
            ,manage_api
        ])
        .build(tauri::generate_context!())
        .expect("无法启动 SAG Wiki");
    app.run(|app, event| match event {
        tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } => {
            api.prevent_exit();
            emit(app, "quit-requested", ());
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => {
            if let Err(e) = show_main_window(app) {
                emit(app, "app-error", e.to_string());
            }
        }
        _ => {}
    });
}
