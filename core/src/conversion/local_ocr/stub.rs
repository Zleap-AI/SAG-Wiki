//! Non-Windows builds keep the existing Docling path unchanged.
use anyhow::Result;

pub(crate) struct SystemRecognizer;

impl super::Recognizer for SystemRecognizer {
    fn recognize(&self, _png: &[u8], _checkpoint: &dyn Fn() -> Result<()>) -> Result<String> {
        anyhow::bail!("当前平台不支持 Windows 系统 OCR")
    }

    fn name(&self) -> &'static str {
        "unsupported"
    }
}
