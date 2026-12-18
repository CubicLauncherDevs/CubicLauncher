use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use super::market_api::{
    curseforge_cdn_url, get_curseforge_files, get_curseforge_project, get_modrinth_project,
    get_modrinth_versions, get_modrinth_versions_by_hashes,
};
use super::market_types::*;

const MAX_DEPENDENCY_DEPTH: usize = 8;
const MAX_DEPENDENCIES: usize = 100;
const NO_COMPATIBLE_VERSION: &str =
    "No hay una versión compatible con el Minecraft y el loader de esta instancia.";
const NO_REDISTRIBUTION: &str = "El autor de este mod no permite descargarlo desde otro launcher. Descarganlo desde CurseForge e importalo con «Añadir archivos».";

fn no_download(name: &str) -> String {
    format!("No se pudo obtener la descarga de {name}.")
}

fn file_exists(filename: &str) -> String {
    format!("Ya existe {filename}. Actualizá la lista o revisá las versiones instaladas.")
}

fn dependency_key(source: MarketSource, project_id: &str) -> String {
    format!("{}:{project_id}", source.as_str())
}

fn owner_source(project: &MarketProject) -> MarketSource {
    if project.source == MarketSource::CurseForge {
        MarketSource::CurseForge
    } else {
        MarketSource::Modrinth
    }
}

fn owner_project_id(project: &MarketProject, source: MarketSource) -> String {
    if source == MarketSource::CurseForge {
        project
            .curseforge_project_id
            .clone()
            .unwrap_or_else(|| project.id.clone())
    } else {
        project
            .modrinth_project_id
            .clone()
            .unwrap_or_else(|| project.id.clone())
    }
}

fn version_rank(version: &MarketVersion) -> u8 {
    match version.version_type.as_deref() {
        Some("beta") => 1,
        Some("alpha") => 2,
        _ => 0,
    }
}

fn sort_by_preference(mut versions: Vec<MarketVersion>) -> Vec<MarketVersion> {
    versions.sort_by(|a, b| {
        version_rank(a)
            .cmp(&version_rank(b))
            .then_with(|| b.date_published.cmp(&a.date_published))
    });
    versions
}

fn pick_version(
    versions: &[MarketVersion],
    installed_version_id: Option<&str>,
    pinned_version_id: Option<&str>,
) -> Option<MarketVersion> {
    if let Some(installed) = installed_version_id
        && let Some(version) = versions.iter().find(|version| version.id == installed)
    {
        return Some(version.clone());
    }
    if let Some(pinned) = pinned_version_id
        && let Some(version) = versions.iter().find(|version| version.id == pinned)
    {
        return Some(version.clone());
    }
    sort_by_preference(versions.to_vec()).into_iter().next()
}

fn dependencies_of(version: &MarketVersion, include_optional: bool) -> Vec<MarketDependency> {
    let mut dependencies: Vec<MarketDependency> = version
        .dependencies
        .iter()
        .filter(|dependency| {
            !dependency.project_id.is_empty()
                && (dependency.dependency_type == "required"
                    || (include_optional && dependency.dependency_type == "optional"))
        })
        .cloned()
        .collect();
    dependencies.sort_by_key(|dependency| dependency.dependency_type == "optional");
    dependencies
}

fn pinned_mismatch(pinned_version_id: Option<&str>, versions: &[MarketVersion]) -> bool {
    pinned_version_id
        .filter(|id| !id.is_empty())
        .is_some_and(|pinned| !versions.iter().any(|version| version.id == pinned))
}

pub fn pick_preferred_version(
    versions: &[MarketVersion],
    loader: &str,
    game_version: &str,
) -> Option<MarketVersion> {
    let compatible = versions
        .iter()
        .filter(|version| version.is_compatible(loader, game_version))
        .cloned()
        .collect();
    sort_by_preference(compatible).into_iter().next()
}

fn matches_installed_dependency(
    mod_: &ModDto,
    source: MarketSource,
    project_id: &str,
    slug: Option<&str>,
    title: &str,
) -> bool {
    if mod_.source == source.as_str() && mod_.project_id.as_deref() == Some(project_id) {
        return true;
    }
    if let (Some(installed_slug), Some(dependency_slug)) = (mod_.slug.as_deref(), slug) {
        let installed_alias = project_alias(installed_slug);
        let dependency_alias = project_alias(dependency_slug);
        if !installed_alias.is_empty() && installed_alias == dependency_alias {
            return true;
        }
    }
    let installed_name = project_alias(&mod_.name);
    let dependency_name = project_alias(title);
    !installed_name.is_empty() && installed_name == dependency_name
}

fn preferred_match<'a>(matches: Vec<&'a ModDto>) -> Option<&'a ModDto> {
    matches
        .iter()
        .copied()
        .find(|mod_| mod_.enabled)
        .or_else(|| matches.first().copied())
}

fn find_installed_dependency<'a>(
    installed: &'a [ModDto],
    source: MarketSource,
    project_id: &str,
    slug: Option<&str>,
    title: &str,
    version: Option<&MarketVersion>,
) -> Option<&'a ModDto> {
    let matched = preferred_match(
        installed
            .iter()
            .filter(|mod_| matches_installed_dependency(mod_, source, project_id, slug, title))
            .collect(),
    );
    if matched.is_some() {
        return matched;
    }
    let Some(version) = version else {
        return None;
    };
    if let Some(sha1) = version
        .primary_file_sha1
        .as_deref()
        .filter(|sha1| !sha1.is_empty())
    {
        let by_hash = preferred_match(
            installed
                .iter()
                .filter(|mod_| mod_.sha1.eq_ignore_ascii_case(sha1))
                .collect(),
        );
        if by_hash.is_some() {
            return by_hash;
        }
    }
    if version.primary_file_name.is_empty() {
        return None;
    }
    let alias = file_alias(&version.primary_file_name);
    let by_file = preferred_match(
        installed
            .iter()
            .filter(|mod_| file_alias(&mod_.filename) == alias)
            .collect(),
    );
    if by_file.is_some() {
        return by_file;
    }
    let stem = mod_name_stem(&version.primary_file_name);
    if stem.len() < 4 {
        return None;
    }
    preferred_match(
        installed
            .iter()
            .filter(|mod_| mod_name_stem(&mod_.filename) == stem)
            .collect(),
    )
}

fn find_installed_by_version_hash<'m, 'v>(
    installed: &'m [ModDto],
    versions: &'v [MarketVersion],
) -> Option<(&'m ModDto, &'v MarketVersion)> {
    let mut matches: Vec<(&ModDto, &MarketVersion)> = Vec::new();
    for mod_ in installed {
        let sha1 = mod_.sha1.to_lowercase();
        if sha1.is_empty() {
            continue;
        }
        if let Some(version) = versions.iter().find(|candidate| {
            candidate
                .primary_file_sha1
                .as_deref()
                .is_some_and(|value| value.to_lowercase() == sha1)
        }) {
            matches.push((mod_, version));
        }
    }
    matches
        .iter()
        .copied()
        .find(|(mod_, _)| mod_.enabled)
        .or_else(|| matches.first().copied())
}

fn valid_sha1(value: &str) -> Option<String> {
    let hash = value.trim().to_lowercase();
    (hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit())).then_some(hash)
}

type HashToModrinthCache = Mutex<HashMap<String, Option<String>>>;
type CurseForgeToModrinthCache = Mutex<HashMap<String, String>>;

fn hash_to_modrinth_cache() -> &'static HashToModrinthCache {
    static CACHE: OnceLock<HashToModrinthCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn curseforge_to_modrinth_cache() -> &'static CurseForgeToModrinthCache {
    static CACHE: OnceLock<CurseForgeToModrinthCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

async fn lookup_hashes(hashes: &[String]) {
    let missing: Vec<String> = {
        let cache = hash_to_modrinth_cache()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut seen = HashSet::new();
        hashes
            .iter()
            .filter_map(|hash| valid_sha1(hash))
            .filter(|hash| !cache.contains_key(hash) && seen.insert(hash.clone()))
            .collect()
    };
    if missing.is_empty() {
        return;
    }
    let Ok(result) = get_modrinth_versions_by_hashes(&missing).await else {
        return;
    };
    let mut cache = hash_to_modrinth_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    for hash in missing {
        let project_id = result
            .get(&hash)
            .map(|info| info.project_id.clone())
            .filter(|project_id| !project_id.is_empty());
        cache.insert(hash, project_id);
    }
}

async fn curseforge_project_for_hashes(
    curseforge_project_id: &str,
    file_hashes: &[String],
) -> Option<String> {
    {
        let cache = curseforge_to_modrinth_cache()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(cached) = cache.get(curseforge_project_id) {
            return Some(cached.clone());
        }
    }
    let hashes: Vec<String> = file_hashes
        .iter()
        .filter_map(|hash| valid_sha1(hash))
        .take(20)
        .collect();
    lookup_hashes(&hashes).await;
    let found = {
        let cache = hash_to_modrinth_cache()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        hashes
            .iter()
            .find_map(|hash| cache.get(hash).and_then(|project_id| project_id.clone()))
    };
    if let Some(project_id) = found {
        let mut cache = curseforge_to_modrinth_cache()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        cache.insert(curseforge_project_id.to_string(), project_id.clone());
        return Some(project_id);
    }
    None
}

async fn find_cross_provider_installed<'a>(
    source: MarketSource,
    project_id: &str,
    file_hashes: &[String],
    installed: &'a [ModDto],
) -> Option<&'a ModDto> {
    let target_modrinth_id = if source == MarketSource::Modrinth {
        Some(project_id.to_string())
    } else {
        curseforge_project_for_hashes(project_id, file_hashes).await
    };
    let target_modrinth_id = target_modrinth_id?;
    let installed_hashes: Vec<String> = installed
        .iter()
        .filter(|mod_| mod_.source != "modrinth")
        .map(|mod_| mod_.sha1.clone())
        .collect();
    lookup_hashes(&installed_hashes).await;
    let matches: Vec<&ModDto> = {
        let cache = hash_to_modrinth_cache()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        installed
            .iter()
            .filter(|mod_| {
                if mod_.source == "modrinth" {
                    mod_.project_id.as_deref() == Some(target_modrinth_id.as_str())
                } else {
                    valid_sha1(&mod_.sha1).is_some_and(|hash| {
                        cache.get(&hash).and_then(|value| value.as_deref())
                            == Some(target_modrinth_id.as_str())
                    })
                }
            })
            .collect()
    };
    preferred_match(matches)
}

struct InstalledMatch<'a> {
    matched: Option<&'a ModDto>,
    enabled: Option<&'a ModDto>,
    disabled_file: Option<String>,
}

async fn match_installed<'a>(
    installed: &'a [ModDto],
    source: MarketSource,
    project_id: &str,
    slug: Option<&str>,
    title: &str,
    version: Option<&MarketVersion>,
    file_hashes: Option<&[String]>,
) -> InstalledMatch<'a> {
    let mut matched =
        find_installed_dependency(installed, source, project_id, slug, title, version);
    if !matched.is_some_and(|mod_| mod_.enabled) {
        let cross = find_cross_provider_installed(
            source,
            project_id,
            file_hashes.unwrap_or(&[]),
            installed,
        )
        .await;
        if cross.is_some_and(|mod_| mod_.enabled) || matched.is_none() {
            matched = cross.or(matched);
        }
    }
    let enabled = matched.filter(|mod_| mod_.enabled);
    let disabled_file = matched.and_then(|mod_| (!mod_.enabled).then(|| mod_.filename.clone()));
    InstalledMatch {
        matched,
        enabled,
        disabled_file,
    }
}

#[derive(Clone)]
struct QueuedDependency {
    dependency: MarketDependency,
    source: MarketSource,
    depth: usize,
    kind: DependencyKind,
    optional_ancestor: Option<String>,
}

async fn resolve_modrinth_dependency(
    item: &QueuedDependency,
    loader: &str,
    game_version: &str,
    installed: &[ModDto],
) -> Result<ResolvedDependency, String> {
    let project_id = item.dependency.project_id.clone();
    let (full_result, versions_result) = tokio::join!(
        get_modrinth_project(&project_id),
        get_modrinth_versions(&project_id, loader, game_version, None, None)
    );
    let full = full_result.ok();
    let versions = versions_result?;
    let title = full
        .as_ref()
        .and_then(|project| (!project.title.trim().is_empty()).then(|| project.title.clone()))
        .unwrap_or_else(|| format!("Modrinth {project_id}"));
    let slug = full
        .as_ref()
        .and_then(|project| project.slug.clone())
        .filter(|slug| !slug.is_empty());
    let icon_url = full.as_ref().and_then(|project| project.icon_url.clone());
    let mapped: Vec<MarketVersion> = versions
        .into_iter()
        .filter(|version| version.is_compatible(loader, game_version))
        .collect();
    let identity_installed = preferred_match(
        installed
            .iter()
            .filter(|mod_| {
                matches_installed_dependency(
                    mod_,
                    item.source,
                    &project_id,
                    slug.as_deref(),
                    &title,
                )
            })
            .collect(),
    );
    let hash_match = find_installed_by_version_hash(installed, &mapped);
    let mut installed_mod = identity_installed;
    if installed_mod.is_none()
        && let Some((mod_, _)) = hash_match
    {
        installed_mod = Some(mod_);
    }
    let installed_version_id = hash_match
        .map(|(_, version)| version.id.as_str())
        .or_else(|| installed_mod.and_then(|mod_| mod_.version_id.as_deref()));
    let pinned = item
        .dependency
        .version_id
        .as_deref()
        .filter(|id| !id.is_empty());
    let version = pick_version(&mapped, installed_version_id, pinned);
    let matched = match_installed(
        installed,
        item.source,
        &project_id,
        slug.as_deref(),
        &title,
        version.as_ref(),
        None,
    )
    .await;
    let error = version.is_none().then(|| NO_COMPATIBLE_VERSION.to_string());
    Ok(ResolvedDependency {
        key: dependency_key(item.source, &project_id),
        source: item.source,
        project_id,
        title,
        slug,
        icon_url,
        icon_image: None,
        depth: item.depth,
        kind: item.kind,
        optional_ancestor: item.optional_ancestor.clone(),
        installed: matched.enabled.is_some(),
        disabled_file: matched.disabled_file,
        version,
        pinned_mismatch: pinned_mismatch(pinned, &mapped),
        error,
    })
}

async fn resolve_curseforge_dependency(
    item: &QueuedDependency,
    loader: &str,
    game_version: &str,
    installed: &[ModDto],
) -> Result<ResolvedDependency, String> {
    let project_id = item.dependency.project_id.clone();
    if project_id.parse::<u64>().is_err() {
        let title = format!("CurseForge {project_id}");
        let matched = preferred_match(
            installed
                .iter()
                .filter(|mod_| {
                    matches_installed_dependency(mod_, item.source, &project_id, None, &title)
                })
                .collect(),
        );
        return Ok(ResolvedDependency {
            key: dependency_key(item.source, &project_id),
            source: item.source,
            project_id,
            title,
            slug: None,
            icon_url: None,
            icon_image: None,
            depth: item.depth,
            kind: item.kind,
            optional_ancestor: item.optional_ancestor.clone(),
            installed: matched.is_some_and(|mod_| mod_.enabled),
            disabled_file: matched.and_then(|mod_| (!mod_.enabled).then(|| mod_.filename.clone())),
            version: None,
            pinned_mismatch: false,
            error: Some(NO_COMPATIBLE_VERSION.to_string()),
        });
    }
    let (full_result, files_result) = tokio::join!(
        get_curseforge_project(&project_id),
        get_curseforge_files(&project_id, loader, game_version, None, None, true)
    );
    let full = full_result.ok();
    let files = files_result?;
    let title = full
        .as_ref()
        .and_then(|project| (!project.title.trim().is_empty()).then(|| project.title.clone()))
        .unwrap_or_else(|| format!("CurseForge {project_id}"));
    let slug = full
        .as_ref()
        .and_then(|project| project.slug.clone())
        .filter(|slug| !slug.is_empty());
    let icon_url = full.as_ref().and_then(|project| project.icon_url.clone());
    let distribution_allowed = full
        .as_ref()
        .map(|project| project.allow_mod_distribution)
        .unwrap_or(true);
    let file_hashes: Vec<String> = files
        .iter()
        .filter_map(|version| version.primary_file_sha1.clone())
        .collect();
    let mapped: Vec<MarketVersion> = files
        .into_iter()
        .map(|mut version| {
            version.redistribution_allowed = distribution_allowed;
            version
        })
        .filter(|version| version.is_compatible(loader, game_version))
        .collect();
    let identity_installed = preferred_match(
        installed
            .iter()
            .filter(|mod_| {
                matches_installed_dependency(
                    mod_,
                    item.source,
                    &project_id,
                    slug.as_deref(),
                    &title,
                )
            })
            .collect(),
    );
    let hash_match = find_installed_by_version_hash(installed, &mapped);
    let mut installed_mod = identity_installed;
    if installed_mod.is_none()
        && let Some((mod_, _)) = hash_match
    {
        installed_mod = Some(mod_);
    }
    let installed_version_id = hash_match
        .map(|(_, version)| version.id.as_str())
        .or_else(|| installed_mod.and_then(|mod_| mod_.version_id.as_deref()));
    let pinned = item
        .dependency
        .version_id
        .as_deref()
        .filter(|id| !id.is_empty());
    let version = pick_version(&mapped, installed_version_id, pinned);
    let matched = match_installed(
        installed,
        item.source,
        &project_id,
        slug.as_deref(),
        &title,
        version.as_ref(),
        Some(&file_hashes),
    )
    .await;
    let error = if version.is_none() {
        Some(NO_COMPATIBLE_VERSION.to_string())
    } else if matched.enabled.is_none() && matched.matched.is_none() && !distribution_allowed {
        Some(NO_REDISTRIBUTION.to_string())
    } else {
        None
    };
    Ok(ResolvedDependency {
        key: dependency_key(item.source, &project_id),
        source: item.source,
        project_id,
        title,
        slug,
        icon_url,
        icon_image: None,
        depth: item.depth,
        kind: item.kind,
        optional_ancestor: item.optional_ancestor.clone(),
        installed: matched.enabled.is_some(),
        disabled_file: matched.disabled_file,
        version,
        pinned_mismatch: pinned_mismatch(pinned, &mapped),
        error,
    })
}

async fn resolve_dependency(
    item: &QueuedDependency,
    loader: &str,
    game_version: &str,
    installed: &[ModDto],
) -> ResolvedDependency {
    let result = if item.source == MarketSource::CurseForge {
        resolve_curseforge_dependency(item, loader, game_version, installed).await
    } else {
        resolve_modrinth_dependency(item, loader, game_version, installed).await
    };
    match result {
        Ok(dependency) => dependency,
        Err(cause) => {
            let label = if item.source == MarketSource::CurseForge {
                "CurseForge"
            } else {
                "Modrinth"
            };
            let title = format!("{label} {}", item.dependency.project_id);
            let matched = preferred_match(
                installed
                    .iter()
                    .filter(|mod_| {
                        matches_installed_dependency(
                            mod_,
                            item.source,
                            &item.dependency.project_id,
                            None,
                            &title,
                        )
                    })
                    .collect(),
            );
            ResolvedDependency {
                key: dependency_key(item.source, &item.dependency.project_id),
                source: item.source,
                project_id: item.dependency.project_id.clone(),
                title,
                slug: None,
                icon_url: None,
                icon_image: None,
                depth: item.depth,
                kind: item.kind,
                optional_ancestor: item.optional_ancestor.clone(),
                installed: matched.is_some_and(|mod_| mod_.enabled),
                disabled_file: matched
                    .and_then(|mod_| (!mod_.enabled).then(|| mod_.filename.clone())),
                version: None,
                pinned_mismatch: false,
                error: Some(cause),
            }
        }
    }
}

pub async fn resolve_mod_dependencies(
    project: &MarketProject,
    version: &MarketVersion,
    loader: &str,
    game_version: &str,
    installed: &[ModDto],
) -> Result<Vec<ResolvedDependency>, String> {
    let root_source = owner_source(project);
    let root_key = dependency_key(root_source, &owner_project_id(project, root_source));
    let mut seen = HashSet::new();
    seen.insert(root_key);
    let mut seen_aliases = HashSet::new();
    let mut seen_stems = HashSet::new();
    let root_alias = project_alias(project.slug.as_deref().unwrap_or(&project.title));
    if !root_alias.is_empty() {
        seen_aliases.insert(root_alias);
    }
    let root_stem = mod_name_stem(&version.primary_file_name);
    if root_stem.len() >= 4 {
        seen_stems.insert(root_stem);
    }
    let mut result = Vec::new();
    let mut frontier: Vec<QueuedDependency> = dependencies_of(version, true)
        .into_iter()
        .map(|dependency| QueuedDependency {
            kind: if dependency.dependency_type == "optional" {
                DependencyKind::Optional
            } else {
                DependencyKind::Required
            },
            dependency,
            source: root_source,
            depth: 1,
            optional_ancestor: None,
        })
        .collect();

    while !frontier.is_empty() && result.len() < MAX_DEPENDENCIES {
        let mut batch = Vec::new();
        for item in frontier.drain(..) {
            let key = dependency_key(item.source, &item.dependency.project_id);
            if seen.contains(&key) {
                continue;
            }
            seen.insert(key);
            batch.push(item);
        }
        if batch.is_empty() {
            break;
        }
        let mut resolved = Vec::with_capacity(batch.len());
        for item in &batch {
            resolved.push(resolve_dependency(item, loader, game_version, installed).await);
        }
        for dependency in resolved {
            let alias = project_alias(dependency.slug.as_deref().unwrap_or(&dependency.title));
            if !alias.is_empty() {
                if seen_aliases.contains(&alias) {
                    continue;
                }
                seen_aliases.insert(alias);
            }
            let stem = dependency
                .version
                .as_ref()
                .map(|version| mod_name_stem(&version.primary_file_name))
                .unwrap_or_default();
            if stem.len() >= 4 {
                if seen_stems.contains(&stem) {
                    continue;
                }
                seen_stems.insert(stem);
            }
            let nested = dependency
                .version
                .as_ref()
                .map(|version| dependencies_of(version, false))
                .unwrap_or_default();
            let depth = dependency.depth;
            let source = dependency.source;
            let optional_ancestor = dependency.optional_ancestor.clone().or_else(|| {
                (dependency.kind == DependencyKind::Optional).then(|| dependency.key.clone())
            });
            result.push(dependency);
            if depth >= MAX_DEPENDENCY_DEPTH {
                continue;
            }
            for nested_dependency in nested {
                frontier.push(QueuedDependency {
                    dependency: nested_dependency,
                    source,
                    depth: depth + 1,
                    kind: DependencyKind::Required,
                    optional_ancestor: optional_ancestor.clone(),
                });
            }
        }
    }
    Ok(result)
}

pub fn needs_dependency_prompt(dependencies: &[ResolvedDependency]) -> bool {
    dependencies.iter().any(|dependency| !dependency.installed)
}

pub fn is_dependency_selected(
    dependency: &ResolvedDependency,
    selected_optional: &HashSet<String>,
) -> bool {
    dependency.selected(selected_optional)
}

pub fn selected_missing_dependencies(
    dependencies: &[ResolvedDependency],
    selected_optional: &HashSet<String>,
) -> Vec<ResolvedDependency> {
    dependencies
        .iter()
        .filter(|dependency| {
            is_dependency_selected(dependency, selected_optional)
                && !dependency.installed
                && dependency.disabled_file.is_none()
                && dependency.version.is_some()
                && dependency.error.is_none()
        })
        .cloned()
        .collect()
}

pub fn has_blocked_dependency(
    dependencies: &[ResolvedDependency],
    selected_optional: &HashSet<String>,
) -> bool {
    dependencies.iter().any(|dependency| {
        is_dependency_selected(dependency, selected_optional)
            && !dependency.installed
            && (dependency.version.is_none()
                || dependency.error.is_some()
                || dependency.disabled_file.is_some())
    })
}

pub type DownloadQueueEntry = (MarketSource, String, String, Option<String>, DownloadInfo);

pub fn merge_download_queue(
    entries: &[DownloadQueueEntry],
    installed: &[ModDto],
) -> Result<Vec<DownloadInfo>, String> {
    let mut queue = Vec::new();
    let mut filenames: HashMap<String, String> = HashMap::new();
    let mut projects: HashSet<String> = HashSet::new();
    let mut stems: HashMap<String, String> = HashMap::new();

    for (source, project_id, _project_title, _icon_url, file) in entries {
        let filename = file_alias(&file.filename);
        let project_key = format!("{}:{project_id}", source.as_str());
        if projects.contains(&project_key) {
            continue;
        }
        let stem = mod_name_stem(&file.filename);
        if stem.len() >= 4 {
            if let Some(stem_project) = stems.get(&stem)
                && stem_project != &project_key
            {
                continue;
            }
            stems.insert(stem, project_key.clone());
        }
        let conflict = installed.iter().any(|mod_| {
            file_alias(&mod_.filename) == filename
                && !(mod_.source == source.as_str()
                    && mod_.project_id.as_deref() == Some(project_id.as_str()))
        });
        let queued_project = filenames.get(&filename);
        if conflict || queued_project.is_some_and(|queued| queued != &project_key) {
            return Err(file_exists(&file.filename));
        }
        projects.insert(project_key.clone());
        filenames.insert(filename, project_key);
        let mut download = file.clone();
        download.source = Some(*source);
        download.project_id = Some(project_id.clone());
        queue.push(download);
    }
    Ok(queue)
}

pub fn download_queue(
    source: MarketSource,
    project_id: &str,
    project_title: &str,
    file: &DownloadInfo,
    installed: &[ModDto],
) -> Result<Vec<DownloadInfo>, String> {
    merge_download_queue(
        &[(
            source,
            project_id.to_string(),
            project_title.to_string(),
            None,
            file.clone(),
        )],
        installed,
    )
}

pub fn can_update_own_mod(md: &ModDto) -> bool {
    md.pack_name.is_none()
        && !md.pack_locked
        && md
            .project_id
            .as_deref()
            .is_some_and(|project_id| !project_id.is_empty())
        && !md.sha1.is_empty()
        && matches!(md.source.as_str(), "modrinth" | "curseforge")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    Skipped,
    Current,
    Update,
}

pub fn latest_mod_update(
    versions: &[MarketVersion],
    loader: &str,
    game_version: &str,
) -> (UpdateStatus, Option<MarketVersion>) {
    let loader_lower = loader.to_lowercase();
    let compatible: Vec<&MarketVersion> = versions
        .iter()
        .filter(|version| {
            version
                .game_versions
                .iter()
                .any(|value| value == game_version)
                && version
                    .loaders
                    .iter()
                    .any(|value| value.to_lowercase() == loader_lower)
        })
        .collect();
    let current = compatible
        .iter()
        .copied()
        .find(|version| version.is_installed);
    let current_type = current.and_then(|version| version.version_type.as_deref());
    let mut candidates: Vec<&MarketVersion> = compatible
        .iter()
        .copied()
        .filter(|version| {
            version.version_type.is_none()
                || version.version_type.as_deref() == Some("release")
                || version.version_type.as_deref() == current_type
        })
        .collect();
    candidates.sort_by(|a, b| b.date_published.cmp(&a.date_published));
    let Some(latest) = candidates.first().copied() else {
        return (UpdateStatus::Skipped, None);
    };
    if latest.is_installed
        || current.is_some_and(|current| {
            latest.date_published.as_str() <= current.date_published.as_str()
        })
    {
        return (UpdateStatus::Current, None);
    }
    (UpdateStatus::Update, Some(latest.clone()))
}

pub fn is_pack_protected(md: Option<&ModDto>) -> bool {
    md.is_some_and(|mod_| mod_.pack_locked)
}

pub fn matches_mod_ownership(md: Option<&ModDto>, filter: ModOwnership) -> bool {
    match filter {
        ModOwnership::All => true,
        ModOwnership::Pack => md.is_some_and(|mod_| mod_.pack_name.is_some()),
        ModOwnership::Own => {
            md.is_none_or(|mod_| mod_.pack_name.is_none()) && !is_pack_protected(md)
        }
    }
}

fn strip_disabled_suffix(filename: &str) -> &str {
    if filename.len() >= ".disabled".len()
        && filename
            .get(filename.len() - ".disabled".len()..)
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(".disabled"))
    {
        &filename[..filename.len() - ".disabled".len()]
    } else {
        filename
    }
}

pub fn targets_protected_mod(mods: &[ModDto], filename: &str, project_id: Option<&str>) -> bool {
    let normalized = strip_disabled_suffix(filename);
    mods.iter().any(|mod_| {
        is_pack_protected(Some(mod_))
            && (strip_disabled_suffix(&mod_.filename) == normalized
                || project_id
                    .filter(|project_id| !project_id.is_empty())
                    .is_some_and(|project_id| mod_.project_id.as_deref() == Some(project_id)))
    })
}

pub fn selected_dependency_downloads(
    dependencies: &[ResolvedDependency],
    selected_optional: &HashSet<String>,
    installed: &[ModDto],
) -> Result<Vec<DownloadInfo>, String> {
    let missing = selected_missing_dependencies(dependencies, selected_optional);
    let mut entries: Vec<DownloadQueueEntry> = Vec::new();
    for dependency in missing {
        let Some(version) = dependency.version.as_ref() else {
            continue;
        };
        if find_installed_dependency(
            installed,
            dependency.source,
            &dependency.project_id,
            dependency.slug.as_deref(),
            &dependency.title,
            Some(version),
        )
        .is_some()
        {
            continue;
        }
        let filename = version.primary_file_name.trim().to_string();
        if filename.is_empty() {
            return Err(no_download(&dependency.title));
        }
        let url = if version.primary_file_url.trim().is_empty() {
            if dependency.source == MarketSource::CurseForge {
                let file_id: u64 = version
                    .id
                    .parse()
                    .map_err(|_| no_download(&dependency.title))?;
                curseforge_cdn_url(file_id, &filename)
            } else {
                return Err(no_download(&dependency.title));
            }
        } else {
            version.primary_file_url.clone()
        };
        let file = DownloadInfo {
            source: Some(dependency.source),
            url,
            filename,
            project_id: Some(dependency.project_id.clone()),
            version_id: Some(version.id.clone()),
            sha1: version.primary_file_sha1.clone(),
        };
        entries.push((
            dependency.source,
            dependency.project_id.clone(),
            dependency.title.clone(),
            None,
            file,
        ));
    }
    merge_download_queue(&entries, installed)
}
