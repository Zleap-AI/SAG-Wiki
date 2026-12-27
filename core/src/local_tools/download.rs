//! Desktop fetch with optional saving. Only a public URL can supply remote images.
//! A local document can also reference images in the current file scope.
use super::*;
use crate::{anydoc, conversion, figures, notes, online_import::remote};
use pulldown_cmark::{Event, Options, Parser, Tag};
use reqwest::{Client, Url};
use std::{io::Write, ops::Range};

const FILE_LIMIT: usize = 32 * 1024 * 1024;
const IMAGE_LIMIT: usize = 12 * 1024 * 1024;
const ASSET_LIMIT: usize = 64 * 1024 * 1024;
const MAX_IMAGES: usize = 32;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fetch {
    #[serde(default)]
    save: bool,
    source: String,
    path: Option<PathBuf>,
    include_images: Option<bool>,
}

struct Image {
    bytes: Vec<u8>,
    ext: &'static str,
}

impl Image {
    fn parse(bytes: Vec<u8>) -> Result<Self> {
        ensure!(bytes.len() <= IMAGE_LIMIT, "单张图片不能超过 12 MiB");
        let reader = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format()?;
        let ext = match reader.format() {
            Some(image::ImageFormat::Png) => "png",
            Some(image::ImageFormat::Jpeg) => "jpg",
            Some(image::ImageFormat::Gif) => "gif",
            Some(image::ImageFormat::WebP) => "webp",
            _ => bail!("仅支持 PNG、JPEG、GIF 和 WebP 图片"),
        };
        let (w, h) = reader.into_dimensions()?;
        ensure!(
            w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 48_000_000,
            "图片尺寸异常"
        );
        Ok(Self { bytes, ext })
    }
}

struct Document {
    body: String,
    // Offsets refer to the original body. Resolve the final folder only after
    // choosing a free filename, including any automatically assigned number.
    links: Vec<(Range<usize>, String, Option<usize>)>,
    images: Vec<Image>,
    missing: usize,
    first_error: Option<String>,
}

impl Document {
    fn new(body: String) -> Self {
        Self {
            body,
            links: vec![],
            images: vec![],
            missing: 0,
            first_error: None,
        }
    }

    fn skip(&mut self, reason: impl ToString) {
        self.missing += 1;
        self.first_error.get_or_insert_with(|| reason.to_string());
    }

    fn render(&self, folder: &str) -> String {
        let mut out = String::new();
        let mut cursor = 0;
        for (range, alt, index) in &self.links {
            out.push_str(&self.body[cursor..range.start]);
            cursor = range.end;
            let Some(index) = index else {
                // A failed relative link could point to an unrelated file at the destination.
                out.push_str(alt);
                continue;
            };
            let file = format!("{folder}/image-{}.{}", index + 1, self.images[*index].ext);
            let url = file
                .replace('%', "%25")
                .replace(' ', "%20")
                .replace('#', "%23")
                .replace('(', "%28")
                .replace(')', "%29");
            if range.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(&format!("![{alt}]({url})"));
            if range.is_empty() {
                out.push_str("\n\n");
            }
        }
        out.push_str(&self.body[cursor..]);
        out
    }
}

// Parse only Markdown HTML events so examples in code fences stay intact.
fn embedded_images(body: &str, base: &Url) -> String {
    let mut out = String::new();
    let mut cursor = 0;
    for (event, range) in Parser::new_ext(body, Options::ENABLE_TABLES).into_offset_iter() {
        if !matches!(event, Event::Html(_) | Event::InlineHtml(_)) {
            continue;
        }
        let html = &body[range.clone()];
        if !html.to_ascii_lowercase().contains("<img") {
            continue;
        }
        let dom = scraper::Html::parse_fragment(html);
        out.push_str(&body[cursor..range.start]);
        out.push_str(&remote::html_markdown(dom.root_element(), Some(base), true));
        cursor = range.end;
    }
    out.push_str(&body[cursor..]);
    out
}

fn article(html: &str, url: Option<&Url>) -> Result<(String, String)> {
    let dom = scraper::Html::parse_document(html);
    let first = |css: &str| dom.select(&scraper::Selector::parse(css).unwrap()).next();
    let root = first("article")
        .or_else(|| first("main"))
        .or_else(|| first("[role=main]"))
        .or_else(|| first("body"))
        .context("未找到网页正文")?;
    let title = first("h1")
        .or_else(|| first("title"))
        .map(|e| e.text().collect::<String>())
        .unwrap_or_default();
    let raw = remote::html_markdown(root, url, true);
    let mut body = String::new();
    let mut code = false;
    for line in raw.lines() {
        if line.trim_start().starts_with("````") {
            code = !code;
        }
        if !code && line.trim().is_empty() && body.ends_with("\n\n") {
            continue;
        }
        body.push_str(if code { line } else { line.trim() });
        body.push('\n');
    }
    ensure!(!body.trim().is_empty(), "网页未提供可读取的正文");
    if !title.trim().is_empty() && !body.starts_with("# ") {
        body = format!("# {}\n\n{body}", title.trim());
    }
    Ok((title, body))
}

fn convert(
    workspace: &Workspace,
    ext: &str,
    bytes: Vec<u8>,
    include_images: bool,
    cancel: &CancellationToken,
) -> Result<Document> {
    // Keep the original, the parser output and its manifest outside the library.
    let tmp = tempfile::tempdir()?;
    let source = tmp.path().join(format!("source.{ext}"));
    let output = tmp.path().join("document.md");
    fs::write(&source, bytes)?;
    let mut settings = workspace.store.settings()?;
    // Downloading a document does not grant permission to upload it to a parser.
    settings.mineru.enabled = false;
    let stop = || cancel.is_cancelled();
    if !include_images {
        conversion::convert(
            &source,
            &output,
            &workspace.store.docling,
            &settings,
            stop,
            |_| {},
        )?;
        return Ok(Document::new(fs::read_to_string(output)?));
    }
    conversion::convert_with_figures(
        &source,
        &output,
        &output,
        &workspace.store.docling,
        &settings,
        stop,
        |_| {},
    )?;
    figures::publish(&output)?;
    let mut doc = Document::new(fs::read_to_string(&output)?);
    let offsets: Vec<_> = std::iter::once(0)
        .chain(doc.body.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let mut size = 0;
    for (line, f) in
        figures::manifest_figures_with_limit(&output, &[(1, usize::MAX)], MAX_IMAGES + 1)?
    {
        ensure!(!stop(), "已停止");
        let length = fs::metadata(&f.path)?.len() as usize;
        if doc.images.len() >= MAX_IMAGES || length > IMAGE_LIMIT || size + length > ASSET_LIMIT {
            doc.skip("超过配图数量或大小限制");
            continue;
        }
        let img = match Image::parse(fs::read(&f.path)?) {
            Ok(img) => img,
            Err(e) => {
                doc.skip(e);
                continue;
            }
        };
        size += length;
        let at = offsets.get(line).copied().unwrap_or(doc.body.len());
        doc.links.push((
            at..at,
            f.caption.replace(['[', ']'], ""),
            Some(doc.images.len()),
        ));
        doc.images.push(img);
    }
    // The built-in Office text extractor may omit all figure positions.
    // Preserve embedded raster images at the end, without unpacking any archive paths.
    let media = match ext {
        "docx" => Some("word/media/"),
        "pptx" => Some("ppt/media/"),
        "xlsx" => Some("xl/media/"),
        _ => None,
    };
    if let Some(prefix) =
        media.filter(|_| doc.images.is_empty() && !settings.runtime.office_text_only)
    {
        use std::io::Read;
        let mut archive = zip::ZipArchive::new(fs::File::open(&source)?)?;
        let at = doc.body.len();
        for i in 0..archive.len() {
            ensure!(!stop(), "已停止");
            let entry = archive.by_index(i)?;
            if !entry.name().starts_with(prefix)
                || figures::asset_extension(Path::new(entry.name())).is_none()
            {
                continue;
            }
            let limit = IMAGE_LIMIT.min(ASSET_LIMIT - size);
            if doc.images.len() >= MAX_IMAGES || entry.size() > limit as u64 {
                doc.skip("超过配图数量或大小限制");
                continue;
            }
            let mut bytes = Vec::new();
            entry.take(limit as u64 + 1).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= limit, "内嵌图片超过大小限制");
            size += bytes.len();
            match Image::parse(bytes) {
                Ok(image) => {
                    doc.links
                        .push((at..at, String::new(), Some(doc.images.len())));
                    doc.images.push(image);
                }
                Err(e) => doc.skip(e),
            }
        }
    }
    doc.links.sort_by_key(|(r, _, _)| r.start);
    Ok(doc)
}

impl Workspace {
    async fn picture(&self, client: &Client, base: &Url, raw: &str, limit: usize) -> Result<Image> {
        let url = base.join(raw)?;
        let bytes = if url.scheme() == "file" && base.scheme() == "file" {
            let path = url
                .to_file_path()
                .map_err(|_| anyhow::anyhow!("图片路径无效"))?;
            // File URLs omit the verbatim prefix used by canonical Windows roots.
            // Keep the original components for checked_path to reject symlinks.
            #[cfg(windows)]
            let path = {
                let plain = path.to_str().context("图片路径无效")?;
                if let Some(share) = plain.strip_prefix(r"\\") {
                    PathBuf::from(format!(r"\\?\UNC\{share}"))
                } else {
                    PathBuf::from(format!(r"\\?\{plain}"))
                }
            };
            let (path, _, _) =
                self.checked_path(&path, &self.store.settings()?, &self.scope_paths()?, false)?;
            ensure!(
                figures::asset_extension(&path).is_some()
                    && fs::metadata(&path)?.len() <= limit as u64,
                "图片类型或大小不支持"
            );
            fs::read(path)?
        } else {
            remote::bounded_body(remote::public_response(client, url).await?, limit).await?
        };
        Image::parse(bytes)
    }

    async fn localize(
        &self,
        client: &Client,
        base: &Url,
        doc: &mut Document,
        cancel: &CancellationToken,
    ) -> Result<()> {
        let body = std::mem::take(&mut doc.body);
        let mut seen = HashMap::new();
        let mut remaining = ASSET_LIMIT;
        let mut next = 0;
        for (event, range) in Parser::new_ext(&body, Options::ENABLE_TABLES).into_offset_iter() {
            let Event::Start(Tag::Image { dest_url, .. }) = event else {
                continue;
            };
            if range.start < next {
                continue;
            }
            next = range.end;
            let index = if let Some(&value) = seen.get(dest_url.as_ref()) {
                value
            } else if seen.len() >= MAX_IMAGES || remaining == 0 {
                doc.skip("超过配图数量或大小限制");
                None
            } else {
                let result = tokio::select! {
                    _=cancel.cancelled()=>bail!("已停止"),
                    result=self.picture(client,base,&dest_url,remaining.min(IMAGE_LIMIT))=>result,
                };
                let value = match result {
                    Ok(image) => {
                        remaining -= image.bytes.len();
                        doc.images.push(image);
                        Some(doc.images.len() - 1)
                    }
                    Err(e) => {
                        doc.skip(e);
                        None
                    }
                };
                seen.insert(dest_url.to_string(), value);
                value
            };
            let alt = body[range.clone()]
                .strip_prefix("![")
                .and_then(|s| s.split_once(']'))
                .map_or("", |(a, _)| a);
            doc.links.push((range, alt.to_owned(), index));
        }
        doc.body = body;
        Ok(())
    }

    pub(crate) async fn fetch(&self, args: Value, cancel: &CancellationToken) -> Result<Value> {
        ensure!(!cancel.is_cancelled(), "已停止");
        let request: Fetch = serde_json::from_value(args)?;
        let source = request.source.trim();
        ensure!(!source.is_empty(), "请提供链接或文件路径");
        let client = remote::client()?;
        let (url, mime, bytes) = if Path::new(source).is_absolute() || Url::parse(source).is_err() {
            ensure!(
                request.save,
                "只读网页请提供公开链接。读取本地文件请用 read，另存请传 save=true"
            );
            let settings = self.store.settings()?;
            let scope = self.scope_paths()?;
            let (file, _, _) = self.checked_path(Path::new(source), &settings, &scope, false)?;
            ensure!(
                fs::metadata(&file)?.len() <= FILE_LIMIT as u64,
                "文档不能超过 32 MiB"
            );
            (
                Url::from_file_path(&file).map_err(|_| anyhow::anyhow!("无效的文件路径"))?,
                String::new(),
                fs::read(file)?,
            )
        } else {
            let fetch = async {
                let response = remote::public_response(&client, Url::parse(source)?).await?;
                let mime = response
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|h| h.to_str().ok())
                    .unwrap_or("")
                    .split(';')
                    .next()
                    .unwrap()
                    .trim()
                    .to_ascii_lowercase();
                anyhow::Ok((
                    response.url().clone(),
                    mime,
                    remote::bounded_body(response, FILE_LIMIT).await?,
                ))
            };
            tokio::select! {
                _=cancel.cancelled()=>bail!("已停止"),
                result=fetch=>result?,
            }
        };
        self.fetch_content(request, url, &mime, bytes, &client, cancel)
            .await
    }

    async fn fetch_content(
        &self,
        request: Fetch,
        url: Url,
        mime: &str,
        bytes: Vec<u8>,
        client: &Client,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        let Fetch {
            save,
            path,
            include_images,
            ..
        } = request;
        let include_images = save && include_images.unwrap_or(true);
        let name = percent_encoding::percent_decode_str(
            url.path_segments()
                .and_then(|mut parts| parts.next_back())
                .unwrap_or(""),
        )
        .decode_utf8_lossy();
        let filename = Path::new(name.as_ref());
        let mut title = filename
            .file_stem()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .or_else(|| url.host_str())
            .unwrap_or("download")
            .to_owned();
        let mut ext = filename
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if mime.starts_with("image/") || image::guess_format(&bytes).is_ok() {
            ensure!(save, "单张图片需要传 save=true 才能保存");
            let image = Image::parse(bytes)?;
            let output = path
                .unwrap_or_else(|| PathBuf::from(notes::file_name(&title)))
                .with_extension(image.ext);
            return self.save_download(&output, Content::Picture(image), cancel);
        }
        match mime {
            "text/html" | "application/xhtml+xml" => ext = "html".into(),
            "application/pdf" => ext = "pdf".into(),
            "application/msword" => ext = "doc".into(),
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => {
                ext = "docx".into()
            }
            "text/markdown" => ext = "md".into(),
            "text/plain" if !matches!(ext.as_str(), "md" | "markdown" | "txt" | "csv") => {
                ext = "txt".into()
            }
            _ => {}
        }
        let mut doc = if anydoc::handles_extension(&ext) {
            let workspace = self.clone();
            let token = cancel.clone();
            tokio::task::spawn_blocking(move || {
                convert(&workspace, &ext, bytes, include_images, &token)
            })
            .await??
        } else {
            ensure!(
                matches!(
                    ext.as_str(),
                    "html" | "htm" | "xhtml" | "md" | "markdown" | "txt"
                ),
                "不支持该下载格式"
            );
            let decoded = document_text::decode(&bytes)?;
            let body = if matches!(ext.as_str(), "html" | "htm" | "xhtml") {
                let (heading, body) = article(&decoded.body, Some(&url))?;
                if !heading.is_empty() {
                    title = heading
                }
                body
            } else {
                embedded_images(&decoded.body, &url)
            };
            let mut doc = Document::new(body);
            if include_images {
                tokio::time::timeout(
                    Duration::from_secs(90),
                    self.localize(client, &url, &mut doc, cancel),
                )
                .await
                .context("下载配图超时")??;
            } else {
                doc.body = notes::rewrite_images(&doc.body, |_| Some(String::new()));
            }
            doc
        };
        ensure!(
            !doc.body.trim().is_empty() && !doc.body.contains('\0'),
            "没有可读取的正文"
        );
        ensure!(!cancel.is_cancelled(), "已停止");
        if !save {
            return Ok(
                json!({"isError":false,"content":[{"type":"text","text":format!("<{url}>\n\n{}",doc.body)}]}),
            );
        }
        if url.scheme() != "file" {
            doc.body.push_str(&format!("\n\n<{url}>\n"));
        }
        let output = path
            .unwrap_or_else(|| PathBuf::from(notes::file_name(&title)))
            .with_extension("md");
        self.save_download(&output, Content::Markdown(doc), cancel)
    }

    fn save_download(
        &self,
        requested: &Path,
        content: Content,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        let scope = self.scope_paths()?;
        let settings = self.store.settings()?;
        let mut path = requested.to_owned();
        let stem = requested
            .file_stem()
            .context("缺少文件名")?
            .to_string_lossy();
        let ext = requested
            .extension()
            .context("缺少文件类型")?
            .to_string_lossy();
        let mut number = 1;
        let (path, root) = loop {
            ensure!(!cancel.is_cancelled(), "已停止");
            let (target, root, exists) = self.checked_path(&path, &settings, &scope, true)?;
            if !exists
                && !(matches!(&content,Content::Markdown(d) if !d.images.is_empty())
                    && target.with_extension("assets").try_exists()?)
            {
                break (target, root);
            }
            number += 1;
            path = requested.with_file_name(format!("{stem} ({number}).{ext}"));
        };
        let mut details = String::new();
        match content {
            Content::Picture(image) => save_image(&path, &image)?,
            Content::Markdown(doc) => {
                let dir = path.with_extension("assets");
                let body = doc.render(&dir.file_name().unwrap().to_string_lossy());
                if !doc.images.is_empty() {
                    fs::create_dir(&dir)?;
                }
                let mut written = vec![];
                let result = (|| {
                    for (i, image) in doc.images.iter().enumerate() {
                        ensure!(!cancel.is_cancelled(), "已停止");
                        let asset = dir.join(format!("image-{}.{}", i + 1, image.ext));
                        let (asset, _, _) = self.checked_path(&asset, &settings, &scope, true)?;
                        save_image(&asset, image)?;
                        written.push(asset);
                    }
                    ensure!(!cancel.is_cancelled(), "已停止");
                    self.store.save_text(&path, &body, None)
                })();
                if let Err(error) = result {
                    for asset in written {
                        fs::remove_file(asset)?
                    }
                    if !doc.images.is_empty() {
                        fs::remove_dir(&dir)?
                    }
                    return Err(error);
                }
                details = format!(
                    "，已保存 {} 张配图，{} 张未下载",
                    doc.images.len(),
                    doc.missing
                );
                if let Some(error) = doc.first_error {
                    details.push_str(&format!("（{error}）"));
                }
                self.scan
                    .send(IndexRequest::Paths {
                        root,
                        paths: vec![path.clone()],
                    })
                    .context("文件已保存，但无法通知索引服务")?;
            }
        }
        self.created.lock().unwrap().insert(path.clone());
        Ok(
            json!({"isError":false,"saved_path":path,"content":[{"type":"text","text":format!("已保存 {}{details}",path.display())}]}),
        )
    }
}

enum Content {
    Markdown(Document),
    Picture(Image),
}

fn save_image(path: &Path, image: &Image) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(&image.bytes)?;
    tmp.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sag_mcp::tests::fixture;

    #[tokio::test]
    async fn fetch_reads_without_writing_images_documents_or_index_entries() {
        let (_temp, tools, root) = fixture();
        let (tx, rx) = mpsc::channel();
        let ws = Workspace::new(tools.store, tx, tools.scope, None);
        let url = Url::parse("https://example.org/story").unwrap();
        let html = br#"<main><h1>Guide</h1><p>News</p><img src="https://127.0.0.1/x.png"><script>bad()</script></main>"#;
        for args in [
            json!({"source":url.as_str()}),
            json!({"source":url.as_str(),"save":false,"path":"Guide.md","include_images":true}),
        ] {
            let result = ws
                .fetch_content(
                    serde_json::from_value(args).unwrap(),
                    url.clone(),
                    "text/html",
                    html.to_vec(),
                    &remote::client().unwrap(),
                    &tools.cancel,
                )
                .await
                .unwrap();
            let body = result["content"][0]["text"].as_str().unwrap();
            assert!(
                body.contains(url.as_str()) && body.contains("# Guide") && body.contains("News")
            );
            assert!(!body.contains("x.png") && !body.contains("bad()"));
            assert!(result.get("saved_path").is_none());
        }
        assert!(!root.join("Guide.md").exists() && !root.join("Guide.assets").exists());
        assert!(ws.created.lock().unwrap().is_empty());
        assert!(rx.try_recv().is_err());
        for source in ["README.md", "http://127.0.0.1/", "file:///etc/hosts"] {
            assert!(ws
                .fetch(json!({"source":source}), &tools.cancel)
                .await
                .is_err());
        }
    }

    #[tokio::test]
    #[ignore = "requires internet access to example.org"]
    async fn fetch_live_public_page() {
        let (_temp, tools, root) = fixture();
        let (tx, rx) = mpsc::channel();
        let ws = Workspace::new(tools.store, tx, tools.scope, None);
        let mut session = crate::mcp::McpSession::open(
            vec![],
            &reqwest::Client::new(),
            5,
            &tools.cancel,
            &Default::default(),
        )
        .await
        .unwrap();
        session.attach_desktop(ws, &Default::default(), vec![]);
        let url = "https://example.org/";
        let result = session
            .call("fetch", json!({"source":url}), &tools.cancel)
            .await
            .unwrap();
        assert_eq!(result["isError"], false, "{result}");
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Example Domain"));
        assert!(rx.try_recv().is_err());
        let saved = session
            .call(
                "fetch",
                json!({"source":url,"save":true,"path":"demo.md"}),
                &tools.cancel,
            )
            .await
            .unwrap();
        assert_eq!(saved["isError"], false, "{saved}");
        assert_eq!(saved["saved_path"], json!(root.join("demo.md")));
        assert!(fs::read_to_string(root.join("demo.md"))
            .unwrap()
            .contains("Example Domain"));
    }

    #[tokio::test]
    async fn copy_preserves_local_images_and_does_not_replace_files() {
        let (_temp, tools, root) = fixture();
        let (tx, rx) = mpsc::channel();
        let ws = Workspace::new(tools.store, tx, tools.scope, None);
        let png = include_bytes!("../../assets/image-probe.png");
        fs::write(root.join("示例 1.png"), png).unwrap();
        let body="# 示例\n\n![first](示例%201.png)\n\n<img alt=\"second\" src=\"示例%201.png\">\n\n~~~md\n![no](bad.png)\n~~~\n";
        fs::write(root.join("示例.md"), body).unwrap();
        fs::create_dir(root.join("示例 (2).assets")).unwrap();
        let saved = ws
            .fetch(
                json!({"save":true,"source":"示例.md","path":"示例.md"}),
                &tools.cancel,
            )
            .await
            .unwrap();
        let target = root.join("示例 (3).md");
        assert_eq!(saved["saved_path"], json!(target), "{saved}");
        assert_eq!(fs::read_to_string(root.join("示例.md")).unwrap(), body);
        assert_eq!(
            fs::read(root.join("示例 (3).assets/image-1.png")).unwrap(),
            png
        );
        let text = fs::read_to_string(&target).unwrap();
        assert_eq!(
            text.matches("示例%20%283%29.assets/image-1.png").count(),
            2,
            "{text}"
        );
        assert!(text.contains("![no](bad.png)"));
        assert!(matches!(rx.try_recv(),Ok(IndexRequest::Paths{paths,..}) if paths==[target]));
        ws.fetch(
            json!({"save":true,"source":"示例.md","path":"plain.md","include_images":false}),
            &tools.cancel,
        )
        .await
        .unwrap();
        let plain = fs::read_to_string(root.join("plain.md")).unwrap();
        assert!(!plain.contains("示例%201.png"));
        assert!(!root.join("plain.assets").exists());
        let saved = ws
            .fetch(
                json!({"save":true,"source":"示例 1.png","path":"other.assets/picture.png"}),
                &tools.cancel,
            )
            .await
            .unwrap();
        assert_eq!(
            fs::read(saved["saved_path"].as_str().unwrap()).unwrap(),
            png
        );
    }

    #[tokio::test]
    async fn reject_out_of_scope_sources_destinations_private_hosts_and_cancellation() {
        let (_temp, tools, root) = fixture();
        let (tx, _rx) = mpsc::channel();
        let scope = root.join("src");
        let ws = Workspace::new(
            tools.store,
            tx,
            vec![scope.to_string_lossy().into_owned()],
            None,
        );
        fs::write(scope.join("a.md"), "ok").unwrap();
        for source in [
            "../README.md",
            "file:///etc/hosts",
            "https://127.0.0.1/test",
            "http://[::1]/a",
            "ftp://example.org/file",
            "https://abc@example.org/a",
        ] {
            assert!(
                ws.fetch(json!({"save":true,"source":source}), &tools.cancel)
                    .await
                    .is_err(),
                "{source}"
            );
        }
        assert!(ws
            .fetch(
                json!({"save":true,"source":root.join("README.md")}),
                &tools.cancel
            )
            .await
            .is_err());
        for path in [root.join("out.md"), PathBuf::from("../out.md")] {
            assert!(ws
                .fetch(
                    json!({"save":true,"source":"a.md","path":path}),
                    &tools.cancel
                )
                .await
                .is_err());
        }
        assert!(!root.join("out.md").exists());
        tools.cancel.cancel();
        assert!(ws
            .fetch(
                json!({"save":true,"source":"a.md","path":"cancel.md"}),
                &tools.cancel
            )
            .await
            .is_err());
        assert!(!scope.join("cancel.md").exists());
    }

    #[tokio::test]
    async fn article_keeps_aside_examples_and_skips_page_chrome() {
        let (_temp, tools, root) = fixture();
        let (tx, _rx) = mpsc::channel();
        let ws = Workspace::new(tools.store, tx, tools.scope, None);
        fs::write(
            root.join("photo.png"),
            include_bytes!("../../assets/image-probe.png"),
        )
        .unwrap();
        fs::write(root.join("index.html"),r#"<title>Title</title><main><nav>Menu</nav><h1>Guide</h1><p>Before</p><aside><img data-src="photo.png" alt="Chart"></aside><p>After</p><script>bad()</script></main>"#).unwrap();
        ws.fetch(json!({"save":true,"source":"index.html"}), &tools.cancel)
            .await
            .unwrap();
        let text = fs::read_to_string(root.join("Guide.md")).unwrap();
        assert!(text.contains("# Guide") && !text.contains("bad()") && !text.contains("Menu"));
        let at = text.find("![Chart](Guide.assets/image-1.png)").unwrap();
        assert!(at > text.find("Before").unwrap() && at < text.find("After").unwrap());
    }

    #[tokio::test]
    async fn partial_download_reports_missing_images_without_reading_outside_scope() {
        let (_temp, tools, root) = fixture();
        let (tx, _rx) = mpsc::channel();
        let ws = Workspace::new(
            tools.store,
            tx,
            vec![root.join("src").to_string_lossy().into_owned()],
            None,
        );
        fs::write(
            root.join("outside.png"),
            include_bytes!("../../assets/image-probe.png"),
        )
        .unwrap();
        fs::write(
            root.join("src/source.md"),
            "Body\n\n![private](../outside.png)\n\n![missing](missing.png)",
        )
        .unwrap();
        let result = ws
            .fetch(
                json!({"save":true,"source":"source.md","path":"copy.md"}),
                &tools.cancel,
            )
            .await
            .unwrap();
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("2 张未下载"));
        assert!(!root.join("src/copy.assets").exists());
        assert!(!fs::read_to_string(root.join("src/copy.md"))
            .unwrap()
            .contains(".png"));
        assert!(fs::read_to_string(root.join("src/copy.md"))
            .unwrap()
            .contains("Body"));
    }
}
