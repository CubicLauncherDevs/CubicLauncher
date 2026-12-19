use std::collections::HashMap;
use std::path::PathBuf;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::instances::{Instance, cubic_home, load_all_instances};

const API_BASE: &str = "https://api.curseforge.com/v1";
const DEFAULT_API_KEY: &str = "$2a$10$v4G8m2LV2QhjUu5l.G24Ieqdp4JTEEQ6bRsZjvpa0YncCVaDaqBP6";
const USER_AGENT: &str = "CubicLauncher/27.0.1";
const MINECRAFT_GAME_ID: u32 = 432;
pub(crate) const MODPACKS_CLASS_ID: u32 = 4471;
pub(crate) const MODS_CLASS_ID: u32 = 6;
pub(crate) const RESOURCE_PACKS_CLASS_ID: u32 = 12;
pub(crate) const SHADERS_CLASS_ID: u32 = 6552;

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

#[derive(Clone, Debug)]
pub(crate) struct CfFile {
    pub id: u64,
    pub mod_id: Option<u64>,
    pub is_available: bool,
    pub is_server_pack: bool,
    pub display_name: String,
    pub file_name: String,
    pub file_length: u64,
    pub download_url: Option<String>,
    pub game_versions: Vec<String>,
    pub hashes: Vec<CfHash>,
}

#[derive(Clone, Debug)]
pub(crate) struct CfHash {
    pub value: String,
    pub algo: u8,
}

#[derive(Deserialize)]
struct ProjectsResponse<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCfFile {
    id: u64,
    #[serde(default)]
    mod_id: Option<u64>,
    #[serde(default = "default_true")]
    is_available: bool,
    #[serde(default)]
    is_server_pack: bool,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    file_name: String,
    #[serde(default)]
    file_length: u64,
    #[serde(default)]
    download_url: Option<String>,
    #[serde(default)]
    game_versions: Vec<String>,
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
struct RawFilesResponse {
    #[serde(default)]
    data: Vec<RawCfFile>,
    #[serde(default)]
    pagination: Option<RawPagination>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPagination {
    #[serde(default)]
    total_count: u64,
}

impl From<RawCfFile> for CfFile {
    fn from(file: RawCfFile) -> Self {
        Self {
            id: file.id,
            mod_id: file.mod_id,
            is_available: file.is_available,
            is_server_pack: file.is_server_pack,
            display_name: file.display_name,
            file_name: file.file_name,
            file_length: file.file_length,
            download_url: file.download_url,
            game_versions: file.game_versions,
            hashes: file
                .hashes
                .into_iter()
                .map(|hash| CfHash {
                    value: hash.value,
                    algo: hash.algo,
                })
                .collect(),
        }
    }
}

fn default_true() -> bool {
    true
}

pub(crate) fn resolve_api_key(api_key: Option<&str>) -> Result<String, String> {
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

pub(crate) fn curseforge_cdn_url(file_id: u64, file_name: &str) -> String {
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

pub(crate) async fn get_mod_files_by_ids(
    file_ids: &[u32],
    api_key: &str,
) -> Result<Vec<CfFile>, String> {
    if file_ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for chunk in file_ids.chunks(100) {
        let response: ProjectsResponse<RawCfFile> = post_json(
            &format!("{API_BASE}/mods/files"),
            api_key,
            serde_json::json!({ "fileIds": chunk }),
        )
        .await?;
        files.extend(response.data.into_iter().map(CfFile::from));
    }
    Ok(files)
}

pub(crate) async fn get_project_classes(
    mod_ids: &[u32],
    api_key: &str,
) -> Result<HashMap<u32, u32>, String> {
    if mod_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut classes = HashMap::new();
    for chunk in mod_ids.chunks(100) {
        let response: ProjectsResponse<RawModClass> = post_json(
            &format!("{API_BASE}/mods"),
            api_key,
            serde_json::json!({ "modIds": chunk }),
        )
        .await?;
        for project in response.data {
            if let (Ok(id), Some(class_id)) = (u32::try_from(project.id), project.class_id) {
                classes.insert(id, class_id);
            }
        }
    }
    Ok(classes)
}

pub(crate) async fn get_all_project_files(
    project_id: u32,
    api_key: &str,
) -> Result<Vec<CfFile>, String> {
    const PAGE_SIZE: usize = 100;
    // Bound the loop even if the API returns inconsistent pagination.
    const MAX_PAGES: u32 = 50;
    let mut files = Vec::new();
    let mut index = 0u32;
    for _ in 0..MAX_PAGES {
        let url = format!("{API_BASE}/mods/{project_id}/files?pageSize={PAGE_SIZE}&index={index}");
        let RawFilesResponse { data, pagination } = get_json(&url, api_key).await?;
        let count = data.len();
        files.extend(data.into_iter().map(CfFile::from));
        if count < PAGE_SIZE {
            break;
        }
        index = index.saturating_add(count as u32);
        let total = pagination.map(|page| page.total_count).unwrap_or(0);
        if total > 0 && u64::from(index) >= total {
            break;
        }
    }
    Ok(files)
}

static TOP_MODPACKS: std::sync::OnceLock<std::sync::Mutex<Option<Vec<CurseForgeProject>>>> =
    std::sync::OnceLock::new();

pub fn clear_memory_cache() {
    if let Some(cache) = TOP_MODPACKS.get()
        && let Ok(mut guard) = cache.lock()
    {
        *guard = None;
    }
}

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
    let project_id: u32 = project_id
        .parse()
        .map_err(|_| "Proyecto CurseForge inválido".to_string())?;
    let files = get_all_project_files(project_id, &api_key).await?;
    Ok(files
        .into_iter()
        .filter(|file| file.is_available && !file.is_server_pack)
        .map(|file| {
            let CfFile {
                id,
                display_name,
                file_name,
                download_url,
                game_versions,
                ..
            } = file;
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
            let download_url = download_url
                .filter(|url| !url.trim().is_empty())
                .unwrap_or_else(|| curseforge_cdn_url(id, &name));
            CurseForgeFile {
                id: id.to_string(),
                name,
                display_name,
                game_versions,
                download_url,
            }
        })
        .collect())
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

pub(crate) fn unique_instance_name(base: &str) -> String {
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
    let name = custom_name
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| unique_instance_name(&project.name));
    super::curseforge_modpack::import_curseforge_modpack_named(
        archive_path.to_string_lossy().into_owned(),
        Some(name),
        Some(super::versions::PackInstallMeta {
            source: "curseforge".to_string(),
            project_id: Some(project.id.clone()),
            version_id: Some(file.id.clone()),
            icon_url: project.logo.clone(),
        }),
        Some(api_key),
    )
    .await
}
