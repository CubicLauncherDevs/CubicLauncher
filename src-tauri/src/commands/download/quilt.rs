use super::common::{FabricGameVersion, LoaderVersion};
use crate::core::errors::DownloadError;
use crate::core::{HTTP, PathManager};
use crate::services::DownloadQueue;
use aqua::QuiltBatch;
use tracing::info;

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
fn is_quilt_version_stable(version: &str) -> bool {
    let lower = version.to_lowercase();
    !lower.contains("beta") && !lower.contains("alpha") && !lower.contains("rc")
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

pub async fn get_quilt_loader_versions(game_version: String) -> Result<Vec<LoaderVersion>, String> {
    info!(
        "Obteniendo loaders de Quilt para Minecraft {}",
        game_version
    );
    fetch_quilt_loader_versions(&game_version).await
}
