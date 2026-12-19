use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use gpui::{Entity, RenderImage};

use crate::components::input::TextInput;
use crate::components::select::Select;
use crate::services::market_types::*;

pub use super::catalog::MarketView;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickStatus {
    Preparing,
    Installing,
    Error,
}

#[derive(Clone, Debug)]
pub struct QuickInstallState {
    pub key: String,
    pub status: QuickStatus,
    pub error: Option<String>,
}

pub struct MarketState {
    pub key: String,
    pub content_type: ContentType,
    pub filters: MarketFilters,
    pub query: Entity<TextInput>,
    pub sort_select: Entity<Select>,
    pub category_select: Entity<Select>,
    pub local_source_select: Entity<Select>,
    pub version_select: Entity<Select>,
    pub remote_items: Vec<MarketProject>,
    pub remote_total: u64,
    pub remote_offset: u64,
    pub remote_has_more: bool,
    pub remote_failed_offset: Option<u64>,
    pub remote_loading: bool,
    pub remote_loading_more: bool,
    pub remote_pending: bool,
    pub error: Option<String>,
    pub search_gen: u64,
    pub search_debounce: u64,
    pub local_mods: Vec<ModDto>,
    pub local_projects: Vec<MarketProject>,
    pub local_loading: bool,
    pub local_gen: u64,
    pub has_modpack: bool,
    pub selected_id: Option<String>,
    pub selected_project: Option<MarketProject>,
    pub detail_versions: Vec<MarketVersion>,
    pub detail_full: Option<MarketProjectFull>,
    pub detail_readme: Option<String>,
    pub detail_readme_base_url: Option<String>,
    pub detail_readme_images: HashMap<String, Arc<RenderImage>>,
    pub detail_readme_image_errors: HashSet<String>,
    pub detail_loading: bool,
    pub detail_error: Option<String>,
    pub detail_gen: u64,
    pub override_version_id: Option<String>,
    pub icons: HashMap<String, Arc<RenderImage>>,
    pub icon_requests: HashSet<String>,
    pub quick_state: Option<QuickInstallState>,
    pub dependency_prompt: Option<DependencyPrompt>,
    pub selected_optional_keys: HashSet<String>,
    pub dependency_gen: u64,
    pub checked_files: HashSet<String>,
    pub local_busy: bool,
    pub local_report: Option<LocalOperationReport>,
    pub update_busy: bool,
    pub update_report: Option<ModUpdateReport>,
    pub cancel_updates: Arc<AtomicBool>,
    pub local_view: MarketView,
    pub catalog_scroll: f32,
    pub catalog_viewport_height: f32,
    pub failure_report_open: bool,
    pub update_failure_open: bool,
    pub detail_installing: bool,
    pub detail_action_error: Option<String>,
    pub copied_label: Option<String>,
    pub copy_failed: bool,
    pub copy_timer: u64,
}

impl MarketState {
    pub fn new(
        query: Entity<TextInput>,
        sort_select: Entity<Select>,
        category_select: Entity<Select>,
        local_source_select: Entity<Select>,
        version_select: Entity<Select>,
    ) -> Self {
        Self {
            key: String::new(),
            content_type: ContentType::Mods,
            filters: MarketFilters::new("", ""),
            query,
            sort_select,
            category_select,
            local_source_select,
            version_select,
            remote_items: Vec::new(),
            remote_total: 0,
            remote_offset: 0,
            remote_has_more: false,
            remote_failed_offset: None,
            remote_loading: false,
            remote_loading_more: false,
            remote_pending: false,
            error: None,
            search_gen: 0,
            search_debounce: 0,
            local_mods: Vec::new(),
            local_projects: Vec::new(),
            local_loading: false,
            local_gen: 0,
            has_modpack: false,
            selected_id: None,
            selected_project: None,
            detail_versions: Vec::new(),
            detail_full: None,
            detail_readme: None,
            detail_readme_base_url: None,
            detail_readme_images: HashMap::new(),
            detail_readme_image_errors: HashSet::new(),
            detail_loading: false,
            detail_error: None,
            detail_gen: 0,
            override_version_id: None,
            icons: HashMap::new(),
            icon_requests: HashSet::new(),
            quick_state: None,
            dependency_prompt: None,
            selected_optional_keys: HashSet::new(),
            dependency_gen: 0,
            checked_files: HashSet::new(),
            local_busy: false,
            local_report: None,
            update_busy: false,
            update_report: None,
            cancel_updates: Arc::new(AtomicBool::new(false)),
            local_view: MarketView::List,
            catalog_scroll: 0.0,
            catalog_viewport_height: 0.0,
            failure_report_open: false,
            update_failure_open: false,
            detail_installing: false,
            detail_action_error: None,
            copied_label: None,
            copy_failed: false,
            copy_timer: 0,
        }
    }

    pub fn invalidate_search(&mut self) {
        self.search_gen = self.search_gen.wrapping_add(1);
        self.search_debounce = self.search_debounce.wrapping_add(1);
        self.remote_loading = false;
        self.remote_loading_more = false;
        self.remote_pending = false;
        self.error = None;
        self.catalog_scroll = 0.0;
    }

    pub fn reset_catalog_scroll(&mut self) {
        self.catalog_scroll = 0.0;
    }

    pub fn reset_remote(&mut self) {
        self.remote_items.clear();
        self.remote_total = 0;
        self.remote_offset = 0;
        self.remote_has_more = true;
        self.remote_failed_offset = None;
        self.remote_loading = false;
        self.remote_loading_more = false;
        self.remote_pending = false;
        self.error = None;
    }

    pub fn reset_for(&mut self, key: String, content_type: ContentType, filters: MarketFilters) {
        self.invalidate_search();
        self.search_gen = self.search_gen.wrapping_add(1);
        self.local_gen = self.local_gen.wrapping_add(1);
        self.detail_gen = self.detail_gen.wrapping_add(1);
        self.dependency_gen = self.dependency_gen.wrapping_add(1);
        self.cancel_updates
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.key = key;
        self.content_type = content_type;
        self.filters = filters;
        self.reset_remote();
        self.local_mods.clear();
        self.local_projects.clear();
        self.local_loading = false;
        self.has_modpack = false;
        self.selected_id = None;
        self.selected_project = None;
        self.detail_versions.clear();
        self.detail_full = None;
        self.detail_readme = None;
        self.detail_readme_base_url = None;
        self.detail_readme_images.clear();
        self.detail_readme_image_errors.clear();
        self.detail_loading = false;
        self.detail_error = None;
        self.override_version_id = None;
        self.icons.clear();
        self.icon_requests.clear();
        self.quick_state = None;
        self.dependency_prompt = None;
        self.selected_optional_keys.clear();
        self.checked_files.clear();
        self.local_busy = false;
        self.local_report = None;
        self.update_busy = false;
        self.update_report = None;
        self.failure_report_open = false;
        self.update_failure_open = false;
        self.detail_installing = false;
        self.detail_action_error = None;
        self.catalog_scroll = 0.0;
        self.catalog_viewport_height = 0.0;
        self.copied_label = None;
        self.copy_failed = false;
        self.copy_timer = self.copy_timer.wrapping_add(1);
    }

    pub fn clear_images(&mut self) {
        self.detail_readme_base_url = None;
        self.detail_readme_images.clear();
        self.detail_readme_image_errors.clear();
        self.icons.clear();
        self.icon_requests.clear();
        if let Some(prompt) = self.dependency_prompt.as_mut() {
            for dependency in &mut prompt.dependencies {
                dependency.icon_image = None;
            }
        }
    }

    pub fn install_key(project: &MarketProject) -> String {
        format!("{}:{}", project.source.as_str(), project.owner_project_id())
    }

    pub fn quick_busy(&self) -> bool {
        self.quick_state
            .as_ref()
            .is_some_and(|state| state.status != QuickStatus::Error)
    }

    pub fn quick_status(&self, project: &MarketProject) -> Option<QuickStatus> {
        let key = Self::install_key(project);
        self.quick_state
            .as_ref()
            .filter(|state| state.key == key)
            .map(|state| state.status)
    }

    pub fn quick_error(&self, project: &MarketProject) -> Option<&str> {
        let key = Self::install_key(project);
        self.quick_state.as_ref().and_then(|state| {
            (state.key == key)
                .then_some(state.error.as_deref())
                .flatten()
        })
    }

    pub fn local_filtered_items(&self) -> Vec<MarketProject> {
        let query = self.filters.query.trim().to_lowercase();
        let mut items: Vec<MarketProject> = self
            .local_projects
            .iter()
            .filter(|project| {
                if !query.is_empty() {
                    let haystack = format!(
                        "{}\n{}\n{}\n{}",
                        project.title,
                        project.description,
                        project.author,
                        project
                            .installed
                            .as_ref()
                            .map(|md| md.filename.as_str())
                            .unwrap_or("")
                    )
                    .to_lowercase();
                    if !haystack.contains(&query) {
                        return false;
                    }
                }
                if self.content_type.is_mods() && self.has_modpack {
                    let ownership = self.filters.local_ownership;
                    let mod_item = project.installed.as_ref();
                    let matches_ownership = match ownership {
                        ModOwnership::All => true,
                        ModOwnership::Pack => mod_item.is_some_and(|m| m.pack_name.is_some()),
                        ModOwnership::Own => {
                            mod_item.is_none_or(|m| m.pack_name.is_none() && !m.pack_locked)
                        }
                    };
                    if !matches_ownership {
                        return false;
                    }
                }
                let source_ok = match self.filters.local_source {
                    LocalSourceFilter::All => true,
                    LocalSourceFilter::Modrinth => project.source == MarketSource::Modrinth,
                    LocalSourceFilter::CurseForge => project.source == MarketSource::CurseForge,
                    LocalSourceFilter::Local => project.source == MarketSource::Local,
                };
                if !source_ok {
                    return false;
                }
                if self.content_type.is_mods() {
                    match self.filters.local_status {
                        LocalStatusFilter::All => {}
                        LocalStatusFilter::Enabled => {
                            if !project.installed.as_ref().is_some_and(|m| m.enabled) {
                                return false;
                            }
                        }
                        LocalStatusFilter::Disabled => {
                            if project.installed.as_ref().is_none_or(|m| m.enabled) {
                                return false;
                            }
                        }
                    }
                }
                true
            })
            .cloned()
            .collect();
        match self.filters.local_sort {
            LocalSort::NameAsc => items.sort_by(|a, b| {
                a.title
                    .to_lowercase()
                    .cmp(&b.title.to_lowercase())
                    .then_with(|| a.id.cmp(&b.id))
            }),
            LocalSort::NameDesc => items.sort_by(|a, b| {
                b.title
                    .to_lowercase()
                    .cmp(&a.title.to_lowercase())
                    .then_with(|| a.id.cmp(&b.id))
            }),
        }
        items
    }

    fn apply_installed(mut project: MarketProject, local_mods: &[ModDto]) -> MarketProject {
        let project_key = project.owner_project_id();
        let installed = local_mods.iter().find(|md| {
            md.source_kind() == project.source
                && md.project_id.as_deref() == Some(project_key.as_str())
        });
        project.installed = installed.cloned();
        project.disabled = project.installed.as_ref().is_some_and(|m| !m.enabled);
        project.icon_image = project
            .icon_image
            .clone()
            .or_else(|| installed.and_then(|m| m.icon_image.clone()));
        project
    }

    pub fn display_items(&self) -> Vec<MarketProject> {
        if self.filters.source == MarketSource::Local {
            return self.local_filtered_items();
        }
        self.remote_items
            .iter()
            .map(|project| Self::apply_installed(project.clone(), &self.local_mods))
            .collect()
    }

    pub fn total(&self) -> u64 {
        if self.filters.source == MarketSource::Local {
            self.local_filtered_items().len() as u64
        } else {
            self.remote_total
        }
    }

    pub fn loading(&self) -> bool {
        self.local_loading || self.remote_loading || self.remote_pending
    }

    pub fn has_filters(&self) -> bool {
        if self.filters.source == MarketSource::Local {
            self.filters.local_source != LocalSourceFilter::All
                || self.filters.local_sort != LocalSort::NameAsc
                || self.filters.local_status != LocalStatusFilter::All
        } else {
            self.filters.category.is_some() || self.filters.sort != MarketSort::Auto
        }
    }

    pub fn empty_messages(&self) -> (&'static str, &'static str) {
        let has_query = !self.filters.query.trim().is_empty();
        let has_filter = if self.filters.source == MarketSource::Local {
            self.filters.local_source != LocalSourceFilter::All
                || self.filters.local_status != LocalStatusFilter::All
                || (self.content_type.is_mods()
                    && self.has_modpack
                    && self.filters.local_ownership != ModOwnership::Own)
        } else {
            self.filters.category.is_some()
        };
        if has_query || has_filter {
            (
                "No se encontraron resultados",
                "Prueba con otra búsqueda o categoría.",
            )
        } else if self.filters.source == MarketSource::Local {
            (
                "Todavía no hay contenido instalado",
                "El contenido que instales desde la market o añadas manualmente aparecerá aquí.",
            )
        } else {
            (
                "No hay contenido disponible",
                "No se encontró contenido compatible con esta instancia en esta fuente.",
            )
        }
    }

    pub fn selected_version(&self, loader: &str, game_version: &str) -> Option<MarketVersion> {
        if self.detail_versions.is_empty() {
            return None;
        }
        if let Some(id) = self.override_version_id.as_deref()
            && let Some(version) = self.detail_versions.iter().find(|v| v.id == id)
        {
            return Some(version.clone());
        }
        if let Some(version) = self.detail_versions.iter().find(|v| v.is_installed) {
            return Some(version.clone());
        }
        if let Some(version) = self
            .detail_versions
            .iter()
            .find(|version| version.is_compatible_for(self.content_type, loader, game_version))
        {
            return Some(version.clone());
        }
        self.detail_versions.first().cloned()
    }

    pub fn latest_version(&self, loader: &str, game_version: &str) -> Option<MarketVersion> {
        let current = self.detail_versions.iter().find(|v| v.is_installed);
        let current_type = current.and_then(|c| c.version_type.as_deref());
        let mut candidates: Vec<&MarketVersion> = self
            .detail_versions
            .iter()
            .filter(|version| {
                version.is_compatible_for(self.content_type, loader, game_version)
                    && version
                        .version_type
                        .as_deref()
                        .is_none_or(|kind| kind == "release" || Some(kind) == current_type)
            })
            .collect();
        candidates.sort_by(|a, b| b.date_published.cmp(&a.date_published));
        candidates.first().map(|version| (*version).clone())
    }

    pub fn has_update(&self, loader: &str, game_version: &str) -> bool {
        let Some(latest) = self.latest_version(loader, game_version) else {
            return false;
        };
        if latest.is_installed {
            return false;
        }
        let current = self.detail_versions.iter().find(|v| v.is_installed);
        match current {
            Some(current) => latest.date_published > current.date_published,
            None => true,
        }
    }

    pub fn updatable_mod_count(&self) -> usize {
        if !self.content_type.is_mods() {
            return 0;
        }
        self.local_mods
            .iter()
            .filter(|md| {
                md.pack_name.is_none()
                    && !md.pack_locked
                    && md.project_id.is_some()
                    && !md.sha1.is_empty()
                    && matches!(
                        md.source_kind(),
                        MarketSource::Modrinth | MarketSource::CurseForge
                    )
            })
            .count()
    }

    pub fn select_project(&mut self, id: Option<String>, items: &[MarketProject]) {
        self.detail_gen = self.detail_gen.wrapping_add(1);
        self.detail_loading = false;
        self.detail_error = None;
        self.detail_versions.clear();
        self.detail_full = None;
        self.detail_readme = None;
        self.detail_readme_base_url = None;
        self.detail_readme_images.clear();
        self.detail_readme_image_errors.clear();
        self.detail_action_error = None;
        self.detail_installing = false;
        self.copied_label = None;
        self.copy_failed = false;
        self.copy_timer = self.copy_timer.wrapping_add(1);
        self.dependency_gen = self.dependency_gen.wrapping_add(1);
        self.dependency_prompt = None;
        self.selected_optional_keys.clear();
        self.override_version_id = None;
        self.selected_id = id.clone();
        self.selected_project = id.and_then(|id| items.iter().find(|p| p.id == id).cloned());
    }
}
