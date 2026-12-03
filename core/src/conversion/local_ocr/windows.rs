//! Windows.Media.Ocr implementation for the local OCR fallback.
use anyhow::{bail, Context, Result};
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
};
pub(crate) struct SystemRecognizer;

impl SystemRecognizer {
    pub(crate) fn new() -> Self {
        Self
    }
}

impl super::Recognizer for SystemRecognizer {
    fn recognize(&self, png: &[u8], checkpoint: &dyn Fn() -> Result<()>) -> Result<String> {
        let bitmap = software_bitmap(png)?;
        let engine = engine()?;
        checkpoint()?;
        let request = engine.RecognizeAsync(&bitmap).context("Windows OCR 启动失败")?;
        while request.Status()? == windows_future::AsyncStatus::Started {
            if let Err(error) = checkpoint() {
                let _ = request.Cancel();
                return Err(error);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        checkpoint()?;
        let result = request.GetResults().context("Windows OCR 执行失败")?;
        let lines = result.Lines().context("Windows OCR 结果读取失败")?;
        let mut text = String::new();
        for index in 0..lines.Size().context("Windows OCR 行数读取失败")? {
            let line = lines.GetAt(index).context("Windows OCR 行读取失败")?;
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&line.Text().context("Windows OCR 文本读取失败")?.to_string_lossy());
        }
        Ok(text)
    }

    fn name(&self) -> &'static str {
        "winrt"
    }

    fn language_identity(&self) -> String {
        let mut tags = Vec::new();
        if let Ok(languages) = OcrEngine::AvailableRecognizerLanguages() {
            if let Ok(size) = languages.Size() {
                for index in 0..size {
                    if let Ok(language) = languages.GetAt(index) {
                        if let Ok(tag) = language.LanguageTag() {
                            tags.push(tag.to_string_lossy());
                        }
                    }
                }
            }
        }
        tags.sort();
        tags.dedup();
        if tags.is_empty() {
            "unavailable".into()
        } else {
            tags.join(",")
        }
    }
}

fn engine() -> Result<OcrEngine> {
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        return Ok(engine);
    }
    for tag in ["zh-Hans", "zh-Hant", "en-US"] {
        let language = Language::CreateLanguage(&windows::core::HSTRING::from(tag))
            .with_context(|| format!("Windows OCR 语言不可用：{tag}"))?;
        if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) {
            return Ok(engine);
        }
    }
    bail!("Windows 系统 OCR 不可用，请在系统中安装 OCR 语言包")
}

fn software_bitmap(png: &[u8]) -> Result<SoftwareBitmap> {
    let decoder = png::Decoder::new(std::io::Cursor::new(png));
    let mut reader = decoder.read_info().context("PDF 页面图片解码失败")?;
    let mut buffer = vec![0; reader.output_buffer_size().context("PDF 页面图片缓冲区大小无效")?];
    let info = reader.next_frame(&mut buffer).context("PDF 页面图片读取失败")?;
    if info.bit_depth != png::BitDepth::Eight {
        bail!("PDF 页面图片位深不受支持");
    }
    let source = &buffer[..info.buffer_size()];
    let mut bgra = Vec::with_capacity(info.width as usize * info.height as usize * 4);
    match info.color_type {
        png::ColorType::Rgba => {
            for pixel in source.chunks_exact(4) {
                bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        png::ColorType::Rgb => {
            for pixel in source.chunks_exact(3) {
                bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
            }
        }
        png::ColorType::Grayscale => {
            for &value in source {
                bgra.extend_from_slice(&[value, value, value, 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for pixel in source.chunks_exact(2) {
                bgra.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
        }
        other => bail!("PDF 页面图片颜色类型不受支持：{other:?}"),
    }
    let width = i32::try_from(info.width).context("PDF 页面图片宽度超出范围")?;
    let height = i32::try_from(info.height).context("PDF 页面图片高度超出范围")?;
    SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &CryptographicBuffer::CreateFromByteArray(&bgra).context("PDF 页面图片缓冲区创建失败")?,
        BitmapPixelFormat::Bgra8,
        width,
        height,
        BitmapAlphaMode::Ignore,
    )
    .context("PDF 页面图片位图创建失败")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversion::local_ocr::Recognizer;

    #[test]
    #[ignore = "requires SAG_TEST_OCR_PNG and a Windows OCR language pack"]
    fn recognizes_synthetic_png() {
        let path = std::env::var("SAG_TEST_OCR_PNG").expect("SAG_TEST_OCR_PNG");
        let png = std::fs::read(path).expect("read OCR fixture");
        let text = SystemRecognizer::new().recognize(&png, &|| Ok(())).expect("Windows OCR");
        eprintln!("recognized: {text}");
        assert!(!text.trim().is_empty());
    }
}
