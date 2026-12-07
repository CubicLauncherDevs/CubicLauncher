use super::launch::sanitize_sub_path;
use super::launch::validate_uuid;
use crate::core::errors::{FsError, InstanceError};
use crate::core::{AppEvent, PathManager, emit, validate_filename};
use crate::services::InstOverrides;
use crate::services::InstanceManager;
use crate::services::image_pipeline;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tracing::{error, info, warn};

#[tauri::command]
pub async fn create_instance(
    name: String,
    version: String,
    icon: Option<String>,
) -> Result<String, String> {
    info!(
        "Creando instancia: name={}, version={}, icon={:?}",
        name, version, icon
    );
    match InstanceManager::get()
        .create_instance(name, version, icon)
        .await
    {
        Ok(d) => {
            let uuid = d.uuid.to_string();
            info!("Instancia creada: uuid={}", uuid);
            emit(AppEvent::InstanceCreated {
                id: uuid.clone().into(),
                dto: d.to_dto().await,
            });
            Ok(uuid)
        }
        Err(e) => {
            error!("Error creando instancia: {}", e);
            Err(e.to_string())
        }
    }
}

#[tauri::command]
pub async fn delete_instance(id: String) -> Result<(), String> {
    validate_uuid(&id)?;
    info!("Eliminando instancia {}", id);
    let manager = InstanceManager::get();
    let Some(handle) = manager.get_handle(&id).await else {
        return Err(InstanceError::NotFound.to_string());
    };
    if handle.is_busy() {
        error!("Intento de eliminar instancia ocupada {}", id);
        return Err(InstanceError::Busy.to_string());
    }
    let result = manager.delete_instance(&id).await;
    if let Err(ref e) = result {
        error!("Error eliminando instancia {}: {}", id, e);
    } else {
        info!("Instancia {} eliminada", id);
    }
    result
}

#[tauri::command]
pub async fn open_instance_dir(id: String, sub_dir: Option<String>) -> Result<(), String> {
    validate_uuid(&id)?;
    let manager = InstanceManager::get();
    let Some(handle) = manager.get_handle(&id).await else {
        warn!(
            "Intento de abrir directorio de instancia {} no encontrada",
            id
        );
        return Err(InstanceError::NotFound.to_string());
    };

    let _files_guard = handle.try_lock_files()?;
    let instance_dir = handle.get_instance_dir().await;
    let version = handle.get_version().await;

    let path = match sub_dir {
        Some(ref sub) => {
            let name = crate::services::pack_dir::physical_pack_dir(&version, sub);
            if name != sub.as_str() && !handle.is_busy() {
                crate::services::pack_dir::migrate_legacy_packs(&instance_dir, &version).await?;
            }
            sanitize_sub_path(&instance_dir, Path::new(name))?
        }
        None => instance_dir,
    };

    info!("Abriendo directorio: {:?}", path);

    if !path.exists()
        && let Err(e) = tokio::fs::create_dir_all(&path).await
    {
        error!("No se pudo crear el directorio {:?}: {}", path, e);
        return Err(FsError::CreateDir {
            path: path.to_string_lossy().to_string(),
            source: e,
        }
        .to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "linux")]
    {
        use std::process::Command;
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::Command;
        Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// Abre, en el gestor de archivos, la carpeta donde el launcher extrae las
/// natives de la versión de esta instancia.
#[tauri::command]
pub async fn open_instance_natives(id: String) -> Result<(), String> {
    validate_uuid(&id)?;
    let manager = InstanceManager::get();
    let Some(handle) = manager.get_handle(&id).await else {
        return Err(InstanceError::NotFound.to_string());
    };
    let version = handle.get_version().await;
    zellkern::path_security::validate_version(&version).map_err(|e| e.to_string())?;
    let path = PathManager::get()
        .get_shared_dir()
        .join("natives")
        .join(version.as_ref());
    if !path.exists()
        && let Err(e) = tokio::fs::create_dir_all(&path).await
    {
        return Err(FsError::CreateDir {
            path: path.to_string_lossy().to_string(),
            source: e,
        }
        .to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        Command::new("explorer")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "linux")]
    {
        use std::process::Command;
        Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::Command;
        Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[tauri::command]
pub async fn rename_instance(id: String, new_name: String) -> Result<(), String> {
    validate_uuid(&id)?;
    info!("Renombrando instancia {} a '{}'", id, new_name);
    let result = InstanceManager::get()
        .update_instance(&id, Some(new_name), None, None, None)
        .await;
    if let Err(ref e) = result {
        error!("Error renombrando instancia {}: {}", id, e);
    }
    result
}

#[tauri::command]
pub async fn update_instance(
    id: String,
    new_name: Option<String>,
    new_version: Option<String>,
    new_icon: Option<Option<String>>,
    new_overrides: Option<InstOverrides>,
) -> Result<(), String> {
    validate_uuid(&id)?;
    info!(
        "Actualizando instancia {}: name={:?}, version={:?}, icon={:?}",
        id, new_name, new_version, new_icon
    );
    let result = InstanceManager::get()
        .update_instance(&id, new_name, new_version, new_icon, new_overrides)
        .await;
    if let Err(ref e) = result {
        error!("Error actualizando instancia {}: {}", id, e);
    }
    result
}

/// Cambia solo el runtime de Java de la instancia, conservando sus overrides de
/// memoria y argumentos. El diagnóstico lo ofrece cuando el Java resuelto es
/// anterior al que pide la versión.
#[tauri::command]
pub async fn select_instance_java(id: String, version: u8) -> Result<(), String> {
    validate_uuid(&id)?;
    let manager = InstanceManager::get();
    let Some(handle) = manager.get_handle(&id).await else {
        return Err(InstanceError::NotFound.to_string());
    };
    if handle.is_busy() {
        return Err(InstanceError::Busy.to_string());
    }
    let mut overrides = handle.get_overrides().await.unwrap_or(InstOverrides {
        java_version: None,
        memory: None,
        jvm_args: None,
    });
    overrides.java_version = Some(version);
    handle.set_overrides(Some(overrides)).await;
    let result = handle
        .save_if_dirty()
        .await
        .map_err(|error| error.to_string());
    if let Err(ref e) = result {
        error!("Error guardando el Java de la instancia {}: {}", id, e);
    }
    result
}

#[tauri::command]
pub async fn pin_instance(id: String, pinned: bool) -> Result<(), String> {
    validate_uuid(&id)?;
    info!("Cambiando pin de instancia {} a {}", id, pinned);
    let manager = InstanceManager::get();
    let Some(handle) = manager.get_handle(&id).await else {
        return Err(InstanceError::NotFound.to_string());
    };

    let files_guard = handle.try_lock_files()?;
    handle.set_pinned(pinned).await;
    files_guard
        .save_if_dirty()
        .await
        .map_err(|e| format!("Error al guardar la instancia: {}", e))?;

    let dto = handle.to_dto().await;
    emit(AppEvent::InstanceEdited {
        id: handle.uuid.to_string().into(),
        dto: Some(dto),
    });
    Ok(())
}

#[tauri::command]
pub async fn get_installed_versions() -> Vec<String> {
    let shared_guard = crate::services::shared_storage::acquire().await;
    let shared_dir = PathManager::get().get_shared_dir();
    tokio::task::spawn_blocking(move || {
        let _shared_guard = shared_guard;
        crate::services::version_installation::installed_versions(&shared_dir)
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn delete_instance_file(
    id: String,
    sub_dir: String,
    filename: String,
) -> Result<(), String> {
    validate_uuid(&id)?;
    let manager = InstanceManager::get();
    let Some(handle) = manager.get_handle(&id).await else {
        warn!("Instancia {} no encontrada para eliminar archivo", id);
        return Err(InstanceError::NotFound.to_string());
    };

    let _files_guard = handle.try_lock_files()?;
    if handle.is_busy() {
        error!("Intento de eliminar archivo en instancia ocupada {}", id);
        return Err(InstanceError::Busy.to_string());
    }

    let instance_dir = handle.get_instance_dir().await;
    let version = handle.get_version().await;
    let sub_dir = crate::services::pack_dir::physical_pack_dir(&version, &sub_dir).to_string();
    if sub_dir == crate::services::pack_dir::TEXTURE_PACKS {
        crate::services::pack_dir::migrate_legacy_packs(&instance_dir, &version).await?;
    }
    let sub_path = sanitize_sub_path(&instance_dir, Path::new(&sub_dir))?;
    validate_filename(&filename)?;
    let file_path = sub_path.join(&filename);
    crate::services::modpack::ensure_paths_mutable(
        &instance_dir,
        &[file_path
            .strip_prefix(&instance_dir)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/")],
    )
    .await?;
    info!("Eliminando archivo {:?} de instancia {}", file_path, id);
    if file_path.exists() {
        tokio::fs::remove_file(&file_path).await.map_err(|e| {
            error!("Error eliminando archivo {:?}: {}", file_path, e);
            FsError::Remove {
                path: file_path.to_string_lossy().to_string(),
                source: e,
            }
            .to_string()
        })?;
    } else {
        warn!("Archivo {:?} no existe, nada que eliminar", file_path);
    }

    // Clean up ablage cache if deleting from resource/texture packs or shaderpacks
    let pack_dirs = ["resourcepacks", "texturepacks", "shaderpacks"];
    if pack_dirs.contains(&sub_dir.as_str()) {
        let sub_path2 = sub_path.clone();
        let filename2 = filename.clone();
        let _ = tokio::task::spawn_blocking(move || {
            crate::services::remove_pack_cache(&sub_path2, &filename2);
        })
        .await;
    }

    Ok(())
}

#[tauri::command]
pub async fn add_instance_file(
    id: String,
    sub_dir: String,
    source_path: String,
    overwrite: Option<bool>,
) -> Result<(), String> {
    validate_uuid(&id)?;
    let manager = InstanceManager::get();
    let Some(handle) = manager.get_handle(&id).await else {
        warn!("Instancia {} no encontrada para agregar archivo", id);
        return Err(InstanceError::NotFound.to_string());
    };

    let _files_guard = handle.try_lock_files()?;
    if handle.is_busy() {
        error!("Intento de agregar archivo en instancia ocupada {}", id);
        return Err(InstanceError::Busy.to_string());
    }

    let instance_dir = handle.get_instance_dir().await;
    let version = handle.get_version().await;
    let sub_dir = crate::services::pack_dir::physical_pack_dir(&version, &sub_dir).to_string();
    if sub_dir == crate::services::pack_dir::TEXTURE_PACKS {
        crate::services::pack_dir::migrate_legacy_packs(&instance_dir, &version).await?;
    }
    let dest_dir = sanitize_sub_path(&instance_dir, Path::new(&sub_dir))?;
    info!(
        "Agregando archivo '{}' a instancia {} en sub_dir '{}'",
        source_path, id, sub_dir
    );
    let src = PathBuf::from(&source_path);
    let filename = src
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| InstanceError::InvalidSourcePath.to_string())?;
    validate_filename(filename)?;
    let dest_path = dest_dir.join(filename);
    crate::services::modpack::ensure_paths_mutable(
        &instance_dir,
        &[dest_path
            .strip_prefix(&instance_dir)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/")],
    )
    .await?;
    if !dest_dir.exists() {
        tokio::fs::create_dir_all(&dest_dir).await.map_err(|e| {
            FsError::CreateDir {
                path: dest_dir.to_string_lossy().to_string(),
                source: e,
            }
            .to_string()
        })?;
    }

    copy_instance_file(&src, &dest_path, overwrite.unwrap_or(true))
        .await
        .map_err(|e| {
            error!("Error copiando archivo a {:?}: {}", dest_path, e);
            FsError::Copy {
                from: src.to_string_lossy().to_string(),
                to: dest_path.to_string_lossy().to_string(),
                source: e,
            }
            .to_string()
        })?;
    info!("Archivo copiado a {:?}", dest_path);
    Ok(())
}

async fn copy_instance_file(src: &Path, dest: &Path, overwrite: bool) -> std::io::Result<()> {
    if overwrite {
        tokio::fs::copy(src, dest).await?;
        return Ok(());
    }
    let mut source = tokio::fs::File::open(src).await?;
    let mut target = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .await?;
    use tokio::io::AsyncWriteExt;
    let result = async {
        tokio::io::copy(&mut source, &mut target).await?;
        target.flush().await
    }
    .await;
    if let Err(error) = result {
        drop(target);
        let _ = tokio::fs::remove_file(dest).await;
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/commands/instance/manage.rs"]
mod tests;

#[tauri::command]
pub async fn upload_custom_icon(
    instance_id: String,
    source_path: String,
) -> Result<String, String> {
    validate_uuid(&instance_id)?;
    let manager = InstanceManager::get();
    let Some(handle) = manager.get_handle(&instance_id).await else {
        warn!("Instancia {} no encontrada para subir icono", instance_id);
        return Err(InstanceError::NotFound.to_string());
    };

    if handle.is_busy() {
        error!(
            "Intento de subir icono en instancia ocupada {}",
            instance_id
        );
        return Err(InstanceError::Busy.to_string());
    }

    let src = PathBuf::from(&source_path);
    let metadata = tokio::fs::metadata(&src).await.map_err(|e| {
        format!(
            "El archivo '{}' no existe o no se puede leer: {}",
            source_path, e
        )
    })?;
    if !metadata.is_file() {
        return Err(format!("'{}' no es un archivo", source_path));
    }

    // Decodificar y reescalar fuera del lock: es CPU-bound y puede tardar.
    let normalized = tokio::task::spawn_blocking(move || image_pipeline::normalize_icon_file(&src))
        .await
        .map_err(|e| format!("No se pudo procesar el icono: {e}"))??;

    let files_guard = handle.try_lock_files()?;
    if handle.is_busy() {
        error!(
            "Intento de subir icono en instancia ocupada {}",
            instance_id
        );
        return Err(InstanceError::Busy.to_string());
    }

    let instance_dir = handle.get_instance_dir().await;
    let icons_dir = instance_dir.join("icons");
    let store_dir = icons_dir.clone();
    let dest_path = tokio::task::spawn_blocking(move || {
        image_pipeline::store_normalized_icon(&store_dir, &normalized)
    })
    .await
    .map_err(|e| format!("No se pudo guardar el icono: {e}"))??;

    let previous_icon = handle.get_icon().await;
    handle
        .set_icon(Some(dest_path.to_string_lossy().to_string()))
        .await;
    if let Err(error) = files_guard.save_if_dirty().await {
        // Dejar la instancia como estaba; el archivo nuevo es inofensivo.
        handle
            .set_icon(previous_icon.as_ref().map(|icon| icon.to_string()))
            .await;
        error!("Error guardando instancia tras subir icono: {}", error);
        return Err(error.to_string());
    }

    // La escritura ya está confirmada; borrar los anteriores es best-effort.
    let cleanup_dir = icons_dir;
    let keep = dest_path.clone();
    let _ = tokio::task::spawn_blocking(move || {
        image_pipeline::remove_icon_files(&cleanup_dir, Some(&keep))
    })
    .await;

    emit(AppEvent::InstanceEdited {
        id: handle.uuid.to_string().into(),
        dto: None,
    });
    info!("Icono personalizado subido a {:?}", dest_path);

    Ok(dest_path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn reset_instance_icon(instance_id: String) -> Result<(), String> {
    validate_uuid(&instance_id)?;
    let manager = InstanceManager::get();
    let Some(handle) = manager.get_handle(&instance_id).await else {
        warn!(
            "Instancia {} no encontrada para resetear icono",
            instance_id
        );
        return Err(InstanceError::NotFound.to_string());
    };

    let files_guard = handle.try_lock_files()?;
    if handle.is_busy() {
        error!(
            "Intento de resetear icono en instancia ocupada {}",
            instance_id
        );
        return Err(InstanceError::Busy.to_string());
    }

    // Persistir el cambio antes de borrar archivos: si falla el guardado, el
    // icono actual sigue existiendo y la instancia no queda rota.
    let previous_icon = handle.get_icon().await;
    handle.set_icon(None).await;
    if let Err(error) = files_guard.save_if_dirty().await {
        handle
            .set_icon(previous_icon.as_ref().map(|icon| icon.to_string()))
            .await;
        error!("Error guardando instancia tras resetear icono: {}", error);
        return Err(error.to_string());
    }

    let instance_dir = handle.get_instance_dir().await;
    let icons_dir = instance_dir.join("icons");
    let _ =
        tokio::task::spawn_blocking(move || image_pipeline::remove_icon_files(&icons_dir, None))
            .await;

    emit(AppEvent::InstanceEdited {
        id: handle.uuid.to_string().into(),
        dto: None,
    });
    info!("Icono reseteado para instancia {}", instance_id);
    Ok(())
}

// ─── Dependency checks ───────────────────────────────────────────────────────

#[derive(Serialize, Clone)]
pub struct VersionIntegrity {
    pub version_id: String,
    pub dependencies: Vec<String>,
    pub missing: Vec<String>,
    pub complete: bool,
}

#[derive(Serialize, Clone)]
pub struct VersionStatus {
    pub version_id: String,
    pub complete: bool,
    pub missing_deps: Vec<String>,
}

/// Check if a version and all its dependencies are fully installed.
#[tauri::command]
pub async fn check_version_integrity(version_id: String) -> Result<VersionIntegrity, String> {
    let shared_guard = crate::services::shared_storage::acquire().await;
    let shared_dir = PathManager::get().get_shared_dir();
    let dependencies = zellkern::resolve_dependencies(&version_id);
    let requested = version_id.clone();
    let missing = tokio::task::spawn_blocking(move || {
        let _shared_guard = shared_guard;
        crate::services::version_installation::missing_dependencies(&shared_dir, &requested)
    })
    .await
    .map_err(|e| e.to_string())?;

    let complete = missing.is_empty();

    Ok(VersionIntegrity {
        version_id,
        dependencies,
        missing,
        complete,
    })
}

/// List all installed versions with their integrity status.
#[tauri::command]
pub async fn get_installed_versions_with_status() -> Vec<VersionStatus> {
    let shared_guard = crate::services::shared_storage::acquire().await;
    let versions_dir = PathManager::get().get_shared_dir().join("versions");
    let shared_dir = PathManager::get().get_shared_dir();

    let listing_guard = shared_guard.clone();
    let versions = tokio::task::spawn_blocking(move || -> Vec<String> {
        let _shared_guard = listing_guard;
        match std::fs::read_dir(&versions_dir) {
            Ok(entries) => entries
                .flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
                .collect(),
            Err(_) => Vec::new(),
        }
    })
    .await
    .unwrap_or_default();

    tokio::task::spawn_blocking(move || {
        let _shared_guard = shared_guard;
        versions
            .into_iter()
            .map(|v| {
                let missing =
                    crate::services::version_installation::missing_dependencies(&shared_dir, &v);
                VersionStatus {
                    version_id: v,
                    complete: missing.is_empty(),
                    missing_deps: missing,
                }
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn reinstall_version(version: String) -> Result<(), String> {
    let exclusive = crate::services::shared_storage::try_exclusive()?;
    tokio::spawn(async move {
        let exclusive = exclusive;
        info!("Reinstalando versión: {}", version);
        let shared_dir = PathManager::get().get_shared_dir();
        let remove_version = version.clone();
        tokio::task::spawn_blocking(move || {
            crate::services::version_installation::remove_version_dirs(&shared_dir, &remove_version)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

        drop(exclusive);
        crate::services::DownloadQueue::get()
            .enqueue(version.clone())
            .await;
        info!("Versión {} encolada para re-descarga", version);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
