use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Reference {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub venue: String,
    #[serde(default)]
    pub doi: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub title_translated: Option<String>,
    #[serde(default)]
    pub summary_translated: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub collections: Vec<String>,
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default)]
    pub volume: String,
    #[serde(default)]
    pub issue: String,
    #[serde(default)]
    pub pages: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub isbn: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub extra: String,
    #[serde(default)]
    pub deleted_at: Option<i64>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Collection {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub sort: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ItemNote {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub item_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Annotation {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub item_id: String,
    #[serde(default)]
    pub page: i64,
    #[serde(default)]
    pub rect: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Attachment {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub item_id: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SavedSearch {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub collection: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Relation {
    #[serde(default)]
    pub item_id: String,
    #[serde(default)]
    pub related_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct TagInfo {
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub auto: bool,
    #[serde(default)]
    pub count: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AutoTagRule {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub pattern: String,
    #[serde(default)]
    pub tag: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Feed {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub last_fetch: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct GroupLibrary {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub share_code: String,
    #[serde(default)]
    pub read_only: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SyncConfig {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub last_sync: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SearchQuery {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub year_from: Option<i32>,
    #[serde(default)]
    pub year_to: Option<i32>,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub collection: String,
    #[serde(default)]
    pub doi: String,
    #[serde(default)]
    pub has_attachment: bool,
    #[serde(default)]
    pub include_trash: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ReaderPage {
    #[serde(default)]
    pub page: usize,
    #[serde(default)]
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    List,
    Save { reference: Reference },
    Delete { id: String },
    ImportBibtex { text: String },
    ImportRis { text: String },
    ImportCsl { text: String },
    Capture {
        input: String,
        #[serde(default)]
        translate: bool,
    },
    Translate {
        id: String,
        #[serde(default)]
        lang: Option<String>,
    },
    Collections,
    CreateCollection {
        name: String,
        #[serde(default)]
        parent: Option<String>,
    },
    RenameCollection {
        id: String,
        name: String,
    },
    DeleteCollection {
        id: String,
    },
    ReorderCollection {
        id: String,
        sort: i64,
    },
    ItemNotes {
        item_id: String,
    },
    AttachItemNote {
        item_id: String,
        title: String,
        content: String,
    },
    DetachItemNote {
        id: String,
    },
    Annotations {
        item_id: String,
    },
    AddAnnotation {
        annotation: Annotation,
    },
    DeleteAnnotation {
        id: String,
    },
    RenderCsl {
        ids: Vec<String>,
        #[serde(default)]
        style: Option<String>,
    },
    Export {
        format: String,
        ids: Vec<String>,
    },
    Connector {
        title: String,
        url: String,
        #[serde(default)]
        authors: Vec<String>,
        #[serde(default)]
        summary: String,
        #[serde(default)]
        doi: String,
    },
    Trash,
    RestoreReference { id: String },
    PurgeReference { id: String },
    EmptyTrash,
    UndoDelete,
    BatchDelete { ids: Vec<String> },
    BatchRestore { ids: Vec<String> },
    BatchPurge { ids: Vec<String> },
    BatchAddToCollection { ids: Vec<String>, collection: String },
    BatchRemoveFromCollection { ids: Vec<String>, collection: String },
    BatchTag { ids: Vec<String>, tags: Vec<String> },
    BatchMoveCollection { ids: Vec<String>, from: String, to: String },
    MergeReferences { ids: Vec<String> },
    DuplicateGroups,
    SearchReferences { query: SearchQuery },
    Attachments { item_id: String },
    AddAttachment { attachment: Attachment },
    DeleteAttachment { id: String },
    DedupeAttachments { #[serde(default)] item_id: Option<String> },
    Relations { item_id: String },
    AddRelation { item_id: String, related_id: String },
    RemoveRelation { item_id: String, related_id: String },
    SavedSearches,
    SaveSearch { name: String, query: String, #[serde(default)] sort: Option<String>, #[serde(default)] collection: Option<String>, #[serde(default)] tag: Option<String> },
    DeleteSavedSearch { id: String },
    TagsInfo,
    SetTagColor { tag: String, color: String },
    AutoTagRules,
    AddAutoTagRule { pattern: String, tag: String },
    DeleteAutoTagRule { id: String },
    ApplyAutoTags,
    CslStyles,
    ImportCslStyle { name: String, base: String },
    ImportBiblatex { text: String },
    ImportZotero { text: String },
    ImportEndnote { text: String },
    ReaderPages { id: String },
    Feeds,
    AddFeed { url: String },
    DeleteFeed { id: String },
    FetchFeed { id: String },
    GroupLibraries,
    CreateGroupLibrary { name: String },
    DeleteGroupLibrary { id: String },
    GroupSnapshot { id: String },
    GroupImport { id: String, snapshot: String },
    SyncConfig,
    SaveSyncConfig { config: SyncConfig },
    SyncSnapshot,
    SyncMerge { snapshot: String },
    SyncPush,
    SyncPull,
}
