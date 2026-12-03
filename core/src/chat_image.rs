//! Photo attachments for chat.
//!
//! The desktop shell stores selected photos in `<data>/chat-images`; the
//! service reads and normalizes them only for the turn that references them.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use sag_protocol::{photo, runtime::RuntimeSettings, types::ChatImage};
use std::{fs, path::Path};

use crate::conversion::vision;

const MAX_IMAGES: usize = 4;
const DIRECTORY: &str = photo::ATTACHMENT_DIRECTORY;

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

pub(crate) fn detect_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        Some("tiff")
    } else if bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && ["heic", "heix", "hevc", "hevx", "mif1", "msf1", "heim", "heis"]
            .iter()
            .any(|brand| &bytes[8..12] == brand.as_bytes())
    {
        Some("heic")
    } else {
        None
    }
}

/// Persist one photo for the web workspace. Desktop uploads are normalized by
/// the Tauri command; this path keeps the original and lets `resolve` create a
/// bounded preview when the photo is sent.
pub(crate) fn store_upload(data: &Path, name: &str, extension: &str, bytes: &[u8], generation: photo::AttachmentGeneration) -> Result<ChatImage> {
    let _guard = generation.write_guard(data)?;
    ensure!(bytes.len() <= photo::MAX_BYTES, "照片不得超过 20 MiB");
    ensure!(
        matches!(
            extension,
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "heif"
        ),
        "不支持的聊天图片格式"
    );
    let name: String = name
        .trim()
        .chars()
        .filter(|character| !character.is_control())
        .take(120)
        .collect();
    let name = if name.is_empty() { "照片".to_owned() } else { name };
    let base = data.join(DIRECTORY);
    fs::create_dir_all(&base).context("无法创建照片目录")?;
    let stem = uuid::Uuid::new_v4().simple().to_string();
    let id = format!("{stem}.{extension}");
    let path = base.join(&id);
    fs::write(&path, bytes).context("无法保存照片")?;
    fs::write(
        base.join(format!("{stem}.json")),
        serde_json::json!({ "name": name }).to_string(),
    )
    .context("无法保存照片信息")?;
    Ok(ChatImage {
        id,
        name,
        width: 0,
        height: 0,
        path: path.display().to_string(),
    })
}

#[cfg(test)]
pub(crate) fn store(data: &Path, name: &str, extension: &str, bytes: &[u8]) -> Result<ChatImage> {
    store_upload(data, name, extension, bytes, photo::AttachmentGeneration::capture(data)?)
}

/// An original chat upload may need decoding before the browser can display it.
pub(crate) fn draft_preview(data: &Path, path: &Path, runtime: &RuntimeSettings, cancel: &dyn Fn() -> bool) -> Result<Option<String>> {
    let Some(id) = path.file_name().and_then(|name| name.to_str()).filter(|name| valid_id(name)) else { return Ok(None) };
    if data.join(DIRECTORY).canonicalize().ok().as_deref() != path.parent() { return Ok(None) }
    let images = resolve(data, &[id.to_owned()], runtime, cancel)?;
    Ok(images.into_iter().next().map(|photo| photo.data_url))
}

pub(crate) fn resolve(data: &Path, ids: &[String], runtime: &RuntimeSettings, cancel: &dyn Fn() -> bool) -> Result<Vec<Resolved>> {
    if ids.is_empty() { return Ok(Vec::new()); }
    let _guard = photo::attachment_guard(data)?;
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
        let extension = canonical
            .extension()
            .and_then(|value| value.to_str())
            .context("照片附件缺少扩展名")?;
        let raw = photo::read_file(&canonical).context("无法读取照片附件")?;
        let (bytes, mime, width, height) = vision::chat_photo(&raw, extension, runtime, cancel)?;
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
    fn a_bmp_draft_has_a_browser_preview_before_sending() {
        let dir = tempfile::tempdir().unwrap();
        let mut bmp = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(3, 2).write_to(&mut bmp, image::ImageFormat::Bmp).unwrap();
        let photo = store(dir.path(), "photo.bmp", "bmp", bmp.get_ref()).unwrap();
        let stored = Path::new(&photo.path).canonicalize().unwrap();
        let preview = draft_preview(dir.path(), &stored, &RuntimeSettings::default(), &|| false).unwrap().unwrap();
        assert!(preview.starts_with("data:image/png;base64,"));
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
        let resolved = resolve(directory.path(), &[id.into()], &RuntimeSettings::default(), &|| false).unwrap();
        assert_eq!(resolved[0].meta.name, "海边照片");
        assert!(resolved[0].data_url.starts_with("data:image/png;base64,"));
        assert!(resolved[0].meta.path.ends_with("0123456789abcdef0123456789abcdef.preview.png"));
        assert!(std::path::Path::new(&resolved[0].meta.path).is_file());
        assert!(resolved[0].meta.width > 0 && resolved[0].meta.height > 0);
    }

    #[test]
    fn uploads_are_stored_and_resolved_with_their_name() {
        let directory = tempfile::tempdir().unwrap();
        let png = include_bytes!("../assets/image-probe.png");
        assert_eq!(detect_extension(png), Some("png"));
        let stored = store(directory.path(), "海滩.png", "png", png).unwrap();
        assert_eq!(stored.name, "海滩.png");
        assert_eq!(stored.id.len(), 36);
        assert!(stored.id.ends_with(".png"));
        assert!(std::path::Path::new(&stored.path).is_file());
        let resolved = resolve(directory.path(), &[stored.id.clone()], &RuntimeSettings::default(), &|| false).unwrap();
        assert_eq!(resolved[0].meta.name, "海滩.png");
        assert!(resolved[0].data_url.starts_with("data:image/png;base64,"));
        assert!(resolved[0].meta.width > 0 && resolved[0].meta.height > 0);
    }

    #[test]
    fn unknown_uploads_are_rejected() {
        assert_eq!(detect_extension(b"not a photo"), None);
        let directory = tempfile::tempdir().unwrap();
        assert!(store(directory.path(), "x", "png", b"not a photo").is_ok());
        assert!(store(directory.path(), "x", "exe", b"MZ").is_err());
    }

    #[test]
    fn missing_attachments_report_a_readable_error() {
        let directory = tempfile::tempdir().unwrap();
        let error = resolve(
            directory.path(),
            &["0123456789abcdef0123456789abcdef.jpg".into()], &RuntimeSettings::default(), &|| false,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("不存在"), "{error}");
    }
}
