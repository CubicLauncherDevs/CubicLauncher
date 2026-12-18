use std::path::PathBuf;

use aqua::{
    DownloadHandle, DownloadManager, DownloadProgress, DownloadStage, FabricBatch, ForgeBatch,
    NeoForgeBatch, QuiltBatch, infer_java_version,
};
use serde::Deserialize;

use super::instances::{Instance, cubic_home, load_settings_document};
use super::java;

pub const MAX_INSTANCE_NAME_LEN: usize = 24;

#[derive(Debug, Clone, Deserialize)]
pub struct McVersion {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
}

#[derive(Debug, Deserialize)]
struct MojangManifest {
    versions: Vec<McVersion>,
}

pub async fn fetch_vanilla_versions() -> Result<Vec<McVersion>, String> {
    let response = reqwest::Client::new()
        .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?;
    let manifest: MojangManifest = response.json().await.map_err(|error| error.to_string())?;
    Ok(manifest.versions)
}

pub async fn fetch_loader_versions(loader: &str, mc_version: &str) -> Result<Vec<String>, String> {
    let client = reqwest::Client::new();
    match loader {
        "fabric" => {
            let url = format!("https://meta.fabricmc.net/v2/versions/loader/{mc_version}");
            let response = client
                .get(url)
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(|error| error.to_string())?;
            let json: serde_json::Value =
                response.json().await.map_err(|error| error.to_string())?;
            Ok(parse_loader_json(&json))
        }
        "quilt" => {
            let url = format!("https://meta.quiltmc.org/v3/versions/loader/{mc_version}");
            let response = client
                .get(url)
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(|error| error.to_string())?;
            let json: serde_json::Value =
                response.json().await.map_err(|error| error.to_string())?;
            Ok(parse_loader_json(&json))
        }
        "forge" => {
            let xml = client
                .get("https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml")
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(|error| error.to_string())?
                .text()
                .await
                .map_err(|error| error.to_string())?;
            let prefix = format!("{mc_version}-");
            let mut versions: Vec<String> = parse_maven_metadata(&xml)
                .into_iter()
                .filter_map(|value| {
                    let rest = value.strip_prefix(&prefix)?;
                    let suffix = format!("-{mc_version}");
                    let forge = rest.strip_suffix(&suffix).unwrap_or(rest);
                    (!forge.is_empty()).then(|| forge.to_string())
                })
                .collect();
            versions.sort_by(|a, b| version_cmp(a, b));
            versions.reverse();
            Ok(versions)
        }
        "neoforge" => {
            let xml = client
                .get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml")
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(|error| error.to_string())?
                .text()
                .await
                .map_err(|error| error.to_string())?;
            let mut versions: Vec<String> = parse_maven_metadata(&xml)
                .into_iter()
                .filter(|value| parse_neoforge_game_version(value).as_deref() == Some(mc_version))
                .collect();
            versions.sort_by(|a, b| version_cmp(a, b));
            versions.reverse();
            Ok(versions)
        }
        _ => Ok(Vec::new()),
    }
}

fn parse_loader_json(json: &serde_json::Value) -> Vec<String> {
    json.as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| {
                    entry
                        .get("loader")
                        .and_then(|loader| loader.get("version"))
                        .and_then(|version| version.as_str())
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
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
            && let Some(version) = trimmed
                .strip_prefix("<version>")
                .and_then(|value| value.strip_suffix("</version>"))
        {
            versions.push(version.to_string());
        }
    }
    versions
}

fn parse_neoforge_game_version(loader_version: &str) -> Option<String> {
    let numeric = loader_version.split('-').next()?;
    let parts: Vec<u32> = numeric.split('.').filter_map(|s| s.parse().ok()).collect();
    if parts.len() < 2 {
        return None;
    }
    let major = parts[0];
    let minor = parts[1];
    if major >= 26 {
        let hotfix = *parts.get(2)?;
        if hotfix == 0 {
            Some(format!("{major}.{minor}"))
        } else {
            Some(format!("{major}.{minor}.{hotfix}"))
        }
    } else if minor == 0 {
        Some(format!("1.{major}"))
    } else {
        Some(format!("1.{major}.{minor}"))
    }
}

fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let a_parts: Vec<u32> = a
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|s| s.parse().ok())
        .collect();
    let b_parts: Vec<u32> = b
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|s| s.parse().ok())
        .collect();
    for index in 0..a_parts.len().max(b_parts.len()) {
        let left = a_parts.get(index).copied().unwrap_or(0);
        let right = b_parts.get(index).copied().unwrap_or(0);
        match left.cmp(&right) {
            std::cmp::Ordering::Equal => {}
            order => return order,
        }
    }
    a.cmp(b)
}

pub fn instances_root() -> PathBuf {
    let doc = load_settings_document();
    if let Some(custom) = doc
        .get("custom_instances_dir")
        .and_then(serde_json::Value::as_str)
        .filter(|path| !path.is_empty())
    {
        let path = PathBuf::from(custom);
        if path.is_absolute() {
            return path;
        }
    }
    cubic_home().join("instances")
}

pub fn validate_instance_name(name: &str) -> Result<(), &'static str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Escribe un nombre para la instancia");
    }
    if trimmed.chars().count() > MAX_INSTANCE_NAME_LEN {
        return Err("El nombre es demasiado largo");
    }
    if trimmed.contains("..")
        || trimmed
            .chars()
            .any(|c| matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err("El nombre tiene caracteres inválidos");
    }
    Ok(())
}

pub async fn create_instance(name: String, version: String) -> Result<Instance, String> {
    let name = name.trim().to_string();
    validate_instance_name(&name).map_err(str::to_string)?;
    zellkern::path_security::validate_version(&version).map_err(|error| error.to_string())?;
    let root = instances_root();
    tokio::fs::create_dir_all(&root)
        .await
        .map_err(|error| error.to_string())?;
    let dir = root.join(&name);
    if dir.exists() {
        return Err("Ya existe una instancia con ese nombre".to_string());
    }
    tokio::fs::create_dir(&dir)
        .await
        .map_err(|error| error.to_string())?;
    let uuid = uuid::Uuid::new_v4().to_string();
    let data = serde_json::json!({
        "name": name,
        "version": version,
        "last_played": 0,
        "playtime_seconds": 0,
        "last_launch_ms": 0,
        "min_memory": null,
        "max_memory": null,
        "cover_image": null,
        "icon": null,
        "uuid": uuid,
        "overrides": null,
        "pinned": false,
    });
    let content = serde_json::to_vec_pretty(&data).map_err(|error| error.to_string())?;
    if let Err(error) = tokio::fs::write(dir.join("instance.cub"), content).await {
        let _ = tokio::fs::remove_dir_all(&dir).await;
        return Err(error.to_string());
    }
    let game = zellkern::GameVersion::from_version_id(&version);
    Ok(Instance {
        uuid,
        name,
        version,
        mc_version: game.mc_version,
        loader: game.loader.name().to_string(),
        icon: None,
        pinned: false,
        running: false,
        path: dir.to_string_lossy().to_string(),
        playtime_seconds: 0,
    })
}

pub async fn install_version(
    loader: String,
    mc_version: String,
    loader_version: Option<String>,
) -> Result<(), String> {
    let key = final_version_id(&loader, &mc_version, loader_version.as_deref());
    super::downloads::start(key.clone(), format!("Minecraft {mc_version}"));
    let result = install_inner(&loader, &mc_version, loader_version.as_deref(), &key).await;
    match &result {
        Ok(()) => super::downloads::finish(&key),
        Err(error) => super::downloads::fail(&key, error.clone()),
    }
    result
}

pub fn final_version_id(loader: &str, mc_version: &str, loader_version: Option<&str>) -> String {
    match (loader, loader_version) {
        ("fabric", Some(version)) => {
            format!("fabric-loader-{version}-{mc_version}")
        }
        ("quilt", Some(version)) => format!("quilt-loader-{version}-{mc_version}"),
        ("forge", Some(version)) => format!("{mc_version}-forge-{version}"),
        ("neoforge", Some(version)) => format!("{mc_version}-neoforge-{version}"),
        _ => mc_version.to_string(),
    }
}

async fn install_inner(
    loader: &str,
    mc_version: &str,
    loader_version: Option<&str>,
    key: &str,
) -> Result<(), String> {
    let shared = super::java::shared_dir();
    let manager = DownloadManager::new(shared.clone());
    if loader == "vanilla" {
        let handle = manager
            .prepare(mc_version)
            .await
            .map_err(|error| error.to_string())?;
        return download_with_progress(handle, key, 0.0, 100.0).await;
    }
    let loader_version = loader_version.ok_or_else(|| "Selecciona una versión del loader".to_string())?;
    let base = manager
        .prepare(mc_version)
        .await
        .map_err(|error| error.to_string())?;
    download_with_progress(base, key, 0.0, 45.0).await?;
    let handle = match loader {
        "fabric" => {
            let batch = FabricBatch::new(&shared, mc_version, loader_version)
                .await
                .map_err(|error| error.to_string())?;
            manager
                .prepare_batch(Box::new(batch))
                .await
                .map_err(|error| error.to_string())?
        }
        "quilt" => {
            let batch = QuiltBatch::new(&shared, mc_version, loader_version)
                .await
                .map_err(|error| error.to_string())?;
            manager
                .prepare_batch(Box::new(batch))
                .await
                .map_err(|error| error.to_string())?
        }
        "forge" => {
            let java_path = managed_java_path(mc_version);
            let url = ForgeBatch::resolve_installer_url(mc_version, loader_version);
            let batch = ForgeBatch::new(&shared, mc_version, loader_version, &url, java_path)
                .await
                .map_err(|error| error.to_string())?;
            manager
                .prepare_batch(Box::new(batch))
                .await
                .map_err(|error| error.to_string())?
        }
        "neoforge" => {
            let java_path = managed_java_path(mc_version);
            let url = NeoForgeBatch::resolve_installer_url(loader_version);
            let batch = NeoForgeBatch::new(&shared, mc_version, loader_version, &url, java_path)
                .await
                .map_err(|error| error.to_string())?;
            manager
                .prepare_batch(Box::new(batch))
                .await
                .map_err(|error| error.to_string())?
        }
        _ => return Err("Loader no soportado".to_string()),
    };
    download_with_progress(handle, key, 45.0, 100.0).await
}

fn managed_java_path(mc_version: &str) -> Option<PathBuf> {
    let major = infer_java_version(
        &zellkern::GameVersion::from_version_id(mc_version).mc_version,
    );
    let path = java::runtime_binary(major);
    path.is_file().then_some(path)
}

async fn download_with_progress(
    handle: DownloadHandle,
    key: &str,
    start: f32,
    end: f32,
) -> Result<(), String> {
    let (progress_tx, mut progress_rx) =
        tokio::sync::watch::channel(DownloadProgress::empty(0));
    let progress_key = key.to_string();
    let progress_task = tokio::spawn(async move {
        while progress_rx.changed().await.is_ok() {
            let progress = progress_rx.borrow().clone();
            let percent = download_percent(&progress);
            let scaled = start + percent / 100.0 * (end - start);
            super::downloads::progress(
                &progress_key,
                scaled,
                Some(stage_label(&progress.stage).to_string()),
            );
        }
    });
    let result = handle
        .download_all(Some(progress_tx))
        .await
        .map_err(|error| error.to_string());
    progress_task.abort();
    result
}

fn download_percent(progress: &DownloadProgress) -> f32 {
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

fn stage_label(stage: &DownloadStage) -> &'static str {
    match stage {
        DownloadStage::Resolving => "Resolviendo",
        DownloadStage::Library => "Descargando librerías",
        DownloadStage::Asset => "Descargando assets",
        DownloadStage::Native => "Descargando nativos",
        DownloadStage::Client => "Descargando cliente",
        DownloadStage::Verifying => "Verificando archivos",
        DownloadStage::Extracting => "Extrayendo",
        DownloadStage::Processing => "Procesando",
        DownloadStage::Jre => "Descargando Java",
        DownloadStage::Generic => "Descargando",
    }
}
