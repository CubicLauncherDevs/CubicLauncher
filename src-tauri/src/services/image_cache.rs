//! Caché content-addressed para imágenes que el WebView carga por `asset:`.
//!
//! El nombre deriva del contenido, así que una skin nueva produce otra URL y
//! la caché del WebView no necesita parámetros de versión. Los archivos viven
//! bajo `.cubic/cache`, dentro del scope que ya usa el asset protocol.

use crate::core::PathManager;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::fmt::Write as FmtWrite;
use std::io::Write as IoWrite;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

const HASH_BYTES: usize = 8;
const MAX_CACHE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_CACHE_ENTRIES: usize = 512;

// La poda recorre el mismo directorio donde otra escritura tiene su temporal.
static CACHE_WRITE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

pub(crate) fn store(kind: &str, bytes: &[u8], extension: &str) -> Result<PathBuf, String> {
    let dir = PathManager::get().cache_subdir(kind);
    store_in(&dir, bytes, extension)
}

pub(crate) fn store_in(dir: &Path, bytes: &[u8], extension: &str) -> Result<PathBuf, String> {
    let _guard = CACHE_WRITE_LOCK.lock();
    if bytes.is_empty() {
        return Err("La imagen está vacía".to_string());
    }

    std::fs::create_dir_all(dir)
        .map_err(|e| format!("No se pudo crear la caché de imágenes: {e}"))?;

    let destination = dir.join(format!("{}.{}", short_hash(bytes), extension));
    if destination.is_file() {
        return Ok(destination);
    }

    let mut temporary = tempfile::NamedTempFile::new_in(dir)
        .map_err(|e| format!("No se pudo preparar la imagen: {e}"))?;
    temporary
        .write_all(bytes)
        .map_err(|e| format!("No se pudo escribir la imagen: {e}"))?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|e| format!("No se pudo sincronizar la imagen: {e}"))?;

    match temporary.persist(&destination) {
        Ok(_) => {
            prune(dir);
            Ok(destination)
        }
        // Otra escritura con el mismo contenido ganó la carrera.
        Err(error) if destination.is_file() => {
            drop(error);
            Ok(destination)
        }
        Err(error) => Err(format!("No se pudo guardar la imagen: {}", error.error)),
    }
}

fn short_hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hash = String::with_capacity(HASH_BYTES * 2);
    for byte in digest.iter().take(HASH_BYTES) {
        let _ = write!(hash, "{byte:02x}");
    }
    hash
}

fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let mut total = 0u64;
    for entry in entries.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        total += metadata.len();
        files.push((
            metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            metadata.len(),
            entry.path(),
        ));
    }
    if total <= MAX_CACHE_BYTES && files.len() <= MAX_CACHE_ENTRIES {
        return;
    }
    files.sort_unstable_by_key(|(modified, _, _)| *modified);
    let mut count = files.len();
    for (_, len, path) in files {
        if total <= MAX_CACHE_BYTES && count <= MAX_CACHE_ENTRIES {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total -= len;
            count -= 1;
        }
    }
}

#[cfg(test)]
#[path = "../tests/services/image_cache.rs"]
mod tests;
