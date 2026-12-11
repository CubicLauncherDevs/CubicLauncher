//! Cached access to the LegacyForge metadata repository.
//!
//! The index is fetched on demand and manifests only when an installation
//! starts. Every manifest is checked against the SHA-256 and size published in
//! the component index before it is parsed or cached.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ablage::{Entry, Repo};
use futures::StreamExt;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tracing::{info, warn};
use zellkern::legacyforge::{
    LEGACYFORGE_COMPONENT, LegacyForgeComponentIndex, LegacyForgeIndex, LegacyForgeManifest,
    LegacyForgeVersionEntry,
};
use zellkern::{GameVersion, Loader};

use crate::core::{HTTP, PathManager};

const BASE_URL: &str = "https://cubiclauncherdevs.github.io/LegacyForge";
const INDEX_TTL: Duration = Duration::from_secs(3600);
const MAX_INDEX_BYTES: usize = 1024 * 1024;
const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
const FML_MARKER: &str = ".cubic-legacyforge-libs";

struct CachedIndex {
    index: LegacyForgeComponentIndex,
    fetched: Instant,
}

static INDEX: LazyLock<Mutex<Option<CachedIndex>>> = LazyLock::new(|| Mutex::new(None));

fn cache_path() -> PathBuf {
    PathManager::get()
        .cache_subdir("manifests")
        .join("legacyforge_v1.crep")
}

fn read_cache(key: &str) -> Option<Vec<u8>> {
    Repo::open(cache_path())
        .get(key)
        .map(|entry| entry.data.clone())
}

fn write_cache(key: &str, data: &[u8]) {
    let mut repo = Repo::open(cache_path());
    let fingerprint = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    repo.put(
        key,
        Entry {
            version: 1,
            fingerprint,
            data: data.to_vec(),
        },
    );
    if let Err(error) = repo.flush() {
        warn!("No se pudo guardar la caché de LegacyForge: {error}");
    }
}

async fn fetch_bytes(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let response = HTTP
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| format!("No se pudo descargar {url}: {error}"))?;
    if response
        .content_length()
        .is_some_and(|length| length > max as u64)
    {
        return Err(format!("La respuesta de {url} supera el límite permitido"));
    }
    let mut data = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("No se pudo leer {url}: {error}"))?;
        if data.len() + chunk.len() > max {
            return Err(format!("La respuesta de {url} supera el límite permitido"));
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

async fn fetch_component_index() -> Result<(LegacyForgeComponentIndex, Vec<u8>), String> {
    let global_url = format!("{BASE_URL}/index.json");
    let global_bytes = fetch_bytes(&global_url, MAX_INDEX_BYTES).await?;
    let global: LegacyForgeIndex = serde_json::from_slice(&global_bytes)
        .map_err(|error| format!("Índice global de LegacyForge inválido: {error}"))?;
    global
        .validate()
        .map_err(|error| format!("Índice global de LegacyForge inválido: {error}"))?;
    let component = global
        .components
        .iter()
        .find(|component| component.uid == LEGACYFORGE_COMPONENT)
        .ok_or_else(|| "LegacyForge no publica el componente de Forge".to_string())?;
    let url = format!("{BASE_URL}/{}", component.index);
    let bytes = fetch_bytes(&url, MAX_INDEX_BYTES).await?;
    let index: LegacyForgeComponentIndex = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Índice de Forge de LegacyForge inválido: {error}"))?;
    index
        .validate()
        .map_err(|error| format!("Índice de Forge de LegacyForge inválido: {error}"))?;
    Ok((index, bytes))
}

pub async fn component_index(refresh: bool) -> Result<LegacyForgeComponentIndex, String> {
    let mut guard = INDEX.lock().await;
    if !refresh
        && let Some(cached) = guard.as_ref()
        && cached.fetched.elapsed() < INDEX_TTL
    {
        return Ok(cached.index.clone());
    }

    let cached = guard
        .take()
        .map(|cached| cached.index)
        .or_else(|| read_cache("index").and_then(parse_cached_index));
    match fetch_component_index().await {
        Ok((index, bytes)) => {
            write_cache("index", &bytes);
            *guard = Some(CachedIndex {
                index: index.clone(),
                fetched: Instant::now(),
            });
            Ok(index)
        }
        Err(error) => match cached {
            Some(index) => {
                warn!("No se pudo actualizar LegacyForge; usando la última caché válida: {error}");
                *guard = Some(CachedIndex {
                    index: index.clone(),
                    fetched: Instant::now(),
                });
                Ok(index)
            }
            None => Err(format!(
                "No se pudieron obtener los metadatos de LegacyForge: {error}"
            )),
        },
    }
}

fn parse_cached_index(bytes: Vec<u8>) -> Option<LegacyForgeComponentIndex> {
    serde_json::from_slice::<LegacyForgeComponentIndex>(&bytes)
        .ok()
        .filter(|index| index.validate().is_ok())
}

pub async fn versions(refresh: bool) -> Result<Vec<LegacyForgeVersionEntry>, String> {
    Ok(component_index(refresh).await?.versions)
}

pub async fn manifest_for_entry(
    entry: &LegacyForgeVersionEntry,
) -> Result<LegacyForgeManifest, String> {
    let key = format!("manifest/{}", entry.maven_version);
    if let Some(bytes) = read_cache(&key)
        && verify_manifest_bytes(&bytes, entry)
        && let Ok(manifest) = LegacyForgeManifest::from_bytes(&bytes)
        && manifest.maven_version == entry.maven_version
        && manifest.minecraft == entry.minecraft
        && manifest.install_method == entry.install_method
    {
        return Ok(manifest);
    }

    let url = format!(
        "{BASE_URL}/net.minecraftforge/versions/{}.json",
        entry.maven_version
    );
    let bytes = fetch_bytes(&url, MAX_MANIFEST_BYTES).await?;
    if !verify_manifest_bytes(&bytes, entry) {
        return Err(format!(
            "El manifiesto de Forge {} no coincide con el índice de LegacyForge",
            entry.maven_version
        ));
    }
    let manifest = LegacyForgeManifest::from_bytes(&bytes).map_err(|error| {
        format!(
            "Manifiesto de Forge {} inválido: {error}",
            entry.maven_version
        )
    })?;
    if manifest.maven_version != entry.maven_version
        || manifest.minecraft != entry.minecraft
        || manifest.install_method != entry.install_method
    {
        return Err(format!(
            "El manifiesto de Forge {} no coincide con su entrada del índice",
            entry.maven_version
        ));
    }
    write_cache(&key, &bytes);
    Ok(manifest)
}

fn verify_manifest_bytes(bytes: &[u8], entry: &LegacyForgeVersionEntry) -> bool {
    bytes.len() as u64 == entry.size && hex_sha256(bytes) == entry.sha256
}

fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut value = String::with_capacity(64);
    for byte in digest {
        value.push_str(&format!("{byte:02x}"));
    }
    value
}

pub async fn manifest_for_version_id(version_id: &str) -> Result<LegacyForgeManifest, String> {
    let game = GameVersion::from_version_id(version_id);
    if !matches!(game.loader, Loader::Forge(_)) {
        return Err(format!("{version_id} no es una versión de Forge"));
    }
    let index = component_index(false).await?;
    let entry = index.version(version_id).ok_or_else(|| {
        format!(
            "Forge Legacy no publica una compilación compatible para Minecraft {} ({version_id})",
            game.mc_version
        )
    })?;
    manifest_for_entry(entry).await
}

pub const LEGACY_CERTIFICATE_FLAG: &str = "-Dfml.ignoreInvalidMinecraftCertificates=true";

/// FML 1.6+ aborts when the Mojang SHA-1 signature is rejected by a modern
/// JVM. Older FML relaunchers do not perform this certificate check.
pub fn needs_certificate_override(version_id: &str) -> bool {
    zellkern::is_legacy_forge_version(version_id) && !zellkern::is_pre_1_6(version_id)
}

pub fn installed_manifest(shared: &Path, version_id: &str) -> Option<LegacyForgeManifest> {
    let path = shared.join("versions").join(version_id).join(aqua::SIDECAR);
    let bytes = std::fs::read(path).ok()?;
    LegacyForgeManifest::from_bytes(&bytes).ok()
}

pub fn fml_dir(shared: &Path, manifest: &LegacyForgeManifest) -> PathBuf {
    shared.join(aqua::FML_DIR).join(&manifest.maven_version)
}

pub fn jar_mod_dir(shared: &Path, manifest: &LegacyForgeManifest) -> PathBuf {
    shared.join(aqua::JAR_MOD_DIR).join(&manifest.maven_version)
}

pub fn is_version_complete(shared: &Path, version_id: &str) -> bool {
    let Some(manifest) = installed_manifest(shared, version_id) else {
        return false;
    };
    if manifest.install_method == zellkern::legacyforge::LegacyForgeInstallMethod::JarMod {
        let jar = shared
            .join("versions")
            .join(version_id)
            .join(format!("{version_id}.jar"));
        if !valid_zip(&jar) {
            return false;
        }
    }

    let fml = fml_dir(shared, &manifest);
    for library in &manifest.fml_libraries {
        let Ok(filename) = library.fml_filename() else {
            return false;
        };
        let path = fml.join(filename);
        if !verify_file(
            &path,
            library.size,
            library.sha1.as_deref(),
            library.sha256.as_deref(),
        ) {
            return false;
        }
    }

    let jars = jar_mod_dir(shared, &manifest);
    for jar_mod in &manifest.jar_mods {
        let path = jars.join(format!("{:03}.zip", jar_mod.order));
        if !verify_file(
            &path,
            jar_mod.size,
            jar_mod.sha1.as_deref(),
            jar_mod.sha256.as_deref(),
        ) {
            return false;
        }
    }
    true
}

fn valid_zip(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return false;
    };
    if archive.is_empty() {
        return false;
    }
    archive.by_index(0).is_ok()
}

fn verify_file(path: &Path, size: Option<u64>, sha1: Option<&str>, sha256: Option<&str>) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() || size.is_some_and(|size| metadata.len() != size) {
        return false;
    }
    if let Some(expected) = sha1 {
        return file_hash(path, false).is_some_and(|actual| actual == expected);
    }
    if let Some(expected) = sha256 {
        return file_hash(path, true).is_some_and(|actual| actual == expected);
    }
    metadata.len() > 0
}

fn file_hash(path: &Path, sha256: bool) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut buffer = [0u8; 64 * 1024];
    let mut value = String::new();
    if sha256 {
        let mut hasher = Sha256::new();
        loop {
            let read = file.read(&mut buffer).ok()?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        for byte in hasher.finalize() {
            value.push_str(&format!("{byte:02x}"));
        }
    } else {
        let mut hasher = Sha1::new();
        loop {
            let read = file.read(&mut buffer).ok()?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        for byte in hasher.finalize() {
            value.push_str(&format!("{byte:02x}"));
        }
    }
    Some(value)
}

/// Materialize historical FML libraries where the legacy relauncher expects
/// them: `<gameDir>/lib`. The shared cache stays immutable during launch.
pub fn prepare_instance(
    shared: &Path,
    instance_dir: &Path,
    version_id: &str,
) -> Result<(), String> {
    let Some(manifest) = installed_manifest(shared, version_id) else {
        return Ok(());
    };
    let lib_dir = instance_dir.join("lib");
    let mut filenames = HashSet::new();
    for library in &manifest.fml_libraries {
        filenames.insert(
            library
                .fml_filename()
                .map_err(|error| format!("Librería FML inválida: {error}"))?,
        );
    }
    cleanup_previous_fml(&lib_dir, &filenames)?;
    if manifest.fml_libraries.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(&lib_dir)
        .map_err(|error| format!("No se pudo preparar {}: {error}", lib_dir.display()))?;
    let source_dir = fml_dir(shared, &manifest);
    for library in &manifest.fml_libraries {
        let filename = library
            .fml_filename()
            .map_err(|error| format!("Librería FML inválida: {error}"))?;
        let source = source_dir.join(&filename);
        if !verify_file(
            &source,
            library.size,
            library.sha1.as_deref(),
            library.sha256.as_deref(),
        ) {
            return Err(format!(
                "Falta la librería FML {filename} para Forge {} de Minecraft {}",
                manifest.maven_version, manifest.minecraft
            ));
        }
        let destination = lib_dir.join(&filename);
        if verify_file(
            &destination,
            library.size,
            library.sha1.as_deref(),
            library.sha256.as_deref(),
        ) {
            continue;
        }
        let temporary = lib_dir.join(format!(".cubic-fml-{}", uuid::Uuid::new_v4()));
        let result = std::fs::copy(&source, &temporary).and_then(|_| {
            let _ = std::fs::remove_file(&destination);
            std::fs::rename(&temporary, &destination)
        });
        if let Err(error) = result {
            let _ = std::fs::remove_file(&temporary);
            return Err(format!(
                "No se pudo instalar la librería FML {filename}: {error}"
            ));
        }
    }
    let marker = lib_dir.join(FML_MARKER);
    let mut listing: Vec<&String> = filenames.iter().collect();
    listing.sort();
    let content = listing
        .into_iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&marker, format!("{content}\n"))
        .map_err(|error| format!("No se pudo guardar el manifiesto de FML: {error}"))?;
    info!(
        "Librerías FML preparadas para Forge {} en {}",
        manifest.maven_version,
        lib_dir.display()
    );
    Ok(())
}

/// Remove only files this launcher materialized for the previous Forge build.
fn cleanup_previous_fml(lib_dir: &Path, keep: &HashSet<String>) -> Result<(), String> {
    let marker = lib_dir.join(FML_MARKER);
    let Ok(content) = std::fs::read_to_string(&marker) else {
        return Ok(());
    };
    for name in content.lines().filter(|line| !line.is_empty()) {
        if keep.contains(name) || zellkern::path_security::validate_component(name).is_err() {
            continue;
        }
        let path = lib_dir.join(name);
        if path.is_file() {
            std::fs::remove_file(&path)
                .map_err(|error| format!("No se pudo limpiar {name}: {error}"))?;
        }
    }
    if keep.is_empty() {
        let _ = std::fs::remove_file(&marker);
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/services/legacyforge.rs"]
mod tests;
