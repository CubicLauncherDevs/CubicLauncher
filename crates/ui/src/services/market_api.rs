use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::instances::load_settings_document;
use super::market_types::*;

const CACHE_TTL: Duration = Duration::from_secs(300);
const CACHE_MAX_ENTRIES: usize = 200;
const CACHE_MAX_BYTES: usize = 4 * 1024 * 1024;
const CACHE_MAX_ENTRY_BYTES: usize = 1024 * 1024;

struct CachedJson {
    bytes: Vec<u8>,
    inserted: Instant,
    used: Instant,
}

static JSON_CACHE: LazyLock<Mutex<HashMap<String, CachedJson>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn cache_get(key: &str) -> Option<Vec<u8>> {
    let mut cache = JSON_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    cache.retain(|_, entry| now.duration_since(entry.inserted) < CACHE_TTL);
    let entry = cache.get_mut(key)?;
    entry.used = now;
    Some(entry.bytes.clone())
}

fn cache_set(key: String, bytes: Vec<u8>) {
    if bytes.len() > CACHE_MAX_ENTRY_BYTES {
        return;
    }
    let mut cache = JSON_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    cache.retain(|_, entry| now.duration_since(entry.inserted) < CACHE_TTL);
    cache.remove(&key);
    let total = |cache: &HashMap<String, CachedJson>| {
        cache
            .values()
            .map(|entry| entry.bytes.len() + 64)
            .sum::<usize>()
    };
    while cache.len() >= CACHE_MAX_ENTRIES || total(&cache) + bytes.len() + 64 > CACHE_MAX_BYTES {
        let Some(oldest) = cache
            .iter()
            .min_by_key(|(_, entry)| entry.used)
            .map(|(key, _)| key.clone())
        else {
            break;
        };
        cache.remove(&oldest);
    }
    cache.insert(
        key,
        CachedJson {
            bytes,
            inserted: now,
            used: now,
        },
    );
}

pub fn clear_memory_cache() {
    JSON_CACHE.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

fn parse_json_bytes(bytes: &[u8], label: &str) -> Result<Value, String> {
    serde_json::from_slice(bytes).map_err(|error| {
        format!(
            "No se pudo leer la respuesta de {label}: {error}. {}",
            String::from_utf8_lossy(bytes)
                .chars()
                .take(500)
                .collect::<String>()
        )
    })
}

const USER_AGENT: &str = "CubicLauncher/27.0.1";
const DEFAULT_CURSEFORGE_API_KEY: &str =
    "$2a$10$v4G8m2LV2QhjUu5l.G24Ieqdp4JTEEQ6bRsZjvpa0YncCVaDaqBP6";
const MODRINTH_API_BASE: &str = "https://api.modrinth.com/v2";
const CURSEFORGE_API_BASE: &str = "https://api.curseforge.com/v1";
const MINECRAFT_GAME_ID: u32 = 432;

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn resolve_curseforge_api_key() -> String {
    let document = load_settings_document();
    for field in ["curseforge_api_key", "curseforgeApiKey"] {
        if let Some(value) = document.get(field).and_then(Value::as_str) {
            let value = value.trim();
            if !value.is_empty() {
                return value.to_string();
            }
        }
    }
    DEFAULT_CURSEFORGE_API_KEY.to_string()
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string)
}

fn text_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

fn id_string(value: &Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        return (!text.is_empty()).then(|| text.to_string());
    }
    value.as_u64().map(|n| n.to_string())
}

async fn decode_json(response: reqwest::Response, label: &str) -> Result<(Vec<u8>, Value), String> {
    let status = response.status();
    let body = response.bytes().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "{label} API error {status}: {}",
            String::from_utf8_lossy(&body)
                .chars()
                .take(500)
                .collect::<String>()
        ));
    }
    let value = parse_json_bytes(&body, label)?;
    Ok((body.to_vec(), value))
}

async fn cached_json_get(
    key: &str,
    label: &str,
    request: reqwest::RequestBuilder,
) -> Result<Value, String> {
    if let Some(bytes) = cache_get(key)
        && let Ok(value) = parse_json_bytes(&bytes, label)
    {
        return Ok(value);
    }
    let response = request.send().await.map_err(|error| error.to_string())?;
    let (bytes, value) = decode_json(response, label).await?;
    cache_set(key.to_string(), bytes);
    Ok(value)
}

async fn get_json_response(url: &str, label: &str) -> Result<Value, String> {
    cached_json_get(
        url,
        label,
        client().get(url).header("Accept", "application/json"),
    )
    .await
}

async fn get_modrinth_query(url: &str, params: &[(&str, String)]) -> Result<Value, String> {
    let mut key = url.to_string();
    for (index, (name, value)) in params.iter().enumerate() {
        key.push(if index == 0 { '?' } else { '&' });
        key.push_str(name);
        key.push('=');
        key.push_str(value);
    }
    cached_json_get(
        &key,
        "Modrinth",
        client()
            .get(url)
            .query(params)
            .header("Accept", "application/json"),
    )
    .await
}

async fn curseforge_get(url: &str, api_key: &str) -> Result<Value, String> {
    cached_json_get(
        url,
        "CurseForge",
        client()
            .get(url)
            .header("x-api-key", api_key)
            .header("Accept", "application/json"),
    )
    .await
}

async fn curseforge_post(url: &str, api_key: &str, body: &Value) -> Result<Value, String> {
    let response = client()
        .post(url)
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .json(body)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    decode_json(response, "CurseForge")
        .await
        .map(|(_, value)| value)
}

fn cf_loader_id(loader: &str) -> Option<u32> {
    match loader.to_lowercase().as_str() {
        "forge" => Some(1),
        "cauldron" | "mcpc" => Some(2),
        "liteloader" => Some(3),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

fn cf_loader_name(id: u64) -> Option<&'static str> {
    match id {
        1 => Some("forge"),
        2 => Some("cauldron"),
        3 => Some("liteloader"),
        4 => Some("fabric"),
        5 => Some("quilt"),
        6 => Some("neoforge"),
        _ => None,
    }
}

fn loader_from_value(value: &Value) -> Option<String> {
    if let Some(id) = value.as_u64() {
        return cf_loader_name(id).map(normalize_curseforge_loader);
    }
    if let Some(text) = value.as_str() {
        if let Ok(id) = text.parse::<u64>() {
            return cf_loader_name(id).map(normalize_curseforge_loader);
        }
        let normalized = normalize_curseforge_loader(text);
        if !normalized.is_empty() {
            return Some(normalized);
        }
    }
    None
}

fn extract_cf_loaders(file: &Value) -> Vec<String> {
    let mut loaders = Vec::new();
    if let Some(entries) = file.get("modLoaders").and_then(Value::as_array) {
        for entry in entries {
            let normalized = if let Some(text) = entry.as_str() {
                Some(normalize_curseforge_loader(text))
            } else if let Some(id) = entry.as_u64() {
                cf_loader_name(id).map(normalize_curseforge_loader)
            } else if entry.is_object() {
                entry
                    .get("id")
                    .and_then(loader_from_value)
                    .or_else(|| entry.get("modLoader").and_then(loader_from_value))
                    .or_else(|| entry.get("name").and_then(loader_from_value))
            } else {
                None
            };
            if let Some(loader) = normalized
                && !loader.is_empty()
                && !loaders.contains(&loader)
            {
                loaders.push(loader);
            }
        }
    }
    if !loaders.is_empty() {
        return loaders;
    }
    for game_version in string_array(file.get("gameVersions")) {
        let lower = game_version.to_lowercase();
        if matches!(
            lower.as_str(),
            "forge" | "neoforge" | "fabric" | "quilt" | "liteloader" | "cauldron"
        ) {
            let loader = normalize_curseforge_loader(&game_version);
            if !loaders.contains(&loader) {
                loaders.push(loader);
            }
        }
    }
    loaders
}

fn project_logo_url(project: &Value) -> Option<String> {
    let logo = project.get("logo").filter(|logo| logo.is_object())?;
    string_field(logo, "url").or_else(|| string_field(logo, "thumbnailUrl"))
}

#[allow(clippy::too_many_arguments)]
pub async fn search_modrinth(
    query: &str,
    loader: &str,
    game_version: &str,
    category: Option<&str>,
    index: &str,
    limit: u32,
    offset: u32,
    project_type: &str,
) -> Result<(Vec<MarketProject>, u64), String> {
    let mut facets: Vec<Vec<String>> = Vec::new();
    let loader_lower = loader.to_lowercase();
    if !loader_lower.is_empty() && loader_lower != "vanilla" {
        facets.push(vec![format!("categories:{loader_lower}")]);
    }
    if !game_version.is_empty() {
        facets.push(vec![format!("versions:{game_version}")]);
    }
    facets.push(vec![format!("project_type:{project_type}")]);
    if let Some(category) = category.filter(|category| !category.is_empty()) {
        facets.push(vec![format!("categories:{}", category.to_lowercase())]);
    }
    let facets = serde_json::to_string(&facets).unwrap_or_default();
    let params = [
        ("query", query.to_string()),
        ("facets", facets),
        ("index", index.to_string()),
        ("limit", limit.to_string()),
        ("offset", offset.to_string()),
    ];
    let value = get_modrinth_query(&format!("{MODRINTH_API_BASE}/search"), &params).await?;
    let hits = value
        .get("hits")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let projects = hits
        .iter()
        .filter_map(|hit| {
            let id = string_field(hit, "project_id").or_else(|| string_field(hit, "id"))?;
            Some(MarketProject {
                id: id.clone(),
                title: text_field(hit, "title"),
                description: text_field(hit, "description"),
                author: text_field(hit, "author"),
                icon_url: string_field(hit, "icon_url"),
                icon_image: None,
                source: MarketSource::Modrinth,
                download_count: hit.get("downloads").and_then(Value::as_u64).unwrap_or(0),
                slug: string_field(hit, "slug"),
                installed: None,
                modrinth_project_id: Some(id),
                modrinth_version_id: None,
                curseforge_project_id: None,
                curseforge_version_id: None,
                disabled: false,
                has_remote_data: true,
                redistribution_allowed: true,
            })
        })
        .collect();
    let total = value.get("total_hits").and_then(Value::as_u64).unwrap_or(0);
    Ok((projects, total))
}

#[allow(clippy::too_many_arguments)]
pub async fn search_curseforge(
    query: &str,
    loader: &str,
    game_version: &str,
    category: Option<&str>,
    index: &str,
    limit: u32,
    offset: u32,
    class_id: u32,
) -> Result<(Vec<MarketProject>, u64), String> {
    let api_key = resolve_curseforge_api_key();
    let sort_field = match index {
        "newest" => 3,
        "downloads" => 6,
        _ => 2,
    };
    let mut params: Vec<(&str, String)> = vec![
        ("gameId", MINECRAFT_GAME_ID.to_string()),
        ("classId", class_id.to_string()),
        ("index", offset.to_string()),
        ("pageSize", limit.min(50).to_string()),
        ("sortField", sort_field.to_string()),
        ("sortOrder", "desc".to_string()),
    ];
    if !query.trim().is_empty() {
        params.push(("searchFilter", query.trim().to_string()));
    }
    if !game_version.is_empty() {
        params.push(("gameVersion", game_version.to_string()));
    }
    if let Some(category_id) = category.and_then(|category| category.parse::<u32>().ok()) {
        params.push(("categoryId", category_id.to_string()));
    }
    if let Some(loader_id) = cf_loader_id(loader.trim()) {
        params.push(("modLoaderType", loader_id.to_string()));
    }
    let url = format!("{CURSEFORGE_API_BASE}/mods/search");
    let mut cache_key = url.clone();
    for (index, (name, value)) in params.iter().enumerate() {
        cache_key.push(if index == 0 { '?' } else { '&' });
        cache_key.push_str(name);
        cache_key.push('=');
        cache_key.push_str(value);
    }
    let value = cached_json_get(
        &cache_key,
        "CurseForge",
        client()
            .get(&url)
            .query(&params)
            .header("x-api-key", api_key.as_str())
            .header("Accept", "application/json"),
    )
    .await?;
    let projects = value
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|project| {
            let id = project.get("id").and_then(id_string)?;
            let authors = project
                .get("authors")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|author| string_field(author, "name"))
                .collect::<Vec<_>>()
                .join(", ");
            Some(MarketProject {
                id: id.clone(),
                title: text_field(project, "name"),
                description: text_field(project, "summary"),
                author: authors,
                icon_url: project_logo_url(project),
                icon_image: None,
                source: MarketSource::CurseForge,
                download_count: project
                    .get("downloadCount")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                slug: string_field(project, "slug"),
                installed: None,
                modrinth_project_id: None,
                modrinth_version_id: None,
                curseforge_project_id: Some(id),
                curseforge_version_id: None,
                disabled: false,
                has_remote_data: true,
                redistribution_allowed: true,
            })
        })
        .collect();
    let total = value
        .get("pagination")
        .and_then(|pagination| pagination.get("totalCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Ok((projects, total))
}

pub async fn get_modrinth_project(project_id: &str) -> Result<MarketProjectFull, String> {
    let url = format!("{MODRINTH_API_BASE}/project/{project_id}");
    let data = get_json_response(&url, "Modrinth").await?;
    let license = data.get("license").filter(|license| license.is_object());
    Ok(MarketProjectFull {
        id: string_field(&data, "id")
            .or_else(|| string_field(&data, "project_id"))
            .unwrap_or_default(),
        slug: string_field(&data, "slug"),
        title: text_field(&data, "title"),
        description: text_field(&data, "description"),
        body: string_field(&data, "body"),
        icon_url: string_field(&data, "icon_url"),
        loaders: string_array(data.get("loaders")),
        categories: string_array(data.get("categories")),
        client_side: string_field(&data, "client_side"),
        server_side: string_field(&data, "server_side"),
        issues_url: string_field(&data, "issues_url"),
        source_url: string_field(&data, "source_url"),
        wiki_url: string_field(&data, "wiki_url"),
        discord_url: string_field(&data, "discord_url"),
        website_url: None,
        license_id: license.and_then(|license| string_field(license, "id")),
        license_name: license.and_then(|license| string_field(license, "name")),
        license_url: license.and_then(|license| string_field(license, "url")),
        allow_mod_distribution: true,
        downloads: data.get("downloads").and_then(Value::as_u64).unwrap_or(0),
    })
}

fn parse_modrinth_version(
    item: &Value,
    installed_version_id: Option<&str>,
    installed_sha1: Option<&str>,
) -> MarketVersion {
    let id = text_field(item, "id");
    let version_number = text_field(item, "version_number");
    let raw_name = text_field(item, "name");
    let name = if raw_name.trim().is_empty() {
        version_number.clone()
    } else {
        raw_name
    };
    let version_number = if version_number.trim().is_empty() {
        name.clone()
    } else {
        version_number
    };
    let files = item
        .get("files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let primary = files
        .iter()
        .find(|file| file.get("primary").and_then(Value::as_bool) == Some(true))
        .or_else(|| files.first());
    let primary_sha1 = primary
        .and_then(|file| file.get("hashes"))
        .and_then(|hashes| string_field(hashes, "sha1"));
    let installed_sha1 = installed_sha1.filter(|sha1| !sha1.is_empty());
    let is_installed = if let Some(sha1) = installed_sha1 {
        files.iter().any(|file| {
            file.get("hashes")
                .and_then(|hashes| hashes.get("sha1"))
                .and_then(Value::as_str)
                .is_some_and(|value| value.eq_ignore_ascii_case(sha1))
        })
    } else {
        installed_version_id.is_some_and(|version_id| version_id == id)
    };
    let version_type = match item.get("version_type").and_then(Value::as_str) {
        Some("alpha") => "alpha",
        Some("beta") => "beta",
        _ => "release",
    };
    let dependencies = item
        .get("dependencies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|dependency| MarketDependency {
            project_id: string_field(dependency, "project_id").unwrap_or_default(),
            version_id: string_field(dependency, "version_id"),
            dependency_type: text_field(dependency, "dependency_type"),
        })
        .collect();
    MarketVersion {
        version_type: Some(version_type.to_string()),
        id,
        name,
        version_number,
        date_published: text_field(item, "date_published"),
        loaders: string_array(item.get("loaders")),
        game_versions: string_array(item.get("game_versions")),
        is_installed,
        primary_file_url: primary
            .and_then(|file| string_field(file, "url"))
            .unwrap_or_default(),
        primary_file_name: primary
            .and_then(|file| string_field(file, "filename"))
            .unwrap_or_default(),
        primary_file_sha1: primary_sha1,
        redistribution_allowed: true,
        dependencies,
    }
}

pub async fn get_modrinth_versions(
    project_id: &str,
    loader: &str,
    game_version: &str,
    installed_version_id: Option<&str>,
    installed_sha1: Option<&str>,
) -> Result<Vec<MarketVersion>, String> {
    let mut params: Vec<(&str, String)> = vec![("include_changelog", "false".to_string())];
    let loader_lower = loader.to_lowercase();
    if !loader_lower.is_empty() && loader_lower != "vanilla" {
        params.push((
            "loaders",
            serde_json::to_string(&vec![loader_lower]).unwrap_or_default(),
        ));
    }
    if !game_version.is_empty() {
        params.push((
            "game_versions",
            serde_json::to_string(&vec![game_version]).unwrap_or_default(),
        ));
    }
    let url = format!("{MODRINTH_API_BASE}/project/{project_id}/version");
    let value = get_modrinth_query(&url, &params).await?;
    let versions = value
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| parse_modrinth_version(item, installed_version_id, installed_sha1))
        .collect();
    Ok(versions)
}

pub async fn get_curseforge_project(project_id: &str) -> Result<MarketProjectFull, String> {
    let api_key = resolve_curseforge_api_key();
    let url = format!("{CURSEFORGE_API_BASE}/mods/{project_id}");
    let value = curseforge_get(&url, &api_key).await?;
    let data = value
        .get("data")
        .filter(|data| data.is_object())
        .unwrap_or(&value);
    let links = data.get("links").filter(|links| links.is_object());
    let categories = data
        .get("categories")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|category| {
            string_field(category, "name").or_else(|| string_field(category, "slug"))
        })
        .collect();
    let mut loaders = Vec::new();
    for index in data
        .get("latestFilesIndexes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(loader) = index.get("modLoader").and_then(loader_from_value)
            && !loaders.contains(&loader)
        {
            loaders.push(loader);
        }
    }
    Ok(MarketProjectFull {
        id: data
            .get("id")
            .and_then(id_string)
            .unwrap_or_else(|| project_id.to_string()),
        slug: string_field(data, "slug"),
        title: text_field(data, "name"),
        description: text_field(data, "summary"),
        body: None,
        icon_url: project_logo_url(data),
        loaders,
        categories,
        client_side: None,
        server_side: None,
        issues_url: links.and_then(|links| string_field(links, "issuesUrl")),
        source_url: links.and_then(|links| string_field(links, "sourceUrl")),
        wiki_url: links.and_then(|links| string_field(links, "wikiUrl")),
        discord_url: None,
        website_url: links.and_then(|links| string_field(links, "websiteUrl")),
        license_id: None,
        license_name: None,
        license_url: None,
        allow_mod_distribution: data
            .get("allowModDistribution")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        downloads: data
            .get("downloadCount")
            .and_then(Value::as_u64)
            .unwrap_or(0),
    })
}

pub fn curseforge_cdn_url(file_id: u64, file_name: &str) -> String {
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

fn parse_curseforge_file(
    file: &Value,
    installed_file_id: Option<&str>,
    installed_sha1: Option<&str>,
    distribution_allowed: bool,
) -> Option<MarketVersion> {
    if file.get("isAvailable").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    if file.get("isServerPack").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let id = file.get("id").and_then(id_string)?;
    let display_name = string_field(file, "displayName");
    let file_name = string_field(file, "fileName")
        .or_else(|| display_name.clone())
        .unwrap_or_default();
    if file_name.trim().is_empty() {
        return None;
    }
    let game_versions = string_array(file.get("gameVersions"));
    let loaders = extract_cf_loaders(file);
    let release_type = file.get("releaseType").and_then(Value::as_u64).unwrap_or(0);
    let version_type = match release_type {
        1 => "release",
        2 => "beta",
        _ => "alpha",
    };
    let hashes = file.get("hashes").and_then(Value::as_array);
    let sha1 = hashes.and_then(|hashes| {
        hashes
            .iter()
            .find(|hash| hash.get("algo").and_then(Value::as_u64) == Some(1))
            .and_then(|hash| string_field(hash, "value"))
    });
    let has_sha1_hash = hashes.is_some_and(|hashes| {
        hashes
            .iter()
            .any(|hash| hash.get("algo").and_then(Value::as_u64) == Some(1))
    });
    let is_installed = match (
        installed_sha1.filter(|sha1| !sha1.is_empty()),
        has_sha1_hash,
    ) {
        (Some(sha1), true) => hashes.is_some_and(|hashes| {
            hashes.iter().any(|hash| {
                hash.get("algo").and_then(Value::as_u64) == Some(1)
                    && hash
                        .get("value")
                        .and_then(Value::as_str)
                        .is_some_and(|value| value.eq_ignore_ascii_case(sha1))
            })
        }),
        _ => installed_file_id.is_some_and(|file_id| file_id == id),
    };
    let file_id_number = file
        .get("id")
        .and_then(Value::as_u64)
        .or_else(|| id.parse::<u64>().ok());
    let url = string_field(file, "downloadUrl").unwrap_or_else(|| {
        file_id_number
            .map(|file_id| curseforge_cdn_url(file_id, &file_name))
            .unwrap_or_default()
    });
    let dependencies = file
        .get("dependencies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|dependency| {
            let dependency_type = match dependency.get("relationType").and_then(Value::as_u64) {
                Some(2) => "optional",
                Some(3) => "required",
                Some(5) => "incompatible",
                _ => return None,
            };
            let project_id = dependency.get("modId").and_then(id_string)?;
            let version_id = dependency.get("fileId").and_then(id_string);
            Some(MarketDependency {
                project_id,
                version_id,
                dependency_type: dependency_type.to_string(),
            })
        })
        .collect();
    Some(MarketVersion {
        version_type: Some(version_type.to_string()),
        id,
        name: file_name.clone(),
        version_number: file_name.clone(),
        date_published: text_field(file, "fileDate"),
        loaders,
        game_versions,
        is_installed,
        primary_file_url: url,
        primary_file_name: file_name,
        primary_file_sha1: sha1,
        redistribution_allowed: distribution_allowed,
        dependencies,
    })
}

pub async fn get_curseforge_files(
    project_id: &str,
    loader: &str,
    game_version: &str,
    installed_file_id: Option<&str>,
    installed_sha1: Option<&str>,
    distribution_allowed: bool,
) -> Result<Vec<MarketVersion>, String> {
    let api_key = resolve_curseforge_api_key();
    let url = format!("{CURSEFORGE_API_BASE}/mods/{project_id}/files?pageSize=100&index=0");
    let value = curseforge_get(&url, &api_key).await?;
    let loader_lower = loader.to_lowercase();
    let filter_loader = !loader_lower.is_empty() && loader_lower != "vanilla";
    let target_loader = normalize_curseforge_loader(loader);
    let versions = value
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|file| {
            let version = parse_curseforge_file(
                file,
                installed_file_id,
                installed_sha1,
                distribution_allowed,
            )?;
            if !game_version.is_empty()
                && !version
                    .game_versions
                    .iter()
                    .any(|value| value == game_version)
            {
                return None;
            }
            if filter_loader && !version.loaders.iter().any(|value| value == &target_loader) {
                return None;
            }
            Some(version)
        })
        .collect();
    Ok(versions)
}

pub async fn get_curseforge_description(project_id: &str) -> Result<String, String> {
    let api_key = resolve_curseforge_api_key();
    let url = format!("{CURSEFORGE_API_BASE}/mods/{project_id}/description");
    let value = curseforge_get(&url, &api_key).await?;
    Ok(value
        .get("data")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string())
}

pub async fn get_modrinth_versions_by_hashes(
    hashes: &[String],
) -> Result<HashMap<String, HashVersionInfo>, String> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let url = format!("{MODRINTH_API_BASE}/version_files");
    let body = json!({ "hashes": hashes, "algorithm": "sha1" });
    let response = client()
        .post(&url)
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let (_, value) = decode_json(response, "Modrinth").await?;
    let mut result = HashMap::new();
    if let Some(entries) = value.as_object() {
        for (hash, info) in entries {
            let Some(id) = string_field(info, "id") else {
                continue;
            };
            let project_id = string_field(info, "project_id").unwrap_or_default();
            result.insert(hash.to_lowercase(), HashVersionInfo { id, project_id });
        }
    }
    Ok(result)
}

fn validate_file_extension(filename: &str, content_type: ContentType) -> Result<(), String> {
    let lower = filename.to_lowercase();
    let valid = if content_type.is_mods() {
        lower.ends_with(".jar")
    } else {
        lower.ends_with(".zip")
    };
    if valid {
        Ok(())
    } else {
        Err(format!(
            "El archivo {filename} no es válido para este tipo de contenido."
        ))
    }
}

async fn resolve_modrinth_version_file(
    project_id: &str,
    version_id: &str,
    content_type: ContentType,
    loader: &str,
    game_version: &str,
) -> Result<ResolvedFile, String> {
    let url = format!("{MODRINTH_API_BASE}/version/{version_id}");
    let value = get_json_response(&url, "Modrinth").await?;
    let actual_project = string_field(&value, "project_id");
    if actual_project.as_deref() != Some(project_id) {
        return Err(format!(
            "La versión {version_id} no pertenece al proyecto {project_id}."
        ));
    }
    if !game_version.is_empty()
        && !string_array(value.get("game_versions"))
            .iter()
            .any(|value| value == game_version)
    {
        return Err(format!(
            "La versión {version_id} no es compatible con Minecraft {game_version}."
        ));
    }
    if content_type.is_mods()
        && !loader.is_empty()
        && !string_array(value.get("loaders"))
            .iter()
            .any(|value| value.eq_ignore_ascii_case(loader))
    {
        return Err(format!(
            "La versión {version_id} no es compatible con el loader {loader}."
        ));
    }
    let files = value
        .get("files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let primary = files
        .iter()
        .find(|file| file.get("primary").and_then(Value::as_bool) == Some(true))
        .or_else(|| files.first())
        .ok_or_else(|| format!("La versión {version_id} no tiene archivos."))?;
    let filename = string_field(primary, "filename")
        .ok_or_else(|| format!("La versión {version_id} no tiene nombre de archivo."))?;
    validate_file_extension(&filename, content_type)?;
    let url = string_field(primary, "url")
        .ok_or_else(|| format!("La versión {version_id} no tiene URL de descarga."))?;
    let sha1 = primary
        .get("hashes")
        .and_then(|hashes| string_field(hashes, "sha1"))
        .ok_or_else(|| format!("El archivo {filename} no tiene hash SHA1."))?;
    let size = primary.get("size").and_then(Value::as_u64);
    Ok(ResolvedFile {
        filename,
        url,
        sha1,
        size,
    })
}

async fn resolve_curseforge_version_file(
    project_id: &str,
    version_id: &str,
    content_type: ContentType,
    loader: &str,
    game_version: &str,
) -> Result<ResolvedFile, String> {
    let file_id: u64 = version_id
        .parse()
        .map_err(|_| format!("Archivo CurseForge inválido: {version_id}."))?;
    let project_number: u64 = project_id
        .parse()
        .map_err(|_| format!("Proyecto CurseForge inválido: {project_id}."))?;
    let api_key = resolve_curseforge_api_key();
    let url = format!("{CURSEFORGE_API_BASE}/mods/files");
    let value = curseforge_post(&url, &api_key, &json!({ "fileIds": [file_id] })).await?;
    let file = value
        .get("data")
        .and_then(Value::as_array)
        .and_then(|data| data.first())
        .ok_or_else(|| format!("Archivo {version_id} no encontrado en CurseForge."))?;
    if file.get("modId").and_then(Value::as_u64) != Some(project_number) {
        return Err(format!(
            "El archivo {version_id} no pertenece al proyecto {project_id}."
        ));
    }
    let filename = string_field(file, "fileName")
        .ok_or_else(|| format!("El archivo {version_id} no tiene nombre."))?;
    validate_file_extension(&filename, content_type)?;
    if !game_version.is_empty()
        && !string_array(file.get("gameVersions"))
            .iter()
            .any(|value| value == game_version)
    {
        return Err(format!(
            "La versión {version_id} no es compatible con Minecraft {game_version}."
        ));
    }
    let loader_lower = loader.to_lowercase();
    if content_type.is_mods() && !loader_lower.is_empty() && loader_lower != "vanilla" {
        let target = normalize_curseforge_loader(loader);
        if !extract_cf_loaders(file)
            .iter()
            .any(|value| value == &target)
        {
            return Err(format!(
                "La versión {version_id} no es compatible con el loader {loader}."
            ));
        }
    }
    let sha1 = file
        .get("hashes")
        .and_then(Value::as_array)
        .and_then(|hashes| {
            hashes
                .iter()
                .find(|hash| hash.get("algo").and_then(Value::as_u64) == Some(1))
                .and_then(|hash| string_field(hash, "value"))
        })
        .ok_or_else(|| format!("El archivo {filename} no tiene hash SHA1."))?;
    let url =
        string_field(file, "downloadUrl").unwrap_or_else(|| curseforge_cdn_url(file_id, &filename));
    let size = file.get("fileLength").and_then(Value::as_u64);
    Ok(ResolvedFile {
        filename,
        url,
        sha1,
        size,
    })
}

pub async fn resolve_version_file(
    source: &str,
    project_id: &str,
    version_id: &str,
    content_type: ContentType,
    loader: &str,
    game_version: &str,
) -> Result<ResolvedFile, String> {
    match source {
        "modrinth" => {
            resolve_modrinth_version_file(
                project_id,
                version_id,
                content_type,
                loader,
                game_version,
            )
            .await
        }
        "curseforge" => {
            resolve_curseforge_version_file(
                project_id,
                version_id,
                content_type,
                loader,
                game_version,
            )
            .await
        }
        other => Err(format!("Proveedor no soportado: {other}.")),
    }
}

pub async fn get_market_versions(
    project: &MarketProject,
    content_type: ContentType,
    loader: &str,
    game_version: &str,
) -> Result<Vec<MarketVersion>, String> {
    let project_id = project
        .modrinth_project_id
        .clone()
        .or_else(|| project.curseforge_project_id.clone())
        .unwrap_or_else(|| project.id.clone());
    let version_loader = if content_type.is_mods() { loader } else { "" };
    let installed_version_id = project
        .installed
        .as_ref()
        .and_then(|installed| installed.version_id.clone());
    let installed_sha1 = project
        .installed
        .as_ref()
        .map(|installed| installed.sha1.clone());
    if project.source != MarketSource::CurseForge {
        return get_modrinth_versions(
            &project_id,
            version_loader,
            game_version,
            installed_version_id.as_deref(),
            installed_sha1.as_deref(),
        )
        .await;
    }
    let (full_result, files_result) = tokio::join!(
        get_curseforge_project(&project_id),
        get_curseforge_files(
            &project_id,
            version_loader,
            game_version,
            installed_version_id.as_deref(),
            installed_sha1.as_deref(),
            true,
        )
    );
    let full = full_result?;
    let mut versions = files_result?;
    for version in &mut versions {
        version.redistribution_allowed = full.allow_mod_distribution;
    }
    Ok(versions)
}

pub async fn get_market_project_full(
    project: &MarketProject,
) -> Result<(MarketProjectFull, Option<String>), String> {
    if project.source == MarketSource::CurseForge {
        let project_id = project
            .curseforge_project_id
            .clone()
            .unwrap_or_else(|| project.id.clone());
        let (full_result, description_result) = tokio::join!(
            get_curseforge_project(&project_id),
            get_curseforge_description(&project_id)
        );
        Ok((full_result?, Some(description_result?)))
    } else {
        let project_id = project
            .modrinth_project_id
            .clone()
            .unwrap_or_else(|| project.id.clone());
        let full = get_modrinth_project(&project_id).await?;
        Ok((full, None))
    }
}
