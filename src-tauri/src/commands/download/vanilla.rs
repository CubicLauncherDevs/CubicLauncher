use super::common::{
    MANIFEST_CACHE_TTL_SECS, MinecraftManifest, MinecraftVersion, manifest_timestamp,
};
use crate::core::errors::DownloadError;
use crate::core::{HTTP, PathManager};
use crate::services::DownloadQueue;
use std::path::Path;
use tracing::{info, warn};

const MOJANG_MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

fn manifest_cache_path() -> std::path::PathBuf {
    PathManager::get()
        .cache_subdir("manifests")
        .join("manifest.crep")
}
pub async fn add_to_queue(version: String) {
    DownloadQueue::get().enqueue(version).await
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

pub async fn get_available_versions() -> Result<Vec<MinecraftVersion>, String> {
    load_manifest_versions(&manifest_cache_path(), MOJANG_MANIFEST_URL, false).await
}

pub(crate) async fn load_manifest_versions(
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
pub async fn refresh_versions() -> Result<Vec<MinecraftVersion>, String> {
    info!("Forzando actualizacion del manifiesto de versiones");
    load_manifest_versions(&manifest_cache_path(), MOJANG_MANIFEST_URL, true).await
}

pub async fn get_download_queue() -> Vec<crate::services::DownloadState> {
    crate::services::DownloadQueue::get()
        .get_active_downloads()
        .await
}
