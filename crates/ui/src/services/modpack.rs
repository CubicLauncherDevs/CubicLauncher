use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

pub const STATE_FILE: &str = "modpack.cub.json";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackFile {
    pub sha1: String,
    #[serde(default)]
    pub downloads: Vec<String>,
    pub size: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackState {
    pub schema_version: u32,
    pub source: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    pub version: String,
    pub game_version: String,
    pub locked: bool,
    pub files: BTreeMap<String, PackFile>,
    #[serde(default)]
    pub identities: BTreeMap<String, std::collections::BTreeSet<String>>,
    #[serde(default)]
    pub needs_inventory: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct PackSummary {
    pub schema_version: u32,
    pub source: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    pub version: String,
    pub game_version: String,
    pub locked: bool,
    pub needs_inventory: bool,
}

impl PackState {
    pub fn summary(&self) -> PackSummary {
        PackSummary {
            schema_version: self.schema_version,
            source: self.source.clone(),
            project_id: self.project_id.clone(),
            version_id: self.version_id.clone(),
            name: self.name.clone(),
            author: self.author.clone(),
            icon_url: self.icon_url.clone(),
            version: self.version.clone(),
            game_version: self.game_version.clone(),
            locked: self.locked,
            needs_inventory: self.needs_inventory,
        }
    }
}

fn valid_relative(relative: &str) -> bool {
    !relative.is_empty()
        && !relative.contains('\\')
        && relative
            .split('/')
            .all(|part| zellkern::path_security::validate_component(part).is_ok())
}

pub fn valid_path(relative: &str) -> Result<(), String> {
    if !valid_relative(relative) {
        return Err(format!("Ruta de modpack inválida: {relative}"));
    }
    if relative.split('/').any(|p| {
        let p = p.to_ascii_lowercase();
        p.ends_with(".crep")
            || p.starts_with(".modpack-")
            || matches!(
                p.as_str(),
                "instance.cub"
                    | "upstream.json"
                    | "modpack.cub.json"
                    | ".git"
                    | "cubic-jar"
                    | "cubic-jar-cache"
            )
    }) {
        return Err(format!(
            "El modpack contiene metadatos reservados: {relative}"
        ));
    }
    Ok(())
}

pub fn checked_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    valid_path(relative)?;
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!("Enlace no permitido: {relative}"));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(path)
}

pub(crate) fn compute_file_sha1(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha1::new();
    let mut buffer = [0u8; 65536];
    loop {
        let read = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub fn load(root: &Path) -> Result<Option<PackState>, String> {
    let path = root.join(STATE_FILE);
    match fs::read(&path) {
        Ok(bytes) => {
            let state: PackState = serde_json::from_slice(&bytes)
                .map_err(|e| format!("No se puede leer el registro del modpack: {e}"))?;
            if state.schema_version != 1 {
                return Err("Versión de registro de modpack no compatible".into());
            }
            for relative in state.files.keys() {
                valid_path(relative)?;
            }
            Ok(Some(state))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => legacy(root),
        Err(e) => Err(e.to_string()),
    }
}

fn legacy(root: &Path) -> Result<Option<PackState>, String> {
    let bytes = match fs::read(root.join("upstream.json")) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let upstream: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let source = match upstream["type"].as_str() {
        Some("modrinth-modpack") => "modrinth",
        Some("curseforge-modpack") => "curseforge",
        _ => return Ok(None),
    };
    let id = |key: &str| {
        upstream.get(key).and_then(|v| {
            v.as_str()
                .map(str::to_owned)
                .or_else(|| v.as_u64().map(|v| v.to_string()))
        })
    };
    Ok(Some(PackState {
        schema_version: 1,
        source: source.into(),
        project_id: id("projectId"),
        version_id: id(if source == "modrinth" {
            "versionId"
        } else {
            "fileId"
        }),
        name: root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        version: String::new(),
        author: None,
        icon_url: None,
        game_version: String::new(),
        locked: true,
        files: BTreeMap::new(),
        identities: BTreeMap::new(),
        needs_inventory: true,
    }))
}

pub fn save(root: &Path, state: &PackState) -> Result<(), String> {
    let mut temp = tempfile::NamedTempFile::new_in(root).map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(&mut temp, state).map_err(|e| e.to_string())?;
    temp.flush().map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(root.join(STATE_FILE))
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn read_state(root: &Path) -> Result<Option<PackState>, String> {
    let root = root.to_path_buf();
    tokio::task::spawn_blocking(move || load(&root))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexFile {
    path: String,
    hashes: BTreeMap<String, String>,
    downloads: Vec<String>,
    file_size: u64,
    env: Option<BTreeMap<String, String>>,
}

fn archive_data(path: &Path) -> Result<PackState, String> {
    let mut archive = zip::ZipArchive::new(File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if !archive
        .file_names()
        .filter_map(|name| name.ok())
        .any(|n| n == "modrinth.index.json")
    {
        return Err("El archivo no es un modpack de Modrinth (.mrpack)".into());
    }
    let metadata = cubrinth::mrpack::parse_mrpack(path).map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_reader(
        archive
            .by_name("modrinth.index.json")
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let entries: Vec<IndexFile> =
        serde_json::from_value(json["files"].clone()).map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    for entry in entries {
        valid_path(&entry.path)?;
        if entry
            .env
            .as_ref()
            .and_then(|e| e.get("client"))
            .is_some_and(|e| e == "unsupported")
        {
            continue;
        }
        if entry.downloads.is_empty() {
            return Err(format!("Archivo sin descarga: {}", entry.path));
        }
        files.insert(
            entry.path,
            PackFile {
                sha1: entry.hashes.get("sha1").cloned().unwrap_or_default(),
                downloads: entry.downloads,
                size: entry.file_size,
            },
        );
    }
    let game_version = metadata
        .game_version
        .ok_or("El pack no indica una versión de Minecraft")?
        .to_version_id();
    // Client overrides always win, regardless of archive entry order.
    for prefix in ["overrides/", "client-overrides/"] {
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
            let name = entry.name().map_err(|e| e.to_string())?;
            let Some(relative) = name.strip_prefix(prefix).map(str::to_owned) else {
                continue;
            };
            if entry.is_dir() {
                continue;
            }
            valid_path(&relative)?;
            let mut hash = Sha1::new();
            let mut buffer = [0u8; 65536];
            let mut size = 0;
            loop {
                let n = entry.read(&mut buffer).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                hash.update(&buffer[..n]);
                size += n as u64;
            }
            files.insert(
                relative,
                PackFile {
                    sha1: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
                    downloads: vec![],
                    size,
                },
            );
        }
    }
    Ok(PackState {
        schema_version: 1,
        source: "local".into(),
        project_id: None,
        version_id: None,
        name: metadata.name,
        author: metadata.author,
        icon_url: None,
        version: metadata.version_id,
        game_version,
        locked: true,
        files,
        identities: BTreeMap::new(),
        needs_inventory: false,
    })
}

pub async fn inspect_archive(path: &Path) -> Result<PackState, String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || archive_data(&path))
        .await
        .map_err(|e| e.to_string())?
}

pub(super) fn verify_files(root: &Path, state: &mut PackState) -> Result<(), String> {
    for (relative, file) in &mut state.files {
        let path = checked_path(root, relative)?;
        let hash = compute_file_sha1(&path)?;
        let size = fs::metadata(&path).map_err(|e| e.to_string())?.len();
        if (!file.sha1.is_empty() && !file.sha1.eq_ignore_ascii_case(&hash)) || file.size != size {
            return Err(format!(
                "El archivo del pack no coincide con su manifiesto: {relative}"
            ));
        }
        file.sha1 = hash;
        if relative.starts_with("mods/") {
            state
                .identities
                .insert(relative.clone(), super::modpack_update::mod_ids(&path));
        }
    }
    Ok(())
}

pub async fn record_install(
    root: &Path,
    archive: &Path,
    source: &str,
    project_id: Option<String>,
    version_id: Option<String>,
    icon_url: Option<String>,
) -> Result<(), String> {
    let mut state = inspect_archive(archive).await?;
    state.source = source.into();
    state.project_id = project_id;
    state.version_id = version_id;
    state.icon_url = icon_url;
    state.locked = true;
    let root = root.to_path_buf();
    tokio::task::spawn_blocking(move || {
        verify_files(&root, &mut state)?;
        save(&root, &state)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub async fn set_locked(root: &Path, locked: bool) -> Result<PackSummary, String> {
    let root = root.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let mut state = load(&root)?.ok_or("La instancia no está basada en un modpack")?;
        state.locked = locked;
        save(&root, &state)?;
        Ok(state.summary())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub async fn restore_inventory(root: &Path) -> Result<PackSummary, String> {
    let state = read_state(root)
        .await?
        .ok_or("La instancia no está basada en un modpack")?;
    let restored = super::modpack_update::restore_legacy(root, state).await?;
    Ok(restored.summary())
}
