//! Run offer and verify on one computer, and receive on another.
//! Give the receiver only the invitation from a new, private test directory.
use sag_folder_sync::{FolderSync, Mode};
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires two platforms and a loopback relay"]
fn cross_platform_folder() {
    let origin = env::var("SAG_SYNC_TEST_URL").unwrap();
    assert!(
        origin.starts_with("http://127.0.0.1:"),
        "a disposable local relay is required"
    );
    let home = PathBuf::from(env::var_os("SAG_SYNC_TEST_HOME").unwrap());
    let invite = home.join("invitation");
    let root = home.join("跨平台资料");
    let name = "一月/周报.md";
    let md = "![封面](../图册/封面.png)\r\n周五发布\r\n";
    let update = "![封面](../图册/封面.png)\r\n另一台设备已确认\r\n";
    match env::var("SAG_SYNC_TEST_PHASE").unwrap().as_str() {
        "offer" => {
            assert!(!invite.exists());
            fs::create_dir(&root).unwrap();
            let owner = FolderSync::open(&home, [11; 32], &origin).unwrap();
            for dir in ["一月", "图册", "空目录"] {
                fs::create_dir(root.join(dir)).unwrap();
            }
            image::RgbImage::from_pixel(3, 2, image::Rgb([17, 21, 93]))
                .save(root.join("图册/封面.png"))
                .unwrap();
            fs::write(root.join(name), md).unwrap();
            let sid = owner.create(&root, Mode::Two).unwrap().sid;
            assert_eq!(owner.sync(&sid).unwrap().sent, 2);
            let i = owner.invite(&sid, 600, "测试接收端").unwrap();
            fs::write(invite, format!("{}\n{}", i.link, i.code)).unwrap();
        }
        "receive" => {
            let other = FolderSync::open(&home, [12; 32], &origin).unwrap();
            let raw = fs::read_to_string(invite).unwrap();
            let (link, code) = raw.split_once('\n').unwrap();
            let space = other.join(link, code).unwrap();
            let sid = &space.sid;
            other.bind(sid, &root).unwrap();
            assert_eq!(other.sync(sid).unwrap().received, 2);
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), md);
            assert!(root.join("空目录").is_dir());
            let img = image::open(root.join("图册/封面.png")).unwrap().to_rgb8();
            assert_eq!(
                (img.width(), img.height(), img[(0, 0)].0),
                (3, 2, [17, 21, 93])
            );
            fs::write(root.join(name), update).unwrap();
            fs::rename(root.join("一月"), root.join("二月")).unwrap();
            other.sync(sid).unwrap();
            assert_eq!(other.sync(sid).unwrap().sent, 0);
        }
        "verify" => {
            let owner = FolderSync::open(&home, [11; 32], &origin).unwrap();
            let sid = &owner.spaces().unwrap()[0].sid;
            let report = owner.sync(sid).unwrap();
            assert_eq!(report.received, 1);
            assert!(!root.join(name).exists());
            assert_eq!(
                fs::read_to_string(root.join("二月/周报.md")).unwrap(),
                update
            );
            assert!(owner.conflicts(sid).unwrap().is_empty());
            assert_eq!(owner.history(sid).unwrap().len(), 1);
            owner.close(sid).unwrap();
            fs::remove_file(invite).unwrap();
        }
        _ => panic!("expected offer, receive or verify"),
    }
}
