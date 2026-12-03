//! Shared input limits for desktop and service photo attachments.
use anyhow::{ensure, Result};
use std::{fs::{self, File, OpenOptions}, io::{ErrorKind, Read}, path::Path};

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

pub fn clear_attachments(data: &Path) -> Result<()> {
    let guard = attachment_lock(data)?;
    guard.lock()?;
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
