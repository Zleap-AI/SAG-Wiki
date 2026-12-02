//! Photo attachments for chat.
//!
//! The desktop shell stores selected photos in `<data>/chat-images`; the
//! service reads and normalizes them only for the turn that references them.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use sag_protocol::types::ChatImage;
use std::{fs, path::Path};

use crate::conversion::vision;

const MAX_IMAGES: usize = 4;
const MAX_RAW_BYTES: u64 = 20 * 1024 * 1024;
const DIRECTORY: &str = "chat-images";

#[derive(Debug)]
pub(crate) struct Resolved {
    pub meta: ChatImage,
    pub data_url: String,
}

fn valid_id(id: &str) -> bool {
    let Some((stem, extension)) = id.rsplit_once('.') else { return false };
    stem.len() == 32
        && stem.bytes().all(|byte| byte.is_ascii_hexdigit())
        && matches!(
            extension.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "heif"
        )
}

fn display_name(data: &Path, id: &str) -> String {
    let sidecar = data.join(DIRECTORY).join(format!("{}.json", id.split('.').next().unwrap_or_default()));
    fs::read(sidecar)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|value| value["name"].as_str().map(str::to_owned))
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "照片".into())
}

pub(crate) fn resolve(data: &Path, ids: &[String]) -> Result<Vec<Resolved>> {
    ensure!(ids.len() <= MAX_IMAGES, "每轮最多附加 {MAX_IMAGES} 张照片");
    let base = data.join(DIRECTORY);
    let canonical_base = base.canonicalize().unwrap_or_else(|_| base.clone());
    let mut resolved = Vec::with_capacity(ids.len());
    for id in ids {
        ensure!(valid_id(id), "照片附件标识无效");
        let path = base.join(id);
        ensure!(path.is_file(), "照片附件不存在，请重新选择");
        let canonical = path.canonicalize().context("无法读取照片附件")?;
        ensure!(canonical.starts_with(&canonical_base), "照片附件路径无效");
        ensure!(
            fs::metadata(&canonical)?.len() <= MAX_RAW_BYTES,
            "照片附件不得超过 20 MiB"
        );
        let extension = canonical
            .extension()
            .and_then(|value| value.to_str())
            .context("照片附件缺少扩展名")?;
        let raw = fs::read(&canonical).context("无法读取照片附件")?;
        let (bytes, mime, width, height) = vision::chat_photo(&raw, extension)?;
        // Store a normalized preview next to the original so history can display
        // HEIC and oversized photos without decoding them again.
        let stem = id.split('.').next().unwrap_or_default();
        let extension = if mime == "image/png" { "png" } else { "jpg" };
        let preview = base.join(format!("{stem}.preview.{extension}"));
        fs::write(&preview, &bytes).context("无法保存照片预览")?;
        resolved.push(Resolved {
            meta: ChatImage {
                id: id.clone(),
                name: display_name(data, id),
                width,
                height,
                path: preview.display().to_string(),
            },
            data_url: format!("data:{mime};base64,{}", STANDARD.encode(&bytes)),
        });
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachment_ids_cannot_escape_the_chat_image_directory() {
        assert!(valid_id("0123456789abcdef0123456789abcdef.jpg"));
        assert!(valid_id("0123456789abcdef0123456789abcdef.heic"));
        assert!(!valid_id("../0123456789abcdef0123456789abcdef.jpg"));
        assert!(!valid_id("0123456789abcdef0123456789abcdef.png.exe"));
        assert!(!valid_id("short.png"));
        assert!(!valid_id("0123456789abcdef0123456789abcdef.svg"));
    }

    #[test]
    fn resolves_stored_photos_with_a_display_name() {
        let directory = tempfile::tempdir().unwrap();
        let base = directory.path().join(DIRECTORY);
        fs::create_dir_all(&base).unwrap();
        let id = "0123456789abcdef0123456789abcdef.png";
        fs::write(base.join(id), include_bytes!("../assets/image-probe.png")).unwrap();
        fs::write(
            base.join("0123456789abcdef0123456789abcdef.json"),
            r#"{"name":"海边照片"}"#,
        )
        .unwrap();
        let resolved = resolve(directory.path(), &[id.into()]).unwrap();
        assert_eq!(resolved[0].meta.name, "海边照片");
        assert!(resolved[0].data_url.starts_with("data:image/png;base64,"));
        assert!(resolved[0].meta.path.ends_with("0123456789abcdef0123456789abcdef.preview.png"));
        assert!(std::path::Path::new(&resolved[0].meta.path).is_file());
        assert!(resolved[0].meta.width > 0 && resolved[0].meta.height > 0);
    }

    #[test]
    fn missing_attachments_report_a_readable_error() {
        let directory = tempfile::tempdir().unwrap();
        let error = resolve(
            directory.path(),
            &["0123456789abcdef0123456789abcdef.jpg".into()],
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("不存在"), "{error}");
    }
}
