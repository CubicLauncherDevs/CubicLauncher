use crate::services::dependency_resolver::{
    DependencyRequest, DependencyResolutionResult, DependencySource, InstalledModRef,
};

#[tauri::command]
pub async fn resolve_mod_dependencies(
    requests: Vec<DependencyRequest>,
    loader: String,
    game_version: String,
    instance_id: Option<String>,
) -> Result<DependencyResolutionResult, String> {
    // Older frontends do not send the instance; the request still resolves, but
    // it cannot warn about the mods already installed.
    let installed = match instance_id {
        Some(id) => installed_mods(&id).await?,
        None => Vec::new(),
    };
    crate::services::dependency_resolver::resolve_dependencies(
        requests,
        loader,
        game_version,
        installed,
    )
    .await
}

async fn installed_mods(instance_id: &str) -> Result<Vec<InstalledModRef>, String> {
    let (_, mods) = crate::commands::instance::mods::list_instance_mods(instance_id, false).await?;
    Ok(mods
        .into_iter()
        .filter_map(|installed| {
            let source = match installed.source.as_str() {
                "modrinth" => DependencySource::Modrinth,
                "curseforge" => DependencySource::Curseforge,
                _ => return None,
            };
            Some(InstalledModRef {
                source,
                project_id: installed.project_id?,
                enabled: installed.enabled,
                filename: installed.filename,
                version: installed.version,
                version_id: installed.version_id,
            })
        })
        .collect())
}
