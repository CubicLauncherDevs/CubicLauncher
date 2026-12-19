use std::sync::Arc;

use gpui::RenderImage;

use super::instances::Instance;

pub const PAGE_SIZE: u32 = 20;
pub const MAX_CACHED_PAGES: usize = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketSource {
    Local,
    Modrinth,
    CurseForge,
}

impl MarketSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Modrinth => "modrinth",
            Self::CurseForge => "curseforge",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "modrinth" => Self::Modrinth,
            "curseforge" => Self::CurseForge,
            _ => Self::Local,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Local => "Local",
            Self::Modrinth => "Modrinth",
            Self::CurseForge => "CurseForge",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentType {
    Mods,
    Resourcepacks,
    Shaderpacks,
}

impl ContentType {
    pub fn parse(section: &str) -> Self {
        match section {
            "resources" | "resourcepacks" => Self::Resourcepacks,
            "shaderpacks" => Self::Shaderpacks,
            _ => Self::Mods,
        }
    }

    pub fn is_mods(self) -> bool {
        matches!(self, Self::Mods)
    }

    pub fn sub_dir(self) -> &'static str {
        match self {
            Self::Mods => "mods",
            Self::Resourcepacks => "resourcepacks",
            Self::Shaderpacks => "shaderpacks",
        }
    }

    pub fn project_type(self) -> &'static str {
        match self {
            Self::Mods => "mod",
            Self::Resourcepacks => "resourcepack",
            Self::Shaderpacks => "shader",
        }
    }

    pub fn curseforge_class_id(self) -> u32 {
        match self {
            Self::Mods => 6,
            Self::Resourcepacks => 12,
            Self::Shaderpacks => 6552,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ModDto {
    pub name: String,
    pub filename: String,
    pub version: Option<String>,
    pub description: Option<String>,
    pub authors: Option<Vec<String>>,
    pub icon_image: Option<Arc<RenderImage>>,
    pub icon_revision: Option<String>,
    pub enabled: bool,
    pub sha1: String,
    pub file_size: u64,
    pub source: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub slug: Option<String>,
    pub redistribution_allowed: bool,
    pub pack_name: Option<String>,
    pub pack_locked: bool,
    pub pack_modified: bool,
}

impl ModDto {
    pub fn source_kind(&self) -> MarketSource {
        MarketSource::parse(&self.source)
    }

    pub fn same_content(&self, other: &Self) -> bool {
        self.filename == other.filename
            && self.name == other.name
            && self.version == other.version
            && self.version_id == other.version_id
            && self.description == other.description
            && self.enabled == other.enabled
            && self.sha1 == other.sha1
            && self.file_size == other.file_size
            && self.source == other.source
            && self.project_id == other.project_id
            && self.slug == other.slug
            && self.icon_revision == other.icon_revision
            && self.pack_name == other.pack_name
            && self.pack_locked == other.pack_locked
            && self.pack_modified == other.pack_modified
            && self.authors == other.authors
    }
}

#[derive(Clone, Debug)]
pub struct MarketProject {
    pub id: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub icon_url: Option<String>,
    pub icon_image: Option<Arc<RenderImage>>,
    pub source: MarketSource,
    pub download_count: u64,
    pub slug: Option<String>,
    pub installed: Option<ModDto>,
    pub modrinth_project_id: Option<String>,
    pub modrinth_version_id: Option<String>,
    pub curseforge_project_id: Option<String>,
    pub curseforge_version_id: Option<String>,
    pub disabled: bool,
    pub has_remote_data: bool,
    pub redistribution_allowed: bool,
}

impl MarketProject {
    pub fn from_local_mod(md: ModDto) -> Self {
        let source = md.source_kind();
        let is_remote = source != MarketSource::Local;
        Self {
            id: format!("local-{}", md.filename),
            title: md.name.clone(),
            description: md.description.clone().unwrap_or_default(),
            author: md.authors.clone().unwrap_or_default().join(", "),
            icon_url: None,
            icon_image: md.icon_image.clone(),
            source,
            download_count: 0,
            slug: md.slug.clone(),
            modrinth_project_id: (source == MarketSource::Modrinth)
                .then(|| md.project_id.clone())
                .flatten(),
            modrinth_version_id: (source == MarketSource::Modrinth)
                .then(|| md.version_id.clone())
                .flatten(),
            curseforge_project_id: (source == MarketSource::CurseForge)
                .then(|| md.project_id.clone())
                .flatten(),
            curseforge_version_id: (source == MarketSource::CurseForge)
                .then(|| md.version_id.clone())
                .flatten(),
            disabled: !md.enabled,
            has_remote_data: is_remote,
            redistribution_allowed: md.redistribution_allowed,
            installed: Some(md),
        }
    }

    pub fn owner_source(&self) -> MarketSource {
        match self.source {
            MarketSource::CurseForge => MarketSource::CurseForge,
            _ => MarketSource::Modrinth,
        }
    }

    pub fn owner_project_id(&self) -> String {
        match self.source {
            MarketSource::CurseForge => self
                .curseforge_project_id
                .clone()
                .unwrap_or_else(|| self.id.clone()),
            MarketSource::Modrinth => self
                .modrinth_project_id
                .clone()
                .unwrap_or_else(|| self.id.clone()),
            MarketSource::Local => self.id.clone(),
        }
    }

    pub fn remote_project_id(&self) -> Option<String> {
        self.modrinth_project_id
            .clone()
            .or_else(|| self.curseforge_project_id.clone())
    }
}

#[derive(Clone, Debug, Default)]
pub struct MarketProjectFull {
    pub id: String,
    pub slug: Option<String>,
    pub title: String,
    pub description: String,
    pub body: Option<String>,
    pub icon_url: Option<String>,
    pub loaders: Vec<String>,
    pub categories: Vec<String>,
    pub client_side: Option<String>,
    pub server_side: Option<String>,
    pub issues_url: Option<String>,
    pub source_url: Option<String>,
    pub wiki_url: Option<String>,
    pub discord_url: Option<String>,
    pub website_url: Option<String>,
    pub license_id: Option<String>,
    pub license_name: Option<String>,
    pub license_url: Option<String>,
    pub allow_mod_distribution: bool,
    pub downloads: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarketDependency {
    pub project_id: String,
    pub version_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarketVersion {
    pub version_type: Option<String>,
    pub id: String,
    pub name: String,
    pub version_number: String,
    pub date_published: String,
    pub loaders: Vec<String>,
    pub game_versions: Vec<String>,
    pub is_installed: bool,
    pub primary_file_url: String,
    pub primary_file_name: String,
    pub primary_file_sha1: Option<String>,
    pub redistribution_allowed: bool,
    pub dependencies: Vec<MarketDependency>,
}

impl MarketVersion {
    pub fn is_compatible(&self, loader: &str, game_version: &str) -> bool {
        self.game_versions.iter().any(|v| v == game_version)
            && (loader.is_empty() || self.loaders.iter().any(|v| v.eq_ignore_ascii_case(loader)))
    }

    pub fn is_compatible_for(
        &self,
        content: ContentType,
        loader: &str,
        game_version: &str,
    ) -> bool {
        if !self.game_versions.iter().any(|v| v == game_version) {
            return false;
        }
        if content.is_mods() {
            self.loaders.iter().any(|v| v.eq_ignore_ascii_case(loader))
        } else {
            true
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketSort {
    Auto,
    Relevance,
    Downloads,
    Newest,
}

impl MarketSort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Relevance => "relevance",
            Self::Downloads => "downloads",
            Self::Newest => "newest",
        }
    }

    pub fn effective(self, query: &str) -> &'static str {
        match self {
            Self::Auto => {
                if query.trim().is_empty() {
                    "downloads"
                } else {
                    "relevance"
                }
            }
            other => other.as_str(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalSort {
    NameAsc,
    NameDesc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalSourceFilter {
    All,
    Modrinth,
    CurseForge,
    Local,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalStatusFilter {
    All,
    Enabled,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModOwnership {
    Own,
    Pack,
    All,
}

impl ModOwnership {
    pub fn label(self) -> &'static str {
        match self {
            Self::Own => "Propios",
            Self::Pack => "Pack",
            Self::All => "Todos",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarketFilters {
    pub source: MarketSource,
    pub query: String,
    pub loader: String,
    pub game_version: String,
    pub category: Option<String>,
    pub sort: MarketSort,
    pub local_sort: LocalSort,
    pub local_source: LocalSourceFilter,
    pub local_status: LocalStatusFilter,
    pub local_ownership: ModOwnership,
}

impl MarketFilters {
    pub fn new(loader: &str, game_version: &str) -> Self {
        Self {
            source: MarketSource::Modrinth,
            query: String::new(),
            loader: loader.to_lowercase(),
            game_version: game_version.to_string(),
            category: None,
            sort: MarketSort::Auto,
            local_sort: LocalSort::NameAsc,
            local_source: LocalSourceFilter::All,
            local_status: LocalStatusFilter::All,
            local_ownership: ModOwnership::Own,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DependencyKind {
    Required,
    Optional,
}

#[derive(Clone, Debug)]
pub struct ResolvedDependency {
    pub key: String,
    pub source: MarketSource,
    pub project_id: String,
    pub title: String,
    pub slug: Option<String>,
    pub icon_url: Option<String>,
    pub icon_image: Option<Arc<RenderImage>>,
    pub depth: usize,
    pub kind: DependencyKind,
    pub optional_ancestor: Option<String>,
    pub installed: bool,
    pub disabled_file: Option<String>,
    pub version: Option<MarketVersion>,
    pub pinned_mismatch: bool,
    pub error: Option<String>,
}

impl ResolvedDependency {
    pub fn selected(&self, optional_keys: &std::collections::HashSet<String>) -> bool {
        match self.kind {
            DependencyKind::Optional => optional_keys.contains(&self.key),
            DependencyKind::Required => self
                .optional_ancestor
                .as_ref()
                .is_none_or(|key| optional_keys.contains(key)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptOrigin {
    Quick,
    Detail,
}

#[derive(Clone, Debug)]
pub struct DependencyPrompt {
    pub project: MarketProject,
    pub version: MarketVersion,
    pub dependencies: Vec<ResolvedDependency>,
    pub origin: PromptOrigin,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DownloadInfo {
    pub source: Option<MarketSource>,
    pub url: String,
    pub filename: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub sha1: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ReplaceModRequest {
    pub filename: String,
    pub expected_sha1: String,
    pub source: String,
    pub project_id: String,
    pub version_id: String,
}

#[derive(Clone, Debug, Default)]
pub struct LocalOperationReport {
    pub total: usize,
    pub completed: usize,
    pub succeeded: usize,
    pub failures: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct ModUpdateReport {
    pub total: usize,
    pub completed: usize,
    pub updated: usize,
    pub current: usize,
    pub skipped: usize,
    pub cancelled: bool,
    pub current_file: Option<String>,
    pub phase: Option<UpdatePhase>,
    pub failures: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdatePhase {
    Checking,
    Updating,
}

#[derive(Clone, Debug)]
pub struct HashVersionInfo {
    pub id: String,
    pub project_id: String,
}

#[derive(Clone, Debug)]
pub struct ResolvedFile {
    pub filename: String,
    pub url: String,
    pub sha1: String,
    pub size: Option<u64>,
}

pub fn parse_instance_version(instance: &Instance) -> (String, String) {
    let version = instance.version.as_str();
    let lower = version.to_lowercase();
    if lower.starts_with("fabric-loader-") {
        let game = version.rsplit('-').next().unwrap_or(version);
        return ("fabric".to_string(), game.to_string());
    }
    if lower.starts_with("quilt-loader-") {
        let game = version.rsplit('-').next().unwrap_or(version);
        return ("quilt".to_string(), game.to_string());
    }
    if let Some(index) = lower.find("-forge-") {
        return ("forge".to_string(), version[..index].to_string());
    }
    if let Some(index) = lower.find("-neoforge-") {
        return ("neoforge".to_string(), version[..index].to_string());
    }
    if let Some(index) = lower.find("-optifine_") {
        let before = &version[..index];
        let trimmed = before
            .strip_prefix("Minecraft ")
            .or_else(|| before.strip_prefix("minecraft "))
            .unwrap_or(before);
        return ("optifine".to_string(), trimmed.to_string());
    }
    (instance.loader.to_lowercase(), version.to_string())
}

pub const MARKET_CATEGORIES: [&str; 10] = [
    "adventure",
    "magic",
    "utility",
    "optimization",
    "equipment",
    "worldgen",
    "food",
    "library",
    "decoration",
    "storage",
];

pub fn category_label(category: &str) -> String {
    match category {
        "adventure" => "Aventura",
        "magic" => "Magia",
        "utility" => "Utilidades",
        "optimization" => "Optimización",
        "equipment" => "Equipamiento",
        "worldgen" => "Generación de mundos",
        "food" => "Comida",
        "library" => "Bibliotecas",
        "decoration" => "Decoración",
        "storage" => "Almacenamiento",
        other => other,
    }
    .to_string()
}

pub fn curseforge_category_id(category: &str) -> Option<u32> {
    match category {
        "adventure" => Some(422),
        "magic" => Some(419),
        "utility" => Some(5191),
        "optimization" => Some(6814),
        "equipment" => Some(434),
        "worldgen" => Some(406),
        "food" => Some(436),
        "library" => Some(421),
        "decoration" => Some(424),
        "storage" => Some(420),
        _ => None,
    }
}

pub fn normalize_curseforge_loader(value: &str) -> String {
    let lower = value.to_lowercase();
    let lower = lower
        .strip_prefix("modloader-")
        .or_else(|| lower.strip_prefix("modloader_"))
        .or_else(|| lower.strip_prefix("modloader"))
        .unwrap_or(&lower);
    if lower.contains("neoforge") {
        "neoforge".to_string()
    } else if lower.contains("forge") {
        "forge".to_string()
    } else if lower.contains("fabric") {
        "fabric".to_string()
    } else if lower.contains("quilt") {
        "quilt".to_string()
    } else {
        lower.replace(['-', '_'], "")
    }
}

pub fn mod_name_stem(value: &str) -> String {
    let lower = value.to_lowercase();
    let name = lower.strip_suffix(".disabled").unwrap_or(&lower);
    let name = name
        .strip_suffix(".jar")
        .or_else(|| name.strip_suffix(".zip"))
        .unwrap_or(name);
    let without_version = match name.find(|c: char| c.is_ascii_digit()) {
        Some(index) => {
            let prefix = &name[..index];
            prefix.trim_end_matches(['-', '_', '.', '+', ' '])
        }
        None => name,
    };
    let trimmed = without_version;
    let suffix = [
        "fabric",
        "forge",
        "neoforge",
        "quilt",
        "liteloader",
        "cauldron",
        "mc",
    ]
    .iter()
    .find_map(|loader| {
        trimmed
            .strip_suffix(loader)
            .map(|rest| rest.trim_end_matches(['-', '_', '.', '+', ' ']))
    })
    .unwrap_or(trimmed);
    project_alias(suffix)
}

pub fn project_alias(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

pub fn file_alias(value: &str) -> String {
    let lower = value.to_lowercase();
    project_alias(lower.strip_suffix(".disabled").unwrap_or(&lower))
}
