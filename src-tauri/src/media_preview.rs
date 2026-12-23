// Only open files explicitly requested by the desktop UI. The player receives
// a per-preview ID, never a filesystem URL or access to a whole directory.
use super::{error, rpc, AppState, CommandResult, Operation};
use std::{collections::HashMap, fs::File, io::{Read, Seek, SeekFrom}, path::Path, sync::{Arc, Mutex}};
use tauri::{http::{Request, Response}, State};

#[derive(Default)]
pub struct Previews(Mutex<HashMap<String, Media>>);

struct Media {
    file: File,
    len: u64,
    mime: &'static str,
}

#[tauri::command]
pub async fn open_media_preview(
    path: String, id: String, state: State<'_, Arc<AppState>>, previews: State<'_, Previews>,
) -> CommandResult<()> {
    let authorized = rpc(&state, Operation::AuthorizePath { path, reveal: false }).await?;
    let path = Path::new(authorized.as_str().unwrap());
    let mime = match path.extension().unwrap_or_default().to_ascii_lowercase().to_str() {
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("m4a") => "audio/mp4",
        Some("mp4") => "video/mp4",
        Some("mov") => "video/quicktime",
        _ => return Err("不支持此文件格式".into()),
    };
    if !path.is_file() { return Err("原文件不可用".into()); }
    let file = File::open(path).map_err(error)?;
    let len = file.metadata().map_err(error)?.len();
    previews.0.lock().unwrap().insert(id, Media { file, len, mime });
    Ok(())
}

#[tauri::command]
pub fn close_media_preview(id: String, previews: State<'_, Previews>) {
    previews.0.lock().unwrap().remove(&id);
}

fn range(value: &str, len: u64) -> Option<(u64, u64)> {
    let (start, end) = value.strip_prefix("bytes=")?.split_once('-')?;
    let last = len.checked_sub(1)?;
    let start = if start.is_empty() {
        len.saturating_sub(end.parse().ok()?)
    } else {
        start.parse().ok()?
    };
    let end = if end.is_empty() || value.starts_with("bytes=-") { last } else { end.parse::<u64>().ok()?.min(last) };
    (start <= end).then(|| (start, end.min(start.saturating_add(2 * 1024 * 1024 - 1))))
}

pub fn serve(previews: &Previews, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let mut files = previews.0.lock().unwrap();
    let Some(media) = files.get_mut(request.uri().path().trim_start_matches('/')) else {
        return Response::builder().status(404).body(vec![]).unwrap();
    };
    let len = media.len;
    let mut response = Response::builder().header("Content-Type", media.mime)
        .header("Accept-Ranges", "bytes").header("Cache-Control", "no-store");
    if request.method() == "HEAD" {
        return response.header("Content-Length", len).body(vec![]).unwrap();
    }
    let (start, size) = match request.headers().get("Range") {
        None if len <= 2 * 1024 * 1024 => (0, len),
        header => {
            let value = header.map_or("bytes=0-", |h| h.to_str().unwrap_or(""));
            let Some((start, end)) = range(value, len) else {
                return response.status(416).header("Content-Range", format!("bytes */{len}")).body(vec![]).unwrap();
            };
            response = response.status(206).header("Content-Range", format!("bytes {start}-{end}/{len}"));
            (start, end - start + 1)
        }
    };
    let mut bytes = vec![0; size as usize];
    if let Err(err) = media.file.seek(SeekFrom::Start(start)).and_then(|_| media.file.read_exact(&mut bytes)) {
        eprintln!("读取媒体预览失败：{err}");
        return Response::builder().status(500).body(vec![]).unwrap();
    }
    response.header("Content-Length", size).body(bytes).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn media_preview_reads_only_requested_ranges() {
        let previews = Previews::default();
        let mut file = tempfile::tempfile().unwrap();
        std::io::Write::write_all(&mut file, b"0123456789").unwrap();
        previews.0.lock().unwrap().insert("test".into(), Media { file, len: 10, mime: "audio/mpeg" });
        let read = |value| serve(&previews, Request::get("/test").header("Range", value).body(vec![]).unwrap());
        assert_eq!(read("bytes=2-5").body(), b"2345");
        assert_eq!(read("bytes=-3").body(), b"789");
        assert_eq!(read("bytes=8-").body(), b"89");
        assert_eq!(read("bytes=10-").status(), 416);
        assert_eq!(range("bytes=0-", 50_000_000), Some((0, 2097151)));
        previews.0.lock().unwrap().clear();
        assert_eq!(read("bytes=0-").status(), 404);
    }
}
