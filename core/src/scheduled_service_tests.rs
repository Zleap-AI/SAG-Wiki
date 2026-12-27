use super::*;
use sag_protocol::scheduled::{Action, Range, Task};
use serde_json::Value;
use std::fs;

async fn tasks(client: &Client, action: Action) -> Value {
    let Output::Api(data) = call(client, Operation::ScheduledTasks { action }).await else {
        panic!("task snapshot")
    };
    data
}
async fn run(client: &Client, id: &str) -> Value {
    tasks(client, Action::Run { id: id.to_owned() }).await;
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let data = tasks(client, Action::List).await;
            if data["tasks"][0]["status"] != "running" {
                break data;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn scheduled_digest_continues_limited_turns_and_only_publishes_complete_reports() {
    use crate::models::transport_tests::{http, servers};
    use serde_json::json;

    let (dir, client, server) = start().await;
    let turn = |text: &str, reason: &str| {
        let data = json!({"choices":[{"delta":{"content":text},"finish_reason":reason}],
            "usage":{"prompt_tokens":100,"completion_tokens":4}});
        http(
            "text/event-stream",
            &format!("data: {data}\n\ndata: [DONE]\n\n"),
        )
    };
    let url = servers(vec![
        turn("首段", "length"),
        turn("结尾", "stop"),
        turn("未完成", "length"),
        turn("仍未结束", "length"),
        turn("已达上限", "length"),
        turn("", "length"),
        turn("今日", "length"),
        turn("新闻[S", "length"),
        turn("1]。", "stop"),
    ]);
    configure(&client, url, false).await;
    let root = dir.path().join("library");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("新闻.md"), "测试新闻").unwrap();
    let folder = root.display().to_string();
    call(
        &client,
        Operation::AddRoot {
            path: folder.clone(),
        },
    )
    .await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while !matches!(call(&client, Operation::ListFiles).await, Output::Files(files) if files.len() == 1) {
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    }).await.unwrap();
    let task = Task {
        id: String::new(),
        name: "订阅简报".into(),
        prompt: "整理新闻".into(),
        model: String::new(),
        tools: Default::default(),
        sources: vec![folder.clone()],
        output: folder,
        range: Range::Changes,
        frequency: None,
        day: 0,
        month: None,
        time: "08:30".into(),
        enabled: false,
        template: "digest".into(),
    };
    let preview = tasks(
        &client,
        Action::Preview {
            task: task.clone(),
            preview_id: Some("limit-test".into()),
        },
    )
    .await;
    assert!(preview["body"].as_str().unwrap().contains("首段结尾"));
    let saved = tasks(&client, Action::Save { task }).await;
    let id = saved["tasks"][0]["task"]["id"].as_str().unwrap();
    for _ in 0..2 {
        let failed = run(&client, id).await;
        assert_eq!(failed["tasks"][0]["status"], "failed", "{failed}");
        let error = failed["tasks"][0]["error"].as_str().unwrap();
        assert!(
            error.contains("未保存报告") && !error.contains("继续提问"),
            "{error}"
        );
        assert_eq!(failed["results"], json!([]));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }
    let done = run(&client, id).await;
    assert_eq!(done["tasks"][0]["status"], "complete", "{done}");
    let body = fs::read_to_string(done["results"][0]["path"].as_str().unwrap()).unwrap();
    assert!(body.contains("今日新闻[1]。"), "{body}");
    let history = tasks(&client, Action::History { id: id.into() }).await;
    assert_eq!(
        history[0]["usage"]["calls"],
        json!([[100, 4], [100, 4], [100, 4]])
    );
    stop(&client, server).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn scheduled_report_keeps_local_figures_and_skips_its_own_output() {
    let (dir, client, server) = start().await;
    let arrived = Arc::new(AtomicUsize::new(0));
    let hold = Arc::new(AtomicBool::new(true));
    let (url, model) = model_server(false, hold.clone(), arrived.clone()).await;
    configure(&client, url, false).await;
    let Output::Settings(mut settings) = call(&client, Operation::GetSettings).await else {
        panic!("settings")
    };
    settings.answer.models.push("default-model".into());
    settings.answer.model = "default-model".into();
    call(
        &client,
        Operation::SaveSettings {
            settings,
            answer_key: String::new(),
            jev_key: String::new(),
            mineru_key: String::new(),
            mcp_credentials: None,
        },
    )
    .await;
    let root = dir.path().join("library");
    let source = root.join("资料");
    fs::create_dir_all(&source).unwrap();
    let photo = image::RgbImage::new(300, 200);
    photo.save(source.join("figure 1.png")).unwrap();
    let png = fs::read(source.join("figure 1.png")).unwrap();
    image::RgbImage::new(820, 196).save(source.join("banner.png")).unwrap();
    image::RgbImage::new(320, 220).save(source.join("unused.png")).unwrap();
    photo.save(root.join("outside.png")).unwrap();
    for i in 1..=4 {
        fs::write(
            source.join(format!("update-{i}.md")),
            if i == 1 {
                "# 早报\n\n![](../outside.png)\n\n![](missing.png)\n\n![](banner.png)\n\n![](unused.png)\n\n![](figure%201.png)\n\n第一条新闻".to_owned()
            } else if i == 2 {
                "![](banner.png)\n\n![](missing.png)\n\n第二条新闻".to_owned()
            } else {
                format!("第{i}项进度")
            },
        )
        .unwrap();
    }
    fs::write(source.join("note.md"),"项目进度\r\n\r\n第二段目标：完成上线验收。\r\n本周五交付。\r\n![进度图](figure%201.png)\n\n未选的段落。\n![未选图](unused.png)\n\n不同段落。\n![重复](figure%201.png)\n![其他](../outside.png)\n![网络](https://example.org/img.png)").unwrap();
    call(
        &client,
        Operation::AddRoot {
            path: root.display().to_string(),
        },
    )
    .await;
    tokio::time::timeout(Duration::from_secs(10),async{
        loop{
            if matches!(call(&client,Operation::ListFiles).await,Output::Files(files) if files.iter().filter(|f| f.path.ends_with(".md")).count()==5){break;}
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }).await.unwrap();
    let parent = source.display().to_string();
    let output = tasks(
        &client,
        Action::CreateFolder {
            parent: parent.clone(),
            name: "周报".into(),
        },
    )
    .await;
    let mut task = Task {
        id: String::new(),
        name: "周报 A".into(),
        prompt: "总结进展".into(),
        model: String::new(),
        tools: Default::default(),
        sources: vec![parent],
        output: output.as_str().unwrap().into(),
        range: Range::Changes,
        frequency: None,
        month: None,
        day: 5,
        time: "18:00".into(),
        enabled: false,
        template: "weekly".into(),
    };
    let default = tasks(&client, Action::Estimate { task: task.clone() }).await;
    assert_eq!(default["model"], "default-model");
    task.model = "missing".into();
    let rejected = client
        .call(
            Operation::ScheduledTasks {
                action: Action::Estimate { task: task.clone() },
            },
            Duration::from_secs(5),
        )
        .await
        .err()
        .expect("unconfigured model must be rejected");
    assert!(rejected
        .to_string()
        .contains("请先在设置中添加这个问答模型"));
    task.model = "test".into();
    let saved = tasks(&client, Action::Save { task }).await;
    let id = saved["tasks"][0]["task"]["id"].as_str().unwrap();
    assert!(saved["tasks"][0]["due"].is_null());
    let other = Client::connect(&dir.path().join("data"))
        .await
        .unwrap()
        .unwrap();
    let mut own = client.subscribe();
    let mut foreign = other.subscribe();
    let estimate = tasks(
        &client,
        Action::Estimate {
            task: serde_json::from_value(saved["tasks"][0]["task"].clone()).unwrap(),
        },
    )
    .await;
    assert_eq!(estimate["model"], "test");
    assert_eq!(estimate["count"], 5);
    assert_eq!(estimate["batches"], 1);
    assert_eq!(estimate["request_inputs"][0], estimate["input_tokens"]);
    assert!(estimate["input_tokens"].as_u64().unwrap() > 0);
    assert!(estimate["output_tokens"].as_u64().unwrap() > 0);
    assert_eq!(arrived.load(Ordering::SeqCst), 0);
    let preview = tasks(
        &client,
        Action::Preview {
            task: serde_json::from_value(saved["tasks"][0]["task"].clone()).unwrap(),
            preview_id: Some("trial".into()),
        },
    );
    let progress = || {
        tasks(
            &client,
            Action::Progress {
                id: "preview:trial".into(),
            },
        )
    };
    let monitor = async {
        tokio::time::timeout(Duration::from_secs(5), async {
            while arrived.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let p = progress().await;
        hold.store(false, Ordering::SeqCst);
        assert_eq!(p["stage"], "writing");
        assert_eq!(p["model"], "test");
        assert_eq!(p["read"], 5);
        assert_eq!(p["total"], 5);
        assert!(tasks(&client, Action::Progress { id: id.into() })
            .await
            .is_null());
    };
    let (preview, ()) = tokio::join!(preview, monitor);
    assert!(progress().await.is_null());
    let draft = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let ServiceEvent::TaskPreviewDelta { id, text } = own.recv().await.unwrap().event {
                assert_eq!(id, "preview:trial");
                break text;
            }
        }
    })
    .await
    .unwrap();
    assert!(draft.starts_with("完成[S"));
    assert_eq!(preview["count"], 5);
    let body = preview["body"].as_str().unwrap();
    assert!(
        body.contains("![进度图](figure%201.png)") && !body.contains("outside.png"),
        "{body}"
    );
    assert_eq!(fs::read_dir(output.as_str().unwrap()).unwrap().count(), 0);
    assert_eq!(tasks(&client, Action::List).await, saved);
    let history = Action::History { id: id.to_owned() };
    assert_eq!(tasks(&client, history.clone()).await, serde_json::json!([]));
    assert!(arrived.load(Ordering::SeqCst) > 0);
    hold.store(true, Ordering::SeqCst);
    let requests = arrived.load(Ordering::SeqCst);
    let monitor = async {
        tokio::time::timeout(Duration::from_secs(5), async {
            while arrived.load(Ordering::SeqCst) == requests {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let p = tasks(&client, Action::Progress { id: id.into() }).await;
        hold.store(false, Ordering::SeqCst);
        assert_eq!(p["stage"], "writing");
        assert_eq!(p["model"], "test");
        assert_eq!(p["total"], 5);
    };
    let (data, ()) = tokio::join!(run(&client, id), monitor);
    for events in [&mut own, &mut foreign] {
        while let Ok(event) = events.try_recv() {
            assert!(!matches!(
                event.event,
                ServiceEvent::TaskPreviewDelta { .. }
            ));
        }
    }
    assert!(tasks(&client, Action::Progress { id: id.into() })
        .await
        .is_null());
    // The model cites a gallery-only article. Other files have inline pictures.
    let mut digest: Task = serde_json::from_value(saved["tasks"][0]["task"].clone()).unwrap();
    digest.template = "digest".into();
    digest.range = Range::All;
    for (story, expected) in [("第一条新闻", "unused.png"), ("第二条新闻", "banner.png")] {
        digest.prompt = format!("简报封面测试：{story}");
        let trial = tasks(
            &client,
            Action::Preview {
                task: digest.clone(),
                preview_id: Some("cover".into()),
            },
        )
        .await;
        let cover = trial["body"].as_str().unwrap();
        assert_eq!(cover.matches("![").count(), 1, "{cover}");
        assert!(cover.contains(&format!("![]({expected})")), "{cover}");
        assert!(cover.find("# 今日简报").unwrap() < cover.find("![]").unwrap());
        assert!(cover.find("![]").unwrap() < cover.find("## 新闻").unwrap());
    }
    assert_eq!(data["tasks"][0]["status"], "complete", "{data}");
    let report = Path::new(data["results"][0]["path"].as_str().unwrap());
    let markdown = fs::read_to_string(report).unwrap();
    for text in [body, &markdown] {
        assert!(text.contains("完成[1][2]。复查[1]。"), "{text}");
        assert!(!text.contains("相关图片") && !text.contains("未选图") && !text.contains("[[F"));
        assert!(text.find("![进度图]").unwrap() < text.find("下一节").unwrap());
        assert!(!text.contains("[S") && !text.contains("update-1.md"));
    }
    assert!(!body.contains("sag_note:"));
    let Output::Note(detail) = call(
        &client,
        Operation::GetNote {
            path: report.display().to_string(),
        },
    )
    .await
    else {
        panic!("report note")
    };
    assert_eq!(detail.sources.len(), 2);
    let first = &detail.sources[0];
    assert_eq!(first.source.start_line, 3);
    assert_eq!(first.source.end_line, 4);
    assert_eq!(
        first.current_text.as_deref(),
        Some("第二段目标：完成上线验收。\r\n本周五交付。")
    );
    assert_eq!(detail.sources[1].source.start_line, 1);
    assert_eq!(detail.sources[1].source.text, "项目进度");
    // Frontmatter normalizes CRLF; the actual file and its byte offsets do not.
    assert_eq!(preview["sources"][0]["text"].as_str(), first.current_text.as_deref());
    assert_eq!(first.source.text, "第二段目标：完成上线验收。\n本周五交付。");
    assert_eq!(preview["sources"][0]["start_byte"], first.source.start_byte);
    assert_eq!(first.state, crate::notes::NoteSourceState::Intact);
    assert_eq!(markdown.matches("![").count(), 1, "{markdown}");
    assert!(
        markdown.contains("![进度图](") && markdown.contains("note.md"),
        "{markdown}"
    );
    let images = fs::read_dir(report.with_extension("assets"))
        .unwrap()
        .map(|p| p.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(images.len(), 1);
    assert_eq!(fs::read(&images[0]).unwrap(), png);
    assert!(
        matches!(call(&client,Operation::LoadImage{path:images[0].display().to_string()}).await,Output::Text(src) if src.starts_with("data:image/png;base64,"))
    );
    let calls = arrived.load(Ordering::SeqCst);
    assert!(calls > 0);
    let next = run(&client, id).await;
    assert_eq!(next["tasks"][0]["status"], "unchanged", "{next}");
    assert!(next["tasks"][0]["last_run"].is_number());
    assert_ne!(next["tasks"][0]["last_run"], data["tasks"][0]["last_run"]);
    assert_eq!(arrived.load(Ordering::SeqCst), calls);
    let runs = tasks(&client, history.clone()).await;
    assert_eq!(runs.as_array().unwrap().len(), 2);
    assert_eq!(runs[0]["status"], "unchanged");
    assert!(runs[0]["usage"].is_null());
    assert_eq!(runs[1]["status"], "complete");
    assert!(runs[1]["elapsed_ms"].is_number());
    assert_eq!(runs[1]["report_created"], data["results"][0]["created"]);
    assert_eq!(runs[1]["usage"]["model"], "test");
    assert_eq!(runs[1]["usage"]["calls"], serde_json::json!([[742,18]]));
    let enabled = tasks(
        &client,
        Action::Enable {
            id: id.into(),
            enabled: true,
        },
    )
    .await;
    assert!(enabled["tasks"][0]["due"].is_number());
    let mut task: Task = serde_json::from_value(enabled["tasks"][0]["task"].clone()).unwrap();
    task.range = Range::All;
    tasks(&client, Action::Save { task }).await;
    stop(&client, server).await;
    // Emulate a missed run while the local service was offline. The real
    // scheduler ticks at startup and must create exactly one additional file.
    let data_dir = dir.path().join("data");
    rusqlite::Connection::open(data_dir.join("sag.sqlite"))
        .unwrap()
        .execute("UPDATE scheduled_tasks SET due=0", [])
        .unwrap();
    let server = tokio::spawn(crate::server::run(data_dir.clone()));
    let (client, second) = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Some(client) = Client::connect(&data_dir).await.unwrap() {
                let state = tasks(&client, Action::List).await;
                assert_ne!(state["tasks"][0]["status"], "failed", "{state}");
                if state["results"].as_array().unwrap().len() == 2
                    && state["tasks"][0]["status"] == "complete"
                {
                    break (client, state);
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert!(second["tasks"][0]["due"].as_i64().unwrap() > crate::store::now());
    let new_file = Path::new(second["results"][0]["path"].as_str().unwrap());
    assert_ne!(report, new_file);
    assert!(new_file.is_file());
    assert_eq!(fs::read_to_string(report).unwrap(), markdown);
    assert!(!fs::read_to_string(new_file).unwrap().contains("[S6]"));
    let runs = tasks(&client, history.clone()).await;
    assert_eq!(runs.as_array().unwrap().len(), 3);
    assert_eq!(runs[0]["report_created"], second["results"][0]["created"]);
    // Lose the output directory without racing the watcher on the saved report
    // whose source anchors are verified below.
    let folder = root.join("missing-output");
    fs::create_dir(&folder).unwrap();
    let mut task: Task = serde_json::from_value(second["tasks"][0]["task"].clone()).unwrap();
    task.output = folder.display().to_string();
    tasks(&client, Action::Save { task }).await;
    fs::remove_dir(&folder).unwrap();
    let failed = run(&client, id).await;
    let runs = tasks(&client, history.clone()).await;
    assert_eq!(runs[0]["status"], "failed");
    assert!(runs[0]["error"].is_string());
    assert_eq!(runs[0]["error"], failed["tasks"][0]["error"]);
    // A missing document stays listed until its result is explicitly removed.
    fs::remove_file(new_file).unwrap();
    assert_eq!(tasks(&client, Action::List).await["results"], second["results"]);
    let remove_result = |path: &Path, created| Action::RemoveResult {
        path: path.display().to_string(),
        task: id.into(),
        created,
    };
    let created = second["results"][0]["created"].as_i64().unwrap();
    let stale = tasks(&client, remove_result(new_file, created - 1)).await;
    assert_eq!(stale["results"], second["results"]);
    let remaining = tasks(&client, remove_result(new_file, created)).await;
    assert_eq!(remaining["results"], data["results"]);
    assert_eq!(tasks(&client, history.clone()).await, runs);
    let final_state = tasks(&client, Action::Remove { id: id.into() }).await;
    assert_eq!(tasks(&client, history).await, serde_json::json!([]));
    assert!(final_state["tasks"].as_array().unwrap().is_empty());
    assert_eq!(final_state["results"], remaining["results"]);
    let removed = tasks(&client, remove_result(report, data["results"][0]["created"].as_i64().unwrap())).await;
    assert_eq!(removed["results"], serde_json::json!([]));
    assert_eq!(fs::read_to_string(report).unwrap(), markdown);
    assert_eq!(fs::read(&images[0]).unwrap(), png);
    // A saved report retains its anchors even after the task has been removed.
    let path = report.display().to_string();
    let original = source.join("note.md");
    let old = fs::read_to_string(&original).unwrap();
    fs::write(&original, format!("新增内容\n\n{old}")).unwrap();
    call(
        &client,
        Operation::VerifyNotes {
            paths: vec![path.clone()],
        },
    )
    .await;
    let Output::Note(updated) = call(&client, Operation::GetNote { path }).await else {
        panic!("report note")
    };
    let moved = &updated.sources[0];
    assert_eq!(moved.state, crate::notes::NoteSourceState::Moved);
    assert_eq!(moved.current.as_ref().unwrap().start_line, 5);
    assert_eq!(moved.current.as_ref().unwrap().end_line, 6);
    assert_eq!(moved.current_text, first.current_text);
    stop(&client, server).await;
    model.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scheduled_templates_are_independent_of_tasks() {
    let (_dir, client, server) = start().await;
    let first = tasks(
        &client,
        Action::SaveTemplate {
            id: String::new(),
            name: " 周报 ".into(),
            prompt: "进度".into(),
        },
    )
    .await;
    assert_eq!(first["templates"][0]["name"], "周报");
    let id = first["templates"][0]["id"].as_str().unwrap().to_owned();
    tasks(
        &client,
        Action::SaveTemplate {
            id: id.clone(),
            name: "月报".into(),
            prompt: "总结".into(),
        },
    )
    .await;
    let state = tasks(&client, Action::List).await;
    assert_eq!(state["templates"].as_array().unwrap().len(), 1);
    assert_eq!(state["templates"][0]["prompt"], "总结");
    let removed = tasks(&client, Action::RemoveTemplate { id }).await;
    assert_eq!(removed["templates"], serde_json::json!([]));
    assert_eq!(removed["tasks"], serde_json::json!([]));
    stop(&client, server).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn scheduled_agent_uses_task_service_and_requires_one_time_approval() {
    use crate::models::transport_tests::{http, servers};
    use serde_json::json;

    let (dir, client, server) = start().await;
    let root = dir.path().join("library");
    fs::create_dir_all(root.join("资料")).unwrap();
    let folder = root.canonicalize().unwrap().display().to_string();
    call(&client, Operation::AddRoot { path: folder.clone() }).await;

    let invoke = |args: Value, approval: Option<bool>, scope: Vec<String>| {
        let client = client.clone();
        async move {
            let response = |delta: Value| {
                let data = json!({"choices":[{"delta":delta}]});
                http("text/event-stream", &format!("data: {data}\n\ndata: [DONE]\n\n"))
            };
            let revising = args["time"] == "11:00";
            let mut responses = vec![
                response(json!({"tool_calls":[{"index":0,"id":"schedule","type":"function","function":{"name":"tasks","arguments":args.to_string()}}]})),
            ];
            if revising {
                let mut revised = args.clone();
                revised["day"] = json!(6);
                responses.push(response(json!({"tool_calls":[{"index":0,"id":"new-draft","type":"function","function":{"name":"tasks","arguments":revised.to_string()}}]})));
            }
            responses.push(response(json!({"content":"完成"})));
            let url = servers(responses);
            configure(&client, url, false).await;
            let mut events = client.subscribe();
            let mut q = query(&uuid::Uuid::new_v4().to_string());
            q.scope = scope;
            let caller = client.clone();
            let answer = tokio::spawn(async move {
                call(&caller, Operation::RunQuery { query: q }).await
            });
            if let Some(allow) = approval {
                let card = tokio::time::timeout(Duration::from_secs(6), async {
                    loop {
                        if let ServiceEvent::ToolApproval(card) = events.recv().await.unwrap().event {
                            break card;
                        }
                    }
                }).await.unwrap();
                assert!(card.scheduled_task);
                assert_eq!(card.arguments["action"], args["action"]);
                assert_eq!(card.arguments["task"]["name"], "项目周报");
                assert!(client.call(Operation::AlwaysAllowTool { id: card.id.clone() }, Duration::from_secs(3)).await.is_err());
                if args["action"] == "create" {
                    assert_eq!(tasks(&client, Action::List).await["tasks"], json!([]));
                }
                if allow && args["action"] == "create" {
                    let mut draft: Task = serde_json::from_value(card.arguments["task"].clone()).unwrap();
                    draft.prompt = "编辑后的周报".into();
                    let action = if revising {
                        Action::ReviseDraft { id:card.id.clone(), draft, instruction:"改成周末".into() }
                    } else {
                        Action::ConfirmDraft { id:card.id.clone(), task:draft }
                    };
                    tasks(&client, action).await;
                    assert!(client.call(Operation::ResolveToolApproval { id:card.id.clone(), allow }, Duration::from_secs(3)).await.is_err());
                    if revising {
                        let next = tokio::time::timeout(Duration::from_secs(6), async {
                            loop {
                                if let ServiceEvent::ToolApproval(next) = events.recv().await.unwrap().event {
                                    break next;
                                }
                            }
                        }).await.unwrap();
                        assert_ne!(next.id, card.id);
                        assert_eq!(next.arguments["task"]["day"], 6);
                        assert_eq!(tasks(&client, Action::List).await["tasks"], json!([]));
                        call(&client, Operation::ResolveToolApproval { id:next.id, allow:false }).await;
                    }
                } else {
                    call(&client, Operation::ResolveToolApproval { id: card.id, allow }).await;
                }
            }
            let Output::Query(data) = answer.await.unwrap() else { panic!("missing answer") };
            let record = &data.conversation.as_ref().unwrap().messages[0].tool_calls[0];
            assert_eq!(record.tool_name.as_deref(), Some("tasks"));
            record.clone()
        }
    };
    let create = json!({"action":"create","name":"项目周报","prompt":"总结本周进度",
        "frequency":"weekly","day":5,"time":"18:00","sources":[folder],"output":folder});
    let mut invalid = create.clone();
    invalid["day"] = json!(8);
    assert!(invoke(invalid, None, vec![]).await.is_error);
    let scope = vec![root.join("资料").canonicalize().unwrap().display().to_string()];
    assert!(invoke(create.clone(), None, scope.clone()).await.is_error);
    let denied = invoke(create.clone(), Some(false), vec![]).await;
    assert!(denied.denied);
    assert_eq!(denied.result.unwrap()["cancelled"], true);
    let mut revision = create.clone();
    revision["time"] = json!("11:00");
    let amended = invoke(revision, Some(true), vec![]).await.result.unwrap();
    assert_eq!(amended["revision"], "改成周末");
    assert_eq!(amended["draft"]["prompt"], "编辑后的周报");
    assert_eq!(tasks(&client, Action::List).await["tasks"], json!([]));
    let result = invoke(create, Some(true), vec![]).await.result.unwrap();
    let id = result["id"].as_str().unwrap().to_owned();
    assert_eq!(invoke(json!({"action":"list"}), None, scope.clone()).await.result.unwrap()["tasks"], json!([]));
    let listed = invoke(json!({"action":"list"}), None, vec![]).await.result.unwrap();
    assert_eq!(listed["tasks"][0]["task"]["id"], id);
    assert!(listed["tasks"][0]["task"].get("prompt").is_none());
    assert!(invoke(json!({"action":"history","id":id}), None, scope).await.is_error);
    assert!(!invoke(json!({"action":"update","id":id,"time":"09:30","enabled":false}), Some(true), vec![]).await.is_error);
    let rows = tasks(&client, Action::List).await;
    let item = &rows["tasks"][0]["task"];
    assert_eq!(item["prompt"], "编辑后的周报");
    assert_eq!(item["time"], "09:30");
    assert_eq!(item["day"], 5);
    assert_eq!(item["enabled"], false);
    assert!(rows["tasks"][0]["due"].is_null());
    assert!(!invoke(json!({"action":"update","id":id,"enabled":true}), Some(true), vec![]).await.is_error);
    assert!(tasks(&client, Action::List).await["tasks"][0]["due"].is_number());
    assert_eq!(invoke(json!({"action":"run","id":id}), Some(true), vec![]).await.result.unwrap()["status"], "started");
    tokio::time::timeout(Duration::from_secs(5), async {
        while tasks(&client, Action::List).await["tasks"][0]["status"] == "running" {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    let history = invoke(json!({"action":"history","id":id}), None, vec![]).await.result.unwrap();
    assert_eq!(history["runs"].as_array().unwrap().len(), 1);
    assert_eq!(history["runs"][0].get("report_path"), Some(&Value::Null));
    assert!(!invoke(json!({"action":"delete","id":id}), Some(true), vec![]).await.is_error);
    assert_eq!(tasks(&client, Action::List).await["tasks"], json!([]));
    stop(&client, server).await;
}
