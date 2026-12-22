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
}
