//! Settings for the hosted MinerU services and the locally installed CLI.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MineruProvider {
    #[default]
    #[serde(rename = "302", alias = "302_opensource")]
    Ai302,
    #[serde(rename = "official")]
    Official,
    /// A MinerU command line installed on this machine. It parses locally and
    /// needs neither an API key nor a network connection.
    #[serde(rename = "local")]
    Local,
}
impl MineruProvider {
    pub fn credential_kind(self) -> &'static str {
        match self {
            Self::Ai302 => "mineru:302",
            Self::Official => "mineru:official",
            Self::Local => "mineru:local",
        }
    }
    pub fn base_url(self) -> &'static str {
        match self {
            Self::Ai302 => "https://api.302ai.cn",
            Self::Official => "https://mineru.net/api/v4",
            Self::Local => "",
        }
    }
    pub fn upload_limit_bytes(self) -> u64 {
        match self {
            Self::Ai302 => 50 * 1024 * 1024,
            Self::Official => 200 * 1024 * 1024,
            Self::Local => u64::MAX,
        }
    }
    pub fn hosted(self) -> bool {
        !matches!(self, Self::Local)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MineruModel {
    #[default]
    Vlm,
    Pipeline,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MineruConfig {
    pub enabled: bool,
    pub provider: MineruProvider,
    pub base_url: String,
    pub has_key: bool,
    pub request_timeout_secs: u64,
    pub task_timeout_secs: u64,
    pub poll_interval_secs: u64,
    pub concurrency: usize,
    pub model_version: MineruModel,
    pub version: String,
    pub parse_method: String,
    pub ocr: bool,
    pub table: bool,
    pub formula: bool,
    /// Command used by the local provider: an absolute path, or a name looked
    /// up on PATH. MinerU 4 ships `mineru-kit`, whose `parse` subcommand writes
    /// Markdown and figures without starting the document-library service.
    pub local_command: String,
    /// Local parse tier: `flash`, `basic`, `standard` or `advanced`.
    pub local_tier: String,
    /// Which command line generation to drive: `auto` (detect from the reported
    /// version), `v4` (`mineru-kit parse`) or `legacy` (MinerU 2/3 `-p/-o`).
    pub local_flavor: String,
}
impl Default for MineruConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: MineruProvider::Ai302,
            base_url: String::new(),
            has_key: false,
            request_timeout_secs: 60,
            task_timeout_secs: 1800,
            poll_interval_secs: 2,
            concurrency: 2,
            model_version: MineruModel::Vlm,
            version: "2.5".into(),
            parse_method: "auto".into(),
            ocr: true,
            table: true,
            formula: true,
            local_command: "mineru-kit".into(),
            local_tier: "standard".into(),
            local_flavor: "auto".into(),
        }
    }
}
impl MineruConfig {
    pub fn base_url(&self) -> &str {
        let base = self.base_url.trim();
        if base.is_empty() { self.provider.base_url() } else { base.trim_end_matches('/') }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !["auto", "txt", "ocr"].contains(&self.parse_method.as_str()) {
            return Err("MinerU 解析方式无效".into());
        }
        if self.provider.hosted() && !["2.0", "2.5"].contains(&self.version.as_str()) {
            return Err("MinerU 版本或解析方式无效".into());
        }
        if self.provider == MineruProvider::Local {
            if self.local_command.trim().is_empty() {
                return Err("请填写本地 MinerU 命令".into());
            }
            if !["flash", "basic", "standard", "advanced"].contains(&self.local_tier.as_str()) {
                return Err("本地 MinerU 解析档位无效".into());
            }
            if !["auto", "v4", "legacy"].contains(&self.local_flavor.as_str()) {
                return Err("本地 MinerU 命令代际无效".into());
            }
        }
        if !(5..=3600).contains(&self.request_timeout_secs) {
            return Err("MinerU 请求超时应为 5–3600 秒".into());
        }
        if !(10..=86400).contains(&self.task_timeout_secs) {
            return Err("MinerU 任务超时应为 10–86400 秒".into());
        }
        if !(1..=60).contains(&self.poll_interval_secs) {
            return Err("MinerU 查询间隔应为 1–60 秒".into());
        }
        if !(1..=16).contains(&self.concurrency) {
            return Err("MinerU 并行数应为 1–16".into());
        }
        Ok(())
    }
    /// Settings which change the document content, not transport scheduling.
    pub fn content_identity(&self) -> String {
        if self.provider == MineruProvider::Local {
            // The command path is part of the identity: switching installations
            // can change the produced content even at the same tier.
            return format!(
                "mineru-local-v2:{}:{}:{}:{}",
                self.local_command.trim(),
                self.local_flavor,
                self.local_tier,
                self.parse_method
            );
        }
        let identity = format!(
            "mineru-v2:{}:{:?}:{}:{}:{}:{}:{}",
            match self.provider {MineruProvider::Ai302=>"Ai302OpenSource",MineruProvider::Official=>"Official",MineruProvider::Local=>"Local"}, self.model_version, self.ocr, self.table, self.formula, self.version, self.parse_method
        );
        if self.base_url() == self.provider.base_url() { identity }
        else { format!("{identity}:base-url:{}", self.base_url()) }
    }
}

#[cfg(test)]
mod endpoint_tests {
    use super::*;
    #[test]
    fn hosted_endpoints_match_provider_configuration() {
        for name in ["302","302_opensource"] {let config:MineruConfig=serde_json::from_value(serde_json::json!({"provider":name})).unwrap();assert_eq!(config.provider,MineruProvider::Ai302);assert_eq!(serde_json::to_value(&config).unwrap()["provider"],"302");}
        let mut config=MineruConfig::default();assert_eq!(config.provider,MineruProvider::Ai302);assert_eq!(config.version,"2.5");assert_eq!(config.parse_method,"auto");
        config.version="invalid".into();assert!(config.validate().is_err());
        assert_eq!(MineruProvider::Ai302.base_url(), "https://api.302ai.cn");
        assert_eq!(MineruProvider::Official.base_url(), "https://mineru.net/api/v4");
    }
    #[test]
    fn local_provider_needs_no_key_and_keeps_its_own_identity() {
        let config:MineruConfig=serde_json::from_value(serde_json::json!({"provider":"local"})).unwrap();
        assert_eq!(config.provider,MineruProvider::Local);
        assert!(!config.provider.hosted());
        assert_eq!(serde_json::to_value(&config).unwrap()["provider"],"local");
        assert_eq!(config.local_command,"mineru-kit");
        assert_eq!(config.local_tier,"standard");
        assert!(config.validate().is_ok());
        assert_eq!(config.content_identity(),"mineru-local-v2:mineru-kit:auto:standard:auto");
        // Hosted-only fields must not change a local identity.
        let mut other=config.clone();other.version="2.0".into();other.model_version=MineruModel::Pipeline;
        assert_eq!(config.content_identity(),other.content_identity());
    }
}
