use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::instances::cubic_home;

const STORE_FILE: &str = "options_profiles.cub";
const MAX_CONTENT_BYTES: usize = 1024 * 1024;
const MAX_NAME_LEN: usize = 48;
const MAX_TIMESTAMPED_BACKUPS: usize = 5;

static STORE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct OptionsProfile {
    pub id: String,
    pub name: String,
    pub content: String,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct StoreFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    profiles: Vec<OptionsProfile>,
}

impl Default for StoreFile {
    fn default() -> Self {
        Self {
            version: default_version(),
            profiles: Vec::new(),
        }
    }
}

fn default_version() -> u32 {
    1
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn store_path() -> PathBuf {
    cubic_home().join("settings").join(STORE_FILE)
}

pub fn backup_root() -> PathBuf {
    cubic_home().join("settings").join("options-backups")
}

fn lock_store() -> std::sync::MutexGuard<'static, ()> {
    STORE_LOCK.lock().unwrap_or_else(|error| error.into_inner())
}

impl StoreFile {
    fn load_from(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        match serde_json::from_slice::<Self>(&bytes) {
            Ok(store) => store,
            Err(_) => {
                let _ = std::fs::copy(path, path.with_extension("cub.bak"));
                Self::default()
            }
        }
    }

    fn persist_to(&self, path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|error| error.to_string())?;
        write_atomic(path, &bytes)
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Falta el directorio de ajustes".to_string())?;
    std::fs::create_dir_all(parent).map_err(|error| {
        format!(
            "No se pudo crear el directorio {}: {error}",
            parent.display()
        )
    })?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    temp.write_all(bytes).map_err(|error| error.to_string())?;
    temp.flush().map_err(|error| error.to_string())?;
    temp.persist(path).map_err(|error| error.to_string())?;
    Ok(())
}

fn validate_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("El nombre del perfil no puede estar vacío".to_string());
    }
    if trimmed.chars().count() > MAX_NAME_LEN {
        return Err(format!(
            "El nombre del perfil no puede superar {MAX_NAME_LEN} caracteres"
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err("El nombre del perfil contiene caracteres no permitidos".to_string());
    }
    Ok(())
}

fn validate_content(content: &str) -> Result<(), String> {
    if content.len() > MAX_CONTENT_BYTES {
        return Err(format!(
            "El options.txt supera el tamaño máximo de {} MiB",
            MAX_CONTENT_BYTES / (1024 * 1024)
        ));
    }
    Ok(())
}

pub fn list_options_profiles() -> Vec<OptionsProfile> {
    let _guard = lock_store();
    StoreFile::load_from(&store_path()).profiles
}

pub fn get_options_profile(id: &str) -> Option<OptionsProfile> {
    let _guard = lock_store();
    StoreFile::load_from(&store_path())
        .profiles
        .into_iter()
        .find(|profile| profile.id == id)
}

pub fn create_options_profile(name: &str, content: &str) -> Result<OptionsProfile, String> {
    validate_name(name)?;
    validate_content(content)?;
    let now = now_secs();
    let profile = OptionsProfile {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.trim().to_string(),
        content: content.to_string(),
        created_at: now,
        updated_at: now,
    };
    let _guard = lock_store();
    let path = store_path();
    let mut store = StoreFile::load_from(&path);
    store.profiles.push(profile.clone());
    store.persist_to(&path)?;
    Ok(profile)
}

pub fn update_options_profile(
    id: &str,
    name: &str,
    content: &str,
) -> Result<OptionsProfile, String> {
    validate_name(name)?;
    validate_content(content)?;
    let _guard = lock_store();
    let path = store_path();
    let mut store = StoreFile::load_from(&path);
    let profile = store
        .profiles
        .iter_mut()
        .find(|profile| profile.id == id)
        .ok_or_else(|| "Perfil no encontrado".to_string())?;
    profile.name = name.trim().to_string();
    profile.content = content.to_string();
    profile.updated_at = now_secs();
    let updated = profile.clone();
    store.persist_to(&path)?;
    Ok(updated)
}

pub fn delete_options_profile(id: &str) -> Result<(), String> {
    let _guard = lock_store();
    let path = store_path();
    let mut store = StoreFile::load_from(&path);
    let before = store.profiles.len();
    store.profiles.retain(|profile| profile.id != id);
    if store.profiles.len() == before {
        return Err("Perfil no encontrado".to_string());
    }
    store.persist_to(&path)?;
    Ok(())
}

pub fn import_options_profile_from_file(
    file_path: &str,
    name: &str,
) -> Result<OptionsProfile, String> {
    let content = std::fs::read_to_string(file_path)
        .map_err(|error| format!("No se pudo leer el archivo: {error}"))?;
    let name = if name.trim().is_empty() {
        Path::new(file_path)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("options")
            .to_string()
    } else {
        name.to_string()
    };
    create_options_profile(&name, &content)
}

pub fn create_options_profile_from_instance(
    instance_path: &str,
    name: &str,
) -> Result<OptionsProfile, String> {
    let content = std::fs::read_to_string(Path::new(instance_path).join("options.txt"))
        .map_err(|_| "Esta instancia todavía no tiene un options.txt".to_string())?;
    create_options_profile(name, &content)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupMode {
    None,
    Rolling,
    Timestamped,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ApplyOutcome {
    pub changed: bool,
    pub backup: Option<String>,
}

pub fn apply_options_profile(
    instance_path: &str,
    instance_uuid: &str,
    profile_id: &str,
    overwrite: bool,
) -> Result<ApplyOutcome, String> {
    let profile =
        get_options_profile(profile_id).ok_or_else(|| "Perfil no encontrado".to_string())?;
    validate_content(&profile.content)?;
    let instance_dir = Path::new(instance_path);
    if !overwrite && instance_dir.join("options.txt").exists() {
        return Err("INST_OPTIONS_EXISTS".to_string());
    }
    let backup_root = backup_root();
    apply_to_instance(
        instance_dir,
        instance_uuid,
        &profile.content,
        BackupMode::Timestamped,
        &backup_root,
    )
}

pub fn apply_to_instance(
    instance_dir: &Path,
    instance_key: &str,
    content: &str,
    mode: BackupMode,
    backup_root: &Path,
) -> Result<ApplyOutcome, String> {
    validate_content(content)?;
    let target = instance_dir.join("options.txt");
    let existing = std::fs::read_to_string(&target).ok();
    if existing.as_deref() == Some(content) {
        return Ok(ApplyOutcome {
            changed: false,
            backup: None,
        });
    }

    let backup = if existing.is_some() && mode != BackupMode::None {
        create_backup(&target, instance_key, mode, backup_root)?
    } else {
        None
    };

    write_atomic(&target, content.as_bytes())?;
    Ok(ApplyOutcome {
        changed: true,
        backup,
    })
}

fn sanitize_key(key: &str) -> String {
    let cleaned: String = key
        .chars()
        .filter(|character| {
            character.is_ascii_alphanumeric() || *character == '-' || *character == '_'
        })
        .collect();
    if cleaned.is_empty() {
        "unknown".to_string()
    } else {
        cleaned
    }
}

fn create_backup(
    target: &Path,
    instance_key: &str,
    mode: BackupMode,
    backup_root: &Path,
) -> Result<Option<String>, String> {
    let dir = backup_root.join(sanitize_key(instance_key));
    std::fs::create_dir_all(&dir).map_err(|error| {
        format!(
            "No se pudo crear el directorio de respaldos {}: {error}",
            dir.display()
        )
    })?;
    let filename = match mode {
        BackupMode::None => return Ok(None),
        BackupMode::Rolling => "options.txt.bak".to_string(),
        BackupMode::Timestamped => format!("options-{}.txt", now_secs()),
    };
    let dest = dir.join(filename);
    std::fs::copy(target, &dest).map_err(|error| {
        format!(
            "No se pudo respaldar options.txt en {}: {error}",
            dest.display()
        )
    })?;
    if mode == BackupMode::Timestamped {
        prune_backups(&dir, MAX_TIMESTAMPED_BACKUPS);
    }
    Ok(Some(dest.to_string_lossy().to_string()))
}

fn prune_backups(dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort();
    let remove_count = files.len() - keep;
    for path in files.into_iter().take(remove_count) {
        let _ = std::fs::remove_file(path);
    }
}
