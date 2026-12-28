use super::images::{download, extension, public_client, references};
use crate::{error, rpc, AppState, Operation};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::Url;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::State;

#[derive(Serialize)]
pub struct Prepared {
    body: String,
    images: HashMap<String, String>,
    remote: HashMap<String, String>,
}

fn image_path(root: &Path, document: &Path, src: &str) -> Result<PathBuf> {
    ensure!(
        !src.starts_with(['/', '\\']) && !src.contains(['\\', ':']),
        "请使用发布文件夹内的相对图片路径"
    );
    let url = Url::from_file_path(document)
        .map_err(|_| anyhow::anyhow!("文档路径无效"))?
        .join(src)?;
    let path = url
        .to_file_path()
        .map_err(|_| anyhow::anyhow!("图片路径无效"))?;
    // File URLs drop the Windows verbatim prefix. Compare like paths and
    // use the original authorized root for filesystem access.
    let url_root = Url::from_directory_path(root)
        .map_err(|_| anyhow::anyhow!("发布目录无效"))?
        .to_file_path()
        .map_err(|_| anyhow::anyhow!("发布目录无效"))?;
    let rel = path.strip_prefix(url_root).context("图片超出发布目录")?;
    let mut current = root.to_owned();
    for part in rel.components() {
        ensure!(
            !part.as_os_str().to_string_lossy().starts_with('.'),
            "不能发布隐藏图片"
        );
        current.push(part);
        ensure!(
            !fs::symlink_metadata(&current)?.is_symlink(),
            "不能发布链接指向的文件"
        );
    }
    let path = current;
    ensure!(
        matches!(
            path.extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp"
        ),
        "图片格式不支持"
    );
    let metadata = fs::metadata(&path)?;
    ensure!(
        metadata.is_file() && metadata.len() <= 8 << 20,
        "图片无效或超过 8 MiB"
    );
    Ok(path)
}

async fn prepare<F: std::future::Future<Output = Result<String>> + Send>(
    authorize: impl Fn(String) -> F,
    root: &Path,
    path: &Path,
    code: &str,
    mut body: String,
    known: HashMap<String, String>,
    excluded: &[PathBuf],
) -> Result<Prepared> {
    let mut images = HashMap::new();
    let mut remote = HashMap::new();
    let client = public_client()?;
    let mut replacements = Vec::new();
    let mut size = 0;
    for (src, ranges) in references(&body) {
        if src.starts_with("data:image/") {
            continue;
        }
        let url_hash = format!("{:x}", Sha256::digest(&src));
        let is_remote = src.starts_with("https://");
        let digest = if let Some(id) = known.get(&url_hash).filter(|_| is_remote) {
            id.clone()
        } else {
            let bytes = if is_remote {
                let url = Url::parse(&src)?;
                download(&client, url)
                    .await
                    .map_err(|_| anyhow::anyhow!("无法下载正文图片，请检查图片链接和格式"))?
                    .0
            } else {
                let file =
                    image_path(root, path, &src).with_context(|| format!("无法读取图片 {src}"))?;
                if !excluded.is_empty() {
                    let image = file.canonicalize()?;
                    if excluded.iter().any(|dir| image.starts_with(dir)) {
                        replacements.extend(ranges.into_iter().map(|r| (r, String::from("()"))));
                        continue;
                    }
                }
                let local = file.to_string_lossy().into_owned();
                ensure!(
                    authorize(local.clone()).await? == local,
                    "图片路径与授权路径不一致"
                );
                fs::read(&file)?
            };
            ensure!(
                bytes.len() <= 8 << 20 && extension(&bytes)? != "avif",
                "图片格式不支持或超过 8 MiB"
            );
            let digest = format!("{:x}", Sha256::digest(&bytes));
            if !images.contains_key(&digest) {
                size += bytes.len();
                ensure!(
                    size <= 16 << 20 && images.len() < 500,
                    "单篇文档的图片过多或超过 16 MiB"
                );
                images.insert(digest.clone(), STANDARD.encode(bytes));
            }
            digest
        };
        if is_remote {
            remote.insert(url_hash, digest.clone());
        }
        for range in ranges {
            replacements.push((range, format!("(https://sag.wiki/{code}/media/{digest})")));
        }
    }
    replacements.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    for (range, url) in replacements {
        body.replace_range(range, &url)
    }
    Ok(Prepared {
        body,
        images,
        remote,
    })
}

#[tauri::command]
pub async fn prepare_publish_images(
    window: tauri::Window,
    state: State<'_, Arc<AppState>>,
    root: String,
    path: String,
    code: String,
    body: String,
    known: HashMap<String, String>,
    excluded: Vec<PathBuf>,
) -> Result<Prepared, String> {
    if window.label() != "main" || !Path::new(&path).starts_with(&root) {
        return Err("发布目录无效".into());
    }
    let state = state.inner();
    prepare(
        |path| async move {
            let authorized = rpc(
                state,
                Operation::AuthorizePath {
                    path,
                    reveal: false,
                },
            )
            .await
            .map_err(anyhow::Error::msg)?;
            Ok(authorized.as_str().unwrap().to_owned())
        },
        Path::new(&root),
        Path::new(&path),
        &code,
        body,
        known,
        &excluded,
    )
    .await
    .map_err(|e| error(format!("{e:#}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn publish_only_referenced_images() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path();
        image::RgbImage::new(2, 2).save(root.join("图 1.png"))?;
        let md =
            "![图](<图 1.png>)\n\n![二][p]\n\n[p]: 图%201.png\n\n`![例](missing.png)`".to_string();
        let out = prepare(
            |file| async move { Ok(file) },
            root,
            &root.join("doc.md"),
            "ABC123ABC123",
            md,
            HashMap::new(),
            &[],
        )
        .await?;
        assert_eq!(out.images.len(), 1);
        assert_eq!(
            out.body
                .matches("https://sag.wiki/ABC123ABC123/media/")
                .count(),
            2
        );
        assert!(out.body.contains("`![例](missing.png)`"));
        Ok(())
    }
    #[tokio::test]
    async fn private_images_are_never_read_or_sent() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().canonicalize()?;
        let private = root.join("内部");
        fs::create_dir(&private)?;
        image::RgbImage::new(1, 1).save(private.join("图.png"))?;
        let result = prepare(
            |_| async { anyhow::bail!("private image should not be read") },
            &root,
            &root.join("文章.md"),
            "ABC123ABC123",
            "![图](内部/图.png)\n\n正文".into(),
            HashMap::new(),
            &[private],
        )
        .await?;
        assert!(result.body.contains("正文"));
        assert!(!result.body.contains("内部"));
        assert!(result.images.is_empty());
        Ok(())
    }
    #[test]
    fn publish_relative_jpeg_from_canonical_root() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?.join("图片发布测试");
        fs::create_dir_all(root.join("图片"))?;
        let doc = root.join("文档.md");
        let image = root.join("图片/Q001-01.jpg");
        fs::write(&image, b"test")?;
        for src in ["图片/Q001-01.jpg", "./图片/Q001-01.jpg"] {
            assert_eq!(image_path(&root, &doc, src)?, image.canonicalize()?);
        }
        Ok(())
    }

    #[test]
    fn confines_images_to_the_selected_folder() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().join("blog");
        fs::create_dir_all(root.join("posts"))?;
        fs::create_dir_all(root.join("assets"))?;
        let doc = root.join("posts/a.md");
        let img = root.join("assets/图 1.jpg");
        fs::write(&img, b"test")?;
        assert_eq!(image_path(&root, &doc, "../assets/图%201.jpg")?, img);
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("assets"), root.join("alias"))?;
        for src in [
            "../alias/图%201.jpg",
            "../../private.jpg",
            "/private.jpg",
            "file:///secret.jpg",
            "%2E%2E/%2E%2E/private.jpg",
        ] {
            assert!(image_path(&root, &doc, src).is_err())
        }
        Ok(())
    }
}
