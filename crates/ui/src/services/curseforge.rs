use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::instances::{Instance, cubic_home, load_all_instances};
use super::versions::{create_instance, install_version};

const API_BASE: &str = "https://api.curseforge.com/v1";
const DEFAULT_API_KEY: &str = "$2a$10$v4G8m2LV2QhjUu5l.G24Ieqdp4JTEEQ6bRsZjvpa0YncCVaDaqBP6";
const USER_AGENT: &str = "CubicLauncher/27.0.1";
const MINECRAFT_GAME_ID: u32 = 432;
const MODPACKS_CLASS_ID: u32 = 4471;
const MODS_CLASS_ID: u32 = 6;
const RESOURCE_PACKS_CLASS_ID: u32 = 12;
const SHADERS_CLASS_ID: u32 = 6552;

#[derive(Clone, Debug)]
pub struct CurseForgeProject {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub summary: String,
    pub logo: Option<String>,
    pub downloads: u64,
    pub icon_image: Option<std::sync::Arc<gpui::RenderImage>>,
}

#[derive(Clone, Debug)]
pub struct CurseForgeFile {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub game_versions: Vec<String>,
    pub download_url: String,
}

#[derive(Deserialize)]
struct ProjectsResponse<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawInstallFile {
    id: u64,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    file_name: String,
    #[serde(default)]
    download_url: Option<String>,
    #[serde(default)]
    file_length: u64,
    #[serde(default)]
    hashes: Vec<RawHash>,
}

#[derive(Deserialize)]
struct RawHash {
    value: String,
    algo: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawModClass {
    id: u64,
    #[serde(default)]
    class_id: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModpackManifest {
    manifest_type: String,
    manifest_version: u32,
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    files: Vec<ModpackFile>,
    overrides: String,
    minecraft: ModpackMinecraft,
}

#[derive(Deserialize)]
struct ModpackFile {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    #[serde(default = "default_true")]
    required: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModpackMinecraft {
    version: String,
    #[serde(default)]
    mod_loaders: Vec<ModpackModLoader>,
}

#[derive(Deserialize)]
struct ModpackModLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

fn default_true() -> bool {
    true
}

fn resolve_api_key(api_key: Option<&str>) -> Result<String, String> {
    if let Some(key) = api_key.map(str::trim).filter(|key| !key.is_empty()) {
        return Ok(key.to_string());
    }
    let document = super::instances::load_settings_document();
    for field in ["curseforge_api_key", "curseforgeApiKey"] {
        if let Some(value) = document.get(field).and_then(serde_json::Value::as_str) {
            let value = value.trim();
            if !value.is_empty() {
                return Ok(value.to_string());
            }
        }
    }
    Ok(DEFAULT_API_KEY.to_string())
}

fn client() -> reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new())
        })
        .clone()
}

fn curseforge_cdn_url(file_id: u64, file_name: &str) -> String {
    let id = file_id.to_string();
    let (part1, part2) = if id.len() > 4 {
        id.split_at(4)
    } else {
        (id.as_str(), "")
    };
    let part2 = part2.trim_start_matches('0');
    let part2 = if part2.is_empty() { "0" } else { part2 };
    let encoded = urlencoding::encode(file_name).replace('+', "%20");
    if part2 == "0" {
        format!("https://edge.forgecdn.net/files/{part1}/{encoded}")
    } else {
        format!("https://edge.forgecdn.net/files/{part1}/{part2}/{encoded}")
    }
}

async fn get_json<T: DeserializeOwned>(url: &str, api_key: &str) -> Result<T, String> {
    let response = client()
        .get(url)
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let body = response.bytes().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "CurseForge API error {status}: {}",
            String::from_utf8_lossy(&body)
        ));
    }
    serde_json::from_slice(&body).map_err(|error| {
        format!(
            "No se pudo leer la respuesta de CurseForge: {error}. {}",
            String::from_utf8_lossy(&body)
                .chars()
                .take(500)
                .collect::<String>()
        )
    })
}

async fn post_json<T: DeserializeOwned>(
    url: &str,
    api_key: &str,
    body: serde_json::Value,
) -> Result<T, String> {
    let response = client()
        .post(url)
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "CurseForge API error {status}: {}",
            String::from_utf8_lossy(&bytes)
        ));
    }
    serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "No se pudo leer la respuesta de CurseForge: {error}. {}",
            String::from_utf8_lossy(&bytes)
                .chars()
                .take(500)
                .collect::<String>()
        )
    })
}

static TOP_MODPACKS: std::sync::OnceLock<std::sync::Mutex<Option<Vec<CurseForgeProject>>>> =
    std::sync::OnceLock::new();

pub async fn search_modpacks(
    query: &str,
    limit: u32,
    offset: u32,
    api_key: Option<&str>,
) -> Result<Vec<CurseForgeProject>, String> {
    let cache_top = query.trim().is_empty() && offset == 0 && limit <= 10;
    if cache_top
        && let Some(cached) = TOP_MODPACKS
            .get_or_init(|| std::sync::Mutex::new(None))
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    {
        return Ok(cached);
    }
    let api_key = resolve_api_key(api_key)?;
    let mut params = vec![
        ("gameId", MINECRAFT_GAME_ID.to_string()),
        ("classId", MODPACKS_CLASS_ID.to_string()),
        ("pageSize", limit.min(50).to_string()),
        ("index", offset.to_string()),
        ("sortField", "6".to_string()),
        ("sortOrder", "desc".to_string()),
    ];
    if !query.trim().is_empty() {
        params.push(("searchFilter", query.trim().to_string()));
    }
    let url = format!("{API_BASE}/mods/search");
    let response = client()
        .get(&url)
        .query(&params)
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let body = response.bytes().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "CurseForge API error {status}: {}",
            String::from_utf8_lossy(&body)
        ));
    }
    let value: serde_json::Value = serde_json::from_slice(&body).map_err(|error| {
        format!(
            "No se pudo leer la respuesta de CurseForge: {error}. {}",
            String::from_utf8_lossy(&body)
                .chars()
                .take(500)
                .collect::<String>()
        )
    })?;
    let results = value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|project| {
            let id = project.get("id")?.as_u64()?;
            let name = project.get("name")?.as_str()?.to_string();
            let slug = project
                .get("slug")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let summary = project
                .get("summary")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let logo = project.get("logo").and_then(|logo| {
                logo.get("url")
                    .and_then(|v| v.as_str())
                    .filter(|url| !url.trim().is_empty())
                    .or_else(|| {
                        logo.get("thumbnailUrl")
                            .and_then(|v| v.as_str())
                            .filter(|url| !url.trim().is_empty())
                    })
                    .map(str::to_string)
            });
            let downloads = project
                .get("downloadCount")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            Some(CurseForgeProject {
                id: id.to_string(),
                name,
                slug,
                summary,
                logo,
                downloads,
                icon_image: None,
            })
        })
        .collect::<Vec<_>>();
    if cache_top
        && let Ok(mut guard) = TOP_MODPACKS
            .get_or_init(|| std::sync::Mutex::new(None))
            .lock()
    {
        *guard = Some(results.clone());
    }
    Ok(results)
}

pub async fn get_project_description(
    project_id: &str,
    api_key: Option<&str>,
) -> Result<String, String> {
    let api_key = resolve_api_key(api_key)?;
    let project_id: u64 = project_id
        .parse()
        .map_err(|_| "Proyecto CurseForge inválido".to_string())?;
    let url = format!("{API_BASE}/mods/{project_id}/description");
    let value: serde_json::Value = get_json(&url, &api_key).await?;
    Ok(value["data"].as_str().unwrap_or_default().to_string())
}

pub async fn get_files(
    project_id: &str,
    api_key: Option<&str>,
) -> Result<Vec<CurseForgeFile>, String> {
    let api_key = resolve_api_key(api_key)?;
    let project_id: u64 = project_id
        .parse()
        .map_err(|_| "Proyecto CurseForge inválido".to_string())?;
    let url = format!("{API_BASE}/mods/{project_id}/files?pageSize=100&index=0");
    let value: serde_json::Value = get_json(&url, &api_key).await?;
    Ok(value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| {
            let id = file.get("id")?.as_u64()?;
            let is_available = file
                .get("isAvailable")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let is_server_pack = file
                .get("isServerPack")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if !is_available || is_server_pack {
                return None;
            }
            let display_name = file
                .get("displayName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let file_name = file
                .get("fileName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let name = if file_name.trim().is_empty() {
                display_name.clone()
            } else {
                file_name
            };
            let display_name = if display_name.trim().is_empty() {
                name.clone()
            } else {
                display_name
            };
            let download_url = file
                .get("downloadUrl")
                .and_then(|v| v.as_str())
                .filter(|url| !url.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| curseforge_cdn_url(id, &name));
            let game_versions = file
                .get("gameVersions")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            Some(CurseForgeFile {
                id: id.to_string(),
                name,
                display_name,
                game_versions,
                download_url,
            })
        })
        .collect())
}

fn infer_game_version(minecraft: &ModpackMinecraft) -> zellkern::GameVersion {
    let loader = minecraft
        .mod_loaders
        .iter()
        .find(|loader| loader.primary)
        .or_else(|| minecraft.mod_loaders.first());
    let Some(loader) = loader else {
        return zellkern::GameVersion {
            mc_version: minecraft.version.clone(),
            loader: zellkern::Loader::Vanilla,
        };
    };
    let loader_id = loader.id.to_lowercase();
    let (name, version) = if let Some(rest) = loader_id.strip_prefix("forge-") {
        ("forge", rest)
    } else if let Some(rest) = loader_id.strip_prefix("fabric-") {
        ("fabric", rest)
    } else if let Some(rest) = loader_id.strip_prefix("quilt-") {
        ("quilt", rest)
    } else if let Some(rest) = loader_id.strip_prefix("neoforge-") {
        ("neoforge", rest)
    } else {
        return zellkern::GameVersion {
            mc_version: minecraft.version.clone(),
            loader: zellkern::Loader::Vanilla,
        };
    };
    let loader = match name {
        "forge" => zellkern::Loader::Forge(version.to_string()),
        "fabric" => zellkern::Loader::Fabric(version.to_string()),
        "quilt" => zellkern::Loader::Quilt(version.to_string()),
        "neoforge" => zellkern::Loader::NeoForge(version.to_string()),
        _ => zellkern::Loader::Vanilla,
    };
    zellkern::GameVersion {
        mc_version: minecraft.version.clone(),
        loader,
    }
}

fn read_manifest(path: &Path) -> Result<ModpackManifest, String> {
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    let mut content = String::new();
    archive
        .by_name("manifest.json")
        .map_err(|_| "El modpack no contiene manifest.json".to_string())?
        .read_to_string(&mut content)
        .map_err(|error| error.to_string())?;
    let manifest: ModpackManifest =
        serde_json::from_str(&content).map_err(|error| error.to_string())?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn validate_manifest(manifest: &ModpackManifest) -> Result<(), String> {
    if manifest.manifest_type != "minecraftModpack" || manifest.manifest_version != 1 {
        return Err("Manifiesto de CurseForge no soportado".to_string());
    }
    zellkern::path_security::validate_component(&manifest.overrides)
        .map_err(|error| error.to_string())?;
    zellkern::path_security::validate_version(&manifest.minecraft.version)
        .map_err(|error| error.to_string())?;
    for loader in &manifest.minecraft.mod_loaders {
        zellkern::path_security::validate_version(&loader.id).map_err(|error| error.to_string())?;
        let lower = loader.id.to_lowercase();
        for prefix in ["forge-", "neoforge-", "fabric-", "quilt-"] {
            if let Some(version) = lower.strip_prefix(prefix) {
                zellkern::path_security::validate_version(version)
                    .map_err(|error| error.to_string())?;
            }
        }
    }
    let game = infer_game_version(&manifest.minecraft);
    zellkern::path_security::validate_version(&game.to_version_id())
        .map_err(|error| error.to_string())?;
    Ok(())
}

async fn download_archive(file: &CurseForgeFile) -> Result<PathBuf, String> {
    let file_id: u64 = file
        .id
        .parse()
        .map_err(|_| "Archivo CurseForge inválido".to_string())?;
    zellkern::path_security::validate_component(&file.name).map_err(|error| error.to_string())?;
    let url = if file.download_url.trim().is_empty() {
        curseforge_cdn_url(file_id, &file.name)
    } else {
        file.download_url.clone()
    };
    let bytes = client()
        .get(&url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?
        .bytes()
        .await
        .map_err(|error| error.to_string())?;
    let dir = cubic_home().join("cache").join("modpacks");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|error| error.to_string())?;
    let path = dir.join(format!("{}-{}", file.id, file.name));
    tokio::fs::write(&path, &bytes)
        .await
        .map_err(|error| error.to_string())?;
    Ok(path)
}

fn sub_dir_for_class(class_id: u32) -> &'static str {
    match class_id {
        RESOURCE_PACKS_CLASS_ID => "resourcepacks",
        SHADERS_CLASS_ID => "shaderpacks",
        _ => "mods",
    }
}

fn validate_override_destination(path: &Path) -> Result<(), String> {
    let first = path
        .iter()
        .next()
        .and_then(|part| part.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        first.as_str(),
        "instance.cub" | "upstream.json" | "cubic-manifest.json" | "cubic-jar-cache"
    ) || first.starts_with(".cubic-")
    {
        return Err(format!("Ruta reservada del launcher: {}", path.display()));
    }
    Ok(())
}

async fn extract_overrides_and_icon(
    archive_path: &Path,
    manifest: &ModpackManifest,
    instance_dir: &Path,
) -> Result<(), String> {
    let file = std::fs::File::open(archive_path).map_err(|error| error.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    let overrides = manifest.overrides.as_str();
    for index in 0..archive.len() {
        let (is_dir, raw_name, symlink) = {
            let entry = archive.by_index(index).map_err(|error| error.to_string())?;
            (
                entry.is_dir(),
                entry.name().map_err(|error| error.to_string())?.to_string(),
                entry.is_symlink(),
            )
        };
        if symlink {
            return Err("El modpack contiene enlaces simbólicos".to_string());
        }
        let path =
            zellkern::path_security::archive_path(&raw_name).map_err(|error| error.to_string())?;
        if is_dir {
            continue;
        }
        if raw_name == "icon.png" {
            let dest = instance_dir.join("icon.png");
            if !dest.exists() {
                let mut data = Vec::new();
                archive
                    .by_index(index)
                    .map_err(|error| error.to_string())?
                    .read_to_end(&mut data)
                    .map_err(|error| error.to_string())?;
                std::fs::write(&dest, data).map_err(|error| error.to_string())?;
            }
            continue;
        }
        let Ok(relative) = path.strip_prefix(overrides) else {
            continue;
        };
        if relative.as_os_str().is_empty() {
            continue;
        }
        validate_override_destination(relative)?;
        let dest = instance_dir.join(relative);
        if dest.exists() {
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut data = Vec::new();
        archive
            .by_index(index)
            .map_err(|error| error.to_string())?
            .read_to_end(&mut data)
            .map_err(|error| error.to_string())?;
        std::fs::write(&dest, data).map_err(|error| error.to_string())?;
    }
    Ok(())
}

async fn fetch_install_files(
    file_ids: &[u64],
    api_key: &str,
) -> Result<HashMap<u64, RawInstallFile>, String> {
    let mut result = HashMap::new();
    for chunk in file_ids.chunks(100) {
        let response: ProjectsResponse<RawInstallFile> = post_json(
            &format!("{API_BASE}/mods/files"),
            api_key,
            serde_json::json!({ "fileIds": chunk }),
        )
        .await?;
        for file in response.data {
            result.insert(file.id, file);
        }
    }
    Ok(result)
}

async fn fetch_mod_classes(mod_ids: &[u64], api_key: &str) -> Result<HashMap<u64, u32>, String> {
    let mut result = HashMap::new();
    for chunk in mod_ids.chunks(100) {
        let response: ProjectsResponse<RawModClass> = post_json(
            &format!("{API_BASE}/mods"),
            api_key,
            serde_json::json!({ "modIds": chunk }),
        )
        .await?;
        for project in response.data {
            if let Some(class_id) = project.class_id {
                result.insert(project.id, class_id);
            }
        }
    }
    Ok(result)
}

fn download_percent(progress: &aqua::DownloadProgress) -> f32 {
    if progress.bytes_total > 0 {
        return (progress.bytes_current as f32 / progress.bytes_total as f32 * 100.0)
            .clamp(0.0, 100.0);
    }
    if progress.item_total > 0 {
        return (progress.item_current as f32 / progress.item_total as f32 * 100.0)
            .clamp(0.0, 100.0);
    }
    0.0
}

async fn install_into_instance(
    archive_path: &Path,
    manifest: &ModpackManifest,
    instance_dir: &Path,
    api_key: &str,
    progress_key: &str,
) -> Result<(), String> {
    let required: Vec<(u64, u64)> = manifest
        .files
        .iter()
        .filter(|file| file.required)
        .map(|file| (file.project_id, file.file_id))
        .collect();
    if required.is_empty() {
        extract_overrides_and_icon(archive_path, manifest, instance_dir).await?;
        return Ok(());
    }

    let mut file_ids: Vec<u64> = required.iter().map(|(_, file_id)| *file_id).collect();
    file_ids.sort_unstable();
    file_ids.dedup();
    let mut mod_ids: Vec<u64> = required.iter().map(|(project_id, _)| *project_id).collect();
    mod_ids.sort_unstable();
    mod_ids.dedup();

    let files = fetch_install_files(&file_ids, api_key).await?;
    let classes = fetch_mod_classes(&mod_ids, api_key).await?;

    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for (project_id, file_id) in required {
        if !seen.insert(file_id) {
            continue;
        }
        let file = files
            .get(&file_id)
            .ok_or_else(|| format!("Archivo {file_id} no encontrado en CurseForge"))?;
        zellkern::path_security::validate_component(&file.file_name)
            .map_err(|error| error.to_string())?;
        let sub_dir = sub_dir_for_class(classes.get(&project_id).copied().unwrap_or(MODS_CLASS_ID));
        let dest = instance_dir.join(sub_dir).join(&file.file_name);
        let url = file
            .download_url
            .clone()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or_else(|| curseforge_cdn_url(file.id, &file.file_name));
        let hash = file
            .hashes
            .iter()
            .find(|hash| hash.algo == 1)
            .map(|hash| hash.value.clone())
            .unwrap_or_default();
        let label = format!("{} {}", file.display_name, file.file_name);
        items.push(
            aqua::DownloadItemSpec::new(url, dest, label)
                .with_hash(hash)
                .with_size(file.file_length),
        );
    }

    if !items.is_empty() {
        let batch =
            aqua::GenericBatch::new(format!("curseforge-modpack-{}", manifest.version), items);
        let manager = aqua::DownloadManager::new(super::java::shared_dir());
        let handle = manager
            .prepare_batch(Box::new(batch))
            .await
            .map_err(|error| error.to_string())?;
        let (progress_tx, mut progress_rx) =
            tokio::sync::watch::channel(aqua::DownloadProgress::empty(0));
        let key = progress_key.to_string();
        let progress_task = tokio::spawn(async move {
            while progress_rx.changed().await.is_ok() {
                let progress = progress_rx.borrow().clone();
                super::downloads::progress(&key, download_percent(&progress), None);
            }
        });
        let result = handle
            .download_all(Some(progress_tx))
            .await
            .map_err(|error| error.to_string());
        progress_task.abort();
        result?;
    }

    extract_overrides_and_icon(archive_path, manifest, instance_dir).await?;
    Ok(())
}

fn unique_instance_name(base: &str) -> String {
    let mut clean: String = base
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        .collect();
    clean = clean.trim().to_string();
    if clean.is_empty() {
        clean = "Instancia".to_string();
    }
    if clean.chars().count() > 24 {
        clean = clean.chars().take(24).collect();
    }
    let existing = load_all_instances();
    let mut candidate = clean.clone();
    let mut suffix = 2;
    while existing.iter().any(|instance| instance.name == candidate) {
        let base_name: String = clean.chars().take(18).collect();
        candidate = format!("{base_name} {suffix}");
        suffix += 1;
    }
    candidate
}

fn loader_parts(loader: &zellkern::Loader) -> (&'static str, Option<String>) {
    match loader {
        zellkern::Loader::Fabric(version) => ("fabric", Some(version.clone())),
        zellkern::Loader::Quilt(version) => ("quilt", Some(version.clone())),
        zellkern::Loader::Forge(version) => ("forge", Some(version.clone())),
        zellkern::Loader::NeoForge(version) => ("neoforge", Some(version.clone())),
        zellkern::Loader::OptiFine(version) => ("optifine", Some(version.clone())),
        zellkern::Loader::Vanilla => ("vanilla", None),
    }
}

pub async fn install_modpack(
    project: &CurseForgeProject,
    file: &CurseForgeFile,
    api_key: Option<&str>,
) -> Result<Instance, String> {
    install_modpack_named(project, file, api_key, None).await
}

pub async fn install_modpack_named(
    project: &CurseForgeProject,
    file: &CurseForgeFile,
    api_key: Option<&str>,
    custom_name: Option<String>,
) -> Result<Instance, String> {
    let api_key = resolve_api_key(api_key)?;
    let archive_path = download_archive(file).await?;
    let manifest = read_manifest(&archive_path)?;
    let game = infer_game_version(&manifest.minecraft);
    let version_id = game.to_version_id();
    let name = custom_name
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| unique_instance_name(&project.name));
    let instance = create_instance(name, version_id, None).await?;
    let instance_dir = PathBuf::from(&instance.path);
    let key = format!("modpack-{}", instance.uuid);
    let instance_for_task = instance.clone();
    let manifest_name = manifest.name.clone();
    let project_id = project.id.clone();
    let file_id = file.id.clone();
    let thumbnail = project.logo.clone();
    crate::services::tasks::spawn(async move {
        super::downloads::start(key.clone(), format!("Modpack {manifest_name}"));
        if let Err(error) =
            install_into_instance(&archive_path, &manifest, &instance_dir, &api_key, &key).await
        {
            super::downloads::fail(&key, error);
            return;
        }
        if instance_dir.join("icon.png").is_file() {
            let _ = super::instances::set_instance_icon(&instance_for_task.path, Some("icon.png"));
        }
        let (loader, loader_version) = loader_parts(&game.loader);
        if let Err(error) =
            install_version(loader.to_string(), game.mc_version.clone(), loader_version).await
        {
            super::downloads::fail(&key, error);
            return;
        }
        let _ = crate::services::modpack::record_install(
            &instance_dir,
            &archive_path,
            "curseforge",
            Some(project_id),
            Some(file_id),
            thumbnail,
        )
        .await;
        super::downloads::finish(&key);
    });
    Ok(instance)
}
