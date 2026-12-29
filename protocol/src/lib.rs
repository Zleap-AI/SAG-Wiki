pub mod about_links;
pub mod agent_artifacts;
pub mod scheduled;
pub mod chat_import;
pub mod online_import;
pub use chat_import::*;
pub mod runtime;
pub mod photo;
pub mod locales;
pub mod mineru;
mod build;
mod cli;
pub mod explore;
mod retrieval;
pub mod types;
mod api;
pub use api::{ApiAction, ApiScope};
pub use build::*;
pub use cli::*;
use explore::*;
pub use retrieval::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use types::*;

pub const RETRIEVAL_VERSION: u8 = 10;
pub const BUILD_ID: &str = env!("SAG_BUILD_ID");
pub const BUILD_CHANNEL: &str = env!("SAG_BUILD_CHANNEL");
pub const MAX_FRAME: usize = 128 * 1024;
pub const MAX_MESSAGE: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServiceInfo {
    #[serde(default)]
    pub version: Option<String>,
    pub protocol_version: u32,
    pub build_id: String,
    pub channel: String,
    pub pid: u32,
    pub executable: String,
    pub data_directory: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Access {
    pub enabled: bool,
}
impl Default for Access {
    fn default() -> Self {
        Self { enabled: true }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Query {
    pub id: String,
    pub kind: String,
    pub question: String,
    pub scope: Vec<String>,
    pub references: Vec<String>,
    pub model: String,
    pub conversation_id: Option<String>,
    pub replace_from: Option<usize>,
    pub page: Option<usize>,
    /// Stored photo attachment ids for a chat turn.
    #[serde(default)]
    pub images: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct QueryOutput {
    pub terms: Vec<String>,
    pub elapsed_ms: u64,
    pub results: Vec<Candidate>,
    pub trace: Vec<Trace>,
    pub conversation: Option<Conversation>,
    pub pagination: Option<SearchPagination>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct SearchSummary {
    #[serde(default)]
    pub model: String,
    pub text: String,
    pub evidence: Vec<Candidate>,
    pub context: AnswerContext,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoldDocument {
    pub title: String,
    pub sections: Vec<FoldSection>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoldSection {
    pub id: usize,
    pub title: String,
    pub depth: usize,
    pub units: Vec<FoldUnit>,
    pub tables: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoldUnit {
    pub id: usize,
    pub kind: String,
    pub sentences: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoldedUnit {
    pub id: usize,
    pub evidence: Vec<usize>,
    pub key: String,
    pub takeaway: String,
    pub topic: String,
    pub role: String,
    pub local: bool,
    pub suppressed: bool,
    pub hide_takeaway: bool,
    pub glue: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoldedSection {
    pub id: usize,
    pub takeaway: String,
    pub topic: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoldResult {
    pub units: Vec<FoldedUnit>,
    pub sections: Vec<FoldedSection>,
    pub warnings: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoldProgress {
    pub id: String,
    pub stage: String,
    pub percent: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexEvent {
    pub path: String,
    pub count: usize,
    pub total: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IndexStatus {
    pub paused: bool,
    pub tasks: Vec<IndexTask>,
    #[serde(default)]
    pub failed_files: usize,
    #[serde(default)]
    pub conversion_states: Vec<ConversionState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed_documents: Vec<IndexFailure>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexFailure {
    pub path: String,
    pub root: String,
    pub error: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConversionState {
    pub source: String,
    pub root: String,
    pub status: String,
    pub searchable: bool,
    pub error: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConversionSegment {
    pub current: usize,
    pub total: usize,
    pub start_page: u32,
    pub end_page: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveSegment {
    pub segment_id: usize,
    pub start_page: u32,
    pub end_page: u32,
    pub engine: String,
    pub phase: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SegmentProgress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<SegmentProgressUnit>,
    pub total: usize,
    pub completed: usize,
    pub active: Vec<ActiveSegment>,
    pub waiting_local: usize,
    pub failed: usize,
    pub cancelled: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentProgressUnit {
    Page,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexConversion {
    pub path: String,
    pub engine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segment: Option<ConversionSegment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segment_progress: Option<SegmentProgress>,
}
/// Unique indexed targets checked in a task, independent of phase traversal totals.
/// An update followed by a failure counts in both fields: actual writes are retained.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexSummary {
    pub checked: usize,
    pub reused: usize,
    pub updated: usize,
    pub failed: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexTask {
    /// Stable identity of this root's primary or enhancement lane.
    #[serde(default)]
    pub id: String,
    #[serde(default = "primary_index_task_kind")]
    pub kind: String,
    pub path: String,
    pub stage: String,
    pub completed: usize,
    pub total: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<IndexSummary>,
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conversions: Vec<IndexConversion>,
}
fn primary_index_task_kind() -> String { "primary".into() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexHistory {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub started_at: i64,
    pub finished_at: i64,
    pub completed: usize,
    pub total: usize,
    /// Absent for records created before outcome counts were recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<IndexSummary>,
    pub status: String,
    pub error: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexFileLog {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segment: Option<ConversionSegment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    pub time: i64,
    pub path: String,
    pub stage: String,
    pub status: String,
    pub error: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexHistoryLog {
    pub raw: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub roots: Vec<Root>,
    pub files: Vec<FileInfo>,
    pub settings: Settings,
    pub conversations: Vec<Conversation>,
    pub drafts: Vec<Draft>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "event", content = "payload", rename_all = "kebab-case")]
pub enum ServiceEvent {
    ServiceDisconnected(String),
    DataChanged,
    SettingsChanged,
    HistoryChanged,
    IndexProgress(IndexEvent),
    AppError(String),
    QueryProgress(Progress),
    DocumentFoldProgress(FoldProgress),
    TaskPreviewDelta { id: String, text: String },
    ToolApproval(ToolApproval),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub request_id: Option<String>,
    pub event: ServiceEvent,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "operation", content = "args", rename_all = "snake_case")]
pub enum Operation {
    Api { action: ApiAction },
    OnlineImport { action: online_import::Action },
    ScheduledTasks { action: scheduled::Action },
    AgentArtifacts { action: agent_artifacts::Action },
    DoclingStatus,
    InstallDocling,
    ImportDoclingComponent {
        path: String,
    },
    InstallDoclingProfiles {
        profiles: Vec<DoclingProfile>,
    },
    InstallDoclingFromResource {
        profiles: Vec<DoclingProfile>,
    },
    CancelDoclingInstall,
    UninstallDocling,
    Info,
    Snapshot,
    Cli {
        path: std::path::PathBuf,
        command: Command,
    },
    GetAccess,
    SetAccess {
        access: Access,
    },
    ListRoots,
    ListEntries {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder_times: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        include_removed: Option<bool>,
    },
    FolderProperties {
        id: String,
        path: String,
    },
    SearchQuick {
        id: String,
        query: String,
        scope: Vec<String>,
        page: usize,
    },
    SearchEntries {
        id: String,
        query: String,
        scope: Vec<String>,
        page: usize,
    },
    ListFiles,
    ReadDocument {
        path: String,
    },
    PreviewPdfPage {
        path: String,
        index: usize,
    },
    PreviewDocument {
        path: String,
    },
    ReadHelpDocument {
        path: String,
    },
    SaveDocument {
        path: String,
        body: String,
        expected_hash: Option<String>,
    },
    GetChatImportFolder,
    SetChatImportFolder { path: String },
    GetChatImportSchedule { source: ChatSource },
    SaveChatImportSchedule { source: ChatSource, schedule: ChatImportSchedule },
    ListChatSessions { source: ChatSource, source_root: Option<String>, #[serde(default)] query: ChatListQuery },
    PreviewChatImport { source: ChatSource, source_root: String, paths: Vec<String>, include_tools: bool },
    ImportChatSessions { source: ChatSource, source_root: String, sessions: Vec<ChatSession>, include_tools: bool, destination: Option<String> },
    AddRoot {
        path: String,
    },
    AddRootWithOptions {
        path: String,
        options: FolderIndexOptions,
    },
    GetFolderIndexOptions {
        path: String,
    },
    SaveFolderIndexOptions {
        path: String,
        options: FolderIndexOptions,
        rebuild: bool,
    },
    RenameFile {
        path: String,
        name: String,
    },
    RenameFolder {
        path: String,
        name: String,
    },
    RemoveRoot {
        path: String,
    },
    TrashFolder {
        path: String,
    },
    TrashFile {
        path: String,
    },
    ClearFolder {
        path: String,
    },
    RemovedDirectories,
    RemoveIndexedFile {
        path: String,
    },
    RemovedFiles,
    RestoreRemovedFile {
        path: String,
    },
    RefreshRoot {
        path: String,
    },
    ReindexAll,
    RetryFailedIndexes,
    /// Reindex selected files only, healthy or not.
    ReindexFile {
        path: String,
    },
    /// Move selected siblings to another library folder without replacing files.
    MoveEntries {
        folder: String,
        paths: Vec<String>,
    },
    CopyEntries {
        root: String,
        paths: Vec<String>,
    },
    /// Copy external files and directories into a library folder and index the copies.
    ImportFiles {
        root: String,
        paths: Vec<String>,
    },
    GetIndexStatus,
    GetIndexHistory,
    GetIndexHistoryLog {
        id: i64,
    },
    SetConversionWorkers {
        workers: usize,
    },
    AuthorizeIndexHistoryFile {
        id: i64,
        path: String,
    },
    ClearIndexHistory,
    SetIndexPaused {
        paused: bool,
    },
    RemoveAllRoots,
    PutDraft {
        draft: Draft,
    },
    ListDrafts,
    DeleteDraft {
        path: String,
    },
    GetSettings,
    RuntimeSchema,
    /// Probe the saved answer model address through draft proxy settings.
    TestProxyConnection { proxy: types::ModelProxy },
    MineruSchema,
    TestMineru {
        config: crate::mineru::MineruConfig,
        key: String,
        #[serde(default)]
        model_proxy: Option<types::ModelProxy>,
    },
    ClearMineruKey { config: crate::mineru::MineruConfig },
    RegisterDoclingComponent {
        path: String,
    },
    SaveSettings {
        settings: Settings,
        answer_key: String,
        jev_key: String,
        #[serde(default)]
        mineru_key: String,
        mcp_credentials: Option<BTreeMap<String, McpCredentials>>,
    },
    ClearModelKey {
        kind: String,
    },
    TestModel {
        kind: String,
        config: ModelConfig,
        key: String,
        #[serde(default)]
        model_proxy: Option<types::ModelProxy>,
    },
    ListAnswerModels {
        config: ModelConfig,
        key: String,
        #[serde(default)]
        model_proxy: Option<types::ModelProxy>,
    },
    TestMcp {
        server: McpServer,
        credentials: Option<McpCredentials>,
    },
    ListConversations,
    ConversationPage {
        help: bool,
        offset: usize,
        limit: Option<usize>,
        query: Option<String>,
    },
    GetConversation { id: String },
    SetConversationsDeleted { ids: Vec<String>, deleted: bool },
    ClearConversations,
    ClearAllData,
    EditConversation {
        id: String,
        title: Option<String>,
        deleted: Option<bool>,
    },
    ReplaceMessages {
        id: String,
        messages: Vec<Message>,
    },
    RunQuery {
        query: Query,
    },
    FoldDocument { id: String, document: FoldDocument },
    SummarizeSearch {
        id: String,
        question: String,
        results: Vec<Candidate>,
    },
    SteerQuery { id: String, instruction: String },
    CancelQuery {
        id: String,
    },
    AlwaysAllowTool { id: String },
    ResolveToolApproval {
        id: String,
        allow: bool,
    },
    ExploreOverview {
        scope: String,
        query: String,
        visible: Vec<i64>,
    },
    ExploreGraph {
        scope: String,
        request_id: String,
    },
    ExploreNeighbors {
        scope: String,
        center_id: i64,
        snapshot: Option<String>,
        offset: usize,
        request_id: String,
    },
    ExploreEvidence {
        scope: String,
        snapshot: String,
        source: i64,
        target: i64,
    },
    AuthorizePath {
        path: String,
        #[serde(default)]
        reveal: bool,
    },
    LoadImage {
        path: String,
    },
    /// Save one answer of a conversation as a note with verifiable anchors.
    SaveNote {
        conversation_id: String,
        message_index: usize,
        /// Target directory or `.md` file; `None` uses the notes folder setting.
        target: Option<String>,
        /// File name to use inside the target directory; `None` derives one from the question.
        #[serde(default)]
        file_name: Option<String>,
        /// When the target file exists, overwrite only if its hash still matches.
        expected_hash: Option<String>,
        /// Remember the chosen directory as the default notes folder.
        remember: bool,
    },
    ExcerptTarget { path: String, create: bool },
    ListNotes {
        scope: Option<String>,
    },
    GetNote {
        path: String,
    },
    VerifyNotes {
        paths: Vec<String>,
    },
    Shutdown,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Output {
    ChatCatalog(ChatCatalog),
    ChatImportSchedule(ChatImportScheduleStatus),
    ChatPreview(ChatPreview),
    ChatImports(Vec<ChatImportItem>),
    Api(serde_json::Value),
    Docling(DoclingStatus),
    IndexStatus(IndexStatus),
    IndexHistory(Vec<IndexHistory>),
    IndexHistoryLog(IndexHistoryLog),
    FolderIndexOptions(FolderIndexOptions),
    Unit,
    Info(ServiceInfo),
    Snapshot(Snapshot),
    Cli(Response),
    Access(Access),
    Roots(Vec<Root>),
    Entries(Vec<Entry>),
    EntrySearch(EntrySearch),
    QuickSearch(QuickSearchPage),
    Files(Vec<FileInfo>),
    Document(Document),
    Strings(Vec<String>),
    Text(String),
    Drafts(Vec<Draft>),
    Settings(Settings),
    McpTools(Vec<McpToolInfo>),
    Conversations(Vec<Conversation>),
    ConversationPage(Vec<ConversationSummary>),
    Conversation(Conversation),
    Query(QueryOutput),
    SearchSummary(SearchSummary),
    DocumentFold(FoldResult),
    Overview(ExploreOverview),
    Graph(ExploreGraph),
    Neighbors(ExploreNeighbors),
    Evidence(ExploreEvidence),
    Note(crate::types::NoteDetail),
    Notes(Vec<crate::types::NoteSummary>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoclingProfile {
    Documents,
    Media,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DoclingProfileStatus {
    pub id: DoclingProfile,
    pub installed: bool,
    pub extensions: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DoclingStatus {
    pub installed: bool,
    pub running: bool,
    pub stage: String,
    pub message: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    #[serde(default)]
    pub percent: Option<f64>,
    pub error: Option<String>,
    /// Packages finished and known in the current step (pipe-mode uv output).
    #[serde(default)]
    pub packages_done: u32,
    #[serde(default)]
    pub packages_total: u32,
    pub formats: Vec<(String, Vec<String>)>,
    /// Converted in process; never needs a component.
    #[serde(default)]
    pub builtin_formats: Vec<(String, Vec<String>)>,
    #[serde(default)]
    pub profiles: Vec<DoclingProfileStatus>,
    #[serde(default)]
    pub requested_profiles: Vec<DoclingProfile>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "frame", rename_all = "snake_case")]
pub enum Frame {
    Hello {
        protocol_version: u32,
        token: String,
    },
    Welcome {
        info: ServiceInfo,
    },
    Request {
        id: String,
        operation: Operation,
    },
    Cancel {
        id: String,
    },
    Response {
        id: String,
        result: Result<Output, String>,
    },
    Event {
        envelope: EventEnvelope,
    },
}

#[cfg(test)]
mod docling_profile_tests {
    use super::*;

    #[test]
    fn profile_status_preserves_readiness_without_breaking_legacy_payloads() {
        let old = serde_json::json!({"installed":true,"running":false,"stage":"done","message":"","downloaded":0,"total":null,"error":null,"formats":[["PDF",["pdf"]]]});
        let legacy: DoclingStatus = serde_json::from_value(old.clone()).unwrap();
        assert!(legacy.installed);
        let mut next = old;
        next["profiles"] = serde_json::json!([
            {"id":"documents","installed":true,"extensions":["pdf"]},
            {"id":"media","installed":false,"extensions":["mp3","mp4"]}
        ]);
        next["requested_profiles"] = serde_json::json!(["media"]);
        let status: DoclingStatus = serde_json::from_value(next.clone()).unwrap();
        let encoded = serde_json::to_value(status).unwrap();
        assert_eq!(encoded["profiles"], next["profiles"]);
        assert_eq!(encoded["requested_profiles"], next["requested_profiles"]);
    }

    #[test]
    fn explicit_profile_install_is_additive_to_the_legacy_document_operation() {
        let old: Operation =
            serde_json::from_value(serde_json::json!({"operation":"install_docling"})).unwrap();
        assert_eq!(
            serde_json::to_value(old).unwrap(),
            serde_json::json!({"operation":"install_docling"})
        );
        let request = serde_json::json!({"operation":"install_docling_profiles","args":{"profiles":["media"]}});
        let operation = serde_json::from_value::<Operation>(request.clone());
        assert!(
            operation.is_ok(),
            "explicit media installation must have its own operation"
        );
        assert_eq!(serde_json::to_value(operation.unwrap()).unwrap(), request);
    }
}
