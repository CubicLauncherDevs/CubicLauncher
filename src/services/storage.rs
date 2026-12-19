use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};

use serde_json::Value;

use super::instances::cubic_home;
use super::tasks::write_setting_now;

static MIGRATION_RUNNING: AtomicBool = AtomicBool::new(false);
static MIGRATION_CANCEL: AtomicBool = AtomicBool::new(false);

const MAX_SCAN_DEPTH: usize = 40;

#[derive(Clone, Copy, Debug, Default)]
pub struct DirUsage {
    pub bytes: u64,
    pub files: u64,
    pub blocked: bool,
}

impl DirUsage {
    fn add(&mut self, other: DirUsage) {
        self.bytes += other.bytes;
        self.files += other.files;
        self.blocked |= other.blocked;
    }
}

#[derive(Clone, Debug)]
pub struct InstancesDirInfo {
    pub current_dir: String,
    pub custom_dir: String,
    pub default_dir: String,
    pub instance_count: usize,
}

#[derive(Clone, Debug)]
pub struct MoveProgress {
    pub instance_index: usize,
    pub instance_count: usize,
    pub instance_name: String,
    pub bytes_current: u64,
    pub bytes_total: u64,
    pub file: String,
    pub strategy: &'static str,
}

#[derive(Clone, Debug)]
pub struct MoveResult {
    pub moved: usize,
    pub failed: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct SharedDirInfo {
    pub current_dir: String,
    pub custom_dir: String,
    pub default_dir: String,
    pub total: DirUsage,
    pub breakdown: Vec<(String, DirUsage)>,
}

#[derive(Clone, Debug)]
pub struct CacheInfo {
    pub dir: String,
    pub total: DirUsage,
    pub breakdown: Vec<(String, DirUsage)>,
}

pub fn default_instances_dir() -> PathBuf {
    cubic_home().join("instances")
}

pub fn default_shared_dir() -> PathBuf {
    cubic_home().join("shared")
}

pub fn cache_dir() -> PathBuf {
    cubic_home().join("cache")
}

fn custom_dir_from_document(key: &str) -> String {
    let document = super::instances::load_settings_document();
    document
        .get(key)
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn normalize_setting_path(path: &Path, default: &Path) -> String {
    let normalized = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let default_normalized = default
        .canonicalize()
        .unwrap_or_else(|_| default.to_path_buf());
    if normalized == default_normalized {
        String::new()
    } else {
        normalized.to_string_lossy().to_string()
    }
}

fn persist_dir_setting(key: &str, path: &Path, default: &Path) -> Result<(), String> {
    write_setting_now(key, Value::String(normalize_setting_path(path, default)))
}

fn instance_dirs() -> Vec<(String, PathBuf)> {
    let mut entries: Vec<(String, PathBuf)> = super::instances::load_all_instances()
        .into_iter()
        .map(|instance| (instance.name, PathBuf::from(instance.path)))
        .collect();
    entries.sort_by(|left, right| left.1.cmp(&right.1));
    entries
}

pub fn instances_dir_info() -> InstancesDirInfo {
    let default_dir = default_instances_dir();
    let current = super::instances::instance_root();
    InstancesDirInfo {
        current_dir: current.to_string_lossy().to_string(),
        custom_dir: custom_dir_from_document("custom_instances_dir"),
        default_dir: default_dir.to_string_lossy().to_string(),
        instance_count: instance_dirs().len(),
    }
}

struct FileEntry {
    source: PathBuf,
    relative: PathBuf,
    len: u64,
}

fn collect_files(
    dir: &Path,
    root: &Path,
    entries: &mut Vec<FileEntry>,
    total: &mut u64,
    cancelled: &AtomicBool,
) -> Result<(), (String, std::io::Error)> {
    if cancelled.load(Ordering::Relaxed) {
        return Err((
            dir.to_string_lossy().to_string(),
            std::io::Error::other("Cancelado"),
        ));
    }
    for entry in std::fs::read_dir(dir).map_err(|e| (dir.to_string_lossy().to_string(), e))? {
        let entry = entry.map_err(|e| (dir.to_string_lossy().to_string(), e))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| (path.to_string_lossy().to_string(), e))?;
        if file_type.is_dir() {
            collect_files(&path, root, entries, total, cancelled)?;
        } else if file_type.is_file() {
            let meta = entry
                .metadata()
                .map_err(|e| (path.to_string_lossy().to_string(), e))?;
            *total += meta.len();
            entries.push(FileEntry {
                relative: path
                    .strip_prefix(root)
                    .expect("entry de read_dir siempre está bajo root")
                    .to_path_buf(),
                len: meta.len(),
                source: path,
            });
        }
    }
    Ok(())
}

fn transfer_file(source: &Path, dest: &Path) -> Result<&'static str, std::io::Error> {
    match std::fs::hard_link(source, dest) {
        Ok(()) => Ok("hardlink"),
        Err(link_err) => {
            tracing::warn!(
                "hard_link falló para {} ({}); se copiará",
                source.display(),
                link_err
            );
            std::fs::copy(source, dest)?;
            Ok("copy")
        }
    }
}

fn remove_tree(dir: &Path) {
    fn walk(dir: &Path) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)?.flatten() {
            let path = entry.path();
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                let _ = walk(&path);
            } else {
                let _ = std::fs::remove_file(&path);
            }
        }
        std::fs::remove_dir(dir)
    }
    if let Err(error) = walk(dir) {
        tracing::warn!(
            "No se pudo limpiar el árbol original {}: {}",
            dir.display(),
            error
        );
    }
}

struct ActiveWorker<'a> {
    active: &'a AtomicUsize,
    done: &'a Mutex<bool>,
    done_cv: &'a Condvar,
}

impl Drop for ActiveWorker<'_> {
    fn drop(&mut self) {
        if self.active.fetch_sub(1, Ordering::Relaxed) == 1 {
            *self.done.lock().unwrap_or_else(|e| e.into_inner()) = true;
            self.done_cv.notify_all();
        }
    }
}

fn move_tree(
    source_root: &Path,
    dest_root: &Path,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64, u64, String, &'static str),
) -> Result<Vec<String>, (String, std::io::Error)> {
    let mut entries = Vec::new();
    let mut total = 0u64;
    collect_files(
        source_root,
        source_root,
        &mut entries,
        &mut total,
        cancelled,
    )?;

    let mut dirs = HashSet::new();
    for entry in &entries {
        if let Some(parent) = entry
            .relative
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            dirs.insert(dest_root.join(parent));
        }
    }
    for dir in &dirs {
        std::fs::create_dir_all(dir).map_err(|e| (dir.to_string_lossy().to_string(), e))?;
    }

    let next = AtomicUsize::new(0);
    let done_index = AtomicUsize::new(usize::MAX);
    let copied = AtomicU64::new(0);
    let used_copy = AtomicBool::new(false);
    let active = AtomicUsize::new(0);
    let cancelled_at = Mutex::new(None::<String>);
    let failures: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let done = Mutex::new(false);
    let done_cv = Condvar::new();

    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, 8)
        .min(entries.len().max(1));

    progress(0, total, String::new(), "hardlink");

    std::thread::scope(|scope| {
        active.store(worker_count, Ordering::Relaxed);
        for _ in 0..worker_count {
            scope.spawn(|| {
                let _worker = ActiveWorker {
                    active: &active,
                    done: &done,
                    done_cv: &done_cv,
                };
                loop {
                    if cancelled.load(Ordering::Relaxed) {
                        if next.load(Ordering::Relaxed) < entries.len() {
                            let mut slot = cancelled_at.lock().unwrap_or_else(|e| e.into_inner());
                            if slot.is_none() {
                                *slot = entries
                                    .get(next.load(Ordering::Relaxed))
                                    .map(|e| e.source.to_string_lossy().to_string());
                            }
                        }
                        break;
                    }
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(entry) = entries.get(index) else {
                        break;
                    };
                    let dest = dest_root.join(&entry.relative);
                    match transfer_file(&entry.source, &dest) {
                        Ok(strategy) => {
                            if strategy == "copy" {
                                used_copy.store(true, Ordering::Relaxed);
                            }
                            copied.fetch_add(entry.len, Ordering::Relaxed);
                        }
                        Err(error) => {
                            tracing::error!(
                                "No se pudo trasladar {} a {}: {}",
                                entry.source.display(),
                                dest.display(),
                                error
                            );
                            failures
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push(entry.relative.to_string_lossy().to_string());
                        }
                    }
                    done_index.store(index, Ordering::Relaxed);
                }
            });
        }

        let mut last_report = std::time::Instant::now();
        let mut done_guard = done.lock().unwrap_or_else(|e| e.into_inner());
        while !*done_guard {
            let (guard, timeout) = done_cv
                .wait_timeout(done_guard, std::time::Duration::from_millis(100))
                .unwrap_or_else(|e| e.into_inner());
            done_guard = guard;
            if *done_guard {
                break;
            }
            if timeout.timed_out() && last_report.elapsed() >= std::time::Duration::from_millis(100)
            {
                let file = entries
                    .get(done_index.load(Ordering::Relaxed))
                    .map(|e| e.relative.to_string_lossy().to_string())
                    .unwrap_or_default();
                let strategy = if used_copy.load(Ordering::Relaxed) {
                    "copy"
                } else {
                    "hardlink"
                };
                progress(copied.load(Ordering::Relaxed), total, file, strategy);
                last_report = std::time::Instant::now();
            }
        }
    });

    if let Some(path) = cancelled_at.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err((path, std::io::Error::other("Cancelado")));
    }
    let strategy = if used_copy.load(Ordering::Relaxed) {
        "copy"
    } else {
        "hardlink"
    };
    let failures = failures.into_inner().unwrap_or_else(|e| e.into_inner());
    progress(
        copied.load(Ordering::Relaxed),
        total,
        String::new(),
        strategy,
    );
    Ok(failures)
}

fn is_empty_dir(path: &Path) -> bool {
    // El directorio interno de borrados diferidos de la versión anterior puede
    // quedar solo en la carpeta vieja y no debe bloquear el traslado.
    const PENDING_DELETIONS_DIR: &str = ".cubic-pending-instance-deletions";
    match std::fs::read_dir(path) {
        Ok(entries) => entries
            .flatten()
            .all(|entry| entry.file_name().to_string_lossy() == PENDING_DELETIONS_DIR),
        Err(_) => false,
    }
}

pub fn cancel_instances_dir_change() {
    MIGRATION_CANCEL.store(true, Ordering::Relaxed);
}

struct MigrationGuard;

impl Drop for MigrationGuard {
    fn drop(&mut self) {
        MIGRATION_RUNNING.store(false, Ordering::Release);
    }
}

pub fn change_instances_dir(
    new_dir: PathBuf,
    mut on_progress: impl FnMut(MoveProgress),
) -> Result<MoveResult, String> {
    if MIGRATION_RUNNING.swap(true, Ordering::Acquire) {
        return Err("Ya hay un cambio de directorio en curso".into());
    }
    let _guard = MigrationGuard;
    MIGRATION_CANCEL.store(false, Ordering::Relaxed);

    if !new_dir.is_absolute() {
        return Err("La ruta debe ser absoluta".into());
    }
    let new_dir = new_dir.canonicalize().unwrap_or(new_dir);

    if let Some(name) = super::launch::running_instance() {
        return Err(format!(
            "La instancia '{name}' está en ejecución; ciérrala antes de mover las instancias"
        ));
    }

    let current_dir = super::instances::instance_root();
    let current_normalized = current_dir
        .canonicalize()
        .unwrap_or_else(|_| current_dir.clone());
    let already_there = current_normalized == new_dir;

    if !already_there
        && (new_dir.starts_with(&current_normalized) || current_normalized.starts_with(&new_dir))
    {
        return Err("La nueva ubicación no puede estar dentro de la actual (ni contenerla)".into());
    }
    if !already_there && new_dir.exists() && !is_empty_dir(&new_dir) {
        return Err(format!(
            "El destino debe estar vacío o no existir: {}",
            new_dir.display()
        ));
    }
    std::fs::create_dir_all(&new_dir)
        .map_err(|e| format!("No se pudo crear {}: {e}", new_dir.display()))?;

    let entries = instance_dirs();
    let count = entries.len();
    let mut moved = 0usize;
    let mut all_failures = Vec::new();
    for (index, (name, source)) in entries.iter().enumerate() {
        let dest = new_dir.join(name);
        if *source == dest {
            moved += 1;
            continue;
        }
        let mut report = |bytes_current, bytes_total, file, strategy| {
            on_progress(MoveProgress {
                instance_index: index + 1,
                instance_count: count,
                instance_name: name.clone(),
                bytes_current,
                bytes_total,
                file,
                strategy,
            });
        };
        let result = move_tree(source, &dest, &MIGRATION_CANCEL, &mut report);
        match result {
            Ok(failures) => {
                if failures.is_empty() {
                    remove_tree(source);
                } else {
                    for failure in &failures {
                        all_failures.push(format!("{name}: {failure}"));
                    }
                }
                moved += 1;
            }
            Err((file, error)) => {
                let _ = std::fs::remove_dir_all(&dest);
                return Err(format!("No se pudo mover '{name}' ({file}): {error}"));
            }
        }
    }

    persist_dir_setting("custom_instances_dir", &new_dir, &default_instances_dir())
        .map_err(|e| format!("No se pudo guardar la configuración: {e}"))?;

    Ok(MoveResult {
        moved,
        failed: all_failures,
    })
}

pub fn compute_usage(dir: &Path, usage: &mut DirUsage) {
    compute_usage_inner(dir, usage, 0);
}

fn compute_usage_inner(dir: &Path, usage: &mut DirUsage, depth: usize) {
    if depth > MAX_SCAN_DEPTH {
        usage.blocked = true;
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        usage.blocked = true;
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            usage.blocked = true;
            return;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            compute_usage_inner(&path, usage, depth + 1);
            if usage.blocked {
                return;
            }
        } else if file_type.is_file() {
            match entry.metadata() {
                Ok(meta) => {
                    usage.bytes += meta.len();
                    usage.files += 1;
                }
                Err(_) => {
                    usage.blocked = true;
                    return;
                }
            }
        } else {
            usage.blocked = true;
            return;
        }
    }
}

fn dir_usage(dir: &Path) -> DirUsage {
    let mut usage = DirUsage::default();
    if dir.exists() {
        compute_usage(dir, &mut usage);
    }
    usage
}

fn breakdown(root: &Path) -> (DirUsage, Vec<(String, DirUsage)>) {
    let mut total = DirUsage::default();
    let mut items: Vec<(String, DirUsage)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let usage = dir_usage(&entry.path());
            total.add(usage);
            items.push((name, usage));
        }
    }
    items.sort_by(|left, right| left.0.cmp(&right.0));
    (total, items)
}

pub fn shared_dir_info() -> SharedDirInfo {
    let current = super::java::shared_dir();
    let (total, breakdown) = breakdown(&current);
    SharedDirInfo {
        current_dir: current.to_string_lossy().to_string(),
        custom_dir: custom_dir_from_document("custom_shared_dir"),
        default_dir: default_shared_dir().to_string_lossy().to_string(),
        total,
        breakdown,
    }
}

fn shared_is_busy() -> Option<String> {
    if let Some(name) = super::launch::running_instance() {
        return Some(name);
    }
    (super::downloads::active_count() > 0).then(String::new)
}

fn clear_dir(dir: &Path) -> Result<Vec<String>, std::io::Error> {
    let mut failures = Vec::new();
    for entry in std::fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(file_type) = entry.file_type() else {
            failures.push(name);
            continue;
        };
        let result = if file_type.is_dir() {
            std::fs::remove_dir_all(&path)
        } else if file_type.is_file() || file_type.is_symlink() {
            std::fs::remove_file(&path)
        } else {
            failures.push(name);
            continue;
        };
        if result.is_err() {
            failures.push(name);
        }
    }
    Ok(failures)
}

fn purge_at(path: &Path, blocked_message: &str) -> Result<DirUsage, String> {
    let total = dir_usage(path);
    if total.blocked {
        return Err(blocked_message.to_string());
    }
    let removed = if path.exists() {
        clear_dir(path).map_err(|e| format!("No se pudo leer la carpeta: {e}"))?
    } else {
        Vec::new()
    };
    if !removed.is_empty() {
        return Err(format!(
            "No se pudieron borrar {} entrada(s) (¿archivos en uso?): {}",
            removed.len(),
            removed.join(", ")
        ));
    }
    Ok(total)
}

pub fn purge_shared_dir() -> Result<DirUsage, String> {
    if shared_is_busy().is_some() {
        return Err("Hay instancias o descargas activas; espera a que terminen".into());
    }
    purge_at(
        &super::java::shared_dir(),
        "La carpeta contiene enlaces o archivos inaccesibles: bórralos a mano",
    )
}

pub fn change_shared_dir(new_dir: PathBuf) -> Result<DirUsage, String> {
    if !new_dir.is_absolute() {
        return Err("La ruta debe ser absoluta".into());
    }
    let new_dir = new_dir.canonicalize().unwrap_or(new_dir);
    if let Some(name) = shared_is_busy() {
        return Err(if name.is_empty() {
            "Hay descargas activas; espera a que terminen".to_string()
        } else {
            format!("La instancia '{name}' está en ejecución; ciérrala antes de cambiar la ruta")
        });
    }
    let current_dir = super::java::shared_dir();
    let current_normalized = current_dir
        .canonicalize()
        .unwrap_or_else(|_| current_dir.clone());
    if new_dir.starts_with(&current_normalized) || current_normalized.starts_with(&new_dir) {
        return Err("La nueva ubicación no puede estar dentro de la actual (ni contenerla)".into());
    }
    std::fs::create_dir_all(&new_dir)
        .map_err(|e| format!("No se pudo crear {}: {e}", new_dir.display()))?;
    let usage = purge_at(
        &new_dir,
        "La carpeta contiene enlaces o archivos inaccesibles: bórralos a mano",
    )?;
    persist_dir_setting("custom_shared_dir", &new_dir, &default_shared_dir())
        .map_err(|e| format!("No se pudo guardar la configuración: {e}"))?;
    Ok(usage)
}

pub fn reset_shared_dir() -> Result<DirUsage, String> {
    change_shared_dir(default_shared_dir())
}

pub fn cache_info() -> CacheInfo {
    let root = cache_dir();
    let (total, breakdown) = breakdown(&root);
    CacheInfo {
        dir: root.to_string_lossy().to_string(),
        total,
        breakdown,
    }
}

pub fn purge_cache() -> Result<DirUsage, String> {
    let root = cache_dir();
    let total = purge_at(
        &root,
        "La caché contiene archivos inaccesibles: bórralos a mano desde la carpeta",
    )?;
    super::market_api::clear_memory_cache();
    super::modpack_icons::clear_memory_cache();
    super::modrinth::clear_memory_cache();
    super::curseforge::clear_memory_cache();
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_tree_transfers_files_and_preserves_contents() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        let dest = root.path().join("dest");
        std::fs::create_dir_all(source.join("nested")).unwrap();
        std::fs::write(source.join("a.txt"), b"hola").unwrap();
        std::fs::write(source.join("nested/b.txt"), b"mundo").unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        let cancelled = AtomicBool::new(false);
        let failures = move_tree(&source, &dest, &cancelled, |_, _, _, _| {}).unwrap();
        assert!(failures.is_empty());
        assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"hola");
        assert_eq!(std::fs::read(dest.join("nested/b.txt")).unwrap(), b"mundo");
    }

    #[test]
    fn usage_ignores_symlinks_and_counts_regular_files() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("one"), b"1234").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.path().join("one"), root.path().join("link")).unwrap();
        }
        let mut usage = DirUsage::default();
        compute_usage(root.path(), &mut usage);
        assert_eq!(usage.bytes, 4);
        assert_eq!(usage.files, 1);
        assert!(!usage.blocked);
    }
}
