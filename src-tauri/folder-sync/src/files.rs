use super::*;
use std::io::{Cursor, Read, Write};
use unicode_normalization::UnicodeNormalization;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub path: String,
    pub reason: String,
}
#[derive(Clone, Debug)]
pub(super) struct Local {
    pub identity: String,
    pub path: String,
    pub dir: bool,
    pub hash: String,
    pub modified: i64,
    pub size: u64,
}
pub(super) struct Scan {
    pub items: Vec<Local>,
    pub skipped: Vec<Issue>,
    pub references: BTreeMap<String, Vec<String>>,
}
pub(super) fn component(name: &str) -> Result<()> {
    ensure!(
        !name.contains('/')
            && !name.starts_with('.')
            && !name.starts_with("~$")
            && name.len() <= 255,
        "invalid_path"
    );
    sag_client::share::safe_path(name).map_err(|_| anyhow!("invalid_path"))
}
pub(super) fn folded(value: &str) -> String {
    value.nfc().collect::<String>().to_lowercase()
}
fn format(path: &str) -> Result<Option<image::ImageFormat>> {
    use image::ImageFormat::*;
    Ok(
        match Path::new(path)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "md" | "markdown" => None,
            "png" => Some(Png),
            "jpg" | "jpeg" => Some(Jpeg),
            "gif" => Some(Gif),
            "webp" => Some(WebP),
            _ => bail!("unsupported_file"),
        },
    )
}
pub(super) fn rank(path: &str, dir: bool) -> (u8, usize) {
    (
        if dir {
            0
        } else if matches!(format(path), Ok(None)) {
            2
        } else {
            1
        },
        path.matches('/').count(),
    )
}
pub(super) fn validate(path: &str, bytes: &[u8]) -> Result<()> {
    if let Some(fmt) = format(path)? {
        ensure!(bytes.len() <= 20_000_000, "image_limit");
        ensure!(
            image::guess_format(bytes).ok() == Some(fmt),
            "invalid_image"
        );
        let mut reader = image::ImageReader::with_format(Cursor::new(bytes), fmt);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        limits.max_alloc = Some(192_000_000);
        reader.limits(limits);
        reader.decode().map_err(|_| anyhow!("invalid_image"))?;
    } else {
        ensure!(bytes.len() <= 5_000_000, "markdown_limit");
        ensure!(
            std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0),
            "invalid_markdown"
        );
    }
    Ok(())
}
pub(super) fn plain(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    !meta.is_symlink() && (meta.is_dir() || meta.is_file())
}
pub(super) fn checked(root: &Path, relative: &str) -> Result<PathBuf> {
    ensure!(
        !relative.is_empty() && relative.len() <= 4096,
        "invalid_path"
    );
    let mut target = root.to_owned();
    for part in relative.split('/') {
        component(part)?;
        target.push(part);
        match target.symlink_metadata() {
            Ok(m) => ensure!(plain(&m), "invalid_path"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    ensure!(
        target
            .parent()
            .ok_or_else(|| anyhow!("invalid_path"))?
            .canonicalize()?
            .starts_with(root),
        "invalid_path"
    );
    Ok(target)
}
fn file_limit(rel: &str, meta: &fs::Metadata) -> Result<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(meta.nlink() == 1, "excluded");
    }
    let img = format(rel)?.is_some();
    let limit = if img { 20_000_000 } else { 5_000_000 };
    if meta.len() > limit {
        bail!(if img { "image_limit" } else { "markdown_limit" })
    }
    Ok(limit)
}
pub(super) fn read(root: &Path, rel: &str) -> Result<Vec<u8>> {
    let target = checked(root, rel)?;
    #[cfg(unix)]
    let file = {
        use rustix::fs::{open, openat, Mode, OFlags};
        let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let mut dir = open(root, flags | OFlags::DIRECTORY, Mode::empty())?;
        for name in target.parent().unwrap().strip_prefix(root)?.iter() {
            dir = openat(&dir, name, flags | OFlags::DIRECTORY, Mode::empty())?;
        }
        fs::File::from(openat(
            &dir,
            target.file_name().unwrap(),
            flags,
            Mode::empty(),
        )?)
    };
    #[cfg(windows)]
    let file = {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&target)?;
        let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
        // The handle remains open and success initializes every field.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        ensure!(
            unsafe { info.assume_init() }.nNumberOfLinks == 1
                && plain(&file.metadata()?)
                && target.canonicalize()?.starts_with(root),
            "excluded"
        );
        file
    };
    let before = file.metadata()?;
    ensure!(before.is_file(), "invalid_path");
    let limit = file_limit(rel, &before)?;
    let mut bytes = Vec::new();
    (&file).take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(
        before.len() == bytes.len() as u64 && file.metadata()?.modified()? == before.modified()?,
        "local_changed"
    );
    validate(rel, &bytes)?;
    Ok(bytes)
}
struct Inventory {
    entries: Vec<(String, fs::Metadata)>,
    skipped: Vec<Issue>,
}
fn inventory(root: &Path, cancelled: &dyn Fn() -> bool) -> Result<Inventory> {
    ensure!(
        root.symlink_metadata()?.is_dir() && root.canonicalize()? == root,
        "folder_unavailable"
    );
    let mut entries = Vec::new();
    let mut skipped = Vec::new();
    let mut dirs = vec![String::new()];
    while let Some(parent) = dirs.pop() {
        ensure!(!cancelled(), "inspection_cancelled");
        let dir = if parent.is_empty() {
            root.to_owned()
        } else {
            checked(root, &parent)?
        };
        for item in fs::read_dir(dir)? {
            ensure!(!cancelled(), "inspection_cancelled");
            let item = item?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| anyhow!("invalid_path"))?;
            let path = if parent.is_empty() {
                name.clone()
            } else {
                format!("{parent}/{name}")
            };
            let meta = item.metadata()?;
            if component(&name).is_err() || !plain(&meta) {
                skipped.push(Issue {
                    path,
                    reason: "excluded".into(),
                });
                continue;
            }
            if meta.is_dir() {
                ensure!(path.matches('/').count() < 128, "invalid_path");
                dirs.push(path.clone());
            } else if let Err(err) = file_limit(&path, &meta) {
                skipped.push(Issue {
                    path,
                    reason: err.to_string(),
                });
                continue;
            }
            entries.push((path, meta));
        }
    }
    Ok(Inventory { entries, skipped })
}
pub(super) fn scan(root: &Path) -> Result<Scan> {
    read_inventory(root, inventory(root, &|| false)?, &|| false)
}
fn read_inventory(root: &Path, inventory: Inventory, cancelled: &dyn Fn() -> bool) -> Result<Scan> {
    let mut result = Scan {
        items: Vec::new(),
        skipped: inventory.skipped,
        references: BTreeMap::new(),
    };
    for (path, meta) in inventory.entries {
        ensure!(!cancelled(), "inspection_cancelled");
        let (hash, size) = if meta.is_dir() {
            (String::new(), 0)
        } else {
            match read(root, &path) {
                Ok(data) => {
                    if matches!(format(&path), Ok(None)) {
                        let body = std::str::from_utf8(&data)?;
                        for raw in sag_client::share::references(body) {
                            if let Some(img) =
                                sag_client::share::image_candidate(&root.join(&path), root, &raw)?
                            {
                                let name =
                                    img.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
                                let docs = result.references.entry(name).or_default();
                                if !docs.contains(&path) {
                                    docs.push(path.clone())
                                }
                            }
                        }
                    }
                    (digest(&data), data.len() as u64)
                }
                Err(e) => {
                    result.skipped.push(Issue {
                        path,
                        reason: e.to_string(),
                    });
                    continue;
                }
            }
        };
        result.items.push(Local {
            identity: identity(&root.join(&path))?,
            path,
            dir: meta.is_dir(),
            hash,
            modified: meta
                .modified()?
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64,
            size,
        });
    }
    result
        .items
        .sort_by_cached_key(|v| (rank(&v.path, v.dir), v.path.clone()));
    let available: std::collections::BTreeSet<_> =
        result.items.iter().map(|f| folded(&f.path)).collect();
    ensure!(available.len() == result.items.len(), "name_collision");
    result
        .references
        .retain(|name, _| !available.contains(&folded(name)));
    let seen: std::collections::BTreeSet<_> =
        result.skipped.iter().map(|f| folded(&f.path)).collect();
    for path in result
        .references
        .keys()
        .filter(|p| !seen.contains(&folded(p)))
    {
        result.skipped.push(Issue {
            path: path.clone(),
            reason: "missing_image".into(),
        });
    }
    Ok(result)
}
pub(super) fn install(root: &Path, rel: &str, bytes: &[u8], replace: Option<&str>) -> Result<()> {
    let path = checked(root, rel)?;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    if let Some(expected) = replace {
        ensure!(digest(read(root, rel)?) == expected, "local_changed");
        tmp.persist(path)?;
    } else {
        tmp.persist_noclobber(path)?;
    }
    Ok(())
}
#[derive(Debug, Serialize)]
pub struct Inspection {
    pub files: usize,
    pub bytes: u64,
    pub skipped: Vec<Issue>,
    pub references: BTreeMap<String, Vec<String>>,
    pub cloud: bool,
}
impl FolderSync {
    pub(super) fn check_binding(&self, path: &Path, except: Option<&str>) -> Result<()> {
        self.check_publication(path)?;
        let internal = self.db.parent().unwrap().canonicalize()?;
        ensure!(
            !path.starts_with(&internal) && !internal.starts_with(path),
            "overlap"
        );
        for space in self.spaces()? {
            if Some(space.sid.as_str()) == except {
                continue;
            }
            if let Some(bound) = space.path {
                ensure!(
                    !path.starts_with(&bound) && !bound.starts_with(path),
                    "overlap"
                )
            }
        }
        Ok(())
    }
    pub fn check_destination(&self, path: &Path) -> Result<bool> {
        let meta = path
            .symlink_metadata()
            .map_err(|_| anyhow!("folder_unavailable"))?;
        ensure!(meta.is_dir() && plain(&meta), "folder_unavailable");
        let path = path.canonicalize()?;
        // Check the prospective child, so an existing sibling binding is allowed.
        self.check_binding(&path.join(".sag-sync-check"), None)?;
        tempfile::Builder::new()
            .prefix(".sag-sync-check")
            .tempdir_in(&path)
            .map_err(|_| anyhow!("directory_readonly"))?
            .close()?;
        Ok(Self::cloud_directory(&path))
    }
    fn cloud_directory(path: &Path) -> bool {
        path.components().any(|p| {
            let name = p.as_os_str().to_string_lossy().to_ascii_lowercase();
            [
                "icloud drive",
                "mobile documents",
                "cloudstorage",
                "dropbox",
                "onedrive",
                "google drive",
            ]
            .iter()
            .any(|s| name.starts_with(s))
        })
    }
    pub fn inspect(&self, path: &Path) -> Result<Inspection> {
        self.inspect_cancellable(path, || false)
    }
    pub fn inspect_cancellable(
        &self,
        path: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<Inspection> {
        ensure!(!cancelled(), "inspection_cancelled");
        ensure!(path.symlink_metadata()?.is_dir(), "folder_unavailable");
        let path = path.canonicalize()?;
        self.check_binding(&path, None)?;
        component(
            path.file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| anyhow!("invalid_path"))?,
        )?;
        let cloud = Self::cloud_directory(&path);
        let inventory = inventory(&path, &cancelled)?;
        let mut files = 0;
        let mut bytes = 0;
        for (_, meta) in &inventory.entries {
            if meta.is_file() {
                files += 1;
                bytes += meta.len();
            }
        }
        if files > MAX_FILES || bytes > MAX_BYTES {
            return Ok(Inspection {
                files,
                bytes,
                skipped: inventory.skipped,
                references: BTreeMap::new(),
                cloud,
            });
        }
        let scan = read_inventory(&path, inventory, &cancelled)?;
        Ok(Inspection {
            files: scan.items.iter().filter(|v| !v.dir).count(),
            bytes: scan.items.iter().map(|v| v.size).sum(),
            skipped: scan.skipped,
            references: scan.references,
            cloud,
        })
    }
}
/// Compare filesystem identities only within this machine. Never transmit them.
pub(super) fn identity(path: &Path) -> Result<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = path.symlink_metadata()?;
        Ok(format!("{}:{}", m.dev(), m.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
        };
        let file = fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?;
        let mut out = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
        // The handle remains open and a successful call initializes the entire structure.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), out.as_mut_ptr()) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let info = unsafe { out.assume_init() };
        Ok(format!(
            "{}:{}:{}",
            info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
        ))
    }
}
pub(super) fn relocate(from: &Path, to: &Path) -> Result<()> {
    #[cfg(not(windows))]
    {
        use rustix::fs::{renameat_with, RenameFlags, CWD};
        renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide = |path: &Path| {
            path.as_os_str()
                .encode_wide()
                .chain([0])
                .collect::<Vec<u16>>()
        };
        let (from, to) = (wide(from), wide(to));
        // Both paths are NUL-terminated and live throughout this call.
        if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(from.as_ptr(), to.as_ptr()) }
            == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}
