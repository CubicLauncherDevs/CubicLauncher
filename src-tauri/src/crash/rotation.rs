use super::RetentionPolicy;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use zip::write::SimpleFileOptions;

const MIN_AGE_BEFORE_COMPRESSION: Duration = Duration::from_secs(2);

struct Entry {
    path: PathBuf,
    modified: SystemTime,
    size: u64,
}

fn report_stem(path: &Path) -> &str {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
}

fn newest_stem(entries: &[Entry]) -> Option<String> {
    entries
        .iter()
        .map(|entry| report_stem(&entry.path))
        .max()
        .map(str::to_string)
}

fn report_entries(dir: &Path) -> Vec<Entry> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    read_dir
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let extension = path.extension()?.to_str()?;
            if extension != "txt" && extension != "zip" {
                return None;
            }
            let metadata = std::fs::symlink_metadata(&path).ok()?;
            if !metadata.file_type().is_file() {
                return None;
            }
            Some(Entry {
                path,
                modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                size: metadata.len(),
            })
        })
        .collect()
}

pub(crate) fn rotate(dir: &Path, keep: Option<&Path>, policy: RetentionPolicy) {
    compress_older(dir, keep, MIN_AGE_BEFORE_COMPRESSION);
    enforce_retention(dir, keep, policy);
}

#[cfg(test)]
pub(crate) fn rotate_for_test(dir: &Path, keep: Option<&Path>, policy: RetentionPolicy) {
    compress_older(dir, keep, Duration::ZERO);
    enforce_retention(dir, keep, policy);
}

fn compress_older(dir: &Path, keep: Option<&Path>, min_age: Duration) {
    let mut entries = report_entries(dir);
    entries.retain(|entry| entry.path.extension().is_some_and(|ext| ext == "txt"));
    if entries.is_empty() {
        return;
    }
    entries.sort_by(|left, right| report_stem(&right.path).cmp(report_stem(&left.path)));

    let protected = keep
        .filter(|path| path.exists())
        .map(Path::to_path_buf)
        .or_else(|| entries.first().map(|entry| entry.path.clone()));
    let now = SystemTime::now();
    for entry in entries {
        if protected.as_deref() == Some(entry.path.as_path()) {
            continue;
        }
        if now
            .duration_since(entry.modified)
            .is_ok_and(|age| age < min_age)
        {
            continue;
        }
        let _ = compress_one(&entry.path);
    }
}

fn compress_one(txt: &Path) -> Result<(), String> {
    let bytes = std::fs::read(txt).map_err(|error| error.to_string())?;
    let file_name = txt
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Nombre de reporte inválido")?
        .to_string();
    let zip_path = txt.with_extension("zip");

    if zip_path.exists() {
        if verify_zip(&zip_path, &file_name, &bytes).is_ok() {
            let _ = std::fs::remove_file(txt);
            return Ok(());
        }
        return Err("El ZIP existente no coincide con el reporte".into());
    }

    let dir = txt.parent().ok_or("Directorio de reporte inválido")?;
    let temporary = tempfile::Builder::new()
        .prefix(".crash-")
        .suffix(".zip.tmp")
        .tempfile_in(dir)
        .map_err(|error| error.to_string())?;
    let file = temporary.reopen().map_err(|error| error.to_string())?;
    let mut writer = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    writer
        .start_file(&file_name, options)
        .map_err(|error| error.to_string())?;
    writer
        .write_all(&bytes)
        .map_err(|error| error.to_string())?;
    let file = writer.finish().map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);

    verify_zip(temporary.path(), &file_name, &bytes)?;
    temporary
        .persist(&zip_path)
        .map_err(|error| error.error.to_string())?;
    std::fs::remove_file(txt).map_err(|error| error.to_string())?;
    Ok(())
}

fn verify_zip(path: &Path, name: &str, expected: &[u8]) -> Result<(), String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    let mut entry = archive.by_name(name).map_err(|error| error.to_string())?;
    let mut actual = Vec::new();
    entry
        .read_to_end(&mut actual)
        .map_err(|error| error.to_string())?;
    if actual != expected {
        return Err("El contenido del ZIP no coincide".into());
    }
    Ok(())
}

fn enforce_retention(dir: &Path, keep: Option<&Path>, policy: RetentionPolicy) {
    let mut entries = report_entries(dir);
    if entries.is_empty() {
        return;
    }
    entries.sort_by(|left, right| report_stem(&left.path).cmp(report_stem(&right.path)));
    let newest = newest_stem(&entries);
    let total: u64 = entries.iter().map(|entry| entry.size).sum();
    let mut count = entries.len() as u64;
    let mut bytes = total;

    for entry in &entries {
        let protected = keep.is_some_and(|keep| keep == entry.path.as_path())
            || newest.as_deref() == Some(report_stem(&entry.path));
        if protected {
            continue;
        }
        if count <= u64::from(policy.limit) && bytes <= policy.max_bytes {
            break;
        }
        if std::fs::remove_file(&entry.path).is_ok() {
            count -= 1;
            bytes = bytes.saturating_sub(entry.size);
        }
    }
}
