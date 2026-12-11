use crate::services::discord_presence;
use tracing::info;

#[tauri::command]
pub async fn init_discord_presence() -> Result<(), String> {
    info!("Initializing Discord presence via command");
    discord_presence::init().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn shutdown_discord_presence() {
    info!("Shutting down Discord presence via command");
    discord_presence::shutdown().await;
}

#[tauri::command]
pub async fn set_discord_presence_strings(playing: String, idle: String) {
    discord_presence::set_strings(playing, idle).await;
}
