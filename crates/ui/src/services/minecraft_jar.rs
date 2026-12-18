use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const INPUT_DIR: &str = "cubic-jar";
const MAX_ENTRY_SIZE: u64 = 256 * 1024 * 1024;
const MAX_ARCHIVE_SIZE: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MinecraftJarConfig {
    pub replacement: Option<JarFile>,
    #[serde(default)]
    pub mods: Vec<JarMod>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JarFile {
    pub file: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JarMod {
    #[serde(flatten)]
    pub archive: JarFile,
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum JarAction {
    Add { paths: Vec<PathBuf> },
    Replace { path: PathBuf },
    Restore,
    Remove { file: String },
    Toggle { file: String, enabled: bool },
    Move { file: String, offset: i32 },
}

impl MinecraftJarConfig {
    pub fn files(&self) -> impl Iterator<Item = &JarFile> {
        self.replacement
            .iter()
            .chain(self.mods.iter().map(|module| &module.archive))
    }

    pub fn is_active(&self) -> bool {
        self.replacement.is_some() || self.mods.iter().any(|module| module.enabled)
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut seen = HashSet::new();
        for file in self.files() {
            let stem = file
                .file
                .strip_suffix(".jar")
                .ok_or("Nombre de JAR inválido")?;
            uuid::Uuid::parse_str(stem).map_err(|_| "Nombre de JAR inválido")?;
            if !seen.insert(&file.file) {
                return Err("Archivo JAR duplicado en la configuración".into());
            }
        }
        Ok(())
    }
}

pub fn validate_minecraft_jar(config: &MinecraftJarConfig) -> Result<(), String> {
    config.validate()
}

fn open_archive(path: &Path) -> Result<zip::ZipArchive<File>, String> {
    let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    zip::ZipArchive::new(file)
        .map_err(|error| format!("Archivo JAR/ZIP inválido ({}): {error}", path.display()))
}

fn entry_name(entry: &zip::read::ZipFile<'_, File>) -> Result<String, String> {
    let name = entry.name().map_err(|error| error.to_string())?;
    if entry.enclosed_name().is_none() || name.contains('\\') || name.contains('\0') {
        return Err(format!("Ruta inválida dentro del JAR: {name}"));
    }
    if entry.size() > MAX_ENTRY_SIZE || entry.is_symlink() {
        return Err(format!("Entrada JAR no admitida: {name}"));
    }
    Ok(name.into_owned())
}

fn validate_archive(path: &Path, replacement: bool) -> Result<(), String> {
    let mut archive = open_archive(path)?;
    let mut size = 0_u64;
    let mut files = 0;
    let mut classes = false;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let name = entry_name(&entry)?;
        if entry.is_dir() {
            continue;
        }
        size = size
            .checked_add(entry.size())
            .ok_or("JAR demasiado grande")?;
        if size > MAX_ARCHIVE_SIZE {
            return Err("El contenido descomprimido del JAR supera 2 GiB".into());
        }
        // Leer hasta el final valida el CRC antes de aceptar el archivo.
        std::io::copy(&mut entry, &mut std::io::sink()).map_err(|error| error.to_string())?;
        files += 1;
        classes |= name.ends_with(".class");
    }
    if files == 0 || (replacement && !classes) {
        return Err("El archivo está vacío o no contiene clases de Minecraft".into());
    }
    Ok(())
}

fn import_file(instance_dir: &Path, source: &Path, replacement: bool) -> Result<JarFile, String> {
    let ext = source
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default();
    if !ext.eq_ignore_ascii_case("jar") && (replacement || !ext.eq_ignore_ascii_case("zip")) {
        return Err("Selecciona un archivo .jar (o .zip para mods)".into());
    }
    let dir = instance_dir.join(INPUT_DIR);
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir).map_err(|error| error.to_string())?;
    let mut input = File::open(source).map_err(|error| error.to_string())?;
    std::io::copy(&mut input, &mut temp).map_err(|error| error.to_string())?;
    validate_archive(temp.path(), replacement)?;
    let file = format!("{}.jar", uuid::Uuid::new_v4());
    temp.persist(dir.join(&file))
        .map_err(|error| error.to_string())?;
    Ok(JarFile {
        file,
        name: source
            .file_name()
            .ok_or("Archivo sin nombre")?
            .to_string_lossy()
            .into_owned(),
    })
}

fn is_signature(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let Some(tail) = upper.strip_prefix("META-INF/") else {
        return false;
    };
    !tail.contains('/')
        && (tail == "MANIFEST.MF"
            || tail.starts_with("SIG-")
            || [".SF", ".RSA", ".DSA", ".EC"]
                .iter()
                .any(|ext| tail.ends_with(ext)))
}

fn read_document(instance_path: &str) -> Result<Value, String> {
    let content = std::fs::read_to_string(Path::new(instance_path).join("instance.cub"))
        .map_err(|error| format!("No se pudo leer instance.cub: {error}"))?;
    let value: Value = serde_json::from_str(&content)
        .map_err(|error| format!("instance.cub inválido: {error}"))?;
    if !value.is_object() {
        return Err("instance.cub inválido".to_string());
    }
    Ok(value)
}

fn config_from_document(value: &Value) -> Result<MinecraftJarConfig, String> {
    match value.get("minecraft_jar") {
        None | Some(Value::Null) => Ok(MinecraftJarConfig::default()),
        Some(raw) => serde_json::from_value(raw.clone())
            .map_err(|error| format!("Configuración de minecraft.jar inválida: {error}")),
    }
}

fn write_document(instance_path: &str, value: &Value) -> Result<(), String> {
    let dir = Path::new(instance_path);
    let target = dir.join("instance.cub");
    let bytes = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|error| error.to_string())?;
    temp.write_all(&bytes).map_err(|error| error.to_string())?;
    temp.flush().map_err(|error| error.to_string())?;
    temp.persist(&target).map_err(|error| error.to_string())?;
    Ok(())
}

pub fn load_minecraft_jar(instance_path: &str) -> Result<MinecraftJarConfig, String> {
    let value = read_document(instance_path)?;
    config_from_document(&value)
}

pub fn apply_minecraft_jar_action(
    instance_path: &str,
    action: JarAction,
) -> Result<MinecraftJarConfig, String> {
    let mut value = read_document(instance_path)?;
    let old = config_from_document(&value)?;
    let mut config = old.clone();
    let dir = Path::new(instance_path);
    apply_action(dir, &mut config, action)?;
    config.validate()?;

    value
        .as_object_mut()
        .ok_or("instance.cub inválido")?
        .insert(
            "minecraft_jar".to_string(),
            serde_json::to_value(&config).map_err(|error| error.to_string())?,
        );
    if let Err(error) = write_document(instance_path, &value) {
        cleanup_removed(dir, &config, &old);
        return Err(error);
    }
    cleanup_removed(dir, &old, &config);
    Ok(config)
}

fn cleanup_removed(dir: &Path, old: &MinecraftJarConfig, new: &MinecraftJarConfig) {
    for file in old.files() {
        if !new.files().any(|candidate| candidate.file == file.file) {
            let _ = std::fs::remove_file(dir.join(INPUT_DIR).join(&file.file));
        }
    }
}

fn apply_action(
    dir: &Path,
    config: &mut MinecraftJarConfig,
    action: JarAction,
) -> Result<(), String> {
    config.validate()?;
    match action {
        JarAction::Add { paths } => {
            let mut added = Vec::new();
            for path in paths {
                match import_file(dir, &path, false) {
                    Ok(archive) => added.push(JarMod {
                        archive,
                        enabled: true,
                    }),
                    Err(error) => {
                        for item in added {
                            let _ =
                                std::fs::remove_file(dir.join(INPUT_DIR).join(item.archive.file));
                        }
                        return Err(error);
                    }
                }
            }
            config.mods.extend(added);
        }
        JarAction::Replace { path } => config.replacement = Some(import_file(dir, &path, true)?),
        JarAction::Restore => config.replacement = None,
        JarAction::Remove { file } => {
            let index = mod_index(config, &file)?;
            config.mods.remove(index);
        }
        JarAction::Toggle { file, enabled } => {
            let index = mod_index(config, &file)?;
            config.mods[index].enabled = enabled;
        }
        JarAction::Move { file, offset } => {
            let index = mod_index(config, &file)?;
            if !matches!(offset, -1 | 1) {
                return Err("Movimiento inválido".into());
            }
            let target = index as i64 + i64::from(offset);
            if target < 0 || target >= config.mods.len() as i64 {
                return Err("Posición fuera de la lista".into());
            }
            config.mods.swap(index, target as usize);
        }
    }
    Ok(())
}

fn mod_index(config: &MinecraftJarConfig, file: &str) -> Result<usize, String> {
    config
        .mods
        .iter()
        .position(|module| module.archive.file == file)
        .ok_or_else(|| "Mod de JAR no encontrado".to_string())
}

/// Later enabled mods win. Rebuild on every launch so repairs or version
/// changes cannot leave a stale patched JAR. The shared source stays read-only.
pub fn prepare(
    instance_dir: &Path,
    original: &Path,
    config: &MinecraftJarConfig,
) -> Result<Option<PathBuf>, String> {
    config.validate()?;
    if !config.is_active() {
        return Ok(None);
    }
    let dir = instance_dir.join(INPUT_DIR);
    let base = config
        .replacement
        .as_ref()
        .map(|file| dir.join(&file.file))
        .unwrap_or_else(|| original.to_owned());
    if !config.mods.iter().any(|module| module.enabled) {
        validate_archive(&base, true)?;
        return Ok(Some(base));
    }
    let sources: Vec<PathBuf> = std::iter::once(base)
        .chain(
            config
                .mods
                .iter()
                .filter(|module| module.enabled)
                .map(|module| dir.join(&module.archive.file)),
        )
        .collect();
    let mut archives = sources
        .iter()
        .map(|path| open_archive(path))
        .collect::<Result<Vec<_>, _>>()?;
    let mut entries = BTreeMap::new();
    for (source, archive) in archives.iter_mut().enumerate() {
        for index in 0..archive.len() {
            let entry = archive.by_index(index).map_err(|error| error.to_string())?;
            let name = entry_name(&entry)?;
            if !entry.is_dir() && !is_signature(&name) {
                entries.insert(name, (source, index));
            }
        }
    }
    let output_dir = instance_dir.join("cubic-jar-cache");
    std::fs::create_dir_all(&output_dir).map_err(|error| error.to_string())?;
    let mut temp =
        tempfile::NamedTempFile::new_in(&output_dir).map_err(|error| error.to_string())?;
    let mut writer = zip::ZipWriter::new(temp.as_file_mut());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut total = 0_u64;
    for (name, (source, index)) in entries {
        let mut entry = archives[source]
            .by_index(index)
            .map_err(|error| error.to_string())?;
        total = total
            .checked_add(entry.size())
            .ok_or("JAR demasiado grande")?;
        if total > MAX_ARCHIVE_SIZE {
            return Err("El JAR combinado supera 2 GiB".into());
        }
        writer
            .start_file(name, options)
            .map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut writer).map_err(|error| error.to_string())?;
    }
    writer.finish().map_err(|error| error.to_string())?;
    temp.flush().map_err(|error| error.to_string())?;
    let output = output_dir.join("minecraft.jar");
    temp.persist(&output).map_err(|error| error.to_string())?;
    Ok(Some(output))
}
