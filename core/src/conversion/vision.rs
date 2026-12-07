use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::GenericImageView;
use sag_protocol::{
    photo, runtime::RuntimeSettings,
    types::{DocumentParser, Settings},
    ConversionSegment,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

use super::pdf_render::{load_document, page_image};

const PDF_PROMPT: &str = include_str!("../../../protocol/src/pdf-recognition-prompt.txt");
const IMAGE_PROMPT: &str = include_str!("../../../protocol/src/image-recognition-prompt.txt");
const MAX_IMAGE_BYTES: usize = photo::MAX_BYTES;
/// Long edge sent to the model. Larger phone photos are downscaled to keep
/// requests bounded without losing readable detail.
const MAX_PHOTO_EDGE: u32 = 2400;
// Above this, photos are resized with a system tool before decoding.
const MAX_PHOTO_PIXELS: u64 = 80_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Pdf,
    Png,
    Jpeg,
    Gif,
    Webp,
    Bmp,
    Tiff,
    Heic,
}

impl Kind {
    fn mime(self) -> &'static str {
        match self {
            Kind::Pdf => "application/pdf",
            Kind::Png => "image/png",
            Kind::Jpeg => "image/jpeg",
            Kind::Gif => "image/gif",
            Kind::Webp => "image/webp",
            Kind::Bmp => "image/bmp",
            Kind::Tiff => "image/tiff",
            Kind::Heic => "image/heic",
        }
    }
    fn is_pdf(self) -> bool {
        self == Kind::Pdf
    }
    fn extension(self) -> &'static str {
        match self {
            Kind::Pdf => "pdf",
            Kind::Png => "png",
            Kind::Jpeg => "jpg",
            Kind::Gif => "gif",
            Kind::Webp => "webp",
            Kind::Bmp => "bmp",
            Kind::Tiff => "tiff",
            Kind::Heic => "heic",
        }
    }
}

fn format(source: &Path) -> Option<Kind> {
    Some(match source.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "pdf" => Kind::Pdf,
        "jpg" | "jpeg" => Kind::Jpeg,
        "png" => Kind::Png,
        "gif" => Kind::Gif,
        "webp" => Kind::Webp,
        "bmp" => Kind::Bmp,
        "tif" | "tiff" => Kind::Tiff,
        "heic" | "heif" => Kind::Heic,
        _ => return None,
    })
}

pub(crate) fn vision_only(source: &Path) -> bool {
    format(source) == Some(Kind::Heic)
}

pub(crate) fn selected(source: &Path, settings: &Settings) -> bool {
    let Some(kind) = format(source) else { return false };
    if kind.is_pdf() {
        settings.document_parser == Some(DocumentParser::Vision)
    } else {
        settings.photo_vision || settings.document_parser == Some(DocumentParser::Vision)
    }
}

fn recognition_prompt(pdf: bool, settings: &Settings) -> (&str, &'static str) {
    let (custom, default) = if pdf {
        (&settings.document_parser_pdf_prompt, PDF_PROMPT)
    } else {
        (&settings.document_parser_image_prompt, IMAGE_PROMPT)
    };
    let default = default.trim_end();
    match custom.trim() {
        "" => (default, default),
        prompt => (prompt, default),
    }
}

pub(super) fn identity(source: &Path, settings: &Settings) -> String {
    let mut hash = Sha256::new();
    hash.update(settings.answer.url.trim());
    hash.update([0]);
    hash.update(&settings.document_parser_model);
    let pdf = format(source).is_some_and(Kind::is_pdf);
    let (prompt, default) = recognition_prompt(pdf, settings);
    if prompt != default {
        hash.update(b"\0prompt\0");
        hash.update(prompt);
    }
    // v2 adds photo transcoding, extra raster formats and the richer photo prompt.
    let version = if pdf { 1 } else { 2 };
    format!("vision-v{version}:{:x}", hash.finalize())
}

fn sniff_kind(bytes: &[u8]) -> Option<Kind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Kind::Png)
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some(Kind::Jpeg)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(Kind::Gif)
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(Kind::Webp)
    } else if bytes.starts_with(b"BM") {
        Some(Kind::Bmp)
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        Some(Kind::Tiff)
    } else if bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && ["heic", "heix", "hevc", "hevx", "mif1", "msf1", "heim", "heis"]
            .iter()
            .any(|brand| &bytes[8..12] == brand.as_bytes())
    {
        Some(Kind::Heic)
    } else {
        None
    }
}

fn photo_dimensions(raw: &[u8]) -> Result<(u32, u32)> {
    let reader = image::ImageReader::new(std::io::Cursor::new(raw))
        .with_guessed_format()
        .context("无法读取图片格式")?;
    let (width, height) = reader.into_dimensions().context("无法读取图片尺寸")?;
    ensure!(width > 0 && height > 0, "图片尺寸无效");
    Ok((width, height))
}

fn decode_photo(raw: &[u8], kind: Kind) -> Result<image::DynamicImage> {
    let format = match kind {
        Kind::Png => image::ImageFormat::Png,
        Kind::Jpeg => image::ImageFormat::Jpeg,
        Kind::Gif => image::ImageFormat::Gif,
        Kind::Webp => image::ImageFormat::WebP,
        Kind::Bmp => image::ImageFormat::Bmp,
        Kind::Tiff => image::ImageFormat::Tiff,
        Kind::Heic | Kind::Pdf => anyhow::bail!("不支持的图片转换格式"),
    };
    image::load_from_memory_with_format(raw, format).context("无法解码图片")
}

fn encode_photo(image: &image::DynamicImage, kind: Kind) -> Result<(Vec<u8>, &'static str)> {
    let mut output = std::io::Cursor::new(Vec::new());
    if matches!(kind, Kind::Png | Kind::Gif | Kind::Bmp | Kind::Tiff) {
        image
            .write_to(&mut output, image::ImageFormat::Png)
            .context("无法编码图片")?;
        Ok((output.into_inner(), "image/png"))
    } else {
        // JPEG has no alpha channel; phone photos do not need one after decoding.
        let rgb = image.to_rgb8();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut output, 88);
        encoder.encode_image(&rgb).context("无法编码图片")?;
        Ok((output.into_inner(), "image/jpeg"))
    }
}

fn platform_convert_heic(raw: &[u8], runtime: &RuntimeSettings, cancel: &dyn Fn() -> bool) -> Result<Vec<u8>> {
    use crate::{docling_budget, process_supervisor::{self, FailureKind, Limits}};
    let deadline = Instant::now().checked_add(Duration::from_secs(runtime.anydoc_timeout_secs))
        .context("转换超时设置无效")?;
    let permit = docling_budget::acquire_bytes_with_runtime(docling_budget::IMAGE_WORKER_BYTES, runtime, cancel, deadline)?;
    let directory = tempfile::tempdir().context("无法创建临时目录")?;
    let input = directory.path().join("photo.heic");
    let output = directory.path().join("photo.jpg");
    fs::write(&input, raw).context("无法写入临时照片")?;
    let mut commands: Vec<(&str, Vec<std::ffi::OsString>)> = Vec::new();
    #[cfg(target_os = "macos")]
    commands.push((
        "sips",
        ["-s", "format", "jpeg", "-Z", "2400"]
            .into_iter()
            .map(std::ffi::OsString::from)
            .chain([input.clone().into_os_string(), "--out".into(), output.clone().into_os_string()])
            .collect(),
    ));
    commands.push((
        "magick",
        [
            input.as_os_str().to_owned(),
            "-auto-orient".into(),
            "-resize".into(),
            "2400x2400>".into(),
            "-quality".into(),
            "88".into(),
            output.as_os_str().to_owned(),
        ]
        .into_iter()
        .collect(),
    ));
    #[cfg(not(windows))]
    commands.push((
        "convert",
        [
            input.as_os_str().to_owned(),
            "-auto-orient".into(),
            "-resize".into(),
            "2400x2400>".into(),
            "-quality".into(),
            "88".into(),
            output.as_os_str().to_owned(),
        ]
        .into_iter()
        .collect(),
    ));
    commands.push((
        "heif-convert",
        ["-q", "88", input.to_str().unwrap_or_default(), output.to_str().unwrap_or_default()]
            .into_iter()
            .map(std::ffi::OsString::from)
            .collect(),
    ));
    // ffmpeg demuxes HEIC through the MOV family and decodes HEVC on many builds.
    commands.push((
        "ffmpeg",
        [
            "-y".into(),
            "-i".into(),
            input.as_os_str().to_owned(),
            "-frames:v".into(),
            "1".into(),
            "-vf".into(),
            "scale=2400:2400:force_original_aspect_ratio=decrease".into(),
            "-q:v".into(),
            "2".into(),
            output.as_os_str().to_owned(),
        ]
        .into_iter()
        .collect(),
    ));
    for (program, args) in commands {
        let limits = Limits { timeout: deadline.saturating_duration_since(Instant::now()), memory_bytes: Some(permit.bytes) };
        let mut command = std::process::Command::new(program);
        command.args(args);
        match process_supervisor::run(&mut command, limits, cancel, |_| {}) {
            Ok(()) if output.is_file() => {
                return crate::docling_component::read_control(&output, MAX_IMAGE_BYTES as u64, "HEIC 转换结果");
            }
            Err(error) if !matches!(error.kind, FailureKind::Spawn | FailureKind::Exit | FailureKind::Compatibility) => {
                return Err(error).context("HEIC 转换失败");
            }
            _ => {
                // A failed codec may have left partial output for the next codec.
                if output.exists() { fs::remove_file(&output)?; }
            }
        }
    }
    anyhow::bail!(
        "HEIC/HEIF 照片需要系统图像转换工具：macOS 使用 sips；其他平台请安装 ImageMagick（magick）或 heif-convert"
    )
}

fn platform_resize_photo(
    raw: &[u8],
    kind: Kind,
    _runtime: &RuntimeSettings,
    cancel: &dyn Fn() -> bool,
) -> Result<Vec<u8>> {
    ensure!(!cancel(), "已停止转换，未发布输出");
    let directory = tempfile::tempdir().context("无法创建临时目录")?;
    let input = directory.path().join(format!("photo.{}", kind.extension()));
    let output = directory.path().join("photo.jpg");
    fs::write(&input, raw).context("无法写入临时照片")?;
    let mut commands: Vec<(&str, Vec<std::ffi::OsString>)> = Vec::new();
    #[cfg(target_os = "macos")]
    commands.push((
        "sips",
        ["-s", "format", "jpeg", "-Z", "2400"]
            .into_iter()
            .map(std::ffi::OsString::from)
            .chain([input.clone().into_os_string(), "--out".into(), output.clone().into_os_string()])
            .collect(),
    ));
    for program in ["magick", "convert"] {
        commands.push((
            program,
            [
                input.as_os_str().to_owned(),
                "-auto-orient".into(),
                "-resize".into(),
                "2400x2400>".into(),
                "-quality".into(),
                "88".into(),
                output.as_os_str().to_owned(),
            ]
            .into_iter()
            .collect(),
        ));
    }
    commands.push((
        "ffmpeg",
        [
            "-y".into(),
            "-i".into(),
            input.as_os_str().to_owned(),
            "-frames:v".into(),
            "1".into(),
            "-vf".into(),
            "scale=2400:2400:force_original_aspect_ratio=decrease".into(),
            "-q:v".into(),
            "2".into(),
            output.as_os_str().to_owned(),
        ]
        .into_iter()
        .collect(),
    ));
    for (program, args) in commands {
        ensure!(!cancel(), "已停止转换，未发布输出");
        match std::process::Command::new(program).args(args).status() {
            Ok(status) if status.success() && output.is_file() => {
                ensure!(!cancel(), "已停止转换，未发布输出");
                return fs::read(&output).context("无法读取缩小后的照片")
            }
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error).context("无法启动图片缩小工具"),
        }
    }
    anyhow::bail!(
        "图片像素过大，需要先缩小：macOS 使用 sips；其他平台请安装 ImageMagick（magick）或 ffmpeg"
    )
}

fn prepare_photo(raw: &[u8], kind: Kind, runtime: &RuntimeSettings, cancel: &dyn Fn() -> bool) -> Result<(Vec<u8>, &'static str)> {
    prepare_photo_inner(raw, kind, runtime, cancel, false)
}

fn prepare_photo_inner(
    raw: &[u8],
    _kind: Kind,
    runtime: &RuntimeSettings,
    cancel: &dyn Fn() -> bool,
    already_resized: bool,
) -> Result<(Vec<u8>, &'static str)> {
    ensure!(
        raw.len() <= MAX_IMAGE_BYTES,
        "模型解析图片不得超过 20 MiB"
    );
    ensure!(!cancel(), "已停止转换，未发布输出");
    // The extension is only a hint: cameras, chat apps and desktop tools often
    // keep a .jpg name for PNG or HEIC content. Trust the bytes.
    let actual = sniff_kind(raw).context(
        "无法识别图片格式；文件内容不是 JPG、PNG、WebP、GIF、BMP、TIFF 或 HEIC",
    )?;
    if actual == Kind::Heic {
        let converted = platform_convert_heic(raw, runtime, cancel)?;
        let converted_kind = sniff_kind(&converted)
            .context("HEIC 转换结果不是受支持的图片格式")?;
        return prepare_photo_inner(&converted, converted_kind, runtime, cancel, already_resized);
    }
    let (width, height) = photo_dimensions(raw)?;
    if width as u64 * height as u64 > MAX_PHOTO_PIXELS {
        ensure!(
            !already_resized,
            "图片缩小后像素仍超过 {MAX_PHOTO_PIXELS} 上限"
        );
        let reduced = platform_resize_photo(raw, actual, runtime, cancel)?;
        ensure!(
            reduced.len() <= MAX_IMAGE_BYTES,
            "图片缩小后仍超过 20 MiB，请先手动压缩"
        );
        return prepare_photo_inner(&reduced, Kind::Jpeg, runtime, cancel, true);
    }
    if matches!(actual, Kind::Png | Kind::Jpeg) && width.max(height) <= MAX_PHOTO_EDGE {
        return Ok((raw.to_vec(), actual.mime()));
    }
    let image = decode_photo(raw, actual)?;
    ensure!(!cancel(), "已停止转换，未发布输出");
    let image = if width.max(height) > MAX_PHOTO_EDGE {
        image.resize(
            MAX_PHOTO_EDGE,
            MAX_PHOTO_EDGE,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        image
    };
    let (bytes, mime) = encode_photo(&image, actual)?;
    ensure!(
        bytes.len() <= MAX_IMAGE_BYTES,
        "图片压缩后仍超过 20 MiB，请先缩小照片"
    );
    Ok((bytes, mime))
}

pub(crate) fn normalize_photo_bytes(
    raw: &[u8],
    extension: &str,
    runtime: &RuntimeSettings,
    cancel: &dyn Fn() -> bool,
) -> Result<(Vec<u8>, &'static str, u32, u32)> {
    let kind = match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => Kind::Jpeg,
        "png" => Kind::Png,
        "gif" => Kind::Gif,
        "webp" => Kind::Webp,
        "bmp" => Kind::Bmp,
        "tif" | "tiff" => Kind::Tiff,
        "heic" | "heif" => Kind::Heic,
        _ => anyhow::bail!("不支持此图片格式"),
    };
    let (bytes, mime) = prepare_photo(raw, kind, runtime, cancel)?;
    let (width, height) = photo_dimensions(&bytes)?;
    Ok((bytes, mime, width, height))
}

/// Normalize one chat attachment to a bounded data URL payload. Chat photos are
/// always shrunk so a few turns cannot exhaust the model context or SQLite.
pub(crate) fn chat_photo(raw: &[u8], extension: &str, runtime: &RuntimeSettings, cancel: &dyn Fn() -> bool) -> Result<(Vec<u8>, String, u32, u32)> {
    let (bytes, _mime, _, _) = normalize_photo_bytes(raw, extension, runtime, cancel)?;
    let kind = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Kind::Png
    } else {
        Kind::Jpeg
    };
    let image = decode_photo(&bytes, kind)?;
    let (width, height) = image.dimensions();
    let image = if width.max(height) > 1600 {
        image.resize(
            1600,
            1600,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        image
    };
    let (width, height) = image.dimensions();
    let (bytes, mime) = encode_photo(&image, kind)?;
    ensure!(
        bytes.len() <= 8 * 1024 * 1024,
        "照片附件压缩后仍超过 8 MiB"
    );
    Ok((bytes, mime.to_owned(), width, height))
}

pub(super) fn convert(
    source: &Path,
    output: &Path,
    data: &Path,
    settings: &Settings,
    cancelled: &impl Fn() -> bool,
    mut progress: impl FnMut(ConversionSegment),
) -> Result<()> {
    let mut config = settings.answer.clone();
    config.model = settings.document_parser_model.clone();
    config.reasoning_effort = None;
    ensure!(
        settings.answer.models.contains(&config.model),
        "解析模型必须从可选问答模型中选择"
    );
    let key = crate::models::secret(data, "answer")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let client = crate::model_http::ModelHttp::default().client(&settings.model_proxy)?;
    let cancel = CancellationToken::new();
    let recognize = |bytes: &[u8], mime: &str, prompt: &str| -> Result<String> {
        ensure!(!cancelled(), "已停止转换，未发布输出");
        ensure!(
            bytes.len() <= MAX_IMAGE_BYTES,
            "模型解析图片不得超过 20 MiB"
        );
        let url = format!("data:{mime};base64,{}", STANDARD.encode(bytes));
        let text = runtime.block_on(async {
            let check = async {
                let mut interval = tokio::time::interval(Duration::from_millis(100));
                loop {
                    interval.tick().await;
                    if cancelled() {
                        cancel.cancel();
                        return;
                    }
                }
            };
            tokio::select! {
                result = crate::models::recognize_image(&client, &config, &key, &url, prompt,
                    settings.timeout_secs, &settings.runtime, &cancel) => result,
                _ = check => anyhow::bail!("已停止转换，未发布输出"),
            }
        })?;
        let text = text.trim();
        Ok(if text == "[NO_READABLE_TEXT]" {
            String::new()
        } else {
            text.to_owned()
        })
    };
    let kind = format(source).context("不支持此多模态解析格式")?;
    let (prompt, _) = recognition_prompt(kind.is_pdf(), settings);
    let limit = settings.runtime.conversion_output_mib as usize * 1024 * 1024;
    let mut markdown = String::new();
    if kind.is_pdf() {
        let document = load_document(source)?;
        let total = document.pages().len();
        ensure!(
            total > 0 && total as usize <= settings.runtime.max_document_pages,
            "PDF 页数为空或超过配置上限"
        );
        for index in 0..total {
            ensure!(!cancelled(), "已停止转换，未发布输出");
            let number = index as u32 + 1;
            progress(ConversionSegment {
                current: number as usize,
                total: total as usize,
                start_page: number,
                end_page: number,
            });
            let page = document
                .pages()
                .get(index)
                .with_context(|| format!("无法读取 PDF 第 {number} 页"))?;
            let image =
                page_image(&page).with_context(|| format!("无法渲染 PDF 第 {number} 页"))?;
            let text = recognize(&image, "image/png", prompt)
                .with_context(|| format!("PDF 第 {number} 页识别失败"))?;
            if !text.is_empty() {
                use std::fmt::Write;
                write!(
                    &mut markdown,
                    "\n\n<!-- source-pages:{number}-{number} -->\n\n{text}\n"
                )?;
            }
            ensure!(markdown.len() <= limit, "转换结果超过配置的大小限制");
        }
    } else {
        let image = photo::read_file(source)?;
        let (image, mime) = prepare_photo(&image, kind, &settings.runtime, cancelled)?;
        markdown = recognize(&image, mime, prompt)?;
    }
    ensure!(!markdown.trim().is_empty(), "模型未识别出可索引的内容");
    ensure!(markdown.len() <= limit, "转换结果超过配置的大小限制");
    fs::write(output, markdown.trim_start())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_cache_upgrade_keeps_published_pdf_stamps() {
        let mut settings = Settings::default();
        settings.document_parser = Some(DocumentParser::Vision);
        settings.answer.url = "https://vision.example/v1 ".into();
        settings.document_parser_model = "demo".into();
        // These stamps were produced by the published PDF parser. Opening or
        // rescanning a library must not trigger new paid PDF recognition calls.
        let stamp = |path: &str, settings: &Settings| crate::conversion::identity(Path::new(path), settings);
        assert_eq!(stamp("old.PDF", &settings), "vision-v1:67bfae19f8eb669e02101b36456fbd6035d7988d20402f3a0699ec29b9e2c94c");
        settings.document_parser_pdf_prompt = " Read diagrams. ".into();
        assert_eq!(stamp("old.PDF", &settings), "vision-v1:58d9c450585a513a555df976b2f7811ff6e3e88aebb8a81093c4d0ebcd7c3e2d");
        assert_eq!(stamp("photo.jpg", &settings), "vision-v2:67bfae19f8eb669e02101b36456fbd6035d7988d20402f3a0699ec29b9e2c94c");
    }

    #[test]
    fn photo_vision_routes_photos_without_moving_pdfs() {
        let mut settings = Settings::default();
        settings.document_parser = Some(DocumentParser::Docling);
        settings.photo_vision = true;
        for name in ["a.png", "a.jpg", "a.webp", "a.gif", "a.bmp", "a.tif", "a.heic"] {
            assert!(selected(Path::new(name), &settings), "{name} should use vision");
        }
        assert!(!selected(Path::new("a.pdf"), &settings));
        settings.photo_vision = false;
        assert!(!selected(Path::new("a.png"), &settings));
        settings.document_parser = Some(DocumentParser::Vision);
        assert!(selected(Path::new("a.pdf"), &settings));
        assert!(selected(Path::new("a.png"), &settings));
    }

    #[test]
    fn small_pngs_pass_through_and_other_formats_are_transcoded() {
        let png = include_bytes!("../../assets/image-probe.png");
        let (bytes, mime) = prepare_photo(png, Kind::Png, &RuntimeSettings::default(), &|| false).unwrap();
        assert_eq!(mime, "image/png");
        assert_eq!(bytes, png);

        let mut bitmap = image::RgbImage::new(16, 16);
        for (x, y, pixel) in bitmap.enumerate_pixels_mut() {
            *pixel = image::Rgb([x as u8, y as u8, 0]);
        }
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(bitmap)
            .write_to(&mut encoded, image::ImageFormat::Bmp)
            .unwrap();
        let (bytes, mime) = prepare_photo(&encoded.into_inner(), Kind::Bmp, &RuntimeSettings::default(), &|| false).unwrap();
        assert_eq!(mime, "image/png");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        // Cameras and chat apps often keep a .jpg name for PNG content.
        let (bytes, mime) = prepare_photo(png, Kind::Jpeg, &RuntimeSettings::default(), &|| false).unwrap();
        assert_eq!(mime, "image/png");
        assert_eq!(bytes, png);
    }

    #[test]
    fn cancelled_heic_conversion_stops_before_spawning_a_codec() {
        let error = platform_convert_heic(&[], &RuntimeSettings::default(), &|| true).unwrap_err();
        assert_eq!(error.downcast_ref::<crate::process_supervisor::Failure>().unwrap().kind,
            crate::process_supervisor::FailureKind::Cancelled);
    }

    #[test]
    fn chat_photos_are_bounded_before_reaching_the_model() {
        let mut bitmap = image::RgbImage::new(2000, 1000);
        for (x, y, pixel) in bitmap.enumerate_pixels_mut() {
            *pixel = image::Rgb([(x % 255) as u8, (y % 255) as u8, 120]);
        }
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(bitmap)
            .write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        let (bytes, mime, width, height) =
            chat_photo(&encoded.into_inner(), "png", &RuntimeSettings::default(), &|| false).unwrap();
        assert_eq!(mime, "image/png");
        assert_eq!(width.max(height), 1600);
        assert!(bytes.len() < 8 * 1024 * 1024);
    }
}
