use crate::{sag_mcp::SagTools, types::{McpCredentials, McpServer, McpToolInfo, ModelProxy}};
use anyhow::{bail, Context, Result};
use rmcp::{
    model::CallToolRequestParams,
    service::RunningService,
    transport::{
        streamable_http_client::StreamableHttpClientTransportConfig, StreamableHttpClientTransport,
        TokioChildProcess,
    },
    RoleClient, RoleServer, ServiceExt,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::Duration,
};
use tokio_util::sync::CancellationToken;

type Client = RunningService<RoleClient, ()>;
#[derive(Clone)]
pub struct ExternalTool {
    pub server_name: String,
    pub name: String,
    pub confirmation: Option<Arc<McpServer>>,
    pub builtin: bool,
    pub parallel: bool,
    pub(crate) client_index: Option<usize>,
}
pub struct McpSession {
    clients: Vec<Client>,
    server_ids: Vec<String>,
    pub definitions: Vec<Value>,
    routes: HashMap<String, ExternalTool>,
    timeout: u64,
    builtin: Option<RunningService<RoleServer, SagTools>>,
    pub(crate) tasks: Option<crate::scheduled::agent::Tasks>,
    pub(crate) local: Option<crate::local_tools::Workspace>,
    pub(crate) skills: crate::skills::Catalog,
}
pub fn validate(server: &McpServer) -> Result<()> {
    if server.id.is_empty() || server.name.trim().is_empty() {
        bail!("请填写 MCP 服务名称")
    }
    match server.transport.as_str() {
        "http" => {
            let url = reqwest::Url::parse(&server.url).context("MCP 地址无效")?;
            if !matches!(url.scheme(), "http" | "https") {
                bail!("MCP 地址必须使用 HTTP 或 HTTPS")
            }
        }
        "stdio" => {
            if server.command.trim().is_empty() {
                bail!("请填写 MCP 启动命令")
            }
        }
        _ => bail!("不支持的 MCP 连接方式"),
    }
    Ok(())
}
async fn connect(
    server: &McpServer,
    secrets: &McpCredentials,
    http: &reqwest::Client,
    proxy: &ModelProxy,
    timeout: u64,
    cancel: &CancellationToken,
) -> Result<Client> {
    validate(server)?;
    let future = async {
        if server.transport == "stdio" {
            let mut command = tokio::process::Command::new(&server.command);
            command.args(&server.args);
            // A child server only learns the proxy from its environment. A server whose own
            // variables name a proxy keeps them untouched, including a direct-mode NO_PROXY.
            let proxy_var = |name: &str| matches!(name.to_ascii_uppercase().as_str(), "HTTP_PROXY" | "HTTPS_PROXY" | "ALL_PROXY" | "NO_PROXY");
            if !secrets.env.keys().any(|name| proxy_var(name)) {
                sag_client::network_proxy::configure_child_proxy_env(command.as_std_mut(), proxy)
                    .context("无法为 MCP 服务应用代理设置")?;
            }
            command.envs(&secrets.env);
            Ok(().serve(TokioChildProcess::new(command)?).await?)
        } else {
            let mut config = StreamableHttpClientTransportConfig::with_uri(server.url.clone());
            for (name, value) in &secrets.headers {
                config.custom_headers.insert(
                    name.parse().context("MCP 请求头名称无效")?,
                    value.parse().context("MCP 请求头值无效")?,
                );
            }
            Ok(()
                .serve(StreamableHttpClientTransport::with_client(
                    http.clone(),
                    config,
                ))
                .await?)
        }
    };
    tokio::select! {
        _=cancel.cancelled()=>bail!("已停止"),
        result=tokio::time::timeout(Duration::from_secs(timeout),future)=>result.context("MCP 连接超时")?,
    }
}
impl McpSession {
    #[cfg(test)]
    pub async fn open(
        servers: Vec<(McpServer, McpCredentials)>,
        http: &reqwest::Client,
        timeout: u64,
        cancel: &CancellationToken,
        selections: &BTreeMap<String, Vec<String>>,
    ) -> Result<Self> {
        let direct = ModelProxy { mode: crate::types::ProxyMode::None, ..Default::default() };
        Self::open_with_proxy(servers, http, &direct, timeout, cancel, selections).await
    }
    pub async fn open_with_proxy(
        servers: Vec<(McpServer, McpCredentials)>,
        http: &reqwest::Client,
        proxy: &ModelProxy,
        timeout: u64,
        cancel: &CancellationToken,
        selections: &BTreeMap<String, Vec<String>>,
    ) -> Result<Self> {
        let mut session = Self {
            clients: vec![],
            server_ids: vec![],
            definitions: vec![],
            routes: HashMap::new(),
            timeout,
            builtin: None,
            tasks: None,
            local: None,
            skills: Default::default(),
        };
        for (server, secrets) in servers {
            let allowed = selections.get(&server.id);
            if allowed.is_some_and(Vec::is_empty) {
                continue;
            }
            let client = connect(&server, &secrets, http, proxy, timeout, cancel)
                .await
                .with_context(|| format!("无法连接 MCP 服务 {}", server.name))?;
            let tools = tokio::select! {
                _=cancel.cancelled()=>bail!("已停止"),
                result=tokio::time::timeout(Duration::from_secs(timeout),client.list_all_tools())=>result.context("获取 MCP 工具列表超时")??,
            };
            let client_index = session.clients.len();
            let server = Arc::new(server);
            for (index, tool) in tools.into_iter().enumerate() {
                if allowed.is_some_and(|names| !names.iter().any(|name| name == tool.name.as_ref()))
                {
                    continue;
                }
                let name = format!("mcp_{client_index}_{index}");
                session.definitions.push(json!({"type":"function","function":{"name":name,"description":format!("{} / {}: {}",server.name,tool.name,tool.description.as_deref().unwrap_or("")),"parameters":tool.input_schema}}));
                session.routes.insert(
                    name,
                    ExternalTool {
                        server_name: server.name.clone(),
                        name: tool.name.to_string(),
                        confirmation: server.require_confirmation.then(|| server.clone()),
                        builtin: false,
                        parallel: !server.require_confirmation && tool.annotations.as_ref().is_some_and(|a|
                            a.read_only_hint == Some(true) && a.destructive_hint != Some(true)),
                        client_index: Some(client_index),
                    },
                );
            }
            session.server_ids.push(server.id.clone());
            session.clients.push(client);
        }
        Ok(session)
    }
    pub async fn attach_sag(&mut self, tools: SagTools) -> Result<()> {
        let (server_io, client_io) = tokio::io::duplex(65536);
        let (server, client) = tokio::join!(tools.serve(server_io), ().serve(client_io));
        self.builtin = Some(server.context("无法启动内置 SAG MCP")?);
        let client = client.context("无法连接内置 SAG MCP")?;
        let client_index = self.clients.len();
        for tool in client.list_all_tools().await? {
            let name = format!("sag2_{}", tool.name);
            let description = tool.description.as_deref().unwrap_or_default()
                .replace("SAG 是只读的本地文件工具组，", "SAG 检索工具只读，");
            self.definitions.push(json!({"type":"function","function":{"name":name,"description":description,"parameters":tool.input_schema}}));
            self.routes.insert(name, ExternalTool { server_name:"SAG".into(), name:tool.name.into(), confirmation:None, builtin:true, parallel:true, client_index: Some(client_index) });
        }
        self.clients.push(client);
        Ok(())
    }
    pub(crate) fn attach_desktop(&mut self, workspace: crate::local_tools::Workspace, profile: &crate::types::ModelProfile, custom: Vec<crate::types::CustomSkill>) {
        self.skills = crate::skills::Catalog { writing: profile.markdown_writing_enabled, custom };
        let names = self.skills.names();
        if !names.is_empty() {
            self.definitions.push(json!({"type":"function","function":{"name":"load_skill",
                "description":"按需加载已启用的技能。读取该技能的参考资料时，另传已列出的相对路径 reference。",
                "parameters":{"type":"object","properties":{"name":{"type":"string","enum":names},
                    "reference":{"type":"string","description":"可选，例如 references/guide.md。省略时读取技能正文。"}},
                    "required":["name"],"additionalProperties":false}}}));
            self.routes.insert("load_skill".into(), ExternalTool {
                server_name:"SAG Wiki".into(), name:"load_skill".into(), confirmation:None, builtin:false, parallel:false, client_index:None,
            });
        }
        if !profile.sag2_enabled { return; }
        let selected = profile.mcp_tools.get(crate::local_tools::ID);
        let catalog: Vec<rmcp::model::Tool> = serde_json::from_str(include_str!("../../src/lib/local-tools.json")).unwrap();
        for tool in catalog {
            let name = tool.name.to_string();
            if name == "tasks" && self.tasks.is_none() { continue; }
            if !selected.map_or(name != "bash", |names| names.contains(&name)) { continue; }
            let mut parameters = json!(tool.input_schema);
            if name == "tasks" {
                let mut available = BTreeMap::<&str, Vec<&str>>::new();
                if selected.is_none_or(|names| names.iter().any(|n| n == "fetch")) {
                    available.insert(crate::local_tools::ID, vec!["fetch"]);
                }
                for route in self.routes.values() {
                    if let Some(index) = route.client_index.filter(|_| !route.builtin && route.confirmation.is_none()) {
                        available.entry(&self.server_ids[index]).or_default().push(&route.name);
                    }
                }
                parameters["properties"]["tools"]["description"] = json!(format!(
                    "仅在用户需要外部信息时传入，按服务 ID 选择必要的工具名子集。fetch 只读公开网址，不能搜索。可选工具：{}", json!(available)
                ));
            }
            if name == "write" && !profile.markdown_writing_enabled {
                let fields = parameters["properties"].as_object_mut().unwrap();
                fields.remove("source");
                fields.remove("include_images");
                parameters["properties"]["content"]["description"] = json!("完整文件内容。");
                parameters["required"] = json!(["path", "content"]);
            }
            self.definitions.push(json!({"type":"function","function":{"name":name,
                "description":tool.description.unwrap(),
                "parameters":parameters}}));
            self.routes.insert(name.clone(), ExternalTool {
                server_name: "SAG Wiki".into(), name, confirmation: None, builtin: false, parallel: false, client_index: None,
            });
        }
        for def in &mut self.definitions {
            let function = &mut def["function"];
            if function["name"].as_str().is_some_and(|name| name.starts_with("sag2_")) {
                if let Some(path) = function.pointer_mut("/parameters/properties/path") {
                    path["description"] = json!("可用完整路径或相对当前工作目录的路径。不能扩大本轮授权范围。");
                }
            }
        }
        self.local = Some(workspace);
    }
    pub fn tool(&self, name: &str) -> Option<&ExternalTool> {
        self.routes.get(name)
    }
    pub async fn call(
        &self,
        name: &str,
        arguments: Value,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        self.call_with_writing(name, arguments, cancel, None).await
    }
    pub(crate) async fn call_with_writing(
        &self,
        name: &str,
        arguments: Value,
        cancel: &CancellationToken,
        writing: Option<crate::skills::Writing>,
    ) -> Result<Value> {
        let tool = self
            .routes
            .get(name)
            .context("模型请求了未绑定的 MCP 工具")?;
        let Some(client_index) = tool.client_index else {
            if name == "tasks" {
                return self.tasks.as_ref().unwrap().call(tool, arguments, cancel).await;
            }
            if name == "load_skill" {
                let skill = arguments["name"].as_str().context("请指定技能名称")?;
                let reference = arguments.get("reference").map(|p| p.as_str().context("请指定参考资料路径")).transpose()?;
                let text = self.skills.load(skill, reference)?;
                return Ok(json!({"isError":false,"skill":skill,"content":[{"type":"text","text":text}]}));
            }
            let workspace = self.local.as_ref().unwrap().clone();
            let local_name = name.to_owned();
            let token = cancel.child_token();
            let _guard = token.clone().drop_guard();
            let result = if name == "fetch" {
                workspace.fetch(arguments, &token).await
            } else {
                tokio::task::spawn_blocking(move || workspace.run_with_writing(&local_name, arguments, &token, writing)).await?
            };
            if cancel.is_cancelled() { bail!("已停止") }
            return match result {
                Ok(output) => Ok(output),
                Err(error) => Ok(json!({"isError":true,"content":[{"type":"text","text":format!("{error:#}")}]})),
            };
        };
        let mut arguments = arguments
            .as_object()
            .context("MCP 工具参数必须是 JSON 对象")?
            .clone();
        if let Some(workspace) = self.local.as_ref().filter(|_| tool.builtin) {
            if let Some(Value::String(path)) = arguments.get_mut("path") {
                if !path.is_empty() && std::path::Path::new(path).is_relative() {
                    *path = crate::store::path_text(&workspace.resolve(std::path::Path::new(path), false)?)?;
                }
            }
        }
        let request = CallToolRequestParams::new(tool.name.clone()).with_arguments(arguments);
        let result = tokio::select! {
            _=cancel.cancelled()=>bail!("已停止"),
            result=tokio::time::timeout(Duration::from_secs(self.timeout),self.clients[client_index].call_tool(request))=>result.context("MCP 工具调用超时")??,
        };
        let response = serde_json::to_value(result)?;
        if let Some(workspace) = self.local.as_ref().filter(|_| tool.builtin && tool.name == "read") {
            let data = &response["structuredContent"]["data"];
            if let (Some(path), Some(hash)) = (data["path"].as_str(), data["version"].as_str()) {
                workspace.record_read(std::path::Path::new(path), hash);
            }
        }
        Ok(response)
    }
}
pub async fn test(
    server: &McpServer,
    secrets: &McpCredentials,
    http: &reqwest::Client,
    proxy: &ModelProxy,
    timeout: u64,
) -> Result<Vec<McpToolInfo>> {
    let client = connect(server, secrets, http, proxy, timeout, &CancellationToken::new()).await?;
    let tools = tokio::time::timeout(Duration::from_secs(timeout), client.list_all_tools())
        .await
        .context("获取 MCP 工具列表超时")??;
    Ok(tools
        .into_iter()
        .map(|t| McpToolInfo {
            name: t.name.to_string(),
            description: t.description.map(|v| v.into_owned()).unwrap_or_default(),
        })
        .collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub fn python_command() -> &'static str {
        if cfg!(windows) { "python" } else { "python3" }
    }
    pub fn local_server() -> McpServer {
        McpServer {
            id: "test".into(),
            name: "测试 MCP".into(),
            transport: "stdio".into(),
            command: python_command().into(),
            args: vec![format!(
                "{}/../tests/mock_mcp.py",
                env!("CARGO_MANIFEST_DIR")
            )],
            ..Default::default()
        }
    }
    #[tokio::test]
    async fn stdio_discovery_arguments_credentials_and_error_results() {
        let mut credentials = McpCredentials::default();
        credentials
            .env
            .insert("MCP_TEST_SUFFIX".into(), "-from-env".into());
        let token = CancellationToken::new();
        let session = McpSession::open(
            vec![(local_server(), credentials)],
            &reqwest::Client::new(),
            5,
            &token,
            &Default::default(),
        )
        .await
        .unwrap();
        assert_eq!(session.definitions.len(), 2);
        assert_eq!(session.tool("mcp_0_0").unwrap().name, "echo");
        assert!(!session.tool("mcp_0_1").unwrap().parallel, "confirmation is sequential");
        let result = session
            .call("mcp_0_0", json!({"text":"hello","fail":true}), &token)
            .await
            .unwrap();
        assert_eq!(result["content"][0]["text"], "hello-from-env");
        assert_eq!(result["isError"], true);
        assert!(session.call("unbound", json!({}), &token).await.is_err());
        assert!(session.call("mcp_0_0", json!([]), &token).await.is_err());
    }
    #[tokio::test]
    async fn only_selected_tools_are_exposed_and_callable() {
        let token = CancellationToken::new();
        let http = reqwest::Client::new();
        let selected = BTreeMap::from([("test".into(), vec!["reverse".into()])]);
        let session = McpSession::open(
            vec![(McpServer { require_confirmation:false, ..local_server() }, Default::default())],
            &http,
            5,
            &token,
            &selected,
        )
        .await
        .unwrap();
        assert_eq!(session.definitions.len(), 1);
        assert!(session.tool("mcp_0_0").is_none());
        assert_eq!(session.tool("mcp_0_1").unwrap().name, "reverse");
        assert!(session.tool("mcp_0_1").unwrap().parallel);
        assert!(session
            .call("mcp_0_0", json!({"text":"disabled"}), &token)
            .await
            .is_err());
        let result = session
            .call("mcp_0_1", json!({"text":"abc"}), &token)
            .await
            .unwrap();
        assert_eq!(result["content"][0]["text"], "cba");
        let mut disabled = local_server();
        disabled.command = "/does/not/exist".into();
        let selected = BTreeMap::from([("test".into(), vec![])]);
        let session = McpSession::open(
            vec![(disabled, Default::default())],
            &http,
            5,
            &token,
            &selected,
        )
        .await
        .unwrap();
        assert!(session.definitions.is_empty());
    }
    #[tokio::test]
    async fn slow_mcp_tool_can_be_cancelled() {
        let token = CancellationToken::new();
        let session = McpSession::open(
            vec![(local_server(), McpCredentials::default())],
            &reqwest::Client::new(),
            5,
            &token,
            &Default::default(),
        )
        .await
        .unwrap();
        let cancellation = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancellation.cancel();
        });
        let result = session
            .call("mcp_0_0", json!({"text":"slow","delay":2}), &token)
            .await;
        assert!(result.unwrap_err().to_string().contains("已停止"));
    }
    #[tokio::test]
    #[ignore = "Requires the public DeepWiki MCP service"]
    async fn deepwiki_http_connection_and_real_tool() {
        let server = McpServer {
            id: "deepwiki".into(),
            name: "DeepWiki".into(),
            url: "https://mcp.deepwiki.com/mcp".into(),
            require_confirmation: false,
            ..Default::default()
        };
        let token = CancellationToken::new();
        let session = McpSession::open(
            vec![(server, McpCredentials::default())],
            &reqwest::Client::new(),
            90,
            &token,
            &Default::default(),
        )
        .await
        .unwrap();
        assert!(session.definitions.len() >= 3);
        let (name, _) = session
            .routes
            .iter()
            .find(|(_, t)| t.name == "read_wiki_structure")
            .unwrap();
        let result = session
            .call(
                name,
                json!({"repoName":"modelcontextprotocol/rust-sdk"}),
                &token,
            )
            .await
            .unwrap();
        assert_ne!(result["isError"], true);
        assert!(result["content"][0]["text"].as_str().unwrap().len() > 20);
        println!(
            "DeepWiki verified: {} tools; public repository structure returned",
            session.definitions.len()
        );
    }
}
