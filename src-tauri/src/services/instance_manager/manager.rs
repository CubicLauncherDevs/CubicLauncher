use crate::core::path_manager::PathManager;
use crate::core::{AppEvent, FsError, InstanceError, emit};
use crate::services::launcher::remove_log_ring;
use compact_str::ToCompactString;
use futures::{StreamExt, stream};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use tokio::fs as tokio_fs;
use tokio::sync::RwLock;
use tokio::sync::oneshot;
use tokio::time::{self, Duration};
use tracing::{error, info};

use super::data::{InstOverrides, InstanceData, validate_instance_name};
use super::handle::InstanceHandle;

pub(crate) const SYNC_INTERVAL_SECS: u64 = 30;
const INSTANCE_LOAD_WORKERS: usize = 4;
// Longer than a valid instance name, and inside the root to stay on its filesystem.
pub(crate) const DELETION_DIR: &str = ".cubic-pending-instance-deletions";

pub struct InstanceManager {
    instances: Arc<RwLock<HashMap<String, InstanceHandle>>>,
    /// Base de instancias. RwLock (parking_lot) porque la migración de
    /// almacenamiento la reapunta en caliente.
    instance_dir: parking_lot::RwLock<PathBuf>,
    _sync_handle: tokio::task::JoinHandle<()>,
}

static INSTANCE_MANAGER: OnceLock<Arc<InstanceManager>> = OnceLock::new();

struct KillSender {
    tx: oneshot::Sender<()>,
    requested: Arc<AtomicBool>,
}

static KILL_SENDERS: LazyLock<Mutex<HashMap<String, KillSender>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn register_kill_sender(uuid: &str, tx: oneshot::Sender<()>) -> Arc<AtomicBool> {
    let requested = Arc::new(AtomicBool::new(false));
    KILL_SENDERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            uuid.to_string(),
            KillSender {
                tx,
                requested: requested.clone(),
            },
        );
    requested
}

pub fn unregister_kill_sender(uuid: &str) {
    KILL_SENDERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(uuid);
}

/// Envía la señal de kill. Retorna `true` si el proceso estaba corriendo.
pub fn signal_kill(uuid: &str) -> bool {
    let mut senders = KILL_SENDERS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(sender) = senders.remove(uuid) else {
        return false;
    };
    // Publish the intent before exit cleanup can unregister this execution,
    // even if wait() wins the race against receiving the kill signal.
    sender.requested.store(true, Ordering::Release);
    drop(senders);
    sender.tx.send(()).is_ok()
}

impl InstanceManager {
    pub async fn init() -> Arc<Self> {
        let manager = Arc::new(Self {
            instances: Arc::new(RwLock::new(HashMap::new())),
            instance_dir: parking_lot::RwLock::new(
                PathManager::get().get_instance_dir().to_path_buf(),
            ),
            _sync_handle: tokio::spawn(Self::sync_task()),
        });

        let base_dir = PathManager::get().get_instance_dir().to_path_buf();
        let names = if let Ok(mut dir) = tokio::fs::read_dir(&base_dir).await {
            let mut names = Vec::new();
            while let Ok(Some(entry)) = dir.next_entry().await {
                if entry.file_name() != DELETION_DIR && entry.path().is_dir() {
                    names.push(entry.file_name().to_string_lossy().to_string());
                }
            }
            names
        } else {
            Vec::new()
        };

        let handles: Vec<InstanceHandle> = stream::iter(names)
            .map(|name| async move { InstanceHandle::load(&name).await })
            .buffer_unordered(INSTANCE_LOAD_WORKERS)
            .filter_map(|handle| async move { handle })
            .collect()
            .await;

        let mut guard = manager.instances.write().await;
        for handle in handles {
            guard.insert(handle.uuid.to_string(), handle);
        }
        drop(guard);

        let _ = INSTANCE_MANAGER.set(manager.clone());
        let migration_manager = manager.clone();
        tokio::spawn(async move {
            migrate_instance_icons(migration_manager).await;
        });
        tokio::spawn(async move {
            cleanup_deleted_instances(&trash_dir(&base_dir)).await;
        });
        manager
    }

    pub fn get() -> &'static Arc<InstanceManager> {
        INSTANCE_MANAGER
            .get()
            .expect("InstanceManager debe inicializarse antes que cualquier command")
    }

    pub fn try_get() -> Option<&'static Arc<InstanceManager>> {
        INSTANCE_MANAGER.get()
    }

    /// Directorio base actual de las instancias.
    pub(crate) fn base_dir(&self) -> PathBuf {
        self.instance_dir.read().clone()
    }

    /// Reapunta el directorio base tras una migración de almacenamiento
    /// completada. Las instancias existentes actualizan su raíz por su cuenta.
    pub(crate) fn update_base_dir(&self, dir: PathBuf) {
        *self.instance_dir.write() = dir;
    }

    async fn sync_task() {
        let mut interval = time::interval(Duration::from_secs(SYNC_INTERVAL_SECS));
        interval.tick().await;
        loop {
            interval.tick().await;
            info!("Ejecutando tarea de sincronizacion");

            let manager = match INSTANCE_MANAGER.get() {
                Some(m) => m.clone(),
                None => continue,
            };

            let handles: Vec<InstanceHandle> =
                { manager.instances.read().await.values().cloned().collect() };

            for handle in handles {
                // Skip active operations instead of blocking every other autosave.
                let Ok(files_guard) = handle.try_lock_files() else {
                    continue;
                };
                if let Err(e) = files_guard.save_if_dirty().await {
                    error!("Error guardando instancia {}: {:?}", handle.uuid, e);
                }
            }
            cleanup_deleted_instances(&trash_dir(&manager.base_dir())).await;
        }
    }

    pub async fn create_instance(
        &self,
        name: String,
        version: String,
        icon: Option<String>,
    ) -> Result<InstanceHandle, InstanceError> {
        validate_instance_name(&name).map_err(InstanceError::InstNameParse)?;
        zellkern::path_security::validate_version(&version)
            .map_err(|e| InstanceError::VersionNotFound(e.to_string()))?;

        let mut data = InstanceData::new(name, version, icon);
        data.instance_root = self.base_dir();
        // Reserve the name while publishing the new instance, including against renames.
        let mut instances = self.instances.write().await;
        for existing in instances.values() {
            if existing.get_name().await == data.name {
                return Err(InstanceError::AlreadyExists);
            }
        }
        tokio_fs::create_dir(data.get_instance_dir())
            .await
            .map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists {
                    InstanceError::AlreadyExists
                } else {
                    InstanceError::Fs(FsError::CreateDir {
                        path: data.get_instance_dir().to_string_lossy().to_string(),
                        source: e,
                    })
                }
            })?;
        data.save().await.map_err(|e| {
            InstanceError::Fs(FsError::WriteFile {
                path: data
                    .get_instance_dir()
                    .join("instance.cub")
                    .to_string_lossy()
                    .to_string(),
                source: e,
            })
        })?;

        let handle = InstanceHandle::new(data);
        instances.insert(handle.uuid.to_string(), handle.clone());

        Ok(handle)
    }

    pub async fn get_handle(&self, uuid: &str) -> Option<InstanceHandle> {
        self.instances.read().await.get(uuid).cloned()
    }

    pub async fn get_all_handles(&self) -> Vec<InstanceHandle> {
        self.instances.read().await.values().cloned().collect()
    }

    pub async fn count(&self) -> usize {
        self.instances.read().await.len()
    }

    pub async fn get_all_dtos(&self) -> Vec<super::data::InstanceDto> {
        let handles = self.get_all_handles().await;
        let mut dtos = futures::future::join_all(handles.iter().map(|h| h.to_dto())).await;
        dtos.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| a.name.cmp(&b.name)));
        dtos
    }

    pub async fn get_running_ids(&self) -> Vec<String> {
        self.instances
            .read()
            .await
            .values()
            .filter(|h| h.is_busy())
            .map(|h| h.uuid.to_string())
            .collect()
    }

    pub async fn delete_instance(&self, uuid: &str) -> Result<(), String> {
        let handle = self
            .get_handle(uuid)
            .await
            .ok_or_else(|| "Instancia no encontrada".to_string())?;

        let files_guard = handle.try_lock_files()?;
        if handle.is_busy() {
            return Err("No se puede eliminar una instancia mientras está en ejecución".into());
        }
        let instances = self.instances.clone();
        let trash = trash_dir(&self.base_dir());
        // Finish the transaction even if the IPC caller is cancelled after the rename.
        tokio::spawn(async move {
            let uuid = handle.uuid.as_ref();
            let mut instances = instances.write().await;
            let dir = handle.get_instance_dir().await;
            quarantine_instance(&dir, &trash, uuid)
                .await
                .map_err(|e| format!("Error al retirar el directorio: {e}"))?;
            files_guard.mark_deleted();
            instances.remove(uuid);
            drop(instances);
            signal_kill(uuid);
            unregister_kill_sender(uuid);
            remove_log_ring(uuid);
            emit(AppEvent::InstanceDeleted {
                id: uuid.to_compact_string(),
            });
            drop(files_guard);
            // Failure here leaves only a quarantined directory, retried at startup/sync.
            cleanup_deleted_instances(&trash).await;
            Ok(())
        })
        .await
        .map_err(|e| format!("Error en la tarea de eliminación: {e}"))?
    }

    pub async fn update_instance(
        &self,
        uuid: &str,
        new_name: Option<String>,
        new_version: Option<String>,
        new_icon: Option<Option<String>>,
        new_overrides: Option<InstOverrides>,
    ) -> Result<(), String> {
        if let Some(version) = &new_version {
            zellkern::path_security::validate_version(version).map_err(|e| e.to_string())?;
        }
        let handle = self
            .get_handle(uuid)
            .await
            .ok_or_else(|| "Instancia no encontrada".to_string())?;

        let files_guard = handle.try_lock_files()?;

        if handle.is_busy() {
            return Err(
                "No se puede modificar una instancia mientras está en ejecución".to_string(),
            );
        }

        if let Some(version) = &new_version
            && handle.get_version().await.as_ref() != version
            && let Some(pack) =
                crate::services::modpack::read_state(&handle.get_instance_dir().await).await?
            && pack.locked
        {
            return Err(format!(
                "Minecraft y el loader son gestionados por {}. Desbloqueá el modpack para cambiarlos.",
                pack.name
            ));
        }

        if let Some(name) = new_name {
            validate_instance_name(&name)?;
            let instances = self.instances.write().await;

            let old_name = handle.get_name().await;
            if *old_name != name {
                for existing in instances.values() {
                    if existing.get_name().await.as_ref() == name {
                        return Err("Ya existe una instancia con ese nombre".to_string());
                    }
                }
                let base_dir = self.base_dir();
                let old_dir = base_dir.join(&*old_name);
                let new_dir = base_dir.join(&name);

                if new_dir.exists() {
                    return Err("Ya existe una instancia con ese nombre".to_string());
                }
                tokio_fs::rename(&old_dir, &new_dir)
                    .await
                    .map_err(|e| format!("Error al renombrar el directorio: {}", e))?;
                handle.set_name(name).await;
            }
        }

        if let Some(version) = new_version {
            handle.set_version(version).await;
        }

        if let Some(icon) = new_icon {
            handle.set_icon(icon).await;
        }

        handle.set_overrides(new_overrides).await;

        files_guard
            .save_if_dirty()
            .await
            .map_err(|e| format!("Error al guardar la instancia: {}", e))?;

        Ok(())
    }
}

/// Reescala en background los iconos que quedaron a resolución completa en
/// versiones anteriores. No bloquea el arranque y cada icono conserva su
/// archivo anterior si la migración falla.
async fn migrate_instance_icons(manager: Arc<InstanceManager>) {
    let handles = manager.get_all_handles().await;
    if handles.is_empty() {
        return;
    }

    let semaphore = Arc::new(tokio::sync::Semaphore::new(3));
    let mut tasks = Vec::with_capacity(handles.len());
    for handle in handles {
        let semaphore = semaphore.clone();
        tasks.push(tokio::spawn(async move {
            let Ok(_permit) = semaphore.acquire().await else {
                return;
            };
            // El resultado no importa: la migración es best-effort.
            let _ = handle.migrate_icon_if_needed().await;
        }));
    }
    for task in tasks {
        let _ = task.await;
    }
    info!("Migración de iconos de instancia completada");
}

fn trash_dir(instances: &Path) -> PathBuf {
    instances.join(DELETION_DIR)
}

async fn quarantine_instance(dir: &Path, trash: &Path, uuid: &str) -> io::Result<()> {
    uuid::Uuid::parse_str(uuid).map_err(io::Error::other)?;
    let root = trash
        .parent()
        .ok_or_else(|| io::Error::other("Invalid trash root"))?;
    if dir.parent() != Some(root) {
        return Err(io::Error::other("Instance is outside its storage root"));
    }
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::other("Invalid instance directory"))?;
    validate_instance_name(name).map_err(io::Error::other)?;
    match tokio_fs::symlink_metadata(dir).await {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
        Ok(_) => {}
    }
    let confined = zellkern::path_security::ConfinedDir::open(root)?;
    confined.create_dir_all(Path::new(DELETION_DIR))?;
    confined.rename(Path::new(name), &Path::new(DELETION_DIR).join(uuid))
}

async fn cleanup_deleted_instances(trash: &Path) {
    let trash = trash.to_path_buf();
    let result = tokio::task::spawn_blocking(move || -> io::Result<()> {
        let root = trash
            .parent()
            .ok_or_else(|| io::Error::other("Invalid trash root"))?;
        let directory =
            zellkern::path_security::ConfinedDir::open(root)?.open_dir(Path::new(DELETION_DIR))?;
        for name in directory.entries()? {
            if uuid::Uuid::parse_str(&name.to_string_lossy()).is_err() {
                continue;
            }
            if let Err(e) = directory.remove_dir_all(Path::new(&name))
                && e.kind() != io::ErrorKind::NotFound
            {
                error!("No se pudo limpiar instancia eliminada {name:?}: {e}");
            }
        }
        Ok(())
    })
    .await;
    match result {
        Ok(Ok(())) => {}
        Ok(Err(e)) if e.kind() == io::ErrorKind::NotFound => {}
        other => error!("Error limpiando instancias pendientes de eliminar: {other:?}"),
    }
}

#[cfg(test)]
#[path = "../../tests/services/instance_manager/manager.rs"]
mod tests;
