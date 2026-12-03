//! Shared input limits for desktop and service photo attachments.
use anyhow::{ensure, Result};
use std::{fs::{self, File, OpenOptions}, io::{ErrorKind, Read, Seek, Write}, path::Path};

pub const MAX_BYTES: usize = 20 * 1024 * 1024;
const MAX_PIXELS: u64 = 80_000_000;

pub const ATTACHMENT_DIRECTORY: &str = "chat-images";

fn attachment_lock(data: &Path) -> Result<File> {
    Ok(OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .open(data.join("chat-images.lock"))?)
}

/// The desktop process and service can both save photos into this directory.
pub fn attachment_guard(data: &Path) -> Result<File> {
    let guard = attachment_lock(data)?;
    guard.lock_shared()?;
    Ok(guard)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AttachmentGeneration(u64);

impl AttachmentGeneration {
    fn read(mut guard: &File) -> Result<Self> {
        // Older versions create an empty lock file.
        if guard.metadata()?.len() == 0 { return Ok(Self(0)); }
        let mut bytes = [0; 8];
        guard.read_exact(&mut bytes)?;
        Ok(Self(u64::from_le_bytes(bytes)))
    }

    pub fn capture(data: &Path) -> Result<Self> {
        Self::read(&attachment_guard(data)?)
    }

    pub fn write_guard(self, data: &Path) -> Result<File> {
        let guard = attachment_guard(data)?;
        ensure!(Self::read(&guard)? == self, "照片附件不存在，请重新选择");
        Ok(guard)
    }
}

pub fn clear_attachments(data: &Path) -> Result<()> {
    let mut guard = attachment_lock(data)?;
    guard.lock()?;
    let generation = AttachmentGeneration::read(&guard)?.0.checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("聊天照片清理代次溢出"))?;
    guard.rewind()?;
    guard.write_all(&generation.to_le_bytes())?;
    guard.sync_data()?;
    match fs::remove_dir_all(data.join(ATTACHMENT_DIRECTORY)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub fn check_dimensions(width: u32, height: u32) -> Result<()> {
    ensure!(width > 0 && height > 0, "图片尺寸无效");
    ensure!(u64::from(width) * u64::from(height) <= MAX_PIXELS, "图片像素超过 {MAX_PIXELS} 上限");
    Ok(())
}

pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    ensure!(fs::metadata(path)?.is_file(), "照片附件不存在，请重新选择");
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    ensure!(metadata.is_file(), "照片附件不存在，请重新选择");
    read_bounded(file, metadata.len(), MAX_BYTES)
}

fn read_bounded(reader: impl Read, known_bytes: u64, limit: usize) -> Result<Vec<u8>> {
    ensure!(known_bytes <= limit as u64, "照片不得超过 20 MiB");
    let mut bytes = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "照片不得超过 20 MiB");
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn photo_reader_checks_size_before_and_during_read() {
        let data = b"photo";
        assert_eq!(super::read_bounded(&data[..], 5, 5).unwrap(), data);
        assert!(super::read_bounded(&data[..], 5, 4).is_err());
        assert!(super::read_bounded(&data[..], 3, 4).is_err());
    }

    #[test]
    fn photo_pixel_budget() {
        assert!(super::check_dimensions(4032, 3024).is_ok());
        assert!(super::check_dimensions(10_000, 8_000).is_ok());
        assert!(super::check_dimensions(10_000, 8_001).is_err());
        assert!(super::check_dimensions(0, 2).is_err());
    }
}
