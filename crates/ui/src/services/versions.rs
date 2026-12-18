use std::path::{Path, PathBuf};

use aqua::{
    DownloadHandle, DownloadManager, DownloadProgress, DownloadStage, FabricBatch, ForgeBatch,
    NeoForgeBatch, QuiltBatch, infer_java_version,
};
use serde::Deserialize;

pub use super::instances::validate_instance_name;
use super::instances::{Instance, instance_root as instances_root};
use super::java;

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
        "optifine" => {
            let versions = aqua::optifine::fetch_optifine_versions()
                .await
                .map_err(|error| error.to_string())?;
            Ok(versions
                .into_iter()
                .filter(|version| version.game_version == mc_version)
                .map(|version| version.optifine_version)
                .collect())
        }
        _ => Ok(Vec::new()),
    }
}

pub fn installed_versions() -> Vec<String> {
    let versions_dir = java::shared_dir().join("versions");
    let Ok(entries) = std::fs::read_dir(&versions_dir) else {
        return Vec::new();
    };
    let mut versions: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_dir() {
                return None;
            }
            let name = entry.file_name().to_str()?.to_string();
            path.join(format!("{name}.json")).is_file().then_some(name)
        })
        .collect();
    versions.sort();
    versions
}

pub fn is_version_installed(version_id: &str) -> bool {
    version_files_present(&java::shared_dir(), version_id)
}

pub fn missing_version_dependencies(shared: &Path, version_id: &str) -> Vec<String> {
    zellkern::resolve_dependencies(version_id)
        .into_iter()
        .filter(|dependency| !version_files_present(shared, dependency))
        .collect()
}

fn version_files_present(shared: &Path, version_id: &str) -> bool {
    if zellkern::path_security::validate_version(version_id).is_err() {
        return false;
    }
    let dir = shared.join("versions").join(version_id);
    let Ok(bytes) = std::fs::read(dir.join(format!("{version_id}.json"))) else {
        return false;
    };
    let Ok(manifest) = zellkern::VersionManifest::from_bytes(&bytes) else {
        return false;
    };
    if manifest.inherits_from.is_none()
        && let Some(client) = manifest
            .downloads
            .as_ref()
            .map(|downloads| &downloads.client)
    {
        let jar = dir.join(format!("{version_id}.jar"));
        let present = std::fs::metadata(&jar)
            .is_ok_and(|meta| meta.is_file() && (client.size == 0 || meta.len() == client.size));
        if !present {
            return false;
        }
    }
    if let Some(index) = manifest.asset_index.as_ref() {
        let path = shared
            .join("assets")
            .join("indexes")
            .join(format!("{}.json", index.id));
        if !path.is_file() {
            return false;
        }
    }
    for library in manifest.libraries.iter().flatten() {
        if !library.should_include() || !library.is_correct_arch() || library.is_native() {
            continue;
        }
        let size = library
            .downloads
            .as_ref()
            .and_then(|downloads| downloads.artifact.as_ref())
            .and_then(|artifact| artifact.size);
        let path = shared.join("libraries").join(library.get_path());
        let present = std::fs::metadata(&path).is_ok_and(|meta| {
            meta.is_file() && size.is_none_or(|size| size == 0 || meta.len() == size)
        });
        if !present {
            return false;
        }
    }
    true
}

pub fn parse_version_id(version_id: &str) -> (String, String, String) {
    for (loader, prefix) in [("fabric", "fabric-loader-"), ("quilt", "quilt-loader-")] {
        if let Some(rest) = version_id.strip_prefix(prefix)
            && let Some((loader_version, mc_version)) = rest.split_once('-')
            && !loader_version.is_empty()
            && !mc_version.is_empty()
        {
            return (
                loader.to_string(),
                mc_version.to_string(),
                loader_version.to_string(),
            );
        }
    }

    if let Some(index) = version_id.find("-OptiFine_") {
        return (
            "optifine".to_string(),
            version_id[..index].to_string(),
            version_id[index + "-OptiFine_".len()..].to_string(),
        );
    }
    if let Some(index) = version_id.find("-neoforge-") {
        return (
            "neoforge".to_string(),
            version_id[..index].to_string(),
            version_id[index + "-neoforge-".len()..].to_string(),
        );
    }
    if let Some(index) = version_id.find("-forge-") {
        return (
            "forge".to_string(),
            version_id[..index].to_string(),
            version_id[index + "-forge-".len()..].to_string(),
        );
    }

    ("vanilla".to_string(), version_id.to_string(), String::new())
}

pub async fn fetch_mc_versions(
    loader: &str,
    show_snapshots: bool,
    show_alpha: bool,
) -> Result<Vec<String>, String> {
    match loader {
        "vanilla" => {
            let versions = fetch_vanilla_versions().await?;
            Ok(versions
                .into_iter()
                .filter(|version| match version.version_type.as_str() {
                    "snapshot" => show_snapshots,
                    "old_alpha" | "old_beta" => show_alpha,
                    _ => true,
                })
                .map(|version| version.id)
                .collect())
        }
        "fabric" => fetch_game_versions("https://meta.fabricmc.net/v2/versions/game").await,
        "quilt" => fetch_game_versions("https://meta.quiltmc.org/v3/versions/game").await,
        "forge" => {
            let xml = fetch_maven_metadata(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml",
            )
            .await?;
            let mut versions: Vec<String> = parse_maven_metadata(&xml)
                .into_iter()
                .filter_map(|value| {
                    let mc_version = value.split('-').next()?;
                    (!mc_version.is_empty()).then(|| mc_version.to_string())
                })
                .collect();
            sort_unique_desc(&mut versions);
            Ok(versions)
        }
        "neoforge" => {
            let xml = fetch_maven_metadata(
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml",
            )
            .await?;
            let mut versions: Vec<String> = parse_maven_metadata(&xml)
                .into_iter()
                .filter_map(|value| parse_neoforge_game_version(&value))
                .collect();
            sort_unique_desc(&mut versions);
            Ok(versions)
        }
        "optifine" => {
            let versions = aqua::optifine::fetch_optifine_versions()
                .await
                .map_err(|error| error.to_string())?;
            let mut game_versions: Vec<String> = versions
                .into_iter()
                .map(|version| version.game_version)
                .collect();
            sort_unique_desc(&mut game_versions);
            Ok(game_versions)
        }
        _ => Ok(Vec::new()),
    }
}

pub async fn resolve_catalog_versions(loader: &str, mc: &str) -> Result<Vec<String>, String> {
    fetch_loader_versions(loader, mc).await
}

async fn fetch_game_versions(url: &str) -> Result<Vec<String>, String> {
    let response = reqwest::Client::new()
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?;
    let json: serde_json::Value = response.json().await.map_err(|error| error.to_string())?;
    let mut versions: Vec<String> = json
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter(|entry| {
                    entry
                        .get("stable")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true)
                })
                .filter_map(|entry| entry.get("version").and_then(|v| v.as_str()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    sort_unique_desc(&mut versions);
    Ok(versions)
}

async fn fetch_maven_metadata(url: &str) -> Result<String, String> {
    reqwest::Client::new()
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())
}

fn sort_unique_desc(versions: &mut Vec<String>) {
    versions.sort_by(|a, b| version_cmp(b, a));
    versions.dedup();
}

pub fn enqueue_version_install(version_id: String, reinstall: bool) -> Result<(), String> {
    zellkern::path_security::validate_version(&version_id).map_err(|error| error.to_string())?;
    let (loader, mc_version, loader_version) = parse_version_id(&version_id);
    if mc_version.is_empty()
        || !matches!(
            loader.as_str(),
            "vanilla" | "fabric" | "quilt" | "forge" | "neoforge" | "optifine"
        )
        || (loader != "vanilla" && loader_version.is_empty())
    {
        return Err("Versión no válida".to_string());
    }
    crate::services::tasks::spawn(async move {
        if reinstall {
            let shared = java::shared_dir();
            let id = version_id.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let version_dir = shared.join("versions").join(&id);
                if version_dir.exists() {
                    let _ = std::fs::remove_dir_all(version_dir);
                }
                let natives_dir = shared.join("natives").join(&id);
                if natives_dir.exists() {
                    let _ = std::fs::remove_dir_all(natives_dir);
                }
            })
            .await;
        }
        let loader_version = (loader != "vanilla").then_some(loader_version);
        let _ = install_version(loader, mc_version, loader_version).await;
    });
    Ok(())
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

pub async fn create_instance(
    name: String,
    version: String,
    icon: Option<String>,
) -> Result<Instance, String> {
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
        "icon": icon,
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
    let icon = data["icon"].as_str().map(|icon| {
        if icon.starts_with("/images/") {
            super::instances::InstanceIcon::Asset(icon.trim_start_matches('/').to_string())
        } else {
            super::instances::InstanceIcon::File(PathBuf::from(icon))
        }
    });
    Ok(Instance {
        uuid,
        name,
        version,
        mc_version: game.mc_version,
        loader: game.loader.name().to_string(),
        icon,
        pinned: false,
        running: false,
        path: dir.to_string_lossy().to_string(),
        playtime_seconds: 0,
        overrides: None,
        options_profile_id: None,
        auto_apply_options: false,
    })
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
    let existing = super::instances::load_all_instances();
    let mut candidate = clean.clone();
    let mut suffix = 2;
    while existing.iter().any(|instance| instance.name == candidate) {
        let base_name: String = clean.chars().take(18).collect();
        candidate = format!("{base_name} {suffix}");
        suffix += 1;
    }
    candidate
}

#[derive(Clone, Debug)]
pub struct PackInstallMeta {
    pub source: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub icon_url: Option<String>,
}

pub async fn import_mrpack(path: String) -> Result<Instance, String> {
    import_mrpack_named(
        path,
        None,
        Some(PackInstallMeta {
            source: "local".to_string(),
            project_id: None,
            version_id: None,
            icon_url: None,
        }),
    )
    .await
}

pub async fn import_mrpack_named(
    path: String,
    custom_name: Option<String>,
    meta: Option<PackInstallMeta>,
) -> Result<Instance, String> {
    let metadata = cubrinth::mrpack::parse_mrpack(Path::new(&path))
        .map_err(|error| format!("No se pudo leer el modpack: {error}"))?;
    let game = metadata
        .game_version
        .clone()
        .ok_or_else(|| "El modpack no especifica una versión de Minecraft".to_string())?;
    let version_id = game.to_version_id();
    let name = custom_name
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| unique_instance_name(&metadata.name));
    let instance = create_instance(name, version_id, None).await?;
    let instance_dir = PathBuf::from(&instance.path);
    let shared_dir = java::shared_dir();
    let key = format!("modpack-{}", instance.uuid);
    let modpack_name = metadata.name.clone();
    let instance_for_task = instance.clone();
    crate::services::tasks::spawn(async move {
        super::downloads::start(key.clone(), format!("Modpack {modpack_name}"));
        let (progress_tx, mut progress_rx) =
            tokio::sync::watch::channel(DownloadProgress::empty(0));
        let progress_key = key.clone();
        let progress_task = tokio::spawn(async move {
            while progress_rx.changed().await.is_ok() {
                let progress = progress_rx.borrow().clone();
                let percent = download_percent(&progress);
                super::downloads::progress(
                    &progress_key,
                    percent,
                    Some(stage_label(&progress.stage).to_string()),
                );
            }
        });
        let result = cubrinth::mrpack::install_mrpack(
            Path::new(&path),
            &instance_dir,
            &shared_dir,
            Some(progress_tx),
        )
        .await;
        progress_task.abort();
        if result.is_err() {
            super::downloads::fail(&key, format!("No se pudo instalar el modpack"));
            return;
        }
        if let Some(meta) = meta.as_ref() {
            let _ = super::modpack::record_install(
                &instance_dir,
                Path::new(&path),
                &meta.source,
                meta.project_id.clone(),
                meta.version_id.clone(),
                meta.icon_url.clone(),
            )
            .await;
        }
        if instance_dir.join("icon.png").is_file() {
            let _ = super::instances::set_instance_icon(&instance_for_task.path, Some("icon.png"));
        }
        super::downloads::finish(&key);
        let (loader, loader_version) = match &game.loader {
            zellkern::Loader::Fabric(version) => ("fabric", Some(version.clone())),
            zellkern::Loader::Quilt(version) => ("quilt", Some(version.clone())),
            zellkern::Loader::Forge(version) => ("forge", Some(version.clone())),
            zellkern::Loader::NeoForge(version) => ("neoforge", Some(version.clone())),
            zellkern::Loader::OptiFine(version) => ("optifine", Some(version.clone())),
            zellkern::Loader::Vanilla => ("vanilla", None),
        };
        let _ = install_version(loader.to_string(), game.mc_version, loader_version).await;
    });
    Ok(instance)
}

pub async fn import_instance_zip(path: String) -> Result<Instance, String> {
    let file = std::fs::File::open(&path).map_err(|error| error.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    let mut instance_cub = None;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let name = entry
            .name()
            .map_err(|error| error.to_string())?
            .replace('\\', "/");
        if name == "instance.cub" || name.ends_with("/instance.cub") {
            instance_cub = Some(name);
            break;
        }
    }
    let cub_path = instance_cub.ok_or_else(|| "El ZIP no contiene instance.cub".to_string())?;
    let prefix = cub_path
        .strip_suffix("instance.cub")
        .unwrap_or("")
        .to_string();
    let cub_content = {
        let mut entry = archive
            .by_name(if prefix.is_empty() {
                "instance.cub"
            } else {
                &cub_path
            })
            .map_err(|error| error.to_string())?;
        let mut content = String::new();
        std::io::Read::read_to_string(&mut entry, &mut content)
            .map_err(|error| error.to_string())?;
        content
    };
    let value: serde_json::Value =
        serde_json::from_str(&cub_content).map_err(|error| error.to_string())?;
    let base_name = value
        .get("name")
        .and_then(|name| name.as_str())
        .unwrap_or("Instancia importada");
    let name = unique_instance_name(base_name);
    let root = instances_root();
    let dir = root.join(&name);
    if dir.exists() {
        return Err("Ya existe una instancia con ese nombre".to_string());
    }
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let raw_name = entry
            .name()
            .map_err(|error| error.to_string())?
            .replace('\\', "/");
        if !raw_name.starts_with(&prefix) || entry.is_dir() {
            continue;
        }
        let relative = raw_name.trim_start_matches(&prefix);
        if relative.is_empty() {
            continue;
        }
        let Some(relative_path) = entry.enclosed_name().map(|path| path.to_path_buf()) else {
            continue;
        };
        let Some(clean_relative) = relative_path
            .to_str()
            .and_then(|path| path.strip_prefix(prefix.trim_end_matches('/')))
            .map(|path| path.trim_start_matches('/'))
        else {
            continue;
        };
        let target = dir.join(clean_relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut out = std::fs::File::create(&target).map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|error| error.to_string())?;
    }
    let content =
        std::fs::read_to_string(dir.join("instance.cub")).map_err(|error| error.to_string())?;
    let mut value: serde_json::Value =
        serde_json::from_str(&content).map_err(|error| error.to_string())?;
    if let Some(object) = value.as_object_mut() {
        object.insert("name".to_string(), serde_json::Value::String(name.clone()));
        if !object.contains_key("uuid")
            || !object
                .get("uuid")
                .and_then(|uuid| uuid.as_str())
                .is_some_and(|uuid| uuid::Uuid::parse_str(uuid).is_ok())
        {
            object.insert(
                "uuid".to_string(),
                serde_json::Value::String(uuid::Uuid::new_v4().to_string()),
            );
        }
    }
    std::fs::write(
        dir.join("instance.cub"),
        serde_json::to_vec_pretty(&value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let instance = super::instances::load_instance_at(&dir.to_string_lossy())
        .ok_or_else(|| "La instancia importada no es válida".to_string())?;
    Ok(instance)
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
        ("optifine", Some(version)) => format!("{mc_version}-OptiFine_{version}"),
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
    let loader_version =
        loader_version.ok_or_else(|| "Selecciona una versión del loader".to_string())?;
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
        "optifine" => {
            let release = aqua::optifine::fetch_optifine_versions()
                .await
                .map_err(|error| error.to_string())?
                .into_iter()
                .find(|version| {
                    version.game_version == mc_version && version.optifine_version == loader_version
                })
                .ok_or_else(|| "No se encontró la versión de OptiFine".to_string())?;
            let (base, _) = aqua::resolve_version_data(&release.game_version)
                .await
                .map_err(|error| error.to_string())?;
            let major = base.java_version;
            if !java::runtime_binary(major).is_file() {
                java::install(major, None).await?;
            }
            let batch = aqua::OptiFineBatch::new(&shared, release, java::runtime_binary(major))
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
    let major = infer_java_version(&zellkern::GameVersion::from_version_id(mc_version).mc_version);
    let path = java::runtime_binary(major);
    path.is_file().then_some(path)
}

async fn download_with_progress(
    handle: DownloadHandle,
    key: &str,
    start: f32,
    end: f32,
) -> Result<(), String> {
    let (progress_tx, mut progress_rx) = tokio::sync::watch::channel(DownloadProgress::empty(0));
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
