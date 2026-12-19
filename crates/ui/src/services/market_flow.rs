use std::collections::HashSet;

use super::market_api;
use super::market_deps;
use super::market_mods;
use super::market_types::*;

const PROTECTED: &str = "Este mod está protegido. Desbloquea el pack para modificarlo.";
const INSTANCE_BUSY: &str = "La instancia se está ejecutando";
const NO_COMPATIBLE: &str =
    "No hay una versión compatible con el Minecraft y el loader de esta instancia.";
const NO_REDISTRIBUTION: &str = "El autor de este mod no permite descargarlo desde otro launcher. Descarganlo desde CurseForge e importalo con «Añadir archivos».";
const INCOMPATIBLE: &str =
    "Esta versión no es compatible con el Minecraft y el loader de la instancia.";
const BUSY: &str = "Esperá a que termine la operación de mods en curso.";
const MISSING_TARGET: &str = "La selección no incluye una versión válida del mod.";
const UNIDENTIFIED: &str = "Este archivo todavía no está vinculado a Modrinth o CurseForge. No se pueden consultar sus versiones.";

fn no_download(name: &str) -> String {
    format!("No se pudo obtener la descarga de {name}.")
}

fn file_exists(name: &str) -> String {
    format!("Ya existe {name}. Actualizá la lista o revisá las versiones instaladas.")
}

pub struct PreparedInstall {
    pub queue: Vec<DownloadInfo>,
    pub mods: Vec<ModDto>,
}

pub enum QuickPlan {
    AlreadyInstalled,
    Ready {
        version: MarketVersion,
        queue: Vec<DownloadInfo>,
    },
    Prompt {
        version: MarketVersion,
        queue: Vec<DownloadInfo>,
        dependencies: Vec<ResolvedDependency>,
    },
}

pub fn instance_busy_message() -> &'static str {
    INSTANCE_BUSY
}

pub fn busy_message() -> &'static str {
    BUSY
}

pub fn unidentified_message() -> &'static str {
    UNIDENTIFIED
}

pub fn incompatible_message() -> &'static str {
    INCOMPATIBLE
}

pub fn protected_message() -> &'static str {
    PROTECTED
}

async fn local_mods(instance_path: &str, content_type: ContentType) -> Result<Vec<ModDto>, String> {
    if content_type.is_mods() {
        market_mods::list_local(instance_path, content_type).await
    } else {
        Ok(Vec::new())
    }
}

pub async fn prepare_install(
    instance_path: &str,
    content_type: ContentType,
    loader: &str,
    game_version: &str,
    project: &MarketProject,
    version: &MarketVersion,
) -> Result<PreparedInstall, String> {
    let mods = local_mods(instance_path, content_type).await?;
    prepare_install_with_mods(content_type, loader, game_version, project, version, mods)
}

fn prepare_install_with_mods(
    content_type: ContentType,
    loader: &str,
    game_version: &str,
    project: &MarketProject,
    version: &MarketVersion,
    mods: Vec<ModDto>,
) -> Result<PreparedInstall, String> {
    if content_type.is_mods()
        && let Some(installed) = project.installed.as_ref()
    {
        if installed.pack_name.is_some() || market_deps::is_pack_protected(Some(installed)) {
            return Err(PROTECTED.to_string());
        }
        if !version.is_compatible_for(content_type, loader, game_version) {
            return Err(INCOMPATIBLE.to_string());
        }
    }
    if project.installed.is_none() && !version.redistribution_allowed {
        return Err(NO_REDISTRIBUTION.to_string());
    }
    let source = match project.source {
        MarketSource::CurseForge => MarketSource::CurseForge,
        MarketSource::Modrinth => MarketSource::Modrinth,
        MarketSource::Local => return Err(UNIDENTIFIED.to_string()),
    };
    let project_id = project.owner_project_id();
    if content_type.is_mods()
        && (market_deps::is_pack_protected(project.installed.as_ref())
            || market_deps::targets_protected_mod(
                &mods,
                &version.primary_file_name,
                Some(project_id.as_str()),
            ))
    {
        return Err(PROTECTED.to_string());
    }
    let mut url = version.primary_file_url.clone();
    if url.is_empty() && source == MarketSource::CurseForge {
        let file_id: u64 = version
            .id
            .parse()
            .map_err(|_| no_download(&project.title))?;
        url = market_api::curseforge_cdn_url(file_id, &version.primary_file_name);
    }
    if url.is_empty() || version.primary_file_name.is_empty() {
        return Err(no_download(&project.title));
    }
    let file = DownloadInfo {
        source: Some(source),
        url,
        filename: version.primary_file_name.clone(),
        project_id: Some(project_id.clone()),
        version_id: Some(version.id.clone()),
        sha1: version.primary_file_sha1.clone(),
    };
    let queue = if content_type.is_mods() {
        market_deps::download_queue(source, &project_id, &project.title, &file, &mods)?
    } else {
        vec![file]
    };
    Ok(PreparedInstall { queue, mods })
}

pub async fn plan_quick(
    instance_path: &str,
    content_type: ContentType,
    loader: &str,
    game_version: &str,
    project: &MarketProject,
) -> Result<QuickPlan, String> {
    let mods = local_mods(instance_path, content_type).await?;
    let project_id = project.owner_project_id();
    if content_type.is_mods()
        && mods.iter().any(|item| {
            item.source == project.source.as_str()
                && item.project_id.as_deref() == Some(project_id.as_str())
        })
    {
        return Ok(QuickPlan::AlreadyInstalled);
    }
    let versions =
        market_api::get_market_versions(project, content_type, loader, game_version).await?;
    let version_loader = if content_type.is_mods() { loader } else { "" };
    let version = market_deps::pick_preferred_version(&versions, version_loader, game_version)
        .ok_or_else(|| NO_COMPATIBLE.to_string())?;
    let prepared =
        prepare_install_with_mods(content_type, loader, game_version, project, &version, mods)?;
    let dependencies = if content_type.is_mods() {
        market_deps::resolve_mod_dependencies(
            project,
            &version,
            loader,
            game_version,
            &prepared.mods,
        )
        .await?
    } else {
        Vec::new()
    };
    if content_type.is_mods() && market_deps::needs_dependency_prompt(&dependencies) {
        Ok(QuickPlan::Prompt {
            version,
            queue: prepared.queue,
            dependencies,
        })
    } else {
        Ok(QuickPlan::Ready {
            version,
            queue: prepared.queue,
        })
    }
}

pub async fn plan_prompt(
    instance_path: &str,
    content_type: ContentType,
    loader: &str,
    game_version: &str,
    prompt: &DependencyPrompt,
    selected_optional: &HashSet<String>,
) -> Result<(PreparedInstall, Vec<DownloadInfo>), String> {
    if content_type.is_mods()
        && market_deps::has_blocked_dependency(&prompt.dependencies, selected_optional)
    {
        return Err(
            "Falta una dependencia seleccionada. No se puede completar la instalación.".to_string(),
        );
    }
    let prepared = prepare_install(
        instance_path,
        content_type,
        loader,
        game_version,
        &prompt.project,
        &prompt.version,
    )
    .await?;
    let dependencies = if content_type.is_mods() {
        market_deps::selected_dependency_downloads(
            &prompt.dependencies,
            selected_optional,
            &prepared.mods,
        )?
    } else {
        Vec::new()
    };
    Ok((prepared, dependencies))
}

pub struct InstallTarget<'a> {
    pub instance_path: &'a str,
    pub content_type: ContentType,
    pub loader: &'a str,
    pub game_version: &'a str,
    pub project: &'a MarketProject,
    pub version: &'a MarketVersion,
}

pub async fn confirm_install(
    target: InstallTarget<'_>,
    queue: &[DownloadInfo],
    dependencies: &[DownloadInfo],
) -> Result<Option<String>, String> {
    let InstallTarget {
        instance_path,
        content_type,
        loader,
        game_version,
        project,
        version,
    } = target;
    if queue.is_empty() && dependencies.is_empty() {
        return Ok(None);
    }
    if content_type.is_mods()
        && let Some(previous) = project.installed.as_ref()
    {
        let mods = local_mods(instance_path, content_type).await?;
        let installed = mods
            .iter()
            .find(|item| item.filename == previous.filename)
            .or_else(|| {
                let project_id = project.owner_project_id();
                mods.iter().find(|item| {
                    item.source == project.source.as_str()
                        && item.project_id.as_deref() == Some(project_id.as_str())
                })
            })
            .cloned()
            .ok_or_else(|| "El mod original ya no existe".to_string())?;
        if installed.pack_name.is_some() || market_deps::is_pack_protected(Some(&installed)) {
            return Err(PROTECTED.to_string());
        }
        if market_deps::targets_protected_mod(
            &mods,
            &installed.filename,
            installed.project_id.as_deref(),
        ) {
            return Err(PROTECTED.to_string());
        }
        let source = match project.source {
            MarketSource::CurseForge => MarketSource::CurseForge,
            MarketSource::Modrinth => MarketSource::Modrinth,
            MarketSource::Local => return Err(UNIDENTIFIED.to_string()),
        };
        let project_id = installed
            .project_id
            .clone()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| MISSING_TARGET.to_string())?;
        if !version.is_compatible_for(content_type, loader, game_version) {
            return Err(INCOMPATIBLE.to_string());
        }
        if !dependencies.is_empty() {
            market_mods::download_files(instance_path, content_type, dependencies).await?;
        }
        let filename = market_mods::replace_mod(
            instance_path,
            &ReplaceModRequest {
                filename: installed.filename.clone(),
                expected_sha1: installed.sha1.clone(),
                source: source.as_str().to_string(),
                project_id,
                version_id: version.id.clone(),
            },
        )
        .await?;
        return Ok(Some(filename));
    }

    if content_type.is_mods() {
        let mods = local_mods(instance_path, content_type).await?;
        for entry in queue.iter().chain(dependencies.iter()) {
            if market_deps::targets_protected_mod(
                &mods,
                &entry.filename,
                entry.project_id.as_deref(),
            ) {
                return Err(PROTECTED.to_string());
            }
            let alias = file_alias(&entry.filename);
            let conflict = mods.iter().any(|item| {
                file_alias(&item.filename) == alias
                    && !(item.source_kind() == entry.source.unwrap_or(MarketSource::Local)
                        && item.project_id.as_deref() == entry.project_id.as_deref())
            });
            if conflict {
                return Err(file_exists(&entry.filename));
            }
        }
    }
    let mut files = Vec::with_capacity(queue.len() + dependencies.len());
    files.extend_from_slice(queue);
    files.extend_from_slice(dependencies);
    market_mods::download_files(instance_path, content_type, &files).await?;
    Ok(None)
}
