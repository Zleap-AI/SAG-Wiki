use sag_folder_sync::{FolderSync, Mode};
use std::fs;
use tempfile::TempDir;

fn client(home: &TempDir, secret: u8) -> FolderSync {
    let origin =
        std::env::var("SAG_SYNC_TEST_URL").expect("start an isolated local SAG-Publish first");
    let trash = home.path().join("Trash");
    FolderSync::open(home.path(), [secret; 32], &origin)
        .unwrap()
        .with_trash(move |path| {
            fs::create_dir_all(&trash)?;
            fs::rename(path, trash.join(path.file_name().unwrap()))?;
            Ok(())
        })
}
#[test]
fn local_key_new_library_and_restart_never_request_legacy_credentials() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("library");
    let keys = temp.path().join("keys");
    let open = |home: &std::path::Path| {
        FolderSync::open_local(home, &keys, "https://sag.wiki", || {
            panic!("no legacy credentials needed")
        })
    };
    fs::write(&keys, b"occupied").unwrap();
    assert_eq!(
        open(&home).err().unwrap().to_string(),
        "local_key_unavailable"
    );
    fs::remove_file(&keys).unwrap();
    drop(open(&home).unwrap());
    let file = fs::read_dir(&keys).unwrap().next().unwrap().unwrap().path();
    let saved = fs::read(&file).unwrap();
    assert_eq!(saved.len(), 32);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&keys).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let moved = temp.path().join("moved");
    fs::rename(&home, &moved).unwrap();
    drop(open(&moved).unwrap());
    assert_eq!(fs::read_dir(&keys).unwrap().count(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(open(&moved).is_err());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    }
    fs::write(&file, [0; 32]).unwrap();
    assert!(open(&moved).is_err());
    assert_eq!(fs::read(&file).unwrap(), [0; 32]);
    fs::remove_file(&file).unwrap();
    assert!(open(&moved).is_err());
    assert_eq!(fs::read_dir(&keys).unwrap().count(), 0);
    fs::write(&file, saved).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    }
    drop(open(&moved).unwrap());
}

#[test]
fn local_key_empty_old_database_needs_no_keychain() {
    let home = TempDir::new().unwrap();
    let keys = TempDir::new().unwrap();
    let origin = "https://sag.wiki";
    drop(FolderSync::open(home.path(), [1; 32], origin).unwrap());
    FolderSync::open_local(home.path(), &keys.path().join("keys"), origin, || panic!()).unwrap();
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn local_key_migrates_membership_and_history_once_including_archived_folders() {
    let p = paired(Mode::Two);
    let dir = TempDir::new().unwrap();
    let keys = dir.path().join("keys");
    let origin = std::env::var("SAG_SYNC_TEST_URL").unwrap();
    fs::write(p.dir.join("计划.md"), "周一交稿").unwrap();
    p.peer.sync(&p.sid).unwrap();
    p.owner.sync(&p.sid).unwrap();
    drop(p.owner);

    for (home, secret, archived) in [(&p._a, 1, false), (&p._b, 2, true)] {
        assert!(
            FolderSync::open_local(home.path(), &keys, &origin, || anyhow::bail!("denied"))
                .is_err()
        );
        assert!(FolderSync::open_local(home.path(), &keys, &origin, || Ok([99; 32])).is_err());
        drop(FolderSync::open_local(home.path(), &keys, &origin, || Ok([secret; 32])).unwrap());
        let client = FolderSync::open_local(home.path(), &keys, &origin, || panic!()).unwrap();
        let folders = if archived {
            client.archives()
        } else {
            client.spaces()
        }
        .unwrap();
        assert_eq!(folders[0].sid, p.sid);
        let first = client
            .history(&p.sid)
            .unwrap()
            .into_iter()
            .find(|v| v.version == 1)
            .unwrap();
        assert_eq!(
            client.preview(&p.sid, &first.id).unwrap(),
            "周五交稿".as_bytes()
        );
        if !archived {
            fs::write(p.root.join("计划.md"), "周二交稿").unwrap();
            assert_eq!(client.sync(&p.sid).unwrap().sent, 1);
            assert_eq!(p.peer.sync(&p.sid).unwrap().received, 1);
            assert_eq!(
                fs::read_to_string(p.dir.join("计划.md")).unwrap(),
                "周二交稿"
            );
            p.peer.leave(&p.sid).unwrap();
        }
    }
    assert_eq!(fs::read_dir(keys).unwrap().count(), 2);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn join_while_owner_is_offline() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let root = a.path().join("项目资料");
    fs::create_dir(&root).unwrap();
    let owner = client(&a, 1);
    let info = owner.create(&root, Mode::One).unwrap();
    let invite = owner.invite(&info.sid, 600, "笔记本").unwrap();
    assert!(invite.link.starts_with("https://sag.wiki/s/"));
    assert_eq!(invite.code.replace('-', "").len(), 26);
    drop(owner);
    let peer = client(&b, 2);
    let joined = peer.join(&invite.link, &invite.code).unwrap();
    assert_eq!(joined.name, "项目资料");
    assert_eq!(joined.mode, Mode::One);
    assert!(!joined.manager);
    assert!(joined.path.is_none());
    drop(peer);
    let peer = client(&b, 2);
    assert_eq!(peer.spaces().unwrap()[0].sid, info.sid);
    assert!(peer.status(&info.sid).is_ok());
    assert!(peer.invite(&info.sid, 600, "").is_err());
}
const RED_PNG:&str="iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP4z8DwHwAFAAH/VscvDQAAAABJRU5ErkJggg==";
fn picture() -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(RED_PNG)
        .unwrap()
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn offline_folder_transfer() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let root = a.path().join("项目资料");
    fs::create_dir_all(root.join("文稿/空目录")).unwrap();
    fs::create_dir_all(root.join("相册")).unwrap();
    fs::write(root.join("相册/封面.PNG"), picture()).unwrap();
    fs::write(root.join("单独.png"), picture()).unwrap();
    fs::write(
        root.join("文稿/计划.md"),
        "周五交付\r\n![图](../相册/封面.PNG)\r\n",
    )
    .unwrap();
    fs::write(root.join("ignored.pdf"), "skip").unwrap();
    let owner = client(&a, 1);
    let info = owner.create(&root, Mode::One).unwrap();
    let report = owner.sync(&info.sid).unwrap();
    assert_eq!(report.sent, 3);
    let invite = owner.invite(&info.sid, 600, "").unwrap();
    drop(owner);
    let peer = client(&b, 2);
    let joined = peer.join(&invite.link, &invite.code).unwrap();
    let target = b.path().join(&joined.name);
    peer.bind(&joined.sid, &target).unwrap();
    let report = peer.sync(&joined.sid).unwrap();
    assert_eq!(report.received, 3);
    assert!(target.join("文稿/空目录").is_dir());
    for name in ["文稿/计划.md", "相册/封面.PNG", "单独.png"] {
        assert_eq!(
            fs::read(target.join(name)).unwrap(),
            fs::read(root.join(name)).unwrap()
        );
    }
    assert!(!target.join("ignored.pdf").exists());
    let again = client(&b, 2).sync(&joined.sid).unwrap();
    assert_eq!((again.sent, again.received), (0, 0));
}
fn enroll(owner: &FolderSync, sid: &str, peer: &FolderSync, note: &str, target: &std::path::Path) {
    let invite = owner.invite(sid, 600, note).unwrap();
    peer.join(&invite.link, &invite.code).unwrap();
    peer.bind(sid, target).unwrap();
}
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn revoke_and_rotate_with_offline_member() {
    let (a, b, c) = (
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
        TempDir::new().unwrap(),
    );
    let owner = client(&a, 1);
    let peer = client(&b, 2);
    let root = a.path().join("资料");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("原文.md"), "初稿").unwrap();
    let sid = owner.create(&root, Mode::Two).unwrap().sid;
    owner.sync(&sid).unwrap();
    let bdir = b.path().join("工作");
    let cdir = c.path().join("资料");
    enroll(&owner, &sid, &peer, "办公室", &bdir);
    peer.sync(&sid).unwrap();
    enroll(&owner, &sid, &client(&c, 3), "家里", &cdir);
    let status = owner.status(&sid).unwrap();
    let dev = &status
        .devices
        .iter()
        .find(|m| m.note == "办公室")
        .unwrap()
        .device;
    owner.revoke(&sid, dev).unwrap();
    assert_eq!(owner.status(&sid).unwrap().epoch, 2);
    assert!(peer.sync(&sid).is_err());
    assert_eq!(fs::read_to_string(bdir.join("原文.md")).unwrap(), "初稿");
    fs::write(root.join("会议.md"), "更新").unwrap();
    assert_eq!(owner.sync(&sid).unwrap().sent, 1);
    let other = client(&c, 3);
    other.sync(&sid).unwrap();
    assert_eq!(fs::read_to_string(cdir.join("原文.md")).unwrap(), "初稿");
    assert_eq!(fs::read_to_string(cdir.join("会议.md")).unwrap(), "更新");
    fs::write(cdir.join("回复.md"), "收到").unwrap();
    other.sync(&sid).unwrap();
    owner.sync(&sid).unwrap();
    assert_eq!(fs::read_to_string(root.join("回复.md")).unwrap(), "收到");
    assert!(!bdir.join("会议.md").exists());
}
struct Pair {
    _a: TempDir,
    _b: TempDir,
    owner: FolderSync,
    peer: FolderSync,
    root: std::path::PathBuf,
    dir: std::path::PathBuf,
    sid: String,
}
fn paired(mode: Mode) -> Pair {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let owner = client(&a, 1);
    let peer = client(&b, 2);
    let root = a.path().join("我的项目");
    let dir = b.path().join("合作");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("计划.md"), "周五交稿").unwrap();
    let sid = owner.create(&root, mode).unwrap().sid;
    owner.sync(&sid).unwrap();
    enroll(&owner, &sid, &peer, "工位", &dir);
    peer.sync(&sid).unwrap();
    Pair {
        _a: a,
        _b: b,
        owner,
        peer,
        root,
        dir,
        sid,
    }
}
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn edited_markdown_roundtrips_without_reupload() {
    let p = paired(Mode::Two);
    fs::write(p.dir.join("计划.md"), "第二版\r\n").unwrap();
    assert_eq!(p.peer.sync(&p.sid).unwrap().sent, 1);
    assert_eq!(p.owner.sync(&p.sid).unwrap().received, 1);
    assert_eq!(
        fs::read_to_string(p.root.join("计划.md")).unwrap(),
        "第二版\r\n"
    );
    fs::write(p.root.join("计划.md"), "").unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    assert_eq!(fs::read(p.dir.join("计划.md")).unwrap(), Vec::<u8>::new());
    assert_eq!(p.peer.sync(&p.sid).unwrap().sent, 0);
    assert_eq!(p.owner.status(&p.sid).unwrap().head, 3);
}
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn history_of_overwritten_files_is_local_and_restorable() {
    let p = paired(Mode::Two);
    fs::write(p.dir.join("计划.md"), "").unwrap();
    p.peer.sync(&p.sid).unwrap();
    p.owner.sync(&p.sid).unwrap();
    for device in [&p.owner, &p.peer] {
        let entries = device.history(&p.sid).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "计划.md");
        assert_eq!(
            device.preview(&p.sid, &entries[0].id).unwrap(),
            "周五交稿".as_bytes()
        );
        if std::ptr::eq(device, &p.owner) {
            assert!(device
                .export_copy(&p.sid, &entries[0].id, &p.root.join("同步内.md"))
                .is_err())
        }
    }
    let owner = client(&p._a, 1);
    let h = owner.history(&p.sid).unwrap().pop().unwrap();
    let dest = p._a.path().join("另存.md");
    owner.export_copy(&p.sid, &h.id, &dest).unwrap();
    assert_eq!(fs::read_to_string(dest).unwrap(), "周五交稿");
    owner.restore(&p.sid, &h.id, h.current_version).unwrap();
    assert_eq!(
        fs::read_to_string(p.root.join("计划.md")).unwrap(),
        "周五交稿"
    );
    assert_eq!(fs::read_to_string(p.dir.join("计划.md")).unwrap(), "");
    owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    assert_eq!(
        fs::read_to_string(p.dir.join("计划.md")).unwrap(),
        "周五交稿"
    );
    assert!(owner
        .history(&p.sid)
        .unwrap()
        .iter()
        .any(|item| item.size == 0));
}
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn edits_collide_without_sharing_extra_copies_until_resolved() {
    use sag_folder_sync::Resolution;
    let p = paired(Mode::Two);
    let owner_file = p.root.join("计划.md");
    let mine = p.dir.join("计划.md");
    fs::write(&owner_file, "甲的修改").unwrap();
    fs::write(&mine, "我的修改").unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    assert_eq!(fs::read_to_string(&mine).unwrap(), "甲的修改");
    assert_eq!(p.owner.status(&p.sid).unwrap().files, 1);
    assert_eq!(p.owner.conflicts(&p.sid).unwrap().len(), 0);
    let restarted = client(&p._b, 2);
    let copies = restarted.conflicts(&p.sid).unwrap();
    assert_eq!(copies.len(), 1);
    let copy = &copies[0];
    assert_eq!(
        restarted.preview(&p.sid, &copy.id).unwrap(),
        "我的修改".as_bytes()
    );
    restarted
        .resolve(&p.sid, &copy.id, Resolution::Both, copy.current_version)
        .unwrap();
    restarted.sync(&p.sid).unwrap();
    p.owner.sync(&p.sid).unwrap();
    assert_eq!(fs::read_to_string(&owner_file).unwrap(), "甲的修改");
    let documents: Vec<_> = fs::read_dir(&p.root)
        .unwrap()
        .map(|v| fs::read_to_string(v.unwrap().path()).unwrap())
        .collect();
    assert_eq!(documents.len(), 2);
    assert!(documents.contains(&"我的修改".to_owned()));
    assert!(restarted.conflicts(&p.sid).unwrap().is_empty());
}
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn compare_again_before_replacing_with_mine() {
    use sag_folder_sync::Resolution;
    let p = paired(Mode::Two);
    let shared = p.root.join("计划.md");
    let mine = p.dir.join("计划.md");
    fs::write(&shared, "初改").unwrap();
    fs::write(&mine, "我的").unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    let first = p.peer.conflicts(&p.sid).unwrap().pop().unwrap();
    fs::write(&shared, "第二次修改").unwrap();
    p.owner.sync(&p.sid).unwrap();
    assert!(p
        .peer
        .resolve(&p.sid, &first.id, Resolution::Mine, first.current_version)
        .is_err());
    p.peer.sync(&p.sid).unwrap();
    let next = p.peer.conflicts(&p.sid).unwrap().pop().unwrap();
    assert_eq!(fs::read_to_string(&mine).unwrap(), "第二次修改");
    p.peer
        .resolve(&p.sid, &next.id, Resolution::Mine, next.current_version)
        .unwrap();
    p.peer.sync(&p.sid).unwrap();
    p.owner.sync(&p.sid).unwrap();
    assert_eq!(fs::read_to_string(shared).unwrap(), "我的");
    assert!(p.peer.conflicts(&p.sid).unwrap().is_empty());
}
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn one_way_keeps_local_edits_until_explicitly_discarded() {
    use sag_folder_sync::Resolution;
    let p = paired(Mode::One);
    let local = p.dir.join("计划.md");
    fs::write(&local, "私有批注").unwrap();
    fs::write(p.dir.join("额外.md"), "额外").unwrap();
    p.peer.sync(&p.sid).unwrap();
    assert_eq!(p.owner.status(&p.sid).unwrap().files, 1);
    fs::write(p.root.join("计划.md"), "通知").unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    let copy = p.peer.conflicts(&p.sid).unwrap().pop().unwrap();
    assert_eq!(fs::read_to_string(&local).unwrap(), "通知");
    assert_eq!(
        p.peer.preview(&p.sid, &copy.id).unwrap(),
        "私有批注".as_bytes()
    );
    assert!(p
        .peer
        .resolve(&p.sid, &copy.id, Resolution::Mine, copy.current_version)
        .is_err());
    assert!(p
        .peer
        .restore(&p.sid, &p.peer.history(&p.sid).unwrap()[0].id, 2)
        .is_err());
    p.peer
        .resolve(&p.sid, &copy.id, Resolution::Theirs, copy.current_version)
        .unwrap();
    assert!(p.peer.conflicts(&p.sid).unwrap().is_empty());
    assert_eq!(
        fs::read_to_string(p._b.path().join("Trash/计划.md")).unwrap(),
        "私有批注"
    );
    assert!(!p.root.join("额外.md").exists());
}
#[test]
fn preflight_honors_cancellation_while_scanning() {
    let a = TempDir::new().unwrap();
    let root = a.path().join("notes");
    fs::create_dir(&root).unwrap();
    for i in 0..10 {
        fs::write(root.join(format!("{i}.md")), "note").unwrap();
    }
    let client = FolderSync::open(a.path(), [1; 32], "http://127.0.0.1:1").unwrap();
    let checks = std::cell::Cell::new(0);
    let err = client
        .inspect_cancellable(&root, || {
            checks.set(checks.get() + 1);
            checks.get() == 5
        })
        .unwrap_err();
    assert_eq!(err.to_string(), "inspection_cancelled");
    assert_eq!(client.inspect(&root).unwrap().files, 10);
    assert!(client.spaces().unwrap().is_empty());
}

#[test]
fn preflight_checks_quota_before_decoding_images() {
    let a = TempDir::new().unwrap();
    let root = a.path().join("photos");
    fs::create_dir(&root).unwrap();
    let client = FolderSync::open(a.path(), [1; 32], "http://127.0.0.1:1").unwrap();
    for i in 0..5 {
        fs::File::create(root.join(format!("{i}.png")))
            .unwrap()
            .set_len(20_000_000)
            .unwrap();
    }
    fs::write(root.join("note.md"), "a").unwrap();
    fs::write(root.join("extra.txt"), "ignored").unwrap();
    fs::write(root.join(".hidden.md"), "ignored").unwrap();
    fs::File::create(root.join("big.md"))
        .unwrap()
        .set_len(5_000_001)
        .unwrap();
    let report = client.inspect(&root).unwrap();
    assert_eq!((report.files, report.bytes), (6, 100_000_001));
    assert_eq!(report.skipped.len(), 3);
    fs::remove_file(root.join("note.md")).unwrap();
    let report = client.inspect(&root).unwrap();
    assert_eq!(report.files, 0);
    assert_eq!(
        report
            .skipped
            .iter()
            .filter(|v| v.reason == "invalid_image")
            .count(),
        5
    );
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn preflight_counts_supported_files_and_missing_pictures() {
    let a = TempDir::new().unwrap();
    let root = a.path().join("资料");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("空.md"), "").unwrap();
    fs::write(root.join("边界.MarkDown"), vec![b'!'; 5_000_000]).unwrap();
    fs::write(root.join("多一字节.md"), vec![b'a'; 5_000_001]).unwrap();
    let body = "![封面](封面.png)\n![外链](https://example.invalid/img.jpg)\n![越界](../隐私.png)";
    fs::write(root.join("README.md"), body).unwrap();
    fs::write(root.join("伪装.jpg"), "not a photo").unwrap();
    fs::write(root.join("无效.md"), [255, 0]).unwrap();
    fs::write(root.join(".secret.md"), "应跳过").unwrap();
    fs::write(root.join("封面.png"), vec![0u8; 20_000_001]).unwrap();
    let f = client(&a, 1);
    let report = f.inspect(&root).unwrap();
    assert_eq!(report.files, 3);
    assert_eq!(report.bytes, 5_000_000 + body.len() as u64);
    assert!(report.skipped.iter().any(|v| v.reason == "markdown_limit"));
    assert!(report.skipped.iter().any(|v| v.reason == "invalid_image"));
    assert!(report
        .skipped
        .iter()
        .any(|v| v.reason == "invalid_markdown"));
    assert_eq!(
        report.references.get("封面.png").unwrap(),
        &vec!["README.md".to_owned()]
    );
    assert_eq!(report.references.len(), 1);
    let sid = f.create(&root, Mode::Two).unwrap().sid;
    assert!(f.create(&root, Mode::One).is_err());
    fs::create_dir(root.join("嵌套")).unwrap();
    assert!(f.create(&root.join("嵌套"), Mode::One).is_err());
    let status = f.status(&sid).unwrap();
    assert_eq!(status.files, 0);
}
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn moving_a_folder_and_renaming_files_reuses_bodies() {
    let p = paired(Mode::Two);
    fs::create_dir(p.root.join("归档")).unwrap();
    fs::rename(p.root.join("计划.md"), p.root.join("归档/交付.md")).unwrap();
    let sent = p.owner.sync(&p.sid).unwrap();
    assert_eq!(sent.sent, 0, "rename must not send the contents again");
    assert_eq!(p.owner.status(&p.sid).unwrap().files, 1);
    assert_eq!(p.peer.sync(&p.sid).unwrap().received, 0);
    assert!(!p.dir.join("计划.md").exists());
    assert_eq!(
        fs::read_to_string(p.dir.join("归档/交付.md")).unwrap(),
        "周五交稿"
    );
    fs::rename(p.dir.join("归档"), p.dir.join("完成")).unwrap();
    p.peer.sync(&p.sid).unwrap();
    p.owner.sync(&p.sid).unwrap();
    assert!(!p.root.join("归档").exists());
    assert!(p.root.join("完成/交付.md").is_file());
    assert!(p.owner.history(&p.sid).unwrap().is_empty());
    fs::copy(p.root.join("完成/交付.md"), p.root.join("副本.md")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    assert_eq!(p.owner.status(&p.sid).unwrap().files, 2);
    assert!(p.dir.join("副本.md").is_file());
}
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn normal_deletion_is_recoverable_and_concurrent_edits_stay_local() {
    let p = paired(Mode::Two);
    fs::write(p.root.join("保留.md"), "仍在").unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    fs::remove_file(p.root.join("计划.md")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    assert!(!p.dir.join("计划.md").exists());
    assert_eq!(
        fs::read_to_string(p._b.path().join("Trash/计划.md")).unwrap(),
        "周五交稿"
    );
    let h = p.peer.history(&p.sid).unwrap().pop().unwrap();
    p.peer.restore(&p.sid, &h.id, h.current_version).unwrap();
    p.peer.sync(&p.sid).unwrap();
    p.owner.sync(&p.sid).unwrap();
    assert_eq!(
        fs::read_to_string(p.root.join("计划.md")).unwrap(),
        "周五交稿"
    );
    fs::write(p.dir.join("保留.md"), "离线批注").unwrap();
    fs::remove_file(p.root.join("保留.md")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    let local = p.peer.conflicts(&p.sid).unwrap().pop().unwrap();
    assert_eq!(
        p.peer.preview(&p.sid, &local.id).unwrap(),
        "离线批注".as_bytes()
    );
    assert_eq!(p.owner.status(&p.sid).unwrap().files, 1);
    p.peer
        .resolve(
            &p.sid,
            &local.id,
            sag_folder_sync::Resolution::Mine,
            local.current_version,
        )
        .unwrap();
    p.peer.sync(&p.sid).unwrap();
    p.owner.sync(&p.sid).unwrap();
    assert_eq!(
        fs::read_to_string(p.root.join("保留.md")).unwrap(),
        "离线批注"
    );
}
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn all_files_need_confirmation_at_both_ends_and_missing_roots_never_delete() {
    let p = paired(Mode::Two);
    fs::rename(&p.root, p._a.path().join("隐藏")).unwrap();
    fs::create_dir(&p.root).unwrap();
    assert!(
        p.owner.sync(&p.sid).is_err(),
        "replacement root should not be accepted"
    );
    fs::remove_dir(&p.root).unwrap();
    let moved = p._a.path().join("隐藏");
    p.owner.relocate(&p.sid, &moved).unwrap();
    fs::remove_file(moved.join("计划.md")).unwrap();
    let review = p.owner.sync(&p.sid).unwrap().review.unwrap();
    assert_eq!(review.paths, vec!["计划.md"]);
    assert_eq!(p.peer.status(&p.sid).unwrap().files, 1);
    assert!(p.owner.confirm_deletions(&p.sid, "mismatched").is_err());
    p.owner.confirm_deletions(&p.sid, &review.token).unwrap();
    let incoming = p.peer.sync(&p.sid).unwrap().review.unwrap();
    assert!(p.dir.join("计划.md").is_file());
    p.peer.confirm_deletions(&p.sid, &incoming.token).unwrap();
    assert!(!p.dir.join("计划.md").exists());
    assert_eq!(
        fs::read_to_string(p._b.path().join("Trash/计划.md")).unwrap(),
        "周五交稿"
    );
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn replace_owner_from_encrypted_export() {
    let p = paired(Mode::Two);
    let pass = "换机测试-安全口令-3125!";
    let file = p._a.path().join("项目.sag-recovery");
    assert!(p.peer.export_recovery(&p.sid, pass, &file).is_err());
    assert!(p
        .owner
        .export_recovery(&p.sid, pass, &p.root.join("项目.sag-recovery"))
        .is_err());
    p.owner.export_recovery(&p.sid, pass, &file).unwrap();
    let data = fs::read(&file).unwrap();
    assert!(data.starts_with(b"age-encryption.org/v1"));
    for secret in ["我的项目", pass, &p.sid] {
        assert!(!data.windows(secret.len()).any(|w| w == secret.as_bytes()))
    }
    let new = TempDir::new().unwrap();
    let replacement = client(&new, 3);
    assert!(replacement.recover(&file, "错误口令").is_err());
    assert!(replacement.spaces().unwrap().is_empty());
    assert!(p.owner.status(&p.sid).unwrap().manager);
    let info = replacement.recover(&file, pass).unwrap();
    assert_eq!(info.sid, p.sid);
    assert!(p.owner.status(&p.sid).is_err());
    let path = new.path().join("新电脑");
    replacement.bind(&p.sid, &path).unwrap();
    replacement.sync(&p.sid).unwrap();
    assert_eq!(
        fs::read_to_string(path.join("计划.md")).unwrap(),
        "周五交稿"
    );
    fs::write(p.dir.join("修改.md"), "成员继续同步").unwrap();
    p.peer.sync(&p.sid).unwrap();
    replacement.sync(&p.sid).unwrap();
    assert_eq!(
        fs::read_to_string(path.join("修改.md")).unwrap(),
        "成员继续同步"
    );
    drop(p.owner);
    let reset = TempDir::new().unwrap();
    let old = client(&reset, 4);
    assert!(old.recover(&file, pass).is_err());
    assert!(replacement.status(&p.sid).unwrap().manager);
}

mod network;
use network::{Fault, Relay};
#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn disconnected_join_retries_same_enrollment_after_restart() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let root = a.path().join("项目资料");
    fs::create_dir(&root).unwrap();
    let owner = client(&a, 1);
    let sid = owner.create(&root, Mode::Two).unwrap().sid;
    let invite = owner.invite(&sid, 600, "家").unwrap();
    let net = Relay::new("join", 1, Fault::LoseReply);
    let peer = FolderSync::open(b.path(), [2; 32], &net.origin).unwrap();
    assert!(peer.join(&invite.link, &invite.code).is_err());
    drop(peer);
    assert_eq!(owner.status(&sid).unwrap().devices.len(), 2);
    let peer = client(&b, 2);
    assert_eq!(peer.join(&invite.link, &invite.code).unwrap().sid, sid);
    assert_eq!(owner.status(&sid).unwrap().devices.len(), 2);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn resumes_only_unfinished_chunks() {
    let p = paired(Mode::Two);
    let mut photo = picture();
    photo.resize(9_000_000, 0);
    fs::write(p.root.join("图片.png"), &photo).unwrap();
    drop(p.owner);
    let up = Relay::new("put_chunk", 3, Fault::Disconnect);
    let writer = FolderSync::open(p._a.path(), [1; 32], &up.origin).unwrap();
    assert!(writer.sync(&p.sid).is_err());
    assert_eq!(up.calls("put_chunk"), [0, 1, 2]);
    assert_eq!(p.peer.sync(&p.sid).unwrap().received, 0);
    assert!(!p.dir.join("图片.png").exists());
    drop(writer);
    let writer = FolderSync::open(p._a.path(), [1; 32], &up.origin).unwrap();
    assert_eq!(writer.sync(&p.sid).unwrap().sent, 1);
    assert_eq!(up.calls("put_chunk"), [0, 1, 2, 2]);
    drop(p.peer);
    let down = Relay::new("get_chunk", 3, Fault::Disconnect);
    let reader = FolderSync::open(p._b.path(), [2; 32], &down.origin).unwrap();
    assert!(reader.sync(&p.sid).is_err());
    assert!(!p.dir.join("图片.png").exists());
    drop(reader);
    let reader = FolderSync::open(p._b.path(), [2; 32], &down.origin).unwrap();
    assert_eq!(reader.sync(&p.sid).unwrap().received, 1);
    assert_eq!(down.calls("get_chunk"), [0, 1, 2, 2]);
    assert_eq!(fs::read(p.dir.join("图片.png")).unwrap(), photo);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn lost_commit_resumes_from_last_complete_manifest() {
    let p = paired(Mode::Two);
    drop(p.owner);
    let net = Relay::new("commit", 1, Fault::LoseReply);
    let owner = FolderSync::open(p._a.path(), [1; 32], &net.origin).unwrap();
    fs::write(p.root.join("计划.md"), "第二版").unwrap();
    assert!(owner.sync(&p.sid).is_err());
    drop(owner);
    let owner = FolderSync::open(p._a.path(), [1; 32], &net.origin).unwrap();
    assert_eq!(owner.sync(&p.sid).unwrap().sent, 0);
    assert_eq!(net.calls("put_chunk").len(), 1);
    assert_eq!(net.calls("commit").len(), 1);
    assert_eq!(owner.status(&p.sid).unwrap().head, 2);
    assert_eq!(owner.history(&p.sid).unwrap().len(), 1);
    assert_eq!(p.peer.sync(&p.sid).unwrap().received, 1);
    assert_eq!(fs::read_to_string(p.dir.join("计划.md")).unwrap(), "第二版");
    assert!(net.calls("snapshot").is_empty());
    assert!(!net.calls("pull").is_empty());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn retry_after_and_integrity_before_install() {
    let p = paired(Mode::Two);
    fs::write(p.root.join("计划.md"), "收到").unwrap();
    drop(p.owner);
    let up = Relay::new("commit", 1, Fault::Retry);
    let owner = FolderSync::open(p._a.path(), [1; 32], &up.origin).unwrap();
    let start = std::time::Instant::now();
    assert_eq!(owner.sync(&p.sid).unwrap().sent, 1);
    assert!(start.elapsed() >= std::time::Duration::from_secs(1));
    assert_eq!(up.calls("commit").len(), 2);
    assert_eq!(owner.status(&p.sid).unwrap().head, 2);
    drop(p.peer);
    let down = Relay::new("get_chunk", 1, Fault::Corrupt);
    let peer = FolderSync::open(p._b.path(), [2; 32], &down.origin).unwrap();
    assert!(peer.sync(&p.sid).is_err());
    assert_eq!(
        fs::read_to_string(p.dir.join("计划.md")).unwrap(),
        "周五交稿"
    );
    assert_eq!(peer.sync(&p.sid).unwrap().received, 1);
    assert_eq!(fs::read_to_string(p.dir.join("计划.md")).unwrap(), "收到");
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn each_folder_keeps_its_own_schedule_and_pause() {
    use std::sync::{
        atomic::{AtomicI64, Ordering},
        Arc,
    };
    let p = paired(Mode::Two);
    drop(p.owner);
    let clock = Arc::new(AtomicI64::new(2_000_000_000));
    let at = clock.clone();
    let a = client(&p._a, 1).with_clock(move || at.load(Ordering::SeqCst));
    a.sync(&p.sid).unwrap();
    assert_eq!(a.plan(&p.sid).unwrap().next, Some(2_000_003_600));
    fs::write(p.root.join("修改.md"), "一").unwrap();
    clock.fetch_add(3599, Ordering::SeqCst);
    assert!(a.due().unwrap().is_empty());
    clock.fetch_add(1, Ordering::SeqCst);
    assert_eq!(a.due().unwrap(), [p.sid.as_str()]);
    a.sync(&p.sid).unwrap();
    assert!(a.due().unwrap().is_empty());
    a.configure(&p.sid, true, false).unwrap();
    clock.fetch_add(10_800, Ordering::SeqCst);
    assert!(a.due().unwrap().is_empty());
    assert!(a.plan(&p.sid).unwrap().next.is_none());
    a.sync(&p.sid).unwrap();
    a.configure(&p.sid, false, true).unwrap();
    assert!(a.sync(&p.sid).is_err());
    assert!(a.available().unwrap().is_empty());
    fs::write(p.dir.join("计划.md"), "暂停时对端可写").unwrap();
    p.peer.sync(&p.sid).unwrap();
    clock.fetch_add(24 * 3600, Ordering::SeqCst);
    drop(a);
    let at = clock.clone();
    let a = client(&p._a, 1).with_clock(move || at.load(Ordering::SeqCst));
    assert!(a.plan(&p.sid).unwrap().paused);
    assert!(a.due().unwrap().is_empty());
    a.configure(&p.sid, false, false).unwrap();
    assert_eq!(a.due().unwrap(), [p.sid.as_str()]);
    a.sync(&p.sid).unwrap();
    assert!(a.due().unwrap().is_empty());
    assert_eq!(
        fs::read_to_string(p.root.join("计划.md")).unwrap(),
        "暂停时对端可写"
    );
    fs::rename(&p.root, p._a.path().join("已移动")).unwrap();
    assert!(a.available().unwrap().is_empty());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn one_round_per_space_and_pause_between_chunks() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    };
    let p = paired(Mode::Two);
    drop(p.owner);
    fs::write(p.root.join("新增.md"), "待提交").unwrap();
    let (go, ready) = mpsc::channel();
    let (resume, rx) = mpsc::channel();
    let rx = Mutex::new(rx);
    let first = AtomicBool::new(true);
    let owner = Arc::new(client(&p._a, 1).with_progress(move |progress| {
        if progress.stage == "upload" && first.swap(false, Ordering::SeqCst) {
            go.send(progress).unwrap();
            rx.lock()
                .unwrap()
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
        }
    }));
    let other = owner.clone();
    let sid = p.sid.clone();
    let h = std::thread::spawn(move || other.sync(&sid));
    let progress = ready
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    assert_eq!(progress.path, "新增.md");
    assert_eq!(
        owner.sync(&p.sid).unwrap_err().to_string(),
        "already_running"
    );
    owner.configure(&p.sid, false, true).unwrap();
    resume.send(()).unwrap();
    assert!(h.join().unwrap().is_err());
    assert_eq!(p.peer.sync(&p.sid).unwrap().received, 0);
    let resumed = owner.configure(&p.sid, false, false).unwrap();
    assert_eq!(resumed.error, None, "Pausing is not a failed transfer");
    assert!(owner.due().unwrap().contains(&p.sid));
    owner.sync(&p.sid).unwrap();
    assert_eq!(p.peer.sync(&p.sid).unwrap().received, 1);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn owner_notes_cancel_invite_and_leave_without_losing_history() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    let invitation = p.owner.invite(sid, 3600, "  临时电脑  ").unwrap();
    let status = p.owner.status(sid).unwrap();
    assert_eq!(status.invites[0].note, "临时电脑");
    assert!(p.peer.status(sid).unwrap().invites.is_empty());
    let device = &status.devices.iter().find(|v| !v.manager).unwrap().device;
    p.owner.update_note(sid, device, "我的笔记本").unwrap();
    p.owner.cancel_invite(sid, &invitation.iid).unwrap();
    drop(p.owner);
    let owner = client(&p._a, 1);
    assert!(owner.status(sid).unwrap().invites.is_empty());
    assert!(owner
        .status(sid)
        .unwrap()
        .devices
        .iter()
        .any(|d| d.note == "我的笔记本"));
    fs::write(p.dir.join("计划.md"), "修订稿").unwrap();
    p.peer.sync(sid).unwrap();
    assert!(p.peer.close(sid).is_err());
    assert!(owner.leave(sid).is_err());
    p.peer.leave(sid).unwrap();
    assert!(p.peer.spaces().unwrap().is_empty());
    assert_eq!(p.peer.archives().unwrap()[0].sid, *sid);
    assert!(p.peer.status(sid).is_err());
    let v = p
        .peer
        .history(sid)
        .unwrap()
        .into_iter()
        .find(|v| v.version == 1)
        .unwrap();
    assert!(p.peer.restore(sid, &v.id, v.current_version).is_err());
    assert_eq!(p.peer.preview(sid, &v.id).unwrap(), "周五交稿".as_bytes());
    assert!(p.dir.join("计划.md").is_file());
    assert_eq!(owner.status(sid).unwrap().epoch, 2);
    owner.close(sid).unwrap();
    assert!(owner.spaces().unwrap().is_empty());
    assert!(p.root.join("计划.md").is_file());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn history_expires_at_168_hours_keeping_conflicts_and_baseline() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    drop(p.peer);
    let b = client(&p._b, 2).with_clock(|| 2_000_000_000);
    fs::write(p.root.join("计划.md"), "对方的资料").unwrap();
    fs::write(p.dir.join("计划.md"), "我的草稿").unwrap();
    p.owner.sync(sid).unwrap();
    b.sync(sid).unwrap();
    let mine = b.conflicts(sid).unwrap()[0].id.clone();
    assert_eq!(b.history(sid).unwrap()[0].time, 2_000_000_000);
    drop(b);
    let b = client(&p._b, 2).with_clock(|| 2_000_000_000 + 604799);
    b.cleanup().unwrap();
    assert_eq!(b.history(sid).unwrap().len(), 1);
    let b = b.with_clock(|| 2_000_000_000 + 604800);
    b.cleanup().unwrap();
    assert_eq!(b.history(sid).unwrap().len(), 0);
    assert_eq!(b.preview(sid, &mine).unwrap(), "我的草稿".as_bytes());
    fs::write(p.dir.join("计划.md"), "新资料").unwrap();
    b.sync(sid).unwrap();
    assert_eq!(
        b.preview(sid, &b.history(sid).unwrap()[0].id).unwrap(),
        "对方的资料".as_bytes()
    );
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn long_offline_missing_entries_require_review() {
    let p = paired(Mode::Two);
    fs::remove_file(p.root.join("计划.md")).unwrap();
    let review = p.owner.sync(&p.sid).unwrap().review.unwrap();
    p.owner.confirm_deletions(&p.sid, &review.token).unwrap();
    drop(p.peer);
    let net = Relay::new("pull", 1, Fault::Expired);
    let trash = p._b.path().join("Trash.md");
    let peer = FolderSync::open(p._b.path(), [2; 32], &net.origin)
        .unwrap()
        .with_trash(move |path| {
            fs::rename(path, &trash)?;
            Ok(())
        });
    let review = peer
        .sync(&p.sid)
        .unwrap()
        .review
        .expect("missing records require confirmation");
    assert!(review.uncertain);
    assert_eq!(review.paths, ["计划.md"]);
    assert!(p.dir.join("计划.md").exists());
    assert!(net.calls("put_chunk").is_empty());
    assert!(net.calls("commit").is_empty());
    peer.confirm_deletions(&p.sid, &review.token).unwrap();
    assert!(!p.dir.join("计划.md").exists());
    assert!(p._b.path().join("Trash.md").exists());
    assert!(net.calls("commit").is_empty());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn preserve_local_edits_during_remote_rename_and_edit() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    fs::rename(p.root.join("计划.md"), p.root.join("安排.md")).unwrap();
    fs::write(p.root.join("安排.md"), "远端更正").unwrap();
    p.owner.sync(sid).unwrap();
    fs::write(p.dir.join("计划.md"), "本机修改").unwrap();
    p.peer.sync(sid).unwrap();
    assert_eq!(
        fs::read_to_string(p.dir.join("安排.md")).unwrap(),
        "远端更正"
    );
    let conflicts = p.peer.conflicts(sid).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(
        p.peer.preview(sid, &conflicts[0].id).unwrap(),
        "本机修改".as_bytes()
    );
    assert_eq!(p.peer.sync(sid).unwrap().sent, 0);
    assert_eq!(p.peer.history(sid).unwrap().len(), 1);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn dirty_editor_blocks_remote_overwrite_and_restore() {
    let p = paired(Mode::Two);
    let file = p.dir.join("计划.md");
    let db = rusqlite::Connection::open(p._b.path().join("sag.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE drafts(path TEXT PRIMARY KEY,value TEXT NOT NULL);")
        .unwrap();
    db.execute(
        "INSERT INTO drafts VALUES (?, '{}')",
        [file.to_str().unwrap()],
    )
    .unwrap();
    fs::write(p.root.join("计划.md"), "改为周四").unwrap();
    p.owner.sync(&p.sid).unwrap();
    assert_eq!(
        p.peer.sync(&p.sid).unwrap_err().to_string(),
        "unsaved_draft"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "周五交稿");
    db.execute("DELETE FROM drafts", []).unwrap();
    p.peer.sync(&p.sid).unwrap();
    let old = p.peer.history(&p.sid).unwrap().remove(0);
    db.execute(
        "INSERT INTO drafts VALUES (?, '{}')",
        [file.to_str().unwrap()],
    )
    .unwrap();
    assert_eq!(
        p.peer
            .restore(&p.sid, &old.id, old.current_version)
            .unwrap_err()
            .to_string(),
        "unsaved_draft"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "改为周四");
    fs::rename(&p.dir, p._b.path().join("原件")).unwrap();
    fs::create_dir(&p.dir).unwrap();
    fs::write(&file, "改为周四").unwrap();
    db.execute("DELETE FROM drafts", []).unwrap();
    assert_eq!(
        p.peer
            .restore(&p.sid, &old.id, old.current_version)
            .unwrap_err()
            .to_string(),
        "folder_unavailable"
    );
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn publisher_ancestor_or_child_blocks_binding() {
    let tmp = TempDir::new().unwrap();
    let c = client(&tmp, 1);
    let root = tmp.path().join("项目");
    let site = root.join("网站");
    let draft = site.join("草稿");
    fs::create_dir_all(&draft).unwrap();
    let db = rusqlite::Connection::open(tmp.path().join("sag.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE published_sites(folder_path TEXT,sync_progress TEXT);")
        .unwrap();
    db.execute(
        "INSERT INTO published_sites VALUES (?, '{}')",
        [site.to_str().unwrap()],
    )
    .unwrap();
    for d in [&draft, &site, &root] {
        assert_eq!(c.inspect(d).unwrap_err().to_string(), "published_overlap");
        assert_eq!(
            c.create(d, Mode::One).unwrap_err().to_string(),
            "published_overlap"
        );
    }
    db.execute(
        "UPDATE published_sites SET sync_progress=?",
        [r#"{"remoteRemoved":true}"#],
    )
    .unwrap();
    assert_eq!(c.inspect(&root).unwrap().files, 0);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn monitor_persists_changed_paths_offline_without_index() {
    let p = paired(Mode::Two);
    p.peer.configure(&p.sid, true, true).unwrap();
    let mut monitor = p.peer.monitor().unwrap();
    let f = p.dir.join("计划.md");
    fs::write(&f, "临时").unwrap();
    fs::write(&f, "稳定").unwrap();
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 10 {
        if monitor.poll().unwrap().contains(&p.sid) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
    let plan = p.peer.plan(&p.sid).unwrap();
    assert!(plan.waiting);
    assert_eq!(plan.queue, vec!["计划.md"]);
    assert_eq!(
        fs::read_to_string(p.root.join("计划.md")).unwrap(),
        "周五交稿"
    );
    drop(monitor);
    drop(p.peer);
    let again = client(&p._b, 2);
    assert_eq!(again.plan(&p.sid).unwrap().queue, vec!["计划.md"]);
    again.configure(&p.sid, true, false).unwrap();
    again.sync(&p.sid).unwrap();
    assert!(again.plan(&p.sid).unwrap().queue.is_empty());
    assert!(!again.plan(&p.sid).unwrap().waiting);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn background_rotation_and_revoked_device_read_only() {
    let p = paired(Mode::Two);
    let c = TempDir::new().unwrap();
    let other = client(&c, 3);
    let cd = c.path().join("周报");
    enroll(&p.owner, &p.sid, &other, "个人电脑", &cd);
    p.owner.configure(&p.sid, true, true).unwrap();
    p.peer.leave(&p.sid).unwrap();
    assert!(other.status(&p.sid).unwrap().pending);
    p.owner.background_round(true).unwrap();
    assert!(!other.status(&p.sid).unwrap().pending);
    assert!(p.owner.plan(&p.sid).unwrap().recovery_due);
    other.background_round(false).unwrap();
    assert_eq!(fs::read_to_string(cd.join("计划.md")).unwrap(), "周五交稿");
    fs::write(cd.join("计划.md"), "已保存").unwrap();
    other.sync(&p.sid).unwrap();
    let id = other.history(&p.sid).unwrap().remove(0).id;
    let device = p
        .owner
        .status(&p.sid)
        .unwrap()
        .devices
        .into_iter()
        .find(|d| !d.manager)
        .unwrap()
        .device;
    p.owner.revoke(&p.sid, &device).unwrap();
    other.configure(&p.sid, true, true).unwrap();
    other.background_round(true).unwrap();
    assert_eq!(
        other.plan(&p.sid).unwrap().error.as_deref(),
        Some("access_required")
    );
    assert!(other.restore(&p.sid, &id, 0).is_err());
    other.forget_revoked(&p.sid).unwrap();
    other
        .export_copy(&p.sid, &id, &c.path().join("旧稿.md"))
        .unwrap();
    assert_eq!(fs::read_to_string(cd.join("计划.md")).unwrap(), "已保存");
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn compare_conflict_with_last_received_copy() {
    let p = paired(Mode::Two);
    fs::write(p.root.join("计划.md"), "5 月版本").unwrap();
    fs::write(p.dir.join("计划.md"), "五月版本").unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    let local = p.peer.conflicts(&p.sid).unwrap().remove(0);
    assert_eq!(
        p.peer.comparison(&p.sid, &local.id).unwrap().unwrap(),
        "5 月版本".as_bytes()
    );
    assert_eq!(
        p.peer.preview(&p.sid, &local.id).unwrap(),
        "五月版本".as_bytes()
    );
    assert!(p.peer.comparison(&p.sid, "other").is_err());
    p.peer.leave(&p.sid).unwrap();
    assert!(p.peer.comparison(&p.sid, &local.id).unwrap().is_none());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn local_changes_are_reported_after_writes_only() {
    let p = paired(Mode::Two);
    let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let received = log.clone();
    let b = client(&p._b, 2).with_progress(move |ev| received.lock().unwrap().push(ev));
    b.sync(&p.sid).unwrap();
    assert!(!log.lock().unwrap().iter().any(|e| e.stage == "applied"));
    fs::write(p.root.join("更新.md"), "更新").unwrap();
    p.owner.sync(&p.sid).unwrap();
    b.sync(&p.sid).unwrap();
    fs::rename(p.root.join("更新.md"), p.root.join("修改.md")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    b.sync(&p.sid).unwrap();
    fs::remove_file(p.root.join("修改.md")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    b.sync(&p.sid).unwrap();
    let log = log.lock().unwrap();
    let paths = log
        .iter()
        .filter(|e| e.stage == "applied")
        .map(|e| e.path.as_str())
        .collect::<Vec<_>>();
    assert_eq!(paths, vec!["更新.md", "修改.md", "修改.md"]);
    assert_eq!(log.last().unwrap().stage, "done");
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn simultaneous_new_paths_are_never_duplicated() {
    let p = paired(Mode::Two);
    let sid = p.sid.clone();
    fs::write(p.root.join("同时新增.md"), "A").unwrap();
    fs::write(p.dir.join("同时新增.md"), "B").unwrap();
    let b = client(&p._b, 2);
    let a = client(&p._a, 1).with_progress(move |e| {
        if e.stage == "commit" && e.path == "同时新增.md" {
            b.sync(&sid).unwrap();
        }
    });
    let res = a.sync(&p.sid);
    if let Err(e) = res {
        assert_eq!(e.to_string(), "snapshot_changed");
        a.sync(&p.sid).unwrap();
    }
    assert_eq!(a.status(&p.sid).unwrap().files, 2);
    assert_eq!(fs::read(p.root.join("同时新增.md")).unwrap(), b"B");
    let conflicts = a.conflicts(&p.sid).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(a.preview(&p.sid, &conflicts[0].id).unwrap(), b"A");
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn concurrent_child_survives_parent_deletion() {
    for child_first in [true, false] {
        let p = paired(Mode::Two);
        let folder = "项目/材料";
        fs::create_dir_all(p.root.join(folder)).unwrap();
        fs::write(p.root.join(folder).join("旧.md"), "旧").unwrap();
        p.owner.sync(&p.sid).unwrap();
        p.peer.sync(&p.sid).unwrap();
        fs::remove_dir_all(p.root.join("项目")).unwrap();
        let path = "项目/材料/新.md";
        fs::write(p.dir.join(path), "新的内容").unwrap();
        if child_first {
            p.peer.sync(&p.sid).unwrap();
        }
        p.owner.sync(&p.sid).unwrap();
        p.peer.sync(&p.sid).unwrap();
        p.owner.sync(&p.sid).unwrap();
        for root in [&p.root, &p.dir] {
            assert_eq!(fs::read_to_string(root.join(path)).unwrap(), "新的内容");
            assert!(!root.join(folder).join("旧.md").exists());
        }
        assert_eq!(p.owner.status(&p.sid).unwrap().files, 2);
    }
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn preflight_lists_missing_references_without_following_links() {
    let a = TempDir::new().unwrap();
    let root = a.path().join("资料");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("自述.md"),"![失踪](相册/预览.png)\n![网址](https://site.invalid/a.png)\n![错图](现有.png)\n![重复](相册/预览.png)").unwrap();
    fs::write(root.join("现有.png"), b"corrupt").unwrap();
    let private = a.path().join("private.md");
    fs::write(&private, "不应读取").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&private, root.join("别名.md")).unwrap();
    fs::hard_link(&private, root.join("外部.md")).unwrap();
    let report = client(&a, 1).inspect(&root).unwrap();
    assert!(report
        .skipped
        .iter()
        .any(|s| s.path == "相册/预览.png" && s.reason == "missing_image"));
    assert_eq!(report.files, 1);
    assert_eq!(
        report
            .skipped
            .iter()
            .filter(|s| s.path == "现有.png")
            .count(),
        1
    );
    assert_eq!(report.references["相册/预览.png"], ["自述.md"]);
    assert_eq!(report.references.len(), 2);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn deleting_a_linked_image_still_propagates() {
    let p = paired(Mode::Two);
    image::RgbImage::new(1, 1)
        .save(p.root.join("照片.png"))
        .unwrap();
    fs::write(p.root.join("计划.md"), "![示例](照片.png)").unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    fs::remove_file(p.root.join("照片.png")).unwrap();
    let report = p.owner.sync(&p.sid).unwrap();
    assert_eq!(report.references["照片.png"], ["计划.md"]);
    p.peer.sync(&p.sid).unwrap();
    assert!(!p.dir.join("照片.png").exists());
    assert!(p.dir.join("计划.md").exists());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn creation_response_loss_retries_same_space() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("资料");
    fs::create_dir(&path).unwrap();
    let net = Relay::new("create", 1, Fault::LoseReply);
    let create = || {
        FolderSync::open(home.path(), [9; 32], &net.origin)
            .unwrap()
            .create(&path, Mode::Two)
    };
    assert!(create().is_err());
    let sid = create().unwrap().sid;
    let owners = net.owners.lock().unwrap();
    assert_eq!(owners.len(), 2);
    assert_eq!(owners[0], owners[1]);
    drop(owners);
    let restarted = client(&home, 9);
    assert_eq!(restarted.spaces().unwrap().len(), 1);
    assert_eq!(restarted.status(&sid).unwrap().epoch, 1);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn delete_review_is_refreshed_if_any_target_changed() {
    let p = paired(Mode::Two);
    fs::remove_file(p.root.join("计划.md")).unwrap();
    let review = p.owner.sync(&p.sid).unwrap().review.unwrap();
    p.owner.confirm_deletions(&p.sid, &review.token).unwrap();
    let old = p.peer.sync(&p.sid).unwrap().review.unwrap();
    fs::write(p.dir.join("计划.md"), "刚刚编辑的内容").unwrap();
    let updated = p
        .peer
        .confirm_deletions(&p.sid, &old.token)
        .unwrap()
        .review
        .unwrap();
    assert_ne!(old.token, updated.token);
    assert!(p.dir.join("计划.md").exists());
    p.peer.confirm_deletions(&p.sid, &updated.token).unwrap();
    assert!(!p.dir.join("计划.md").exists());
    assert_eq!(p.peer.conflicts(&p.sid).unwrap().len(), 1);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn expired_deletion_can_keep_and_resubmit_explicitly() {
    let p = paired(Mode::Two);
    fs::remove_file(p.root.join("计划.md")).unwrap();
    let review = p.owner.sync(&p.sid).unwrap().review.unwrap();
    p.owner.confirm_deletions(&p.sid, &review.token).unwrap();
    drop(p.peer);
    let net = Relay::new("pull", 1, Fault::Expired);
    let peer = FolderSync::open(p._b.path(), [2; 32], &net.origin).unwrap();
    let old = peer.sync(&p.sid).unwrap().review.unwrap();
    assert!(old.uncertain);
    assert!(net.calls("commit").is_empty());
    assert!(peer.keep_missing(&p.sid, "wrong").is_err());
    peer.keep_missing(&p.sid, &old.token).unwrap();
    assert_eq!(net.calls("commit").len(), 1);
    assert_eq!(p.owner.sync(&p.sid).unwrap().received, 1);
    assert_eq!(
        fs::read(p.root.join("计划.md")).unwrap(),
        fs::read(p.dir.join("计划.md")).unwrap()
    );
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn nineteen_plus_one_mixed_deletions_need_two_directions() {
    let p = paired(Mode::Two);
    for i in 0..20 {
        fs::write(p.root.join(format!("记录{i}.md")), format!("文档 {i}")).unwrap();
    }
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    for i in 0..19 {
        fs::remove_file(p.root.join(format!("记录{i}.md"))).unwrap();
    }
    assert!(p.owner.sync(&p.sid).unwrap().review.is_none());
    fs::remove_file(p.dir.join("记录19.md")).unwrap();
    let review = p.peer.sync(&p.sid).unwrap().review.unwrap();
    assert!(review.incoming);
    assert_eq!(review.paths.len(), 20);
    assert_eq!(review.outgoing, ["记录19.md"]);
    assert_eq!(p.owner.status(&p.sid).unwrap().files, 2);
    assert!(p.dir.join("记录1.md").exists());
    p.peer.confirm_deletions(&p.sid, &review.token).unwrap();
    p.owner.sync(&p.sid).unwrap();
    assert_eq!(p.owner.status(&p.sid).unwrap().files, 1);
    assert!(!p.root.join("记录19.md").exists() && !p.dir.join("记录1.md").exists());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn history_reachable_after_renaming_and_overwriting() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    fs::write(p.root.join("计划.md"), "中间版").unwrap();
    p.owner.sync(sid).unwrap();
    p.peer.sync(sid).unwrap();
    fs::rename(p.root.join("计划.md"), p.root.join("新计划.md")).unwrap();
    p.owner.sync(sid).unwrap();
    p.peer.sync(sid).unwrap();
    fs::write(p.root.join("新计划.md"), "修改第三版").unwrap();
    p.owner.sync(sid).unwrap();
    p.peer.sync(sid).unwrap();
    for device in [&p.owner, &p.peer] {
        let versions = device.history(sid).unwrap();
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0].path, "新计划.md");
        assert_eq!(versions[1].path, "计划.md");
        assert!(versions
            .iter()
            .all(|v| v.current_path.as_deref() == Some("新计划.md")));
    }
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn restore_deleted_nested_file_with_missing_parents() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    let name = "归档/2026/周报.md";
    fs::create_dir_all(p.root.join("归档/2026")).unwrap();
    fs::write(p.root.join(name), "新报告").unwrap();
    p.owner.sync(sid).unwrap();
    p.peer.sync(sid).unwrap();
    fs::remove_dir_all(p.root.join("归档")).unwrap();
    p.owner.sync(sid).unwrap();
    p.peer.sync(sid).unwrap();
    let history = p.peer.history(sid).unwrap();
    assert!(!p.dir.join("归档").exists());
    assert_eq!(history[0].path, name);
    p.peer
        .restore(sid, &history[0].id, history[0].current_version)
        .unwrap();
    p.peer.sync(sid).unwrap();
    p.owner.sync(sid).unwrap();
    assert_eq!(fs::read_to_string(p.root.join(name)).unwrap(), "新报告");
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn retry_after_pending_editor_does_not_duplicate_conflicts() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    let file = p.dir.join("计划.md");
    fs::write(&file, "我的改动").unwrap();
    let db = rusqlite::Connection::open(p._b.path().join("sag.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE drafts(path TEXT PRIMARY KEY,value TEXT NOT NULL);")
        .unwrap();
    db.execute(
        "INSERT INTO drafts VALUES (?, '{}')",
        [file.to_string_lossy()],
    )
    .unwrap();
    fs::write(p.root.join("计划.md"), "共享改动").unwrap();
    p.owner.sync(sid).unwrap();
    for _ in 0..2 {
        assert_eq!(p.peer.sync(sid).unwrap_err().to_string(), "unsaved_draft");
    }
    db.execute("DELETE FROM drafts", []).unwrap();
    p.peer.sync(sid).unwrap();
    assert_eq!(p.peer.conflicts(sid).unwrap().len(), 1);
    assert_eq!(fs::read_to_string(file).unwrap(), "共享改动");
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn comparison_and_restore_must_match_the_version_on_screen() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    let mine = p.dir.join("计划.md");
    let remote = p.root.join("计划.md");
    fs::write(&mine, "本地修改").unwrap();
    fs::write(&remote, "共享修改").unwrap();
    p.owner.sync(sid).unwrap();
    p.peer.sync(sid).unwrap();
    let seen = p.peer.conflicts(sid).unwrap().pop().unwrap();
    let history = p.peer.history(sid).unwrap().pop().unwrap();
    fs::write(&remote, "查看期间有更新").unwrap();
    p.owner.sync(sid).unwrap();
    p.peer.sync(sid).unwrap();
    assert_eq!(
        p.peer
            .resolve(
                sid,
                &seen.id,
                sag_folder_sync::Resolution::Mine,
                seen.current_version
            )
            .unwrap_err()
            .to_string(),
        "revision_conflict"
    );
    assert_eq!(
        p.peer
            .restore(sid, &history.id, history.current_version)
            .unwrap_err()
            .to_string(),
        "revision_conflict"
    );
    assert_eq!(fs::read_to_string(&mine).unwrap(), "查看期间有更新");
    assert_eq!(p.peer.conflicts(sid).unwrap().len(), 1);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn parallel_creations_cannot_overlap_a_local_root() {
    let home = TempDir::new().unwrap();
    let owner = client(&home, 1);
    let folder = home.path().join("项目");
    fs::create_dir_all(folder.join("子目录")).unwrap();
    let ready = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            ready.wait();
            owner.create(&folder, Mode::Two)
        });
        let b = scope.spawn(|| {
            ready.wait();
            owner.create(&folder.join("子目录"), Mode::Two)
        });
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert_eq!(owner.spaces().unwrap().len(), 1);
    assert!(results
        .iter()
        .any(|r| r.as_ref().err().is_some_and(|e| e.to_string() == "overlap")));
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn concurrent_invitations_keep_both_private_notes() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    let ready = std::sync::Barrier::new(2);
    let (a, b) = std::thread::scope(|scope| {
        let one = scope.spawn(|| {
            ready.wait();
            p.owner.invite(sid, 600, "第一台")
        });
        let two = scope.spawn(|| {
            ready.wait();
            p.owner.invite(sid, 600, "第二台")
        });
        (one.join().unwrap().unwrap(), two.join().unwrap().unwrap())
    });
    assert_ne!(a.code, b.code);
    let notes = p
        .owner
        .status(sid)
        .unwrap()
        .invites
        .into_iter()
        .map(|i| i.note)
        .collect::<Vec<_>>();
    assert!(notes.contains(&"第一台".to_owned()) && notes.contains(&"第二台".to_owned()));
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn a_pending_delete_review_is_not_an_automatic_retry() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    fs::remove_file(p.root.join("计划.md")).unwrap();
    let review = p.owner.sync(sid).unwrap().review.unwrap();
    assert!(review.paths.contains(&"计划.md".to_owned()));
    drop(p.owner);
    let owner = client(&p._a, 1).with_clock(|| 2_000_000_000);
    assert!(owner.due().unwrap().is_empty());
    assert!(owner.available().unwrap().is_empty());
    assert_eq!(
        owner
            .plan(sid)
            .unwrap()
            .report
            .unwrap()
            .review
            .unwrap()
            .token,
        review.token
    );
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn remove_between_upload_chunks_blocks_retries_and_invites() {
    use std::sync::Arc;
    let p = paired(Mode::Two);
    let sid = &p.sid;
    drop(p.peer);
    let mut photo = picture();
    photo.resize(9_000_000, 0);
    fs::write(p.dir.join("原图.png"), &photo).unwrap();
    let stale = p.owner.invite(sid, 3600, "未兑换").unwrap();
    let device = p
        .owner
        .status(sid)
        .unwrap()
        .devices
        .into_iter()
        .find(|m| !m.manager)
        .unwrap()
        .device;
    let owner = Arc::new(p.owner);
    let admin = owner.clone();
    let peer = client(&p._b, 2).with_progress(move |part| {
        if part.stage == "upload" && part.done == 1 {
            admin.revoke(&part.sid, &device).unwrap();
        }
    });
    assert_eq!(peer.sync(sid).unwrap_err().to_string(), "access_required");
    assert_eq!(peer.sync(sid).unwrap_err().to_string(), "access_required");
    assert_eq!(fs::read(p.dir.join("原图.png")).unwrap(), photo);
    assert!(owner.plan(sid).unwrap().recovery_due);
    owner.sync(sid).unwrap();
    assert!(!p.root.join("原图.png").exists());
    assert_eq!(owner.status(sid).unwrap().files, 1);
    let fresh = TempDir::new().unwrap();
    assert!(client(&fresh, 3).join(&stale.link, &stale.code).is_err());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn running_transfer_defers_local_restore_and_local_rebind() {
    use std::sync::{mpsc, Arc, Mutex};
    let p = paired(Mode::Two);
    fs::write(p.root.join("计划.md"), "另稿").unwrap();
    p.owner.sync(&p.sid).unwrap();
    let h = p.owner.history(&p.sid).unwrap().pop().unwrap();
    drop(p.owner);
    fs::write(p.root.join("新增.md"), "测试").unwrap();
    let (tx, go) = mpsc::channel();
    let (ready, rx) = mpsc::channel();
    let rx = Mutex::new(rx);
    let a = Arc::new(client(&p._a, 1).with_progress(move |ev| {
        if ev.stage == "upload" {
            tx.send(()).unwrap();
            rx.lock()
                .unwrap()
                .recv_timeout(std::time::Duration::from_secs(8))
                .unwrap();
        }
    }));
    let b = a.clone();
    let sid = p.sid.clone();
    let t = std::thread::spawn(move || b.sync(&sid));
    go.recv_timeout(std::time::Duration::from_secs(8)).unwrap();
    let first = a.restore(&p.sid, &h.id, h.current_version);
    let second = a.relocate(&p.sid, &p.root);
    ready.send(()).unwrap();
    t.join().unwrap().unwrap();
    assert_eq!(first.unwrap_err().to_string(), "already_running");
    assert_eq!(second.err().unwrap().to_string(), "already_running");
    assert_eq!(fs::read_to_string(p.root.join("计划.md")).unwrap(), "另稿");
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn maximum_image_and_text_validate_on_both_devices_and_keep_good_copy() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    let mut photo = picture();
    photo.resize(20_000_000, 0);
    let text = vec![b'!'; 5_000_000];
    fs::write(p.root.join("边界.png"), &photo).unwrap();
    fs::write(p.root.join("正文.markdown"), &text).unwrap();
    let report = p.owner.sync(sid).unwrap();
    assert_eq!(report.sent, 2);
    assert_eq!(p.peer.sync(sid).unwrap().received, 2);
    assert_eq!(fs::read(p.dir.join("边界.png")).unwrap(), photo);
    assert_eq!(fs::read(p.dir.join("正文.markdown")).unwrap(), text);
    photo.push(1);
    fs::write(p.root.join("边界.png"), photo).unwrap();
    fs::write(p.root.join("正文.markdown"), [0x80]).unwrap();
    let failed = p.owner.sync(sid).unwrap();
    assert_eq!(failed.skipped.len(), 2);
    p.peer.sync(sid).unwrap();
    assert_eq!(
        fs::metadata(p.dir.join("边界.png")).unwrap().len(),
        20_000_000
    );
    assert_eq!(fs::read(p.dir.join("正文.markdown")).unwrap(), text);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn offline_receiver_resumes_old_queue_across_two_rotations() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    let c = TempDir::new().unwrap();
    let dir = c.path().join("工作");
    let other = client(&c, 3);
    enroll(&p.owner, sid, &other, "新电脑", &dir);
    other.sync(sid).unwrap();
    drop(other);
    fs::write(dir.join("离线.md"), "保留我的改动").unwrap();
    let proxy = Relay::new("commit", 1, Fault::Disconnect);
    let before = FolderSync::open(c.path(), [3; 32], &proxy.origin).unwrap();
    assert!(before.sync(sid).is_err());
    drop(before);
    drop(proxy);
    let b_id = p
        .owner
        .status(sid)
        .unwrap()
        .devices
        .into_iter()
        .find(|d| !d.manager && d.note != "新电脑")
        .unwrap()
        .device;
    p.owner.revoke(sid, &b_id).unwrap();
    fs::write(p.root.join("新增.md"), "第二轮").unwrap();
    p.owner.sync(sid).unwrap();
    p.peer.forget_revoked(sid).unwrap();
    enroll(
        &p.owner,
        sid,
        &p.peer,
        "临时重连",
        &p._b.path().join("临时"),
    );
    p.peer.leave(sid).unwrap();
    assert_eq!(p.owner.status(sid).unwrap().epoch, 3);
    let after = client(&c, 3);
    let report = after.sync(sid).unwrap();
    assert_eq!(report.sent, 1);
    assert_eq!(report.received, 1);
    assert_eq!(fs::read_to_string(dir.join("计划.md")).unwrap(), "周五交稿");
    assert_eq!(fs::read_to_string(dir.join("新增.md")).unwrap(), "第二轮");
    p.owner.sync(sid).unwrap();
    assert_eq!(
        fs::read_to_string(p.root.join("离线.md")).unwrap(),
        "保留我的改动"
    );
    assert!(p.peer.status(sid).is_err());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn download_replaced_between_parts_reloads_current_entry() {
    let p = paired(Mode::Two);
    let sid = &p.sid;
    drop(p.peer);
    let mut photo = picture();
    photo.resize(5_000_000, 0);
    let path = p.root.join("照片.png");
    fs::write(&path, photo).unwrap();
    p.owner.sync(sid).unwrap();
    let peer = client(&p._b, 2).with_progress(move |ev| {
        if ev.stage == "download" && ev.done == 1 {
            fs::write(&path, picture()).unwrap();
            p.owner.sync(&ev.sid).unwrap();
        }
    });
    peer.sync(sid).unwrap();
    assert_eq!(fs::read(p.dir.join("照片.png")).unwrap(), picture());
    assert!(peer.history(sid).unwrap().is_empty());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn archive_write_failure_prevents_overwrite_and_can_retry() {
    let p = paired(Mode::Two);
    fs::write(p.root.join("计划.md"), "新版").unwrap();
    p.owner.sync(&p.sid).unwrap();
    let old = p.peer.plan(&p.sid).unwrap().last;
    let db = rusqlite::Connection::open(p._b.path().join("private-sync/folders.sqlite")).unwrap();
    db.execute_batch("CREATE TRIGGER no_storage BEFORE INSERT ON copies BEGIN SELECT RAISE(ABORT, 'database or disk is full'); END;").unwrap();
    let err = p.peer.sync(&p.sid).unwrap_err();
    assert!(
        err.to_string().contains("database or disk is full"),
        "{err}"
    );
    assert_eq!(
        fs::read_to_string(p.dir.join("计划.md")).unwrap(),
        "周五交稿"
    );
    assert_eq!(p.peer.plan(&p.sid).unwrap().last, old);
    db.execute_batch("DROP TRIGGER no_storage").unwrap();
    drop(p.peer);
    let peer = client(&p._b, 2);
    peer.sync(&p.sid).unwrap();
    assert_eq!(fs::read_to_string(p.dir.join("计划.md")).unwrap(), "新版");
    assert_eq!(peer.history(&p.sid).unwrap().len(), 1);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn partial_manifest_never_applies_or_advances_cursor() {
    let p = paired(Mode::Two);
    drop(p.peer);
    fs::write(p.root.join("计划.md"), "要全部读完再更新").unwrap();
    for n in 0..129 {
        fs::create_dir(p.root.join(format!("资料-{n:03}"))).unwrap()
    }
    p.owner.sync(&p.sid).unwrap();
    let net = Relay::new("pull", 2, Fault::Disconnect);
    let peer = FolderSync::open(p._b.path(), [2; 32], &net.origin).unwrap();
    assert!(peer.sync(&p.sid).is_err());
    assert_eq!(net.calls("pull").len(), 2);
    assert_eq!(fs::read_dir(&p.dir).unwrap().count(), 1);
    assert_eq!(
        fs::read_to_string(p.dir.join("计划.md")).unwrap(),
        "周五交稿"
    );
    drop(peer);
    client(&p._b, 2).sync(&p.sid).unwrap();
    assert_eq!(fs::read_dir(&p.dir).unwrap().count(), 130);
    assert_eq!(
        fs::read_to_string(p.dir.join("计划.md")).unwrap(),
        "要全部读完再更新"
    );
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn case_only_renames_keep_identity_and_do_not_reupload() {
    let p = paired(Mode::Two);
    fs::create_dir(p.root.join("drafts")).unwrap();
    fs::rename(p.root.join("计划.md"), p.root.join("drafts/plan.md")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    fs::rename(p.root.join("drafts/plan.md"), p.root.join("drafts/Plan.md")).unwrap();
    fs::rename(p.root.join("drafts"), p.root.join("Drafts")).unwrap();
    assert_eq!(p.owner.sync(&p.sid).unwrap().sent, 0);
    assert_eq!(p.peer.sync(&p.sid).unwrap().sent, 0);
    let entry = fs::read_dir(&p.dir).unwrap().next().unwrap().unwrap();
    assert_eq!(entry.file_name(), "Drafts");
    assert_eq!(
        fs::read_dir(entry.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .file_name(),
        "Plan.md"
    );
    assert!(p.peer.history(&p.sid).unwrap().is_empty());
    assert_eq!(p.peer.sync(&p.sid).unwrap().sent, 0);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn rename_parent_and_child_in_one_round() {
    let p = paired(Mode::Two);
    fs::create_dir(p.root.join("草稿")).unwrap();
    fs::rename(p.root.join("计划.md"), p.root.join("草稿/计划.md")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    fs::rename(p.root.join("草稿/计划.md"), p.root.join("草稿/提纲.md")).unwrap();
    fs::rename(p.root.join("草稿"), p.root.join("报告")).unwrap();
    assert_eq!(p.owner.sync(&p.sid).unwrap().sent, 0);
    assert_eq!(p.peer.sync(&p.sid).unwrap().sent, 0);
    assert_eq!(
        fs::read_to_string(p.dir.join("报告/提纲.md")).unwrap(),
        "周五交稿"
    );
    assert!(!p.dir.join("报告/计划.md").exists());
    assert_eq!(p.peer.sync(&p.sid).unwrap().sent, 0);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn remote_rename_while_editor_saves_by_atomic_replace() {
    let p = paired(Mode::Two);
    fs::rename(p.root.join("计划.md"), p.root.join("安排.md")).unwrap();
    fs::write(p.root.join("安排.md"), "远端修改").unwrap();
    p.owner.sync(&p.sid).unwrap();
    fs::write(p.dir.join(".edited"), "编辑器保存的正文").unwrap();
    fs::rename(p.dir.join(".edited"), p.dir.join("计划.md")).unwrap();
    p.peer.sync(&p.sid).unwrap();
    let conflicts = p.peer.conflicts(&p.sid).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(
        p.peer.preview(&p.sid, &conflicts[0].id).unwrap(),
        "编辑器保存的正文".as_bytes()
    );
    assert_eq!(
        fs::read_to_string(p.dir.join("安排.md")).unwrap(),
        "远端修改"
    );
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn remote_rename_survives_unsubmitted_deletion() {
    let p = paired(Mode::Two);
    fs::rename(p.root.join("计划.md"), p.root.join("已确认.md")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    fs::remove_file(p.dir.join("计划.md")).unwrap();
    let received = p.peer.sync(&p.sid).unwrap();
    assert_eq!(received.received, 1);
    assert_eq!(
        fs::read_to_string(p.dir.join("已确认.md")).unwrap(),
        "周五交稿"
    );
    assert!(!p.dir.join("计划.md").exists());
    assert_eq!(p.peer.sync(&p.sid).unwrap().sent, 0);
    assert_eq!(p.owner.sync(&p.sid).unwrap().received, 0);
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn local_addition_follows_remote_directory_rename() {
    let p = paired(Mode::Two);
    fs::create_dir(p.root.join("旧")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    fs::rename(p.root.join("旧"), p.root.join("新")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    fs::write(p.dir.join("旧/离线.md"), "内容").unwrap();
    assert_eq!(p.peer.sync(&p.sid).unwrap().sent, 1);
    p.owner.sync(&p.sid).unwrap();
    assert_eq!(
        fs::read_to_string(p.root.join("新/离线.md")).unwrap(),
        "内容"
    );
    assert!(!p.dir.join("旧").exists());
}

#[test]
#[ignore = "requires an isolated local SAG-Publish"]
fn trash_failure_keeps_original_until_successful_retry() {
    let p = paired(Mode::Two);
    fs::write(p.root.join("另.md"), "另").unwrap();
    p.owner.sync(&p.sid).unwrap();
    p.peer.sync(&p.sid).unwrap();
    fs::remove_file(p.root.join("计划.md")).unwrap();
    p.owner.sync(&p.sid).unwrap();
    let blocked = client(&p._b, 2).with_trash(|_| anyhow::bail!("trash_failed"));
    assert_eq!(
        blocked.sync(&p.sid).unwrap_err().to_string(),
        "trash_failed"
    );
    assert_eq!(
        fs::read_to_string(p.dir.join("计划.md")).unwrap(),
        "周五交稿"
    );
    drop(blocked);
    p.peer.sync(&p.sid).unwrap();
    assert!(!p.dir.join("计划.md").exists());
    assert_eq!(
        fs::read_to_string(p._b.path().join("Trash/计划.md")).unwrap(),
        "周五交稿"
    );
}
