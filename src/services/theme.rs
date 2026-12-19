use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use gpui::{Hsla, RenderImage, SharedString, SvgOverride};
use serde_json::Value;

use super::instances::cubic_home;
use crate::theme::{ThemeSnapshot, Tokens, install_theme, theme_snapshot};

const BUILTIN_THEMES: [&str; 4] = ["dark", "light", "lima", "navidad"];

static STATIC_DIR: OnceLock<PathBuf> = OnceLock::new();
static THEME_LIST: LazyLock<Mutex<Option<Arc<Vec<ThemeInfo>>>>> =
    LazyLock::new(|| Mutex::new(None));
const MAX_USER_PREPARED_THEMES: usize = 3;
const MAX_ICON_CACHE: usize = 32;
const MAX_THEME_ICON_DIMENSION: u32 = 256;
static PREPARED_THEMES: LazyLock<Mutex<HashMap<String, PreparedTheme>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static PREPARED_ORDER: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static ICON_CACHE: LazyLock<Mutex<HashMap<PathBuf, SvgOverride>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static LOADED_FONTS: LazyLock<Mutex<HashSet<PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
static ATTEMPTED_FONTS: LazyLock<Mutex<HashSet<PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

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
    pub icon: Option<String>,
    pub snapshot: Arc<ThemeSnapshot>,
}

// Sin caché de imágenes: el fondo se decodifica al aplicar el theme y el
// único dueño es CubicApp.background_image hasta el próximo cambio.
#[derive(Clone)]
pub struct BackgroundRequest {
    pub path: PathBuf,
    pub blur: f32,
    pub brightness: f32,
}

#[derive(Clone)]
pub struct PreparedTheme {
    pub snapshot: ThemeSnapshot,
    pub background: Option<BackgroundRequest>,
}

impl PreparedTheme {
    pub fn background_image(&self) -> Option<Arc<RenderImage>> {
        let request = self.background.as_ref()?;
        crate::assets::load_background(&request.path, request.blur, request.brightness)
    }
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

pub(super) fn themes_root() -> PathBuf {
    cubic_home().join("themes")
}

pub(super) fn validate_theme_dir(theme_dir: &Path, id: &str) -> bool {
    if theme_dir.join("Meta.toml").is_file() {
        super::theme_v2::load_json(theme_dir, id, &themes_root()).is_some()
    } else {
        std::fs::read_to_string(theme_dir.join("theme.json"))
            .ok()
            .and_then(|content| serde_json::from_str::<Value>(&content).ok())
            .is_some_and(|value| value.is_object())
    }
}

pub fn invalidate_themes() {
    *THEME_LIST.lock().unwrap_or_else(|error| error.into_inner()) = None;
    PREPARED_THEMES
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .retain(|id, _| BUILTIN_THEMES.contains(&id.as_str()));
    PREPARED_ORDER
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .retain(|id| BUILTIN_THEMES.contains(&id.as_str()));
    ICON_CACHE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clear();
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

fn resolve_font_paths(snapshot: &mut ThemeSnapshot, theme_dir: &Path) {
    for font in &mut snapshot.fonts {
        let path = font
            .strip_prefix("file:")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&*font));
        if !path.is_absolute() {
            *font = theme_dir.join(path).to_string_lossy().into_owned();
        } else if font.starts_with("file:") {
            *font = path.to_string_lossy().into_owned();
        }
    }
}

fn parse_info(
    id: &str,
    json: &str,
    builtin: bool,
    theme_name_fallback: &str,
    theme_dir: &Path,
) -> Option<ThemeInfo> {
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
    let icon = value
        .get("icons")
        .and_then(Value::as_object)
        .and_then(|icons| icons.get("preview"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut snapshot = theme_snapshot(json);
    resolve_font_paths(&mut snapshot, theme_dir);
    Some(ThemeInfo {
        id: id.to_string(),
        name,
        author,
        version,
        builtin,
        bg: snapshot.bg_main,
        accent: snapshot.accent,
        text: snapshot.text_primary,
        icon,
        snapshot: Arc::new(snapshot),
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
    let root = themes_root();
    let dir = root.join(raw_id);
    let json = if dir.join("Meta.toml").is_file() {
        super::theme_v2::load_json(&dir, raw_id, &root)?
    } else {
        std::fs::read_to_string(dir.join("theme.json")).ok()?
    };
    Some((json, dir, false, raw_id.to_string()))
}

fn scan_themes() -> Vec<ThemeInfo> {
    let mut themes = Vec::new();
    for id in BUILTIN_THEMES {
        if let Some((json, dir, _, _)) = read_theme_source(id)
            && let Some(info) = parse_info(id, &json, true, id, &dir)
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
            if let Some((json, dir, _, _)) = read_theme_source(&id)
                && let Some(info) = parse_info(&id, &json, false, &raw_id, &dir)
            {
                themes.push(info);
            }
        }
    }
    themes
}

pub fn list_themes() -> Arc<Vec<ThemeInfo>> {
    let mut cache = THEME_LIST.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(themes) = cache.as_ref() {
        return themes.clone();
    }
    let themes = Arc::new(scan_themes());
    *cache = Some(themes.clone());
    themes
}

pub fn snapshot_for(id: &str) -> Option<ThemeSnapshot> {
    list_themes()
        .iter()
        .find(|theme| theme.id == id)
        .map(|theme| (*theme.snapshot).clone())
}

fn touch_prepared(id: &str) {
    let mut order = PREPARED_ORDER
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(pos) = order.iter().position(|candidate| candidate == id) {
        let id = order.remove(pos);
        order.push(id);
    }
}

fn trim_prepared_themes(keep_id: &str) {
    let mut order = PREPARED_ORDER
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut cache = PREPARED_THEMES
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    loop {
        let user_count = cache
            .keys()
            .filter(|id| !BUILTIN_THEMES.contains(&id.as_str()))
            .count();
        if user_count <= MAX_USER_PREPARED_THEMES {
            return;
        }
        let Some(pos) = order.iter().position(|candidate| {
            candidate != keep_id && !BUILTIN_THEMES.contains(&candidate.as_str())
        }) else {
            return;
        };
        let evicted = order.remove(pos);
        cache.remove(&evicted);
    }
}

pub fn cached_theme(id: &str) -> Option<PreparedTheme> {
    let cached = PREPARED_THEMES
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(id)
        .cloned();
    if cached.is_some() {
        touch_prepared(id);
    }
    cached
}

pub fn warm_cache() {
    for theme in list_themes().iter() {
        if theme.builtin {
            let _ = prepare_theme(&theme.id);
        }
    }
}

fn background_request_from(
    value: &Value,
    snapshot: &ThemeSnapshot,
    dir: &Path,
    builtin: bool,
) -> Option<BackgroundRequest> {
    let background_path =
        resolve_background(value.get("bg_image").and_then(Value::as_str), dir, builtin)?;
    let brightness = if snapshot.bg_image_filter_disabled {
        1.0
    } else {
        snapshot.bg_image_brightness
    };
    Some(BackgroundRequest {
        path: background_path,
        blur: snapshot.bg_image_blur,
        brightness,
    })
}

/// Resolves the background request for a theme without decoding any image.
pub fn background_request(id: &str) -> Option<BackgroundRequest> {
    let (json, dir, builtin, _) = read_theme_source(id)?;
    let value: Value = serde_json::from_str(&json).ok()?;
    let snapshot = theme_snapshot(&json);
    background_request_from(&value, &snapshot, &dir, builtin)
}

/// Decodes and processes a theme background. Blocking work: call from the pool.
pub fn decode_background(request: &BackgroundRequest) -> Option<Arc<RenderImage>> {
    crate::assets::load_background(&request.path, request.blur, request.brightness)
}

pub fn prepare_theme(id: &str) -> Option<PreparedTheme> {
    if let Some(cached) = cached_theme(id) {
        return Some(cached);
    }
    let (json, dir, builtin, _) = read_theme_source(id)?;
    let value: Value = serde_json::from_str(&json).ok()?;
    let mut snapshot = theme_snapshot(&json);
    resolve_font_paths(&mut snapshot, &dir);
    for path in snapshot.icons.values() {
        let _ = load_icon_file(Path::new(path));
    }
    let background = background_request_from(&value, &snapshot, &dir, builtin);
    let prepared = PreparedTheme {
        snapshot,
        background,
    };
    PREPARED_THEMES
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(id.to_string(), prepared.clone());
    {
        let mut order = PREPARED_ORDER
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(pos) = order.iter().position(|candidate| candidate == id) {
            order.remove(pos);
        }
        order.push(id.to_string());
    }
    trim_prepared_themes(id);
    Some(prepared)
}

/// Prepares a theme and decodes its background on the calling thread.
/// Meant for the blocking pool: the decoded image is returned for immediate
/// use and is not retained by the theme cache.
pub fn prepare_theme_with_background(
    id: &str,
) -> Option<(ThemeSnapshot, Option<Arc<RenderImage>>)> {
    let prepared = prepare_theme(id)?;
    let background = prepared.background.as_ref().and_then(decode_background);
    Some((prepared.snapshot, background))
}

fn icon_keys_for_path(path: &str) -> Vec<String> {
    let normalized = path.trim_start_matches('/');
    let mut keys = vec![normalized.to_string()];
    if let Some(rest) = normalized.strip_prefix("icons/")
        && let Some((group, file)) = rest.split_once('/')
    {
        let name = file.rsplit_once('.').map(|(name, _)| name).unwrap_or(file);
        keys.push(format!("{group}:{name}"));
        match (group, name) {
            ("instance", "grid") => keys.push("instance:market".to_string()),
            ("instance", "servers") => keys.push("instance:multiplayer".to_string()),
            _ => {}
        }
    }
    if let Some(stem) = normalized
        .strip_prefix("images/instances/")
        .and_then(|file| file.rsplit_once('.').map(|(stem, _)| stem))
    {
        let brand = match stem {
            "modth" => "modrinth",
            "neoforge" | "neoforged" => "neoforged",
            other => other,
        };
        keys.push(format!("brand:{brand}"));
    }
    keys
}

fn load_icon_file(path: &Path) -> Option<SvgOverride> {
    if let Some(cached) = ICON_CACHE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(path)
        .cloned()
    {
        return Some(cached);
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let resolved = match extension.as_str() {
        "svg" => {
            let bytes = std::fs::read(path).ok()?;
            SvgOverride::Svg {
                key: SharedString::from(format!("theme-icon:{}", path.display())),
                bytes: bytes.into(),
            }
        }
        "png" | "webp" | "jpg" | "jpeg" | "gif" => {
            let bytes = std::fs::read(path).ok()?;
            let decoded = image::load_from_memory(&bytes).ok()?.into_rgba8();
            // A tamaño nativo un PNG de 512px retiene 1MB en la caché; los
            // iconos se muestran a <=112px.
            let decoded = if decoded.width().max(decoded.height()) > MAX_THEME_ICON_DIMENSION {
                let scale =
                    MAX_THEME_ICON_DIMENSION as f32 / decoded.width().max(decoded.height()) as f32;
                let target_width = ((decoded.width() as f32 * scale).round() as u32).max(1);
                let target_height = ((decoded.height() as f32 * scale).round() as u32).max(1);
                image::imageops::resize(
                    &decoded,
                    target_width,
                    target_height,
                    image::imageops::FilterType::Triangle,
                )
            } else {
                decoded
            };
            let (width, height) = decoded.dimensions();
            let mut pixels = decoded.into_raw();
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let image = RenderImage::from_bgra(width, height, pixels)?;
            SvgOverride::Image(Arc::new(image))
        }
        _ => return None,
    };
    {
        let mut cache = ICON_CACHE.lock().unwrap_or_else(|error| error.into_inner());
        if !cache.contains_key(path)
            && cache.len() >= MAX_ICON_CACHE
            && let Some(oldest) = cache.keys().next().cloned()
        {
            cache.remove(&oldest);
        }
        cache.insert(path.to_path_buf(), resolved.clone());
    }
    Some(resolved)
}

/// Resolves a UI icon path against the active theme's custom icon map.
pub fn resolve_icon(path: &str) -> Option<SvgOverride> {
    let tokens = Tokens;
    if let Some(file) = icon_keys_for_path(path)
        .into_iter()
        .find_map(|key| tokens.icons.get(&key).cloned())
    {
        return load_icon_file(Path::new(&file));
    }
    let direct = Path::new(path);
    if direct.is_absolute() && direct.is_file() {
        return load_icon_file(direct);
    }
    None
}

pub struct PendingFonts {
    paths: Vec<PathBuf>,
    bytes: Vec<Cow<'static, [u8]>>,
}

/// Reads theme font files that are not registered yet. Blocking work: call
/// from the pool with the font paths captured from the snapshot to install.
pub fn read_theme_font_files(fonts: &[String]) -> PendingFonts {
    let mut pending = PendingFonts {
        paths: Vec::new(),
        bytes: Vec::new(),
    };
    let loaded = LOADED_FONTS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let attempted = ATTEMPTED_FONTS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    for font in fonts {
        let path = PathBuf::from(font);
        if loaded.contains(&path) || attempted.contains(&path) || pending.paths.contains(&path) {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&path) {
            pending.paths.push(path);
            pending.bytes.push(Cow::Owned(bytes));
        }
    }
    pending
}

pub fn register_theme_fonts(cx: &gpui::App, pending: PendingFonts) {
    if pending.bytes.is_empty() {
        return;
    }
    let PendingFonts { paths, bytes } = pending;
    // Marcar intentadas también las fallidas: una fuente corrupta se relee y
    // re-parsea en cada cambio de theme si solo se registran los éxitos.
    ATTEMPTED_FONTS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .extend(paths.iter().cloned());
    match cx.text_system().add_fonts(bytes) {
        Ok(()) => {
            LOADED_FONTS
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .extend(paths);
        }
        Err(error) => {
            tracing::warn!("No se pudo cargar la fuente del theme: {error:#}");
        }
    }
}

pub fn ensure_theme_fonts(cx: &gpui::App) {
    let tokens = Tokens;
    if tokens.fonts.is_empty() {
        return;
    }
    let pending = read_theme_font_files(&tokens.fonts);
    register_theme_fonts(cx, pending);
}

pub fn delete_theme(id: &str) -> Result<(), String> {
    let raw_id = id.strip_prefix("user:").unwrap_or(id);
    if raw_id.is_empty() || raw_id.contains('/') || raw_id.contains('\\') || raw_id == ".." {
        return Err("Identificador de theme inválido".into());
    }
    let dir = themes_root().join(raw_id);
    if !dir.is_dir() {
        return Err("El theme no existe".into());
    }
    std::fs::remove_dir_all(&dir).map_err(|error| error.to_string())?;
    invalidate_themes();
    Ok(())
}

pub fn apply_theme(id: &str) -> Option<Option<Arc<RenderImage>>> {
    let prepared = prepare_theme(id)?;
    let background = prepared.background_image();
    install_theme(prepared.snapshot);
    Some(background)
}
