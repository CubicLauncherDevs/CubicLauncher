use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceIcon {
    Asset(String),
    File(PathBuf),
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
}

impl Default for ActiveUser {
    fn default() -> Self {
        Self {
            username: "Steve".to_string(),
            status: "No Premium".to_string(),
            premium: false,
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
}

pub fn cubic_home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
        .join(".cubic")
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
    let path = cubic_home().join("settings").join("settings.cub");
    let mut values = std::collections::HashMap::new();
    let Ok(content) = std::fs::read_to_string(path) else {
        return values;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&content) else {
        return values;
    };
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
    let path = cubic_home().join("settings").join("settings.cub");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str::<serde_json::Value>(&content).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::Value::Object(Default::default()))
}

pub fn save_setting_value(key: &str, setting: serde_json::Value) {
    let path = cubic_home().join("settings").join("settings.cub");
    let mut value = load_settings_document();
    let Some(object) = value.as_object_mut() else {
        return;
    };
    object.insert(key.to_string(), setting);
    if let Ok(serialized) = serde_json::to_string_pretty(&value) {
        let temp = path.with_extension("cub.tmp");
        if std::fs::write(&temp, serialized).is_ok() {
            let _ = std::fs::rename(temp, path);
        }
    }
}

pub fn save_setting_bool(key: &str, flag: bool) {
    save_setting_value(key, serde_json::Value::Bool(flag));
}

pub fn save_sidebar_prefs(prefs: &SidebarPrefs) {
    let path = cubic_home().join("settings").join("ui-state.json");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(serialized) = serde_json::to_string_pretty(prefs) {
        let temp = path.with_extension("json.tmp");
        if std::fs::write(&temp, serialized).is_ok() {
            let _ = std::fs::rename(temp, path);
        }
    }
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
    if let Err(error) = open::that(&path) {
        eprintln!("No se pudo abrir el directorio {}: {error}", path.display());
    }
}
