use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use rmcp::model::ContentBlock;
use std::path::Component;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageArgs {
    path: PathBuf,
    #[serde(default)]
    format: Format,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    #[default]
    File,
    Base64,
}

pub(super) fn tool() -> Tool {
    Tool::new("show-image", "Read a local image within an allowed folder, including images linked from Markdown. No image index is required. PNG, JPEG, GIF, WebP, BMP or SVG, up to 20 MiB.", json!({
        "type":"object", "required":["path"], "additionalProperties":false,
        "properties":{
            "path":{"type":"string","minLength":1,"description":"Absolute server path or a unique path relative to an allowed folder returned by folders. Resolve Markdown links against the document directory first. Do not include .. components."},
            "format":{"type":"string","enum":["file","base64"],"default":"file","description":"Return an MCP image block (file) or raw Base64 text (base64)."}
        }
    }).as_object().unwrap().clone())
}

fn image_path(store: &Store, access: &KeyScope, path: &Path) -> Result<PathBuf, ApiError> {
    let scopes = match access.validate(store)? {
        Some(paths) => paths,
        None => store.roots().map_err(ApiError::internal)?.into_iter().map(|root| root.path).collect(),
    };
    let canonical = if path.is_absolute() {
        store.authorize(path).map_err(|_| document_denied())?
    } else {
        let mut matches = BTreeSet::new();
        for scope in &scopes {
            let candidate = Path::new(scope).join(path);
            if candidate.is_file() {
                let actual = store.authorize(&candidate).map_err(|_| document_denied())?;
                access.check_document(store, &actual)?;
                matches.insert(actual);
            }
        }
        if matches.len() > 1 {
            return Err(ApiError::bad("多个授权目录中存在此图片，请使用完整路径"));
        }
        matches.pop_first().ok_or_else(document_denied)?
    };
    check_scoped_document(store, access, &scopes, &canonical)?;
    // Apply the library's exclusions even though the image needs no document record.
    let (indexed, root) = store.path_in_registered_root(canonical.clone()).map_err(|_| document_denied())?;
    let root = Path::new(&root);
    let excluded = store.settings().map_err(ApiError::internal)?.excluded;
    if crate::text::in_hidden_directory(root, &indexed, false)
        || indexed.strip_prefix(root).unwrap().components().any(|part| {
            excluded.iter().any(|name| part.as_os_str() == name.as_str())
        })
        || crate::ignore_rules::is_ignored(&mut crate::ignore_rules::matcher(root), &indexed, false)
            .map_err(|_| document_denied())?
    {
        return Err(document_denied());
    }
    Ok(canonical)
}

fn image_mime(path: &Path, bytes: &[u8]) -> Result<&'static str, ApiError> {
    use image::ImageFormat;
    use quick_xml::events::Event;
    let invalid = || ApiError::bad("图片格式无效或不支持");
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) {
        let mut reader = quick_xml::Reader::from_reader(bytes);
        reader.config_mut().trim_text(true);
        loop {
            match reader.read_event() {
                Ok(Event::Decl(_) | Event::Comment(_) | Event::DocType(_) | Event::PI(_)) => continue,
                Ok(Event::Start(tag) | Event::Empty(tag)) if tag.local_name().as_ref() == b"svg" => {
                    return Ok("image/svg+xml");
                }
                _ => return Err(invalid()),
            }
        }
    }
    let format = image::guess_format(bytes).map_err(|_| invalid())?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP | ImageFormat::Bmp)
        || ImageFormat::from_path(path).ok() != Some(format)
    {
        return Err(invalid());
    }
    Ok(format.to_mime_type())
}

pub(super) async fn call(
    store: Arc<Store>,
    access: KeyScope,
    args: Value,
    cancel: CancellationToken,
) -> Result<CallToolResult, ErrorData> {
    let input: ImageArgs = serde_json::from_value(args)
        .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;
    let result = tokio::task::spawn_blocking(move || {
        if input.path.as_os_str().is_empty() || input.path.components().any(|part| {
            matches!(part, Component::ParentDir)
                || (!input.path.is_absolute() && matches!(part, Component::Prefix(_) | Component::RootDir))
        }) {
            return Err(ApiError::bad("请使用完整图片路径或授权目录内的相对路径，不要包含 .."));
        }
        if cancel.is_cancelled() { return Err(ApiError::stopped()); }
        let path = image_path(&store, &access, &input.path)?;
        let bytes = sag_protocol::photo::read_file(&path).map_err(ApiError::bad)?;
        let mime = image_mime(&path, &bytes)?;
        let data = STANDARD.encode(bytes);
        if image_path(&store, &access, &input.path)? != path { return Err(document_denied()); }
        if cancel.is_cancelled() { return Err(ApiError::stopped()); }
        Ok(CallToolResult::success(vec![match input.format {
            Format::File => ContentBlock::image(data, mime),
            Format::Base64 => ContentBlock::text(data),
        }]))
    }).await.map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    Ok(match result {
        Ok(response) => response,
        Err(e) => CallToolResult::structured_error(json!({"code":e.code,"message":e.message})),
    })
}
