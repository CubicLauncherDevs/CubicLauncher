use super::launch::validate_uuid;
use crate::core::errors::{AppError, InstanceError};
use crate::services::shortcut::{
    ShortcutEntry, create_instance_shortcuts, delete_instance_shortcut as delete_shortcut,
    list_instance_shortcuts as list_shortcuts,
};
use crate::services::{InstanceManager, ShortcutTarget};

#[tauri::command]
pub async fn create_instance_shortcut(
    instance_id: String,
    targets: Vec<ShortcutTarget>,
) -> Result<Vec<String>, String> {
    validate_uuid(&instance_id)?;
    let Some(handle) = InstanceManager::get().get_handle(&instance_id).await else {
        return Err(AppError::Instance(InstanceError::NotFound).to_json());
    };
    create_instance_shortcuts(&handle, &targets)
        .await
        .map_err(|error| AppError::Instance(InstanceError::ShortcutFailed(error)).to_json())
}

#[tauri::command]
pub async fn list_instance_shortcuts(instance_id: String) -> Result<Vec<ShortcutEntry>, String> {
    validate_uuid(&instance_id)?;
    list_shortcuts(&instance_id)
        .await
        .map_err(|error| AppError::Instance(InstanceError::ShortcutFailed(error)).to_json())
}

#[tauri::command]
pub async fn delete_instance_shortcut(instance_id: String, path: String) -> Result<(), String> {
    validate_uuid(&instance_id)?;
    delete_shortcut(&instance_id, &path)
        .await
        .map_err(|error| AppError::Instance(InstanceError::ShortcutFailed(error)).to_json())
}
