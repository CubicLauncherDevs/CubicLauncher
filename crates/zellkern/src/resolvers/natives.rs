use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use log::{debug, info, warn};

use crate::{Error, MCVersion, VersionManifest};

/// Determine the native subdirectory based on Minecraft version.
/// Versions >= 26.2 use "java" subdirectory.
pub fn natives_subdir(version: &MCVersion) -> &'static str {
    if version.major > 26 || (version.major == 26 && version.minor >= 2) {
        "java"
    } else {
        ""
    }
}

/// Like [`natives_subdir`], but from a raw version id such as `26.3`.
///
/// Use the resolved *base* version id here: loader ids (`fabric-loader-*`,
/// `quilt-loader-*`, ...) do not parse as a Minecraft version and would
/// otherwise select the legacy (empty) subdirectory.
pub fn natives_subdir_for_id(version_id: &str) -> &'static str {
    match crate::parse_version(version_id) {
        Some(version) => natives_subdir(&version),
        None => "",
    }
}

pub fn extract_natives(
    manifest: &VersionManifest,
    lib_dir: &Path,
    natives_dir: &Path,
) -> Result<(), Error> {
    fs::create_dir_all(natives_dir)?;

    let Some(libraries) = &manifest.libraries else {
        return Ok(());
    };

    for lib in libraries {
        if !lib.should_include() || !lib.is_correct_arch() {
            continue;
        }

        let native_artifact = match lib.native_artifact() {
            Some(art) => art,
            None => {
                if lib.is_native() {
                    let jar_path = lib_dir.join(lib.get_path());
                    if jar_path.exists() {
                        extract_jar(&jar_path, natives_dir)?;
                    } else {
                        warn!("Legacy native JAR not found: {}", jar_path.display());
                    }
                }
                continue;
            }
        };

        let jar_path = lib_dir.join(&native_artifact.path);
        if !jar_path.exists() {
            warn!("Native JAR not found, skipping: {}", jar_path.display());
            continue;
        }

        extract_jar(&jar_path, natives_dir)?;
    }
    Ok(())
}

pub fn extract_jar(jar_path: &Path, dest_dir: &Path) -> Result<(), Error> {
    let file = fs::File::open(jar_path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Failed to open JAR {}: {e}", jar_path.display()),
        )
    })?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| std::io::Error::other(e.to_string()))?;

        let name = entry
            .name()
            .map_err(|e| std::io::Error::other(e.to_string()))?
            .to_string();

        if !is_native_file(&name) {
            continue;
        }

        let file_name = Path::new(&name)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();

        if file_name.is_empty() {
            continue;
        }

        let out_path = dest_dir.join(&file_name);

        // El tamaño coincide en un DLL truncado por una escritura a medias, así
        // que hay que comprobar el contenido: Windows lo rechaza con el error
        // 193 (ERROR_BAD_EXE_FORMAT) al cargarlo.
        if matches_entry(&out_path, entry.size(), entry.crc32()) {
            debug!("Native already extracted: {}", out_path.display());
            continue;
        }

        let mut buf = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut buf)?;

        // Escribir en el destino final dejaba natives a medio escribir si el
        // proceso moría durante la extracción; el rename es atómico.
        let tmp_path = dest_dir.join(format!("{file_name}.{}.cubic-tmp", uuid::Uuid::new_v4()));
        if let Err(error) = fs::write(&tmp_path, &buf) {
            let _ = fs::remove_file(&tmp_path);
            return Err(error.into());
        }
        if let Err(error) = fs::rename(&tmp_path, &out_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(error.into());
        }
        info!("Extracted native: {} -> {}", file_name, dest_dir.display());
    }

    Ok(())
}

fn matches_entry(path: &Path, size: u64, crc32: u32) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() != size {
        return false;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };

    let mut hasher = crc32fast::Hasher::new();
    let mut buf = [0u8; 1 << 16];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => hasher.update(&buf[..read]),
            Err(_) => return false,
        }
    }
    hasher.finalize() == crc32
}

pub fn is_native_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower.starts_with("meta-inf") || lower.ends_with('/') {
        return false;
    }
    lower.ends_with(".so")
        || lower.ends_with(".dll")
        || lower.ends_with(".dylib")
        || lower.ends_with(".jnilib")
        || lower.contains(".so.")
}

pub fn list_native_jars(manifest: &VersionManifest, lib_dir: &Path) -> Vec<PathBuf> {
    let Some(libraries) = &manifest.libraries else {
        return vec![];
    };
    libraries
        .iter()
        .filter(|l| l.should_include() && l.is_correct_arch() && l.is_native())
        .map(|l| lib_dir.join(l.get_path()))
        .collect()
}

#[cfg(test)]
#[path = "../tests/resolvers/natives.rs"]
mod tests;
