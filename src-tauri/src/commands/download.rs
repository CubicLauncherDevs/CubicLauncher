use crate::core::errors::DownloadError;
use crate::core::{HTTP, PathManager};
use crate::services::DownloadQueue;
use aqua::{FabricBatch, QuiltBatch};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{info, warn};

const MOJANG_MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const MANIFEST_CACHE_TTL_SECS: u64 = 3600;
const FORGE_MAVEN_METADATA_URL: &str =
    "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
const FORGE_PROMOTIONS_URL: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
const NEOFORGE_MAVEN_METADATA_URL: &str =
    "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml";

fn manifest_cache_path() -> std::path::PathBuf {
    PathManager::get()
        .cache_subdir("manifests")
        .join("manifest.crep")
}

fn fabric_cache_path() -> std::path::PathBuf {
    PathManager::get()
        .cache_subdir("manifests")
        .join("fabric.crep")
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MinecraftVersion {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    pub url: String,
    pub time: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MinecraftManifest {
    pub latest: LatestVersions,
    pub versions: Vec<MinecraftVersion>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FabricGameVersion {
    pub version: String,
    pub stable: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LoaderVersion {
    pub version: String,
    pub stable: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ForgeGameVersion {
    pub version_id: String,
    pub game_version: String,
    pub forge_version: String,
    pub stable: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct NeoForgeGameVersion {
    pub version_id: String,
    pub game_version: String,
    pub neoforge_version: String,
    pub stable: bool,
}

#[tauri::command]
pub async fn add_to_queue(version: String) {
    DownloadQueue::get().enqueue(version).await
}

fn manifest_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

async fn download_manifest(cache_path: &Path, url: &str) -> Result<Vec<MinecraftVersion>, String> {
    info!("Descargando manifiesto de versiones desde Mojang");
    let response = HTTP
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| DownloadError::Request(e.to_string()).to_string())?;

    let bytes = response
        .bytes()
        .await
        .map_err(|e| DownloadError::ReadResponse(e.to_string()).to_string())?;

    info!(
        "Manifiesto descargado ({} bytes), cacheando en disco",
        bytes.len()
    );

    let manifest: MinecraftManifest = serde_json::from_slice(&bytes)
        .map_err(|e| DownloadError::ParseJson(e.to_string()).to_string())?;

    info!(
        "Manifiesto parseado: {} versiones disponibles",
        manifest.versions.len()
    );

    let mut repo = ablage::Repo::open(cache_path);
    if let Ok(data) = postcard::to_stdvec(&manifest) {
        repo.put(
            "manifest",
            ablage::Entry {
                version: 1,
                fingerprint: manifest_timestamp(),
                data,
            },
        );
        if let Err(error) = repo.flush() {
            warn!("No se pudo guardar el manifiesto en cache: {error}");
        }
    }

    Ok(manifest.versions)
}

#[tauri::command]
pub async fn get_available_versions() -> Result<Vec<MinecraftVersion>, String> {
    load_manifest_versions(&manifest_cache_path(), MOJANG_MANIFEST_URL, false).await
}

async fn load_manifest_versions(
    cache_path: &Path,
    url: &str,
    force_refresh: bool,
) -> Result<Vec<MinecraftVersion>, String> {
    let repo = ablage::Repo::open(cache_path);
    let mut cached = None;
    let now = manifest_timestamp();

    if let Some(entry) = repo.get("manifest")
        && let Ok(manifest) = postcard::from_bytes::<MinecraftManifest>(&entry.data)
    {
        let timestamp = entry.fingerprint;
        if !force_refresh
            && timestamp > 0
            && timestamp <= now
            && now - timestamp < MANIFEST_CACHE_TTL_SECS
        {
            info!("{} versiones cargadas desde cache", manifest.versions.len());
            return Ok(manifest.versions);
        }
        cached = Some(manifest);
    }

    info!("Actualizando manifiesto de versiones desde Mojang");
    match download_manifest(cache_path, url).await {
        Ok(versions) => Ok(versions),
        Err(error) => {
            if let Some(manifest) = cached {
                warn!("No se pudo actualizar el manifiesto; usando cache: {error}");
                Ok(manifest.versions)
            } else {
                Err(error)
            }
        }
    }
}

#[tauri::command]
pub async fn get_fabric_versions() -> Result<Vec<FabricGameVersion>, String> {
    let cache_path = fabric_cache_path();
    let cache_path2 = cache_path.clone();

    let cached = tokio::task::spawn_blocking(move || -> Option<Vec<FabricGameVersion>> {
        let repo = ablage::Repo::open(&cache_path);
        let entry = repo.get("fabric")?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let cached_time = entry.fingerprint;
        if now.saturating_sub(cached_time) > 3600 {
            return None;
        }
        postcard::from_bytes(&entry.data).ok()
    })
    .await
    .unwrap_or(None);

    if let Some(versions) = cached {
        info!(
            "Usando cache de versiones de Fabric ({} versiones)",
            versions.len()
        );
        return Ok(versions);
    }

    info!("Cache de Fabric expirado o ausente, descargando desde meta.fabricmc.net");
    let url = "https://meta.fabricmc.net/v2/versions/game";
    let response = HTTP
        .get(url)
        .send()
        .await
        .map_err(|e| DownloadError::Request(e.to_string()).to_string())?;

    let versions = response
        .json::<Vec<FabricGameVersion>>()
        .await
        .map_err(|e| DownloadError::ParseJson(e.to_string()).to_string())?;

    info!(
        "{} versiones de Fabric obtenidas, cacheando en disco",
        versions.len()
    );

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let write_versions = versions.clone();
    tokio::task::spawn_blocking(move || {
        let mut repo = ablage::Repo::open(&cache_path2);
        if let Ok(data) = postcard::to_stdvec(&write_versions) {
            repo.put(
                "fabric",
                ablage::Entry {
                    version: 1,
                    fingerprint: now,
                    data,
                },
            );
            let _ = repo.flush();
        }
    })
    .await
    .ok();

    Ok(versions)
}

#[tauri::command]
pub async fn download_fabric(
    game_version: String,
    loader_version: Option<String>,
) -> Result<String, String> {
    info!(
        "Iniciando descarga de Fabric para Minecraft {}",
        game_version
    );

    let loader_version = if let Some(specific) = loader_version {
        specific
    } else {
        FabricBatch::resolve_latest_loader(&game_version)
            .await
            .map_err(|e| DownloadError::Request(e.to_string()).to_string())?
    };

    let fabric_version_id = format!("fabric-loader-{}-{}", loader_version, game_version);
    info!("Loader: {}, ID: {}", loader_version, fabric_version_id);

    DownloadQueue::get()
        .enqueue(fabric_version_id.clone())
        .await;

    Ok(fabric_version_id)
}
#[tauri::command]
pub async fn refresh_versions() -> Result<Vec<MinecraftVersion>, String> {
    info!("Forzando actualizacion del manifiesto de versiones");
    load_manifest_versions(&manifest_cache_path(), MOJANG_MANIFEST_URL, true).await
}

#[tauri::command]
pub async fn get_download_queue() -> Vec<crate::services::DownloadState> {
    crate::services::DownloadQueue::get()
        .get_active_downloads()
        .await
}

fn parse_maven_metadata(xml: &str) -> Vec<String> {
    let mut versions = Vec::new();
    let mut in_versions = false;
    for line in xml.lines() {
        let trimmed = line.trim();
        if trimmed == "<versions>" {
            in_versions = true;
            continue;
        }
        if trimmed == "</versions>" {
            in_versions = false;
            continue;
        }
        if in_versions
            && let Some(ver) = trimmed
                .strip_prefix("<version>")
                .and_then(|s| s.strip_suffix("</version>"))
        {
            versions.push(ver.to_string());
        }
    }
    versions
}

#[derive(Debug, Deserialize)]
struct ForgePromotions {
    promos: std::collections::HashMap<String, String>,
}

struct ForgePromotionVersions {
    recommended: std::collections::HashMap<String, String>,
    latest: std::collections::HashMap<String, String>,
}

async fn fetch_forge_promotion_versions() -> Result<ForgePromotionVersions, String> {
    let response = HTTP
        .get(FORGE_PROMOTIONS_URL)
        .send()
        .await
        .map_err(|e| DownloadError::Request(e.to_string()).to_string())?;

    let promotions: ForgePromotions = response
        .json()
        .await
        .map_err(|e| DownloadError::ParseJson(e.to_string()).to_string())?;

    let mut recommended = std::collections::HashMap::new();
    let mut latest = std::collections::HashMap::new();
    for (key, value) in promotions.promos {
        if let Some(mc_version) = key.strip_suffix("-recommended") {
            recommended.insert(mc_version.to_string(), value);
        } else if let Some(mc_version) = key.strip_suffix("-latest") {
            latest.insert(mc_version.to_string(), value);
        }
    }
    Ok(ForgePromotionVersions {
        recommended,
        latest,
    })
}

fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let parts_a: Vec<u32> = a.split('.').filter_map(|s| s.parse().ok()).collect();
    let parts_b: Vec<u32> = b.split('.').filter_map(|s| s.parse().ok()).collect();
    parts_a.cmp(&parts_b)
}

fn group_forge_versions(
    all_versions: Vec<String>,
    promotions: ForgePromotionVersions,
) -> Vec<ForgeGameVersion> {
    use std::collections::BTreeMap;

    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for v in all_versions {
        let Some(idx) = v.find('-') else {
            continue;
        };
        let mc_part = &v[..idx];
        let rest = &v[idx + 1..];
        if rest.is_empty() || mc_part.is_empty() {
            continue;
        }

        // Strip MC version suffix if present (e.g., "12.17.0.2317-1.9.4" → "12.17.0.2317")
        let suffix = format!("-{mc_part}");
        let forge_part = rest.strip_suffix(&suffix).unwrap_or(rest);

        if !forge_part.is_empty() {
            groups
                .entry(mc_part.to_string())
                .or_default()
                .push(forge_part.to_string());
        }
    }

    let mut result = Vec::new();
    // BTreeMap iterates mc_versions in ascending order; reverse so newest MC versions come first.
    for (mc_version, mut forge_versions) in groups.into_iter().rev() {
        let recommended_for_mc = promotions.recommended.get(&mc_version);
        let latest_for_mc = promotions.latest.get(&mc_version);
        // Sort by version and reverse so newest Forge builds come first.
        forge_versions.sort_by(|a, b| version_cmp(a, b));
        for forge_version in forge_versions.into_iter().rev() {
            let stable = if let Some(rec) = recommended_for_mc {
                rec == &forge_version
            } else if let Some(latest) = latest_for_mc {
                latest == &forge_version
            } else {
                false
            };
            let version_id = format!("{mc_version}-forge-{forge_version}");
            result.push(ForgeGameVersion {
                version_id,
                game_version: mc_version.clone(),
                forge_version,
                stable,
            });
        }
    }
    result
}

async fn fetch_forge_versions_from_maven() -> Result<Vec<ForgeGameVersion>, String> {
    let (maven_response, promotions) = tokio::join!(
        async {
            let response = HTTP
                .get(FORGE_MAVEN_METADATA_URL)
                .send()
                .await
                .map_err(|e| DownloadError::Request(e.to_string()).to_string())?;
            response
                .text()
                .await
                .map_err(|e| DownloadError::ReadResponse(e.to_string()).to_string())
        },
        fetch_forge_promotion_versions(),
    );

    let xml = maven_response?;
    let promotions = promotions?;
    let all_versions = parse_maven_metadata(&xml);
    info!(
        "Forge maven-metadata.xml parseado: {} versiones totales",
        all_versions.len()
    );
    let mut versions = group_forge_versions(all_versions, promotions);
    versions.retain(|version| !zellkern::is_legacy_minecraft(&version.game_version));
    Ok(versions)
}

async fn fetch_legacy_forge_versions(refresh: bool) -> Result<Vec<ForgeGameVersion>, String> {
    let entries = crate::services::legacyforge::versions(refresh).await?;
    let recommended: std::collections::HashSet<String> = entries
        .iter()
        .filter(|entry| entry.recommended)
        .map(|entry| entry.minecraft.clone())
        .collect();
    Ok(entries
        .into_iter()
        .map(|entry| {
            let version_id = entry.version_id();
            let prefix = format!("{}-forge-", entry.minecraft);
            let stable = if recommended.contains(&entry.minecraft) {
                entry.recommended
            } else {
                entry.latest
            };
            ForgeGameVersion {
                forge_version: version_id
                    .strip_prefix(&prefix)
                    .unwrap_or(&version_id)
                    .to_string(),
                version_id,
                game_version: entry.minecraft,
                stable,
            }
        })
        .collect())
}

fn get_forge_cache_path() -> std::path::PathBuf {
    PathManager::get()
        .cache_subdir("manifests")
        .join("forge_v4.crep")
}

async fn read_forge_cache() -> Option<Vec<ForgeGameVersion>> {
    let cache_path = get_forge_cache_path();
    tokio::task::spawn_blocking(move || {
        let repo = ablage::Repo::open(&cache_path);
        let entry = repo.get("forge")?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let cached_time = entry.fingerprint;
        if now.saturating_sub(cached_time) > 3600 {
            return None;
        }
        postcard::from_bytes(&entry.data).ok()
    })
    .await
    .unwrap_or(None)
}

async fn write_forge_cache(versions: &[ForgeGameVersion]) {
    let cache_path = get_forge_cache_path();
    let versions = versions.to_vec();
    tokio::task::spawn_blocking(move || {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut repo = ablage::Repo::open(&cache_path);
        if let Ok(data) = postcard::to_stdvec(&versions) {
            repo.put(
                "forge",
                ablage::Entry {
                    version: 1,
                    fingerprint: now,
                    data,
                },
            );
            let _ = repo.flush();
        }
    })
    .await
    .ok();
}

#[tauri::command]
pub async fn get_forge_versions() -> Result<Vec<ForgeGameVersion>, String> {
    if let Some(versions) = read_forge_cache().await {
        info!(
            "Usando cache de versiones de Forge ({} versiones)",
            versions.len()
        );
        return Ok(versions);
    }

    info!("Cache de Forge ausente, descargando metadatos de Forge");
    let (modern, legacy) = tokio::join!(
        fetch_forge_versions_from_maven(),
        fetch_legacy_forge_versions(false)
    );
    let mut versions = match modern {
        Ok(versions) => versions,
        Err(error) if legacy.is_err() => return Err(error),
        Err(error) => {
            warn!("No se pudo consultar Forge moderno: {error}");
            Vec::new()
        }
    };
    match legacy {
        Ok(legacy) => versions.extend(legacy),
        Err(error) => warn!("No se pudo consultar LegacyForge: {error}"),
    }
    write_forge_cache(&versions).await;
    Ok(versions)
}

#[tauri::command]
pub async fn refresh_forge_versions() -> Result<Vec<ForgeGameVersion>, String> {
    info!("Forzando actualizacion de versiones de Forge");
    let cache_path = get_forge_cache_path();
    tokio::task::spawn_blocking(move || {
        let mut repo = ablage::Repo::open(&cache_path);
        repo.remove("forge");
        let _ = repo.flush();
    })
    .await
    .ok();

    let (modern, legacy) = tokio::join!(
        fetch_forge_versions_from_maven(),
        fetch_legacy_forge_versions(true)
    );
    let mut versions = match modern {
        Ok(versions) => versions,
        Err(error) if legacy.is_err() => return Err(error),
        Err(error) => {
            warn!("No se pudo consultar Forge moderno: {error}");
            Vec::new()
        }
    };
    match legacy {
        Ok(legacy) => versions.extend(legacy),
        Err(error) => warn!("No se pudo consultar LegacyForge: {error}"),
    }
    write_forge_cache(&versions).await;
    Ok(versions)
}

// ─── NeoForge ─────────────────────────────────────────────────────────────────

fn is_neoforge_version_stable(version: &str) -> bool {
    let lower = version.to_lowercase();
    !lower.contains("beta") && !lower.contains("alpha") && !lower.contains("rc")
}

fn parse_neoforge_game_version(loader_version: &str) -> Option<String> {
    // NeoForge versions are either:
    // - 20.2.29[-beta]  -> 1.20.2
    // - 26.1.0.10[-beta] -> 26.1.0
    let numeric = loader_version.split('-').next()?;
    let parts: Vec<u32> = numeric.split('.').filter_map(|s| s.parse().ok()).collect();
    if parts.len() < 2 {
        return None;
    }
    let major_or_year = parts[0];
    let minor = parts[1];

    if major_or_year >= 26 {
        let hotfix = *parts.get(2)?;
        if hotfix == 0 {
            Some(format!("{major_or_year}.{minor}"))
        } else {
            Some(format!("{major_or_year}.{minor}.{hotfix}"))
        }
    } else if minor == 0 {
        Some(format!("1.{major_or_year}"))
    } else {
        Some(format!("1.{major_or_year}.{minor}"))
    }
}

fn group_neoforge_versions(all_versions: Vec<String>) -> Vec<NeoForgeGameVersion> {
    use std::collections::BTreeMap;

    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for v in all_versions {
        let Some(game_version) = parse_neoforge_game_version(&v) else {
            continue;
        };
        groups.entry(game_version).or_default().push(v);
    }

    let mut result = Vec::new();
    for (game_version, mut neoforge_versions) in groups.into_iter().rev() {
        neoforge_versions.sort_by(|a, b| version_cmp(a, b));
        let has_stable = neoforge_versions
            .iter()
            .any(|v| is_neoforge_version_stable(v));
        for (idx, neoforge_version) in neoforge_versions.into_iter().rev().enumerate() {
            let stable = if has_stable {
                is_neoforge_version_stable(&neoforge_version)
            } else {
                idx == 0
            };
            let version_id = format!("{game_version}-neoforge-{neoforge_version}");
            result.push(NeoForgeGameVersion {
                version_id,
                game_version: game_version.clone(),
                neoforge_version,
                stable,
            });
        }
    }
    result
}

async fn fetch_neoforge_versions_from_maven() -> Result<Vec<NeoForgeGameVersion>, String> {
    let response = HTTP
        .get(NEOFORGE_MAVEN_METADATA_URL)
        .send()
        .await
        .map_err(|e| DownloadError::Request(e.to_string()).to_string())?;

    let xml = response
        .text()
        .await
        .map_err(|e| DownloadError::ReadResponse(e.to_string()).to_string())?;

    let all_versions = parse_maven_metadata(&xml);
    info!(
        "NeoForge maven-metadata.xml parseado: {} versiones totales",
        all_versions.len()
    );
    Ok(group_neoforge_versions(all_versions))
}

fn get_neoforge_cache_path() -> std::path::PathBuf {
    PathManager::get()
        .cache_subdir("manifests")
        .join("neoforge_v3.crep")
}

async fn read_neoforge_cache() -> Option<Vec<NeoForgeGameVersion>> {
    let cache_path = get_neoforge_cache_path();
    tokio::task::spawn_blocking(move || {
        let repo = ablage::Repo::open(&cache_path);
        let entry = repo.get("neoforge")?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let cached_time = entry.fingerprint;
        if now.saturating_sub(cached_time) > 3600 {
            return None;
        }
        postcard::from_bytes(&entry.data).ok()
    })
    .await
    .unwrap_or(None)
}

async fn write_neoforge_cache(versions: &[NeoForgeGameVersion]) {
    let cache_path = get_neoforge_cache_path();
    let versions = versions.to_vec();
    tokio::task::spawn_blocking(move || {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut repo = ablage::Repo::open(&cache_path);
        if let Ok(data) = postcard::to_stdvec(&versions) {
            repo.put(
                "neoforge",
                ablage::Entry {
                    version: 1,
                    fingerprint: now,
                    data,
                },
            );
            let _ = repo.flush();
        }
    })
    .await
    .ok();
}

#[tauri::command]
pub async fn get_neoforge_versions() -> Result<Vec<NeoForgeGameVersion>, String> {
    if let Some(versions) = read_neoforge_cache().await {
        info!(
            "Usando cache de versiones de NeoForge ({} versiones)",
            versions.len()
        );
        return Ok(versions);
    }

    info!("Cache de NeoForge ausente, descargando desde maven.neoforged.net");
    let versions = fetch_neoforge_versions_from_maven().await?;
    write_neoforge_cache(&versions).await;
    Ok(versions)
}

#[tauri::command]
pub async fn refresh_neoforge_versions() -> Result<Vec<NeoForgeGameVersion>, String> {
    info!("Forzando actualizacion de versiones de NeoForge");
    let cache_path = get_neoforge_cache_path();
    tokio::task::spawn_blocking(move || {
        let mut repo = ablage::Repo::open(&cache_path);
        repo.remove("neoforge");
        let _ = repo.flush();
    })
    .await
    .ok();

    let versions = fetch_neoforge_versions_from_maven().await?;
    write_neoforge_cache(&versions).await;
    Ok(versions)
}

#[tauri::command]
pub async fn download_neoforge(
    game_version: String,
    neoforge_version: String,
) -> Result<String, String> {
    info!(
        "Iniciando descarga de NeoForge {} para Minecraft {}",
        neoforge_version, game_version
    );

    let version_id = format!("{game_version}-neoforge-{neoforge_version}");
    info!("ID de version: {}", version_id);

    DownloadQueue::get().enqueue(version_id.clone()).await;

    Ok(version_id)
}

// ─── Quilt ────────────────────────────────────────────────────────────────────

fn quilt_cache_path() -> std::path::PathBuf {
    PathManager::get()
        .cache_subdir("manifests")
        .join("quilt.crep")
}

async fn read_quilt_cache() -> Option<Vec<FabricGameVersion>> {
    let cache_path = quilt_cache_path();
    tokio::task::spawn_blocking(move || {
        let repo = ablage::Repo::open(&cache_path);
        let entry = repo.get("quilt")?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let cached_time = entry.fingerprint;
        if now.saturating_sub(cached_time) > 3600 {
            return None;
        }
        postcard::from_bytes(&entry.data).ok()
    })
    .await
    .unwrap_or(None)
}

async fn write_quilt_cache(versions: &[FabricGameVersion]) {
    let cache_path = quilt_cache_path();
    let versions = versions.to_vec();
    tokio::task::spawn_blocking(move || {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut repo = ablage::Repo::open(&cache_path);
        if let Ok(data) = postcard::to_stdvec(&versions) {
            repo.put(
                "quilt",
                ablage::Entry {
                    version: 1,
                    fingerprint: now,
                    data,
                },
            );
            let _ = repo.flush();
        }
    })
    .await
    .ok();
}

#[tauri::command]
pub async fn get_quilt_versions() -> Result<Vec<FabricGameVersion>, String> {
    if let Some(versions) = read_quilt_cache().await {
        info!(
            "Usando cache de versiones de Quilt ({} versiones)",
            versions.len()
        );
        return Ok(versions);
    }

    info!("Cache de Quilt ausente, descargando desde meta.quiltmc.org");
    let url = "https://meta.quiltmc.org/v3/versions/game";
    let response = HTTP
        .get(url)
        .send()
        .await
        .map_err(|e| DownloadError::Request(e.to_string()).to_string())?;

    let versions = response
        .json::<Vec<FabricGameVersion>>()
        .await
        .map_err(|e| DownloadError::ParseJson(e.to_string()).to_string())?;

    info!(
        "{} versiones de Quilt obtenidas, cacheando en disco",
        versions.len()
    );

    write_quilt_cache(&versions).await;

    Ok(versions)
}

#[tauri::command]
pub async fn refresh_quilt_versions() -> Result<Vec<FabricGameVersion>, String> {
    info!("Forzando actualizacion de versiones de Quilt");
    let cache_path = quilt_cache_path();
    tokio::task::spawn_blocking(move || {
        let mut repo = ablage::Repo::open(&cache_path);
        repo.remove("quilt");
        let _ = repo.flush();
    })
    .await
    .ok();

    let url = "https://meta.quiltmc.org/v3/versions/game";
    let response = HTTP
        .get(url)
        .send()
        .await
        .map_err(|e| DownloadError::Request(e.to_string()).to_string())?;

    let versions = response
        .json::<Vec<FabricGameVersion>>()
        .await
        .map_err(|e| DownloadError::ParseJson(e.to_string()).to_string())?;

    write_quilt_cache(&versions).await;
    Ok(versions)
}

#[tauri::command]
pub async fn download_quilt(
    game_version: String,
    loader_version: Option<String>,
) -> Result<String, String> {
    info!(
        "Iniciando descarga de Quilt para Minecraft {}",
        game_version
    );

    let loader_version = if let Some(specific) = loader_version {
        specific
    } else {
        QuiltBatch::resolve_latest_loader(&game_version)
            .await
            .map_err(|e| DownloadError::Request(e.to_string()).to_string())?
    };

    let quilt_version_id = format!("quilt-loader-{}-{}", loader_version, game_version);
    info!("Loader: {}, ID: {}", loader_version, quilt_version_id);

    DownloadQueue::get().enqueue(quilt_version_id.clone()).await;

    Ok(quilt_version_id)
}

// ─── Loader versions per game version ───────────────────────────────────────

fn is_quilt_version_stable(version: &str) -> bool {
    let lower = version.to_lowercase();
    !lower.contains("beta") && !lower.contains("alpha") && !lower.contains("rc")
}

async fn fetch_fabric_loader_versions(game_version: &str) -> Result<Vec<LoaderVersion>, String> {
    let url = format!("https://meta.fabricmc.net/v2/versions/loader/{game_version}");
    let response = HTTP
        .get(&url)
        .send()
        .await
        .map_err(|e| DownloadError::Request(e.to_string()).to_string())?;

    let json: serde_json::Value = response
        .json()
        .await
        .map_err(|e| DownloadError::ParseJson(e.to_string()).to_string())?;

    let mut versions = Vec::new();
    if let Some(arr) = json.as_array() {
        for entry in arr {
            let loader = entry.get("loader");
            let version = loader
                .and_then(|l| l.get("version"))
                .and_then(|v| v.as_str());
            let stable = loader
                .and_then(|l| l.get("stable"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if let Some(version) = version {
                versions.push(LoaderVersion {
                    version: version.to_string(),
                    stable,
                });
            }
        }
    }

    Ok(versions)
}

#[tauri::command]
pub async fn get_fabric_loader_versions(
    game_version: String,
) -> Result<Vec<LoaderVersion>, String> {
    info!(
        "Obteniendo loaders de Fabric para Minecraft {}",
        game_version
    );
    fetch_fabric_loader_versions(&game_version).await
}

async fn fetch_quilt_loader_versions(game_version: &str) -> Result<Vec<LoaderVersion>, String> {
    let url = format!("https://meta.quiltmc.org/v3/versions/loader/{game_version}");
    let response = HTTP
        .get(&url)
        .send()
        .await
        .map_err(|e| DownloadError::Request(e.to_string()).to_string())?;

    let json: serde_json::Value = response
        .json()
        .await
        .map_err(|e| DownloadError::ParseJson(e.to_string()).to_string())?;

    let mut versions = Vec::new();
    if let Some(arr) = json.as_array() {
        for entry in arr {
            if let Some(version) = entry
                .get("loader")
                .and_then(|l| l.get("version"))
                .and_then(|v| v.as_str())
            {
                versions.push(LoaderVersion {
                    version: version.to_string(),
                    stable: is_quilt_version_stable(version),
                });
            }
        }
    }

    Ok(versions)
}

#[tauri::command]
pub async fn get_quilt_loader_versions(game_version: String) -> Result<Vec<LoaderVersion>, String> {
    info!(
        "Obteniendo loaders de Quilt para Minecraft {}",
        game_version
    );
    fetch_quilt_loader_versions(&game_version).await
}

// ─── Catálogo agrupado ───────────────────────────────────────────────────────
//
// El selector de versiones pinta "versión de Minecraft → versiones del loader".
// Agrupar y ordenar eso en JS costaba decenas de milisegundos de hilo de UI con
// las listas reales (Forge ronda las 5.000 builds), así que el orden se decide
// aquí y el front solo recorre el resultado.
//
// catalog_version_cmp replica el comparador que usaba el front para que la lista
// se vea exactamente igual: tramos numéricos separados por puntos y, si empatan,
// comparación con números dentro del texto.

#[derive(Debug, Clone, Serialize)]
pub struct LoaderDisplayVersion {
    pub version_id: String,
    pub display_version: String,
    pub game_version: String,
    pub stable: bool,
}

#[derive(Debug, Serialize)]
pub struct LoaderVersionGroup {
    pub game_version: String,
    pub has_stable: bool,
    pub versions: Vec<LoaderDisplayVersion>,
}

#[derive(Debug, Serialize)]
pub struct LoaderVersionCatalog {
    pub games: Vec<LoaderVersionGroup>,
}

/// parseInt(tramo, 10) || 0: signo opcional, dígitos iniciales y 0 si no hay.
fn parse_js_int(segment: &str) -> i64 {
    let bytes = segment.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    let negative = index < bytes.len() && bytes[index] == b'-';
    if index < bytes.len() && (bytes[index] == b'-' || bytes[index] == b'+') {
        index += 1;
    }
    let start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == start {
        return 0;
    }
    let value = digit_run_value(&bytes[start..index]);
    if negative { -value } else { value }
}

fn digit_run_value(bytes: &[u8]) -> i64 {
    let mut value: i64 = 0;
    for byte in bytes {
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(byte - b'0'));
    }
    value
}

/// Compara como localeCompare con numeric: true: los tramos de dígitos cuentan
/// como números y el resto como texto sin distinguir mayúsculas.
fn natural_cmp(left: &str, right: &str) -> Ordering {
    let left = left.as_bytes();
    let right = right.as_bytes();
    let (mut i, mut j) = (0, 0);
    while i < left.len() && j < right.len() {
        if left[i].is_ascii_digit() && right[j].is_ascii_digit() {
            let left_start = i;
            while i < left.len() && left[i].is_ascii_digit() {
                i += 1;
            }
            let right_start = j;
            while j < right.len() && right[j].is_ascii_digit() {
                j += 1;
            }
            let ordering =
                digit_run_value(&left[left_start..i]).cmp(&digit_run_value(&right[right_start..j]));
            if ordering != Ordering::Equal {
                return ordering;
            }
        } else {
            let ordering = left[i]
                .to_ascii_lowercase()
                .cmp(&right[j].to_ascii_lowercase());
            if ordering != Ordering::Equal {
                return ordering;
            }
            i += 1;
            j += 1;
        }
    }
    (left.len() - i).cmp(&(right.len() - j))
}

fn catalog_version_cmp(a: &str, b: &str) -> Ordering {
    let a_parts: Vec<i64> = a.split('.').map(parse_js_int).collect();
    let b_parts: Vec<i64> = b.split('.').map(parse_js_int).collect();
    for index in 0..a_parts.len().max(b_parts.len()) {
        let difference =
            b_parts.get(index).copied().unwrap_or(0) - a_parts.get(index).copied().unwrap_or(0);
        match difference.cmp(&0) {
            Ordering::Equal => continue,
            ordering => return ordering,
        }
    }
    natural_cmp(b, a)
}

fn build_version_catalog(
    entries: impl Iterator<Item = (String, String, String, bool)>,
) -> LoaderVersionCatalog {
    // El orden de aparición de los grupos es el que decidía el front en caso de
    // empate, así que se conserva en vez de usar un mapa ordenado.
    let mut game_order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<LoaderDisplayVersion>> = HashMap::new();
    for (version_id, game_version, display_version, stable) in entries {
        if game_version.is_empty() {
            continue;
        }
        let version = LoaderDisplayVersion {
            version_id,
            display_version,
            game_version: game_version.clone(),
            stable,
        };
        match groups.get_mut(&game_version) {
            Some(versions) => versions.push(version),
            None => {
                game_order.push(game_version.clone());
                groups.insert(game_version, vec![version]);
            }
        }
    }

    for versions in groups.values_mut() {
        versions.sort_by(|a, b| {
            b.stable
                .cmp(&a.stable)
                .then_with(|| catalog_version_cmp(&a.display_version, &b.display_version))
        });
    }
    game_order.sort_by(|a, b| catalog_version_cmp(a, b));

    let games = game_order
        .into_iter()
        .map(|game_version| {
            let versions = groups.remove(&game_version).unwrap_or_default();
            let has_stable = versions.iter().any(|version| version.stable);
            LoaderVersionGroup {
                game_version,
                has_stable,
                versions,
            }
        })
        .collect();

    LoaderVersionCatalog { games }
}

#[tauri::command]
pub async fn get_loader_version_catalog(
    loader: String,
    refresh: Option<bool>,
) -> Result<LoaderVersionCatalog, String> {
    let refresh = refresh.unwrap_or(false);
    match loader.as_str() {
        "forge" => {
            let versions = if refresh {
                refresh_forge_versions().await?
            } else {
                get_forge_versions().await?
            };
            Ok(build_version_catalog(versions.into_iter().map(|v| {
                (v.version_id, v.game_version, v.forge_version, v.stable)
            })))
        }
        "neoforge" => {
            let versions = if refresh {
                refresh_neoforge_versions().await?
            } else {
                get_neoforge_versions().await?
            };
            Ok(build_version_catalog(versions.into_iter().map(|v| {
                (v.version_id, v.game_version, v.neoforge_version, v.stable)
            })))
        }
        "optifine" => {
            let versions = if refresh {
                super::optifine::refresh_optifine_versions().await?
            } else {
                super::optifine::get_optifine_versions().await?
            };
            Ok(build_version_catalog(versions.into_iter().map(|v| {
                (v.version_id, v.game_version, v.optifine_version, v.stable)
            })))
        }
        other => Err(format!(
            "El loader \"{other}\" no tiene catálogo de versiones agrupado"
        )),
    }
}

#[cfg(test)]
#[path = "../tests/commands/download.rs"]
mod tests;
