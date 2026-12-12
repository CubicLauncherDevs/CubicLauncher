use super::common::{FabricGameVersion, LoaderVersion};
use crate::core::errors::DownloadError;
use crate::core::{HTTP, PathManager};
use crate::services::DownloadQueue;
use aqua::FabricBatch;
use tracing::info;

fn fabric_cache_path() -> std::path::PathBuf {
    PathManager::get()
        .cache_subdir("manifests")
        .join("fabric.crep")
}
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

pub async fn get_fabric_loader_versions(
    game_version: String,
) -> Result<Vec<LoaderVersion>, String> {
    info!(
        "Obteniendo loaders de Fabric para Minecraft {}",
        game_version
    );
    fetch_fabric_loader_versions(&game_version).await
}
