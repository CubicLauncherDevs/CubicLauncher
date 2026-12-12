use super::common::{ForgeGameVersion, parse_maven_metadata, version_cmp};
use crate::core::errors::DownloadError;
use crate::core::{HTTP, PathManager};
use serde::Deserialize;
use tracing::{info, warn};

const FORGE_MAVEN_METADATA_URL: &str =
    "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
const FORGE_PROMOTIONS_URL: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";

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
