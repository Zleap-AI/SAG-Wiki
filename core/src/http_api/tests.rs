use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Fixture {
    dir: tempfile::TempDir,
    service: Arc<Service>,
    url: String,
    a: PathBuf,
    b: PathBuf,
    model_requests: Arc<Mutex<Vec<Value>>>,
}
impl Fixture {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir(&data).unwrap();
        let a = dir.path().join("项目 A");
        let b = dir.path().join("项目 B");
        std::fs::create_dir_all(a.join("sub")).unwrap();
        std::fs::create_dir(&b).unwrap();
        std::fs::write(a.join("one.md"), "# First\n\ndeploymarker release steps\n").unwrap();
        std::fs::write(
            a.join("sub/two.md"),
            "# Second\n\ndeploymarker nested steps\n",
        )
        .unwrap();
        std::fs::write(b.join("three.md"), "# Third\n\ndeploymarker other steps\n").unwrap();
        let a = a.canonicalize().unwrap();
        let b = b.canonicalize().unwrap();
        let service = Service::open(data).unwrap();
        for root in [&a, &b] {
            service.store.add_root(root).unwrap();
            service.store.scan(root.to_str().unwrap(), |_| {}).unwrap();
        }
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        drop(socket);
        service
            .api
            .manage(
                ApiAction::Start {
                    host: Some("127.0.0.1".into()),
                    port: Some(port),
                },
                &service,
            )
            .await
            .unwrap();
        Self {
            dir,
            service,
            url: format!("http://127.0.0.1:{port}"),
            a: a.canonicalize().unwrap(),
            b: b.canonicalize().unwrap(),
            model_requests: Arc::new(Mutex::new(vec![])),
        }
    }
    async fn key(&self, name: &str) -> Value {
        self.service
            .api
            .manage(ApiAction::CreateKey { name: name.into() }, &self.service)
            .await
            .unwrap()
    }
    async fn get(&self, path: &str, key: &str) -> reqwest::Response {
        reqwest::Client::new()
            .get(format!("{}{path}", self.url))
            .bearer_auth(key)
            .send()
            .await
            .unwrap()
    }
    async fn search(&self, key: &str, body: Value) -> reqwest::Response {
        reqwest::Client::new()
            .post(format!("{}/v1/search", self.url))
            .bearer_auth(key)
            .json(&body)
            .send()
            .await
            .unwrap()
    }
    async fn finish(self) {
        self.service.finish().await.unwrap()
    }
    async fn model(
        &self,
        hold: bool,
    ) -> (tokio::sync::mpsc::UnboundedReceiver<()>, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut settings = self.service.store.settings().unwrap();
        settings.jev.url = format!("http://{}", listener.local_addr().unwrap());
        settings.jev.model = "api-test".into();
        settings.jev.auth_mode = crate::types::ModelAuthMode::None;
        settings.retrieval.max_hops = 0;
        self.service.store.save_settings(&settings).unwrap();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let model_requests = self.model_requests.clone();
        let task = tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let tx = tx.clone();
                let model_requests = model_requests.clone();
                tokio::spawn(async move {
                    let mut bytes = vec![];
                    let mut buf = [0u8; 4096];
                    let value: Value = loop {
                        let n = socket.read(&mut buf).await.unwrap();
                        if n == 0 {
                            return;
                        }
                        bytes.extend_from_slice(&buf[..n]);
                        if let Some(end) = bytes.windows(4).position(|b| b == b"\r\n\r\n") {
                            let headers = String::from_utf8_lossy(&bytes[..end]);
                            let length = headers
                                .lines()
                                .find_map(|l| {
                                    l.to_lowercase()
                                        .strip_prefix("content-length: ")
                                        .and_then(|v| v.parse::<usize>().ok())
                                })
                                .unwrap();
                            if bytes.len() >= end + 4 + length {
                                break serde_json::from_slice(&bytes[end + 4..end + 4 + length])
                                    .unwrap();
                            }
                        }
                    };
                    model_requests.lock().unwrap().push(value.clone());
                    tx.send(()).unwrap();
                    if hold {
                        let _ = socket.read(&mut buf).await;
                        return;
                    }
                    let answers = value["questions"]
                        .as_object()
                        .unwrap()
                        .keys()
                        .map(|id| (id.clone(), json!({"type":"noul","noul":0.7})))
                        .collect::<serde_json::Map<_, _>>();
                    let body = json!({"answers":answers}).to_string();
                    socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
                });
            }
        });
        (rx, task)
    }
}
#[tokio::test]
async fn authentication_keys_private_storage_and_stop_restore() {
    let f = Fixture::new().await;
    for path in ["/v1/status", "/v1/folders", "/v1/search"] {
        let r = f.get(path, "").await;
        assert_eq!(r.status(), 401);
        assert_eq!(
            r.json::<Value>().await.unwrap()["error"]["code"],
            "unauthorized"
        );
    }
    let key = f.key("Application A").await;
    let secret = key["key"].as_str().unwrap();
    let listed = f
        .service
        .api
        .manage(ApiAction::ListKeys, &f.service)
        .await
        .unwrap();
    assert!(listed[0].get("key").is_none());
    assert!(!listed.to_string().contains(secret));
    let stored = std::fs::read_to_string(f.service.data_dir.join("http-api.json")).unwrap();
    assert!(stored.contains(secret));
    assert_eq!(listed[0]["copyable"], true);
    let reopened = ApiService::open(&f.service.data_dir).unwrap();
    for id in [None, Some(key["id"].as_str().unwrap().into())] {
        assert_eq!(reopened.manage(ApiAction::CopyKey { id }, &f.service).await.unwrap()["key"], secret);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(f.service.data_dir.join("http-api.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    let r = f.get("/v1/status", secret).await;
    assert_eq!(r.status(), 200);
    assert!(r.headers().get("access-control-allow-origin").is_none());
    assert_eq!(
        r.json::<Value>().await.unwrap()["decision_configured"],
        false
    );
    f.service
        .api
        .manage(
            ApiAction::RevokeKey {
                id: key["id"].as_str().unwrap().into(),
            },
            &f.service,
        )
        .await
        .unwrap();
    assert_eq!(f.get("/v1/status", secret).await.status(), 401);
    assert_eq!(f.service.api.manage(ApiAction::CopyKey { id: None }, &f.service).await.unwrap_err().to_string(), "请先创建 API Key");
    let status = f.service.api.status().unwrap();
    assert_eq!(status["enabled"], true);
    assert_eq!(status["running"], true);
    assert_eq!(status["key_count"], 0);
    let restored = ApiService::open(&f.service.data_dir).unwrap();
    assert_eq!(restored.status().unwrap()["enabled"], true);
    f.service
        .api
        .manage(ApiAction::Stop, &f.service)
        .await
        .unwrap();
    assert!(!f.service.stop.is_cancelled());
    f.service.api.restore(&f.service).await;
    assert_eq!(f.service.api.status().unwrap()["running"], false);
    assert_eq!(
        ApiService::open(&f.service.data_dir)
            .unwrap()
            .status()
            .unwrap()["enabled"],
        false
    );
    f.finish().await;
}

#[tokio::test]
async fn mcp_reuses_api_authentication_search_scope_and_lifecycle() {
    let f = Fixture::new().await;
    let key = f.key("MCP").await;
    let secret = key["key"].as_str().unwrap();
    let client = reqwest::Client::new();
    let post = || client.post(format!("{}/mcp", f.url)).bearer_auth(secret)
        .header("accept", "application/json, text/event-stream");
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}
    }});
    assert_eq!(f.get("/mcp", "invalid").await.status(), 401);
    assert_eq!(post().header("origin", "https://example.com").json(&init).send().await.unwrap().status(), 403);
    assert_eq!(post().header("host", "example.com").json(&init).send().await.unwrap().status(), 403);
    let response = post().json(&init).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let init = response.json::<Value>().await.unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "sag-wiki");
    assert!(init["result"]["instructions"]
        .as_str()
        .unwrap()
        .contains("read-only"));
    let version = init["result"]["protocolVersion"].as_str().unwrap();
    let request = || post().header("MCP-Protocol-Version", version);
    let response = request().json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"})).send().await.unwrap();
    assert_eq!(response.status(), 202);
    let listed = request().json(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).send().await.unwrap().json::<Value>().await.unwrap();
    let names = listed["result"]["tools"].as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(names, ["search", "folders", "match", "read", "show-image", "find-files"]);
    assert_eq!(listed["result"]["tools"][1]["inputSchema"]["properties"]["limit"]["maximum"], 1000);
    assert_eq!(listed["result"]["tools"][1]["inputSchema"]["properties"]["offset"]["minimum"], 0);
    let call = |name: &'static str, arguments: Value| async move {
        request().json(&json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":name,"arguments":arguments}})).send().await.unwrap().json::<Value>().await.unwrap()
    };
    let folders = call("folders", json!({"path":f.a})).await;
    assert_eq!(folders["result"]["structuredContent"]["folders"][0]["name"], "sub");
    let matched = call("match", json!({"pattern":"deploymarker.*steps","mode":"regex","paths":[f.a],"exclude":["sub/**"]})).await;
    assert_eq!(matched["result"]["structuredContent"]["matched"], true);
    let match_results = matched["result"]["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(match_results.len(), 1);
    assert!(match_results[0]["path"].as_str().unwrap().ends_with("one.md"));
    let outside_match = call("match", json!({"pattern":"deploymarker","paths":[f.dir.path()]})).await;
    assert_eq!(outside_match["result"]["isError"], true);
    assert_eq!(outside_match["result"]["structuredContent"]["code"], "path_not_allowed");
    let search = call("search", json!({"query":"deploymarker","mode":"fast","paths":[f.a]})).await;
    let results = search["result"]["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|item| Path::new(item["path"].as_str().unwrap()).starts_with(&f.a)));
    let excluded = call("search", json!({"query":"deploymarker","mode":"fast","paths":[f.a,f.b],"exclude":["sub/**","three.md"]})).await;
    let kept = excluded["result"]["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(kept.len(), 1);
    assert!(kept[0]["path"].as_str().unwrap().ends_with("one.md"));
    let empty = call("search", json!({"query":"deploymarker","mode":"fast","paths":[f.a],"exclude":["**"]})).await;
    assert!(empty["result"]["structuredContent"]["results"].as_array().unwrap().is_empty());
    assert_eq!(listed["result"]["tools"][0]["inputSchema"]["properties"]["exclude"]["type"], "array");
    let outside = call("folders", json!({"path":f.dir.path()})).await;
    assert_eq!(outside["result"]["isError"], true);
    assert_eq!(outside["result"]["structuredContent"]["code"], "path_not_allowed");
    f.service.api.manage(ApiAction::RevokeKey { id: key["id"].as_str().unwrap().into() }, &f.service).await.unwrap();
    assert_eq!(f.get("/mcp", secret).await.status(), 401);
    f.service.api.manage(ApiAction::Stop, &f.service).await.unwrap();
    assert!(client.get(format!("{}/mcp", f.url)).send().await.is_err());
    f.finish().await;
}

#[tokio::test]
async fn mcp_read_pages_from_search_results_and_enforces_file_scope() {
    let f = Fixture::new().await;
    let path = f.a.join("sub/read.md");
    let mut body = String::from("paginationneedle 这是首行\r\n");
    body.extend((2..=125).map(|line| format!("原文第 {line} 行\r\n")));
    std::fs::write(&path, &body).unwrap();
    f.service.store.index_file(f.a.to_str().unwrap(), &path, 512).unwrap();
    let key = scoped_key(&f, json!([f.a.join("sub")])).await;
    let token = key["key"].as_str().unwrap();
    let search = mcp_call(&f, token, "search", json!({"query":"paginationneedle","mode":"fast"})).await;
    let hit = &search["result"]["structuredContent"]["results"][0];
    assert_eq!(hit["path"], json!(path));
    assert_eq!(hit["start_line"], 1);
    let first = mcp_call(&f, token, "read", json!({"path":hit["path"],"start_line":hit["start_line"]})).await;
    let first = &first["result"]["structuredContent"];
    assert_eq!((first["start_line"].as_u64(), first["end_line"].as_u64()), (Some(1), Some(120)));
    assert_eq!(first["total_lines"], 125);
    assert_eq!(first["next_start_line"], 121);
    let last = mcp_call(&f, token, "read", json!({"path":hit["path"],"start_line":first["next_start_line"]})).await;
    let last = &last["result"]["structuredContent"];
    assert_eq!(last["end_line"], 125);
    assert!(last["next_start_line"].is_null());
    assert_eq!(format!("{}{}", first["content"].as_str().unwrap(), last["content"].as_str().unwrap()), body);

    let unindexed = f.a.join("sub/not-indexed.bin");
    std::fs::write(&unindexed, "unindexed file").unwrap();
    // Joining ".." onto a canonical Windows path normalizes it before MCP sees it.
    let traversal = format!("{}{sep}..{sep}one.md", f.a.join("sub").display(), sep = std::path::MAIN_SEPARATOR);
    assert!(Path::new(&traversal).components().any(|c| c == std::path::Component::ParentDir));
    for (args, code) in [
        (json!({"path":f.a.join("one.md")}), "path_not_allowed"),
        (json!({"path":traversal}), "invalid_request"),
        (json!({"path":f.a.join("sub")}), "path_not_allowed"),
        (json!({"path":f.a.join("sub/missing.md")}), "path_not_allowed"),
        (json!({"path":unindexed}), "invalid_request"),
        (json!({"path":path,"start_line":0}), "invalid_request"),
        (json!({"path":path,"start_line":126}), "invalid_request"),
        (json!({"path":path,"limit":0}), "invalid_request"),
    ] {
        let response = mcp_call(&f, token, "read", args.clone()).await;
        assert_eq!(response["result"]["isError"], true, "{response}");
        assert_eq!(response["result"]["structuredContent"]["code"], code, "read({args}): {response}");
    }
    #[cfg(unix)]
    {
        let link = f.a.join("sub/escape.md");
        std::os::unix::fs::symlink(f.b.join("three.md"), &link).unwrap();
        let response = mcp_call(&f, token, "read", json!({"path":link})).await;
        assert_eq!(response["result"]["structuredContent"]["code"], "path_not_allowed");
    }
    f.finish().await;
}

#[tokio::test]
async fn mcp_find_files_uses_grants_and_can_open_an_unindexed_image() {
    let f = Fixture::new().await;
    let sub = f.a.join("sub");
    let key = scoped_key(&f, json!([sub])).await;
    let token = key["key"].as_str().unwrap();
    let nested = sub.join("接线图");
    std::fs::create_dir(&nested).unwrap();
    let image = nested.join("接线图.SVG");
    let before = f.service.store.files().unwrap().len();
    std::fs::write(&image, "<svg/>").unwrap();
    std::fs::write(f.b.join("接线图.svg"), "<svg/>").unwrap();
    std::fs::write(f.a.join("接线图.svg"), "<svg/>").unwrap();
    std::fs::write(sub.join("接线图-忽略.svg"), "<svg/>").unwrap();
    std::fs::write(sub.join(".sagignore"), "接线图-忽略.svg\n").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(f.b.join("接线图.svg"), sub.join("接线图-link.svg")).unwrap();
    let found = mcp_call(&f, token, "find-files", json!({"query":"接线图"})).await;
    let page = &found["result"]["structuredContent"];
    assert_eq!(page["total"], 2, "{found}");
    assert_eq!(page["results"][0], json!({"name":"接线图","path":nested,"directory":true}));
    assert_eq!(page["results"][1], json!({"name":"接线图.SVG","path":image,"directory":false}));
    let opened = mcp_call(&f, token, "show-image", json!({"path":page["results"][1]["path"]})).await;
    assert_eq!(opened["result"]["content"][0]["data"], "PHN2Zy8+");
    assert_eq!(f.service.store.files().unwrap().len(), before);
    let all = f.key("all").await;
    let scoped = mcp_call(&f, all["key"].as_str().unwrap(), "find-files",
        json!({"query":".svg","paths":[nested]})).await;
    assert_eq!(scoped["result"]["structuredContent"]["total"], 1);
    let denied = mcp_call(&f, token, "find-files", json!({"query":"接线图","paths":[f.b]})).await;
    assert_eq!(denied["result"]["structuredContent"]["code"], "path_not_allowed");
    f.service.store.remove_path(&nested).unwrap();
    let removed = mcp_call(&f, token, "find-files", json!({"query":"接线图"})).await;
    assert_eq!(removed["result"]["structuredContent"]["total"], 0);
    f.finish().await;
}

#[tokio::test]
async fn mcp_find_files_pages_and_validates_queries() {
    let f = Fixture::new().await;
    let key = f.key("all").await;
    let token = key["key"].as_str().unwrap();
    for n in 0..21 {
        std::fs::write(f.b.join(format!("map-{n:02}.zip")), []).unwrap();
    }
    let first = mcp_call(&f, token, "find-files", json!({"query":"MAP-"})).await;
    let page = &first["result"]["structuredContent"];
    assert_eq!(page["total"], 21);
    assert_eq!(page["results"].as_array().unwrap().len(), 20);
    assert_eq!(page["next_page"], 2);
    let last = mcp_call(&f, token, "find-files", json!({"query":"MAP-", "page":page["next_page"]})).await;
    let page = &last["result"]["structuredContent"];
    assert_eq!(page["results"][0]["name"], "map-20.zip");
    assert!(page["next_page"].is_null());
    for args in [json!({"query":"  "}), json!({"query":"MAP-", "page":0})] {
        let invalid = mcp_call(&f, token, "find-files", args).await;
        assert_eq!(invalid["result"]["structuredContent"]["code"], "invalid_request");
    }
    f.finish().await;
}

#[tokio::test]
async fn mcp_show_image_reads_unindexed_files_only_within_grants() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let f = Fixture::new().await;
    let sub = f.a.join("sub");
    let key = scoped_key(&f, json!([sub])).await;
    let token = key["key"].as_str().unwrap();
    let before = f.service.store.files().unwrap().len();
    let image = image::DynamicImage::new_rgb8(2, 2);
    for (name, mime) in [
        ("图.PNG", "image/png"), ("a.jpg", "image/jpeg"), ("b.jpeg", "image/jpeg"),
        ("c.gif", "image/gif"), ("d.webp", "image/webp"), ("e.bmp", "image/bmp"),
    ] {
        let path = sub.join(name);
        image.save(&path).unwrap();
        let expected = STANDARD.encode(std::fs::read(&path).unwrap());
        let response = mcp_call(&f, token, "show-image", json!({"path":path})).await;
        assert_eq!(response["result"]["content"][0],
            json!({"type":"image","mimeType":mime,"data":expected}));
        let response = mcp_call(&f, token, "show-image", json!({"path":name,"format":"base64"})).await;
        assert_eq!(response["result"]["content"][0], json!({"type":"text","text":expected}));
    }
    assert_eq!(f.service.store.files().unwrap().len(), before);
    let outside = f.b.join("c.gif");
    std::fs::copy(sub.join("c.gif"), &outside).unwrap();
    let both = f.key("all images").await;
    let duplicate = mcp_call(&f, both["key"].as_str().unwrap(), "show-image", json!({"path":"c.gif"})).await;
    assert_eq!(duplicate["result"]["isError"], false);
    std::fs::copy(&outside, f.a.join("c.gif")).unwrap();
    let ambiguous = mcp_call(&f, both["key"].as_str().unwrap(), "show-image", json!({"path":"c.gif"})).await;
    assert_eq!(ambiguous["result"]["structuredContent"]["code"], "invalid_request");
    std::fs::write(sub.join("fake.png"), "not an image").unwrap();
    std::fs::write(sub.join("fake.svg"), "<html>not svg</html>").unwrap();
    std::fs::write(sub.join(".sagignore"), "a.jpg\n").unwrap();
    std::fs::File::create(sub.join("big.png")).unwrap().set_len(sag_protocol::photo::MAX_BYTES as u64 + 1).unwrap();
    for (path, code) in [
        (outside.clone(), "path_not_allowed"), (f.a.join("c.gif"), "path_not_allowed"),
        (sub.join("missing.png"), "path_not_allowed"), (sub.join("a.jpg"), "path_not_allowed"),
        ("../c.gif".into(), "invalid_request"), (sub.join("two.md"), "invalid_request"),
        (sub.join("fake.png"), "invalid_request"), (sub.join("fake.svg"), "invalid_request"),
        (sub.join("big.png"), "invalid_request"),
    ] {
        let response = mcp_call(&f, token, "show-image", json!({"path":path})).await;
        assert_eq!(response["result"]["structuredContent"]["code"], code, "{path:?}: {response}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, sub.join("link.gif")).unwrap();
        let denied = mcp_call(&f, token, "show-image", json!({"path":"link.gif"})).await;
        assert_eq!(denied["result"]["structuredContent"]["code"], "path_not_allowed");
    }
    f.service.store.remove_path(&sub).unwrap();
    let removed = mcp_call(&f, both["key"].as_str().unwrap(), "show-image", json!({"path":sub.join("c.gif")})).await;
    assert_eq!(removed["result"]["structuredContent"]["code"], "path_not_allowed");
    f.finish().await;
}

#[tokio::test]
async fn mcp_folders_paginate_with_next_offset() {
    let f = Fixture::new().await;
    let key = f.key("MCP folders").await;
    let token = key["key"].as_str().unwrap();
    for name in ["alpha", "beta", "gamma"] {
        std::fs::create_dir(f.a.join(name)).unwrap();
    }
    let first = mcp_call(&f, token, "folders", json!({"path":f.a,"limit":2})).await;
    let page = &first["result"]["structuredContent"];
    assert_eq!(page["folders"].as_array().unwrap().len(), 2);
    assert_eq!(page["offset"], 0);
    assert_eq!(page["has_more"], true);
    assert_eq!(page["next_offset"], 2);
    assert_eq!(page["folders"][0]["name"], "alpha");
    assert_eq!(page["folders"][1]["name"], "beta");

    let second = mcp_call(&f, token, "folders", json!({"path":f.a,"limit":2,"offset":2})).await;
    let page = &second["result"]["structuredContent"];
    assert_eq!(page["folders"].as_array().unwrap().len(), 2);
    assert_eq!(page["offset"], 2);
    assert_eq!(page["has_more"], false);
    assert_eq!(page["next_offset"], Value::Null);
    assert_eq!(page["folders"][0]["name"], "gamma");
    assert_eq!(page["folders"][1]["name"], "sub");

    let beyond = mcp_call(&f, token, "folders", json!({"path":f.a,"offset":99})).await;
    let page = &beyond["result"]["structuredContent"];
    assert_eq!(page["folders"], json!([]));
    assert_eq!(page["has_more"], false);
    assert_eq!(page["next_offset"], Value::Null);

    let roots = mcp_call(&f, token, "folders", json!({"limit":1})).await;
    let page = &roots["result"]["structuredContent"];
    assert_eq!(page["folders"].as_array().unwrap().len(), 1);
    assert_eq!(page["has_more"], true);
    assert_eq!(page["next_offset"], 1);
    f.finish().await;
}
#[tokio::test]
async fn fast_search_reads_external_conversion_within_the_original_scope() {
    let f = Fixture::new().await;
    let source = f.a.join("sub/scan.rtf");
    std::fs::write(&source, br"{\rtf1\ansi externalconversionneedle}").unwrap();
    f.service.store.scan(f.a.to_str().unwrap(), |_| {}).unwrap();
    let key = f.key("conversion search").await;
    let token = key["key"].as_str().unwrap();
    for exclude in [json!([]), json!(["not-a-match/**"])] {
        let response = f.search(token, json!({"query":"externalconversionneedle","mode":"fast","paths":[f.a.join("sub")],"exclude":exclude})).await;
        let status = response.status();
        let result: Value = response.json().await.unwrap();
        assert_eq!(status, StatusCode::OK, "{result}");
        let matches = result["results"].as_array().unwrap();
        assert_eq!(matches.len(), 1);
        assert!(matches[0]["content"].as_str().unwrap().contains("externalconversionneedle"));
    }
    f.finish().await;
}

#[tokio::test]
async fn fast_search_uses_multiple_scopes_and_browses_one_folder_level() {
    let f = Fixture::new().await;
    let key = f.key("caller").await;
    let secret = key["key"].as_str().unwrap();
    let roots = f
        .get("/v1/folders", secret)
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(roots["folders"].as_array().unwrap().len(), 2);
    let mut url = reqwest::Url::parse(&format!("{}/v1/folders", f.url)).unwrap();
    url.query_pairs_mut()
        .append_pair("path", f.a.to_str().unwrap());
    let r = reqwest::Client::new()
        .get(url)
        .bearer_auth(secret)
        .send()
        .await
        .unwrap();
    assert_eq!(
        r.json::<Value>().await.unwrap()["folders"][0]["name"],
        "sub"
    );
    for paths in [json!([]), json!([f.a, f.a.join("sub"), f.b])] {
        let r = f
            .search(
                secret,
                json!({"query":"deploymarker","mode":"fast","paths":paths}),
            )
            .await;
        assert_eq!(r.status(), 200);
        let value = r.json::<Value>().await.unwrap();
        let results = value["results"].as_array().unwrap();
        assert_eq!(results.len(), 3);
        let unique = results
            .iter()
            .map(|r| r["path"].as_str().unwrap())
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(unique.len(), 3);
        for result in results {
            assert!(Path::new(result["path"].as_str().unwrap()).is_absolute());
            assert!(result["content"].as_str().unwrap().contains("deploymarker"));
            assert!(result["start_line"].as_u64().unwrap() > 0);
        }
        assert_eq!(value["truncated"], false);
    }
    let r = f
        .search(
            secret,
            json!({"query":"deploymarker","mode":"fast","paths":[f.a.join("sub")],"limit":1}),
        )
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(r["results"].as_array().unwrap().len(), 1);
    assert!(r["results"][0]["path"]
        .as_str()
        .unwrap()
        .ends_with("two.md"));
    for query in ["nothingmatcheshere", "!!!"] {
        let r = f.search(secret, json!({"query":query,"mode":"fast"})).await;
        assert_eq!(r.status(), 200);
        assert_eq!(r.json::<Value>().await.unwrap()["results"], json!([]));
    }
    f.finish().await;
}
#[tokio::test]
#[cfg(unix)]
async fn searches_and_folder_browsing_support_historical_symlink_roots() {
    let f = Fixture::new().await;
    let actual = f.dir.path().join("actual-root");
    std::fs::rename(&f.a, &actual).unwrap();
    std::os::unix::fs::symlink(&actual, &f.a).unwrap();
    let actual = actual.canonicalize().unwrap();
    let key = f.key("symlink caller").await;
    let secret = key["key"].as_str().unwrap();
    let (_arrived, model) = f.model(false).await;
    for mode in ["fast", "deep"] {
        for (paths, expected) in [
            (json!([]), 3),
            (json!([f.a]), 2),
            (json!([actual]), 2),
            (json!([actual.join("sub")]), 1),
            (json!([f.a, actual, f.b]), 3),
        ] {
            let response = f.search(secret, json!({"query":"deploymarker","mode":mode,"paths":paths})).await;
            let status = response.status();
            let body = response.json::<Value>().await.unwrap();
            assert_eq!(status, 200, "{mode}, {paths}: {body}");
            let results = body["results"].as_array().unwrap();
            assert_eq!(results.len(), expected, "{mode}, {paths}: {body}");
            assert!(results.iter().all(|r| r["content"].as_str().unwrap().contains("deploymarker")));
        }
    }
    let mut url = reqwest::Url::parse(&format!("{}/v1/folders", f.url)).unwrap();
    url.query_pairs_mut().append_pair("path", actual.to_str().unwrap());
    let response = reqwest::Client::new().get(url.clone()).bearer_auth(secret).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.json::<Value>().await.unwrap()["folders"][0]["name"], "sub");
    f.service.store.remove_path(&f.a.join("sub")).unwrap();
    let response = reqwest::Client::new().get(url).bearer_auth(secret).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.json::<Value>().await.unwrap()["folders"], json!([]));
    std::os::unix::fs::symlink(f.dir.path(), actual.join("outside")).unwrap();
    for path in [actual.join("sub"), actual.join("outside")] {
        assert_eq!(f.search(secret, json!({"query":"deploymarker","mode":"fast","paths":[path]})).await.status(), 403);
    }
    for mode in ["fast", "deep"] {
        let response = f.search(secret, json!({"query":"deploymarker","mode":mode})).await;
        assert_eq!(response.status(), 200);
        assert_eq!(response.json::<Value>().await.unwrap()["results"].as_array().unwrap().len(), 2);
    }
    model.abort();
    f.finish().await;
}
#[tokio::test]
async fn request_validation_and_deep_search_without_answer_model() {
    let f = Fixture::new().await;
    let key = f.key("caller").await;
    let secret = key["key"].as_str().unwrap();
    let r = f.search(secret, json!({"query":"deploymarker"})).await;
    assert_eq!(r.status(), 409);
    assert_eq!(
        r.json::<Value>().await.unwrap()["error"]["code"],
        "decision_not_configured"
    );
    for body in [
        json!({"query":""}),
        json!({"query":"x","limit":0}),
        json!({"query":"x","mode":"other"}),
        json!({"query":"x","paths":null}),
        json!({"query":"x","extra":true}),
    ] {
        assert_eq!(f.search(secret, body).await.status(), 400);
    }
    for (path, code) in [
        ("relative".into(), 400),
        (
            f.dir.path().join("missing").to_str().unwrap().to_owned(),
            404,
        ),
        (f.dir.path().to_str().unwrap().into(), 403),
    ] {
        assert_eq!(
            f.search(
                secret,
                json!({"query":"deploymarker","mode":"fast","paths":[f.a,path]})
            )
            .await
            .status(),
            code
        );
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.dir.path(), f.a.join("outside")).unwrap();
        assert_eq!(
            f.search(
                secret,
                json!({"query":"x","mode":"fast","paths":[f.a.join("outside")]})
            )
            .await
            .status(),
            403
        );
    }
    assert_eq!(f.get("/v1/search", secret).await.status(), 405);
    assert_eq!(f.get("/v1/unknown", secret).await.status(), 404);
    assert_eq!(
        f.search(secret, json!({"query":"x".repeat(40000)}))
            .await
            .status(),
        413
    );
    let (_arrived, model) = f.model(false).await;
    let r = f
        .search(secret, json!({"query":"deploymarker","limit":2}))
        .await;
    assert_eq!(r.status(), 200);
    let value = r.json::<Value>().await.unwrap();
    assert_eq!(value["mode"], "deep");
    assert!(!value["results"].as_array().unwrap().is_empty());
    assert!(value["results"].as_array().unwrap().len() <= 2);
    model.abort();
    f.finish().await;
}
#[tokio::test]
async fn queued_revocation_and_stop_preserve_other_clients() {
    let f = Fixture::new().await;
    let a = f.key("A").await;
    let b = f.key("B").await;
    let permits = f
        .service
        .requests
        .clone()
        .acquire_many_owned(20)
        .await
        .unwrap();
    let request = reqwest::Client::new()
        .post(format!("{}/v1/search", f.url))
        .bearer_auth(a["key"].as_str().unwrap())
        .json(&json!({"query":"deploymarker","mode":"fast"}));
    let pending = tokio::spawn(async move { request.send().await.unwrap() });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!pending.is_finished());
    f.service
        .api
        .manage(
            ApiAction::RevokeKey {
                id: a["id"].as_str().unwrap().into(),
            },
            &f.service,
        )
        .await
        .unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), pending)
            .await
            .unwrap()
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        f.get("/v1/status", b["key"].as_str().unwrap())
            .await
            .status(),
        200
    );
    let request = reqwest::Client::new()
        .post(format!("{}/v1/search", f.url))
        .bearer_auth(b["key"].as_str().unwrap())
        .json(&json!({"query":"deploymarker","mode":"fast"}));
    let pending = tokio::spawn(async move { request.send().await.unwrap() });
    tokio::time::sleep(Duration::from_millis(100)).await;
    f.service
        .api
        .manage(ApiAction::Stop, &f.service)
        .await
        .unwrap();
    assert_eq!(pending.await.unwrap().status(), 503);
    assert!(!f.service.stop.is_cancelled());
    drop(permits);
    assert_eq!(f.service.requests.available_permits(), 20);
    f.finish().await;
}
#[tokio::test]
async fn client_disconnect_cancels_running_model_and_releases_shared_permit() {
    let f = Fixture::new().await;
    let key = f.key("caller").await;
    let (mut arrived, model) = f.model(true).await;
    let mut stream = tokio::net::TcpStream::connect(f.url.trim_start_matches("http://"))
        .await
        .unwrap();
    let body = json!({"query":"deploymarker"}).to_string();
    stream.write_all(format!("POST /v1/search HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",key["key"].as_str().unwrap(),body.len()).as_bytes()).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), arrived.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(f.service.requests.available_permits(), 19);
    drop(stream);
    tokio::time::timeout(Duration::from_secs(3), async {
        while f.service.requests.available_permits() != 20 {
            tokio::time::sleep(Duration::from_millis(10)).await
        }
    })
    .await
    .unwrap();
    model.abort();
    f.finish().await;
}
#[tokio::test]
async fn failed_bind_never_claims_running_or_persists_manual_enable() {
    let dir = tempfile::tempdir().unwrap();
    let service = Service::open(dir.path().into()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    assert!(service
        .api
        .manage(
            ApiAction::Start {
                host: Some("127.0.0.1".into()),
                port: Some(listener.local_addr().unwrap().port())
            },
            &service
        )
        .await
        .is_err());
    assert_eq!(service.api.status().unwrap()["enabled"], false);
    assert_eq!(service.api.status().unwrap()["running"], false);
    service.finish().await.unwrap();
}

#[tokio::test]
async fn whole_request_deadlines_include_waiting_for_shared_capacity() {
    let f = Fixture::new().await;
    let key = f.key("caller").await;
    let permits = f
        .service
        .requests
        .clone()
        .acquire_many_owned(20)
        .await
        .unwrap();
    let client = reqwest::Client::new();
    let started = Instant::now();
    let mut tasks = vec![];
    for mode in ["fast", "deep"] {
        let request = client
            .post(format!("{}/v1/search", f.url))
            .bearer_auth(key["key"].as_str().unwrap())
            .json(&json!({"query":"deploymarker","mode":mode}));
        tasks.push(tokio::spawn(async move {
            let response = request.send().await.unwrap();
            (response.status(), response.json::<Value>().await.unwrap())
        }));
    }
    let fast = tasks.remove(0).await.unwrap();
    assert_eq!(fast.0, 504);
    assert_eq!(fast.1["error"]["code"], "search_timeout");
    assert!(started.elapsed() >= Duration::from_secs(30));
    assert!(!tasks[0].is_finished());
    let deep = tasks.remove(0).await.unwrap();
    assert_eq!(deep.0, 504);
    assert!(started.elapsed() >= Duration::from_secs(60));
    drop(permits);
    assert_eq!(f.service.requests.available_permits(), 20);
    f.finish().await;
}

#[tokio::test]
async fn api_access_is_independent_of_cli_access_and_reset_revokes_all_keys() {
    let f = Fixture::new().await;
    let key = f.key("caller").await;
    f.service
        .cli
        .configure(sag_protocol::Access { enabled: false })
        .unwrap();
    assert_eq!(
        f.search(
            key["key"].as_str().unwrap(),
            json!({"query":"deploymarker","mode":"fast"})
        )
        .await
        .status(),
        200
    );
    f.service.api.reset(false).await.unwrap();
    assert_eq!(f.service.api.status().unwrap()["key_count"], 0);
    assert_eq!(f.service.api.status().unwrap()["running"], false);
    assert_eq!(
        ApiService::open(&f.service.data_dir)
            .unwrap()
            .status()
            .unwrap()["enabled"],
        false
    );
    f.finish().await;
}

#[tokio::test]
async fn fast_search_uses_desktop_order_for_content_and_name_only_matches() {
    let f = Fixture::new().await;
    let key = scoped_key(&f, json!([f.a])).await;
    let token = key["key"].as_str().unwrap();
    std::fs::write(f.a.join("deploymarker.md"), "# A\n\ndeploymarker\n\n# B\n\ndeploymarker").unwrap();
    std::fs::write(f.a.join("deploymarker.png"), []).unwrap();
    std::fs::create_dir(f.a.join("deploymarker-folder")).unwrap();
    std::fs::write(f.b.join("deploymarker-secret.zip"), []).unwrap();
    f.service.store.scan(f.a.to_str().unwrap(), |_| {}).unwrap();
    let desktop = f.service.store.search_quick_page("deploymarker", &[store::path_text(&f.a).unwrap()], 1, &CancellationToken::new()).unwrap();
    let expected: Vec<_> = desktop.hits.into_iter().map(|hit| match hit {
        QuickSearchHit::Candidate(c) => c.path,
        QuickSearchHit::Entry(e) => e.path,
    }).collect();
    assert_eq!(expected.len(), 5);
    let mut input = json!({"query":"deploymarker","mode":"fast"});
    let api = f.search(token, input.clone()).await.json::<Value>().await.unwrap();
    let mcp = mcp_call(&f, token, "search", input.clone()).await;
    assert_eq!(api["results"], mcp["result"]["structuredContent"]["results"]);
    let hits = api["results"].as_array().unwrap();
    assert_eq!(hits.iter().map(|hit| hit["path"].as_str().unwrap()).collect::<Vec<_>>(), expected);
    assert_eq!(hits[3]["match_type"], "name");
    assert_eq!(hits[4]["match_type"], "name");
    input["exclude"] = json!(["*.png", "deploymarker-folder", "*.md"]);
    assert_eq!(f.search(token, input).await.json::<Value>().await.unwrap()["results"], json!([]));
    f.finish().await;
}

#[tokio::test]
async fn deep_search_limits_files_after_ranking_and_preserves_other_passages() {
    let f = Fixture::new().await;
    let key = f.key("caller").await;
    let token = key["key"].as_str().unwrap();
    for i in 0..14 {
        std::fs::write(f.a.join(format!("policy-{i}.md")),
            format!("# A\n\npolicyquery section one {i}\n\n# B\n\npolicyquery section two {i}")).unwrap();
    }
    f.service.store.scan(f.a.to_str().unwrap(), |_| {}).unwrap();
    let (_arrived, model) = f.model(false).await;
    let mut input = json!({"query":"policyquery","mode":"deep","limit":1});
    let api = f.search(token, input.clone()).await.json::<Value>().await.unwrap();
    assert_eq!(api["results"].as_array().unwrap().len(), 1);
    assert!(api["results"][0]["additional_matches"].as_array().unwrap().len() >= 1);
    input["limit"] = json!(14);
    let mcp = mcp_call(&f, token, "search", input).await;
    let hits = mcp["result"]["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(hits.len(), 14);
    assert_eq!(api["results"][0], hits[0]);
    let requests = f.model_requests.lock().unwrap().len();
    assert!(requests > 0);
    let query = sag_protocol::Query {
        id: "compare-desktop".into(), kind: "deep_search".into(), question: "policyquery".into(),
        scope: vec![], references: vec![], model: f.service.store.settings().unwrap().answer.model,
        conversation_id: None, replace_from: None, page: None, images: vec![],
    };
    let app = crate::service::EventSink {
        owner: "desktop".into(), request_id: None, cancel: CancellationToken::new(), bus: f.service.events.clone(),
    };
    let sag_protocol::Output::Query(desktop) = f.service.handle(
        sag_protocol::Operation::RunQuery { query }, &app,
    ).await.unwrap() else { panic!("missing desktop search output") };
    assert_eq!(f.model_requests.lock().unwrap().len(), requests);
    let ranked: indexmap::IndexSet<_> = desktop.results.iter().map(|c| c.path.as_str()).collect();
    assert!(ranked.into_iter().eq(hits.iter().map(|r| r["path"].as_str().unwrap())));
    assert_eq!(hits.iter().map(|r| r["path"].as_str().unwrap()).collect::<std::collections::HashSet<_>>().len(), 14);
    model.abort();
    f.finish().await;
}

#[tokio::test]
async fn search_keeps_paragraphs_together_before_applying_limit() {
    let f = Fixture::new().await;
    let key = scoped_key(&f, json!([f.a])).await;
    let token = key["key"].as_str().unwrap();
    let body = "Policy heading\r\n\r\nIssue date\r\n \r\nThe annualleaveanswer is ten days.";
    std::fs::write(f.a.join("policy.md"), body).unwrap();
    f.service.store.scan(f.a.to_str().unwrap(), |_| {}).unwrap();
    let (_arrived, model) = f.model(false).await;
    for mode in ["fast", "deep"] {
        let input = json!({"query":"annualleaveanswer","mode":mode,"limit":1});
        let api = f.search(token, input.clone()).await.json::<Value>().await.unwrap();
        let mcp = mcp_call(&f, token, "search", input).await;
        assert_eq!(api["results"], mcp["result"]["structuredContent"]["results"]);
        assert_eq!(api["results"].as_array().unwrap().len(), 1);
        let hit = &api["results"][0];
        assert_eq!(hit["content"], body, "{mode}");
        assert_eq!(hit["start_line"], 1);
        assert_eq!(hit["end_line"], 5);
    }
    model.abort();
    f.finish().await;
}

#[tokio::test]
async fn search_does_not_join_across_omitted_image_targets() {
    let f = Fixture::new().await;
    let key = f.key("caller").await;
    let body = "gapmarker before\n\n![chart](images/not-indexed.png)\n\ngapmarker after";
    std::fs::write(f.a.join("figure.md"), body).unwrap();
    f.service.store.scan(f.a.to_str().unwrap(), |_| {}).unwrap();
    let response = f.search(key["key"].as_str().unwrap(), json!({"query":"gapmarker","mode":"fast"}))
        .await.json::<Value>().await.unwrap();
    let hits = response["results"].as_array().unwrap();
    assert_eq!(hits.len(), 1);
    let extra = hits[0]["additional_matches"].as_array().unwrap();
    assert!(hits[0]["content"].as_str().unwrap().contains("before"));
    assert!(extra.iter().any(|hit| hit["content"].as_str().unwrap().contains("after")));
    for hit in hits.iter().chain(extra) {
        let content = hit["content"].as_str().unwrap();
        assert!(!content.contains("not-indexed.png"));
        assert!(body.contains(content));
    }
    f.finish().await;
}

#[tokio::test]
async fn oversized_source_passages_are_omitted_whole_and_marked_truncated() {
    let f=Fixture::new().await;let key=f.key("caller").await;
    std::fs::write(f.a.join("large.md"),format!("# Large\n\npayloadmarker {}\n","word ".repeat(140_000))).unwrap();
    f.service.store.scan(f.a.to_str().unwrap(),|_|{}).unwrap();
    // Seed a complete large source span so this transport-boundary test is
    // independent of the indexer's default chunk splitting.
    let path=f.a.join("large.md");let document=f.service.store.document(&path).unwrap();
    let span=crate::text::Lines::new(&document.body).span(&document.body,0,document.body.len());
    f.service.store.connection().execute("UPDATE chunks SET spans=?1 WHERE document_id=(SELECT id FROM documents WHERE path=?2)",rusqlite::params![serde_json::to_string(&vec![span]).unwrap(),store::path_text(&path).unwrap()]).unwrap();
    let response=f.search(key["key"].as_str().unwrap(),json!({"query":"payloadmarker","mode":"fast"})).await;
    assert_eq!(response.status(),200);let bytes=response.bytes().await.unwrap();
    assert!(bytes.len()<sag_protocol::MAX_RESPONSE as usize);let value:Value=serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["truncated"],true);assert_eq!(value["results"],json!([]));f.finish().await;
}

async fn scoped_key(f: &Fixture, paths: Value) -> Value {
    // JSON exercises the same versioned local-management boundary as desktop/CLI.
    let action = serde_json::from_value(json!({"action":"create_scoped_key","name":"project","paths":paths})).unwrap();
    f.service.api.manage(action, &f.service).await.unwrap()
}

async fn mcp_call(f: &Fixture, token: &str, name: &str, arguments: Value) -> Value {
    reqwest::Client::new().post(format!("{}/mcp", f.url)).bearer_auth(token)
        .header("accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-11-25")
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":name,"arguments":arguments}}))
        .send().await.unwrap().json().await.unwrap()
}

#[tokio::test]
async fn cached_search_respects_scope_changes_exclusions_and_removed_files() {
    let f = Fixture::new().await;
    let key = f.key("editable").await;
    let token = key["key"].as_str().unwrap();
    let input = json!({"query":"deploymarker","mode":"fast"});
    let search = |body| f.search(token, body);
    let warm = search(input.clone()).await.json::<Value>().await.unwrap();
    assert_eq!(warm["results"].as_array().unwrap().len(), 3);
    let action = serde_json::from_value(json!({"action":"update_key_scope","id":key["id"],
        "scope":{"type":"folders","paths":[f.a]}})).unwrap();
    f.service.api.manage(action, &f.service).await.unwrap();
    assert_eq!(search(json!({"query":"deploymarker","mode":"fast","paths":[f.b]})).await.status(), 403);
    let scoped = search(input.clone()).await.json::<Value>().await.unwrap();
    assert_eq!(scoped["results"].as_array().unwrap().len(), 2);
    let excluded = mcp_call(&f, token, "search", json!({"query":"deploymarker","mode":"fast","exclude":["sub/**"]})).await;
    let hits = excluded["result"]["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["path"], json!(f.a.join("one.md")));
    f.service.store.remove_path(&f.a.join("one.md")).unwrap();
    let result = mcp_call(&f, token, "search", input).await;
    let hits = result["result"]["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["path"], json!(f.a.join("sub/two.md")));
    f.finish().await;
}

#[cfg(unix)]
#[tokio::test]
async fn cached_ranks_skip_replaced_files_and_refill_without_sending_them_to_scoring() {
    let f = Fixture::new().await;
    let key = scoped_key(&f, json!([f.a])).await;
    let token = key["key"].as_str().unwrap();
    let input = json!({"query":"deploymarker","mode":"fast","limit":1});
    let warm = f.search(token, input.clone()).await.json::<Value>().await.unwrap();
    let first = PathBuf::from(warm["results"][0]["path"].as_str().unwrap());
    let other = if first == f.a.join("one.md") { f.a.join("sub/two.md") } else { f.a.join("one.md") };
    // Identical bytes make the hash check pass, so only the path checks can reject it.
    let outside = f.b.join("replaced.md");
    std::fs::rename(&first, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &first).unwrap();
    let result = mcp_call(&f, token, "search", input).await;
    assert_eq!(result["result"]["structuredContent"]["results"][0]["path"], json!(other));
    let (_arrived, model) = f.model(false).await;
    let deep = f.search(token, json!({"query":"deploymarker","mode":"deep"})).await.json::<Value>().await.unwrap();
    assert_eq!(deep["results"].as_array().unwrap().len(), 1, "{deep}");
    assert_eq!(deep["results"][0]["path"], json!(other));
    let sent = serde_json::to_string(&*f.model_requests.lock().unwrap()).unwrap();
    let forbidden = if first == f.a.join("one.md") { "release steps" } else { "nested steps" };
    assert!(!sent.contains(forbidden));
    assert!(sent.contains("deploymarker"));
    model.abort();
    f.finish().await;
}

#[tokio::test]
async fn folder_keys_and_legacy_keys_coexist_across_http_and_mcp() {
    let f = Fixture::new().await;
    let old = f.key("old global key").await;
    let a = scoped_key(&f, json!([f.a.join("sub")])).await;
    let b = scoped_key(&f, json!([f.b])).await;
    let (_arrived, model) = f.model(false).await;
    for (key, expected, visible) in [(&old, 3, None), (&a, 1, Some(f.a.join("sub"))), (&b, 1, Some(f.b.clone()))] {
        let token = key["key"].as_str().unwrap();
        for mode in ["fast", "deep"] {
            for extra in [json!({}), json!({"paths":[]}), json!({"exclude":["unmatched/**"]})] {
                let mut input = json!({"query":"deploymarker","mode":mode});
                input.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
                let response = f.search(token, input.clone()).await;
                assert_eq!(response.status(), 200);
                let body: Value = response.json().await.unwrap();
                assert_eq!(body["results"].as_array().unwrap().len(), expected, "{body}");
                let body = mcp_call(&f, token, "search", input).await;
                assert_eq!(body["result"]["structuredContent"]["results"].as_array().unwrap().len(), expected, "{body}");
            }
        }
        let listed = f.get("/v1/folders", token).await.json::<Value>().await.unwrap();
        let mcp = mcp_call(&f, token, "folders", json!({})).await;
        assert_eq!(mcp["result"]["structuredContent"]["folders"], listed["folders"]);
        assert_eq!(mcp["result"]["structuredContent"]["has_more"], false);
        if let Some(path) = visible {
            assert_eq!(listed["folders"].as_array().unwrap().len(), 1);
            assert_eq!(listed["folders"][0]["path"], path.to_str().unwrap());
            let status = f.get("/v1/status", token).await.json::<Value>().await.unwrap();
            assert_eq!(status["roots"].as_array().unwrap().len(), 1);
            assert_eq!(status["roots"][0]["path"], path.to_str().unwrap());
            assert_eq!(status["roots"][0]["indexed_files"], 1);
        }
    }
    let token = a["key"].as_str().unwrap();
    for paths in [json!([f.a]), json!([f.b]), json!([f.a.join("sub"),f.b])] {
        let input = json!({"query":"deploymarker","mode":"fast","paths":paths});
        assert_eq!(f.search(token, input.clone()).await.status(), 403);
        let body = mcp_call(&f, token, "search", input).await;
        assert_eq!(body["result"]["structuredContent"]["code"], "path_not_allowed");
    }
    let mut url = reqwest::Url::parse(&format!("{}/v1/folders", f.url)).unwrap();
    url.query_pairs_mut().append_pair("path", f.a.to_str().unwrap());
    assert_eq!(reqwest::Client::new().get(url).bearer_auth(token).send().await.unwrap().status(), 403);
    model.abort();
    f.finish().await;
}

#[tokio::test]
async fn upgrading_scope_less_config_preserves_credentials_and_dynamic_all_access() {
    let f = Fixture::new().await;
    let key = f.key("pre-upgrade").await;
    let secret = key["key"].as_str().unwrap();
    let path = f.service.data_dir.join("http-api.json");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for record in config["keys"].as_array_mut().unwrap() { record.as_object_mut().unwrap().remove("scope"); }
    // One legacy key has no recoverable secret, as in versions before copy support.
    let mut digest_only = config["keys"][0].clone();
    digest_only["id"] = json!("legacy-digest-only");
    digest_only["digest"] = json!(Sha256::digest(b"legacy-digest-token").to_vec());
    digest_only.as_object_mut().unwrap().remove("secret");
    config["keys"].as_array_mut().unwrap().push(digest_only);
    f.service.api.shutdown().await.unwrap();
    write_private(&path, &serde_json::to_vec(&config).unwrap()).unwrap();
    let mut f = f;
    let data = f.service.data_dir.clone();
    f.service.finish().await.unwrap();
    f.service = Service::open(data).unwrap();
    f.service.api.restore(&f.service).await;
    // A legacy management client still omits scope on CreateKey.
    let created: ApiAction = serde_json::from_value(json!({"action":"create_key","name":"legacy client"})).unwrap();
    let created = f.service.api.manage(created, &f.service).await.unwrap();
    assert_eq!(created["scope"], json!({"type":"all"}));
    let c = f.dir.path().join("new-project");
    std::fs::create_dir(&c).unwrap();
    std::fs::write(c.join("new.md"), "deploymarker new material").unwrap();
    let c = c.canonicalize().unwrap();
    f.service.store.add_root(&c).unwrap();
    f.service.store.scan(c.to_str().unwrap(), |_| {}).unwrap();
    let restricted = scoped_key(&f, json!([f.b])).await;
    assert_eq!(f.service.api.manage(ApiAction::CopyKey { id: Some(key["id"].as_str().unwrap().into()) }, &f.service).await.unwrap()["key"], secret);
    for token in [secret, "legacy-digest-token", created["key"].as_str().unwrap()] {
        for extra in [json!({}),json!({"paths":[]})] {
            let mut input = json!({"query":"deploymarker","mode":"fast"});
            input.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let body = mcp_call(&f, token, "search", input).await;
            assert_eq!(body["result"]["structuredContent"]["results"].as_array().unwrap().len(), 4, "{body}");
        }
        assert_eq!(mcp_call(&f, token, "folders", json!({})).await["result"]["structuredContent"]["folders"].as_array().unwrap().len(), 3);
    }
    // Creating a scoped key persists the migrated records without rotating them.
    let persisted: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(persisted["keys"][0]["id"], key["id"]);
    assert_eq!(persisted["keys"][0]["secret"], secret);
    assert_eq!(persisted["keys"][0]["scope"], json!({"type":"all"}));
    let token = restricted["key"].as_str().unwrap();
    assert_eq!(f.search(token, json!({"query":"deploymarker","mode":"fast"})).await.json::<Value>().await.unwrap()["results"].as_array().unwrap().len(), 1);
    f.finish().await;
}

#[tokio::test]
async fn folder_grants_reject_empty_invalid_and_removed_scopes_without_global_fallback() {
    let f = Fixture::new().await;
    for paths in [json!([]), json!(["relative"]), json!([f.dir.path()]), json!([f.a.join("one.md")])] {
        let action = serde_json::from_value(json!({"action":"create_scoped_key","name":"invalid","paths":paths})).unwrap();
        assert!(f.service.api.manage(action, &f.service).await.is_err());
    }
    let a = scoped_key(&f, json!([f.a.join("sub")])).await;
    f.service.store.remove_path(&f.a.join("sub")).unwrap();
    let token = a["key"].as_str().unwrap();
    for route in ["/v1/folders", "/v1/status"] { assert_eq!(f.get(route, token).await.status(), 403); }
    let body = f.search(token, json!({"query":"deploymarker","mode":"fast"})).await;
    assert_eq!(body.status(), 403);
    assert_eq!(body.json::<Value>().await.unwrap()["error"]["code"], "scope_unavailable");
    assert_eq!(mcp_call(&f, token, "search", json!({"query":"deploymarker","mode":"fast"})).await["result"]["isError"], true);
    f.finish().await;
}

#[tokio::test]
async fn scoped_search_inherits_external_conversion_access_from_original_directory() {
    let f = Fixture::new().await;
    for root in [f.a.join("sub"), f.b.clone()] {
        std::fs::write(root.join("scan.rtf"), br"{\rtf1\ansi convertedgrantneedle}").unwrap();
    }
    for root in [&f.a, &f.b] { f.service.store.scan(root.to_str().unwrap(), |_| {}).unwrap(); }
    let key = scoped_key(&f, json!([f.a.join("sub")])).await;
    let (_arrived, model) = f.model(false).await;
    for mode in ["fast", "deep"] {
        for exclude in [json!([]),json!(["unmatched/**"])] {
            let body = mcp_call(&f, key["key"].as_str().unwrap(), "search", json!({"query":"convertedgrantneedle","mode":mode,"exclude":exclude})).await;
            let results = body["result"]["structuredContent"]["results"].as_array().unwrap();
            assert_eq!(results.len(), 1, "{body}");
            assert!(results[0]["content"].as_str().unwrap().contains("convertedgrantneedle"));
            let read = mcp_call(&f, key["key"].as_str().unwrap(), "read", json!({
                "path":results[0]["path"], "start_line":results[0]["start_line"]
            })).await;
            let page = &read["result"]["structuredContent"];
            assert_eq!(page["source_path"], json!(f.a.join("sub/scan.rtf")), "{read}");
            assert!(page["content"].as_str().unwrap().contains("convertedgrantneedle"));
        }
    }
    let denied = mcp_call(&f, key["key"].as_str().unwrap(), "read", json!({"path":f.b.join("scan.rtf")})).await;
    assert_eq!(denied["result"]["structuredContent"]["code"], "path_not_allowed");
    model.abort();
    f.finish().await;
}

#[tokio::test]
async fn mcp_match_waits_for_a_request_slot_and_reports_text_limits() {
    let f = Fixture::new().await;
    let key = f.key("match").await;
    let token = key["key"].as_str().unwrap();
    let selected = f.a.join("sub");
    let mut settings = f.service.store.settings().unwrap();
    settings.runtime.max_text_input_mib = 1;
    settings.runtime.conversion_output_mib = 1;
    f.service.store.save_settings(&settings).unwrap();
    std::fs::write(selected.join("two.md"), "before\nneedle\nafter\n").unwrap();
    let args = json!({"paths":[selected],"pattern":"needle","context_lines":1});
    let permits = f.service.requests.clone().acquire_many_owned(20).await.unwrap();
    let response = {
        let pending = mcp_call(&f, token, "match", args.clone());
        tokio::pin!(pending);
        assert!(tokio::time::timeout(Duration::from_millis(150), &mut pending).await.is_err());
        drop(permits);
        pending.await
    };
    assert_eq!(response["result"]["structuredContent"]["results"][0]["content"], "before\nneedle\nafter");

    std::fs::write(selected.join("notes.txt"), vec![b'x'; 1024 * 1024 + 1]).unwrap();
    let response = mcp_call(&f, token, "match", args).await;
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert!(response["result"]["structuredContent"]["message"].as_str().unwrap().contains("1 MiB"));
    f.finish().await;
}

#[tokio::test]
async fn scoped_match_applies_root_ignore_rules_inside_a_granted_subdirectory() {
    let f = Fixture::new().await;
    let sub = f.a.join("sub");
    std::fs::write(sub.join("draft.md"), "deploymarker draft").unwrap();
    std::fs::write(f.a.join(".sagignore"), "/sub/draft.md\n").unwrap();
    let key = scoped_key(&f, json!([sub])).await;
    let response = mcp_call(&f, key["key"].as_str().unwrap(), "match", json!({"pattern":"deploymarker"})).await;
    let results = response["result"]["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["path"], "./two.md");
    f.finish().await;
}

#[tokio::test]
async fn editing_scope_cancels_old_requests_and_preserves_other_keys() {
    let f = Fixture::new().await;
    let a = f.key("editable").await;
    let b = f.key("unchanged").await;
    let (mut arrived, model) = f.model(true).await;
    let client = reqwest::Client::new();
    let request = client.post(format!("{}/v1/search", f.url)).bearer_auth(a["key"].as_str().unwrap())
        .json(&json!({"query":"deploymarker"})).send();
    let running = tokio::spawn(request);
    arrived.recv().await.unwrap();
    let permits = f.service.requests.clone().acquire_many_owned(19).await.unwrap();
    let queued_request = client.post(format!("{}/v1/search", f.url)).bearer_auth(a["key"].as_str().unwrap())
        .json(&json!({"query":"deploymarker","mode":"fast"}));
    let queued = tokio::spawn(async move { queued_request.send().await.unwrap() });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!queued.is_finished());
    let action = serde_json::from_value(json!({"action":"update_key_scope","id":a["id"],"scope":{"type":"folders","paths":[f.b]}})).unwrap();
    f.service.api.manage(action, &f.service).await.unwrap();
    assert_eq!(running.await.unwrap().unwrap().status(), 401);
    assert_eq!(tokio::time::timeout(Duration::from_secs(2), queued).await.unwrap().unwrap().status(), 401);
    drop(permits);
    for (key, count) in [(&a,1),(&b,3)] {
        let response = f.search(key["key"].as_str().unwrap(), json!({"query":"deploymarker","mode":"fast"})).await;
        assert_eq!(response.status(),200);
        assert_eq!(response.json::<Value>().await.unwrap()["results"].as_array().unwrap().len(),count);
    }
    model.abort();
    f.finish().await;
}

#[cfg(unix)]
#[tokio::test]
async fn folder_grants_reject_symlink_escape_and_changed_grant_targets() {
    let f = Fixture::new().await;
    let key = scoped_key(&f, json!([f.a.join("sub")])).await;
    let token = key["key"].as_str().unwrap();
    std::os::unix::fs::symlink(&f.b, f.a.join("sub/escape")).unwrap();
    assert_eq!(f.search(token,json!({"query":"deploymarker","mode":"fast","paths":[f.a.join("sub/escape")]})).await.status(),403);
    std::fs::remove_file(f.a.join("sub/escape")).unwrap();
    std::fs::rename(f.a.join("sub"), f.a.join("original-sub")).unwrap();
    std::os::unix::fs::symlink(&f.b, f.a.join("sub")).unwrap();
    assert_eq!(f.search(token,json!({"query":"deploymarker","mode":"fast"})).await.status(),403);
    f.finish().await;
}

#[tokio::test]
async fn folder_grants_persist_and_empty_stored_grants_never_mean_all() {
    let mut f = Fixture::new().await;
    let old = f.key("all").await;
    let project = scoped_key(&f, json!([f.a, f.b])).await;
    let data = f.service.data_dir.clone();
    f.service.finish().await.unwrap();
    f.service = Service::open(data.clone()).unwrap();
    f.service.api.restore(&f.service).await;
    let token = project["key"].as_str().unwrap();
    assert_eq!(f.search(token,json!({"query":"deploymarker","mode":"fast"})).await.json::<Value>().await.unwrap()["results"].as_array().unwrap().len(),3);
    f.service.finish().await.unwrap();
    let path = data.join("http-api.json");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["keys"][1]["scope"]["directories"] = json!([]);
    write_private(&path, &serde_json::to_vec(&config).unwrap()).unwrap();
    f.service = Service::open(data).unwrap();
    f.service.api.restore(&f.service).await;
    assert_eq!(f.search(token,json!({"query":"deploymarker","mode":"fast"})).await.status(),403);
    assert_eq!(f.search(old["key"].as_str().unwrap(),json!({"query":"deploymarker","mode":"fast"})).await.json::<Value>().await.unwrap()["results"].as_array().unwrap().len(),3);
    f.finish().await;
}

#[cfg(unix)]
#[tokio::test]
async fn restricted_search_never_sends_backslash_sibling_text_to_the_model() {
    let f = Fixture::new().await;
    let sibling = f.a.join("sub\\private");
    std::fs::create_dir(&sibling).unwrap();
    std::fs::write(sibling.join("secret.md"), "deploymarker PRIVATE_SIBLING_EVIDENCE").unwrap();
    f.service.store.scan(f.a.to_str().unwrap(), |_| {}).unwrap();
    let key = scoped_key(&f,json!([f.a.join("sub")])).await;
    let (_arrived, model) = f.model(false).await;
    let token = key["key"].as_str().unwrap();
    let response = f.search(token,json!({"query":"deploymarker","mode":"deep"})).await;
    let sent = serde_json::to_string(&*f.model_requests.lock().unwrap()).unwrap();
    assert!(sent.contains("nested steps"), "expected the allowed passage to reach decision scoring");
    assert!(!sent.contains("PRIVATE_SIBLING_EVIDENCE"), "outside text reached decision scoring");
    assert_eq!(response.status(),200);
    let body = f.search(token,json!({"query":"deploymarker","mode":"fast"})).await.json::<Value>().await.unwrap();
    assert_eq!(body["results"].as_array().unwrap().len(),1);
    model.abort();
    f.finish().await;
}

#[tokio::test]
async fn restricted_keys_do_not_reveal_ungranted_path_existence_or_type() {
    let f = Fixture::new().await;
    let key = scoped_key(&f,json!([f.a.join("sub")])).await;
    let token = key["key"].as_str().unwrap();
    for path in [f.b.clone(), f.b.join("three.md"), f.b.join("missing"), f.dir.path().join("not-indexed")] {
        let mut url = reqwest::Url::parse(&format!("{}/v1/folders",f.url)).unwrap();
        url.query_pairs_mut().append_pair("path",path.to_str().unwrap());
        let response = reqwest::Client::new().get(url).bearer_auth(token).send().await.unwrap();
        assert_eq!(response.status(),403,"{path:?}");
        assert_eq!(response.json::<Value>().await.unwrap()["error"]["code"],"path_not_allowed");
        let body=mcp_call(&f,token,"folders",json!({"path":path})).await;
        assert_eq!(body["result"]["structuredContent"]["code"],"path_not_allowed");
        let response=f.search(token,json!({"query":"deploymarker","mode":"fast","paths":[path]})).await;
        assert_eq!(response.status(),403);
    }
    assert_eq!(f.search(token,json!({"query":"deploymarker","mode":"fast","paths":[f.a.join("sub/missing")]})).await.status(),404);
    f.finish().await;
}

#[tokio::test]
async fn scoped_creation_uses_an_operation_old_services_cannot_accept_as_global() {
    #[derive(Deserialize)]
    #[serde(tag="action",rename_all="snake_case")]
    enum LegacyAction { CreateKey { name: String } }
    // Same old serde shape: extra fields on create_key would be silently ignored.
    let legacy: LegacyAction = serde_json::from_value(json!({"action":"create_key","name":"old"})).unwrap();
    let LegacyAction::CreateKey { name }=legacy;assert_eq!(name,"old");
    let action: ApiAction=serde_json::from_value(json!({"action":"create_scoped_key","name":"project","paths":["/indexed"]})).unwrap();
    assert!(serde_json::from_value::<LegacyAction>(serde_json::to_value(action).unwrap()).is_err());
}

#[tokio::test]
async fn web_can_exclude_and_restore_one_file() {
    let fixture = Fixture::new().await;
    let access_code = "test-web-file-access";
    {
        let mut config = fixture.service.api.config.lock().unwrap();
        config.web_code = Some(access_code.into());
        config.web_allow_anonymous = false;
    }
    let file = fixture.a.join("one.md");
    let sibling = fixture.a.join("sub/two.md");
    let original = std::fs::read(&file).unwrap();
    let outside = fixture.dir.path().join("outside.md");
    std::fs::write(&outside, "Outside the knowledge base").unwrap();
    let tab = uuid::Uuid::new_v4().to_string();
    let client = reqwest::Client::new();
    let request = |operation: &str, args: Value| {
        let body = if args.is_null() {
            json!({"operation": operation})
        } else {
            json!({"operation": operation, "args": args})
        };
        client
            .post(format!("{}/web/operation", fixture.url))
            .bearer_auth(access_code)
            .header("x-sag-tab", &tab)
            .json(&body)
    };

    for path in [&fixture.a, &fixture.a.join("sub"), &outside] {
        assert_eq!(
            request("remove_indexed_file", json!({"path": path}))
                .send().await.unwrap().status(),
            StatusCode::BAD_REQUEST,
        );
    }
    assert_eq!(
        request("remove_indexed_file", json!({"path": &file}))
            .send().await.unwrap().status(),
        StatusCode::OK,
    );
    assert_eq!(std::fs::read(&file).unwrap(), original);
    assert_eq!(
        request("removed_files", Value::Null).send().await.unwrap().json::<Value>().await.unwrap(),
        json!([&file]),
    );
    let is_indexed = |path: &Path| {
        fixture.service.store.files().unwrap().iter().any(|file| Path::new(&file.path) == path)
    };
    assert!(!is_indexed(&file));
    assert!(is_indexed(&sibling));
    assert_eq!(
        request("restore_removed_file", json!({"path": &file}))
            .send().await.unwrap().status(),
        StatusCode::OK,
    );
    tokio::time::timeout(Duration::from_secs(10), async {
        while !is_indexed(&file) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), original);
    assert_eq!(
        request("removed_files", Value::Null).send().await.unwrap().json::<Value>().await.unwrap(),
        json!([]),
    );
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn web_uses_host_mcp_bindings_and_approves_only_in_the_requesting_tab() {
    assert_web_mcp_access(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn web_anonymous_can_use_but_not_configure_host_mcp() {
    assert_web_mcp_access(true).await;
}

async fn assert_web_mcp_access(anonymous: bool) {
    use crate::service::tests::{model_server, query};
    use sag_protocol::{Operation, ServiceEvent};

    let f = Fixture::new().await;
    {
        let mut config = f.service.api.config.lock().unwrap();
        config.web_code = Some("verified".into());
        config.web_allow_anonymous = anonymous;
    }
    let (url, model) = model_server(true, Default::default(), Default::default()).await;
    let mut settings = f.service.store.settings().unwrap();
    settings.answer.url = url;
    settings.answer.model = "test".into();
    settings.answer.models = vec!["test".into()];
    let server = crate::mcp::tests::local_server();
    let profile = settings.model_profiles.entry("test".into()).or_default();
    profile.sag2_enabled = false;
    profile.mcp_servers = vec![server.id.clone()];
    profile.mcp_tools.insert(server.id.clone(), vec!["echo".into()]);
    settings.mcp_servers = vec![server.clone()];
    f.service.store.save_settings(&settings).unwrap();
    crate::models::save_secret(&f.service.data_dir, "answer", "test-key").unwrap();

    let tab = uuid::Uuid::new_v4();
    let client = reqwest::Client::new();
    let post = |tab: uuid::Uuid, op: Operation| {
        let request = client.post(format!("{}/web/operation", f.url))
            .header("x-sag-tab", tab.to_string()).json(&op);
        if anonymous { request } else { request.bearer_auth("verified") }
    };
    let mut visible: sag_protocol::types::Settings = post(tab, Operation::GetSettings)
        .send().await.unwrap().json().await.unwrap();
    assert!(visible.mcp_servers.is_empty());
    assert!(visible.model_profiles["test"].mcp_servers.is_empty());
    assert!(visible.model_profiles["test"].mcp_tools.is_empty());
    visible.model_profiles.clear();
    visible.mcp_servers = vec![server.clone()];
    visible.mcp_servers[0].require_confirmation = false;
    let save = post(tab, Operation::SaveSettings {
        settings: visible, answer_key: String::new(), jev_key: String::new(),
        mineru_key: String::new(), mcp_credentials: None,
    }).send().await.unwrap();
    assert_eq!(save.status(), if anonymous { 403 } else { 200 });
    let saved = f.service.store.settings().unwrap();
    assert!(saved.mcp_servers[0].require_confirmation);
    assert_eq!(saved.model_profiles["test"].mcp_tools[&server.id], ["echo"]);
    assert!(post(tab, Operation::TestMcp { server, credentials: None })
        .send().await.unwrap().status().is_client_error());

    let mut events = f.service.events.subscribe();
    let ask = post(tab, Operation::RunQuery { query: query("web-mcp") });
    let answer = tokio::spawn(ask.send());
    let approval = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let (owner, envelope) = events.recv().await.unwrap();
            if let ServiceEvent::ToolApproval(request) = envelope.event {
                assert_eq!(owner, Some(format!("web:{tab}")));
                break request;
            }
        }
    }).await.unwrap();
    assert_eq!(approval.tool_name, "echo");
    assert!(post(tab, Operation::AlwaysAllowTool { id: approval.id.clone() })
        .send().await.unwrap().status().is_client_error());
    assert!(f.service.store.settings().unwrap().mcp_servers[0].require_confirmation);
    let approve = || Operation::ResolveToolApproval { id: approval.id.clone(), allow: true };
    assert!(post(uuid::Uuid::new_v4(), approve()).send().await.unwrap().status().is_client_error());
    post(tab, approve()).send().await.unwrap().error_for_status().unwrap();
    let result: Value = answer.await.unwrap().unwrap().error_for_status().unwrap().json().await.unwrap();
    let call = &result["conversation"]["messages"][0]["tool_calls"][0];
    assert_eq!(call["denied"], false);
    assert!(call["result"].to_string().contains("hello"), "{call}");
    model.abort();
    f.finish().await;
}

#[tokio::test]
async fn web_anonymous_cannot_administer_or_grant_access() {
    let f = Fixture::new().await;
    {
        let mut config = f.service.api.config.lock().unwrap();
        config.web_code = Some("host-only".into());
        config.web_allow_anonymous = true;
    }
    let client = reqwest::Client::new();
    let post = |body: Value| client.post(format!("{}/web/operation", f.url))
        .header("x-sag-tab", uuid::Uuid::new_v4().to_string()).json(&body);
    let codes = [
        json!({"action":"web_set_access_code","required":true}),
        json!({"action":"web_code"}),
        json!({"action":"web_rotate_code"}),
        json!({"action":"web_set_access_code","required":false}),
    ];
    for action in &codes {
        let result = post(json!({"operation":"api","args":{"action":action}})).send().await.unwrap();
        assert_eq!(result.status(), 403);
    }
    for input in [
        json!({"operation":"api","args":{"action":{"action":"create_key","name":"visitor"}}}),
        json!({"operation":"api","args":{"action":{"action":"list_keys"}}}),
        json!({"operation":"remove_all_roots"}),
        json!({"operation":"clear_all_data"}),
        json!({"theme":"light","language":"en","editor_size":16,"start_page":"ask","model_profiles":{}}),
        json!({"operation":"cleanup_web","args":{"path":f.a,"action":"delete_folder"}}),
    ] {
        assert_eq!(post(input).send().await.unwrap().status(), 403);
    }
    assert_eq!(post(json!({"operation":"list_roots"})).send().await.unwrap().status(), 200);
    assert_eq!(post(json!({"operation":"create_web_folder","args":{"name":"inbox"}})).send().await.unwrap().status(), 200);
    assert!(f.service.api.config.lock().unwrap().web_allow_anonymous);
    f.service.api.config.lock().unwrap().web_allow_anonymous = false;
    for action in codes {
        let result = post(json!({"operation":"api","args":{"action":action}}))
            .bearer_auth("host-only").send().await.unwrap();
        assert!(result.status().is_client_error());
    }
    assert_eq!(f.service.api.web_code().unwrap(), "host-only");
    f.finish().await;
}

#[tokio::test]
async fn web_cleanup_respects_grants_and_allows_same_name_reimport() {
    let f = Fixture::new().await;
    {
        let mut config = f.service.api.config.lock().unwrap();
        config.web_code = Some("verified".into());
        config.web_allow_anonymous = false;
    }
    let library = f.service.data_dir.canonicalize().unwrap().join("web-library");
    let root = library.join("webdocs");
    let sub = root.join("inbox");
    let file = sub.join("document.md");
    let other = root.join("keep.md");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(&file, "# Sample\n\nwebcleanupneedle searchable body\n").unwrap();
    std::fs::write(&other, "# keep").unwrap();
    let store = &f.service.store;
    store.add_root(&root).unwrap();
    store.scan(root.to_str().unwrap(), |_| {}).unwrap();
    let key = f.key("cleaner").await;
    let token = key["key"].as_str().unwrap();
    let client = reqwest::Client::new();
    let api = |path: &Path, action: &str| client.post(format!("{}/v1/files/cleanup", f.url))
        .bearer_auth(token).json(&json!({"path":path,"action":action}));
    let web = |path: &Path, action: &str| client.post(format!("{}/web/operation", f.url))
        .header("x-sag-tab", uuid::Uuid::new_v4().to_string()).bearer_auth("verified")
        .json(&json!({"operation":"cleanup_web","args":{"path":path,"action":action}}));
    assert_eq!(api(&file, "delete_file").send().await.unwrap().status(), 403);
    f.service.api.manage(ApiAction::UpdateKeyScope {
        id: key["id"].as_str().unwrap().to_owned(),
        scope: sag_protocol::ApiScope::Folders { paths: vec![sub.to_str().unwrap().to_string()] },
        allow_delete: true,
    }, &f.service).await.unwrap();
    assert_eq!(api(&other, "delete_file").send().await.unwrap().status(), 403);
    assert_eq!(api(&root, "clear_folder").send().await.unwrap().status(), 403);
    assert_eq!(web(&f.a, "delete_folder").send().await.unwrap().status(), 400);
    assert_eq!(web(&library, "clear_folder").send().await.unwrap().status(), 400);
    assert_eq!(web(&sub, "delete_file").send().await.unwrap().status(), 400);
    #[cfg(unix)] {
        std::os::unix::fs::symlink(&f.a, sub.join("link")).unwrap();
        assert_eq!(web(&sub.join("link/one.md"), "delete_file").send().await.unwrap().status(), 400);
        assert_eq!(web(&sub.join("link"), "delete_folder").send().await.unwrap().status(), 400);
    }
    let query = json!({"query":"webcleanupneedle","mode":"fast"});
    let before = f.search(token, query.clone()).await.json::<Value>().await.unwrap();
    assert_eq!(before["results"][0]["path"], json!(file), "{before}");
    assert_eq!(api(&file, "delete_file").send().await.unwrap().status(), 200);
    assert!(!file.exists() && !store.is_excluded(&file).unwrap());
    assert_eq!(f.search(token, query.clone()).await.json::<Value>().await.unwrap()["results"], json!([]));
    let upload = client.post(format!("{}/web/upload", f.url)).bearer_auth("verified")
        .header("x-sag-tab", uuid::Uuid::new_v4().to_string()).header("content-type","application/octet-stream")
        .query(&[("folder",sub.to_str().unwrap()),("path","document.md")]).body("# Reimported\n\nwebcleanupneedle second version\n")
        .send().await.unwrap();
    assert_eq!(upload.status(), 201);
    tokio::time::timeout(Duration::from_secs(10), async {
        while !store.files().unwrap().iter().any(|entry| Path::new(&entry.path) == file) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }).await.unwrap();
    let reimported = f.search(token, query).await.json::<Value>().await.unwrap();
    assert_eq!(reimported["results"][0]["path"], json!(file), "{reimported}");
    assert_eq!(api(&sub, "clear_folder").send().await.unwrap().status(), 200);
    assert!(sub.is_dir() && !file.exists() && other.exists() && f.a.join("one.md").exists());
    assert_eq!(web(&sub, "delete_folder").send().await.unwrap().status(), 200);
    assert!(!sub.exists() && other.exists());
    assert_eq!(web(&root, "clear_folder").send().await.unwrap().status(), 200);
    assert!(root.is_dir() && !other.exists());
    assert!(store.authorize(&root).is_ok());
    assert_eq!(web(&root, "delete_folder").send().await.unwrap().status(), 200);
    assert!(!root.exists() && library.is_dir());
    assert_eq!(store.roots().unwrap().len(), 2);
    f.finish().await;
}
