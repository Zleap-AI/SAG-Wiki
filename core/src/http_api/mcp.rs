use super::{
    access::KeyScope, folders, run_search, search_with_store, ApiError, HttpResponse, SearchRequest,
};
use crate::{model_http::ModelHttp, protocol::*, sag_mcp::SagTools, service::Service, store::Store};
use hyper::{body::Incoming, Request, StatusCode};
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, Implementation, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::{RequestContext, RoleServer},
    transport::streamable_http_server::{
        session::never::NeverSessionManager, StreamableHttpServerConfig, StreamableHttpService,
    },
    ErrorData, ServerHandler, ServiceExt,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
struct ApiTools {
    service: Arc<Service>,
    access: KeyScope,
    cancel: CancellationToken,
    started: Instant,
    id: String,
}

#[derive(Clone)]
struct StdioTools {
    store: Arc<Store>,
    http: Arc<ModelHttp>,
    data_dir: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FolderArgs {
    path: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MatchArgs {
    pattern: String,
    #[serde(default = "default_match_mode")]
    mode: String,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    ignore_case: bool,
    #[serde(default)]
    word_regexp: bool,
    #[serde(default)]
    line_regexp: bool,
    #[serde(default)]
    context_lines: usize,
    #[serde(default = "default_match_limit")]
    limit: usize,
}

fn default_match_mode() -> String {
    "fixed".into()
}
fn default_match_limit() -> usize {
    50
}

fn tools() -> [Tool; 3] {
    [
        Tool::new(
            "search",
            "Search indexed documents allowed by this API key and return original passages. Deep search uses the configured decision model; fast search uses the local index.",
            json!({
                "type":"object", "required":["query"], "additionalProperties":false,
                "properties":{
                    "query":{"type":"string","minLength":1,"maxLength":2000},
                    "mode":{"type":"string","enum":["deep","fast"],"default":"deep"},
                    "paths":{"type":"array","items":{"type":"string"},"description":"Absolute server directory paths within this key’s allowed folders. Omit or pass [] to search all folders allowed by this key."},
                    "exclude":{"type":"array","items":{"type":"string"},"description":"Glob exclusions relative to each selected directory, e.g. [\".git/**\",\"archive/\",\"*.zip\"]. Applied before retrieval and decision scoring; does not modify the index."},
                    "limit":{"type":"integer","minimum":1,"maximum":100,"default":10}
                }
            })
            .as_object()
            .unwrap()
            .clone(),
        ),
        Tool::new(
            "folders",
            "List this API key’s allowed folders, or immediate subfolders within an allowed directory.",
            json!({
                "type":"object", "additionalProperties":false,
                "properties":{"path":{"type":"string","description":"Absolute directory path on the server. Omit to list roots."}}
            })
            .as_object()
            .unwrap()
            .clone(),
        ),
        Tool::new(
            "match",
            "Search allowed files directly by fixed string or regular expression (grep-like) without calling a model.",
            json!({
                "type":"object", "required":["pattern"], "additionalProperties":false,
                "properties":{
                    "pattern":{"type":"string","minLength":1,"maxLength":2000,"description":"Literal substring or regular expression to match per line."},
                    "mode":{"type":"string","enum":["fixed","regex"],"default":"fixed"},
                    "paths":{"type":"array","items":{"type":"string"},"description":"Absolute directory paths within allowed folders. Omit or pass [] to search all allowed folders."},
                    "include":{"type":"array","items":{"type":"string"},"description":"Filename globs to include, e.g. [\"*.rs\",\"*.sv\"]."},
                    "exclude":{"type":"array","items":{"type":"string"},"description":"Relative path globs to exclude, e.g. [\"target/**\",\"*.log\"]."},
                    "ignore_case":{"type":"boolean","default":false},
                    "word_regexp":{"type":"boolean","default":false},
                    "line_regexp":{"type":"boolean","default":false},
                    "context_lines":{"type":"integer","minimum":0,"maximum":20,"default":0},
                    "limit":{"type":"integer","minimum":1,"maximum":1000,"default":50}
                }
            })
            .as_object()
            .unwrap()
            .clone(),
        ),
    ]
    .map(|mut tool| {
        let mut annotations = ToolAnnotations::default();
        annotations.read_only_hint = Some(true);
        tool.annotations = Some(annotations);
        tool
    })
}

async fn run_match_tool(
    store: Arc<Store>,
    http: Arc<ModelHttp>,
    data_dir: PathBuf,
    input: MatchArgs,
    access: KeyScope,
    cancel: CancellationToken,
    started: Instant,
) -> std::result::Result<Value, ApiError> {
    if input.pattern.is_empty()
        || input.pattern.chars().count() > 2000
        || !(1..=1000).contains(&input.limit)
        || input.context_lines > 20
        || !matches!(input.mode.as_str(), "fixed" | "regex")
    {
        return Err(ApiError::bad(
            "pattern 需为 1–2000 字符，mode 为 fixed 或 regex，context_lines 范围 0–20，limit 范围 1–1000",
        ));
    }
    let mode = if input.mode == "regex" {
        MatchMode::Regex
    } else {
        MatchMode::Fixed
    };
    let mut filters = Vec::with_capacity(input.include.len() + input.exclude.len());
    for pattern in input.include {
        filters.push(MatchFilter {
            include: true,
            pattern,
        });
    }
    for pattern in input.exclude {
        filters.push(MatchFilter {
            include: false,
            pattern,
        });
    }
    let paths = input.paths;
    let scope_store = store.clone();
    let scope_access = access.clone();
    let resolved = tokio::task::spawn_blocking(move || scope_access.resolve(&scope_store, &paths))
        .await
        .map_err(ApiError::internal)??;
    if resolved.is_empty() {
        return Ok(json!({
            "mode": input.mode,
            "elapsed_ms": started.elapsed().as_millis() as u64,
            "matched": false,
            "truncated": false,
            "results": [],
        }));
    }
    let bases: Vec<PathBuf> = resolved.iter().map(PathBuf::from).collect();
    let settings = store.settings().map_err(ApiError::internal)?;
    let tools = SagTools {
        store: store.clone(),
        http,
        data_dir,
        settings,
        scope: resolved,
        references: vec![],
        enabled: vec![],
        cancel: cancel.clone(),
        progress: Arc::new(|_, _| {}),
    };
    let request = MatchRequest {
        paths: bases.clone(),
        patterns: vec![input.pattern],
        mode,
        max_results: Some(input.limit),
        content: true,
        timeout: 30,
        options: MatchOptions {
            ignore_case: input.ignore_case,
            word_regexp: input.word_regexp,
            line_regexp: input.line_regexp,
            invert_match: false,
            before_context: input.context_lines,
            after_context: input.context_lines,
            output: MatchOutputMode::Lines,
            filters,
        },
    };
    let output = tokio::time::timeout(
        Duration::from_secs(30),
        tokio::task::spawn_blocking(move || crate::cli_match::run(tools, bases, request)),
    )
    .await
    .map_err(|_| {
        cancel.cancel();
        ApiError::new(StatusCode::GATEWAY_TIMEOUT, "search_timeout", "本地匹配超时")
    })?
    .map_err(ApiError::internal)?
    .map_err(ApiError::bad)?;
    Ok(json!({
        "mode": input.mode,
        "elapsed_ms": started.elapsed().as_millis() as u64,
        "matched": output.matched,
        "truncated": output.truncated,
        "results": output.results,
    }))
}

impl ServerHandler for ApiTools {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::default();
        info.capabilities = ServerCapabilities::builder().enable_tools().build();
        info.server_info = Implementation::new("sag-wiki", sag_protocol::BUILD_VERSION);
        info
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        tools().into_iter().find(|tool| tool.name == name)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult {
            tools: tools().into(),
            ..Default::default()
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let args = Value::Object(request.arguments.unwrap_or_default());
        let result = match request.name.as_ref() {
            "search" => {
                let input = serde_json::from_value::<SearchRequest>(args)
                    .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;
                run_search(
                    self.service.clone(),
                    input,
                    self.access.clone(),
                    self.cancel.clone(),
                    self.started,
                    self.id.clone(),
                )
                .await
            }
            "folders" => {
                let input = serde_json::from_value::<FolderArgs>(args)
                    .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;
                let store = self.service.store.clone();
                let access = self.access.clone();
                tokio::task::spawn_blocking(move || folders(&store, input.path.as_deref(), &access))
                    .await
                    .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
            }
            "match" => {
                let input = serde_json::from_value::<MatchArgs>(args)
                    .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;
                run_match_tool(
                    self.service.store.clone(),
                    self.service.model_http(),
                    self.service.data_dir.clone(),
                    input,
                    self.access.clone(),
                    self.cancel.clone(),
                    self.started,
                )
                .await
            }
            _ => return Err(ErrorData::invalid_params("Unknown tool", None)),
        };
        Ok(match result {
            Ok(value) => CallToolResult::structured(value),
            Err(e) => CallToolResult::structured_error(json!({"code":e.code,"message":e.message})),
        }
        .into())
    }
}

impl ServerHandler for StdioTools {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::default();
        info.capabilities = ServerCapabilities::builder().enable_tools().build();
        info.server_info = Implementation::new("sag-wiki", sag_protocol::BUILD_VERSION);
        info
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        tools().into_iter().find(|tool| tool.name == name)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult {
            tools: tools().into(),
            ..Default::default()
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let started = Instant::now();
        let cancel = CancellationToken::new();
        let id = uuid::Uuid::new_v4().to_string();
        let args = Value::Object(request.arguments.unwrap_or_default());
        let result = match request.name.as_ref() {
            "search" => {
                let input = serde_json::from_value::<SearchRequest>(args)
                    .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;
                search_with_store(
                    self.store.clone(),
                    self.http.clone(),
                    self.data_dir.clone(),
                    input,
                    KeyScope::All,
                    cancel,
                    started,
                    id,
                )
                .await
            }
            "folders" => {
                let input = serde_json::from_value::<FolderArgs>(args)
                    .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;
                let store = self.store.clone();
                tokio::task::spawn_blocking(move || {
                    folders(&store, input.path.as_deref(), &KeyScope::All)
                })
                .await
                .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
            }
            "match" => {
                let input = serde_json::from_value::<MatchArgs>(args)
                    .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;
                run_match_tool(
                    self.store.clone(),
                    self.http.clone(),
                    self.data_dir.clone(),
                    input,
                    KeyScope::All,
                    cancel,
                    started,
                )
                .await
            }
            _ => return Err(ErrorData::invalid_params("Unknown tool", None)),
        };
        Ok(match result {
            Ok(value) => CallToolResult::structured(value),
            Err(e) => CallToolResult::structured_error(json!({"code":e.code,"message":e.message})),
        }
        .into())
    }
}

/// Serve SAG Wiki MCP tools (`search`, `folders`, `match`) over stdio without
/// acquiring the background daemon lock, so it can coexist with Desktop/CLI.
pub async fn serve_stdio(data_dir: PathBuf) -> anyhow::Result<()> {
    let store = Arc::new(Store::open(&data_dir.join("sag.sqlite"))?);
    let handler = StdioTools {
        store,
        http: Arc::new(ModelHttp::default()),
        data_dir,
    };
    let running = handler.serve(rmcp::transport::io::stdio()).await?;
    let _ = running.waiting().await?;
    Ok(())
}

pub(super) async fn handle(
    request: Request<Incoming>,
    service: Arc<Service>,
    access: KeyScope,
    cancel: CancellationToken,
    started: Instant,
    id: &str,
    local: SocketAddr,
) -> Result<HttpResponse, ApiError> {
    let mut hosts = vec![local.to_string()];
    if local.ip().is_loopback() {
        hosts.push(format!("localhost:{}", local.port()));
    }
    let handler = ApiTools {
        service,
        access,
        cancel: cancel.clone(),
        started,
        id: id.into(),
    };
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_cancellation_token(cancel)
        .with_allowed_hosts(hosts)
        .enforce_origin_validation()
        .with_max_request_body_bytes(sag_protocol::MAX_REQUEST as usize);
    let transport = StreamableHttpService::new(
        move || Ok(handler.clone()),
        Arc::new(NeverSessionManager::default()),
        config,
    );
    let mut response =
        tokio::time::timeout_at(started + Duration::from_secs(65), transport.handle(request))
            .await
            .map_err(|_| {
                ApiError::new(
                    StatusCode::REQUEST_TIMEOUT,
                    "request_timeout",
                    "MCP 请求超时",
                )
            })?;
    response.headers_mut().insert(
        hyper::header::CACHE_CONTROL,
        hyper::header::HeaderValue::from_static("no-store"),
    );
    Ok(response)
}
