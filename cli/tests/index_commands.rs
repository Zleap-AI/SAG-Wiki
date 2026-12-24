#[allow(dead_code)]
mod support;

use serde_json::Value;
use std::{fs, path::Path, process::Command};

#[test]
fn removed_file_stays_out_of_search_after_restart_and_rebuild_until_restored() {
    use std::time::{Duration, Instant};

    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let _cleanup = support::ServiceCleanup(data.clone());
    let project = temp.path().join("project");
    fs::create_dir(&project).unwrap();
    let source = project.join("local notes.md");
    let original = "single-file removal fixture\n";
    fs::write(&source, original).unwrap();
    fs::write(project.join("sibling.md"), original).unwrap();

    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sag"))
            .env("SAG_DATA_DIR", &data)
            .current_dir(&project)
            .args(args)
            .output()
            .unwrap()
    };
    let succeeded = |args: &[&str]| {
        let result = run(args);
        assert!(
            result.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        result.stdout
    };
    let verify = |count| {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let output = run(&["check", ".", "--json"]);
            let status: Value = serde_json::from_slice(&output.stdout).unwrap();
            if output.status.success() {
                assert_eq!(status["index_ready"], true);
                assert_eq!(status["indexed_files"], count);
                break;
            }
            assert_eq!(output.status.code(), Some(1), "{status}");
            assert!(
                status["roots"].as_array().unwrap().iter().all(|root| root["error"].is_null()),
                "{status}"
            );
            assert!(Instant::now() < deadline, "index did not finish: {status}");
            std::thread::sleep(Duration::from_millis(20));
        }
        let matches = succeeded(&["-F", "single-file removal fixture", ".", "-l", "--json"]);
        let matches: Value = serde_json::from_slice(&matches).unwrap();
        let files = matches["files"].as_array().unwrap();
        assert_eq!(files.len(), count);
        assert!(files.iter().any(|file| Path::new(file["path"].as_str().unwrap()).ends_with("sibling.md")));
        assert_eq!(
            files.iter().any(|file| Path::new(file["path"].as_str().unwrap()).ends_with("local notes.md")),
            count == 2
        );
        assert_eq!(fs::read_to_string(&source).unwrap(), original);
    };

    succeeded(&["add", "."]);
    verify(2);
    succeeded(&["remove", "local notes.md"]);
    verify(1);

    succeeded(&["service", "restart"]);
    verify(1);

    tokio::runtime::Runtime::new().unwrap().block_on(async {
        use sag_protocol::{Operation, Output};

        let path = project.canonicalize().unwrap().to_str().unwrap().to_owned();
        let client = sag_client::Client::connect(&data).await.unwrap().unwrap();
        let timeout = Duration::from_secs(10);
        let options = client.call(Operation::GetFolderIndexOptions { path: path.clone() }, timeout).await.unwrap();
        let Output::FolderIndexOptions(options) = options else { panic!("expected folder index options") };
        client.call(Operation::SaveFolderIndexOptions { path, options, rebuild: true }, timeout).await.unwrap();
    });
    verify(1);

    assert!(!run(&["add", "local notes.md", "--types", "md"]).status.success());
    succeeded(&["add", source.to_str().unwrap()]);
    verify(2);
}

#[test]
fn list_and_check_distinguish_parent_coverage_exclusions_and_empty_directories() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let _cleanup = support::ServiceCleanup(data.clone());
    let store = sag_core::store::Store::open(&data.join("sag.sqlite")).unwrap();
    let mut settings = store.settings().unwrap();
    settings.file_types.code = true;
    store.save_settings(&settings).unwrap();
    drop(store);
    let project = temp.path().join("项目 space");
    for directory in ["src/nested", "ignored", "private", "removed", "empty", ".hidden"] {
        fs::create_dir_all(project.join(directory)).unwrap();
    }
    for file in ["src/main.rs", "src/nested/helper.rs", "ignored/note.md", "private/note.md", "removed/note.md", ".hidden/note.md"] {
        fs::write(project.join(file), "Searchable fixture content.\n").unwrap();
    }
    fs::write(project.join(".gitignore"), "ignored/\n").unwrap();
    fs::write(project.join(".sagignore"), "private/\n").unwrap();
    let project = project.canonicalize().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sag"))
            .env("SAG_DATA_DIR", &data).current_dir(&project).args(args).output().unwrap()
    };
    let empty = run(&["list", "--json"]);
    assert!(empty.status.success(), "{}", String::from_utf8_lossy(&empty.stderr));
    assert_eq!(serde_json::from_slice::<Value>(&empty.stdout).unwrap(), serde_json::json!([]));
    let status_before = run(&["status"]);
    assert!(status_before.status.success());
    let status_text = String::from_utf8(status_before.stdout.clone()).unwrap();
    assert!(status_text.contains("服务版本："));
    assert!(status_text.contains("CLI 接入：true"));
    assert!(status_text.contains("JEV 已配置：false"));
    assert!(!status_text.contains("索引"));
    assert!(!status_text.contains("目录："));
    let missing = run(&["check", "--json"]);
    assert_eq!(missing.status.code(), Some(1));
    assert_eq!(serde_json::from_slice::<Value>(&missing.stdout).unwrap()["coverage"], "none");

    assert!(run(&["add", "src"]).status.success());
    let status_after = Command::new(env!("CARGO_BIN_EXE_sag"))
        .env("SAG_DATA_DIR", &data).current_dir(project.join("src"))
        .arg("status").output().unwrap();
    assert!(status_after.status.success());
    assert_eq!(status_before.stdout, status_after.stdout);
    let partial = run(&["check", "--json"]);
    assert_eq!(partial.status.code(), Some(1));
    let partial: Value = serde_json::from_slice(&partial.stdout).unwrap();
    assert_eq!(partial["coverage"], "partial");
    assert_eq!(partial["indexed_files"], 2);
    let partial_text = run(&["check"]);
    assert!(String::from_utf8(partial_text.stdout).unwrap().contains("仅部分子目录已加入索引"));
    for directory in ["src", "src/nested"] {
        let checked = run(&["check", directory, "--json"]);
        assert!(checked.status.success(), "{}", String::from_utf8_lossy(&checked.stderr));
        let checked: Value = serde_json::from_slice(&checked.stdout).unwrap();
        assert_eq!(checked["coverage"], "included");
        assert_eq!(checked["index_ready"], true);
        assert_eq!(checked["enabled"], true);
    }
    let listed = run(&["list", "--json"]);
    assert!(listed.status.success());
    let listed: Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["path"], project.join("src").to_str().unwrap());
    assert_eq!(listed[0]["count"], 2);
    assert_eq!(listed[0]["status"], "ready");
    assert!(String::from_utf8(run(&["list"]).stdout).unwrap().contains("已就绪\t2 个文件"));

    assert!(run(&["add"]).status.success());
    assert!(run(&["remove", "removed"]).status.success());
    for directory in ["ignored", "private", "removed", ".hidden"] {
        let checked = run(&["check", directory, "--json"]);
        assert_eq!(checked.status.code(), Some(1), "{directory}");
        let checked: Value = serde_json::from_slice(&checked.stdout).unwrap();
        assert_eq!(checked["coverage"], "excluded", "{directory}");
        assert_eq!(checked["indexed_files"], 0);
    }
    let empty_directory = run(&["check", "empty", "--json"]);
    assert_eq!(empty_directory.status.code(), Some(1));
    let checked: Value = serde_json::from_slice(&empty_directory.stdout).unwrap();
    assert_eq!(checked["coverage"], "included");
    assert_eq!(checked["indexed_files"], 0);
    let sibling = project.with_file_name("项目 space-other");
    fs::create_dir(&sibling).unwrap();
    let outside = run(&["check", sibling.to_str().unwrap(), "--json"]);
    assert_eq!(outside.status.code(), Some(1));
    assert_eq!(serde_json::from_slice::<Value>(&outside.stdout).unwrap()["coverage"], "none");
    let invalid = run(&["check", "src/main.rs"]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(String::from_utf8(invalid.stderr).unwrap().contains("必须是目录"));
}

#[test]
fn add_selects_extensions_persists_them_and_replaces_only_the_requested_scope() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let _cleanup = support::ServiceCleanup(data.clone());
    let project = temp.path().join("项目 formats");
    fs::create_dir_all(project.join("child")).unwrap();
    let sources = [
        ("readme.MD", "format fixture markdown"),
        ("main.py", "format fixture python"),
        ("main.js", "format fixture javascript"),
        ("settings.json", "{\"fixture\":\"format fixture json\"}"),
        ("page.html", "<p>format fixture html</p>"),
        ("child/main.ts", "format fixture typescript"),
        ("child/main.js", "format fixture child javascript"),
        ("ignored.ts", "format fixture ignored"),
    ];
    for (name, content) in sources { fs::write(project.join(name), content).unwrap(); }
    fs::write(project.join(".sagignore"), "# User rule\nignored.ts\n").unwrap();
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_sag"))
        .env("SAG_DATA_DIR", &data).current_dir(&project).args(args).output().unwrap();
    let check = |directory: &str| {
        let output = run(&["check", directory, "--json"]);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let matches = || {
        let output = run(&["-F", "format fixture", ".", "-l", "--json"]);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["files"].as_array().unwrap()
            .iter().map(|file| file["path"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    for types in ["zip", "md,exe", "", "md,,py", "../md", "md,bad*ext"] {
        let output = run(&["add", "--types", types]);
        assert!(!output.status.success(), "accepted {types}");
        assert_eq!(fs::read_to_string(project.join(".sagignore")).unwrap(), "# User rule\nignored.ts\n");
    }
    let missing = run(&["check", "--json"]);
    assert_eq!(serde_json::from_slice::<Value>(&missing.stdout).unwrap()["coverage"], "none");
    let added = run(&["add", "--types", ".MD,py,TS,md", "--json"]);
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    assert_eq!(check(".")["extensions"], serde_json::json!(["md", "py", "ts"]));
    assert_eq!(check(".")["indexed_files"], 3);
    let files = matches();
    assert_eq!(files.len(), 3);
    assert!(files.iter().any(|path| path.ends_with("readme.MD")));
    assert!(files.iter().any(|path| path.ends_with("main.py")));
    assert!(files.iter().any(|path| Path::new(path).ends_with("child/main.ts")));
    assert!(run(&["add"]).status.success());
    assert_eq!(check(".")["extensions"], serde_json::json!(["md", "py", "ts"]));
    assert!(String::from_utf8(run(&["check"]).stdout).unwrap().contains("索引格式：md,py,ts"));
    assert!(run(&["service", "stop"]).status.success());
    // The next command starts the service, whose startup rescan is asynchronous.
    // Only a real pending scan may be waited on; errors or lost coverage fail.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let output = run(&["check", ".", "--json"]);
        let diagnostic = format!("status={} stdout={} stderr={}", output.status,
            String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        let checked: Value = serde_json::from_slice(&output.stdout).expect(&diagnostic);
        assert_eq!(checked["coverage"], "included", "{diagnostic}");
        assert_eq!(checked["enabled"], true, "{diagnostic}");
        assert_eq!(checked["indexed_files"], 3, "{diagnostic}");
        assert_eq!(checked["extensions"], serde_json::json!(["md", "py", "ts"]), "{diagnostic}");
        if output.status.success() {
            assert_eq!(checked["index_ready"], true, "{diagnostic}");
            break;
        }
        assert_eq!(output.status.code(), Some(1), "{diagnostic}");
        assert_eq!(checked["index_ready"], false, "{diagnostic}");
        let roots = checked["roots"].as_array().expect(&diagnostic);
        assert!(roots.iter().any(|root| matches!(root["status"].as_str(), Some("pending" | "indexing"))), "{diagnostic}");
        assert!(roots.iter().all(|root| root["error"].is_null()
            && matches!(root["status"].as_str(), Some("pending" | "indexing" | "ready"))), "{diagnostic}");
        assert!(std::time::Instant::now() < deadline, "Startup rescan timed out: {diagnostic}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(check(".")["indexed_files"], 3);
    assert_eq!(check(".")["extensions"], serde_json::json!(["md", "py", "ts"]));

    // A child selection updates that subtree while retaining the parent's selection.
    let child = run(&["add", "child", "--types", "js"]);
    assert!(child.status.success(), "{}", String::from_utf8_lossy(&child.stderr));
    assert_eq!(check("child")["extensions"], serde_json::json!(["js"]));
    assert_eq!(check(".")["extensions"], serde_json::json!(["md", "py", "ts"]));
    let files = matches();
    assert_eq!(files.len(), 3);
    assert!(files.iter().any(|path| Path::new(path).ends_with("child/main.js")));
    assert!(!files.iter().any(|path| path.ends_with("main.ts")));
    assert!(files.iter().any(|path| path.ends_with("main.py")));

    let replaced = run(&["add", "--types", "html,json"]);
    assert!(replaced.status.success(), "{}", String::from_utf8_lossy(&replaced.stderr));
    // The explicit child selection remains in effect.
    assert_eq!(check(".")["extensions"], serde_json::json!(["html", "json"]));
    assert_eq!(check(".")["indexed_files"], 3);
    let files = matches();
    assert!(files.iter().any(|path| path.ends_with("page.html")));
    assert!(files.iter().any(|path| path.ends_with("settings.json")));
    assert!(files.iter().any(|path| Path::new(path).ends_with("child/main.js")));
    for (name, content) in sources { assert_eq!(fs::read_to_string(project.join(name)).unwrap(), content); }
    let rules = fs::read_to_string(project.join(".sagignore")).unwrap();
    assert!(rules.starts_with("# User rule\nignored.ts\n"));
    assert_eq!(rules.matches("# SAG Wiki index options: begin").count(), 1);
    assert!(run(&["service", "stop"]).status.success());
    let store = sag_core::store::Store::open(&data.join("sag.sqlite")).unwrap();
    let files = store.files().unwrap();
    assert_eq!(files.len(), 3);
    for name in ["page.html", "settings.json", "child/main.js"] {
        assert!(files.iter().any(|file| Path::new(&file.path).ends_with(name)), "missing index entry: {name}");
    }
}

#[test]
fn add_supports_builtin_documents_without_docling() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let _cleanup = support::ServiceCleanup(data.clone());
    let project = temp.path().join("documents");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("table.csv"), "name,value\n张三,builtindocumentevidence\n").unwrap();
    fs::write(project.join("note.md"), "excludedmarkdown").unwrap();
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_sag"))
        .env("SAG_DATA_DIR", &data).current_dir(&project).args(args).output().unwrap();
    let added = run(&["add", "--types", "csv", "--json"]);
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    let check = run(&["check", "--json"]);
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
    let check: Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(check["extensions"], serde_json::json!(["csv"]));
    assert_eq!(check["indexed_files"], 1);
    assert!(run(&["service", "stop"]).status.success());
    let store = sag_core::store::Store::open(&data.join("sag.sqlite")).unwrap();
    let files = store.files().unwrap();
    assert_eq!(files.len(), 1);
    let converted = Path::new(&files[0].path);
    assert!(converted.starts_with(data.canonicalize().unwrap()));
    assert!(fs::read_to_string(converted).unwrap().contains("builtindocumentevidence"));
    assert_eq!(
        files[0].source_path.as_deref(),
        project.join("table.csv").canonicalize().unwrap().to_str()
    );
    assert!(!project.join(".sag-converted").exists());
    assert!(!data.join("docling").exists());
    assert_eq!(fs::read_to_string(project.join("note.md")).unwrap(), "excludedmarkdown");
}

#[test]
fn find_uses_library_scopes_and_finds_unindexed_names_without_a_model() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let _cleanup = support::ServiceCleanup(data.clone());
    let root = temp.path().join("project");
    let images = root.join("图 片");
    fs::create_dir_all(&images).unwrap();
    fs::create_dir(root.join("archive")).unwrap();
    fs::create_dir(temp.path().join("outside")).unwrap();
    fs::write(root.join(".sagignore"), "ignored.png\n").unwrap();
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_sag"))
        .env("SAG_DATA_DIR", &data).current_dir(&root).args(args).output().unwrap();
    let success = |args: &[&str]| {
        let output = run(args);
        assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
        output
    };
    success(&["add"]);
    // Add the files after scanning. No Markdown references them.
    fs::write(images.join("接线图.PNG"), []).unwrap();
    fs::write(images.join("ignored.png"), []).unwrap();
    fs::write(root.join("archive/other.png"), []).unwrap();
    let first = success(&["find", ".png", "图 片", "--json"]);
    let page: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(page["total"], 1);
    let hit = &page["results"][0];
    assert_eq!(hit["name"], "接线图.PNG");
    assert_eq!(hit["directory"], false);
    assert_eq!(Path::new(hit["path"].as_str().unwrap()), images.join("接线图.PNG").canonicalize().unwrap());
    let both = success(&["find", ".PNG", "--path", "图 片", "--path", "archive", "--json"]);
    assert_eq!(serde_json::from_slice::<Value>(&both.stdout).unwrap()["total"], 2);
    let text = String::from_utf8(success(&["find", "接线"]).stdout).unwrap();
    assert_eq!(Path::new(text.trim()), Path::new("图 片/接线图.PNG"));
    let folder = String::from_utf8(success(&["find", "ARCH"]).stdout).unwrap();
    assert_eq!(folder.trim(), format!("archive{}", std::path::MAIN_SEPARATOR));
    assert!(success(&["find", "absent"]).stdout.is_empty());
    for n in 0..21 {
        fs::write(images.join(format!("page-{n:02}.zip")), []).unwrap();
    }
    let first = success(&["find", "page-"]);
    assert_eq!(String::from_utf8(first.stdout).unwrap().lines().count(), 20);
    assert!(String::from_utf8(first.stderr).unwrap().contains("--page 2"));
    let last = success(&["find", "page-", "--page", "2", "--json"]);
    let page: Value = serde_json::from_slice(&last.stdout).unwrap();
    assert_eq!(page["results"][0]["name"], "page-20.zip");
    assert!(page["next_page"].is_null());
    assert!(!run(&["find", " "]).status.success());
    assert!(!run(&["find", "x", "--page", "0"]).status.success());
    assert!(!run(&["find", "x", "--path", "archive", "--path", "../outside"]).status.success());
    assert!(!run(&["find", "x", "archive", "--path", "archive"]).status.success());
    success(&["service", "stop"]);
    fs::write(data.join("cli-access.json"), r#"{"enabled":false}"#).unwrap();
    let disabled = run(&["find", ".png"]);
    assert!(!disabled.status.success());
    assert!(String::from_utf8_lossy(&disabled.stderr).contains("CLI 接入未启用"));
}
