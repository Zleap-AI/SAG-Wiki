use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Range {
    Changes,
    Week,
    All,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    pub id: String,
    pub name: String,
    pub prompt: String,
    /// Empty follows the current default answer model.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    pub sources: Vec<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub tools: std::collections::BTreeMap<String, Vec<String>>,
    pub output: String,
    pub range: Range,
    /// Older tasks infer daily or weekly from day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency: Option<Frequency>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<u8>,
    /// 0 for hourly/daily, 1..=7 (Mon..Sun) for weekly, otherwise day of month.
    pub day: u8,
    pub time: String,
    pub enabled: bool,
    pub template: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    List,
    ConfirmDraft { id: String, task: Task },
    ReviseDraft { id: String, draft: Task, instruction: String },
    History {
        id: String,
    },
    Estimate {
        task: Task,
    },
    Preview {
        task: Task,
        #[serde(default)]
        preview_id: Option<String>,
    },
    Progress {
        id: String,
    },
    SaveTemplate {
        id: String,
        name: String,
        prompt: String,
    },
    RemoveResult {
        path: String,
        task: String,
        created: i64,
    },
    RemoveTemplate {
        id: String,
    },
    Save {
        task: Task,
    },
    Enable {
        id: String,
        enabled: bool,
    },
    Remove {
        id: String,
    },
    Run {
        id: String,
    },
    CreateFolder {
        parent: String,
        name: String,
    },
}
