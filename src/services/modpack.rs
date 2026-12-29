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

pub(crate) fn valid_relative(relative: &str) -> bool {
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

struct ArchiveData {
    state: PackState,
    curseforge_files: Vec<(u32, u32)>,
    overrides: BTreeMap<String, PackFile>,
}

fn archive_data(path: &Path) -> Result<ArchiveData, String> {
    let mut archive = zip::ZipArchive::new(File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mrpack = archive
        .file_names()
        .filter_map(|name| name.ok())
        .any(|n| n == "modrinth.index.json");
    let mut files = BTreeMap::new();
    let mut curseforge_files = Vec::new();
    let (name, version, author, game_version, overrides_prefix) = if mrpack {
        let metadata = cubrinth::mrpack::parse_mrpack(path).map_err(|e| e.to_string())?;
        let json: serde_json::Value = serde_json::from_reader(
            archive
                .by_name("modrinth.index.json")
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let entries: Vec<IndexFile> =
            serde_json::from_value(json["files"].clone()).map_err(|e| e.to_string())?;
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
        (
            metadata.name,
            metadata.version_id,
            metadata.author,
            metadata.game_version,
            "overrides/".to_string(),
        )
    } else {
        let metadata = super::curseforge_modpack::parse_curseforge_modpack(path)?;
        let manifest: super::curseforge_modpack::CurseForgeModpackManifest =
            serde_json::from_reader(
                archive
                    .by_name("manifest.json")
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        valid_path(&manifest.overrides)?;
        curseforge_files = manifest
            .files
            .into_iter()
            .filter(|file| file.required)
            .map(|file| (file.project_id, file.file_id))
            .collect();
        (
            metadata.name,
            metadata.version,
            Some(manifest.author).filter(|author| !author.trim().is_empty()),
            metadata.game_version,
            format!("{}/", manifest.overrides),
        )
    };
    let game_version = game_version
        .ok_or("El pack no indica una versión de Minecraft")?
        .to_version_id();
    let mut overrides = BTreeMap::new();
    // Client overrides always win, regardless of archive entry order.
    for prefix in [
        overrides_prefix.as_str(),
        if mrpack { "client-overrides/" } else { "" },
    ] {
        if prefix.is_empty() {
            continue;
        }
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
            overrides.insert(
                relative,
                PackFile {
                    sha1: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
                    downloads: vec![],
                    size,
                },
            );
        }
    }
    Ok(ArchiveData {
        state: PackState {
            schema_version: 1,
            source: "local".into(),
            project_id: None,
            version_id: None,
            name,
            author,
            icon_url: None,
            version,
            game_version,
            locked: true,
            files,
            identities: BTreeMap::new(),
            needs_inventory: false,
        },
        curseforge_files,
        overrides,
    })
}

pub async fn inspect_archive(path: &Path) -> Result<PackState, String> {
    let path = path.to_path_buf();
    let mut data = tokio::task::spawn_blocking(move || archive_data(&path))
        .await
        .map_err(|e| e.to_string())??;
    if !data.curseforge_files.is_empty() {
        let api_key = super::curseforge::resolve_api_key(None)?;
        let mut file_ids: Vec<u32> = data
            .curseforge_files
            .iter()
            .map(|(_, file_id)| *file_id)
            .collect();
        file_ids.sort_unstable();
        file_ids.dedup();
        let mut project_ids: Vec<u32> = data
            .curseforge_files
            .iter()
            .map(|(project_id, _)| *project_id)
            .collect();
        project_ids.sort_unstable();
        project_ids.dedup();
        let files = super::curseforge::get_mod_files_by_ids(&file_ids, &api_key).await?;
        let classes = super::curseforge::get_project_classes(&project_ids, &api_key).await?;
        for (project_id, file_id) in &data.curseforge_files {
            let file = files
                .iter()
                .find(|file| file.id == u64::from(*file_id))
                .ok_or_else(|| format!("Archivo CurseForge no disponible: {file_id}"))?;
            let folder = match classes.get(project_id).copied() {
                Some(super::curseforge::RESOURCE_PACKS_CLASS_ID) => "resourcepacks",
                Some(super::curseforge::SHADERS_CLASS_ID) => "shaderpacks",
                _ => "mods",
            };
            let relative = format!("{folder}/{}", file.file_name);
            valid_path(&relative)?;
            data.state.files.insert(
                relative,
                PackFile {
                    sha1: file
                        .hashes
                        .iter()
                        .find(|hash| hash.algo == 1)
                        .map(|hash| hash.value.clone())
                        .unwrap_or_default(),
                    downloads: vec![super::curseforge::curseforge_cdn_url(
                        file.id,
                        &file.file_name,
                    )],
                    size: file.file_length,
                },
            );
        }
    }
    data.state.files.extend(data.overrides);
    Ok(data.state)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn curseforge_archive_inventory_reads_manifest_overrides_and_loader() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("pack.zip");
        let mut archive = zip::ZipWriter::new(File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        archive.start_file("manifest.json", options).unwrap();
        serde_json::to_writer(
            &mut archive,
            &serde_json::json!({
                "manifestType": "minecraftModpack", "manifestVersion": 1,
                "name": "Pack", "version": "2.0", "author": "Author",
                "description": "Summary", "files": [],
                "overrides": "overrides",
                "minecraft": {
                    "version": "1.21.1",
                    "modLoaders": [{"id": "neoforge-21.1.0", "primary": true}]
                }
            }),
        )
        .unwrap();
        archive
            .start_file("overrides/config/settings.txt", options)
            .unwrap();
        archive.write_all(b"settings").unwrap();
        archive.finish().unwrap();

        let state = inspect_archive(&path).await.unwrap();
        assert_eq!(state.source, "local");
        assert_eq!(state.name, "Pack");
        assert_eq!(state.version, "2.0");
        assert_eq!(state.author.as_deref(), Some("Author"));
        assert_eq!(state.game_version, "1.21.1-neoforge-21.1.0");
        assert!(state.locked);
        assert!(!state.needs_inventory);
        assert_eq!(state.files.len(), 1);
        let expected: String = Sha1::digest(b"settings")
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(state.files["config/settings.txt"].sha1, expected);
        assert!(state.files["config/settings.txt"].downloads.is_empty());
    }
}
