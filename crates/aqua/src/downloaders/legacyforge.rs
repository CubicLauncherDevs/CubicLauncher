use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;

use log::info;
use zellkern::legacyforge::{
    LegacyForgeDuplicates, LegacyForgeInstallMethod, LegacyForgeJarMod, LegacyForgeLibrary,
    LegacyForgeManifest, LegacyForgeMetaInf,
};
use zellkern::maven_to_path;

use super::batch::{DownloadBatch, DownloadItemSpec};
use crate::AquaError;
use crate::progress::{DownloadStage, ProgressSender};

const MAX_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

pub const FML_DIR: &str = "legacyforge/fml";
pub const JAR_MOD_DIR: &str = "legacyforge/jars";
pub const SIDECAR: &str = "legacyforge.json";

#[derive(Debug, Clone)]
pub struct LegacyForgeJarInput {
    pub path: PathBuf,
    pub order: u32,
    pub meta_inf: LegacyForgeMetaInf,
    pub duplicates: LegacyForgeDuplicates,
}

pub struct LegacyForgeBatch {
    shared_dir: PathBuf,
    version_id: String,
    manifest: LegacyForgeManifest,
    items: Vec<DownloadItemSpec>,
    jar_mods: Vec<LegacyForgeJarInput>,
    version_json: Vec<u8>,
    sidecar: Vec<u8>,
}

impl LegacyForgeBatch {
    pub fn new(
        shared_dir: &Path,
        version_id: &str,
        manifest: LegacyForgeManifest,
    ) -> Result<Self, AquaError> {
        zellkern::path_security::validate_version(version_id)?;
        zellkern::path_security::validate_version(&manifest.maven_version)?;
        manifest.validate()?;

        let version_json = serde_json::to_vec(&manifest.to_version_json(version_id)?)?;
        let sidecar = serde_json::to_vec(&manifest)?;
        let mut items = Vec::new();
        let mut seen = HashSet::new();

        for library in &manifest.libraries {
            let path = maven_to_path(&library.name);
            add_library_item(
                library,
                shared_dir.join("libraries").join(path),
                &mut items,
                &mut seen,
            )?;
        }

        let fml_dir = shared_dir.join(FML_DIR).join(&manifest.maven_version);
        for library in &manifest.fml_libraries {
            let filename = library.fml_filename()?;
            add_library_item(library, fml_dir.join(filename), &mut items, &mut seen)?;
        }

        let jar_root = shared_dir.join(JAR_MOD_DIR).join(&manifest.maven_version);
        let mut jar_mods = Vec::with_capacity(manifest.jar_mods.len());
        for jar_mod in &manifest.jar_mods {
            let destination = jar_root.join(format!("{:03}.zip", jar_mod.order));
            add_jar_item(jar_mod, &destination, &mut items)?;
            jar_mods.push(LegacyForgeJarInput {
                path: destination,
                order: jar_mod.order,
                meta_inf: jar_mod.install.meta_inf,
                duplicates: jar_mod.install.duplicates,
            });
        }

        Ok(Self {
            shared_dir: shared_dir.to_path_buf(),
            version_id: version_id.to_string(),
            manifest,
            items,
            jar_mods,
            version_json,
            sidecar,
        })
    }

    pub fn manifest(&self) -> &LegacyForgeManifest {
        &self.manifest
    }
}

impl DownloadBatch for LegacyForgeBatch {
    fn name(&self) -> String {
        self.version_id.clone()
    }

    fn items(&self) -> &[DownloadItemSpec] {
        &self.items
    }

    fn finalize(
        &self,
        _progress_tx: Option<ProgressSender>,
    ) -> Pin<Box<dyn Future<Output = Result<(), AquaError>> + Send + '_>> {
        let shared_dir = self.shared_dir.clone();
        let version_id = self.version_id.clone();
        let manifest = self.manifest.clone();
        let jar_mods = self.jar_mods.clone();
        let version_json = self.version_json.clone();
        let sidecar = self.sidecar.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                install_jar_mods(&shared_dir, &version_id, &manifest, &jar_mods)?;
                write_version_metadata(&shared_dir, &version_id, &version_json, &sidecar)
            })
            .await?
        })
    }
}

fn install_jar_mods(
    shared_dir: &Path,
    version_id: &str,
    manifest: &LegacyForgeManifest,
    jar_mods: &[LegacyForgeJarInput],
) -> Result<(), AquaError> {
    if manifest.install_method != LegacyForgeInstallMethod::JarMod {
        return Ok(());
    }
    let base = shared_dir
        .join("versions")
        .join(&manifest.minecraft)
        .join(format!("{}.jar", manifest.minecraft));
    if !base.is_file() {
        return Err(AquaError::MissingFile(base.display().to_string()));
    }
    let output = shared_dir
        .join("versions")
        .join(version_id)
        .join(format!("{version_id}.jar"));
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut inputs = jar_mods.to_vec();
    inputs.sort_by_key(|input| input.order);
    apply_jar_mods(&base, &inputs, &output)?;
    info!(
        "LegacyForge derived client JAR written: {}",
        output.display()
    );
    Ok(())
}

fn write_version_metadata(
    shared_dir: &Path,
    version_id: &str,
    version_json: &[u8],
    sidecar: &[u8],
) -> Result<(), AquaError> {
    let dir = shared_dir.join("versions").join(version_id);
    std::fs::create_dir_all(&dir)?;
    write_metadata_blocking(&dir.join(format!("{version_id}.json")), version_json)?;
    write_metadata_blocking(&dir.join(SIDECAR), sidecar)
}

fn add_library_item(
    library: &LegacyForgeLibrary,
    destination: PathBuf,
    items: &mut Vec<DownloadItemSpec>,
    seen: &mut HashSet<PathBuf>,
) -> Result<(), AquaError> {
    if !seen.insert(destination.clone()) {
        return Ok(());
    }
    let hash = library
        .sha1
        .as_deref()
        .or(library.sha256.as_deref())
        .unwrap_or_default();
    let mut item = DownloadItemSpec::new(library.download.clone(), destination, &library.name)
        .with_hash(hash)
        .with_stage(DownloadStage::Library);
    if let Some(size) = library.size {
        item = item.with_size(size);
    }
    items.push(item);
    Ok(())
}

fn add_jar_item(
    jar_mod: &LegacyForgeJarMod,
    destination: &Path,
    items: &mut Vec<DownloadItemSpec>,
) -> Result<(), AquaError> {
    let hash = jar_mod
        .sha1
        .as_deref()
        .or(jar_mod.sha256.as_deref())
        .unwrap_or_default();
    let mut item = DownloadItemSpec::new(
        jar_mod.download.clone(),
        destination.to_path_buf(),
        &jar_mod.name,
    )
    .with_hash(hash)
    .with_stage(DownloadStage::Library);
    if let Some(size) = jar_mod.size {
        item = item.with_size(size);
    }
    items.push(item);
    Ok(())
}

fn write_metadata_blocking(path: &Path, bytes: &[u8]) -> Result<(), AquaError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("tmp.{}", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        let _ = std::fs::remove_file(path);
        std::fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(AquaError::from)
}

struct Entry {
    data: Vec<u8>,
}

/// Merge Forge jar mods into a derived client JAR.
///
/// The archive is validated as untrusted input: absolute paths, parent
/// references, symlinks, oversized entries and oversized totals are rejected.
pub fn apply_jar_mods(
    base: &Path,
    mods: &[LegacyForgeJarInput],
    output: &Path,
) -> Result<(), AquaError> {
    let mut entries: HashMap<String, Entry> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut total = 0u64;

    read_archive(
        base,
        LegacyForgeMetaInf::Preserve,
        None,
        &mut entries,
        &mut order,
        &mut total,
    )?;
    for jar_mod in mods {
        read_archive(
            &jar_mod.path,
            jar_mod.meta_inf,
            Some(jar_mod.duplicates),
            &mut entries,
            &mut order,
            &mut total,
        )?;
    }

    let temporary = output.with_extension(format!("tmp.{}", uuid::Uuid::new_v4()));
    let result = (|| {
        let file = std::fs::File::create(&temporary)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for name in &order {
            let Some(entry) = entries.get(name) else {
                continue;
            };
            zip.start_file(name.clone(), options)
                .map_err(|error| AquaError::Other(format!("Invalid JAR entry: {error}")))?;
            zip.write_all(&entry.data)?;
        }
        zip.finish()
            .map_err(|error| AquaError::Other(format!("Invalid JAR output: {error}")))?;
        validate_archive(&temporary, &order)?;
        let _ = std::fs::remove_file(output);
        std::fs::rename(&temporary, output)?;
        Ok::<_, AquaError>(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

fn read_archive(
    path: &Path,
    meta_inf: LegacyForgeMetaInf,
    duplicates: Option<LegacyForgeDuplicates>,
    entries: &mut HashMap<String, Entry>,
    order: &mut Vec<String>,
    total: &mut u64,
) -> Result<(), AquaError> {
    let file = std::fs::File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| AquaError::Other(format!("Invalid ZIP {}: {error}", path.display())))?;
    let policy = duplicates.unwrap_or(LegacyForgeDuplicates::Replace);
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| AquaError::Other(format!("Invalid ZIP entry: {error}")))?;
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry
            .name()
            .map_err(|error| {
                AquaError::Other(format!(
                    "Invalid ZIP entry name in {}: {error}",
                    path.display()
                ))
            })?
            .into_owned();
        if entry.is_symlink() {
            return Err(AquaError::Other(format!(
                "ZIP symlink rejected in {}: {}",
                path.display(),
                raw_name
            )));
        }
        let relative = zellkern::path_security::archive_path(&raw_name)
            .map_err(|error| AquaError::Other(error.to_string()))?;
        let name = relative.to_string_lossy().replace('\\', "/");
        if meta_inf == LegacyForgeMetaInf::Exclude
            && name
                .split('/')
                .next()
                .is_some_and(|part| part.eq_ignore_ascii_case("META-INF"))
        {
            continue;
        }
        if entry.size() > MAX_ENTRY_BYTES {
            return Err(AquaError::Other(format!(
                "ZIP entry too large in {}: {}",
                path.display(),
                raw_name
            )));
        }
        if entries.contains_key(&name) && policy == LegacyForgeDuplicates::Skip {
            continue;
        }
        let mut data = Vec::new();
        (&mut entry)
            .take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut data)?;
        if data.len() as u64 > MAX_ENTRY_BYTES {
            return Err(AquaError::Other(format!(
                "ZIP entry too large in {}: {}",
                path.display(),
                raw_name
            )));
        }
        *total = total.saturating_add(data.len() as u64);
        if *total > MAX_TOTAL_BYTES {
            return Err(AquaError::Other(
                "LegacyForge jar mods exceed the decompression limit".into(),
            ));
        }
        if !entries.contains_key(&name) {
            order.push(name.clone());
        }
        entries.insert(name, Entry { data });
    }
    Ok(())
}

fn validate_archive(output: &Path, expected: &[String]) -> Result<(), AquaError> {
    let file = std::fs::File::open(output)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| AquaError::Other(format!("Invalid derived JAR: {error}")))?;
    let mut names = HashSet::new();
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| AquaError::Other(format!("Invalid derived JAR entry: {error}")))?;
        let name = entry
            .name()
            .map_err(|error| AquaError::Other(format!("Invalid derived JAR entry: {error}")))?;
        names.insert(name.to_string());
    }
    if names.len() != expected.len() || !expected.iter().all(|name| names.contains(name)) {
        return Err(AquaError::Other(
            "Derived Forge client JAR failed validation".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/legacyforge_batch.rs"]
mod tests;
