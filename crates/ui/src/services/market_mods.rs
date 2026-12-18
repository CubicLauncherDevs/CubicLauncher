use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::RenderImage;
use rkyv::Deserialize as _;
use serde::{Deserialize, Serialize};
use zip::ZipArchive;

use super::market_types::{ContentType, DownloadInfo, ModDto, ReplaceModRequest};

const USER_AGENT: &str = "CubicLauncher/27.0.1";
const MARKET_CACHE_FILE: &str = ".market_cache.cub";
const LEGACY_MARKET_CACHE_FILE: &str = ".market_cache.json";
const MAX_ICON_DIMENSION: u32 = 256;
const MAX_ICON_SOURCE_DIMENSION: u32 = 4096;
const MAX_ICON_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
const MAX_METADATA_ENTRY_BYTES: u64 = 2 * 1024 * 1024;
const MAX_CACHED_FILES: usize = 512;
const PROTECTED_MESSAGE: &str = "Este mod está protegido. Desbloquea el pack para modificarlo.";

#[derive(
    Clone,
    Debug,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[archive(check_bytes)]
struct CachedMetadata {
    name: String,
    version: Option<String>,
    description: Option<String>,
    authors: Option<Vec<String>>,
}

#[derive(Clone)]
struct ParsedFile {
    sha1: String,
    metadata: Option<CachedMetadata>,
    icon: Option<Arc<RenderImage>>,
}

#[derive(Clone)]
struct CachedParsed {
    mtime: SystemTime,
    size: u64,
    value: ParsedFile,
}

static FILE_CACHE: LazyLock<Mutex<HashMap<PathBuf, CachedParsed>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn default_true() -> bool {
    true
}

fn default_source() -> String {
    "local".to_string()
}

#[derive(
    Clone, Debug, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[archive(check_bytes)]
struct MarketCacheEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fingerprint: Option<u64>,
    #[serde(default)]
    sha1: String,
    #[serde(default = "default_source")]
    source: String,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    version_id: Option<String>,
    #[serde(default)]
    slug: Option<String>,
    #[serde(default = "default_true")]
    redistribution_allowed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    metadata: Option<CachedMetadata>,
}

impl Default for MarketCacheEntry {
    fn default() -> Self {
        Self {
            fingerprint: None,
            sha1: String::new(),
            source: default_source(),
            project_id: None,
            version_id: None,
            slug: None,
            redistribution_allowed: true,
            metadata: None,
        }
    }
}

fn file_fingerprint(filename: &str, mtime: SystemTime, size: u64) -> u64 {
    let nanos = mtime
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    filename.hash(&mut hasher);
    hasher.finish() ^ nanos ^ size
}

pub fn strip_disabled(filename: &str) -> &str {
    filename.strip_suffix(".disabled").unwrap_or(filename)
}

pub fn disabled_filename(filename: &str, enabled: bool) -> String {
    let base = strip_disabled(filename);
    if enabled {
        base.to_string()
    } else {
        format!("{base}.disabled")
    }
}

fn validate_filename(filename: &str) -> Result<(), String> {
    zellkern::path_security::validate_component(filename).map_err(|e| e.to_string())?;
    if filename.starts_with('.') || filename.to_ascii_lowercase().ends_with(".crep") {
        return Err(format!("Nombre de archivo inválido: {filename}"));
    }
    Ok(())
}

fn is_mod_file(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    let base = lower.strip_suffix(".disabled").unwrap_or(&lower);
    base.ends_with(".jar") || base.ends_with(".zip")
}

fn matches_content(filename: &str, content_type: ContentType) -> bool {
    let lower = filename.to_ascii_lowercase();
    match content_type {
        ContentType::Mods => is_mod_file(filename),
        ContentType::Resourcepacks => true,
        ContentType::Shaderpacks => lower.ends_with(".zip") || lower.ends_with(".zip.disabled"),
    }
}

fn read_limited<R: Read>(reader: &mut R, declared_size: u64, limit: u64) -> io::Result<Vec<u8>> {
    if declared_size > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "ZIP entry exceeds size limit",
        ));
    }
    let mut bytes = Vec::with_capacity(declared_size.min(limit) as usize);
    reader.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "ZIP entry exceeds size limit",
        ));
    }
    Ok(bytes)
}

fn read_archive_entry(archive: &mut ZipArchive<File>, path: &str, limit: u64) -> Option<Vec<u8>> {
    let mut file = archive.by_name(path).ok()?;
    let declared_size = file.size();
    read_limited(&mut file, declared_size, limit).ok()
}

fn read_archive_text(archive: &mut ZipArchive<File>, path: &str) -> Option<String> {
    let bytes = read_archive_entry(archive, path, MAX_METADATA_ENTRY_BYTES)?;
    String::from_utf8(bytes).ok()
}

fn read_zip_json(archive: &mut ZipArchive<File>, path: &str) -> Result<serde_json::Value, ()> {
    let content = read_archive_text(archive, path).ok_or(())?;
    serde_json::from_str(&content).map_err(|_| ())
}

fn read_zip_toml(archive: &mut ZipArchive<File>, path: &str) -> Result<toml::Value, ()> {
    let content = read_archive_text(archive, path).ok_or(())?;
    toml::from_str(&content).map_err(|_| ())
}

fn parse_fabric(archive: &mut ZipArchive<File>) -> Result<CachedMetadata, ()> {
    let json = read_zip_json(archive, "fabric.mod.json")?;
    let name = json["name"].as_str().ok_or(())?.to_string();
    let version = json["version"].as_str().map(str::to_owned);
    let description = json["description"].as_str().map(str::to_owned);
    let authors = json.get("authors").and_then(|value| {
        value
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        item.as_str()
                            .or_else(|| item["name"].as_str())
                            .map(str::to_owned)
                    })
                    .collect()
            })
            .or_else(|| value.as_str().map(|author| vec![author.to_string()]))
    });
    Ok(CachedMetadata {
        name,
        version,
        description,
        authors,
    })
}

fn parse_quilt(archive: &mut ZipArchive<File>) -> Result<CachedMetadata, ()> {
    let json = read_zip_json(archive, "quilt.mod.json")?;
    let metadata = json
        .get("quilt_loader")
        .and_then(|loader| loader.get("metadata"))
        .unwrap_or(&json);
    let name = metadata["name"].as_str().ok_or(())?.to_string();
    let version = json
        .get("quilt_loader")
        .and_then(|loader| loader["version"].as_str())
        .map(str::to_owned);
    let description = metadata["description"].as_str().map(str::to_owned);
    let authors = metadata
        .get("contributors")
        .and_then(|value| value.as_object())
        .map(|map| map.keys().cloned().collect());
    Ok(CachedMetadata {
        name,
        version,
        description,
        authors,
    })
}

fn parse_forge(archive: &mut ZipArchive<File>, path: &str) -> Result<CachedMetadata, ()> {
    let toml_value = read_zip_toml(archive, path)?;
    let first_mod = toml_value
        .get("mods")
        .and_then(|value| value.as_array())
        .and_then(|items| items.first())
        .ok_or(())?;
    let name = first_mod
        .get("displayName")
        .and_then(|value| value.as_str())
        .or_else(|| first_mod.get("modId").and_then(|value| value.as_str()))
        .ok_or(())?
        .to_string();
    let version = first_mod
        .get("version")
        .and_then(|value| value.as_str())
        .map(str::to_owned);
    let description = first_mod
        .get("description")
        .and_then(|value| value.as_str())
        .map(str::to_owned);
    let authors = first_mod
        .get("authors")
        .and_then(|value| value.as_str())
        .map(|value| vec![value.to_string()]);
    Ok(CachedMetadata {
        name,
        version,
        description,
        authors,
    })
}

fn parse_mcmod(archive: &mut ZipArchive<File>) -> Result<CachedMetadata, ()> {
    let json = read_zip_json(archive, "mcmod.info")?;
    let mod_data = json
        .as_array()
        .and_then(|items| items.first())
        .or_else(|| {
            json.get("modList")
                .and_then(|list| list.as_array())
                .and_then(|items| items.first())
        })
        .unwrap_or(&json);
    let name = mod_data["name"].as_str().ok_or(())?.to_string();
    let version = mod_data["version"].as_str().map(str::to_owned);
    let description = mod_data["description"].as_str().map(str::to_owned);
    let authors = mod_data["authorList"].as_array().map(|items| {
        items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect()
    });
    Ok(CachedMetadata {
        name,
        version,
        description,
        authors,
    })
}

fn parse_pack_mcmeta(archive: &mut ZipArchive<File>, filename: &str) -> Option<CachedMetadata> {
    let content = read_archive_text(archive, "pack.mcmeta")?;
    let json: serde_json::Value = serde_json::from_str(&content).ok()?;
    let description = json["pack"]["description"]
        .as_str()
        .or_else(|| json["pack"]["description"]["text"].as_str())
        .map(str::to_owned);
    let name = Path::new(strip_disabled(filename))
        .file_stem()?
        .to_string_lossy()
        .into_owned();
    Some(CachedMetadata {
        name,
        version: None,
        description,
        authors: None,
    })
}

fn parse_metadata(
    archive: &mut ZipArchive<File>,
    content_type: ContentType,
    filename: &str,
) -> Option<CachedMetadata> {
    if !content_type.is_mods() {
        return parse_pack_mcmeta(archive, filename);
    }
    let mut result = parse_fabric(archive).ok();
    if result.is_none() {
        result = parse_quilt(archive).ok();
    }
    if result.is_none() {
        result = parse_forge(archive, "META-INF/mods.toml").ok();
    }
    if result.is_none() {
        result = parse_forge(archive, "META-INF/neoforge.mods.toml").ok();
    }
    if result.is_none() {
        result = parse_mcmod(archive).ok();
    }
    result
}

fn icon_from_json(
    archive: &mut ZipArchive<File>,
    json_path: &str,
    icon_key: &str,
) -> Option<String> {
    let content = read_archive_text(archive, json_path)?;
    let value: serde_json::Value = serde_json::from_str(&content).ok()?;
    value.get(icon_key)?.as_str().map(str::to_owned)
}

fn icon_from_quilt_json(archive: &mut ZipArchive<File>) -> Option<String> {
    let content = read_archive_text(archive, "quilt.mod.json")?;
    let value: serde_json::Value = serde_json::from_str(&content).ok()?;
    value
        .get("quilt_loader")?
        .get("metadata")?
        .get("icon")?
        .as_str()
        .map(str::to_owned)
}

fn icon_from_forge_toml(archive: &mut ZipArchive<File>) -> Option<String> {
    let content = read_archive_text(archive, "META-INF/mods.toml")?;
    let toml_value: toml::Value = toml::from_str(&content).ok()?;
    toml_value
        .get("mods")?
        .as_array()?
        .first()?
        .get("logoFile")?
        .as_str()
        .map(str::to_owned)
}

fn icon_from_mcmod_info(archive: &mut ZipArchive<File>) -> Option<String> {
    let content = read_archive_text(archive, "mcmod.info")?;
    let value: serde_json::Value = serde_json::from_str(&content).ok()?;
    let first = value
        .as_array()
        .and_then(|items| items.first())
        .or_else(|| {
            value
                .get("modList")
                .and_then(|list| list.as_array())
                .and_then(|items| items.first())
        })
        .unwrap_or(&value);
    first.get("logoFile")?.as_str().map(str::to_owned)
}

fn extract_icon_bytes(archive: &mut ZipArchive<File>) -> Option<Vec<u8>> {
    for icon_path in [
        "pack.png",
        "fabric.mod.json",
        "quilt.mod.json",
        "META-INF/mods.toml",
        "mcmod.info",
    ] {
        let icon_name = match icon_path {
            "pack.png" => Some("pack.png".to_string()),
            "fabric.mod.json" => icon_from_json(archive, "fabric.mod.json", "icon"),
            "quilt.mod.json" => icon_from_quilt_json(archive),
            "META-INF/mods.toml" => icon_from_forge_toml(archive),
            "mcmod.info" => icon_from_mcmod_info(archive),
            _ => None,
        };
        if let Some(name) = icon_name {
            let clean = name.trim_start_matches('/');
            if let Some(bytes) = read_archive_entry(archive, clean, MAX_ICON_ENTRY_BYTES)
                && !bytes.is_empty()
            {
                return Some(bytes);
            }
        }
    }
    None
}

fn decode_icon(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let mut decoded = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = decoded.dimensions();
    if width == 0
        || height == 0
        || width > MAX_ICON_SOURCE_DIMENSION
        || height > MAX_ICON_SOURCE_DIMENSION
    {
        return None;
    }
    if width > MAX_ICON_DIMENSION || height > MAX_ICON_DIMENSION {
        let max = MAX_ICON_DIMENSION as f32;
        let scale = max / width.max(height) as f32;
        let target_width = ((width as f32 * scale).round() as u32).max(1);
        let target_height = ((height as f32 * scale).round() as u32).max(1);
        decoded = image::imageops::resize(
            &decoded,
            target_width,
            target_height,
            image::imageops::FilterType::Lanczos3,
        );
    }
    // GPUI expects BGRA pixel bytes.
    for pixel in decoded.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(decoded)])))
}

fn parse_file(path: &Path, content_type: ContentType, filename: &str) -> ParsedFile {
    let sha1 = super::modpack::compute_file_sha1(path).unwrap_or_else(|error| {
        tracing::warn!("No se pudo calcular SHA1 de {}: {error}", path.display());
        String::new()
    });
    let lower = filename.to_ascii_lowercase();
    if content_type == ContentType::Shaderpacks && lower.ends_with(".txt") {
        return ParsedFile {
            sha1,
            metadata: None,
            icon: None,
        };
    }
    let Ok(file) = File::open(path) else {
        return ParsedFile {
            sha1,
            metadata: None,
            icon: None,
        };
    };
    let Ok(mut archive) = ZipArchive::new(file) else {
        return ParsedFile {
            sha1,
            metadata: None,
            icon: None,
        };
    };
    let metadata = parse_metadata(&mut archive, content_type, filename);
    let icon = extract_icon_bytes(&mut archive).and_then(|bytes| decode_icon(&bytes));
    ParsedFile {
        sha1,
        metadata,
        icon,
    }
}

fn parse_metadata_only(
    path: &Path,
    content_type: ContentType,
    filename: &str,
) -> Option<CachedMetadata> {
    let file = File::open(path).ok()?;
    let mut archive = ZipArchive::new(file).ok()?;
    parse_metadata(&mut archive, content_type, filename)
}

fn memory_cache_get(path: &Path, mtime: SystemTime, size: u64) -> Option<ParsedFile> {
    let cache = FILE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache
        .get(path)
        .filter(|entry| entry.mtime == mtime && entry.size == size)
        .map(|entry| entry.value.clone())
}

fn memory_cache_insert(path: &Path, mtime: SystemTime, size: u64, value: ParsedFile) {
    let mut cache = FILE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= MAX_CACHED_FILES
        && let Some(key) = cache.keys().next().cloned()
    {
        cache.remove(&key);
    }
    cache.insert(path.to_path_buf(), CachedParsed { mtime, size, value });
}

fn cached_parse(
    path: &Path,
    content_type: ContentType,
    filename: &str,
    mtime: SystemTime,
    size: u64,
) -> ParsedFile {
    if let Some(value) = memory_cache_get(path, mtime, size) {
        return value;
    }
    let value = parse_file(path, content_type, filename);
    memory_cache_insert(path, mtime, size, value.clone());
    value
}

fn parse_icon_only(
    path: &Path,
    content_type: ContentType,
    filename: &str,
) -> Option<Arc<RenderImage>> {
    let lower = filename.to_ascii_lowercase();
    if content_type == ContentType::Shaderpacks && lower.ends_with(".txt") {
        return None;
    }
    let file = File::open(path).ok()?;
    let mut archive = ZipArchive::new(file).ok()?;
    extract_icon_bytes(&mut archive).and_then(|bytes| decode_icon(&bytes))
}

fn invalidate_cache(path: &Path) {
    FILE_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(path);
}

fn read_market_cache(dir: &Path) -> BTreeMap<String, MarketCacheEntry> {
    let path = dir.join(MARKET_CACHE_FILE);
    if let Ok(bytes) = fs::read(&path) {
        match rkyv::check_archived_root::<BTreeMap<String, MarketCacheEntry>>(&bytes) {
            Ok(archived) => match archived.deserialize(&mut rkyv::Infallible) {
                Ok(cache) => return cache,
                Err(_) => tracing::warn!("Caché de mods inválida: {}", path.display()),
            },
            Err(error) => tracing::warn!("No se pudo leer {}: {error}", path.display()),
        }
    }
    let legacy_path = dir.join(LEGACY_MARKET_CACHE_FILE);
    let Ok(bytes) = fs::read(&legacy_path) else {
        return BTreeMap::new();
    };
    let cache = serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        tracing::warn!("No se pudo leer {}: {error}", legacy_path.display());
        BTreeMap::new()
    });
    if !cache.is_empty() && save_market_cache(dir, &cache).is_ok() {
        let _ = fs::remove_file(&legacy_path);
    }
    cache
}

fn save_market_cache(dir: &Path, cache: &BTreeMap<String, MarketCacheEntry>) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let bytes = rkyv::to_bytes::<_, 256>(cache).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    temp.write_all(&bytes).map_err(|e| e.to_string())?;
    temp.flush().map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(dir.join(MARKET_CACHE_FILE))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn upsert_market_entry(
    dir: &Path,
    filename: String,
    entry: MarketCacheEntry,
) -> Result<(), String> {
    let mut cache = read_market_cache(dir);
    cache.insert(filename, entry);
    save_market_cache(dir, &cache)
}

fn owned_pack_file<'a>(
    pack: &'a super::modpack::PackState,
    relative: &str,
) -> Option<&'a super::modpack::PackFile> {
    let canonical = strip_disabled(relative);
    pack.files
        .iter()
        .find(|(path, _)| strip_disabled(path).eq_ignore_ascii_case(canonical))
        .map(|(_, file)| file)
}

fn ensure_mutable(root: &Path, relative_paths: &[String]) -> Result<(), String> {
    for relative in relative_paths {
        super::modpack::checked_path(root, relative)?;
    }
    let Some(pack) = super::modpack::load(root)? else {
        return Ok(());
    };
    if pack.locked
        && (pack.needs_inventory
            || relative_paths
                .iter()
                .any(|relative| owned_pack_file(&pack, relative).is_some()))
    {
        return Err(PROTECTED_MESSAGE.to_string());
    }
    Ok(())
}

fn scan_local(root: &Path, content_type: ContentType) -> Result<Vec<ModDto>, String> {
    let dir = root.join(content_type.sub_dir());
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let mut market_cache = read_market_cache(&dir);
    let mut cache_dirty = false;
    let pack = super::modpack::load(root)?;
    let mut items = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let Some(filename) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if filename.starts_with('.')
            || filename.to_ascii_lowercase().ends_with(".crep")
            || !matches_content(&filename, content_type)
        {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        let size = metadata.len();
        let fingerprint = file_fingerprint(&filename, modified, size);
        let persistent = market_cache
            .get(&filename)
            .filter(|entry| entry.fingerprint == Some(fingerprint) && !entry.sha1.is_empty())
            .cloned();
        let parsed = if let Some(value) = memory_cache_get(&path, modified, size) {
            value
        } else {
            let value = if let Some(entry) = persistent {
                ParsedFile {
                    sha1: entry.sha1.clone(),
                    metadata: entry.metadata.clone(),
                    icon: parse_icon_only(&path, content_type, &filename),
                }
            } else {
                parse_file(&path, content_type, &filename)
            };
            memory_cache_insert(&path, modified, size, value.clone());
            value
        };
        let (source, project_id, version_id, slug, redistribution_allowed, meta_fallback) = {
            let entry = market_cache.entry(filename.clone()).or_default();
            if entry.fingerprint != Some(fingerprint) {
                entry.fingerprint = Some(fingerprint);
                cache_dirty = true;
            }
            let sha1_changed = !entry.sha1.is_empty()
                && !parsed.sha1.is_empty()
                && !entry.sha1.eq_ignore_ascii_case(&parsed.sha1);
            if sha1_changed || (entry.sha1.is_empty() && !parsed.sha1.is_empty()) {
                entry.sha1 = parsed.sha1.clone();
                if sha1_changed {
                    entry.source = "local".to_string();
                    entry.project_id = None;
                    entry.version_id = None;
                    entry.slug = None;
                    entry.redistribution_allowed = true;
                }
                cache_dirty = true;
            }
            if parsed.metadata.is_some() && entry.metadata != parsed.metadata {
                entry.metadata = parsed.metadata.clone();
                cache_dirty = true;
            }
            let matched = !entry.sha1.is_empty()
                && !parsed.sha1.is_empty()
                && entry.sha1.eq_ignore_ascii_case(&parsed.sha1);
            if matched {
                (
                    if entry.source.is_empty() {
                        "local".to_string()
                    } else {
                        entry.source.clone()
                    },
                    entry.project_id.clone(),
                    entry.version_id.clone(),
                    entry.slug.clone(),
                    entry.redistribution_allowed,
                    entry.metadata.clone(),
                )
            } else {
                ("local".to_string(), None, None, None, true, None)
            }
        };
        let meta = parsed.metadata.clone().or(meta_fallback);
        let mut item = ModDto {
            name: meta
                .as_ref()
                .map(|meta| meta.name.clone())
                .unwrap_or_else(|| strip_disabled(&filename).to_string()),
            filename: filename.clone(),
            version: meta.as_ref().and_then(|meta| meta.version.clone()),
            description: meta.as_ref().and_then(|meta| meta.description.clone()),
            authors: meta.and_then(|meta| meta.authors),
            icon_image: parsed.icon.clone(),
            icon_revision: Some(fingerprint.to_string()),
            enabled: !filename.ends_with(".disabled"),
            sha1: parsed.sha1.clone(),
            file_size: size,
            source,
            project_id,
            version_id,
            slug,
            redistribution_allowed,
            pack_name: None,
            pack_locked: false,
            pack_modified: false,
        };
        if let Some(pack) = &pack {
            let relative = format!("{}/{}", content_type.sub_dir(), filename);
            if let Some(file) = owned_pack_file(pack, &relative) {
                item.pack_name = Some(pack.name.clone());
                item.pack_locked = pack.locked;
                item.pack_modified = !file.sha1.eq_ignore_ascii_case(&item.sha1)
                    || item.filename.ends_with(".disabled");
            } else if pack.needs_inventory {
                item.pack_locked = pack.locked;
            }
        }
        items.push(item);
    }
    if cache_dirty && let Err(error) = save_market_cache(&dir, &market_cache) {
        tracing::warn!("No se pudo guardar la caché de mods locales: {error}");
    }
    items.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.filename.cmp(&right.filename))
    });
    Ok(items)
}

pub async fn list_local(
    instance_path: &str,
    content_type: ContentType,
) -> Result<Vec<ModDto>, String> {
    let root = PathBuf::from(instance_path);
    tokio::task::spawn_blocking(move || scan_local(&root, content_type))
        .await
        .map_err(|e| e.to_string())?
}

fn collect_local_mods(root: &Path) -> Result<Vec<(String, String)>, String> {
    let dir = root.join("mods");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let market_cache = read_market_cache(&dir);
    let mut pending = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let filename = entry.file_name().to_string_lossy().into_owned();
        if filename.starts_with('.')
            || filename.to_ascii_lowercase().ends_with(".crep")
            || !is_mod_file(&filename)
        {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Ok(mtime) = metadata.modified() else {
            continue;
        };
        let size = metadata.len();
        let parsed = cached_parse(&path, ContentType::Mods, &filename, mtime, size);
        if parsed.sha1.is_empty() {
            continue;
        }
        let is_local = market_cache.get(&filename).is_none_or(|entry| {
            entry.sha1.is_empty()
                || !entry.sha1.eq_ignore_ascii_case(&parsed.sha1)
                || entry.source.is_empty()
                || entry.source == "local"
        });
        if is_local {
            pending.push((filename, parsed.sha1));
        }
    }
    Ok(pending)
}

pub async fn enrich_sources(instance_path: &str, content_type: ContentType) -> Result<(), String> {
    if !content_type.is_mods() {
        return Ok(());
    }
    let root = PathBuf::from(instance_path);
    let scan_root = root.clone();
    let pending = tokio::task::spawn_blocking(move || collect_local_mods(&scan_root))
        .await
        .map_err(|e| e.to_string())??;
    if pending.is_empty() {
        return Ok(());
    }
    let hashes: Vec<String> = pending.iter().map(|(_, sha1)| sha1.clone()).collect();
    let mut resolved = HashMap::new();
    for batch in hashes.chunks(100) {
        match super::market_api::get_modrinth_versions_by_hashes(batch).await {
            Ok(entries) => resolved.extend(entries),
            Err(error) => {
                tracing::warn!("No se pudo consultar Modrinth por hashes: {error}");
                return Ok(());
            }
        }
    }
    if resolved.is_empty() {
        return Ok(());
    }
    let result = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let dir = root.join("mods");
        let mut cache = read_market_cache(&dir);
        let mut changed = false;
        for (filename, sha1) in pending {
            let resolved_entry = resolved.get(&sha1).or_else(|| {
                resolved
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(&sha1))
                    .map(|(_, value)| value)
            });
            let Some(info) = resolved_entry else {
                continue;
            };
            let entry = cache.entry(filename).or_default();
            entry.sha1 = sha1;
            entry.source = "modrinth".to_string();
            entry.project_id = Some(info.project_id.clone());
            entry.version_id = Some(info.id.clone());
            changed = true;
        }
        if changed {
            save_market_cache(&dir, &cache)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;
    result
}

pub async fn toggle_mod(instance_path: &str, filename: &str, enable: bool) -> Result<(), String> {
    let root = PathBuf::from(instance_path);
    let filename = filename.to_string();
    let result = tokio::task::spawn_blocking(move || -> Result<(), String> {
        validate_filename(&filename)?;
        let dir = root.join("mods");
        let target = disabled_filename(&filename, enable);
        let current_relative = format!("mods/{filename}");
        let target_relative = format!("mods/{target}");
        let path = super::modpack::checked_path(&root, &current_relative)?;
        ensure_mutable(&root, &[current_relative, target_relative.clone()])?;
        if !path.is_file() {
            return Err("Mod no encontrado".to_string());
        }
        if target == filename {
            return Ok(());
        }
        let target_path = super::modpack::checked_path(&root, &target_relative)?;
        if target_path.exists() {
            return Err(format!("Ya existe otro archivo llamado {target}"));
        }
        fs::rename(&path, &target_path).map_err(|e| e.to_string())?;
        invalidate_cache(&path);
        invalidate_cache(&target_path);
        let mut cache = read_market_cache(&dir);
        if let Some(entry) = cache.remove(&filename) {
            cache.insert(target, entry);
            save_market_cache(&dir, &cache)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;
    result
}

pub async fn delete_file(
    instance_path: &str,
    content_type: ContentType,
    filename: &str,
) -> Result<(), String> {
    let root = PathBuf::from(instance_path);
    let filename = filename.to_string();
    let result = tokio::task::spawn_blocking(move || -> Result<(), String> {
        validate_filename(&filename)?;
        let relative = format!("{}/{}", content_type.sub_dir(), filename);
        let path = super::modpack::checked_path(&root, &relative)?;
        ensure_mutable(&root, &[relative])?;
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        invalidate_cache(&path);
        let dir = root.join(content_type.sub_dir());
        let mut cache = read_market_cache(&dir);
        if cache.remove(&filename).is_some() {
            save_market_cache(&dir, &cache)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;
    result
}

pub async fn add_file(
    instance_path: &str,
    content_type: ContentType,
    source_path: &str,
) -> Result<(), String> {
    let root = PathBuf::from(instance_path);
    let source_path = PathBuf::from(source_path);
    let result = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let filename = source_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| "Ruta de origen inválida".to_string())?
            .to_string();
        validate_filename(&filename)?;
        if !source_path.is_file() {
            return Err("El archivo de origen no existe".to_string());
        }
        let dir = root.join(content_type.sub_dir());
        let relative = format!("{}/{}", content_type.sub_dir(), filename);
        let destination = super::modpack::checked_path(&root, &relative)?;
        ensure_mutable(&root, &[relative])?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut input = File::open(&source_path).map_err(|e| e.to_string())?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    format!("Ya existe un archivo llamado {filename}")
                } else {
                    error.to_string()
                }
            })?;
        if let Err(error) = io::copy(&mut input, &mut output).and_then(|_| output.flush()) {
            drop(output);
            let _ = fs::remove_file(&destination);
            return Err(error.to_string());
        }
        invalidate_cache(&destination);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;
    result
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())
}

async fn download_to_temp(
    client: &reqwest::Client,
    url: &str,
    dir: &Path,
) -> Result<tempfile::NamedTempFile, String> {
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let temp = tempfile::Builder::new()
        .prefix(".cubic-download-")
        .tempfile_in(dir)
        .map_err(|e| e.to_string())?;
    let file = temp.as_file().try_clone().map_err(|e| e.to_string())?;
    let mut writer = tokio::fs::File::from_std(file);
    use tokio::io::AsyncWriteExt;
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        writer.write_all(&chunk).await.map_err(|e| e.to_string())?;
    }
    writer.flush().await.map_err(|e| e.to_string())?;
    writer.sync_all().await.map_err(|e| e.to_string())?;
    drop(writer);
    Ok(temp)
}

fn download_source(file: &DownloadInfo) -> String {
    if file.project_id.is_none() {
        return "local".to_string();
    }
    match file.source {
        Some(super::market_types::MarketSource::CurseForge) => "curseforge".to_string(),
        _ => "modrinth".to_string(),
    }
}

pub async fn download_files(
    instance_path: &str,
    content_type: ContentType,
    files: &[DownloadInfo],
) -> Result<(), String> {
    let root = PathBuf::from(instance_path);
    let mut paths = Vec::with_capacity(files.len());
    for file in files {
        validate_filename(&file.filename)?;
        paths.push(format!("{}/{}", content_type.sub_dir(), file.filename));
    }
    let check_root = root.clone();
    let check_paths = paths.clone();
    tokio::task::spawn_blocking(move || ensure_mutable(&check_root, &check_paths))
        .await
        .map_err(|e| e.to_string())??;
    let dir = root.join(content_type.sub_dir());
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| e.to_string())?;
    let client = http_client()?;
    for file in files {
        let temp = download_to_temp(&client, &file.url, &dir).await?;
        let temp_path = temp.path().to_path_buf();
        let actual_sha1 =
            tokio::task::spawn_blocking(move || super::modpack::compute_file_sha1(&temp_path))
                .await
                .map_err(|e| e.to_string())??;
        if let Some(expected) = file.sha1.as_deref().filter(|value| !value.is_empty())
            && !expected.eq_ignore_ascii_case(&actual_sha1)
        {
            return Err(format!(
                "El archivo descargado {} no coincide con su hash",
                file.filename
            ));
        }
        let destination = dir.join(&file.filename);
        invalidate_cache(&destination);
        temp.persist(&destination).map_err(|e| e.to_string())?;
        let entry = MarketCacheEntry {
            fingerprint: None,
            sha1: actual_sha1,
            source: download_source(file),
            project_id: file.project_id.clone(),
            version_id: file.version_id.clone(),
            slug: None,
            redistribution_allowed: true,
            metadata: None,
        };
        let cache_dir = dir.clone();
        let filename = file.filename.clone();
        let destination_for_meta = destination.clone();
        tokio::task::spawn_blocking(move || {
            let mut entry = entry;
            entry.metadata = parse_metadata_only(&destination_for_meta, content_type, &filename);
            upsert_market_entry(&cache_dir, filename, entry)
        })
        .await
        .map_err(|e| e.to_string())??;
    }
    Ok(())
}

pub async fn replace_mod(
    instance_path: &str,
    request: &ReplaceModRequest,
) -> Result<String, String> {
    validate_filename(&request.filename)?;
    if request.expected_sha1.len() != 40 {
        return Err("Esperá a que se identifique el archivo instalado y actualizá la lista".into());
    }
    let root = PathBuf::from(instance_path);
    let request = request.clone();
    let original_filename = request.filename.clone();
    let check_root = root.clone();
    let check_request = request.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let relative = format!("mods/{}", check_request.filename);
        let path = super::modpack::checked_path(&check_root, &relative)?;
        if !path.is_file() {
            return Err("El mod original ya no existe".to_string());
        }
        let actual = super::modpack::compute_file_sha1(&path)?;
        if !actual.eq_ignore_ascii_case(&check_request.expected_sha1) {
            return Err(
                "El mod cambió desde que abriste sus versiones. Actualizá la lista e intentá de nuevo."
                    .into(),
            );
        }
        ensure_mutable(&check_root, &[relative])
    })
    .await
    .map_err(|e| e.to_string())??;
    let resolved = super::market_api::resolve_version_file(
        &request.source,
        &request.project_id,
        &request.version_id,
        ContentType::Mods,
        "",
        "",
    )
    .await?;
    validate_filename(&resolved.filename)?;
    if !resolved.filename.to_ascii_lowercase().ends_with(".jar")
        || resolved.sha1.len() != 40
        || !resolved.sha1.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("El proveedor no devolvió un mod JAR verificable".into());
    }
    if request.expected_sha1.eq_ignore_ascii_case(&resolved.sha1) {
        return Ok(original_filename);
    }
    let original_enabled = !original_filename.ends_with(".disabled");
    let final_name = disabled_filename(&resolved.filename, original_enabled);
    let dir = root.join("mods");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| e.to_string())?;
    let client = http_client()?;
    let temp = download_to_temp(&client, &resolved.url, &dir).await?;
    let temp_path = temp.path().to_path_buf();
    let actual_sha1 =
        tokio::task::spawn_blocking(move || super::modpack::compute_file_sha1(&temp_path))
            .await
            .map_err(|e| e.to_string())??;
    if !actual_sha1.eq_ignore_ascii_case(&resolved.sha1) {
        return Err(format!(
            "La descarga de {} no coincide con su manifiesto",
            resolved.filename
        ));
    }
    let commit_root = root;
    let commit_request = request;
    let commit_name = final_name;
    let commit_original = original_filename;
    let commit_sha1 = actual_sha1;
    let result = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let dir = commit_root.join("mods");
        if commit_name != commit_original {
            for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case(&commit_name) && name != commit_original {
                    return Err(format!("Ya existe otro archivo llamado {commit_name}"));
                }
            }
            let target_relative = format!("mods/{commit_name}");
            let target = super::modpack::checked_path(&commit_root, &target_relative)?;
            if target.exists() {
                return Err(format!("Ya existe otro archivo llamado {commit_name}"));
            }
        }
        let original_relative = format!("mods/{commit_original}");
        let original_path = super::modpack::checked_path(&commit_root, &original_relative)?;
        let target_relative = format!("mods/{commit_name}");
        let target_path = super::modpack::checked_path(&commit_root, &target_relative)?;
        let backup = dir.join(format!(".mod-replace-{}.bak", uuid::Uuid::new_v4()));
        fs::rename(&original_path, &backup).map_err(|e| e.to_string())?;
        if let Err(error) = temp.persist(&target_path) {
            let _ = fs::rename(&backup, &original_path);
            return Err(error.to_string());
        }
        if let Err(error) = fs::remove_file(&backup) {
            tracing::warn!("No se pudo borrar el respaldo temporal del mod: {error}");
        }
        invalidate_cache(&original_path);
        invalidate_cache(&target_path);
        let mut cache = read_market_cache(&dir);
        if commit_name != commit_original {
            cache.remove(&commit_original);
        }
        let entry = MarketCacheEntry {
            fingerprint: None,
            sha1: commit_sha1,
            source: commit_request.source.clone(),
            project_id: Some(commit_request.project_id.clone()),
            version_id: Some(commit_request.version_id.clone()),
            slug: None,
            redistribution_allowed: true,
            metadata: parse_metadata_only(&target_path, ContentType::Mods, &commit_name),
        };
        cache.insert(commit_name.clone(), entry);
        if let Err(error) = save_market_cache(&dir, &cache) {
            tracing::warn!("Mod reemplazado; no se pudo actualizar el caché de origen: {error}");
        }
        Ok(commit_name)
    })
    .await
    .map_err(|e| e.to_string())?;
    result
}

pub async fn modpack_summary(
    instance_path: &str,
) -> Result<Option<super::modpack::PackSummary>, String> {
    let root = PathBuf::from(instance_path);
    let result = tokio::task::spawn_blocking(
        move || -> Result<Option<super::modpack::PackSummary>, String> {
            Ok(super::modpack::load(&root)?.map(|state| state.summary()))
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    result
}

pub fn mod_ids_for_jar(path: &std::path::Path) -> BTreeSet<String> {
    super::modpack_update::mod_ids(path)
}
