use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use gpui::{Hsla, RenderImage};
use serde_json::Value;

use super::instances::cubic_home;
use crate::theme::{Tokens, theme_preview, theme_snapshot};

const BUILTIN_THEMES: [&str; 4] = ["dark", "light", "lima", "navidad"];

static STATIC_DIR: OnceLock<PathBuf> = OnceLock::new();
static THEME_LIST: LazyLock<Mutex<Option<Vec<ThemeInfo>>>> = LazyLock::new(|| Mutex::new(None));
static BACKGROUND_CACHE: LazyLock<Mutex<HashMap<PathBuf, Option<Arc<RenderImage>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone)]
pub struct ThemeInfo {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub builtin: bool,
    pub bg: Hsla,
    pub accent: Hsla,
    pub text: Hsla,
}

pub struct PreparedTheme {
    pub json: String,
    pub background: Option<Arc<RenderImage>>,
}

pub fn init(static_dir: PathBuf) {
    let _ = STATIC_DIR.set(static_dir);
}

fn static_dir() -> &'static Path {
    STATIC_DIR
        .get()
        .map(PathBuf::as_path)
        .unwrap_or_else(|| Path::new("."))
}

fn themes_root() -> PathBuf {
    cubic_home().join("themes")
}

fn resolve_background(raw: Option<&str>, theme_dir: &Path, builtin: bool) -> Option<PathBuf> {
    let raw = raw.map(str::trim).filter(|raw| !raw.is_empty())?;
    let path = PathBuf::from(raw);
    if raw.starts_with("/themes/") || raw.starts_with("themes/") {
        return Some(static_dir().join(raw.trim_start_matches('/')));
    }
    if path.is_absolute() {
        return Some(path);
    }
    if builtin {
        Some(static_dir().join(raw.trim_start_matches('/')))
    } else {
        Some(theme_dir.join(path))
    }
}

fn parse_info(id: &str, json: &str, builtin: bool, theme_name_fallback: &str) -> Option<ThemeInfo> {
    let value: Value = serde_json::from_str(json).ok()?;
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .unwrap_or(theme_name_fallback)
        .to_string();
    let author = value
        .get("author")
        .and_then(Value::as_str)
        .filter(|author| !author.is_empty())
        .unwrap_or("CubicLauncher")
        .to_string();
    let version = value
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let (bg, accent, text) = theme_preview(json).unwrap_or((
        gpui::hsla(0.0, 0.0, 0.08, 1.0),
        gpui::hsla(0.0, 0.0, 1.0, 1.0),
        gpui::hsla(0.0, 0.0, 0.94, 1.0),
    ));
    Some(ThemeInfo {
        id: id.to_string(),
        name,
        author,
        version,
        builtin,
        bg,
        accent,
        text,
    })
}

fn read_theme_source(id: &str) -> Option<(String, PathBuf, bool, String)> {
    if BUILTIN_THEMES.contains(&id) {
        let path = static_dir()
            .join("themes")
            .join(id)
            .join(format!("{id}.json"));
        let json = std::fs::read_to_string(&path).ok()?;
        return Some((
            json,
            static_dir().join("themes").join(id),
            true,
            id.to_string(),
        ));
    }
    let raw_id = id.strip_prefix("user:").unwrap_or(id);
    if raw_id.is_empty() || raw_id.contains('/') || raw_id.contains('\\') || raw_id == ".." {
        return None;
    }
    let dir = themes_root().join(raw_id);
    let path = dir.join("theme.json");
    let json = std::fs::read_to_string(&path).ok()?;
    Some((json, dir, false, raw_id.to_string()))
}

fn scan_themes() -> Vec<ThemeInfo> {
    let mut themes = Vec::new();
    for id in BUILTIN_THEMES {
        if let Some((json, _, _, _)) = read_theme_source(id)
            && let Some(info) = parse_info(id, &json, true, id)
        {
            themes.push(info);
        }
    }
    let root = themes_root();
    if let Ok(entries) = std::fs::read_dir(&root) {
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
            .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
            .collect();
        names.sort();
        for raw_id in names {
            let id = format!("user:{raw_id}");
            if let Some((json, _, _, _)) = read_theme_source(&id)
                && let Some(info) = parse_info(&id, &json, false, &raw_id)
            {
                themes.push(info);
            }
        }
    }
    themes
}

pub fn list_themes() -> Vec<ThemeInfo> {
    let mut cache = THEME_LIST.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(themes) = cache.as_ref() {
        return themes.clone();
    }
    let themes = scan_themes();
    *cache = Some(themes.clone());
    themes
}

fn cached_background(path: &Path, blur: f32, brightness: f32) -> Option<Arc<RenderImage>> {
    {
        let cache = BACKGROUND_CACHE
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(cached) = cache.get(path) {
            return cached.clone();
        }
    }
    let loaded = crate::assets::load_background(path, blur, brightness);
    BACKGROUND_CACHE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(path.to_path_buf(), loaded.clone());
    loaded
}

pub fn prepare_theme(id: &str) -> Option<PreparedTheme> {
    let (json, dir, builtin, _) = read_theme_source(id)?;
    let value: Value = serde_json::from_str(&json).ok()?;
    let background_path =
        resolve_background(value.get("bg_image").and_then(Value::as_str), &dir, builtin);
    let background = background_path.map(|path| {
        let snapshot = theme_snapshot(&json);
        let brightness = if snapshot.bg_image_filter_disabled {
            1.0
        } else {
            snapshot.bg_image_brightness
        };
        cached_background(&path, snapshot.bg_image_blur, brightness)
    });
    Some(PreparedTheme {
        json,
        background: background.flatten(),
    })
}

pub fn apply_theme(id: &str) -> Option<Option<Arc<RenderImage>>> {
    let prepared = prepare_theme(id)?;
    Tokens::from_theme_json(&prepared.json);
    Some(prepared.background)
}
