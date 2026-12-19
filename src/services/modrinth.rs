use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde::Deserialize;

use super::instances::{Instance, cubic_home};

const USER_AGENT: &str = "CubicLauncher/0.1 (contact: cubiclauncher.org)";

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthProject {
    #[serde(alias = "project_id")]
    pub id: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(skip)]
    pub icon_image: Option<std::sync::Arc<gpui::RenderImage>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthVersion {
    pub id: String,
    pub name: String,
    pub version_number: String,
    pub project_id: String,
    pub version_type: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub files: Vec<ModrinthFile>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthFile {
    pub filename: String,
    pub url: String,
    pub primary: bool,
}

#[derive(Deserialize)]
struct SearchResponse {
    hits: Vec<ModrinthProject>,
}

fn request(url: &str) -> reqwest::RequestBuilder {
    reqwest::Client::new()
        .get(url)
        .header("User-Agent", USER_AGENT)
}

pub async fn search_projects(
    query: &str,
    project_type: &str,
    index: &str,
    limit: u32,
    offset: u32,
) -> Result<Vec<ModrinthProject>, String> {
    let facets = format!("[[\"project_type:{project_type}\"]]");
    let params = [
        ("query", query.to_string()),
        ("facets", facets),
        ("index", index.to_string()),
        ("limit", limit.to_string()),
        ("offset", offset.to_string()),
    ];
    let response = request("https://api.modrinth.com/v2/search")
        .query(&params)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?;
    let body: SearchResponse = response.json().await.map_err(|error| error.to_string())?;
    Ok(body.hits)
}

static TOP_MODPACKS: OnceLock<Mutex<Option<Vec<ModrinthProject>>>> = OnceLock::new();

pub fn clear_memory_cache() {
    if let Some(cache) = TOP_MODPACKS.get()
        && let Ok(mut guard) = cache.lock()
    {
        *guard = None;
    }
}

pub async fn search_modpacks(
    query: &str,
    index: &str,
    limit: u32,
    offset: u32,
) -> Result<Vec<ModrinthProject>, String> {
    let cache_top = query.trim().is_empty() && offset == 0 && limit <= 10;
    if cache_top
        && let Some(cached) = TOP_MODPACKS
            .get_or_init(|| Mutex::new(None))
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    {
        return Ok(cached);
    }
    let results = search_projects(query, "modpack", index, limit, offset).await?;
    if cache_top && let Ok(mut guard) = TOP_MODPACKS.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(results.clone());
    }
    Ok(results)
}

pub async fn get_project_body(project_id: &str) -> Result<String, String> {
    let url = format!("https://api.modrinth.com/v2/project/{project_id}");
    let response = request(&url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?;
    let value: serde_json::Value = response.json().await.map_err(|error| error.to_string())?;
    Ok(value
        .get("body")
        .and_then(|body| body.as_str())
        .unwrap_or("")
        .to_string())
}

pub async fn get_project_versions(project_id: &str) -> Result<Vec<ModrinthVersion>, String> {
    let url = format!("https://api.modrinth.com/v2/project/{project_id}/version");
    let response = request(&url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?;
    response.json().await.map_err(|error| error.to_string())
}

pub async fn download_mrpack(version: &ModrinthVersion) -> Result<PathBuf, String> {
    let file = version
        .files
        .iter()
        .find(|file| file.primary)
        .or_else(|| version.files.first())
        .ok_or_else(|| format!("La versión {} no contiene archivos", version.id))?;
    let dir = cubic_home().join("cache").join("modpacks");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|error| error.to_string())?;
    let bytes = request(&file.url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?
        .bytes()
        .await
        .map_err(|error| error.to_string())?;
    let path = dir.join(&file.filename);
    tokio::fs::write(&path, &bytes)
        .await
        .map_err(|error| error.to_string())?;
    Ok(path)
}

pub async fn install_modpack(
    project: &ModrinthProject,
    version: &ModrinthVersion,
) -> Result<Instance, String> {
    install_modpack_named(project, version, None).await
}

pub async fn install_modpack_named(
    project: &ModrinthProject,
    version: &ModrinthVersion,
    custom_name: Option<String>,
) -> Result<Instance, String> {
    let path = download_mrpack(version).await?;
    super::versions::import_mrpack_named(
        path.to_string_lossy().into_owned(),
        custom_name,
        Some(super::versions::PackInstallMeta {
            source: "modrinth".to_string(),
            project_id: Some(project.id.clone()),
            version_id: Some(version.id.clone()),
            icon_url: project.icon_url.clone(),
        }),
    )
    .await
}
