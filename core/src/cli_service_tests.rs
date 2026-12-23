use super::*;
use serde_json::{json, Value};

fn fixture() -> (tempfile::TempDir, Arc<CliService>, PathBuf) {
    let (dir, service, root, rx) = fixture_with_queue();
    let store = service.store.clone();
    std::thread::spawn(move || {
        for request in rx { crate::indexer::apply_request(&store, request, |_| {}).unwrap(); }
    });
    (dir, service, root)
}
fn fixture_with_queue() -> (tempfile::TempDir, Arc<CliService>, PathBuf, std::sync::mpsc::Receiver<crate::indexer::IndexRequest>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("项目 ' quoted");
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("session.rs"),
        "// 中文说明\r\nfn authenticate() {\r\n    validate_permission();\r\n}\r\n",
    )
    .unwrap();
    let root = root.canonicalize().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("test.sqlite")).unwrap());
    let mut settings = store.settings().unwrap();
    settings.file_types.code = true;
    store.save_settings(&settings).unwrap();
    store.add_root(&root).unwrap();
    store.scan(root.to_str().unwrap(), |_| {}).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let add_store = store.clone();
    let add_root = Arc::new(move |path: &Path| crate::indexer::add_root(&add_store, &tx, path));
    let remove_store = store.clone();
    let remove_root = Arc::new(move |path: &Path| remove_store.remove_path(path));
    let service = CliService::start(
        store,
        dir.path().into(),
        lock_instance(dir.path()).unwrap(),
        add_root,
        remove_root,
    )
    .unwrap();
    (dir, service, root, rx)
}
async fn send(
    service: &CliService,
    path: &Path,
    command: Command,
    token: Option<&str>,
) -> Response {
    let endpoint: Endpoint =
        serde_json::from_slice(&fs::read(service.data.join("cli-endpoint.json")).unwrap()).unwrap();
    let mut stream = TcpStream::connect(("127.0.0.1", endpoint.port))
        .await
        .unwrap();
    let request = Request {
        protocol_version: VERSION,
        token: token.unwrap_or(&endpoint.token).into(),
        path: path.into(),
        command,
    };
    let mut bytes = serde_json::to_vec(&request).unwrap();
    bytes.push(b'\n');
    stream.write_all(&bytes).await.unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).await.unwrap();
    serde_json::from_str(&line).unwrap()
}
fn search(content: bool) -> Command {
    Command::Search { paths: vec![], exclude: vec![],
        query: "authenticate permission\n中文".into(),
        max_results: 10,
        content,
        timeout: 3,
        mode: SearchMode::Deep,
        max_hops: None,
    }
}

#[tokio::test]
async fn check_and_list_report_pending_indexes_and_disabled_access_without_models() {
    let (_dir, service, root) = fixture();
    service.store.connection().execute("UPDATE roots SET status='indexing'", []).unwrap();
    service.configure(Access { enabled: false }).unwrap();
    match send(&service, &root, Command::Check, None).await {
        Response::Checked(output) => {
            assert_eq!(output.coverage, IndexCoverage::Included);
            assert!(!output.index_ready);
            assert!(!output.enabled);
            assert_eq!(output.indexed_files, 1);
            assert_eq!(output.roots[0].status, "indexing");
        }
        response => panic!("{response:?}"),
    }
    match send(&service, &root, Command::List, None).await {
        Response::Roots(roots) => {
            assert_eq!(roots.len(), 1);
            assert_eq!(roots[0].path, root.to_str().unwrap());
            assert_eq!(roots[0].count, 1);
        }
        response => panic!("{response:?}"),
    }
}

#[tokio::test]
async fn cli_add_reports_watch_quota_without_suggesting_a_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("notes");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("one.md"), "searchable watch quota fixture").unwrap();
    let folder = folder.canonicalize().unwrap();
    let store = Arc::new(Store::open(&dir.path().join("sag.sqlite")).unwrap());
    let add_store = store.clone();
    let remove_store = store.clone();
    let service = CliService::shared(
        store, Arc::new(ModelHttp::default()), dir.path().into(),
        Arc::new(move |path| {
            let root = add_store.add_root(path)?;
            add_store.set_watch_error(&root, Some(&notify::Error::new(notify::ErrorKind::MaxFilesWatch)))?;
            add_store.scan_basic(&root, |_| {})?;
            Ok(root)
        }),
        Arc::new(move |path| remove_store.remove_path(path)),
    ).unwrap();
    let cancel = CancellationToken::new();
    let message = service.handle(folder.clone(), Command::Add, cancel.clone()).await.unwrap_err().to_string();
    assert!(message.contains("sysctl fs.inotify.max_user_watches"));
    assert!(!message.contains("重建索引"));
    let search_error = service.handle(folder.clone(), search(false), cancel.clone()).await.unwrap_err().to_string();
    assert!(search_error.contains("JEV 未配置"), "{search_error}");
    let Response::Checked(status) = service.handle(folder, Command::Check, cancel).await.unwrap() else {
        panic!("expected CLI check status");
    };
    assert_eq!(status.indexed_files, 1);
    assert!(status.index_ready);
    assert!(status.roots[0].error.as_ref().unwrap().contains("重启 SAG 后台服务"));
}

#[tokio::test]
async fn status_contains_only_service_configuration_and_does_not_require_a_directory() {
    let (_dir, service, root) = fixture();
    let expected = json!({
        "protocol_version": VERSION,
        "connected": true,
        "enabled": true,
        "jev_configured": false,
    });
    for path in [&root, &root.join("not-created")] {
        let Response::Status(status) = send(&service, path, Command::Status, None).await else {
            panic!("status failed");
        };
        assert_eq!(serde_json::to_value(status).unwrap(), expected);
    }
}

#[tokio::test]
async fn local_matching_socket_needs_no_model_and_keeps_access_checks() {
    let (_dir, service, root) = fixture();
    let command = || Command::Match(MatchRequest { paths: vec![],
        patterns: vec![ r"^fn auth.*\(\) \{$".into()], mode: MatchMode::Regex,
        max_results: Some(10), content: true, timeout: 3, options: MatchOptions::default(),
    });
    match send(&service, &root, command(), None).await {
        Response::Matches(output) => {
            assert_eq!(output.results.len(), 1);
            assert_eq!(output.results[0].start_line, 2);
            assert_eq!(output.results[0].content.as_deref(), Some("fn authenticate() {"));
        }
        r => panic!("{r:?}"),
    }
    match send(&service, &root, command(), Some("wrong-token")).await {
        Response::Error(error) => assert!(error.contains("令牌")),
        r => panic!("{r:?}"),
    }
    service.configure(Access { enabled: false }).unwrap();
    match send(&service, &root, command(), None).await {
        Response::Error(error) => assert!(error.contains("未启用")),
        r => panic!("{r:?}"),
    }
}

#[tokio::test]
async fn converted_sources_are_counted_and_matched_within_their_source_scope() {
    let (dir, service, root) = fixture();
    let mut settings = service.store.settings().unwrap();
    settings.conversion_storage = sag_protocol::types::ConversionStorage::Library;
    service.store.save_settings(&settings).unwrap();
    let case = root.join("case");
    fs::create_dir_all(case.join("subdir")).unwrap();
    fs::create_dir_all(case.join("ignored")).unwrap();
    fs::create_dir(root.join("case2")).unwrap();
    fs::write(case.join(".sagignore"), "ignored/\n").unwrap();
    fs::write(case.join("subdir/example.csv"), "name,value\nindexed-sentinel-7f3c,1\n").unwrap();
    fs::write(case.join("ignored/example.csv"), "name,value\nindexed-sentinel-7f3c,2\n").unwrap();
    fs::write(root.join("case2/example.csv"), "name,value\nindexed-sentinel-7f3c,3\n").unwrap();
    service.store.scan(root.to_str().unwrap(), |_| {}).unwrap();
    let other = dir.path().join("other");
    fs::create_dir_all(other.join("case/subdir")).unwrap();
    fs::write(other.join("case/subdir/example.csv"), "name,value\nindexed-sentinel-7f3c,4\n").unwrap();
    let other = service.store.add_root(&other.canonicalize().unwrap()).unwrap();
    service.store.scan(&other, |_| {}).unwrap();

    let count = |path: PathBuf| {
        let service = service.clone();
        async move {
            let Response::Checked(check) = send(&service, &path, Command::Check, None).await else { panic!("check failed") };
            check.indexed_files
        }
    };
    let search = |path: PathBuf, pattern: &str, mode: MatchMode| {
        let service = service.clone();
        let command = Command::Match(MatchRequest { paths: vec![],
            patterns: vec![pattern.into()], mode,
            max_results: Some(10), content: true, timeout: 3, options: MatchOptions::default(),
        });
        async move {
            match send(&service, &path, command, None).await {
                Response::Matches(output) => output.results,
                r => panic!("{r:?}"),
            }
        }
    };
    let matches = |path: PathBuf| {
        let found = search(path, "indexed-sentinel-7f3c", MatchMode::Fixed);
        async move { found.await.into_iter().map(|result| result.path).collect::<Vec<_>>() }
    };
    assert_eq!(count(case.clone()).await, 1);
    assert_eq!(count(case.join("subdir")).await, 1);
    assert_eq!(count(root.join("case2")).await, 1);
    assert_eq!(count(root.clone()).await, 3);
    assert_eq!(matches(case.clone()).await, ["./subdir/example.csv"]);
    let regex = search(case.clone(), r"indexed-sentinel-[0-9a-f]{4}\b", MatchMode::Regex).await;
    assert_eq!(regex.len(), 1);
    assert_eq!(Path::new(&regex[0].absolute_path), PathBuf::from(service.store.document(&case.join("subdir/example.csv")).unwrap().path));
    assert_eq!(matches(root.clone()).await, ["./case/subdir/example.csv", "./case2/example.csv"]);
    let mut settings = service.store.settings().unwrap();
    settings.show_hidden = true;
    service.store.save_settings(&settings).unwrap();
    assert_eq!(matches(root.clone()).await, ["./case/subdir/example.csv", "./case2/example.csv"]);
    assert_eq!(matches(root.join(".sag-converted/case")).await, ["./subdir/example.csv.md"]);

    service.store.connection().execute(
        "UPDATE conversions SET valid=0 WHERE source=?",
        [root.join("case2/example.csv").to_str().unwrap()],
    ).unwrap();
    assert_eq!(count(root.join("case2")).await, 0);
    assert!(matches(root.join("case2")).await.is_empty());

    service.store.remove_path(&case.join("subdir")).unwrap();
    assert_eq!(count(case.clone()).await, 0);
    assert!(matches(root.clone()).await.is_empty());
}

#[tokio::test]
async fn socket_status_reports_disabled_and_search_uses_automatic_scope() {
    let (dir, service, root) = fixture();
    service.configure(Access { enabled: false }).unwrap();
    match send(&service, &root, Command::Status, None).await {
        Response::Status(s) => {
            assert!(!s.enabled);
            assert!(!s.jev_configured)
        }
        r => panic!("{r:?}"),
    }
    match send(&service, &root, search(false), None).await {
        Response::Error(e) => assert!(e.contains("未启用")),
        r => panic!("{r:?}"),
    }
    service
        .configure(Access {
            enabled: true
        })
        .unwrap();
    match send(&service, &root, search(false), Some("incorrect")).await {
        Response::Error(e) => assert!(e.contains("令牌")),
        r => panic!("{r:?}"),
    }
    let unindexed = dir.path().join("unindexed");
    fs::create_dir(&unindexed).unwrap();
    match send(&service, &unindexed, search(false), None).await {
        Response::Error(e) => assert!(e.contains("文件夹")),
        r => panic!("{r:?}"),
    }
    match send(&service, &root, search(false), None).await {
        Response::Error(e) => assert!(e.contains("JEV 未配置")),
        r => panic!("{r:?}"),
    }
    assert!(lock_instance(dir.path()).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(dir.path().join("cli-endpoint.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    service.shutdown();
    assert!(!dir.path().join("cli-endpoint.json").exists());
}

async fn model_request(stream: &mut TcpStream) -> Value {
    let mut read = BufReader::new(stream);
    let mut length = 0;
    loop {
        let mut line = String::new();
        read.read_line(&mut line).await.unwrap();
        if line == "\r\n" {
            break;
        }
        if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse::<usize>().unwrap();
        }
    }
    let mut body = vec![0; length];
    read.read_exact(&mut body).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}
#[tokio::test]
async fn twenty_searches_reach_the_model_before_any_response_returns() {
    let (_dir, service, root) = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut settings = service.store.settings().unwrap();
    settings.jev.url = format!("http://{}/decisions", listener.local_addr().unwrap());
    settings.retrieval.max_hops = 0;
    service.store.save_settings(&settings).unwrap();
    models::save_secret(&service.data, "jev", "test-only").unwrap();
    let mut clients = vec![];
    for _ in 0..20 {
        let service = service.clone();
        let root = root.clone();
        clients.push(tokio::spawn(async move { send(&service, &root, search(true), None).await }));
    }
    let mut requests = vec![];
    for _ in 0..20 {
        let (mut stream, _) = tokio::time::timeout(Duration::from_secs(2), listener.accept()).await
            .expect("all twenty searches must run before a model response is released").unwrap();
        let payload = model_request(&mut stream).await;
        requests.push((stream, payload));
    }
    for (mut stream, payload) in requests {
        let answers: serde_json::Map<String, Value> = payload["questions"].as_object().unwrap()
            .keys().map(|key| (key.clone(), json!({"type":"noul","noul":0.9}))).collect();
        let body = json!({"answers":answers}).to_string();
        stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
    }
    for client in clients {
        let Response::Search(output) = client.await.unwrap() else { panic!("search failed") };
        assert_eq!(output.results.len(), 1);
        assert!(output.results[0].content.as_deref().unwrap().contains("validate_permission"));
    }
    service.shutdown();
}
#[tokio::test]
async fn search_exclude_never_sends_excluded_passages_to_jev() {
    let (_dir, service, root) = fixture();
    fs::create_dir(root.join("archive")).unwrap();
    fs::write(root.join("archive/private.rs"), "authenticate permission private_excluded_marker").unwrap();
    service.store.scan(root.to_str().unwrap(), |_| {}).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut settings = service.store.settings().unwrap();
    settings.jev.url = format!("http://{}/decisions", listener.local_addr().unwrap());
    settings.retrieval.max_hops = 0;
    service.store.save_settings(&settings).unwrap();
    models::save_secret(&service.data, "jev", "fixture-only").unwrap();
    let target = service.clone(); let scope = root.clone();
    let search = tokio::spawn(async move { send(&target, &scope, Command::Search { paths: vec![], exclude: vec!["archive/**".into()], query:"authenticate permission".into(), max_results:10, content:true, timeout:5, mode: SearchMode::Deep, max_hops: None }, None).await });
    let (mut stream, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await.unwrap().unwrap();
    let payload = model_request(&mut stream).await;
    assert!(!payload.to_string().contains("private_excluded_marker"));
    let answers: serde_json::Map<String,Value> = payload["questions"].as_object().unwrap().keys().map(|key|(key.clone(),json!({"type":"noul","noul":0.9}))).collect();
    let body = json!({"answers":answers}).to_string();
    stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
    let Response::Search(result) = search.await.unwrap() else {panic!("search failed")};
    assert!(result.results.iter().all(|r| !r.path.contains("archive")));
    let Response::Search(empty) = send(&service,&root,Command::Search {paths:vec![],exclude:vec!["**".into()],query:"authenticate".into(),max_results:10,content:true,timeout:5,mode:SearchMode::Deep,max_hops:None},None).await else {panic!("empty search failed")};
    assert!(empty.results.is_empty());
    service.shutdown();
}
#[tokio::test]
async fn standalone_search_rechecks_access_changed_by_another_core() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("session.txt"), "Session authentication checks permissions.").unwrap();
    let service = CliService::local(dir.path().into()).unwrap();
    let registered = service.store.add_root(&root).unwrap();
    service.store.scan(&registered, |_| {}).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut settings = service.store.settings().unwrap();
    settings.jev.url = format!("http://{}/decisions", listener.local_addr().unwrap());
    settings.retrieval.max_hops = 0;
    service.store.save_settings(&settings).unwrap();
    models::save_secret(dir.path(), "jev", "test-only").unwrap();
    let task = tokio::spawn(async move { service.run_local(root, Command::Search { paths: vec![], exclude: vec![],
        query: "How does session authentication check permissions?".into(),
        max_results: 1, content: true, timeout: 3, mode: SearchMode::Deep, max_hops: None,
    }, CancellationToken::new()).await });
    let (mut stream, _) = listener.accept().await.unwrap();
    let payload = model_request(&mut stream).await;
    let other = CliService::local(dir.path().into()).unwrap();
    other.configure(Access { enabled: false }).unwrap();
    drop(other);
    let answers: serde_json::Map<String, Value> = payload["questions"].as_object().unwrap().keys()
        .map(|key| (key.clone(), json!({"type":"noul","noul":0.9}))).collect();
    let body = json!({"answers":answers}).to_string();
    stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
    assert!(task.await.unwrap().unwrap_err().to_string().contains("未启用"));
}
#[tokio::test]
async fn semantic_limit_keeps_every_source_span_of_selected_evidence() {
    let (_dir, service, root) = fixture();
    fs::remove_file(root.join("session.rs")).unwrap();
    fs::write(root.join("session.md"), "Session access requires a valid account.\n\nAuthentication checks permission.\n\nAccess denied returns an error.\n").unwrap();
    service.store.scan(root.to_str().unwrap(), |_| {}).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut settings = service.store.settings().unwrap();
    settings.jev.url = format!("http://{}/decisions", listener.local_addr().unwrap());
    settings.retrieval.max_hops = 0;
    service.store.save_settings(&settings).unwrap();
    models::save_secret(&service.data, "jev", "test-only").unwrap();
    service.configure(Access { enabled: true }).unwrap();
    let model = tokio::spawn(async move {
        // The second identical query (differing only in `content`) hits the versioned JEV cache.
        let (mut stream, _) = listener.accept().await.unwrap();
        let payload = model_request(&mut stream).await;
        let answers: serde_json::Map<String, Value> = payload["questions"].as_object().unwrap()
            .keys().map(|key| (key.clone(), json!({"type":"noul","noul":0.9}))).collect();
        let body = json!({"answers":answers}).to_string();
        stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
    });
    for content in [true, false] {
        let response = send(&service, &root, Command::Search { paths: vec![], exclude: vec![],
            query: "How does session authentication check permission and report denied access?".into(),
            max_results: 1, content, timeout: 3, mode: SearchMode::Deep, max_hops: None,
        }, None).await;
        let Response::Search(output) = response else { panic!("{response:?}") };
        assert!(!output.truncated);
        assert_eq!(output.results.iter().map(|r| (r.start_line, r.end_line)).collect::<Vec<_>>(), vec![(1, 1), (3, 3), (5, 5)]);
        assert!(output.results.iter().all(|r| r.path == "./session.md"));
        let passages = output.results.iter().map(|r| r.content.as_deref()).collect::<Vec<_>>();
        assert_eq!(passages, if content {
            vec![Some("Session access requires a valid account."), Some("Authentication checks permission."), Some("Access denied returns an error.")]
        } else { vec![None, None, None] });
    }
    model.await.unwrap();
    service.shutdown();
}
#[tokio::test]
async fn semantic_results_keep_headings_without_repeating_overlap() {
    let (dir, service, root) = fixture();
    fs::remove_file(root.join("session.rs")).unwrap();
    let body = (0..12).map(|i| format!("Session marker-{i:02} requires permission. {} End-{i:02}.", "Production policy applies. ".repeat(5))).collect::<Vec<_>>().join("\n\n");
    fs::write(root.join("session.md"), format!("# Deploy\n## Production\n{body}")).unwrap();
    service.store.scan(root.to_str().unwrap(), |_| {}).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut settings = service.store.settings().unwrap();
    settings.jev.url = format!("http://{}/decisions", listener.local_addr().unwrap());
    settings.retrieval.max_hops = 0;
    service.store.save_settings(&settings).unwrap();
    models::save_secret(dir.path(), "jev", "test-only").unwrap();
    let model = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let payload = model_request(&mut stream).await;
        assert!(payload["questions"].as_object().unwrap().values().all(|q| q["instructions"]["candidate_heading"] == "Deploy / Production"));
        let answers: serde_json::Map<String, Value> = payload["questions"].as_object().unwrap().keys().map(|key| (key.clone(), json!({"type":"noul","noul":0.9}))).collect();
        let body = json!({"answers":answers}).to_string();
        stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
    });
    let Response::Search(output) = send(&service, &root, Command::Search { paths: vec![], exclude: vec![],query:"Session production permission".into(),max_results:100,content:true,timeout:3,mode:SearchMode::Deep,max_hops:None}, None).await else { panic!("search failed") };
    model.await.unwrap();
    assert!(output.results.iter().all(|r| r.heading == "Deploy / Production" && r.path == "./session.md"));
    let shown = output.results.iter().map(|r| r.content.as_deref().unwrap()).collect::<Vec<_>>().join("\n");
    for i in 0..12 { assert_eq!(shown.matches(&format!("End-{i:02}.")).count(), 1, "overlapping source was repeated"); }
    service.shutdown();
}

#[tokio::test]
async fn parent_scope_search_reuses_retrieval_and_returns_exact_crlf_passage() {
    let (_dir, service, root) = fixture();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("outside.rs"), "fn authenticate() { validate_permission(); }").unwrap();
    let outside_root = service.store.add_root(outside.path()).unwrap();
    service.store.scan(&outside_root, |_| {}).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut settings = service.store.settings().unwrap();
    settings.jev.url = format!("http://{}/decisions", listener.local_addr().unwrap());
    settings.retrieval.max_hops = 0;
    service.store.save_settings(&settings).unwrap();
    models::save_secret(&service.data, "jev", "test-only").unwrap();
    service
        .configure(Access {
            enabled: true
        })
        .unwrap();
    let model = tokio::spawn(async move {
        // Second identical query reuses the versioned JEV cache while re-hydrating exact CRLF passages.
        let (mut stream, _) = listener.accept().await.unwrap();
        let payload = model_request(&mut stream).await;
        let answers: serde_json::Map<String, Value> = payload["questions"]
            .as_object()
            .unwrap()
            .keys()
            .map(|key| (key.clone(), json!({"type":"noul","noul":0.9})))
            .collect();
        let body = json!({"answers":answers}).to_string();
        stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
    });
    let plain = send(&service, root.parent().unwrap(), search(false), None).await;
    let content = send(&service, root.parent().unwrap(), search(true), None).await;
    let (Response::Search(a), Response::Search(b)) = (plain, content) else {
        panic!("search failed")
    };
    assert!(!a.results.is_empty());
    assert!(a.results.iter().all(|item| Path::new(&item.absolute_path).starts_with(&root)));
    assert_eq!(a.results.len(), b.results.len());
    for (a, b) in a.results.iter().zip(&b.results) {
        assert_eq!(
            (&a.absolute_path, a.start_line, a.end_line),
            (&b.absolute_path, b.start_line, b.end_line)
        );
        assert!(a.content.is_none());
        let file = fs::read_to_string(&b.absolute_path).unwrap();
        let expected = file
            .lines()
            .skip(b.start_line - 1)
            .take(b.end_line - b.start_line + 1)
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            b.content.as_ref().unwrap().replace("\r\n", "\n").trim_end(),
            expected
        );
    }
    model.await.unwrap();
}
#[tokio::test]
async fn disconnect_and_timeout_only_cancel_their_own_parallel_queries() {
    let (_dir, service, root) = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut settings = service.store.settings().unwrap();
    settings.jev.url = format!("http://{}/decisions", listener.local_addr().unwrap());
    service.store.save_settings(&settings).unwrap();
    models::save_secret(&service.data, "jev", "test-only").unwrap();
    service
        .configure(Access {
            enabled: true
        })
        .unwrap();
    let endpoint: Endpoint =
        serde_json::from_slice(&fs::read(service.data.join("cli-endpoint.json")).unwrap()).unwrap();
    let mut cli = TcpStream::connect(("127.0.0.1", endpoint.port))
        .await
        .unwrap();
    let request = Request {
        protocol_version: VERSION,
        token: endpoint.token,
        path: root.clone(),
        command: search(true),
    };
    cli.write_all(format!("{}\n", serde_json::to_string(&request).unwrap()).as_bytes())
        .await
        .unwrap();
    let (mut remote, _) = listener.accept().await.unwrap();
    model_request(&mut remote).await;
    let peer_service = service.clone();
    let peer_root = root.clone();
    let peer = tokio::spawn(async move { send(&peer_service, &peer_root, search(true), None).await });
    let (mut peer_remote, _) = tokio::time::timeout(Duration::from_secs(1), listener.accept()).await.unwrap().unwrap();
    let peer_payload = model_request(&mut peer_remote).await;
    drop(cli);
    let mut eof = [0];
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), remote.read(&mut eof))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    let answers: serde_json::Map<String, Value> = peer_payload["questions"].as_object().unwrap().keys()
        .map(|key| (key.clone(), json!({"type":"noul","noul":0.9}))).collect();
    let body = json!({"answers":answers}).to_string();
    peer_remote.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
    assert!(matches!(peer.await.unwrap(), Response::Search(_)));
    let cli = send(
        &service,
        &root,
        Command::Search { paths: vec![], exclude: vec![],
            query: "authenticate".into(),
            max_results: 10,
            content: false,
            timeout: 1,
            mode: SearchMode::Deep,
            max_hops: None,
        },
        None,
    );
    let response = cli.await;
    match response {
        Response::Error(e) => assert!(e.contains("超时")),
        r => panic!("{r:?}"),
    }
}

#[cfg(unix)]
#[tokio::test]
async fn symlink_escape_and_oversized_requests_are_rejected() {
    let (dir, service, root) = fixture();
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("escape")).unwrap();
    service
        .configure(Access {
            enabled: true
        })
        .unwrap();
    match send(&service, &root.join("escape"), search(false), None).await {
        Response::Error(e) => assert!(e.contains("文件夹")),
        r => panic!("{r:?}"),
    }
    let endpoint: Endpoint =
        serde_json::from_slice(&fs::read(service.data.join("cli-endpoint.json")).unwrap()).unwrap();
    let mut stream = TcpStream::connect(("127.0.0.1", endpoint.port))
        .await
        .unwrap();
    stream
        .write_all(&vec![b'x'; MAX_REQUEST as usize + 1])
        .await
        .unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).await.unwrap();
    match serde_json::from_str::<Response>(&line).unwrap() {
        Response::Error(e) => assert!(e.contains("长度上限")),
        r => panic!("{r:?}"),
    }
}

#[tokio::test]
async fn removing_a_root_removes_it_from_automatic_scope() {
    let (_dir, service, root) = fixture();
    let path = root.to_str().unwrap();
    service
        .configure(Access {
            enabled: true
        })
        .unwrap();
    let child = root.join("nested");
    fs::create_dir(&child).unwrap();
    service.configure(Access { enabled: true }).unwrap();
    service.store.remove_root(path).unwrap();
    assert_eq!(service.check(&root).unwrap().coverage, IndexCoverage::None);
    service.configure(Access { enabled: false }).unwrap();
    assert!(!service.access().enabled);
}

#[tokio::test]
async fn saturated_connections_do_not_stop_the_listener() {
    let (_dir, service, root) = fixture();
    let endpoint: Endpoint =
        serde_json::from_slice(&fs::read(service.data.join("cli-endpoint.json")).unwrap()).unwrap();
    let mut occupied = vec![];
    for _ in 0..20 {
        occupied.push(
            TcpStream::connect(("127.0.0.1", endpoint.port))
                .await
                .unwrap(),
        );
    }
    for _ in 0..10 {
        let stream = TcpStream::connect(("127.0.0.1", endpoint.port))
            .await
            .unwrap();
        drop(stream);
    }
    drop(occupied);
    // Closing idle clients lets their handlers release the slots before a status request.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let reply = send(&service, &root, Command::Status, None).await;
    assert!(matches!(reply, Response::Status(_)), "{reply:?}");
}

#[tokio::test]
async fn add_registers_indexes_and_enables_discovery() {
    let (dir, service, root) = fixture();
    let new = dir.path().join("新项目");
    fs::create_dir(&new).unwrap();
    let new = new.canonicalize().unwrap();
    fs::write(new.join("notes.md"), "# 新项目\n索引内容").unwrap();
    service.configure(Access { enabled:false }).unwrap();
    assert!(matches!(send(&service,&new,Command::Add,None).await,Response::Error(_)));
    assert!(!service.store.roots().unwrap().iter().any(|r| Path::new(&r.path)==new));
    service.configure(Access { enabled:true }).unwrap();
    assert!(matches!(send(&service,&new,Command::Add,Some("bad-token")).await,Response::Error(_)));
    assert!(!service.store.roots().unwrap().iter().any(|r| Path::new(&r.path)==new));
    assert!(matches!(send(&service,&new,Command::Add,None).await,Response::Added(_)));
    for _ in 0..100 {
        if service.index_ready(&new).unwrap() { break; }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(service.index_ready(&new).unwrap());
    assert!(service.store.document(&new.join("notes.md")).is_ok());
    assert_eq!(service.check(&new).unwrap().coverage, IndexCoverage::Included);
    assert!(matches!(send(&service,&new,Command::Add,None).await,Response::Added(_)));
    assert_eq!(service.store.roots().unwrap().iter().filter(|r| Path::new(&r.path)==new).count(),1);
    let child = root.join("子目录");
    fs::create_dir(&child).unwrap();
    assert!(matches!(send(&service,&child,Command::Add,None).await,Response::Added(_)));
    assert_eq!(service.check(&child).unwrap().coverage, IndexCoverage::Included);
    assert_eq!(service.check(&root).unwrap().coverage, IndexCoverage::Included);
    assert!(matches!(send(&service,&dir.path().join("missing"),Command::Add,None).await,Response::Error(_)));
}


#[tokio::test]
async fn offline_roots_do_not_block_add_or_disabling_cli() {
    let (dir, service, root, _queue) = fixture_with_queue();
    service.configure(Access { enabled: true }).unwrap();
    fs::rename(&root, root.with_file_name("moved")).unwrap();
    let new = dir.path().join("new");
    fs::create_dir(&new).unwrap();
    assert!(matches!(send(&service,&new,Command::Add,None).await,Response::Added(_)));
    assert_eq!(service.check(&new).unwrap().coverage, IndexCoverage::Included);
    let mut access = service.access();
    access.enabled = false;
    service.configure(access).unwrap();
    assert!(!service.access().enabled);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn parallel_adds_preserve_roots_and_queued_index_is_not_ready() {
    let (dir, service, existing, _queue) = fixture_with_queue();
    service.configure(Access { enabled: true }).unwrap();
    let Response::Added(existing_result) = send(&service,&existing,Command::Add,None).await else { panic!("add failed") };
    assert_eq!(existing_result.index_status,"pending");
    assert!(!service.index_ready(&existing).unwrap());
    let root = dir.path().join("outer");
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let child = root.join("child");
    fs::create_dir(&child).unwrap();
    let (a,b) = tokio::join!(send(&service,&root,Command::Add,None),send(&service,&child,Command::Add,None));
    for result in [a,b] {
        let Response::Added(output) = result else { panic!("add failed: {result:?}") };
        assert_eq!(output.index_status,"pending");
    }
    assert_eq!(service.check(&root).unwrap().coverage, IndexCoverage::Included);
    assert_eq!(service.check(&child).unwrap().coverage, IndexCoverage::Included);
    assert!(!service.index_ready(&root).unwrap());
}

#[tokio::test]
async fn new_install_is_enabled_and_parent_scope_discovers_indexed_children() {
    let (dir, service, root) = fixture();
    assert!(service.status().unwrap().enabled, "new users should not need to enable CLI");
    let check = service.check(dir.path()).unwrap();
    assert_eq!(check.coverage, IndexCoverage::Partial);
    assert!(check.index_ready, "a parent directory should discover indexed children");
    let unindexed = dir.path().join("unindexed");
    fs::create_dir(&unindexed).unwrap();
    assert_eq!(service.check(&unindexed).unwrap().coverage, IndexCoverage::None);
    assert_eq!(service.check(&root).unwrap().coverage, IndexCoverage::Included);
    service.configure(Access { enabled: false }).unwrap();
    assert!(matches!(send(&service,&root,search(false),None).await,Response::Error(_)));
}

#[tokio::test]
async fn remove_unregisters_only_the_requested_root_and_preserves_local_files() {
    let (dir, service, root, _queue) = fixture_with_queue();
    let original = fs::read(root.join("session.rs")).unwrap();
    let child = root.join("child");
    fs::create_dir(&child).unwrap();
    fs::write(child.join("notes.md"), b"keep nested file").unwrap();
    let other = dir.path().join("other");
    fs::create_dir(&other).unwrap();
    assert!(matches!(send(&service, &other, Command::Add, None).await, Response::Added(_)));

    service.configure(Access { enabled: false }).unwrap();
    assert!(matches!(send(&service, &root, Command::Remove, None).await, Response::Error(_)));
    service.configure(Access { enabled: true }).unwrap();
    assert!(matches!(send(&service, &root, Command::Remove, Some("bad-token")).await, Response::Error(_)));
    assert_eq!(service.check(&root).unwrap().coverage, IndexCoverage::Included);

    let Response::Removed { path } = send(&service, &root, Command::Remove, None).await else { panic!("remove failed") };
    assert_eq!(path, root.to_str().unwrap());
    let Response::Checked(check) = send(&service, &root, Command::Check, None).await else { panic!("check failed") };
    assert_eq!(check.coverage, IndexCoverage::None);
    assert_eq!(service.check(&other).unwrap().coverage, IndexCoverage::Included);
    assert!(matches!(send(&service, &root, search(true), None).await, Response::Error(_)));
    assert_eq!(fs::read(root.join("session.rs")).unwrap(), original);
    assert_eq!(fs::read(child.join("notes.md")).unwrap(), b"keep nested file");
    assert!(matches!(send(&service, &root, Command::Remove, None).await, Response::Error(_)));
}

#[tokio::test]
async fn remove_accepts_an_offline_registered_path_and_keeps_moved_files() {
    let (dir, service, root, _queue) = fixture_with_queue();
    let moved = root.with_file_name("moved");
    let original = fs::read(root.join("session.rs")).unwrap();
    fs::rename(&root, &moved).unwrap();
    let Response::Removed { path } = send(&service, &root, Command::Remove, None).await else { panic!("offline remove failed") };
    assert_eq!(path, root.to_str().unwrap());
    let Response::Checked(check) = send(&service, dir.path(), Command::Check, None).await else { panic!("check failed") };
    assert_eq!(check.coverage, IndexCoverage::None);
    assert_eq!(fs::read(moved.join("session.rs")).unwrap(), original);
}

#[tokio::test]
async fn removed_subdirectory_stays_out_of_index_until_added_again() {
    let (dir, service, root, queue) = fixture_with_queue();
    let child = root.join("excluded");
    fs::create_dir(&child).unwrap();
    let file = child.join("notes.md");
    fs::write(&file, "subdirectory content").unwrap();
    assert!(matches!(send(&service, &child, Command::Add, None).await, Response::Added(_)));
    for request in queue.try_iter() { crate::indexer::apply_request(&service.store, request, |_| {}).unwrap(); }
    assert!(service.store.files().unwrap().iter().any(|item| item.path == file.to_str().unwrap()));

    assert!(matches!(send(&service, &child, Command::Remove, None).await, Response::Removed { .. }));
    assert_eq!(service.check(&child).unwrap().coverage, IndexCoverage::Excluded);
    assert_eq!(service.check(&root).unwrap().coverage, IndexCoverage::Included);
    assert!(!service.store.entries(&root, true).unwrap().iter().any(|item| item.path == child.to_str().unwrap()));
    assert!(service.store.directory_entries(&root, true, true).unwrap().iter().any(|item| item.directory && item.path == child.to_str().unwrap()));
    assert!(service.store.directory_entries(&child, true, true).is_err());
    assert!(service.store.document(&file).is_err());
    assert!(!service.store.files().unwrap().iter().any(|item| item.path == file.to_str().unwrap()));
    fs::write(&file, "changed local content").unwrap();
    assert!(matches!(send(&service, &root, Command::Add, None).await, Response::Added(_)));
    for request in queue.try_iter() { crate::indexer::apply_request(&service.store, request, |_| {}).unwrap(); }
    service.store.update_paths(root.to_str().unwrap(), &[file.clone(), child.clone()], |_| {}).unwrap();
    assert!(!service.store.files().unwrap().iter().any(|item| item.path == file.to_str().unwrap()));
    let reopened = Store::open(&dir.path().join("test.sqlite")).unwrap();
    assert!(reopened.document(&file).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "changed local content");

    assert!(matches!(send(&service, &child, Command::Add, None).await, Response::Added(_)));
    for request in queue.try_iter() { crate::indexer::apply_request(&service.store, request, |_| {}).unwrap(); }
    assert_eq!(service.check(&child).unwrap().coverage, IndexCoverage::Included);
    assert!(service.store.files().unwrap().iter().any(|item| item.path == file.to_str().unwrap()));
    assert_eq!(service.store.document(&file).unwrap().body, "changed local content");
}

#[tokio::test]
async fn project_ignore_files_control_initial_and_incremental_indexing() {
    let (_dir, service, root, queue) = fixture_with_queue();
    fs::create_dir(root.join("generated")).unwrap();
    fs::create_dir(root.join("nested")).unwrap();
    for name in ["drop.md", "drop-keep.md", "keep.secret.md", "internal.private.md", "generated/output.md", "nested/no.md", "nested/ok.md"] {
        fs::write(root.join(name), "ignore fixture content").unwrap();
    }
    fs::write(root.join(".gitignore"), "generated/\ndrop*.md\n!drop-keep.md\n*.secret.md\n").unwrap();
    fs::write(root.join(".sagignore"), "*.private.md\n!keep.secret.md\n").unwrap();
    fs::write(root.join("nested/.gitignore"), "*.md\n!ok.md\n").unwrap();
    assert!(matches!(send(&service, &root, Command::Add, None).await, Response::Added(_)));
    for request in queue.try_iter() { crate::indexer::apply_request(&service.store, request, |_| {}).unwrap(); }
    let paths: Vec<_> = service.store.files().unwrap().into_iter().map(|file| file.path).collect();
    for name in ["drop.md", "internal.private.md", "generated/output.md", "nested/no.md"] {
        assert!(!paths.contains(&root.join(name).to_str().unwrap().to_owned()), "{name} should be ignored");
    }
    for name in ["drop-keep.md", "keep.secret.md", "nested/ok.md"] {
        assert!(paths.contains(&root.join(name).to_str().unwrap().to_owned()), "{name} should be indexed");
    }
    fs::write(root.join("drop.md"), "modified ignored file").unwrap();
    service.store.update_paths(root.to_str().unwrap(), &[root.join("drop.md")], |_| {}).unwrap();
    assert!(!service.store.files().unwrap().iter().any(|file| file.path.ends_with("/drop.md")));
    assert_eq!(fs::read_to_string(root.join("drop.md")).unwrap(), "modified ignored file");
}

#[tokio::test]
async fn changing_ignore_files_reconciles_existing_index_and_restores_unignored_files() {
    let (_dir, service, root, queue) = fixture_with_queue();
    let file = root.join("changing.md");
    fs::write(&file, "content remains on disk").unwrap();
    send(&service, &root, Command::Add, None).await;
    for request in queue.try_iter() { crate::indexer::apply_request(&service.store, request, |_| {}).unwrap(); }
    assert!(service.store.files().unwrap().iter().any(|item| item.path == file.to_str().unwrap()));
    let rules = root.join(".sagignore");
    for (contents, present) in [(Some("changing.md\n"), false), (Some(""), true), (Some("changing.md\n"), false), (None, true)] {
        let event = if let Some(contents) = contents {
            fs::write(&rules, contents).unwrap();
            notify::Event::new(notify::EventKind::Modify(notify::event::ModifyKind::Any))
        } else {
            fs::remove_file(&rules).unwrap();
            notify::Event::new(notify::EventKind::Remove(notify::event::RemoveKind::File))
        }.add_path(rules.clone());
        for request in crate::indexer::event_requests(&event, &service.store.roots().unwrap(), &service.store.settings().unwrap()) {
            crate::indexer::apply_request(&service.store, request, |_| {}).unwrap();
        }
        assert_eq!(service.store.files().unwrap().iter().any(|item| item.path == file.to_str().unwrap()), present);
    }
    assert_eq!(fs::read_to_string(file).unwrap(), "content remains on disk");
}

#[tokio::test]
async fn malformed_ignore_rules_preserve_existing_index_and_report_the_error() {
    let (_dir, service, root, queue) = fixture_with_queue();
    let original: Vec<_> = service.store.files().unwrap().into_iter().map(|file| file.path).collect();
    let rules = root.join(".sagignore");
    fs::write(&rules, "[z-a]\n").unwrap();
    send(&service, &root, Command::Add, None).await;
    let error = crate::indexer::apply_request(&service.store, queue.try_iter().find(|request| matches!(request, crate::indexer::IndexRequest::Scan { .. })).unwrap(), |_| {}).unwrap_err();
    assert!(error.to_string().contains(".sagignore"), "{error}");
    assert!(!service.index_ready(&root).unwrap());
    let after: Vec<_> = service.store.files().unwrap().into_iter().map(|file| file.path).collect();
    assert_eq!(after, original);
    fs::write(&rules, "").unwrap();
    send(&service, &root, Command::Add, None).await;
    crate::indexer::apply_request(&service.store, queue.try_iter().find(|request| matches!(request, crate::indexer::IndexRequest::Scan { .. })).unwrap(), |_| {}).unwrap();
    assert!(service.index_ready(&root).unwrap());
}

#[cfg(unix)]
#[tokio::test]
async fn failed_key_update_does_not_pair_new_provider_with_old_key() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, service, root, _queue) = fixture_with_queue();
    models::save_secret(dir.path(), "jev", "old-provider-key").unwrap();
    let previous = service.store.settings().unwrap().jev.url;
    // SQLite has an open WAL, but creating the credential replacement is denied.
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let result = service.run_local(root, Command::Configure {
        enable: false,
        url: Some("https://different-provider.example/decisions".into()),
        model: None, key: Some("new-provider-key".into()), auth_mode: None,
    }, CancellationToken::new()).await;
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(result.is_err());
    let current = service.store.settings().unwrap().jev.url;
    assert!(current == previous || !models::has_secret(dir.path(), "jev").unwrap());
}

#[tokio::test]
async fn invalid_local_jev_cli_configuration_preserves_the_previous_key() {
    let (dir, service, root) = fixture();
    models::save_secret(dir.path(), "jev", "previous-jev-key").unwrap();
    let result = service.run_local(root, Command::Configure {
        enable: false, url: None, model: Some(String::new()), key: None,
        auth_mode: Some(crate::types::ModelAuthMode::None),
    }, CancellationToken::new()).await;
    assert!(matches!(result, Err(_) | Ok(Response::Error(_))));
    assert_eq!(models::secret(dir.path(), "jev").unwrap(), "previous-jev-key");
    assert_eq!(service.store.settings().unwrap().jev.auth_mode, crate::types::ModelAuthMode::Bearer);
}

fn second_root(dir: &Path, service: &CliService) -> PathBuf {
    let second = dir.join("second");
    fs::create_dir_all(second.join("archive")).unwrap();
    fs::write(second.join("guide.rs"), "fn authenticate() {\n    validate_permission(); // second_marker\n}\n").unwrap();
    fs::write(second.join("archive/old.rs"), "fn authenticate() {\n    validate_permission(); // archived_marker\n}\n").unwrap();
    let second = second.canonicalize().unwrap();
    let registered = service.store.add_root(&second).unwrap();
    service.store.scan(&registered, |_| {}).unwrap();
    second
}

#[tokio::test]
async fn search_combines_several_directories_into_one_ranked_request() {
    let (dir, service, root) = fixture();
    let second = second_root(dir.path(), &service);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut settings = service.store.settings().unwrap();
    settings.jev.url = format!("http://{}/decisions", listener.local_addr().unwrap());
    settings.retrieval.max_hops = 0;
    service.store.save_settings(&settings).unwrap();
    models::save_secret(&service.data, "jev", "test-only").unwrap();
    let payloads = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen = payloads.clone();
    let model = tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let payload = model_request(&mut stream).await;
            seen.lock().unwrap().push(payload.to_string());
            let answers: serde_json::Map<String, Value> = payload["questions"].as_object().unwrap()
                .keys().map(|key| (key.clone(), json!({"type":"noul","noul":0.9}))).collect();
            let body = json!({"answers":answers}).to_string();
            stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
        }
    });
    let search = |paths: Vec<PathBuf>, exclude: Vec<String>, max_results: usize| Command::Search {
        paths, exclude, query: "authenticate permission".into(), max_results, content: true, timeout: 5,
        mode: SearchMode::Deep, max_hops: None,
    };
    // A repeated directory and one inside another requested directory are searched once.
    let request = search(vec![root.clone(), second.clone(), second.join("archive"), root.clone()], vec!["archive/**".into()], 10);
    let Response::Search(output) = send(&service, &root, request, None).await else { panic!("search failed") };
    let text = |path: &Path| store::path_text(path).unwrap();
    assert_eq!(output.scope, text(&root));
    assert_eq!(output.scopes, [text(&root), text(&second)]);
    let mut found = output.results.iter().map(|r| (r.path.clone(), r.absolute_path.clone())).collect::<Vec<_>>();
    found.sort();
    found.dedup();
    assert_eq!(found, [
        ("./guide.rs".to_string(), text(&second.join("guide.rs"))),
        ("./session.rs".to_string(), text(&root.join("session.rs"))),
    ]);
    // Exclusions are relative to each requested directory and apply before JEV.
    assert!(payloads.lock().unwrap().iter().all(|payload| !payload.contains("archived_marker")));
    assert!(payloads.lock().unwrap().iter().any(|payload| payload.contains("second_marker")));
    // -m limits the whole search, not each directory.
    let Response::Search(limited) = send(&service, &root, search(vec![root.clone(), second.clone()], vec![], 1), None).await else { panic!("limited search failed") };
    let files = limited.results.iter().map(|r| r.absolute_path.as_str()).collect::<std::collections::HashSet<_>>();
    assert_eq!(files.len(), 1);
    model.abort();
    service.shutdown();
}

#[tokio::test]
async fn several_search_directories_fail_together_when_one_is_unusable() {
    let (dir, service, root) = fixture();
    let plain = dir.path().join("plain");
    fs::create_dir(&plain).unwrap();
    let missing = dir.path().join("missing");
    let search = |paths: Vec<PathBuf>| Command::Search { paths, exclude: vec![], query: "authenticate".into(), max_results: 10, content: true, timeout: 3, mode: SearchMode::Deep, max_hops: None };
    let matching = |paths: Vec<PathBuf>| Command::Match(MatchRequest {
        paths, patterns: vec!["authenticate".into()], mode: MatchMode::Fixed,
        max_results: Some(10), content: false, timeout: 3, options: MatchOptions::default(),
    });
    for (path, reason) in [(&plain, "没有已索引目录"), (&missing, "")] {
        for command in [search(vec![root.clone(), path.clone()]), matching(vec![path.clone(), root.clone()])] {
            match send(&service, &root, command, None).await {
                Response::Error(error) => {
                    assert!(error.contains(&format!("无法搜索目录：{}", path.display())), "{error}");
                    assert!(error.contains(reason), "{error}");
                }
                response => panic!("{response:?}"),
            }
        }
    }
    match send(&service, &root, search(vec![root.clone(), PathBuf::from("relative")]), None).await {
        Response::Error(error) => assert!(error.contains("完整路径"), "{error}"),
        response => panic!("{response:?}"),
    }
    service.store.connection().execute("UPDATE roots SET status='indexing'", []).unwrap();
    let second = dir.path().join("ready");
    fs::create_dir(&second).unwrap();
    match send(&service, &root, search(vec![second.clone(), root.clone()]), None).await {
        Response::Error(error) => assert!(error.contains("无法搜索目录"), "{error}"),
        response => panic!("{response:?}"),
    }
    service.store.add_root(&second.canonicalize().unwrap()).unwrap();
    service.store.connection().execute("UPDATE roots SET status='ready' WHERE path<>?", [root.to_str().unwrap()]).unwrap();
    match send(&service, &root, search(vec![second.clone(), root.clone()]), None).await {
        Response::Error(error) => assert!(error.contains(&format!("目录索引未就绪：{}", store::path_text(&root).unwrap())), "{error}"),
        response => panic!("{response:?}"),
    }
    // Disabled access is reported once instead of blamed on a directory.
    service.configure(Access { enabled: false }).unwrap();
    match send(&service, &root, search(vec![root.clone(), plain.clone()]), None).await {
        Response::Error(error) => { assert!(error.contains("未启用"), "{error}"); assert!(!error.contains("无法搜索目录"), "{error}"); }
        response => panic!("{response:?}"),
    }
    service.shutdown();
}

#[test]
fn single_directory_requests_keep_their_wire_format() {
    let search = serde_json::to_value(search(true)).unwrap();
    assert!(search.get("paths").is_none());
    let matching = serde_json::to_value(MatchRequest {
        paths: vec![], patterns: vec!["x".into()], mode: MatchMode::Fixed,
        max_results: None, content: false, timeout: 3, options: MatchOptions::default(),
    }).unwrap();
    assert!(matching.get("paths").is_none());
    let old: Command = serde_json::from_value(json!({"command":"search","query":"x","max_results":1,"content":false,"timeout":1})).unwrap();
    assert!(matches!(old, Command::Search { paths, .. } if paths.is_empty()));
}

#[tokio::test]
async fn local_matching_spans_several_directories_with_paths_relative_to_each() {
    let (dir, service, root) = fixture();
    let second = second_root(dir.path(), &service);
    let matching = |paths: Vec<PathBuf>, max_results: Option<usize>, filters: Vec<MatchFilter>| Command::Match(MatchRequest {
        paths, patterns: vec!["fn authenticate".into()], mode: MatchMode::Fixed,
        max_results, content: false, timeout: 3, options: MatchOptions { filters, ..MatchOptions::default() },
    });
    let found = |command: Command| {
        let service = service.clone();
        let root = root.clone();
        async move {
            let Response::Matches(output) = send(&service, &root, command, None).await else { panic!("match failed") };
            let mut paths = output.results.iter().map(|r| r.path.clone()).collect::<Vec<_>>();
            paths.sort();
            (output.scopes, paths)
        }
    };
    let text = |path: &Path| store::path_text(path).unwrap();
    let (scopes, paths) = found(matching(vec![second.join("archive"), root.clone(), second.clone()], Some(10), vec![])).await;
    assert_eq!(scopes, [text(&root), text(&second)]);
    assert_eq!(paths, ["./archive/old.rs", "./guide.rs", "./session.rs"]);
    let exclude = vec![MatchFilter { include: false, pattern: "archive/**".into() }];
    assert_eq!(found(matching(vec![root.clone(), second.clone()], Some(10), exclude)).await.1, ["./guide.rs", "./session.rs"]);
    assert_eq!(found(matching(vec![root.clone(), second.clone()], Some(1), vec![])).await.1.len(), 1);
    service.shutdown();
}

#[tokio::test]
async fn partial_root_with_indexed_files_allows_semantic_search_and_emits_warning() {
    let (_dir, service, root) = fixture();
    // Simulate a root where some oversized files failed to index, leaving status='partial' with count > 0.
    service
        .store
        .connection()
        .execute(
            "UPDATE roots SET status='partial', error=?1 WHERE path=?2",
            rusqlite::params!["未能索引 2 个文件\n\nbig.h\n超过限制", root.to_str().unwrap()],
        )
        .unwrap();
    let Response::Checked(check) = send(&service, &root, Command::Check, None).await else {
        panic!("expected check response");
    };
    assert!(check.index_ready, "partial root with indexed files must allow semantic search");
    assert_eq!(check.indexed_files, 1);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut settings = service.store.settings().unwrap();
    settings.jev.url = format!("http://{}/decisions", listener.local_addr().unwrap());
    settings.retrieval.max_hops = 0;
    service.store.save_settings(&settings).unwrap();
    models::save_secret(&service.data, "jev", "test-only").unwrap();
    let model = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let payload = model_request(&mut stream).await;
        let answers: serde_json::Map<String, Value> = payload["questions"]
            .as_object()
            .unwrap()
            .keys()
            .map(|key| (key.clone(), json!({"type":"noul","noul":0.95})))
            .collect();
        let body = json!({"answers":answers}).to_string();
        stream
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
    });
    let Response::Search(output) = send(&service, &root, search(true), None).await else {
        panic!("expected search output on partial root");
    };
    assert!(!output.results.is_empty());
    assert!(
        output.warnings.iter().any(|w| w.contains("部分索引状态") && w.contains("未能索引 2 个文件")),
        "expected non-fatal partial warning, got {:?}",
        output.warnings
    );

    // A partial root with zero indexed files (and no watch limit hint) must remain unready.
    service
        .store
        .connection()
        .execute("DELETE FROM documents WHERE root=?", [root.to_str().unwrap()])
        .unwrap();
    let Response::Checked(empty_check) = send(&service, &root, Command::Check, None).await else {
        panic!("expected check response");
    };
    assert!(!empty_check.index_ready);
    model.abort();
    service.shutdown();
}

#[tokio::test]
async fn fast_search_returns_local_fts_results_without_jev_configuration() {
    let (_dir, service, root) = fixture();
    // JEV is NOT configured in fixture() by default; deep search must fail while fast succeeds.
    assert!(!service.status().unwrap().jev_configured);
    let fast = Command::Search {
        paths: vec![],
        exclude: vec![],
        query: "authenticate permission".into(),
        max_results: 10,
        content: true,
        timeout: 3,
        mode: SearchMode::Fast,
        max_hops: None,
    };
    let Response::Search(output) = send(&service, &root, fast, None).await else {
        panic!("expected fast search output without JEV");
    };
    assert_eq!(output.results.len(), 1);
    assert_eq!(output.results[0].path, "./session.rs");
    assert!(output.results[0]
        .content
        .as_deref()
        .unwrap()
        .contains("validate_permission"));
    service.shutdown();
}
