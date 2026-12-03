use sag_core::store::Store;
use sag_protocol::photo::ATTACHMENT_DIRECTORY;
use std::fs;

#[test]
fn both_clear_operations_remove_app_owned_chat_photos_and_preserve_originals() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("app");
    let store = Store::open(&data.join("index.sqlite")).unwrap();
    let original = temp.path().join("original.png");
    fs::write(&original, b"photo").unwrap();
    for clear_everything in [false, true] {
        let attachments = data.join(ATTACHMENT_DIRECTORY);
        fs::create_dir(&attachments).unwrap();
        for name in ["photo.png", "photo.preview.png", "photo.json"] {
            fs::copy(&original, attachments.join(name)).unwrap();
        }
        if clear_everything { store.clear_all_data().unwrap(); }
        else { store.clear_conversations().unwrap(); }
        assert!(!attachments.exists());
        assert_eq!(fs::read(&original).unwrap(), b"photo");
    }
    store.clear_conversations().unwrap();
}
