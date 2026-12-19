use rusqlite::params;
use sag_core::docling::fingerprint;
use sag_core::store::{hash, path_text, Store};
use sag_core::transfer::*;
use sag_protocol::types::ConversionStorage;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

fn setup_source(temp: &Path) -> (PathBuf, PathBuf, String) {
    let data = temp.join("data");
    fs::create_dir_all(&data).unwrap();
    let store = Store::open(&data.join("sag.sqlite")).unwrap();
    let root = temp.join("docs");
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("alpha.md"), "# Alpha\n\nthe quick brown fox unicorn keyword\n").unwrap();
    fs::write(root.join("sub/beta.txt"), "second file with zebra phrase\n").unwrap();
    let root_text = store.add_root(&root).unwrap();
    store.scan_basic(&root_text, |_| {}).unwrap();
    drop(store);
    let root_canonical = root.canonicalize().unwrap();
    (data, root_canonical, root_text)
}

fn archive_entries(path: &Path) -> Vec<String> {
    let archive = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    let mut names = archive.file_names().map(str::to_owned).collect::<Vec<_>>();
    names.sort();
    names
}

fn fixture_archive(path: &Path, entries: &[(&str, &[u8], &str)]) {
    let file = File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    let manifest = Manifest {
        format: 1,
        created_at: 0,
        source_data_dir: "/old/data".into(),
        source_data_dir_alias: None,
        includes_files: false,
        includes_secrets: false,
        includes_converted: false,
        conversions: 0,
        conversion_storage: ConversionStorage::AppData,
        roots: Vec::new(),
        entries: entries
            .iter()
            .map(|(name, bytes, digest)| ManifestEntry { path: (*name).into(), size: bytes.len() as u64, sha256: (*digest).into() })
            .collect(),
    };
    zip.start_file("manifest.json", options).unwrap();
    serde_json::to_writer(&mut zip, &manifest).unwrap();
    for (name, bytes, _) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn export_and_import_roundtrip_keeps_index_searchable() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root, root_text) = setup_source(temp.path());
    let archive = temp.path().join("backup.zip");
    let summary = export(&data, &archive, &ExportOptions::default()).unwrap();
    assert_eq!(summary.roots, 1);
    assert_eq!(summary.files, 2);
    assert!(summary.includes_files);
    assert_eq!(summary.secrets, 0);
    let names = archive_entries(&archive);
    assert!(names.contains(&"manifest.json".to_string()));
    assert!(names.contains(&"data/sag.sqlite".to_string()));
    assert!(names.contains(&"files/docs/alpha.md".to_string()));
    assert!(names.contains(&"files/docs/sub/beta.txt".to_string()));
    assert!(names.iter().all(|name| !name.contains("credentials")));

    let target_data = temp.path().join("new-data");
    let files_dir = temp.path().join("restored");
    let summary = import(
        &archive,
        &ImportOptions { data_dir: target_data.clone(), files_dir: Some(files_dir.clone()), include_secrets: false },
    )
    .unwrap();
    assert_eq!(summary.roots, 1);
    assert_eq!(summary.files, 2);
    assert!(!summary.restored_secrets);
    assert!(!summary.skipped_secrets);
    let new_root = files_dir.canonicalize().unwrap().join("docs");
    assert_eq!(fs::read_to_string(new_root.join("alpha.md")).unwrap(), "# Alpha\n\nthe quick brown fox unicorn keyword\n");
    assert_eq!(fs::read_to_string(new_root.join("sub/beta.txt")).unwrap(), "second file with zebra phrase\n");
    assert!(Path::new(&root_text).is_dir());

    let store = Store::open(&target_data.join("sag.sqlite")).unwrap();
    let roots = store.roots().unwrap();
    assert_eq!(roots.len(), 1);
    assert_eq!(Path::new(&roots[0].path), new_root.as_path());
    assert_eq!(roots[0].path, path_text(&new_root).unwrap(), "root path must not gain a trailing separator");
    assert_eq!(roots[0].status, "pending");
    let hits = store.search_files("unicorn", &[], 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(Path::new(&hits[0].path), new_root.join("alpha.md").as_path());
    assert!(store.authorize(&new_root.join("alpha.md")).is_ok());
    assert_eq!(store.search_files("zebra", &[], 10).unwrap().len(), 1);
    // The restored file content still matches the stored hash, so reading works without re-indexing.
    let stored_hash: String = store
        .connection()
        .query_row(
            "SELECT hash FROM documents WHERE path=?1",
            [path_text(&new_root.join("alpha.md")).unwrap()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored_hash, fingerprint(&new_root.join("alpha.md")).unwrap());
}

#[test]
fn export_without_files_imports_into_empty_directory_without_files_dir() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root, root_text) = setup_source(temp.path());
    let archive = temp.path().join("light.zip");
    let summary = export(&data, &archive, &ExportOptions { include_files: false, ..ExportOptions::default() }).unwrap();
    assert!(!summary.includes_files);
    assert_eq!(summary.files, 0);
    assert!(archive_entries(&archive).iter().all(|name| !name.starts_with("files/")));

    let target_data = temp.path().join("new-data");
    let summary = import(&archive, &ImportOptions { data_dir: target_data.clone(), files_dir: None, include_secrets: false }).unwrap();
    assert_eq!(summary.roots, 1);
    assert_eq!(summary.files, 0);
    assert!(summary.warnings.iter().any(|warning| warning.contains("不包含原文件")));
    let store = Store::open(&target_data.join("sag.sqlite")).unwrap();
    let roots = store.roots().unwrap();
    assert_eq!(roots[0].path, root_text);
    assert_eq!(roots[0].status, "pending");
    assert_eq!(store.search_files("unicorn", &[], 10).unwrap().len(), 1);

    // A files directory is ignored when the archive carries none.
    let files_dir = temp.path().join("unused-files");
    let target_two = temp.path().join("new-data-two");
    let summary = import(&archive, &ImportOptions { data_dir: target_two, files_dir: Some(files_dir.clone()), include_secrets: false }).unwrap();
    assert!(summary.warnings.iter().any(|warning| warning.contains("--files-dir")));
    assert!(!files_dir.exists());
}

#[test]
fn secrets_are_excluded_by_default_and_restored_only_on_request() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root, _root_text) = setup_source(temp.path());
    fs::write(data.join("credentials.json"), r#"{"answer":"keep-secret"}"#).unwrap();
    fs::write(data.join("http-api.json"), r#"{"enabled":false,"host":"127.0.0.1","port":24681,"keys":[]}"#).unwrap();

    let plain = temp.path().join("plain.zip");
    export(&data, &plain, &ExportOptions::default()).unwrap();
    assert!(archive_entries(&plain).iter().all(|name| !name.contains("credentials") && !name.contains("http-api")));
    let target = temp.path().join("plain-data");
    let summary = import(&plain, &ImportOptions { data_dir: target.clone(), files_dir: Some(temp.path().join("plain-files")), include_secrets: true }).unwrap();
    assert!(!summary.restored_secrets);
    assert!(!summary.skipped_secrets);
    assert!(!target.join("credentials.json").exists());
    assert!(!target.join("http-api.json").exists());

    let full = temp.path().join("full.zip");
    let full_summary = export(&data, &full, &ExportOptions { include_secrets: true, ..ExportOptions::default() }).unwrap();
    assert_eq!(full_summary.secrets, 2);
    let names = archive_entries(&full);
    assert!(names.contains(&"data/credentials.json".to_string()));
    assert!(names.contains(&"data/http-api.json".to_string()));

    let skipped_target = temp.path().join("skipped-data");
    let summary = import(&full, &ImportOptions { data_dir: skipped_target.clone(), files_dir: Some(temp.path().join("skipped-files")), include_secrets: false }).unwrap();
    assert!(summary.skipped_secrets);
    assert!(!summary.restored_secrets);
    assert!(!skipped_target.join("credentials.json").exists());
    assert!(!skipped_target.join("http-api.json").exists());

    let restored_target = temp.path().join("restored-data");
    let summary = import(&full, &ImportOptions { data_dir: restored_target.clone(), files_dir: Some(temp.path().join("restored-files")), include_secrets: true }).unwrap();
    assert!(summary.restored_secrets);
    assert_eq!(fs::read_to_string(restored_target.join("credentials.json")).unwrap(), r#"{"answer":"keep-secret"}"#);
    let api: serde_json::Value = serde_json::from_slice(&fs::read(restored_target.join("http-api.json")).unwrap()).unwrap();
    assert_eq!(api["enabled"], serde_json::json!(false));
}

#[test]
fn library_conversion_outputs_are_bundled_with_the_root() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let store = Store::open(&data.join("sag.sqlite")).unwrap();
    let root = temp.path().join("docs");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("report.pdf"), b"pdf fixture").unwrap();
    let root_text = store.add_root(&root).unwrap();
    let mut settings = store.settings().unwrap();
    settings.conversion_storage = ConversionStorage::Library;
    store.save_settings(&settings).unwrap();
    let root_canonical = root.canonicalize().unwrap();
    let output = root_canonical.join(".sag-converted/report.pdf.md");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    fs::write(&output, "# Converted\nconverted pegasus body\n").unwrap();
    let output_text = path_text(&output).unwrap();
    store
        .connection()
        .execute(
            "INSERT INTO conversions(source,root,source_hash,output,output_hash,valid) VALUES(?1,?2,'h',?3,?4,1)",
            params![path_text(&root_canonical.join("report.pdf")).unwrap(), root_text, output_text, fingerprint(&output).unwrap()],
        )
        .unwrap();
    drop(store);

    let archive = temp.path().join("library.zip");
    let summary = export(&data, &archive, &ExportOptions { include_converted: true, ..ExportOptions::default() }).unwrap();
    let names = archive_entries(&archive);
    assert!(names.contains(&"files/docs/.sag-converted/report.pdf.md".to_string()));
    assert_eq!(summary.files, 2);

    let target_data = temp.path().join("new-data");
    let files_dir = temp.path().join("restored");
    import(&archive, &ImportOptions { data_dir: target_data.clone(), files_dir: Some(files_dir.clone()), include_secrets: false }).unwrap();
    let new_root = files_dir.canonicalize().unwrap().join("docs");
    let new_output = new_root.join(".sag-converted/report.pdf.md");
    assert_eq!(fs::read_to_string(&new_output).unwrap(), "# Converted\nconverted pegasus body\n");
    let store = Store::open(&target_data.join("sag.sqlite")).unwrap();
    let stored: String = store
        .connection()
        .query_row("SELECT output FROM conversions WHERE valid=1", [], |row| row.get(0))
        .unwrap();
    assert_eq!(Path::new(&stored), new_output.as_path());
}

#[test]
fn app_data_conversion_outputs_are_rehashed_for_the_new_root() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let store = Store::open(&data.join("sag.sqlite")).unwrap();
    let root = temp.path().join("docs");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("report.pdf"), b"pdf fixture").unwrap();
    let root_text = store.add_root(&root).unwrap();
    let root_canonical = root.canonicalize().unwrap();
    let old_hash = hash(root_text.as_bytes());
    let output = data.join(".sag-converted").join(&old_hash).join("report.pdf.md");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    fs::write(&output, "# Converted\nconverted orion body\n").unwrap();
    let output_text = path_text(&output).unwrap();
    store
        .connection()
        .execute(
            "INSERT INTO conversions(source,root,source_hash,output,output_hash,valid) VALUES(?1,?2,'h',?3,?4,1)",
            params![path_text(&root_canonical.join("report.pdf")).unwrap(), root_text, output_text, fingerprint(&output).unwrap()],
        )
        .unwrap();
    store
        .connection()
        .execute(
            "INSERT INTO documents(root,path,name,hash,mtime,size) VALUES(?1,?2,'report.pdf.md','h',0,0)",
            params![root_text, output_text],
        )
        .unwrap();
    drop(store);

    let archive = temp.path().join("appdata.zip");
    export(&data, &archive, &ExportOptions { include_converted: true, ..ExportOptions::default() }).unwrap();
    let names = archive_entries(&archive);
    assert!(names.contains(&format!("data/.sag-converted/{old_hash}/report.pdf.md")));

    let target_data = temp.path().join("new-data");
    let files_dir = temp.path().join("restored");
    import(&archive, &ImportOptions { data_dir: target_data.clone(), files_dir: Some(files_dir.clone()), include_secrets: false }).unwrap();
    let new_root = files_dir.canonicalize().unwrap().join("docs");
    let new_root_text = path_text(&new_root).unwrap();
    let new_hash = hash(new_root_text.as_bytes());
    let new_output = target_data.canonicalize().unwrap().join(".sag-converted").join(&new_hash).join("report.pdf.md");
    assert_eq!(fs::read_to_string(&new_output).unwrap(), "# Converted\nconverted orion body\n");
    let store = Store::open(&target_data.join("sag.sqlite")).unwrap();
    let stored: String = store
        .connection()
        .query_row("SELECT output FROM conversions WHERE valid=1", [], |row| row.get(0))
        .unwrap();
    assert_eq!(Path::new(&stored), new_output.as_path());
    let document: String = store
        .connection()
        .query_row("SELECT path FROM documents WHERE name='report.pdf.md'", [], |row| row.get(0))
        .unwrap();
    assert_eq!(Path::new(&document), new_output.as_path());
}

#[test]
fn import_rejects_nonempty_targets_and_missing_files_directory() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root, _root_text) = setup_source(temp.path());
    let archive = temp.path().join("backup.zip");
    export(&data, &archive, &ExportOptions::default()).unwrap();

    let missing_dir = temp.path().join("no-files-dir");
    let error = import(&archive, &ImportOptions { data_dir: missing_dir.clone(), files_dir: None, include_secrets: false }).unwrap_err();
    assert!(error.to_string().contains("--files-dir"), "{error}");
    assert!(!missing_dir.exists());

    let occupied = temp.path().join("occupied");
    fs::create_dir_all(&occupied).unwrap();
    fs::write(occupied.join("keep.txt"), "keep").unwrap();
    let error = import(&archive, &ImportOptions { data_dir: occupied.clone(), files_dir: Some(temp.path().join("f")), include_secrets: false }).unwrap_err();
    assert!(error.to_string().contains("空文件夹"), "{error}");
    assert_eq!(fs::read_to_string(occupied.join("keep.txt")).unwrap(), "keep");

    let existing_files = temp.path().join("existing-files");
    fs::create_dir_all(existing_files.join("docs")).unwrap();
    fs::write(existing_files.join("docs/keep.txt"), "keep").unwrap();
    let target = temp.path().join("fresh-data");
    let error = import(&archive, &ImportOptions { data_dir: target.clone(), files_dir: Some(existing_files.clone()), include_secrets: false }).unwrap_err();
    assert!(error.to_string().contains("已存在"), "{error}");
    assert!(!target.exists());
    assert_eq!(fs::read_to_string(existing_files.join("docs/keep.txt")).unwrap(), "keep");
}

#[test]
fn import_rejects_tampered_and_unsafe_archives() {
    let temp = tempfile::tempdir().unwrap();
    let database = b"fake database";
    let wrong_hash = "0".repeat(64);
    let tampered = temp.path().join("tampered.zip");
    fixture_archive(&tampered, &[("data/sag.sqlite", database, wrong_hash.as_str())]);
    let target = temp.path().join("tampered-data");
    let error = import(&tampered, &ImportOptions { data_dir: target.clone(), files_dir: None, include_secrets: false }).unwrap_err();
    assert!(error.to_string().contains("校验失败"), "{error}");
    assert!(!target.exists());

    let unsafe_archive = temp.path().join("unsafe.zip");
    let good_hash = hash(database);
    fixture_archive(&unsafe_archive, &[("data/sag.sqlite", database, good_hash.as_str()), ("data/../evil.txt", b"evil", good_hash.as_str())]);
    let target = temp.path().join("unsafe-data");
    let error = import(&unsafe_archive, &ImportOptions { data_dir: target.clone(), files_dir: None, include_secrets: false }).unwrap_err();
    assert!(error.to_string().contains("不安全的路径"), "{error}");
    assert!(!target.exists());
    assert!(!temp.path().join("evil.txt").exists());

    let not_zip = temp.path().join("not-a-zip.zip");
    fs::write(&not_zip, "plain text").unwrap();
    let target = temp.path().join("not-zip-data");
    let error = import(&not_zip, &ImportOptions { data_dir: target.clone(), files_dir: None, include_secrets: false }).unwrap_err();
    assert!(error.to_string().contains("ZIP"), "{error}");
    assert!(!target.exists());
}

#[test]
fn inspect_reports_archive_contents_without_importing() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root, root_text) = setup_source(temp.path());
    fs::write(data.join("credentials.json"), r#"{"answer":"keep-secret"}"#).unwrap();
    let archive = temp.path().join("info.zip");
    export(&data, &archive, &ExportOptions { include_secrets: true, ..ExportOptions::default() }).unwrap();
    let info = inspect(&archive).unwrap();
    assert!(info.includes_files);
    assert!(!info.includes_converted);
    assert_eq!(info.files, 2);
    assert_eq!(info.secrets, 1);
    assert_eq!(info.conversions, 0);
    assert_eq!(info.roots.len(), 1);
    assert_eq!(info.roots[0].name, "docs");
    assert_eq!(info.roots[0].source, root_text);
    assert_eq!(info.roots[0].archive, "docs");
    assert_eq!(info.roots[0].files, 2);
    assert_eq!(info.archive_bytes, fs::metadata(&archive).unwrap().len());

    let light = temp.path().join("light.zip");
    export(&data, &light, &ExportOptions { include_files: false, ..ExportOptions::default() }).unwrap();
    let info = inspect(&light).unwrap();
    assert!(!info.includes_files);
    assert_eq!(info.files, 0);
    assert_eq!(info.secrets, 0);

    let error = inspect(&temp.path().join("missing.zip")).unwrap_err();
    assert!(error.to_string().contains("无法打开归档"), "{error}");
}

#[test]
fn missing_source_files_are_reported_and_skipped() {
    let temp = tempfile::tempdir().unwrap();
    let (data, root, _root_text) = setup_source(temp.path());
    fs::remove_file(root.join("sub/beta.txt")).unwrap();
    let archive = temp.path().join("partial.zip");
    let summary = export(&data, &archive, &ExportOptions::default()).unwrap();
    assert_eq!(summary.files, 1);
    assert!(summary.warnings.iter().any(|warning| warning.contains("beta.txt")));
    assert!(archive_entries(&archive).iter().all(|name| !name.contains("beta.txt")));
}
