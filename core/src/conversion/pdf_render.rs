//! Shared PDFium page rendering for vision parsing and local OCR.
use anyhow::{ensure, Context, Result};
use pdfium_render::prelude::*;
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

pub(super) fn library_path() -> Result<PathBuf> {
    let executable = std::env::current_exe()?;
    let directory = executable.parent().context("无法确定 PDFium 组件位置")?;
    Ok(directory
        .join("pdfium")
        .join(Pdfium::pdfium_platform_library_name()))
}

fn pdfium(path: &Path) -> Result<&'static Pdfium> {
    static LIBRARY: OnceLock<Pdfium> = OnceLock::new();
    static LOAD: Mutex<()> = Mutex::new(());
    let _load = LOAD.lock().unwrap();
    if let Some(library) = LIBRARY.get() {
        return Ok(library);
    }
    let bindings =
        Pdfium::bind_to_library(path).context("无法加载 PDFium 渲染组件，请检查安装包")?;
    Ok(LIBRARY.get_or_init(|| Pdfium::new(bindings)))
}

pub(super) fn load_document(path: &Path) -> Result<PdfDocument<'static>> {
    let library = library_path()?;
    pdfium(&library)?
        .load_pdf_from_file(path, None)
        .context("PDFium 无法打开 PDF")
}

pub(super) fn page_image(page: &PdfPage<'_>) -> Result<Vec<u8>> {
    let width = page.width().value;
    let height = page.height().value;
    ensure!(
        width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0,
        "PDF 页面尺寸无效"
    );
    let scale = (200.0 / 72.0_f32).min(2400.0 / width.max(height));
    let bitmap = page
        .render_with_config(
            &PdfRenderConfig::new()
                .set_target_size(
                    (width * scale).round().max(1.0) as i32,
                    (height * scale).round().max(1.0) as i32,
                )
                .set_format(PdfBitmapFormat::BGRA)
                .set_clear_color(PdfColor::WHITE),
        )
        .context("PDF 页面渲染失败")?;
    let mut image = Vec::new();
    let mut encoder = png::Encoder::new(&mut image, bitmap.width() as u32, bitmap.height() as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()?
        .write_image_data(&bitmap.as_rgba_bytes())?;
    Ok(image)
}

/// Render one 0-based PDF page as PNG.
pub(crate) fn render_page_png(path: &Path, index: usize) -> Result<(Vec<u8>, i32)> {
    let document = load_document(path)?;
    let index = i32::try_from(index).context("PDF 页码超出范围")?;
    let pages = document.pages().len();
    ensure!(index < pages, "PDF 页码超出范围");
    let page = document
        .pages()
        .get(index)
        .with_context(|| format!("无法读取 PDF 第 {} 页", index + 1))?;
    let png = page_image(&page).with_context(|| format!("无法渲染 PDF 第 {} 页", index + 1))?;
    Ok((png, pages))
}
