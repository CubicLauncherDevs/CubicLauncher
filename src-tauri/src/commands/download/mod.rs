mod catalog;
mod common;
mod fabric;
mod forge;
mod neoforge;
mod quilt;
mod vanilla;

use crate::services::DownloadState;

pub use catalog::LoaderVersionCatalog;
pub use common::{
    FabricGameVersion, ForgeGameVersion, LoaderVersion, MinecraftVersion, NeoForgeGameVersion,
};

#[tauri::command]
pub async fn add_to_queue(version: String) {
    vanilla::add_to_queue(version).await
}

#[tauri::command]
pub async fn get_available_versions() -> Result<Vec<MinecraftVersion>, String> {
    vanilla::get_available_versions().await
}

#[tauri::command]
pub async fn get_fabric_versions() -> Result<Vec<FabricGameVersion>, String> {
    fabric::get_fabric_versions().await
}

#[tauri::command]
pub async fn download_fabric(
    game_version: String,
    loader_version: Option<String>,
) -> Result<String, String> {
    fabric::download_fabric(game_version, loader_version).await
}

#[tauri::command]
pub async fn refresh_versions() -> Result<Vec<MinecraftVersion>, String> {
    vanilla::refresh_versions().await
}

#[tauri::command]
pub async fn get_download_queue() -> Vec<DownloadState> {
    vanilla::get_download_queue().await
}

#[tauri::command]
pub async fn get_forge_versions() -> Result<Vec<ForgeGameVersion>, String> {
    forge::get_forge_versions().await
}

#[tauri::command]
pub async fn refresh_forge_versions() -> Result<Vec<ForgeGameVersion>, String> {
    forge::refresh_forge_versions().await
}

#[tauri::command]
pub async fn get_neoforge_versions() -> Result<Vec<NeoForgeGameVersion>, String> {
    neoforge::get_neoforge_versions().await
}

#[tauri::command]
pub async fn refresh_neoforge_versions() -> Result<Vec<NeoForgeGameVersion>, String> {
    neoforge::refresh_neoforge_versions().await
}

#[tauri::command]
pub async fn download_neoforge(
    game_version: String,
    neoforge_version: String,
) -> Result<String, String> {
    neoforge::download_neoforge(game_version, neoforge_version).await
}

#[tauri::command]
pub async fn get_quilt_versions() -> Result<Vec<FabricGameVersion>, String> {
    quilt::get_quilt_versions().await
}

#[tauri::command]
pub async fn refresh_quilt_versions() -> Result<Vec<FabricGameVersion>, String> {
    quilt::refresh_quilt_versions().await
}

#[tauri::command]
pub async fn download_quilt(
    game_version: String,
    loader_version: Option<String>,
) -> Result<String, String> {
    quilt::download_quilt(game_version, loader_version).await
}

#[tauri::command]
pub async fn get_fabric_loader_versions(
    game_version: String,
) -> Result<Vec<LoaderVersion>, String> {
    fabric::get_fabric_loader_versions(game_version).await
}

#[tauri::command]
pub async fn get_quilt_loader_versions(game_version: String) -> Result<Vec<LoaderVersion>, String> {
    quilt::get_quilt_loader_versions(game_version).await
}

#[tauri::command]
pub async fn get_loader_version_catalog(
    loader: String,
    refresh: Option<bool>,
) -> Result<LoaderVersionCatalog, String> {
    catalog::get_loader_version_catalog(loader, refresh).await
}

#[cfg(test)]
pub(crate) use catalog::{build_version_catalog, catalog_version_cmp};
#[cfg(test)]
pub(crate) use common::{MANIFEST_CACHE_TTL_SECS, MinecraftManifest, manifest_timestamp};
#[cfg(test)]
pub(crate) use vanilla::load_manifest_versions;

#[cfg(test)]
#[path = "../../tests/commands/download.rs"]
mod tests;
