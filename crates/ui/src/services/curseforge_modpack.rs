use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::curseforge::{
    MODPACKS_CLASS_ID, MODS_CLASS_ID, RESOURCE_PACKS_CLASS_ID, SHADERS_CLASS_ID,
    curseforge_cdn_url, get_mod_files_by_ids, get_project_classes, resolve_api_key,
    unique_instance_name,
};
use super::instances::Instance;
use super::versions::{PackInstallMeta, create_instance, install_version};
use zellkern::path_security::{ConfinedDir, archive_path, validate_component, validate_version};

type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeModpackManifest {
    pub manifest_type: String,
    pub manifest_version: u32,
    pub name: String,
    pub version: String,
    pub author: String,
    #[serde(default)]
    pub description: Option<String>,
    pub files: Vec<CurseForgeModpackFile>,
    pub overrides: String,
    pub minecraft: CurseForgeModpackMinecraft,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeModpackFile {
    #[serde(rename = "projectID")]
    pub project_id: u32,
    #[serde(rename = "fileID")]
    pub file_id: u32,
    #[serde(default = "default_required")]
    pub required: bool,
}

fn default_required() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeModpackMinecraft {
    pub version: String,
    #[serde(default)]
    pub mod_loaders: Vec<CurseForgeModpackModLoader>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeModpackModLoader {
    pub id: String,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Debug, Clone)]
pub struct CurseForgeModpackMetadata {
    pub name: String,
    pub version: String,
    pub summary: Option<String>,
    pub game_version: Option<zellkern::GameVersion>,
    pub file_count: usize,
}

pub fn parse_curseforge_modpack(path: &Path) -> Result<CurseForgeModpackMetadata> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("No se pudo abrir el modpack: {error}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| format!("El archivo no es un modpack válido: {error}"))?;

    let manifest_idx = manifest_index(&mut archive)?;
    let mut content = String::new();
    archive
        .by_index(manifest_idx)
        .map_err(|error| error.to_string())?
        .read_to_string(&mut content)
        .map_err(|error| error.to_string())?;

    let manifest: CurseForgeModpackManifest = serde_json::from_str(&content)
        .map_err(|error| format!("Manifiesto de CurseForge inválido: {error}"))?;
    validate_manifest(&manifest)?;
    override_entries(&mut archive, &manifest.overrides)?;

    Ok(metadata_from_manifest(&manifest))
}

fn manifest_index(archive: &mut zip::ZipArchive<std::fs::File>) -> Result<usize> {
    archive
        .file_names()
        .filter_map(|name| name.ok())
        .position(|name| name == "manifest.json")
        .ok_or_else(|| "El modpack no contiene manifest.json".to_string())
}

fn metadata_from_manifest(manifest: &CurseForgeModpackManifest) -> CurseForgeModpackMetadata {
    CurseForgeModpackMetadata {
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        summary: manifest.description.clone(),
        game_version: infer_game_version(&manifest.minecraft),
        file_count: manifest.files.len(),
    }
}

fn infer_game_version(minecraft: &CurseForgeModpackMinecraft) -> Option<zellkern::GameVersion> {
    let loader = minecraft
        .mod_loaders
        .iter()
        .find(|loader| loader.primary)
        .or_else(|| minecraft.mod_loaders.first());
    let Some(loader) = loader else {
        return Some(zellkern::GameVersion {
            mc_version: minecraft.version.clone(),
            loader: zellkern::Loader::Vanilla,
        });
    };

    let loader_id = loader.id.to_lowercase();
    let (loader_name, loader_version) = if let Some(rest) = loader_id.strip_prefix("forge-") {
        ("forge", rest)
    } else if let Some(rest) = loader_id.strip_prefix("fabric-") {
        ("fabric", rest)
    } else if let Some(rest) = loader_id.strip_prefix("quilt-") {
        ("quilt", rest)
    } else if let Some(rest) = loader_id.strip_prefix("neoforge-") {
        ("neoforge", rest)
    } else {
        return Some(zellkern::GameVersion {
            mc_version: minecraft.version.clone(),
            loader: zellkern::Loader::Vanilla,
        });
    };

    let loader = match loader_name {
        "forge" => zellkern::Loader::Forge(loader_version.to_string()),
        "fabric" => zellkern::Loader::Fabric(loader_version.to_string()),
        "quilt" => zellkern::Loader::Quilt(loader_version.to_string()),
        "neoforge" => zellkern::Loader::NeoForge(loader_version.to_string()),
        _ => zellkern::Loader::Vanilla,
    };

    Some(zellkern::GameVersion {
        mc_version: minecraft.version.clone(),
        loader,
    })
}

pub async fn install_curseforge_modpack(
    path: &Path,
    instance_dir: &Path,
    shared_dir: &Path,
    progress: Option<aqua::progress::ProgressSender>,
    reuse_dir: Option<&Path>,
    api_key: Option<&str>,
) -> Result<CurseForgeModpackMetadata> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("No se pudo abrir el modpack: {error}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| format!("El archivo no es un modpack válido: {error}"))?;

    let manifest_idx = manifest_index(&mut archive)?;
    let mut content = String::new();
    archive
        .by_index(manifest_idx)
        .map_err(|error| error.to_string())?
        .read_to_string(&mut content)
        .map_err(|error| error.to_string())?;

    let manifest: CurseForgeModpackManifest = serde_json::from_str(&content)
        .map_err(|error| format!("Manifiesto de CurseForge inválido: {error}"))?;
    validate_manifest(&manifest)?;
    override_entries(&mut archive, &manifest.overrides)?;
    let metadata = metadata_from_manifest(&manifest);

    // Downloads and extraction write to a private staging subdir, never to the
    // target's own files. It lives on the target's filesystem so files that are
    // already installed can be hardlinked instead of re-downloaded, and TempDir
    // removes it on any failure.
    let target_dir = instance_dir;
    let destination = ConfinedDir::open(target_dir).map_err(|error| error.to_string())?;
    let staging = tempfile::Builder::new()
        .prefix("cubic-curseforge-")
        .tempdir_in(target_dir)
        .map_err(|error| error.to_string())?;
    let staging_dir = staging.path();

    let api_key = resolve_api_key(api_key)?;
    let required_files: Vec<&CurseForgeModpackFile> =
        manifest.files.iter().filter(|file| file.required).collect();

    if required_files.is_empty() {
        extract_overrides(&mut archive, staging_dir, &manifest.overrides)?;
        extract_icon(&mut archive, staging_dir)?;
        publish_staging(staging_dir, &destination)?;
        return Ok(metadata);
    }

    let file_ids: Vec<u32> = required_files.iter().map(|file| file.file_id).collect();
    let files = get_mod_files_by_ids(&file_ids, &api_key).await?;
    let file_by_id: HashMap<u64, _> = files.into_iter().map(|file| (file.id, file)).collect();

    let mut mod_ids: Vec<u32> = required_files.iter().map(|file| file.project_id).collect();
    mod_ids.sort_unstable();
    mod_ids.dedup();
    let class_by_mod_id = get_project_classes(&mod_ids, &api_key).await?;

    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for required in required_files {
        if !seen.insert(required.file_id) {
            continue;
        }
        let file = file_by_id
            .get(&u64::from(required.file_id))
            .ok_or_else(|| format!("Archivo {} no disponible en CurseForge", required.file_id))?;
        validate_component(&file.file_name)
            .map_err(|error| format!("Nombre de archivo inválido en el modpack: {error}"))?;

        let class_id = class_by_mod_id
            .get(&required.project_id)
            .copied()
            .unwrap_or(MODS_CLASS_ID);
        let sub_dir = sub_dir_for_class(class_id);
        let dest_dir = staging_dir.join(sub_dir);
        let dest = dest_dir.join(&file.file_name);
        let url = file
            .download_url
            .clone()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or_else(|| curseforge_cdn_url(file.id, &file.file_name));

        let hash = file
            .hashes
            .iter()
            .find(|hash| hash.algo == 1)
            .map(|hash| hash.value.clone())
            .unwrap_or_default();

        let label = format!("{} {}", file.display_name, file.file_name);
        items.push(
            aqua::DownloadItemSpec::new(url, dest, label)
                .with_hash(hash)
                .with_size(file.file_length),
        );
    }

    // Reuse files already present in the target so the downloader skips them.
    // Best-effort: any failure simply falls back to downloading the file.
    if let Some(reuse) = reuse_dir {
        for item in &items {
            let Ok(relative) = item.destination.strip_prefix(staging_dir) else {
                continue;
            };
            let source = reuse.join(relative);
            if !source.is_file() {
                continue;
            }
            if let Some(parent) = item.destination.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if std::fs::hard_link(&source, &item.destination).is_err()
                && std::fs::copy(&source, &item.destination).is_err()
            {
                tracing::warn!(
                    "No se pudo reutilizar {}; se descargará",
                    item.destination.display()
                );
            }
        }
    }

    if !items.is_empty() {
        let batch_name = format!(
            "curseforge-modpack-{}-{}",
            sanitize_for_label(&manifest.name),
            manifest.version
        );
        let batch = aqua::GenericBatch::new(batch_name, items);
        let dm = aqua::DownloadManager::new(shared_dir.to_path_buf()).with_max_downloads(12);
        let handle = dm
            .prepare_batch(Box::new(batch))
            .await
            .map_err(|error| format!("No se pudo iniciar la descarga del modpack: {error}"))?;
        handle
            .download_all(progress)
            .await
            .map_err(|error| format!("No se pudo descargar el modpack: {error}"))?;
    }

    extract_overrides(&mut archive, staging_dir, &manifest.overrides)?;
    extract_icon(&mut archive, staging_dir)?;
    publish_staging(staging_dir, &destination)?;

    tracing::info!("CurseForge modpack installed into {:?}", target_dir);
    Ok(metadata)
}

pub async fn import_curseforge_modpack(path: String) -> Result<Instance> {
    import_curseforge_modpack_named(
        path,
        None,
        Some(PackInstallMeta {
            source: "local".to_string(),
            project_id: None,
            version_id: None,
            icon_url: None,
        }),
        None,
    )
    .await
}

pub async fn import_curseforge_modpack_named(
    path: String,
    custom_name: Option<String>,
    meta: Option<PackInstallMeta>,
    api_key: Option<String>,
) -> Result<Instance> {
    let metadata = parse_curseforge_modpack(Path::new(&path))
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
    let key = format!("modpack-{}", instance.uuid);
    let modpack_name = metadata.name;
    let instance_for_task = instance.clone();
    let shared_dir = super::java::shared_dir();
    crate::services::tasks::spawn(async move {
        super::downloads::start(key.clone(), format!("Modpack {modpack_name}"));
        let (progress_tx, mut progress_rx) =
            tokio::sync::watch::channel(aqua::DownloadProgress::empty(0));
        let progress_key = key.clone();
        let progress_task = tokio::spawn(async move {
            while progress_rx.changed().await.is_ok() {
                let progress = progress_rx.borrow().clone();
                super::downloads::progress(&progress_key, download_percent(&progress), None);
            }
        });
        let result = install_curseforge_modpack(
            Path::new(&path),
            &instance_dir,
            &shared_dir,
            Some(progress_tx),
            None,
            api_key.as_deref(),
        )
        .await;
        progress_task.abort();
        if let Err(error) = result {
            super::downloads::fail(&key, error);
            return;
        }
        let mut icon_set = false;
        if let Some(meta) = meta.as_ref() {
            if let Some(url) = meta.icon_url.as_deref()
                && let Some(icon) =
                    super::modpack_icons::download_instance_icon(url, &instance_dir).await
                && super::instances::set_instance_icon(&instance_for_task.path, Some(&icon)).is_ok()
            {
                icon_set = true;
            }
        }
        if !icon_set && instance_dir.join("icon.png").is_file() {
            let _ = super::instances::set_instance_icon(&instance_for_task.path, Some("icon.png"));
        }
        let (loader, loader_version) = loader_parts(&game.loader);
        if let Err(error) =
            install_version(loader.to_string(), game.mc_version.clone(), loader_version).await
        {
            super::downloads::fail(&key, error);
            return;
        }
        if let Some(meta) = meta
            && let Err(error) = super::modpack::record_install(
                &instance_dir,
                Path::new(&path),
                &meta.source,
                meta.project_id,
                meta.version_id,
                meta.icon_url,
            )
            .await
        {
            super::downloads::fail(&key, error);
            return;
        }
        super::downloads::finish(&key);
    });
    Ok(instance)
}

fn download_percent(progress: &aqua::DownloadProgress) -> f32 {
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

fn loader_parts(loader: &zellkern::Loader) -> (&'static str, Option<String>) {
    match loader {
        zellkern::Loader::Fabric(version) => ("fabric", Some(version.clone())),
        zellkern::Loader::Quilt(version) => ("quilt", Some(version.clone())),
        zellkern::Loader::Forge(version) => ("forge", Some(version.clone())),
        zellkern::Loader::NeoForge(version) => ("neoforge", Some(version.clone())),
        zellkern::Loader::OptiFine(version) => ("optifine", Some(version.clone())),
        zellkern::Loader::Vanilla => ("vanilla", None),
    }
}

fn sub_dir_for_class(class_id: u32) -> &'static str {
    match class_id {
        MODS_CLASS_ID => "mods",
        RESOURCE_PACKS_CLASS_ID => "resourcepacks",
        SHADERS_CLASS_ID => "shaderpacks",
        MODPACKS_CLASS_ID => "mods",
        _ => "mods",
    }
}

fn sanitize_for_label(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

fn validate_manifest(manifest: &CurseForgeModpackManifest) -> Result<()> {
    if manifest.manifest_type != "minecraftModpack" || manifest.manifest_version != 1 {
        return Err("Manifiesto de CurseForge no soportado".into());
    }
    validate_component(&manifest.overrides).map_err(|error| error.to_string())?;
    validate_version(&manifest.minecraft.version).map_err(|error| error.to_string())?;
    for loader in &manifest.minecraft.mod_loaders {
        validate_version(&loader.id).map_err(|error| error.to_string())?;
        for prefix in ["forge-", "neoforge-", "fabric-", "quilt-"] {
            if let Some(version) = loader.id.to_lowercase().strip_prefix(prefix) {
                validate_version(version).map_err(|error| error.to_string())?;
            }
        }
    }
    if let Some(version) = infer_game_version(&manifest.minecraft) {
        validate_version(&version.to_version_id()).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn validate_override_destination(path: &Path) -> Result<()> {
    let first = path
        .iter()
        .next()
        .and_then(|part| part.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        first.as_str(),
        "instance.cub" | "upstream.json" | "cubic-manifest.json" | "cubic-jar-cache"
    ) || first.starts_with(".cubic-")
    {
        return Err(format!("Ruta reservada del launcher: {}", path.display()));
    }
    Ok(())
}

fn override_entries(
    archive: &mut zip::ZipArchive<std::fs::File>,
    overrides_name: &str,
) -> Result<Vec<(usize, PathBuf)>> {
    validate_component(overrides_name).map_err(|error| error.to_string())?;
    let mut entries = Vec::new();
    let mut names = HashSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let name = entry.name().map_err(|error| error.to_string())?.to_string();
        let path = archive_path(&name).map_err(|error| error.to_string())?;
        if entry.is_symlink() {
            return Err("El modpack contiene enlaces simbólicos".into());
        }
        if let Ok(relative) = path.strip_prefix(overrides_name)
            && !relative.as_os_str().is_empty()
        {
            validate_override_destination(relative)?;
            if !entry.is_dir() {
                if !names.insert(relative.to_string_lossy().to_lowercase()) {
                    return Err("Rutas de overrides duplicadas".into());
                }
                entries.push((index, relative.to_path_buf()));
            }
        }
    }
    Ok(entries)
}

fn extract_overrides(
    archive: &mut zip::ZipArchive<std::fs::File>,
    instance_dir: &Path,
    overrides_name: &str,
) -> Result<()> {
    let entries = override_entries(archive, overrides_name)?;
    let root = ConfinedDir::open(instance_dir).map_err(|error| error.to_string())?;
    for (index, relative) in entries {
        // Downloaded, verified files win over duplicates in overrides.
        if root
            .file_exists(&relative)
            .map_err(|error| error.to_string())?
        {
            continue;
        }
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        root.copy_from(&relative, &mut entry)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn extract_icon(archive: &mut zip::ZipArchive<std::fs::File>, instance_dir: &Path) -> Result<()> {
    let root = ConfinedDir::open(instance_dir).map_err(|error| error.to_string())?;
    for index in 0..archive.len() {
        let (is_dir, name) = {
            let entry = archive.by_index(index).map_err(|error| error.to_string())?;
            (
                entry.is_dir(),
                entry.name().map_err(|error| error.to_string())?.to_string(),
            )
        };
        if is_dir || name != "icon.png" {
            continue;
        }
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        root.copy_from(Path::new("icon.png"), &mut entry)
            .map_err(|error| error.to_string())?;
        break;
    }
    Ok(())
}

fn publish_staging(staging: &Path, destination: &ConfinedDir) -> Result<()> {
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        let directory = staging.join(&relative);
        for entry in std::fs::read_dir(&directory).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            let path = relative.join(entry.file_name());
            validate_override_destination(&path)?;
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                let mut source =
                    std::fs::File::open(entry.path()).map_err(|error| error.to_string())?;
                destination
                    .copy_from(&path, &mut source)
                    .map_err(|error| error.to_string())?;
            } else {
                return Err("El modpack contiene un archivo especial no permitido".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn manifest() -> serde_json::Value {
        serde_json::json!({
            "manifestType": "minecraftModpack", "manifestVersion": 1,
            "name": "Audit", "version": "1", "author": "Audit", "files": [],
            "overrides": "overrides",
            "minecraft": {"version": "1.21", "modLoaders": [{"id": "vanilla", "primary": true}]}
        })
    }

    fn pack(root: &Path, manifest: serde_json::Value, entries: &[(&str, &[u8])]) -> PathBuf {
        let path = root.join("pack.zip");
        let mut archive = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        archive.start_file("manifest.json", options).unwrap();
        archive
            .write_all(&serde_json::to_vec(&manifest).unwrap())
            .unwrap();
        for (name, contents) in entries {
            archive.start_file(*name, options).unwrap();
            archive.write_all(contents).unwrap();
        }
        archive.finish().unwrap();
        path
    }

    #[tokio::test]
    async fn malicious_overrides_versions_and_zip_names_fail_without_touching_instance() {
        let temp = tempfile::tempdir().unwrap();
        let instance = temp.path().join("instance");
        std::fs::create_dir(&instance).unwrap();
        std::fs::write(instance.join("instance.cub"), b"original metadata").unwrap();
        let mut cases = Vec::new();
        for value in [
            "../../test.txt",
            "../outside/file.txt",
            "foo/../../outside/file.txt",
            "/outside",
            "C:\\outside",
            "",
            ".",
        ] {
            let mut case = manifest();
            case["overrides"] = value.into();
            cases.push((case, "overrides/ok.txt"));
        }
        for value in [
            "../../outside",
            "foo/../../outside",
            "/outside",
            "C:\\outside",
        ] {
            let mut case = manifest();
            case["minecraft"]["version"] = value.into();
            cases.push((case, "overrides/ok.txt"));
            let mut case = manifest();
            case["minecraft"]["modLoaders"][0]["id"] = format!("forge-{value}").into();
            cases.push((case, "overrides/ok.txt"));
        }
        for entry in [
            "../../test.txt",
            "../outside/file.txt",
            "foo/../../outside/file.txt",
            "overrides/../outside.txt",
            "/overrides/test.txt",
            "C:/overrides/test.txt",
            "overrides\\..\\outside.txt",
            "overrides/instance.cub",
            "overrides/INSTANCE.CUB",
            "overrides/instance.cub.",
            "overrides/instance.cub:stream",
            "overrides/upstream.json",
            "overrides/cubic-jar-cache/minecraft.jar",
        ] {
            cases.push((manifest(), entry));
        }
        for (manifest, entry) in cases {
            let archive = pack(temp.path(), manifest, &[(entry, b"malicious")]);
            assert!(parse_curseforge_modpack(&archive).is_err(), "{entry}");
            assert!(
                install_curseforge_modpack(
                    &archive,
                    &instance,
                    &temp.path().join("shared"),
                    None,
                    None,
                    None,
                )
                .await
                .is_err()
            );
            assert_eq!(
                std::fs::read(instance.join("instance.cub")).unwrap(),
                b"original metadata"
            );
            assert_eq!(std::fs::read_dir(&instance).unwrap().count(), 1);
            assert!(!temp.path().join("shared").exists());
        }
    }

    #[tokio::test]
    async fn failed_extraction_does_not_publish_partial_overrides() {
        let temp = tempfile::tempdir().unwrap();
        let instance = temp.path().join("instance");
        std::fs::create_dir(&instance).unwrap();
        let archive = pack(
            temp.path(),
            manifest(),
            &[
                ("overrides/first.txt", b"ok"),
                ("overrides/blocker", b"file"),
                ("overrides/blocker/child", b"bad"),
            ],
        );
        assert!(
            install_curseforge_modpack(
                &archive,
                &instance,
                &temp.path().join("shared"),
                None,
                None,
                None,
            )
            .await
            .is_err()
        );
        assert_eq!(std::fs::read_dir(&instance).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn valid_pack_installs_portable_paths_and_icon_without_replacing_metadata() {
        let temp = tempfile::tempdir().unwrap();
        let instance = temp.path().join("instance");
        std::fs::create_dir(&instance).unwrap();
        std::fs::write(instance.join("instance.cub"), b"original metadata").unwrap();
        let archive = pack(
            temp.path(),
            manifest(),
            &[
                ("overrides\\config\\settings.txt", b"settings"),
                ("icon.png", b"icon"),
            ],
        );
        install_curseforge_modpack(
            &archive,
            &instance,
            &temp.path().join("shared"),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            std::fs::read(instance.join("config/settings.txt")).unwrap(),
            b"settings"
        );
        assert_eq!(std::fs::read(instance.join("icon.png")).unwrap(), b"icon");
        assert_eq!(
            std::fs::read(instance.join("instance.cub")).unwrap(),
            b"original metadata"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn installation_cannot_follow_a_destination_symlink() {
        let temp = tempfile::tempdir().unwrap();
        let instance = temp.path().join("instance");
        let outside = temp.path().join("outside");
        std::fs::create_dir(&instance).unwrap();
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("file.txt"), b"sentinel").unwrap();
        std::os::unix::fs::symlink(&outside, instance.join("config")).unwrap();
        let archive = pack(
            temp.path(),
            manifest(),
            &[("overrides/config/file.txt", b"bad")],
        );
        assert!(
            install_curseforge_modpack(
                &archive,
                &instance,
                &temp.path().join("shared"),
                None,
                None,
                None,
            )
            .await
            .is_err()
        );
        assert_eq!(
            std::fs::read(outside.join("file.txt")).unwrap(),
            b"sentinel"
        );
    }

    #[test]
    fn manifest_metadata_infers_loader_and_summary() {
        let temp = tempfile::tempdir().unwrap();
        let mut case = manifest();
        case["description"] = "Summary".into();
        case["minecraft"]["version"] = "1.21.1".into();
        case["minecraft"]["modLoaders"] =
            serde_json::json!([{"id": "fabric-0.16.0", "primary": true}]);
        let archive = pack(temp.path(), case, &[("overrides/config/a.txt", b"a")]);
        let metadata = parse_curseforge_modpack(&archive).unwrap();
        assert_eq!(metadata.name, "Audit");
        assert_eq!(metadata.version, "1");
        assert_eq!(metadata.summary.as_deref(), Some("Summary"));
        let game = metadata.game_version.unwrap();
        assert_eq!(game.mc_version, "1.21.1");
        assert_eq!(game.loader, zellkern::Loader::Fabric("0.16.0".into()));
    }
}
