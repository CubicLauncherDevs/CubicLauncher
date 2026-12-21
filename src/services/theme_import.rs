use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::theme;

const MAX_IMPORT_BYTES: u64 = 100 * 1024 * 1024;
const MAX_IMPORT_ENTRIES: usize = 4096;

fn staging_root() -> Result<PathBuf, String> {
    let root = theme::themes_root();
    std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let staging = root.join(format!(".theme-import-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(staging.join("theme")).map_err(|error| error.to_string())?;
    Ok(staging)
}

fn theme_id_from_manifest(theme_dir: &Path) -> Result<String, String> {
    let (name, author) = if theme_dir.join("Meta.toml").is_file() {
        let content = std::fs::read_to_string(theme_dir.join("Meta.toml"))
            .map_err(|error| error.to_string())?;
        let value: toml::Value =
            toml::from_str(&content).map_err(|error| format!("Meta.toml inválido: {error}"))?;
        let table = value
            .as_table()
            .ok_or_else(|| "Meta.toml inválido".to_string())?;
        (
            table
                .get("name")
                .and_then(toml::Value::as_str)
                .unwrap_or("")
                .to_string(),
            table
                .get("author")
                .and_then(toml::Value::as_str)
                .unwrap_or("")
                .to_string(),
        )
    } else {
        let content = std::fs::read_to_string(theme_dir.join("theme.json"))
            .map_err(|error| error.to_string())?;
        let value: serde_json::Value = serde_json::from_str(&content)
            .map_err(|error| format!("theme.json inválido: {error}"))?;
        (
            value
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            value
                .get("author")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
        )
    };
    let normalize = |text: &str| {
        text.trim()
            .to_lowercase()
            .replace(' ', "_")
            .chars()
            .map(|ch| {
                if ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                    ch
                } else {
                    '_'
                }
            })
            .collect::<String>()
    };
    let name = normalize(&name);
    let author = normalize(&author);
    let id = if author.is_empty() {
        name
    } else {
        format!("{name}_{author}")
    };
    let id = id.trim_matches('.').to_string();
    if id.is_empty() || id.len() > 64 || id == "." || id == ".." {
        return Err("El theme no tiene un nombre válido".into());
    }
    Ok(id)
}

fn validate_staged(theme_dir: &Path, id: &str) -> Result<(), String> {
    if !theme::validate_theme_dir(theme_dir, id) {
        return Err("El theme no contiene un manifiesto válido".into());
    }
    Ok(())
}

fn install_staged(staging: &Path, id: &str) -> Result<(), String> {
    let root = theme::themes_root();
    let destination = root.join(id);
    let staged_theme = staging.join("theme");
    let backup = staging.join("backup");
    let had_previous = destination.exists();
    if had_previous {
        std::fs::rename(&destination, &backup).map_err(|error| error.to_string())?;
    }
    if let Err(error) = std::fs::rename(&staged_theme, &destination) {
        if had_previous {
            let _ = std::fs::rename(&backup, &destination);
        }
        return Err(format!("No se pudo instalar el theme: {error}"));
    }
    let _ = std::fs::remove_dir_all(staging);
    theme::invalidate_themes();
    Ok(())
}

fn safe_relative_path(name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    if name.contains(':') || name.contains('\0') {
        return None;
    }
    let mut out = PathBuf::new();
    for component in Path::new(&name).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn copy_limited(reader: &mut impl Read, out_path: &Path, used: &mut u64) -> Result<(), String> {
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut file = std::fs::File::create(out_path).map_err(|error| error.to_string())?;
    let remaining = MAX_IMPORT_BYTES.saturating_sub(*used);
    let mut limited = reader.take(remaining + 1);
    let written = std::io::copy(&mut limited, &mut file).map_err(|error| error.to_string())?;
    *used = used.saturating_add(written);
    if *used > MAX_IMPORT_BYTES {
        return Err("El theme supera el tamaño máximo permitido".into());
    }
    file.flush().map_err(|error| error.to_string())
}

fn import_zip(source: &Path, theme_dir: &Path) -> Result<(), String> {
    let file = std::fs::File::open(source).map_err(|error| error.to_string())?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| format!("Archivo de theme inválido: {error}"))?;
    if archive.len() > MAX_IMPORT_ENTRIES {
        return Err("El theme tiene demasiados archivos".into());
    }
    let mut manifest_json: Option<String> = None;
    let mut manifest_v2: Option<String> = None;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let name = entry
            .name()
            .map_err(|error| error.to_string())?
            .replace('\\', "/");
        if name == "theme.json" || name.ends_with("/theme.json") {
            manifest_json = Some(name);
            break;
        }
        if name == "Meta.toml" || name.ends_with("/Meta.toml") {
            manifest_v2 = Some(name);
        }
    }
    let manifest = manifest_json
        .or(manifest_v2)
        .ok_or_else(|| "El archivo no contiene theme.json ni Meta.toml".to_string())?;
    let prefix = manifest
        .rsplit_once('/')
        .map(|(prefix, _)| format!("{prefix}/"))
        .unwrap_or_default();
    let mut used = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        if entry.is_symlink() {
            return Err("El theme contiene enlaces simbólicos".into());
        }
        let raw_name = entry
            .name()
            .map_err(|error| error.to_string())?
            .replace('\\', "/");
        let Some(relative) = raw_name.strip_prefix(prefix.as_str()) else {
            continue;
        };
        if relative.is_empty() {
            continue;
        }
        if entry.is_dir() || relative.ends_with('/') {
            continue;
        }
        let Some(relative) = safe_relative_path(relative) else {
            return Err(format!("Ruta insegura en el theme: {raw_name}"));
        };
        copy_limited(&mut entry, &theme_dir.join(relative), &mut used)?;
    }
    Ok(())
}

fn import_json_file(source: &Path, theme_dir: &Path) -> Result<(), String> {
    let content = std::fs::read_to_string(source).map_err(|error| error.to_string())?;
    std::fs::write(theme_dir.join("theme.json"), &content).map_err(|error| error.to_string())?;
    let value: serde_json::Value =
        serde_json::from_str(&content).map_err(|error| format!("theme.json inválido: {error}"))?;
    if let Some(bg) = value.get("bg_image").and_then(serde_json::Value::as_str)
        && !bg.starts_with('/')
        && !bg.starts_with("file:")
        && let Some(source_dir) = source.parent()
        && let Some(relative) = safe_relative_path(bg)
    {
        let source_bg = source_dir.join(&relative);
        if source_bg.is_file() {
            let destination = theme_dir.join(relative);
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            let _ = std::fs::copy(&source_bg, destination);
        }
    }
    Ok(())
}

fn import_directory(source: &Path, theme_dir: &Path) -> Result<(), String> {
    let mut used = 0u64;
    let mut pending = vec![PathBuf::new()];
    let mut entries = 0usize;
    while let Some(relative) = pending.pop() {
        let current = source.join(&relative);
        let directory = std::fs::read_dir(&current).map_err(|error| error.to_string())?;
        for entry in directory.flatten() {
            entries += 1;
            if entries > MAX_IMPORT_ENTRIES {
                return Err("El theme tiene demasiados archivos".into());
            }
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            let name = entry.file_name();
            let child_relative = relative.join(&name);
            if kind.is_dir() {
                pending.push(child_relative);
            } else if kind.is_file() {
                let mut file =
                    std::fs::File::open(entry.path()).map_err(|error| error.to_string())?;
                copy_limited(&mut file, &theme_dir.join(child_relative), &mut used)?;
            }
        }
    }
    Ok(())
}

fn import_one(source: &Path) -> Result<Option<String>, String> {
    let staging = staging_root()?;
    let theme_dir = staging.join("theme");
    let result = (|| -> Result<Option<String>, String> {
        if source.is_dir() {
            let has_manifest =
                source.join("Meta.toml").is_file() || source.join("theme.json").is_file();
            if !has_manifest {
                return Ok(None);
            }
            import_directory(source, &theme_dir)?;
        } else if source.is_file() {
            let extension = source
                .extension()
                .and_then(|extension| extension.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            let file_name = source
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if extension == "zip" || extension == "cbth" {
                import_zip(source, &theme_dir)?;
            } else if extension == "json" || file_name.eq_ignore_ascii_case("theme.json") {
                import_json_file(source, &theme_dir)?;
            } else {
                return Ok(None);
            }
        } else {
            return Ok(None);
        }
        let id = theme_id_from_manifest(&theme_dir)?;
        validate_staged(&theme_dir, &id)?;
        install_staged(&staging, &id)?;
        Ok(Some(id))
    })();
    if result.is_err() || matches!(result, Ok(None)) {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result
}

pub fn is_theme_candidate(path: &Path) -> bool {
    if path.is_dir() {
        return path.join("Meta.toml").is_file() || path.join("theme.json").is_file();
    }
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("theme.json"))
    {
        return true;
    }
    matches!(
        path.extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("zip" | "cbth" | "json")
    )
}

/// Imports a theme from a dropped path. Returns the imported raw theme id.
pub fn import_paths(paths: &[PathBuf]) -> Result<Option<String>, String> {
    let mut last_error = None;
    for path in paths {
        match import_one(path) {
            Ok(Some(id)) => return Ok(Some(id)),
            Ok(None) => {}
            Err(error) => last_error = Some(error),
        }
    }
    match last_error {
        Some(error) => Err(error),
        None => Ok(None),
    }
}

/// Opens the picker and imports the selected `.zip`/`.cbth`. Meant to run on a blocking task.
pub fn import_dialog() -> Result<Option<String>, String> {
    let Some(path) = rfd::FileDialog::new()
        .set_title(super::i18n::t("settings.launcher.themesImport"))
        .add_filter(super::i18n::t("settings.launcher.themes"), &["zip", "cbth"])
        .pick_file()
    else {
        return Ok(None);
    };
    import_paths(&[path])
}

fn user_theme_id(id: &str) -> Result<&str, String> {
    let raw = id.strip_prefix("user:").unwrap_or(id);
    if raw.is_empty()
        || raw == "."
        || raw == ".."
        || raw.contains(['/', '\\', ':', '\0'])
        || !matches!(
            Path::new(raw).components().next(),
            Some(Component::Normal(_))
        )
        || Path::new(raw).components().count() != 1
    {
        return Err("Identificador de theme inválido".into());
    }
    Ok(raw)
}

fn validate_export_path(dest: &Path) -> Result<(), String> {
    if dest.file_name().is_none()
        || dest
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("Ruta de exportación inválida".into());
    }
    let extension = dest
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("cbth" | "zip") => Ok(()),
        _ => Err("La exportación debe ser un archivo .cbth o .zip".into()),
    }
}

fn add_theme_dir(
    zip: &mut zip::ZipWriter<std::fs::File>,
    dir: &Path,
    prefix: &Path,
    options: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    let mut entries = std::fs::read_dir(dir)
        .map_err(|error| format!("No se pudo leer el theme: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("No se pudo leer el theme: {error}"))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        if kind.is_symlink() {
            return Err("El theme contiene enlaces simbólicos".into());
        }
        let relative = path
            .strip_prefix(prefix)
            .map_err(|error| error.to_string())?;
        let name = relative.to_string_lossy().replace('\\', "/");
        if kind.is_dir() {
            zip.add_directory(name.as_str(), options)
                .map_err(|error| format!("No se pudo agregar el directorio al ZIP: {error}"))?;
            add_theme_dir(zip, &path, prefix, options)?;
        } else if kind.is_file() {
            let mut file = std::fs::File::open(&path)
                .map_err(|error| format!("No se pudo leer {name}: {error}"))?;
            zip.start_file(name.as_str(), options)
                .map_err(|error| format!("No se pudo agregar el archivo al ZIP: {error}"))?;
            std::io::copy(&mut file, &mut *zip)
                .map_err(|error| format!("No se pudo escribir el ZIP: {error}"))?;
        }
    }
    Ok(())
}

/// Zips a user theme directory preserving its relative layout.
pub fn export_theme(id: &str, dest: &Path) -> Result<(), String> {
    let raw_id = user_theme_id(id)?;
    validate_export_path(dest)?;
    let theme_dir = theme::themes_root().join(raw_id);
    if !theme_dir.is_dir() {
        return Err("El theme no existe".into());
    }
    if dest.starts_with(&theme_dir) {
        return Err("La ruta de exportación no puede estar dentro del theme".into());
    }
    let result = (|| -> Result<(), String> {
        let file = std::fs::File::create(dest)
            .map_err(|error| format!("No se pudo crear el archivo: {error}"))?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        add_theme_dir(&mut zip, &theme_dir, &theme_dir, options)?;
        zip.finish()
            .map_err(|error| format!("No se pudo finalizar el ZIP: {error}"))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

/// Opens the save dialog and exports the selected user theme. Meant to run on a blocking task.
pub fn export_dialog(id: &str) -> Result<Option<String>, String> {
    let raw_id = user_theme_id(id)?;
    if !theme::themes_root().join(raw_id).is_dir() {
        return Err("El theme no existe".into());
    }
    let Some(mut path) = rfd::FileDialog::new()
        .set_title(super::i18n::t("settings.launcher.themesExport"))
        .add_filter(
            super::i18n::t("settings.launcher.cbthTheme"),
            &["cbth", "zip"],
        )
        .set_file_name(format!("{raw_id}.cbth"))
        .save_file()
    else {
        return Ok(None);
    };
    if path.extension().is_none() {
        path.set_extension("cbth");
    }
    export_theme(raw_id, &path)?;
    Ok(Some(path.to_string_lossy().into_owned()))
}
