use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceIcon {
    Asset(String),
    File(PathBuf),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RamOverrides {
    pub min_mem: u32,
    pub max_mem: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstOverrides {
    pub java_version: Option<u8>,
    pub memory: Option<RamOverrides>,
    #[serde(default)]
    pub jvm_args: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    pub uuid: String,
    pub name: String,
    pub version: String,
    pub mc_version: String,
    pub loader: String,
    pub icon: Option<InstanceIcon>,
    pub pinned: bool,
    pub running: bool,
    pub path: String,
    pub playtime_seconds: u64,
    pub overrides: Option<InstOverrides>,
    pub options_profile_id: Option<String>,
    pub auto_apply_options: bool,
}

impl Instance {
    pub fn subtitle(&self) -> String {
        if self.mc_version.is_empty() {
            self.loader.clone()
        } else {
            format!("{} • {}", self.mc_version, self.loader)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveUser {
    pub username: String,
    pub status: String,
    pub premium: bool,
    pub user_type: String,
}

impl Default for ActiveUser {
    fn default() -> Self {
        Self {
            username: "Steve".to_string(),
            status: "No Premium".to_string(),
            premium: false,
            user_type: "Cracked".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SidebarPrefs {
    #[serde(default)]
    pub sidebar_width: Option<f32>,
    #[serde(default)]
    pub sidebar_last_width: Option<f32>,
    #[serde(default)]
    pub tools_open: Option<bool>,
    #[serde(default)]
    pub downloads_open: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct LauncherState {
    pub instances: Vec<Instance>,
    pub user: ActiveUser,
    pub sidebar: SidebarPrefs,
    pub settings_file: PathBuf,
}

#[derive(Debug, Deserialize)]
struct RawInstance {
    name: String,
    version: String,
    #[serde(default)]
    icon: Option<String>,
    uuid: String,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    playtime_seconds: u64,
    #[serde(default)]
    overrides: Option<InstOverrides>,
    #[serde(default)]
    options_profile_id: Option<String>,
    #[serde(default)]
    auto_apply_options: bool,
}

pub fn cubic_home() -> PathBuf {
    // Mismo orden que el path_manager de Tauri: HOME, luego el home real del
    // sistema (en Windows, %USERPROFILE%). Sin el segundo paso, la app caía
    // al cwd y los datos terminaban dentro del directorio de instalación.
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
        .join(".cubic")
}

/// Rescate del bug anterior: la home mal resuelta dejó `.cubic` en el
/// directorio del ejecutable o en el cwd de lanzamiento. Si la home real no
/// tiene datos se mueve el árbol entero; si ya tiene settings (una corrida
/// nueva los creó vacíos), se rescatan las subcarpetas que falten.
pub fn migrate_legacy_home() {
    let home = cubic_home();
    tracing::info!("cubic_home: {}", home.display());
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        candidates.push(parent.join(".cubic"));
        // El segundo candidato viene de la página de fin del instalador NSIS:
        // el exe corría con el último $OUTDIR (resources\assets\i18n) como cwd.
        candidates.push(
            parent
                .join("resources")
                .join("assets")
                .join("i18n")
                .join(".cubic"),
        );
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(".cubic"));
    }
    candidates.retain(|candidate| candidate != &home);
    candidates.dedup();
    if candidates
        .iter()
        .any(|candidate| candidate.join("settings").join("settings.cub").is_file())
    {
        tracing::info!(
            "candidatos legacy con datos: {}",
            candidates
                .iter()
                .filter(|candidate| candidate.join("settings").join("settings.cub").is_file())
                .count()
        );
    }
    migrate_legacy_data(&home, &candidates);
}

fn migrate_legacy_data(home: &Path, candidates: &[PathBuf]) {
    if !home.join("settings").join("settings.cub").is_file() {
        for legacy in candidates {
            if !legacy.join("settings").join("settings.cub").is_file() {
                continue;
            }
            if let Some(parent) = home.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::rename(legacy, home) {
                Ok(()) => {
                    tracing::info!(
                        "datos migrados desde {} a {}",
                        legacy.display(),
                        home.display()
                    );
                    return;
                }
                Err(error) => {
                    tracing::warn!("no se pudieron migrar los datos legacy: {error}");
                }
            }
        }
        return;
    }
    for legacy in candidates {
        for sub in ["instances", "themes"] {
            let source = legacy.join(sub);
            let target = home.join(sub);
            let target_has_entries = target.is_dir()
                && target
                    .read_dir()
                    .is_ok_and(|mut read| read.next().is_some());
            if !source.is_dir() || target_has_entries {
                continue;
            }
            if target.is_dir() {
                let _ = std::fs::remove_dir(&target);
            }
            match std::fs::rename(&source, &target) {
                Ok(()) => {
                    tracing::info!(
                        "{} migrado desde {} a {}",
                        sub,
                        source.display(),
                        target.display()
                    );
                }
                Err(error) => {
                    tracing::warn!("no se pudo migrar {sub} legacy: {error}");
                }
            }
        }
    }
}

pub fn load_launcher_state() -> LauncherState {
    let cubic = cubic_home();
    let settings_dir = cubic.join("settings");
    let settings_file = settings_dir.join("settings.cub");
    let settings_json = std::fs::read_to_string(&settings_file)
        .ok()
        .and_then(|content| serde_json::from_str::<serde_json::Value>(&content).ok());

    let instances_dir = settings_json
        .as_ref()
        .and_then(|json| json.get("custom_instances_dir"))
        .and_then(serde_json::Value::as_str)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| cubic.join("instances"));

    let user = settings_json
        .as_ref()
        .map(active_user_from_settings)
        .unwrap_or_default();

    let sidebar = std::fs::read_to_string(settings_dir.join("ui-state.json"))
        .ok()
        .and_then(|content| serde_json::from_str::<SidebarPrefs>(&content).ok())
        .unwrap_or_default();

    LauncherState {
        instances: load_instances(&instances_dir),
        user,
        sidebar,
        settings_file,
    }
}

pub fn load_saved_settings() -> std::collections::HashMap<String, bool> {
    let value = crate::services::tasks::settings_document();
    let mut values = std::collections::HashMap::new();
    if let Some(object) = value.as_object() {
        for (key, entry) in object {
            if let Some(flag) = entry.as_bool() {
                values.insert(key.clone(), flag);
            }
        }
    }
    values
}

pub fn load_settings_document() -> serde_json::Value {
    crate::services::tasks::settings_document()
}

pub fn save_setting_value(key: &str, setting: serde_json::Value) {
    crate::services::tasks::queue_setting(key.to_string(), setting);
}

pub fn save_setting_bool(key: &str, flag: bool) {
    save_setting_value(key, serde_json::Value::Bool(flag));
}

pub fn save_sidebar_prefs(prefs: &SidebarPrefs) {
    let Ok(serialized) = serde_json::to_string_pretty(prefs) else {
        return;
    };
    let path = cubic_home().join("settings").join("ui-state.json");
    crate::services::tasks::spawn_blocking(move || {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let temp = path.with_extension("json.tmp");
        if std::fs::write(&temp, serialized).is_ok() {
            let _ = std::fs::rename(temp, path);
        }
    });
}

fn active_user_from_settings(value: &serde_json::Value) -> ActiveUser {
    let users = value.get("user").and_then(serde_json::Value::as_array);
    let index = value
        .get("active_user_idx")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    let Some(user) = users.and_then(|users| users.get(index)) else {
        return ActiveUser::default();
    };
    let username = user
        .get("username")
        .and_then(serde_json::Value::as_str)
        .filter(|name| !name.is_empty())
        .unwrap_or("Steve")
        .to_string();
    let user_type = user
        .get("user_type")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("Cracked");
    let (status, premium) = match user_type {
        "Microsoft" => ("Cuenta Premium".to_string(), true),
        "Yggdrasil" => ("Ely.by y más".to_string(), false),
        _ => ("No Premium".to_string(), false),
    };
    ActiveUser {
        username,
        status,
        premium,
        user_type: user_type.to_string(),
    }
}

fn load_instances(dir: &Path) -> Vec<Instance> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut instances = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if let Some(instance) = load_instance(dir, &path, &name) {
            instances.push(instance);
        }
    }
    instances.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    instances
}

fn load_instance(root: &Path, path: &Path, folder_name: &str) -> Option<Instance> {
    let content = std::fs::read(path.join("instance.cub")).ok()?;
    let raw: RawInstance = serde_json::from_slice(&content).ok()?;
    if raw.name != folder_name || uuid::Uuid::parse_str(&raw.uuid).is_err() {
        return None;
    }
    let game = zellkern::GameVersion::from_version_id(&raw.version);
    let icon = raw.icon.as_deref().map(|icon| {
        if icon.starts_with("/images/") {
            InstanceIcon::Asset(icon.trim_start_matches('/').to_string())
        } else {
            let icon_path = Path::new(icon);
            if icon_path.is_absolute() {
                InstanceIcon::File(icon_path.to_path_buf())
            } else {
                InstanceIcon::File(root.join(folder_name).join(icon_path))
            }
        }
    });
    Some(Instance {
        uuid: raw.uuid,
        name: raw.name,
        version: raw.version,
        mc_version: game.mc_version,
        loader: game.loader.name().to_string(),
        icon,
        pinned: raw.pinned,
        running: false,
        path: path.to_string_lossy().to_string(),
        playtime_seconds: raw.playtime_seconds,
        overrides: raw.overrides,
        options_profile_id: raw.options_profile_id,
        auto_apply_options: raw.auto_apply_options,
    })
}

pub fn open_instance_dir(instance_path: &str, sub_dir: Option<&str>) {
    let root = Path::new(instance_path);
    let path = match sub_dir {
        Some(sub) if !sub.is_empty() => root.join(sub),
        _ => root.to_path_buf(),
    };
    if let Err(error) = std::fs::create_dir_all(&path) {
        eprintln!("No se pudo crear el directorio {}: {error}", path.display());
        return;
    }
    if let Err(error) = open::that_detached(&path) {
        eprintln!("No se pudo abrir el directorio {}: {error}", path.display());
    }
}

const MAX_SCREENSHOT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SCREENSHOT_DIMENSION: u32 = 2048;

/// Carga una captura para el visor. El archivo tiene que estar directo en
/// `screenshots/` de la instancia: una carpeta de modpack puede traer
/// symlinks y dimensiones hostiles, así que se acota antes de decodificar.
pub fn load_screenshot(
    instance_path: &str,
    name: &str,
) -> Result<std::sync::Arc<gpui::RenderImage>, String> {
    use std::io::Read;

    let fail = || "No se pudo abrir la imagen".to_string();
    let file_name = Path::new(name);
    if file_name.file_name().and_then(|n| n.to_str()) != Some(name) {
        return Err(fail());
    }
    let extension = file_name
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_lowercase);
    if !matches!(extension.as_deref(), Some("png" | "jpg" | "jpeg" | "webp")) {
        return Err(fail());
    }
    let dir = Path::new(instance_path).join("screenshots");
    let canon_dir = dir.canonicalize().map_err(|_| fail())?;
    let canon = canon_dir.join(name).canonicalize().map_err(|_| fail())?;
    if canon.parent() != Some(canon_dir.as_path()) || !canon.is_file() {
        return Err(fail());
    }
    let file = std::fs::File::open(&canon).map_err(|_| fail())?;
    if file.metadata().map_err(|_| fail())?.len() > MAX_SCREENSHOT_BYTES {
        return Err(fail());
    }
    let mut bytes = Vec::new();
    file.take(MAX_SCREENSHOT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| fail())?;
    if bytes.len() as u64 > MAX_SCREENSHOT_BYTES {
        return Err(fail());
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| fail())?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP)
    ) {
        return Err(fail());
    }
    let Some((width, height)) = crate::assets::source_dimensions(&bytes) else {
        return Err(fail());
    };
    if crate::assets::exceeds_pixel_limit(width, height) {
        return Err(fail());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(width);
    limits.max_image_height = Some(height);
    limits.max_alloc = Some(u64::from(width) * u64::from(height) * 4 + 8 * 1024 * 1024);
    reader.limits(limits);
    let mut decoded = reader.decode().map_err(|_| fail())?.into_rgba8();
    let longest = decoded.width().max(decoded.height());
    if longest > MAX_SCREENSHOT_DIMENSION {
        let scale = MAX_SCREENSHOT_DIMENSION as f32 / longest as f32;
        let target_width = ((decoded.width() as f32 * scale).round() as u32).max(1);
        let target_height = ((decoded.height() as f32 * scale).round() as u32).max(1);
        decoded = image::imageops::resize(
            &decoded,
            target_width,
            target_height,
            image::imageops::FilterType::Triangle,
        );
    }
    let (width, height) = decoded.dimensions();
    let mut pixels = decoded.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    gpui::RenderImage::from_bgra(width, height, pixels)
        .map(std::sync::Arc::new)
        .ok_or_else(fail)
}

pub async fn delete_instance(path: String) -> Result<(), String> {
    let dir = PathBuf::from(path);
    if dir.exists() {
        tokio::fs::remove_dir_all(&dir)
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub const MAX_INSTANCE_NAME_LEN: usize = 24;

pub fn validate_instance_name(name: &str) -> Result<(), &'static str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Escribe un nombre para la instancia");
    }
    if trimmed.chars().count() > MAX_INSTANCE_NAME_LEN {
        return Err("El nombre es demasiado largo");
    }
    if trimmed.contains("..")
        || trimmed
            .chars()
            .any(|c| matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err("El nombre tiene caracteres inválidos");
    }
    Ok(())
}

pub fn instance_root() -> PathBuf {
    let doc = load_settings_document();
    if let Some(custom) = doc
        .get("custom_instances_dir")
        .and_then(serde_json::Value::as_str)
        .filter(|path| !path.is_empty())
    {
        let path = PathBuf::from(custom);
        if path.is_absolute() {
            return path;
        }
    }
    cubic_home().join("instances")
}

pub fn load_all_instances() -> Vec<Instance> {
    load_instances(&instance_root())
}

pub fn watch_instances() -> tokio::sync::mpsc::UnboundedReceiver<()> {
    use notify::Watcher as _;

    let (change_tx, change_rx) = tokio::sync::mpsc::unbounded_channel();
    crate::services::tasks::spawn(async move {
        let root = instance_root();
        let _ = std::fs::create_dir_all(&root);
        let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            if let Ok(event) = result
                && !matches!(event.kind, notify::EventKind::Access(_))
            {
                let _ = event_tx.send(());
            }
        });
        let Ok(mut watcher) = watcher else {
            return;
        };
        if watcher
            .watch(&root, notify::RecursiveMode::Recursive)
            .is_err()
        {
            return;
        }
        while event_rx.recv().await.is_some() {
            loop {
                match tokio::time::timeout(std::time::Duration::from_millis(200), event_rx.recv())
                    .await
                {
                    Ok(Some(())) => continue,
                    Ok(None) => return,
                    Err(_) => break,
                }
            }
            if change_tx.send(()).is_err() {
                return;
            }
        }
    });
    change_rx
}

fn nbt_u16(data: &[u8], pos: &mut usize) -> Option<u16> {
    let bytes = data.get(*pos..*pos + 2)?;
    *pos += 2;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn nbt_i32(data: &[u8], pos: &mut usize) -> Option<i32> {
    let bytes = data.get(*pos..*pos + 4)?;
    *pos += 4;
    Some(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn nbt_string(data: &[u8], pos: &mut usize) -> Option<String> {
    let len = nbt_u16(data, pos)? as usize;
    let bytes = data.get(*pos..*pos + len)?;
    *pos += len;
    Some(String::from_utf8_lossy(bytes).to_string())
}

fn nbt_skip(data: &[u8], pos: &mut usize, tag: u8, depth: usize) -> Option<()> {
    if depth > 16 {
        return None;
    }
    match tag {
        1 => *pos += 1,
        2 => *pos += 2,
        3 | 5 => *pos += 4,
        4 | 6 => *pos += 8,
        7 => {
            let len = nbt_i32(data, pos)?;
            if len < 0 {
                return None;
            }
            *pos += len as usize;
        }
        8 => {
            let len = nbt_u16(data, pos)? as usize;
            *pos += len;
        }
        9 => {
            let element = *data.get(*pos)?;
            *pos += 1;
            let len = nbt_i32(data, pos)?;
            if len < 0 {
                return None;
            }
            for _ in 0..len {
                nbt_skip(data, pos, element, depth + 1)?;
            }
        }
        10 => loop {
            let nested = *data.get(*pos)?;
            *pos += 1;
            if nested == 0 {
                break;
            }
            let _ = nbt_string(data, pos)?;
            nbt_skip(data, pos, nested, depth + 1)?;
        },
        11 => {
            let len = nbt_i32(data, pos)?;
            if len < 0 {
                return None;
            }
            *pos += (len as usize) * 4;
        }
        12 => {
            let len = nbt_i32(data, pos)?;
            if len < 0 {
                return None;
            }
            *pos += (len as usize) * 8;
        }
        _ => return None,
    }
    if *pos > data.len() {
        return None;
    }
    Some(())
}

pub fn read_servers(instance_path: &str) -> Vec<(String, String)> {
    let Ok(data) = std::fs::read(Path::new(instance_path).join("servers.dat")) else {
        return Vec::new();
    };
    let mut pos = 0usize;
    let Some(root_tag) = data.get(pos).copied() else {
        return Vec::new();
    };
    pos += 1;
    if root_tag != 10 || nbt_string(&data, &mut pos).is_none() {
        return Vec::new();
    }
    let mut servers = Vec::new();
    while let Some(tag) = data.get(pos).copied() {
        pos += 1;
        if tag == 0 {
            break;
        }
        let Some(name) = nbt_string(&data, &mut pos) else {
            break;
        };
        if tag == 9 && name == "servers" {
            let element = data.get(pos).copied().unwrap_or(10);
            pos += 1;
            let len = nbt_i32(&data, &mut pos).unwrap_or(0).max(0);
            for _ in 0..len {
                if element != 10 || data.get(pos).copied() != Some(10) {
                    if nbt_skip(&data, &mut pos, element, 1).is_none() {
                        break;
                    }
                    continue;
                }
                pos += 1;
                let mut display_name = String::new();
                let mut ip = String::new();
                while let Some(field_tag) = data.get(pos).copied() {
                    pos += 1;
                    if field_tag == 0 {
                        break;
                    }
                    let Some(field_name) = nbt_string(&data, &mut pos) else {
                        break;
                    };
                    if field_tag == 8 {
                        if let Some(value) = nbt_string(&data, &mut pos) {
                            match field_name.as_str() {
                                "name" => display_name = value,
                                "ip" => ip = value,
                                _ => {}
                            }
                        }
                    } else if nbt_skip(&data, &mut pos, field_tag, 1).is_none() {
                        break;
                    }
                }
                if !display_name.is_empty() || !ip.is_empty() {
                    servers.push((display_name, ip));
                }
            }
        } else if nbt_skip(&data, &mut pos, tag, 0).is_none() {
            break;
        }
    }
    servers
}

pub fn load_instance_at(path: &str) -> Option<Instance> {
    let dir = PathBuf::from(path);
    let name = dir.file_name()?.to_str()?.to_string();
    let root = dir.parent().unwrap_or(Path::new("."));
    load_instance(root, &dir, &name)
}

fn update_instance_file(
    dir: &Path,
    mutate: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>) -> Result<(), String>,
) -> Result<(), String> {
    let file = dir.join("instance.cub");
    let content = std::fs::read_to_string(&file).map_err(|error| error.to_string())?;
    let mut value: serde_json::Value =
        serde_json::from_str(&content).map_err(|error| error.to_string())?;
    let Some(object) = value.as_object_mut() else {
        return Err("instance.cub inválido".to_string());
    };
    mutate(object)?;
    let serialized = serde_json::to_vec_pretty(&value).map_err(|error| error.to_string())?;
    let temp = dir.join("instance.cub.tmp");
    std::fs::write(&temp, serialized).map_err(|error| error.to_string())?;
    std::fs::rename(&temp, &file).map_err(|error| error.to_string())?;
    Ok(())
}

pub fn set_instance_pinned(path: &str, pinned: bool) -> Result<Instance, String> {
    let dir = PathBuf::from(path);
    update_instance_file(&dir, |object| {
        object.insert("pinned".to_string(), serde_json::Value::Bool(pinned));
        Ok(())
    })?;
    let name = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Ruta de instancia inválida".to_string())?
        .to_string();
    let root = dir.parent().unwrap_or(Path::new("."));
    load_instance(root, &dir, &name).ok_or_else(|| "No se pudo recargar la instancia".to_string())
}

pub fn rename_instance(path: &str, new_name: &str) -> Result<Instance, String> {
    let new_name = new_name.trim().to_string();
    validate_instance_name(&new_name).map_err(str::to_string)?;
    let old_dir = PathBuf::from(path);
    let parent = old_dir
        .parent()
        .ok_or_else(|| "Ruta de instancia inválida".to_string())?
        .to_path_buf();
    let new_dir = parent.join(&new_name);
    if new_dir.exists() && new_dir != old_dir {
        return Err("Ya existe una instancia con ese nombre".to_string());
    }
    if old_dir != new_dir {
        std::fs::rename(&old_dir, &new_dir).map_err(|error| error.to_string())?;
    }
    if let Err(error) = update_instance_file(&new_dir, |object| {
        object.insert(
            "name".to_string(),
            serde_json::Value::String(new_name.clone()),
        );
        Ok(())
    }) {
        if old_dir != new_dir {
            let _ = std::fs::rename(&new_dir, &old_dir);
        }
        return Err(error);
    }
    load_instance(&parent, &new_dir, &new_name)
        .ok_or_else(|| "No se pudo recargar la instancia".to_string())
}

pub fn set_instance_icon(path: &str, icon: Option<&str>) -> Result<Instance, String> {
    let dir = PathBuf::from(path);
    update_instance_file(&dir, |object| {
        match icon {
            Some(icon) => {
                object.insert(
                    "icon".to_string(),
                    serde_json::Value::String(icon.to_string()),
                );
            }
            None => {
                object.insert("icon".to_string(), serde_json::Value::Null);
            }
        }
        Ok(())
    })?;
    let name = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Ruta de instancia inválida".to_string())?
        .to_string();
    let root = dir.parent().unwrap_or(Path::new("."));
    load_instance(root, &dir, &name).ok_or_else(|| "No se pudo recargar la instancia".to_string())
}

pub fn upload_instance_icon(path: &str, source: &str) -> Result<Instance, String> {
    let dir = PathBuf::from(path);
    let source = PathBuf::from(source);
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("png")
        .to_lowercase();
    let file_name = format!("icon.{extension}");
    std::fs::copy(&source, dir.join(&file_name)).map_err(|error| error.to_string())?;
    set_instance_icon(path, Some(&file_name))
}

pub fn update_instance(
    path: &str,
    new_name: Option<String>,
    new_version: Option<String>,
    new_icon: Option<Option<String>>,
    new_overrides: Option<InstOverrides>,
) -> Result<Instance, String> {
    if let Some(version) = &new_version {
        zellkern::path_security::validate_version(version).map_err(|error| error.to_string())?;
    }
    let old_dir = PathBuf::from(path);
    let parent = old_dir
        .parent()
        .ok_or_else(|| "Ruta de instancia inválida".to_string())?
        .to_path_buf();
    let old_name = old_dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Ruta de instancia inválida".to_string())?
        .to_string();
    let has_new_name = new_name.is_some();
    let target_name = match new_name {
        Some(name) => {
            let trimmed = name.trim().to_string();
            validate_instance_name(&trimmed).map_err(str::to_string)?;
            if trimmed != old_name {
                let new_dir = parent.join(&trimmed);
                if new_dir.exists() && new_dir != old_dir {
                    return Err("Ya existe una instancia con ese nombre".to_string());
                }
                std::fs::rename(&old_dir, &new_dir).map_err(|error| error.to_string())?;
            }
            trimmed
        }
        None => old_name,
    };
    let dir = parent.join(&target_name);
    let renamed = dir != old_dir;
    let result = update_instance_file(&dir, |object| {
        if has_new_name {
            object.insert(
                "name".to_string(),
                serde_json::Value::String(target_name.clone()),
            );
        }
        if let Some(version) = new_version {
            object.insert("version".to_string(), serde_json::Value::String(version));
        }
        if let Some(icon) = new_icon {
            let value = match icon {
                Some(icon) => serde_json::Value::String(icon),
                None => serde_json::Value::Null,
            };
            object.insert("icon".to_string(), value);
        }
        let overrides = match new_overrides {
            Some(overrides) => {
                serde_json::to_value(overrides).map_err(|error| error.to_string())?
            }
            None => serde_json::Value::Null,
        };
        object.insert("overrides".to_string(), overrides);
        Ok(())
    });
    if let Err(error) = result {
        if renamed {
            let _ = std::fs::rename(&dir, &old_dir);
        }
        return Err(error);
    }
    load_instance(&parent, &dir, &target_name)
        .ok_or_else(|| "No se pudo recargar la instancia".to_string())
}

pub fn set_instance_options_profile(
    path: &str,
    profile_id: Option<&str>,
    auto_apply: bool,
) -> Result<Instance, String> {
    let dir = PathBuf::from(path);
    update_instance_file(&dir, |object| {
        let value = match profile_id {
            Some(id) => serde_json::Value::String(id.to_string()),
            None => serde_json::Value::Null,
        };
        object.insert("options_profile_id".to_string(), value);
        object.insert(
            "auto_apply_options".to_string(),
            serde_json::Value::Bool(auto_apply),
        );
        Ok(())
    })?;
    let name = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Ruta de instancia inválida".to_string())?
        .to_string();
    let root = dir.parent().unwrap_or(Path::new("."));
    load_instance(root, &dir, &name).ok_or_else(|| "No se pudo recargar la instancia".to_string())
}

pub fn set_instance_playtime(path: &str, seconds: u64) -> Result<(), String> {
    update_instance_file(Path::new(path), |object| {
        object.insert(
            "playtime_seconds".to_string(),
            serde_json::Value::from(seconds),
        );
        Ok(())
    })
}

fn copy_dir_all(source: &Path, destination: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destination).map_err(|error| error.to_string())?;
    for entry in std::fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), target).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

pub fn duplicate_instance(path: &str, new_name: &str) -> Result<Instance, String> {
    let new_name = new_name.trim().to_string();
    validate_instance_name(&new_name).map_err(str::to_string)?;
    let source_dir = PathBuf::from(path);
    let parent = source_dir
        .parent()
        .ok_or_else(|| "Ruta de instancia inválida".to_string())?
        .to_path_buf();
    let new_dir = parent.join(&new_name);
    if new_dir.exists() {
        return Err("Ya existe una instancia con ese nombre".to_string());
    }
    copy_dir_all(&source_dir, &new_dir)?;
    let uuid = uuid::Uuid::new_v4().to_string();
    if let Err(error) = update_instance_file(&new_dir, |object| {
        object.insert(
            "name".to_string(),
            serde_json::Value::String(new_name.clone()),
        );
        object.insert("uuid".to_string(), serde_json::Value::String(uuid.clone()));
        object.insert("pinned".to_string(), serde_json::Value::Bool(false));
        Ok(())
    }) {
        let _ = std::fs::remove_dir_all(&new_dir);
        return Err(error);
    }
    load_instance(&parent, &new_dir, &new_name)
        .ok_or_else(|| "No se pudo recargar la instancia".to_string())
}

fn add_zip_dir(
    zip: &mut zip::ZipWriter<std::fs::File>,
    base: &Path,
    current: &Path,
) -> Result<(), String> {
    use std::io::Write;
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for entry in std::fs::read_dir(current).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let relative = path
            .strip_prefix(base)
            .map_err(|error| error.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if file_type.is_dir() {
            zip.add_directory(format!("{relative}/"), options)
                .map_err(|error| error.to_string())?;
            add_zip_dir(zip, base, &path)?;
        } else if file_type.is_file() {
            zip.start_file(relative, options)
                .map_err(|error| error.to_string())?;
            let mut file = std::fs::File::open(&path).map_err(|error| error.to_string())?;
            std::io::copy(&mut file, zip).map_err(|error| error.to_string())?;
            zip.flush().map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

pub fn export_instance_zip(path: &str, destination: &str) -> Result<(), String> {
    let source_dir = PathBuf::from(path);
    let destination = PathBuf::from(destination);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let file = std::fs::File::create(&destination).map_err(|error| error.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    add_zip_dir(&mut zip, &source_dir, &source_dir)?;
    zip.finish().map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_settings(home: &Path) {
        std::fs::create_dir_all(home.join("settings")).unwrap();
        std::fs::write(home.join("settings").join("settings.cub"), "{}").unwrap();
    }

    #[test]
    fn migrate_moves_whole_dir_when_home_has_no_settings() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("install").join(".cubic");
        let home = root.path().join("user").join(".cubic");
        write_settings(&legacy);
        migrate_legacy_data(&home, &[legacy.clone()]);
        assert!(home.join("settings").join("settings.cub").is_file());
        assert!(!legacy.exists());
    }

    #[test]
    fn migrate_finds_installer_finish_dir_and_respects_existing_home() {
        let root = tempfile::tempdir().unwrap();
        let exe_dir = root.path().join("install");
        let legacy = exe_dir
            .join("resources")
            .join("assets")
            .join("i18n")
            .join(".cubic");
        write_settings(&legacy);

        let home = root.path().join("user").join(".cubic");
        migrate_legacy_data(&home, &[legacy.clone()]);
        assert!(home.join("settings").join("settings.cub").is_file());
        assert!(!legacy.exists());

        let other = root.path().join("other").join(".cubic");
        write_settings(&other);
        std::fs::write(
            other.join("settings").join("settings.cub"),
            r#"{"keep":true}"#,
        )
        .unwrap();
        let stale = exe_dir.join(".cubic");
        write_settings(&stale);
        migrate_legacy_data(&other, &[stale.clone()]);
        assert_eq!(
            std::fs::read_to_string(other.join("settings").join("settings.cub")).unwrap(),
            r#"{"keep":true}"#
        );
        assert!(stale.exists());
    }

    #[test]
    fn migrate_rescues_instances_when_home_already_has_settings() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("install").join(".cubic");
        let home = root.path().join("user").join(".cubic");
        write_settings(&legacy);
        write_settings(&home);
        std::fs::create_dir_all(legacy.join("instances").join("inst-1")).unwrap();
        std::fs::write(
            legacy.join("instances").join("inst-1").join("instance.cub"),
            "{}",
        )
        .unwrap();
        migrate_legacy_data(&home, &[legacy.clone()]);
        assert!(
            home.join("instances")
                .join("inst-1")
                .join("instance.cub")
                .is_file()
        );
        assert!(!legacy.join("instances").exists());
    }

    #[test]
    fn migrate_noops_when_home_is_complete() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("install").join(".cubic");
        let home = root.path().join("user").join(".cubic");
        write_settings(&legacy);
        write_settings(&home);
        std::fs::create_dir_all(legacy.join("instances")).unwrap();
        std::fs::create_dir_all(home.join("instances").join("inst-home")).unwrap();
        migrate_legacy_data(&home, &[legacy.clone()]);
        assert!(legacy.join("instances").is_dir());
        assert!(home.join("instances").join("inst-home").is_dir());
    }

    fn write_png(path: &Path, width: u32, height: u32) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let image = image::DynamicImage::ImageRgba8(image::RgbaImage::new(width, height));
        image
            .write_to(
                &mut std::io::BufWriter::new(std::fs::File::create(path).unwrap()),
                image::ImageFormat::Png,
            )
            .unwrap();
    }

    #[test]
    fn load_screenshot_accepts_valid_png_inside_dir() {
        let root = tempfile::tempdir().unwrap();
        let instance = root.path().join("inst");
        write_png(&instance.join("screenshots").join("shot.png"), 8, 4);
        let image = load_screenshot(instance.to_str().unwrap(), "shot.png").unwrap();
        let size = image.size(0);
        assert_eq!(size.width.0.max(0) as u32, 8);
        assert_eq!(size.height.0.max(0) as u32, 4);
    }

    #[test]
    fn load_screenshot_rejects_traversal_and_wrong_format() {
        let root = tempfile::tempdir().unwrap();
        let instance = root.path().join("inst");
        write_png(&instance.join("secret.png"), 4, 4);
        assert!(load_screenshot(instance.to_str().unwrap(), "../secret.png").is_err());
        let shots = instance.join("screenshots");
        std::fs::create_dir_all(&shots).unwrap();
        std::fs::write(shots.join("fake.png"), b"no soy una imagen").unwrap();
        assert!(load_screenshot(instance.to_str().unwrap(), "fake.png").is_err());
    }

    #[test]
    fn load_screenshot_rejects_huge_declared_dimensions() {
        let root = tempfile::tempdir().unwrap();
        let instance = root.path().join("inst");
        let shots = instance.join("screenshots");
        std::fs::create_dir_all(&shots).unwrap();
        // IHDR válido en cabecera pero sin cuerpo: el límite de píxeles
        // tiene que cortar antes de intentar decodificar.
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&100_000u32.to_be_bytes());
        bytes.extend_from_slice(&100_000u32.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        std::fs::write(shots.join("bomb.png"), bytes).unwrap();
        assert!(load_screenshot(instance.to_str().unwrap(), "bomb.png").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn load_screenshot_rejects_symlink_escaping_dir() {
        let root = tempfile::tempdir().unwrap();
        let instance = root.path().join("inst");
        write_png(&root.path().join("outside.png"), 4, 4);
        let shots = instance.join("screenshots");
        std::fs::create_dir_all(&shots).unwrap();
        std::os::unix::fs::symlink(root.path().join("outside.png"), shots.join("link.png"))
            .unwrap();
        assert!(load_screenshot(instance.to_str().unwrap(), "link.png").is_err());
    }
}
