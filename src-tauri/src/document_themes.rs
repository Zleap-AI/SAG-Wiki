use super::{error, show_in_file_manager, AppState, CommandResult};
use anyhow::{ensure, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    sync::{Arc, LazyLock},
};
use tauri::State;
use tauri_plugin_dialog::DialogExt;

fn directory(state: &AppState) -> PathBuf {
    state.data_dir.join("document-themes")
}

#[tauri::command]
pub fn open_document_themes(state: State<Arc<AppState>>) -> CommandResult<()> {
    let dir = directory(&state);
    fs::create_dir_all(&dir).map_err(error)?;
    show_in_file_manager(&dir, false).map_err(error)
}

fn css_name(name: &str) -> bool {
    let path = Path::new(name);
    path.file_name().is_some_and(|s| s == name) && name.to_ascii_lowercase().ends_with(".css")
}

#[tauri::command]
pub fn list_document_themes(state: State<Arc<AppState>>) -> CommandResult<Vec<String>> {
    let dir = directory(&state);
    if !dir.try_exists().map_err(error)? {
        return Ok(vec![]);
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(error)? {
        let entry = entry.map_err(error)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if css_name(&name) && entry.file_type().map_err(error)?.is_file() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

// Resolve local stylesheets and assets at import time. Never fetch remote resources.
static RESOURCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?is)/\*.*?\*/|@include-when-export\s+url\([^)]*\)\s*;|@import\s+(?:url\(\s*)?["']?([^"'()\s;]+)["']?\s*\)?\s*;|url\(\s*["']?([^"'()]+?)["']?\s*\)"#
    ).unwrap()
});
const MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(serde::Serialize)]
pub struct Theme {
    name: String,
    css: String,
    missing: usize,
}

fn bundle(
    root: &Path,
    path: &Path,
    theme: &mut Theme,
    depth: usize,
    remaining: &mut usize,
) -> Result<()> {
    ensure!(depth <= 6 && *remaining > 0, "主题样式表嵌套过多");
    *remaining -= 1;
    ensure!(
        fs::metadata(path)?.len() <= MAX_BYTES as u64,
        "主题文件过大"
    );
    let text = fs::read_to_string(path)?;
    let mut last = 0;
    for caps in RESOURCE.captures_iter(&text) {
        let matched = caps.get(0).unwrap();
        theme.css.push_str(&text[last..matched.start()]);
        last = matched.end();
        let Some(resource) = caps.get(1).or_else(|| caps.get(2)) else {
            continue;
        };
        let value = resource.as_str();
        if value.starts_with("data:") {
            if caps.get(2).is_some() {
                theme.css.push_str(matched.as_str());
            }
            continue;
        }
        let relative = Path::new(value.trim().split(['?', '#']).next().unwrap());
        let asset = path.parent().unwrap().join(relative);
        let local = !value.contains(':')
            && relative
                .components()
                .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        if !local
            || !asset.try_exists()?
            || !asset.canonicalize()?.starts_with(root)
            || !asset.is_file()
        {
            theme.missing += 1;
            if caps.get(2).is_some() {
                theme.css.push_str("none");
            }
            continue;
        }
        let extension = asset
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if caps.get(1).is_some() {
            if extension == "css" {
                bundle(root, &asset, theme, depth + 1, remaining)?;
            }
            continue;
        }
        let mime = match extension.as_str() {
            "woff" | "woff2" | "ttf" | "otf" => format!("font/{extension}"),
            "png" | "webp" | "gif" => format!("image/{extension}"),
            "jpeg" | "jpg" => "image/jpeg".to_string(),
            _ => {
                theme.missing += 1;
                theme.css.push_str("none");
                continue;
            }
        };
        ensure!(
            fs::metadata(&asset)?.len()
                <= ((MAX_BYTES.saturating_sub(theme.css.len())) * 3 / 4) as u64,
            "主题文件过大"
        );
        theme.css.push_str(&format!("url(\"data:{mime};base64,"));
        STANDARD.encode_string(fs::read(asset)?, &mut theme.css);
        theme.css.push_str("\")");
    }
    theme.css.push_str(&text[last..]);
    ensure!(theme.css.len() <= MAX_BYTES, "主题文件过大");
    Ok(())
}

fn load(path: &Path) -> Result<Theme> {
    ensure!(path.symlink_metadata()?.is_file(), "请选择 CSS 文件");
    let mut theme = Theme {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        css: String::new(),
        missing: 0,
    };
    ensure!(css_name(&theme.name), "请选择 CSS 文件");
    let mut remaining = 128;
    bundle(
        &path.parent().unwrap().canonicalize()?,
        path,
        &mut theme,
        0,
        &mut remaining,
    )?;
    Ok(theme)
}

#[tauri::command]
pub async fn read_document_theme(
    state: State<'_, Arc<AppState>>,
    name: String,
) -> CommandResult<Theme> {
    if !css_name(&name) {
        return Err("请选择 CSS 文件".into());
    }
    let path = directory(&state).join(name);
    tauri::async_runtime::spawn_blocking(move || load(&path))
        .await
        .map_err(error)?
        .map_err(error)
}

fn install(path: &Path, dir: &Path) -> Result<Theme> {
    let mut theme = load(path)?;
    fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(theme.css.as_bytes())?;
    let mut n = 1;
    while dir.join(&theme.name).try_exists()? {
        n += 1;
        theme.name = format!("{} ({n}).css", path.file_stem().unwrap().to_string_lossy());
    }
    temp.persist_noclobber(dir.join(&theme.name))?;
    Ok(theme)
}

#[tauri::command]
pub async fn import_document_theme(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Option<Theme>> {
    let dir = directory(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("CSS", &["css"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(error)?;
        install(&path, &dir).map(Some).map_err(error)
    })
    .await
    .map_err(error)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn document_theme_embeds_local_fonts_and_keeps_both_imports() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::create_dir(root.join("fonts"))?;
        fs::write(root.join("fonts/a.woff2"), b"font")?;
        fs::write(
            root.join("fonts/fonts.css"),
            "@font-face{src:url('./a.woff2')}",
        )?;
        let src = root.join("vue.css");
        fs::write(&src, "@include-when-export url('https://example.com/print.css?w=400;700'); @import 'fonts/fonts.css'; #write p {color:green}")?;
        let dest = root.join("themes");
        let t = install(&src, &dest)?;
        assert_eq!(t.missing, 0);
        assert!(t.css.trim_start().starts_with("@font-face"));
        assert!(t.css.contains("data:font/woff2;base64,Zm9udA=="));
        assert_eq!(load(&dest.join(t.name))?.css, t.css);
        assert_eq!(install(&src, &dest)?.name, "vue (2).css");
        Ok(())
    }
    #[test]
    fn document_theme_rejects_escapes_and_remote_assets() -> Result<()> {
        assert!(!css_name("../x.css"));
        let root = tempfile::tempdir()?;
        let file = root.path().join("a.css");
        fs::write(
            &file,
            "@import url(https://example.com/b.css);p{background:url('../a.png')}",
        )?;
        let t = load(&file)?;
        assert_eq!(t.missing, 2);
        assert!(!t.css.contains("url("));
        fs::write(&file, "@import 'a.css';")?;
        assert!(load(&file).is_err());
        Ok(())
    }
}
