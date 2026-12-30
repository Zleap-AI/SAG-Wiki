use super::*;
use serde_json::{json, Value};
use tauri::test::{mock_builder, mock_context, noop_assets};
fn call(
    app: &tauri::App<tauri::test::MockRuntime>,
    label: &str,
    action: Value,
) -> Result<Value, Value> {
    let window = app.get_webview_window(label).unwrap_or_else(|| {
        tauri::WebviewWindowBuilder::new(app, label, Default::default())
            .build()
            .unwrap()
    });
    tauri::test::get_ipc_response(
        &window,
        tauri::webview::InvokeRequest {
            cmd: "folder_sync".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: if cfg!(any(windows, target_os = "android")) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: tauri::ipc::InvokeBody::Json(json!({"request":action})),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.to_string(),
        },
    )
    .map(|v| v.deserialize::<Value>().unwrap())
}
#[test]
fn only_main_window_can_manage_sync_and_no_setup_is_needed_to_list() {
    let home = tempfile::tempdir().unwrap();
    let app = mock_builder()
        .manage(folder_sync::Desktop::new(home.path().to_owned()))
        .invoke_handler(tauri::generate_handler![folder_sync::folder_sync])
        .build(mock_context(noop_assets()))
        .unwrap();
    assert_eq!(
        call(&app, "quick-search", json!({"op":"list"})).unwrap_err(),
        "desktop_only"
    );
    let cancel = json!({"op":"cancel_inspect","id":"check-1"});
    assert_eq!(
        call(&app, "quick-search", cancel.clone()).unwrap_err(),
        "desktop_only"
    );
    assert_eq!(call(&app, "main", cancel).unwrap(), Value::Null);
    assert_eq!(call(&app, "main", json!({"op":"list"})).unwrap(), json!([]));
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
}

fn desktop(home: &tempfile::TempDir, key: u8) -> tauri::App<tauri::test::MockRuntime> {
    let session = sag_folder_sync::FolderSync::open(
        home.path(),
        [key; 32],
        &std::env::var("SAG_SYNC_TEST_URL").unwrap(),
    )
    .unwrap();
    let desktop = folder_sync::Desktop::isolated(home.path().to_owned(), session);
    mock_builder()
        .manage(desktop)
        .invoke_handler(tauri::generate_handler![folder_sync::folder_sync])
        .build(mock_context(noop_assets()))
        .unwrap()
}
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn pair_two_desktop_windows_without_publication() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let root = a.path().join("项目");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("成果.md"), "首版").unwrap();
    let owner = desktop(&a, 1);
    let peer = desktop(&b, 2);
    assert_eq!(
        call(
            &owner,
            "main",
            json!({"op":"inspect","id":"check-1","path":root})
        )
        .unwrap()["files"],
        1
    );
    let manager = call(
        &owner,
        "main",
        json!({"op":"create","path":root,"mode":"two"}),
    )
    .unwrap();
    let sid = manager["sid"].clone();
    assert_eq!(
        call(&owner, "main", json!({"op":"sync","sid":sid})).unwrap()["sent"],
        1
    );
    let i = call(
        &owner,
        "main",
        json!({"op":"invite","sid":sid,"ttl":600,"note":"另一个窗口"}),
    )
    .unwrap();
    drop(owner);
    let bad = call(
        &peer,
        "main",
        json!({"op":"join","directory":b.path().join("尚不存在"),"link":i["link"],"code":i["code"]}),
    );
    assert_eq!(bad.unwrap_err(), "folder_unavailable");
    assert_eq!(
        call(&peer, "main", json!({"op":"list"})).unwrap(),
        json!([])
    );
    let info = call(
        &peer,
        "main",
        json!({"op":"join","directory":b.path(),"link":i["link"],"code":i["code"]}),
    )
    .unwrap();
    assert_eq!(info["name"], "项目");
    assert!(info["path"].is_null());
    std::fs::create_dir(b.path().join("项目")).unwrap();
    let target = call(
        &peer,
        "main",
        json!({"op":"suggest","directory":b.path(),"sid":sid}),
    )
    .unwrap();
    assert_eq!(target["name"], "项目 (2)");
    let cloud = b.path().join("OneDrive - Example");
    std::fs::create_dir(&cloud).unwrap();
    assert_eq!(
        call(
            &peer,
            "main",
            json!({"op":"suggest","directory":cloud,"sid":sid})
        )
        .unwrap()["cloud"],
        true
    );
    for invalid in ["../other", "..", "a/b", "nested\\folder", ""] {
        assert_eq!(
            call(
                &peer,
                "main",
                json!({"op":"bind","sid":sid,"directory":b.path(),"name":invalid})
            )
            .unwrap_err(),
            "invalid_path"
        );
    }
    assert_eq!(
        call(
            &peer,
            "main",
            json!({"op":"bind","sid":sid,"directory":b.path(),"name":"项目"})
        )
        .unwrap_err(),
        "name_collision"
    );
    let dest = b.path().join("项目 (2)");
    call(&peer, "main", json!({"op":"bind","sid":sid,"directory":b.path(),"name":dest.file_name().unwrap().to_str().unwrap()})).unwrap();
    assert_eq!(
        call(&peer, "main", json!({"op":"sync","sid":sid})).unwrap()["received"],
        1
    );
    assert_eq!(
        std::fs::read_to_string(dest.join("成果.md")).unwrap(),
        "首版"
    );
    let row = &call(&peer, "main", json!({"op":"list"})).unwrap()[0];
    assert_eq!(row["sid"], sid);
    assert_eq!(row["files"], 1);
    assert!(row["plan"]["next"].is_number());
    assert!(row["device"].is_null());
    assert!(row["bundle"].is_null());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn manage_devices_and_plan() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let root = a.path().join("项目");
    std::fs::create_dir(&root).unwrap();
    let dest = b.path().join("资料");
    let owner = desktop(&a, 1);
    let peer = desktop(&b, 2);
    let manager = call(
        &owner,
        "main",
        json!({"op":"create","path":root,"mode":"two"}),
    )
    .unwrap();
    let sid = &manager["sid"];
    let i = call(
        &owner,
        "main",
        json!({"op":"invite","sid":sid,"ttl":600,"note":"图书馆"}),
    )
    .unwrap();
    call(
        &peer,
        "main",
        json!({"op":"join","directory":b.path(),"link":i["link"],"code":i["code"]}),
    )
    .unwrap();
    call(&peer, "main", json!({"op":"bind","sid":sid,"directory":b.path(),"name":dest.file_name().unwrap().to_str().unwrap()})).unwrap();
    let info = call(&owner, "main", json!({"op":"status","sid":sid})).unwrap();
    let member = info["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["note"] == "图书馆")
        .unwrap();
    assert!(member["cert"].is_null());
    let device = &member["device"];
    call(
        &owner,
        "main",
        json!({"op":"update_note","sid":sid,"device":device,"note":"书房"}),
    )
    .unwrap();
    assert!(call(&owner, "main", json!({"op":"status","sid":sid}))
        .unwrap()
        .to_string()
        .contains("书房"));
    assert_eq!(
        call(&peer, "main", json!({"op":"available"})).unwrap(),
        json!([sid])
    );
    let p = call(
        &peer,
        "main",
        json!({"op":"configure","sid":sid,"manual":true,"paused":true}),
    )
    .unwrap();
    assert_eq!(p["paused"], true);
    assert_eq!(
        call(&peer, "main", json!({"op":"available"})).unwrap(),
        json!([])
    );
    assert!(call(&peer, "main", json!({"op":"close","sid":sid})).is_err());
    let extra = call(
        &owner,
        "main",
        json!({"op":"invite","sid":sid,"ttl":600,"note":""}),
    )
    .unwrap();
    call(
        &owner,
        "main",
        json!({"op":"cancel_invite","sid":sid,"iid":extra["iid"]}),
    )
    .unwrap();
    let updated = call(
        &owner,
        "main",
        json!({"op":"revoke","sid":sid,"device":device}),
    )
    .unwrap();
    assert_eq!(updated["devices"].as_array().unwrap().len(), 1);
    assert!(call(&peer, "main", json!({"op":"status","sid":sid})).is_err());
    call(&owner, "main", json!({"op":"close","sid":sid})).unwrap();
    assert!(root.exists() && dest.exists());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn resolve_and_restore_from_desktop() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let root = a.path().join("项目");
    std::fs::create_dir(&root).unwrap();
    let dest = b.path().join("资料");
    let owner = desktop(&a, 1);
    let peer = desktop(&b, 2);
    let manager = call(
        &owner,
        "main",
        json!({"op":"create","path":root,"mode":"two"}),
    )
    .unwrap();
    let sid = &manager["sid"];
    let i = call(
        &owner,
        "main",
        json!({"op":"invite","sid":sid,"ttl":600,"note":"图书馆"}),
    )
    .unwrap();
    call(
        &peer,
        "main",
        json!({"op":"join","directory":b.path(),"link":i["link"],"code":i["code"]}),
    )
    .unwrap();
    call(&peer, "main", json!({"op":"bind","sid":sid,"directory":b.path(),"name":dest.file_name().unwrap().to_str().unwrap()})).unwrap();
    let sync = |app: &tauri::App<tauri::test::MockRuntime>| {
        call(app, "main", json!({"op":"sync","sid":sid})).unwrap()
    };
    let name = "资料.md";
    let a_file = root.join(name);
    let b_file = dest.join(name);
    std::fs::write(&a_file, "初稿").unwrap();
    sync(&owner);
    sync(&peer);
    std::fs::write(&a_file, "新版").unwrap();
    std::fs::write(&b_file, "补充").unwrap();
    sync(&owner);
    sync(&peer);
    let history = call(&peer, "main", json!({"op":"history","sid":sid})).unwrap();
    assert_eq!(history["history"][0]["path"], name);
    let old = &history["history"][0]["id"];
    let conflict = &history["conflicts"][0]["id"];
    assert_eq!(
        call(
            &peer,
            "main",
            json!({"op":"compare","sid":sid,"cid":conflict})
        )
        .unwrap()["text"],
        "新版"
    );
    assert_eq!(
        call(
            &peer,
            "main",
            json!({"op":"preview","sid":sid,"cid":conflict})
        )
        .unwrap()["text"],
        "补充"
    );
    call(
        &peer,
        "main",
        json!({"op":"resolve","sid":sid,"cid":conflict,"choice":"both","expected":history["conflicts"][0]["current_version"]}),
    )
    .unwrap();
    sync(&peer);
    call(&peer, "main", json!({"op":"restore","sid":sid,"cid":old,"expected":history["history"][0]["current_version"]})).unwrap();
    assert_eq!(std::fs::read_to_string(&b_file).unwrap(), "初稿");
    sync(&peer);
    for file in std::fs::read_dir(&dest).unwrap() {
        std::fs::remove_file(file.unwrap().path()).unwrap()
    }
    let review = sync(&peer);
    assert!(review["review"]["paths"].as_array().unwrap().len() >= 2);
    call(
        &peer,
        "main",
        json!({"op":"confirm_deletions","sid":sid,"token":review["review"]["token"]}),
    )
    .unwrap();
    call(&peer, "main", json!({"op":"leave","sid":sid})).unwrap();
    assert_eq!(
        call(&peer, "main", json!({"op":"list"})).unwrap()[0]["archived"],
        true
    );
    assert_eq!(
        call(&peer, "main", json!({"op":"preview","sid":sid,"cid":old})).unwrap()["text"],
        "初稿"
    );
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn export_private_recovery_from_desktop_and_replace_owner() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let root = a.path().join("项目");
    std::fs::create_dir(&root).unwrap();
    let dest = b.path().join("资料");
    let owner = desktop(&a, 1);
    let peer = desktop(&b, 2);
    let manager = call(
        &owner,
        "main",
        json!({"op":"create","path":root,"mode":"two"}),
    )
    .unwrap();
    let sid = &manager["sid"];
    let i = call(
        &owner,
        "main",
        json!({"op":"invite","sid":sid,"ttl":600,"note":"图书馆"}),
    )
    .unwrap();
    call(
        &peer,
        "main",
        json!({"op":"join","directory":b.path(),"link":i["link"],"code":i["code"]}),
    )
    .unwrap();
    call(&peer, "main", json!({"op":"bind","sid":sid,"directory":b.path(),"name":dest.file_name().unwrap().to_str().unwrap()})).unwrap();
    let old = root.join("周报.md");
    std::fs::write(&old, "上次内容").unwrap();
    call(&owner, "main", json!({"op":"sync","sid":sid})).unwrap();
    std::fs::write(&old, "修改内容").unwrap();
    call(&owner, "main", json!({"op":"sync","sid":sid})).unwrap();
    let history = call(&owner, "main", json!({"op":"history","sid":sid})).unwrap();
    let id = &history["history"][0]["id"];
    let outside = tempfile::tempdir().unwrap();
    owner.manage(outside.path().to_owned());
    call(
        &owner,
        "main",
        json!({"op":"export_copy","sid":sid,"cid":id}),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(outside.path().join("周报.md")).unwrap(),
        "上次内容"
    );
    let pass = "offline backup example";
    let path = call(
        &owner,
        "main",
        json!({"op":"export_recovery","sid":sid,"pass":pass}),
    )
    .unwrap();
    let fresh = tempfile::tempdir().unwrap();
    let replacement = desktop(&fresh, 3);
    let info = call(
        &replacement,
        "main",
        json!({"op":"recover","path":path,"pass":pass}),
    )
    .unwrap();
    assert_eq!(info["sid"], *sid);
    assert_eq!(info["manager"], true);
    assert!(call(&owner, "main", json!({"op":"status","sid":sid})).is_err());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn automatic_first_round_after_restarting_with_bound_space() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let root = a.path().join("项目");
    std::fs::create_dir(&root).unwrap();
    let dest = b.path().join("资料");
    let owner = desktop(&a, 1);
    let peer = desktop(&b, 2);
    let manager = call(
        &owner,
        "main",
        json!({"op":"create","path":root,"mode":"two"}),
    )
    .unwrap();
    let sid = &manager["sid"];
    let i = call(
        &owner,
        "main",
        json!({"op":"invite","sid":sid,"ttl":600,"note":"图书馆"}),
    )
    .unwrap();
    call(
        &peer,
        "main",
        json!({"op":"join","directory":b.path(),"link":i["link"],"code":i["code"]}),
    )
    .unwrap();
    call(&peer, "main", json!({"op":"bind","sid":sid,"directory":b.path(),"name":dest.file_name().unwrap().to_str().unwrap()})).unwrap();
    std::fs::write(root.join("项目.md"), "第一轮").unwrap();
    drop(owner);
    let reopened = desktop(&a, 1);
    let rows = call(&reopened, "main", json!({"op":"list"})).unwrap();
    assert_eq!(rows[0]["missing"], false);
    let start = std::time::Instant::now();
    loop {
        let rows = call(&reopened, "main", json!({"op":"list"})).unwrap();
        if rows[0]["plan"]["last"].is_number() {
            break;
        }
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    call(&peer, "main", json!({"op":"sync","sid":sid})).unwrap();
    assert_eq!(
        std::fs::read_to_string(dest.join("项目.md")).unwrap(),
        "第一轮"
    );
    std::fs::rename(root, a.path().join("移动后")).unwrap();
    assert_eq!(
        call(&reopened, "main", json!({"op":"list"})).unwrap()[0]["missing"],
        true
    );
}
