use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use gpui::{AppContext, Context};

use crate::components::input::TextInput;
use crate::components::select::SelectOption;
use crate::services::curseforge;
use crate::services::migration;
use crate::services::modpack;
use crate::services::modrinth;
use crate::services::versions::{self, McVersion};
use crate::views::create_instance::{
    InstanceImportData, LocalPackInfo, MigrationProgress, MigrationResultItem, MigrationRow,
};

use super::CubicApp;
use super::sort_instances;

impl CubicApp {
    pub(super) fn open_create_modal(&mut self, cx: &mut Context<Self>) {
        self.create_modal_open = true;
        tracing::info!(
            "modal crear instancia · {}MB",
            crate::services::system::process_memory_mb()
        );
        self.create_mode = "choose".to_string();
        self.create_loader = "vanilla".to_string();
        self.create_icon = None;
        self.create_custom_icon = None;
        self.create_icon_picker_open = false;
        self.create_name_value.clear();
        self.create_name_error = None;
        self.create_mc = None;
        self.create_loader_version = None;
        self.create_loader_versions_key.clear();
        self.create_loader_versions_loading = false;
        self.create_only_installed = false;
        self.create_installed_mc.clear();
        self.create_busy = false;
        self.create_error = None;
        self.create_tab = "manual".to_string();
        // Sin clear de resultados ni reset de top_requested: ya los limpia
        // close_create_modal. Limpiar acá relanzaba los fetches de top en
        // cada apertura y ciclar el modal los solapaba.
        self.modrinth_selected_project = None;
        self.modrinth_versions.clear();
        self.modrinth_selected_version = None;
        self.modrinth_readme = None;
        self.modrinth_readme_loading = false;
        self.modrinth_readme_images.clear();
        self.modrinth_loading = false;
        self.modrinth_versions_loading = false;
        self.modrinth_busy = false;
        self.modrinth_error = None;
        self.modrinth_request_id = self.modrinth_request_id.wrapping_add(1);
        self.modrinth_search_debounce = self.modrinth_search_debounce.wrapping_add(1);
        self.curseforge_request_id = self.curseforge_request_id.wrapping_add(1);
        self.curseforge_search_debounce = self.curseforge_search_debounce.wrapping_add(1);
        self.curseforge_selected_project = None;
        self.curseforge_versions.clear();
        self.curseforge_selected_version = None;
        self.curseforge_loading = false;
        self.curseforge_versions_loading = false;
        self.curseforge_busy = false;
        self.curseforge_error = None;
        self.curseforge_description = None;
        self.curseforge_description_loading = false;
        self.curseforge_description_images.clear();
        self.local_pack_name_value.clear();
        self.local_pack_path = None;
        self.local_pack_info = None;
        self.local_pack_parsing = false;
        self.instance_import_name_value.clear();
        self.instance_import = None;
        self.instance_import_loading = false;
        self.reset_migration_session();
        self.migration_provider = "official".to_string();
        self.create_name
            .update(cx, |input, cx| input.set_value("", cx));
        self.modrinth_query
            .update(cx, |input, cx| input.set_value("", cx));
        self.curseforge_query
            .update(cx, |input, cx| input.set_value("", cx));
        self.local_pack_name
            .update(cx, |input, cx| input.set_value("", cx));
        self.instance_import_name
            .update(cx, |input, cx| input.set_value("", cx));
        self.modpack_custom_name
            .update(cx, |input, cx| input.set_value("", cx));
        self.modpack_custom_name_value.clear();
        self.pack_needs_custom_name = false;
        self.pack_custom_name_error = None;
        self.modrinth_version_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_loading(false, cx);
        });
        self.curseforge_version_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_loading(false, cx);
        });
        let saved = crate::services::instances::load_saved_settings();
        self.create_show_snapshots = saved.get("show_snapshots").copied().unwrap_or(false);
        self.create_show_alpha = saved.get("show_alpha").copied().unwrap_or(false);
        self.create_loader_select.update(cx, |select, cx| {
            select.set_value("", cx);
            select.set_options(Vec::new(), cx);
            select.set_loading(false, cx);
            select.set_disabled(true, cx);
            select.set_placeholder("No se necesita loader", cx);
        });
        if self.create_versions_loaded {
            let versions = self.create_versions.clone();
            self.apply_create_mc_options(versions, cx);
        } else if !self.create_versions_loading {
            self.load_create_versions(cx);
        }
        self.load_create_installed_versions(cx);
        self.ensure_modrinth_top(cx);
        self.ensure_curseforge_top(cx);
        cx.notify();
    }

    pub(super) fn create_modal_busy(&self) -> bool {
        self.create_busy
            || self.modrinth_busy
            || self.curseforge_busy
            || self.local_pack_parsing
            || self.instance_import_loading
            || self.migration_importing
    }

    fn release_migration_preview(&mut self) {
        if !self.migration_token.is_empty() {
            migration::cancel(&self.migration_token);
            self.migration_token.clear();
        }
    }

    fn reset_migration_session(&mut self) {
        self.release_migration_preview();
        self.migration_scan_generation = self.migration_scan_generation.wrapping_add(1);
        self.migration_rows.clear();
        self.migration_name_inputs.clear();
        self.migration_issues.clear();
        self.migration_scanned = false;
        self.migration_scanning = false;
        self.migration_importing = false;
        self.migration_cancelling = false;
        self.migration_location = None;
        self.migration_progress = None;
        self.migration_results.clear();
        self.create_error = None;
    }

    pub(super) fn close_create_modal(&mut self, cx: &mut Context<Self>) {
        if self.create_modal_busy() {
            return;
        }
        self.create_modal_open = false;
        self.create_error = None;
        self.reset_migration_session();
        self.create_icon_picker_open = false;
        self.modrinth_request_id = self.modrinth_request_id.wrapping_add(1);
        self.curseforge_request_id = self.curseforge_request_id.wrapping_add(1);
        self.modrinth_loading = false;
        self.curseforge_loading = false;
        self.modrinth_top_requested = false;
        self.curseforge_top_requested = false;
        self.modrinth_results.clear();
        self.modrinth_results.shrink_to_fit();
        self.curseforge_results.clear();
        self.curseforge_results.shrink_to_fit();
        self.modrinth_versions.clear();
        self.curseforge_versions.clear();
        self.curseforge_description = None;
        self.curseforge_selected_project = None;
        self.modrinth_readme = None;
        self.modrinth_readme_loading = false;
        // take, no clear: soltar también los buckets del HashMap.
        let _ = std::mem::take(&mut self.modrinth_readme_images);
        let _ = std::mem::take(&mut self.curseforge_description_images);
        // Sin esto la caché global retiene los Arc y cerrar el modal no desalojá nada.
        crate::services::modpack_icons::clear_memory_cache();
        self.reset_pack_custom_name(cx);
        tracing::info!(
            "memoria tras cerrar modal crear: {}MB",
            crate::services::system::process_memory_mb()
        );
        cx.notify();
    }

    pub(super) fn select_create_mode(&mut self, mode: String, cx: &mut Context<Self>) {
        if self.create_modal_busy() && mode != self.create_mode {
            return;
        }
        if self.create_mode == "migration" && mode != "migration" && !self.migration_importing {
            self.reset_migration_session();
        }
        match mode.as_str() {
            "manual" => self.create_tab = "manual".to_string(),
            "pack" => {
                if self.create_tab == "manual" || self.create_tab.is_empty() {
                    self.create_tab = "modrinth".to_string();
                }
            }
            "choose" => {
                self.create_error = None;
                self.create_icon_picker_open = false;
            }
            _ => {}
        }
        self.create_mode = mode;
        if self.create_mode == "pack" {
            tracing::info!(
                "crear instancia basada en modpack (tab {}) · {}MB",
                self.create_tab,
                crate::services::system::process_memory_mb()
            );
            match self.create_tab.as_str() {
                "curseforge" => self.ensure_curseforge_top(cx),
                "modrinth" => self.ensure_modrinth_top(cx),
                _ => {}
            }
        }
        cx.notify();
    }

    pub(super) fn select_create_tab(&mut self, tab: String, cx: &mut Context<Self>) {
        self.create_tab = tab;
        tracing::info!(
            "crear instancia tab {} · {}MB",
            self.create_tab,
            crate::services::system::process_memory_mb()
        );
        self.create_error = None;
        self.reset_pack_custom_name(cx);
        if self.create_mode == "pack" {
            match self.create_tab.as_str() {
                "curseforge" => self.ensure_curseforge_top(cx),
                "modrinth" => self.ensure_modrinth_top(cx),
                _ => {}
            }
        }
        cx.notify();
    }

    pub(super) fn toggle_create_icon_picker(&mut self, cx: &mut Context<Self>) {
        self.create_icon_picker_open = !self.create_icon_picker_open;
        cx.notify();
    }

    pub(super) fn select_modrinth_back(&mut self, cx: &mut Context<Self>) {
        tracing::info!(
            "salir de modpack modrinth · {}MB",
            crate::services::system::process_memory_mb()
        );
        self.reset_pack_custom_name(cx);
        self.modrinth_selected_project = None;
        self.modrinth_versions.clear();
        self.modrinth_selected_version = None;
        self.modrinth_readme = None;
        self.modrinth_readme_loading = false;
        let _ = std::mem::take(&mut self.modrinth_readme_images);
        self.modrinth_versions_loading = false;
        self.modrinth_error = None;
        self.modrinth_version_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_loading(false, cx);
        });
        cx.notify();
    }

    pub(super) fn reset_pack_custom_name(&mut self, cx: &mut Context<Self>) {
        self.pack_needs_custom_name = false;
        self.pack_custom_name_error = None;
        self.modpack_custom_name_value.clear();
        self.modpack_custom_name
            .update(cx, |input, cx| input.set_value("", cx));
    }

    pub(super) fn cancel_pack_custom_name(&mut self, cx: &mut Context<Self>) {
        self.reset_pack_custom_name(cx);
        cx.notify();
    }

    pub(super) fn default_pack_name(&self, base: &str) -> String {
        let mut clean: String = base
            .chars()
            .filter(|c| !matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*'))
            .collect();
        clean = clean.trim().to_string();
        if clean.is_empty() {
            clean = "Instancia".to_string();
        }
        if clean.chars().count() > 24 {
            clean = clean.chars().take(24).collect();
        }
        clean
    }

    pub(super) fn validate_create_name_value(&self, name: &str) -> Option<String> {
        let trimmed = name.trim();
        if let Err(message) = crate::services::instances::validate_instance_name(trimmed) {
            return Some(message.to_string());
        }
        if self
            .instances
            .iter()
            .any(|instance| instance.name.eq_ignore_ascii_case(trimmed))
        {
            return Some("Ya existe una instancia con ese nombre".to_string());
        }
        None
    }

    pub(super) fn schedule_modrinth_search(&mut self, cx: &mut Context<Self>) {
        self.modrinth_search_debounce = self.modrinth_search_debounce.wrapping_add(1);
        let token = self.modrinth_search_debounce;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(280))
                .await;
            this.update(cx, |app, cx| {
                if token == app.modrinth_search_debounce
                    && app.create_modal_open
                    && app.create_mode == "pack"
                    && app.create_tab == "modrinth"
                {
                    app.search_modrinth_modpacks(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn ensure_modrinth_top(&mut self, cx: &mut Context<Self>) {
        if self.modrinth_top_requested || !self.modrinth_results.is_empty() || self.modrinth_loading
        {
            return;
        }
        self.modrinth_top_requested = true;
        self.search_modrinth_modpacks(cx);
    }

    pub(super) fn load_modrinth_icons(&mut self, cx: &mut Context<Self>) {
        let urls: Vec<String> = self
            .modrinth_results
            .iter()
            .filter_map(|project| project.icon_url.clone())
            .collect();
        if urls.is_empty() {
            return;
        }
        let handle = crate::services::tasks::spawn(async move {
            let results = crate::services::modpack_icons::fetch_images(
                urls,
                crate::services::modpack_icons::ICON_MAX_DIMENSION,
            )
            .await;
            let mut map = HashMap::new();
            for (url, image) in results {
                if let Some(image) = image {
                    map.insert(url, image);
                }
            }
            map
        });
        cx.spawn(async move |this, cx| {
            let map = handle.await.unwrap_or_default();
            this.update(cx, |app, cx| {
                if !app.create_modal_open {
                    return;
                }
                for project in &mut app.modrinth_results {
                    if let Some(url) = project.icon_url.as_ref()
                        && let Some(image) = map.get(url)
                    {
                        project.icon_image = Some(image.clone());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn search_modrinth_modpacks(&mut self, cx: &mut Context<Self>) {
        let query = self.modrinth_query.read(cx).value().trim().to_string();
        let top = query.is_empty();
        let limit = if top { 10 } else { 20 };
        self.modrinth_request_id = self.modrinth_request_id.wrapping_add(1);
        let request_id = self.modrinth_request_id;
        self.modrinth_loading = true;
        self.modrinth_error = None;
        self.modrinth_selected_project = None;
        self.reset_pack_custom_name(cx);
        self.modrinth_versions.clear();
        self.modrinth_selected_version = None;
        self.modrinth_readme = None;
        self.modrinth_readme_loading = false;
        self.modrinth_readme_images.clear();
        self.modrinth_version_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_loading(false, cx);
        });
        cx.notify();
        let handle = crate::services::tasks::spawn(async move {
            modrinth::search_modpacks(&query, "downloads", limit, 0).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if request_id != app.modrinth_request_id {
                    if !app.create_modal_open {
                        app.modrinth_loading = false;
                        app.modrinth_top_requested = false;
                    }
                    return;
                }
                app.modrinth_loading = false;
                match result {
                    Ok(Ok(results)) => {
                        app.modrinth_results = results;
                        app.modrinth_top_requested = top;
                        app.load_modrinth_icons(cx);
                    }
                    Ok(Err(error)) => {
                        app.modrinth_error = Some(error);
                        if top {
                            app.modrinth_top_requested = false;
                        }
                    }
                    Err(error) => {
                        app.modrinth_error = Some(error.to_string());
                        if top {
                            app.modrinth_top_requested = false;
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn select_modrinth_project(&mut self, id: String, cx: &mut Context<Self>) {
        let title = self
            .modrinth_results
            .iter()
            .find(|project| project.id == id)
            .map(|project| project.title.clone())
            .unwrap_or_else(|| id.clone());
        tracing::info!(
            "modpack modrinth {title} · {}MB",
            crate::services::system::process_memory_mb()
        );
        self.reset_pack_custom_name(cx);
        self.modrinth_selected_project = Some(id.clone());
        self.modrinth_versions.clear();
        self.modrinth_selected_version = None;
        self.modrinth_versions_loading = true;
        self.modrinth_error = None;
        self.modrinth_readme = None;
        self.modrinth_readme_loading = true;
        self.modrinth_readme_images.clear();
        let readme_id = id.clone();
        let selected_id = id.clone();
        let readme_handle =
            crate::services::tasks::spawn(
                async move { modrinth::get_project_body(&readme_id).await },
            );
        cx.spawn(async move |this, cx| {
            let result = readme_handle.await;
            let body = match result {
                Ok(Ok(body)) => Some(body),
                _ => None,
            };
            let updated = this
                .update(cx, |app, cx| {
                    if app.modrinth_selected_project.as_deref() != Some(selected_id.as_str()) {
                        return false;
                    }
                    app.modrinth_readme_loading = false;
                    app.modrinth_readme = body.clone();
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !updated {
                return;
            }
            let Some(body) = body else {
                return;
            };
            let urls = crate::components::markdown::extract_image_urls(&body);
            if urls.is_empty() {
                return;
            }
            let images = crate::services::tasks::spawn(async move {
                let fetched = crate::services::modpack_icons::fetch_images(
                    urls,
                    crate::services::modpack_icons::IMAGE_MAX_DIMENSION,
                )
                .await;
                let mut map = HashMap::new();
                for (url, image) in fetched {
                    if let Some(image) = image {
                        map.insert(url, image);
                    }
                }
                map
            })
            .await
            .unwrap_or_default();
            this.update(cx, |app, cx| {
                if app.modrinth_selected_project.as_deref() == Some(selected_id.as_str()) {
                    app.modrinth_readme_images = images;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        self.modrinth_version_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_loading(true, cx);
        });
        cx.notify();
        let handle =
            crate::services::tasks::spawn(async move { modrinth::get_project_versions(&id).await });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                app.modrinth_versions_loading = false;
                match result {
                    Ok(Ok(versions)) => {
                        app.modrinth_selected_version =
                            versions.first().map(|version| version.id.clone());
                        let options = versions
                            .iter()
                            .map(|version| {
                                SelectOption::new(
                                    version.id.clone(),
                                    format!("{} ({})", version.name, version.version_number),
                                )
                            })
                            .collect();
                        let selected = app.modrinth_selected_version.clone().unwrap_or_default();
                        app.modrinth_version_select.update(cx, |select, cx| {
                            select.set_loading(false, cx);
                            select.set_options(options, cx);
                            select.set_value(selected, cx);
                        });
                        app.modrinth_versions = versions;
                    }
                    Ok(Err(error)) => {
                        app.modrinth_error = Some(error);
                        app.modrinth_version_select
                            .update(cx, |select, cx| select.set_loading(false, cx));
                    }
                    Err(error) => {
                        app.modrinth_error = Some(error.to_string());
                        app.modrinth_version_select
                            .update(cx, |select, cx| select.set_loading(false, cx));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn install_modrinth_modpack(&mut self, cx: &mut Context<Self>) {
        if self.modrinth_busy || self.pack_needs_custom_name {
            return;
        }
        let Some(project_id) = self.modrinth_selected_project.clone() else {
            return;
        };
        if self.modrinth_selected_version.is_none() || self.modrinth_versions.is_empty() {
            return;
        }
        let Some(project) = self
            .modrinth_results
            .iter()
            .find(|project| project.id == project_id)
            .cloned()
        else {
            return;
        };
        let name = self.default_pack_name(&project.title);
        self.modpack_custom_name_value = name.clone();
        self.modpack_custom_name
            .update(cx, |input, cx| input.set_value(name, cx));
        self.pack_needs_custom_name = true;
        self.pack_custom_name_error = None;
        self.modrinth_error = None;
        cx.notify();
    }

    pub(super) fn confirm_modrinth_install_modpack(&mut self, cx: &mut Context<Self>) {
        if self.modrinth_busy || !self.pack_needs_custom_name {
            return;
        }
        let name = self.modpack_custom_name.read(cx).value().trim().to_string();
        if let Some(error) = self.validate_create_name_value(&name) {
            self.pack_custom_name_error = Some(error);
            cx.notify();
            return;
        }
        let Some(project_id) = self.modrinth_selected_project.clone() else {
            return;
        };
        let Some(version_id) = self.modrinth_selected_version.clone() else {
            return;
        };
        let Some(project) = self
            .modrinth_results
            .iter()
            .find(|project| project.id == project_id)
            .cloned()
        else {
            return;
        };
        let Some(version) = self
            .modrinth_versions
            .iter()
            .find(|version| version.id == version_id)
            .cloned()
        else {
            return;
        };
        self.modrinth_busy = true;
        self.modrinth_error = None;
        self.pack_custom_name_error = None;
        cx.notify();
        let handle = crate::services::tasks::spawn(async move {
            modrinth::install_modpack_named(&project, &version, Some(name)).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                app.modrinth_busy = false;
                match result {
                    Ok(Ok(instance)) => {
                        let uuid = instance.uuid.clone();
                        app.instances.push(instance);
                        sort_instances(&mut app.instances);
                        app.create_modal_open = false;
                        app.create_error = None;
                        app.pack_needs_custom_name = false;
                        app.reset_pack_custom_name(cx);
                        app.select_instance(uuid, cx);
                    }
                    Ok(Err(error)) => app.modrinth_error = Some(error),
                    Err(error) => app.modrinth_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn apply_create_mc_options(
        &mut self,
        versions: Vec<McVersion>,
        cx: &mut Context<Self>,
    ) {
        self.create_versions = versions;
        let filtered: Vec<&McVersion> = self
            .create_versions
            .iter()
            .filter(|version| {
                let type_visible = match version.version_type.as_str() {
                    "snapshot" => self.create_show_snapshots,
                    "old_alpha" | "old_beta" => self.create_show_alpha,
                    _ => true,
                };
                type_visible
                    && (!self.create_only_installed
                        || self.create_installed_mc.contains(&version.id))
            })
            .collect();
        let options: Vec<SelectOption> = filtered
            .iter()
            .map(|version| SelectOption::new(version.id.clone(), version.id.clone()))
            .collect();
        let selected = self
            .create_mc
            .clone()
            .filter(|id| filtered.iter().any(|version| &version.id == id))
            .or_else(|| filtered.first().map(|version| version.id.clone()));
        let changed = selected != self.create_mc;
        self.create_mc = selected.clone();
        if changed {
            self.create_loader_version = None;
            self.create_loader_versions_key.clear();
            if selected.is_none() {
                self.create_loader_select.update(cx, |select, cx| {
                    select.set_options(Vec::new(), cx);
                    select.set_value("", cx);
                    select.set_disabled(true, cx);
                });
            }
        }
        let no_versions = crate::services::i18n::t("createInstance.noVersionsErr");
        let mc_placeholder = crate::services::i18n::t("createInstance.selectMcVersionPlaceholder");
        self.create_mc_select.update(cx, |select, cx| {
            select.set_loading(false, cx);
            select.set_options(options, cx);
            match selected {
                Some(id) => {
                    select.set_disabled(false, cx);
                    select.set_placeholder(mc_placeholder, cx);
                    select.set_value(id, cx);
                }
                None => {
                    select.set_disabled(true, cx);
                    select.set_placeholder(no_versions, cx);
                }
            }
        });
        if changed {
            self.load_create_loader_versions(cx);
        }
    }

    pub(super) fn set_create_only_installed(&mut self, only: bool, cx: &mut Context<Self>) {
        if self.create_only_installed == only || self.create_modal_busy() {
            return;
        }
        self.create_only_installed = only;
        if self.create_versions_loaded {
            let versions = self.create_versions.clone();
            self.apply_create_mc_options(versions, cx);
        }
        cx.notify();
    }

    pub(super) fn load_create_installed_versions(&mut self, cx: &mut Context<Self>) {
        let handle = crate::services::tasks::spawn_blocking(versions::installed_versions);
        cx.spawn(async move |this, cx| {
            let installed = handle.await.unwrap_or_default();
            this.update(cx, |app, cx| {
                if !app.create_modal_open {
                    return;
                }
                app.create_installed_mc = installed
                    .iter()
                    .map(|id| versions::parse_version_id(id).1)
                    .collect();
                if app.create_only_installed && app.create_versions_loaded {
                    let versions = app.create_versions.clone();
                    app.apply_create_mc_options(versions, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn load_create_versions(&mut self, cx: &mut Context<Self>) {
        self.create_versions_loading = true;
        self.create_error = None;
        self.create_mc_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_loading(true, cx);
        });
        let handle = crate::services::tasks::spawn(versions::fetch_vanilla_versions());
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                app.create_versions_loading = false;
                match result {
                    Ok(Ok(versions)) => {
                        app.create_versions_loaded = true;
                        app.apply_create_mc_options(versions, cx);
                    }
                    Ok(Err(error)) => {
                        app.create_error = Some(error);
                        app.create_mc_select.update(cx, |select, cx| {
                            select.set_loading(false, cx);
                            select.set_disabled(true, cx);
                        });
                    }
                    Err(error) => {
                        app.create_error = Some(error.to_string());
                        app.create_mc_select.update(cx, |select, cx| {
                            select.set_loading(false, cx);
                            select.set_disabled(true, cx);
                        });
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn select_create_loader(&mut self, loader: String, cx: &mut Context<Self>) {
        if self.create_loader == loader {
            return;
        }
        self.create_loader = loader.clone();
        self.create_loader_version = None;
        self.create_loader_versions_key.clear();
        self.create_loader_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            if loader == "vanilla" {
                select.set_loading(false, cx);
                select.set_disabled(true, cx);
                select.set_placeholder("No se necesita loader", cx);
            } else {
                select.set_disabled(false, cx);
                select.set_placeholder("Seleccionar versión del loader", cx);
            }
        });
        self.load_create_loader_versions(cx);
        cx.notify();
    }

    pub(super) fn select_create_mc(&mut self, mc: String, cx: &mut Context<Self>) {
        self.create_mc = Some(mc);
        self.create_loader_version = None;
        self.create_loader_versions_key.clear();
        self.create_loader_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
        });
        self.load_create_loader_versions(cx);
        cx.notify();
    }

    pub(super) fn load_create_loader_versions(&mut self, cx: &mut Context<Self>) {
        if self.create_loader == "vanilla" {
            return;
        }
        let Some(mc) = self.create_mc.clone() else {
            return;
        };
        let loader = self.create_loader.clone();
        let key = format!("{loader}:{mc}");
        if self.create_loader_versions_key == key && self.create_loader_versions_loading {
            return;
        }
        self.create_loader_versions_key = key.clone();
        self.create_loader_versions_loading = true;
        self.create_loader_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_disabled(false, cx);
            select.set_loading(true, cx);
        });
        let handle = crate::services::tasks::spawn(async move {
            versions::fetch_loader_versions(&loader, &mc).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if !app.create_modal_open || app.create_loader_versions_key != key {
                    return;
                }
                app.create_loader_versions_loading = false;
                match result {
                    Ok(Ok(versions)) => {
                        let first = versions.first().cloned();
                        app.create_loader_version = first.clone();
                        let options: Vec<SelectOption> = versions
                            .into_iter()
                            .map(|version| SelectOption::new(version.clone(), version))
                            .collect();
                        app.create_loader_select.update(cx, |select, cx| {
                            select.set_loading(false, cx);
                            select.set_options(options, cx);
                            match first {
                                Some(version) => {
                                    select.set_disabled(false, cx);
                                    select.set_value(version, cx);
                                }
                                None => {
                                    select.set_disabled(true, cx);
                                }
                            }
                        });
                    }
                    Ok(Err(error)) => {
                        app.create_error = Some(error);
                        app.create_loader_select.update(cx, |select, cx| {
                            select.set_loading(false, cx);
                            select.set_disabled(true, cx);
                        });
                    }
                    Err(error) => {
                        app.create_error = Some(error.to_string());
                        app.create_loader_select.update(cx, |select, cx| {
                            select.set_loading(false, cx);
                            select.set_disabled(true, cx);
                        });
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn schedule_curseforge_search(&mut self, cx: &mut Context<Self>) {
        self.curseforge_search_debounce = self.curseforge_search_debounce.wrapping_add(1);
        let token = self.curseforge_search_debounce;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(280))
                .await;
            this.update(cx, |app, cx| {
                if token == app.curseforge_search_debounce
                    && app.create_modal_open
                    && app.create_mode == "pack"
                    && app.create_tab == "curseforge"
                {
                    app.search_curseforge_modpacks(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn ensure_curseforge_top(&mut self, cx: &mut Context<Self>) {
        if self.curseforge_top_requested
            || !self.curseforge_results.is_empty()
            || self.curseforge_loading
        {
            return;
        }
        self.curseforge_top_requested = true;
        self.search_curseforge_modpacks(cx);
    }

    pub(super) fn load_curseforge_icons(&mut self, cx: &mut Context<Self>) {
        let urls: Vec<String> = self
            .curseforge_results
            .iter()
            .filter_map(|project| project.logo.clone())
            .collect();
        if urls.is_empty() {
            return;
        }
        let handle = crate::services::tasks::spawn(async move {
            let results = crate::services::modpack_icons::fetch_images(
                urls,
                crate::services::modpack_icons::ICON_MAX_DIMENSION,
            )
            .await;
            let mut map = HashMap::new();
            for (url, image) in results {
                if let Some(image) = image {
                    map.insert(url, image);
                }
            }
            map
        });
        cx.spawn(async move |this, cx| {
            let map = handle.await.unwrap_or_default();
            this.update(cx, |app, cx| {
                if !app.create_modal_open {
                    return;
                }
                for project in &mut app.curseforge_results {
                    if let Some(url) = project.logo.as_ref()
                        && let Some(image) = map.get(url)
                    {
                        project.icon_image = Some(image.clone());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn search_curseforge_modpacks(&mut self, cx: &mut Context<Self>) {
        let query = self.curseforge_query.read(cx).value().trim().to_string();
        let top = query.is_empty();
        let limit = if top { 10 } else { 20 };
        self.curseforge_request_id = self.curseforge_request_id.wrapping_add(1);
        let request_id = self.curseforge_request_id;
        self.curseforge_loading = true;
        self.curseforge_error = None;
        self.curseforge_selected_project = None;
        self.reset_pack_custom_name(cx);
        self.curseforge_versions.clear();
        self.curseforge_selected_version = None;
        self.curseforge_description = None;
        self.curseforge_description_loading = false;
        let _ = std::mem::take(&mut self.curseforge_description_images);
        self.curseforge_version_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_loading(false, cx);
        });
        cx.notify();
        let handle = crate::services::tasks::spawn(async move {
            curseforge::search_modpacks(&query, limit, 0, None).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if request_id != app.curseforge_request_id {
                    if !app.create_modal_open {
                        app.curseforge_loading = false;
                        app.curseforge_top_requested = false;
                    }
                    return;
                }
                app.curseforge_loading = false;
                match result {
                    Ok(Ok(results)) => {
                        app.curseforge_results = results;
                        app.curseforge_top_requested = top;
                        app.load_curseforge_icons(cx);
                    }
                    Ok(Err(error)) => {
                        app.curseforge_error = Some(error);
                        if top {
                            app.curseforge_top_requested = false;
                        }
                    }
                    Err(error) => {
                        app.curseforge_error = Some(error.to_string());
                        if top {
                            app.curseforge_top_requested = false;
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn select_curseforge_back(&mut self, cx: &mut Context<Self>) {
        tracing::info!(
            "salir de modpack curseforge · {}MB",
            crate::services::system::process_memory_mb()
        );
        self.reset_pack_custom_name(cx);
        self.curseforge_selected_project = None;
        self.curseforge_versions.clear();
        self.curseforge_selected_version = None;
        self.curseforge_versions_loading = false;
        self.curseforge_description = None;
        self.curseforge_description_loading = false;
        self.curseforge_description_images.clear();
        self.curseforge_version_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_loading(false, cx);
        });
        cx.notify();
    }

    pub(super) fn select_curseforge_project(&mut self, id: String, cx: &mut Context<Self>) {
        let title = self
            .curseforge_results
            .iter()
            .find(|project| project.id == id)
            .map(|project| project.name.clone())
            .unwrap_or_else(|| id.clone());
        tracing::info!(
            "modpack curseforge {title} · {}MB",
            crate::services::system::process_memory_mb()
        );
        self.reset_pack_custom_name(cx);
        self.curseforge_selected_project = Some(id.clone());
        self.curseforge_versions.clear();
        self.curseforge_selected_version = None;
        self.curseforge_versions_loading = true;
        self.curseforge_error = None;
        self.curseforge_description = None;
        self.curseforge_description_loading = true;
        self.curseforge_description_images.clear();
        let description_id = id.clone();
        let selected_id = id.clone();
        let description_handle = crate::services::tasks::spawn(async move {
            curseforge::get_project_description(&description_id, None).await
        });
        cx.spawn(async move |this, cx| {
            let result = description_handle.await;
            let description = match result {
                Ok(Ok(body)) => Some(crate::components::markdown::html_to_markdown(&body)),
                _ => None,
            };
            let updated = this
                .update(cx, |app, cx| {
                    if app.curseforge_selected_project.as_deref() != Some(selected_id.as_str()) {
                        return false;
                    }
                    app.curseforge_description_loading = false;
                    app.curseforge_description = description.clone();
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !updated {
                return;
            }
            let Some(description) = description else {
                return;
            };
            let urls = crate::components::markdown::extract_image_urls(&description);
            if urls.is_empty() {
                return;
            }
            let images = crate::services::tasks::spawn(async move {
                let fetched = crate::services::modpack_icons::fetch_images(
                    urls,
                    crate::services::modpack_icons::IMAGE_MAX_DIMENSION,
                )
                .await;
                let mut map = HashMap::new();
                for (url, image) in fetched {
                    if let Some(image) = image {
                        map.insert(url, image);
                    }
                }
                map
            })
            .await
            .unwrap_or_default();
            this.update(cx, |app, cx| {
                if app.curseforge_selected_project.as_deref() == Some(selected_id.as_str()) {
                    app.curseforge_description_images = images;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        self.curseforge_version_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_loading(true, cx);
        });
        cx.notify();
        let handle =
            crate::services::tasks::spawn(async move { curseforge::get_files(&id, None).await });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                app.curseforge_versions_loading = false;
                match result {
                    Ok(Ok(versions)) => {
                        app.curseforge_selected_version =
                            versions.first().map(|version| version.id.clone());
                        let options = versions
                            .iter()
                            .map(|version| {
                                SelectOption::new(
                                    version.id.clone(),
                                    format!("{} ({})", version.display_name, version.name),
                                )
                            })
                            .collect();
                        let selected = app.curseforge_selected_version.clone().unwrap_or_default();
                        app.curseforge_version_select.update(cx, |select, cx| {
                            select.set_loading(false, cx);
                            select.set_options(options, cx);
                            select.set_value(selected, cx);
                        });
                        app.curseforge_versions = versions;
                    }
                    Ok(Err(error)) => {
                        app.curseforge_error = Some(error);
                        app.curseforge_version_select
                            .update(cx, |select, cx| select.set_loading(false, cx));
                    }
                    Err(error) => {
                        app.curseforge_error = Some(error.to_string());
                        app.curseforge_version_select
                            .update(cx, |select, cx| select.set_loading(false, cx));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn select_curseforge_version(&mut self, id: String, cx: &mut Context<Self>) {
        self.curseforge_selected_version = Some(id);
        cx.notify();
    }

    pub(super) fn install_curseforge_modpack(&mut self, cx: &mut Context<Self>) {
        if self.curseforge_busy
            || self.create_busy
            || self.modrinth_busy
            || self.pack_needs_custom_name
        {
            return;
        }
        let Some(project_id) = self.curseforge_selected_project.clone() else {
            return;
        };
        if self.curseforge_selected_version.is_none() || self.curseforge_versions.is_empty() {
            return;
        }
        let Some(project) = self
            .curseforge_results
            .iter()
            .find(|project| project.id == project_id)
            .cloned()
        else {
            return;
        };
        let name = self.default_pack_name(&project.name);
        self.modpack_custom_name_value = name.clone();
        self.modpack_custom_name
            .update(cx, |input, cx| input.set_value(name, cx));
        self.pack_needs_custom_name = true;
        self.pack_custom_name_error = None;
        self.curseforge_error = None;
        cx.notify();
    }

    pub(super) fn confirm_curseforge_install_modpack(&mut self, cx: &mut Context<Self>) {
        if self.curseforge_busy
            || self.create_busy
            || self.modrinth_busy
            || !self.pack_needs_custom_name
        {
            return;
        }
        let name = self.modpack_custom_name.read(cx).value().trim().to_string();
        if let Some(error) = self.validate_create_name_value(&name) {
            self.pack_custom_name_error = Some(error);
            cx.notify();
            return;
        }
        let Some(project_id) = self.curseforge_selected_project.clone() else {
            return;
        };
        let Some(version_id) = self.curseforge_selected_version.clone() else {
            return;
        };
        let Some(project) = self
            .curseforge_results
            .iter()
            .find(|project| project.id == project_id)
            .cloned()
        else {
            return;
        };
        let Some(file) = self
            .curseforge_versions
            .iter()
            .find(|file| file.id == version_id)
            .cloned()
        else {
            return;
        };
        self.curseforge_busy = true;
        self.curseforge_error = None;
        self.pack_custom_name_error = None;
        cx.notify();
        let handle = crate::services::tasks::spawn(async move {
            curseforge::install_modpack_named(&project, &file, None, Some(name)).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                app.curseforge_busy = false;
                match result {
                    Ok(Ok(instance)) => {
                        let uuid = instance.uuid.clone();
                        app.instances.push(instance);
                        sort_instances(&mut app.instances);
                        app.create_modal_open = false;
                        app.create_error = None;
                        app.pack_needs_custom_name = false;
                        app.reset_pack_custom_name(cx);
                        app.select_instance(uuid, cx);
                    }
                    Ok(Err(error)) => app.curseforge_error = Some(error),
                    Err(error) => app.curseforge_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn choose_local_modpack(&mut self, cx: &mut Context<Self>) {
        if self.local_pack_parsing || self.create_modal_busy() {
            return;
        }
        let handle = crate::services::tasks::spawn_blocking(move || {
            rfd::FileDialog::new()
                .add_filter(
                    crate::services::i18n::t("createInstance.localModpackTab"),
                    &["mrpack", "zip"],
                )
                .pick_file()
                .map(|path| path.to_string_lossy().to_string())
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some(path)) = handle.await else {
                return;
            };
            this.update(cx, |app, cx| {
                app.local_pack_path = Some(path.clone());
                app.local_pack_info = None;
                app.local_pack_parsing = true;
                app.create_error = None;
                cx.notify();
            })
            .ok();
            let inspect_path = path.clone();
            let result = crate::services::tasks::spawn(async move {
                let state = modpack::inspect_archive(Path::new(&inspect_path)).await?;
                let meta_path = inspect_path.clone();
                let curseforge = tokio::task::spawn_blocking(move || {
                    crate::services::curseforge_modpack::parse_curseforge_modpack(Path::new(
                        &meta_path,
                    ))
                    .ok()
                })
                .await
                .ok()
                .flatten();
                Ok::<_, String>((state, curseforge))
            })
            .await;
            this.update(cx, |app, cx| {
                app.local_pack_parsing = false;
                match result {
                    Ok(Ok((state, curseforge))) => {
                        let game = zellkern::GameVersion::from_version_id(&state.game_version);
                        let (loader, loader_version) = match &game.loader {
                            zellkern::Loader::Fabric(version) => {
                                ("fabric".to_string(), Some(version.clone()))
                            }
                            zellkern::Loader::Quilt(version) => {
                                ("quilt".to_string(), Some(version.clone()))
                            }
                            zellkern::Loader::Forge(version) => {
                                ("forge".to_string(), Some(version.clone()))
                            }
                            zellkern::Loader::NeoForge(version) => {
                                ("neoforge".to_string(), Some(version.clone()))
                            }
                            zellkern::Loader::OptiFine(version) => {
                                ("optifine".to_string(), Some(version.clone()))
                            }
                            zellkern::Loader::Vanilla => ("vanilla".to_string(), None),
                        };
                        let info = LocalPackInfo {
                            name: curseforge
                                .as_ref()
                                .map(|meta| meta.name.clone())
                                .unwrap_or_else(|| state.name.clone()),
                            version: curseforge
                                .as_ref()
                                .map(|meta| meta.version.clone())
                                .unwrap_or_else(|| state.version.clone()),
                            author: state.author.clone(),
                            summary: curseforge.as_ref().and_then(|meta| meta.summary.clone()),
                            icon: state.icon_url.clone(),
                            minecraft_version: Some(game.mc_version.clone()),
                            loader: Some(loader),
                            loader_version,
                            format: if curseforge.is_some() {
                                "curseforge".to_string()
                            } else {
                                "modrinth".to_string()
                            },
                            file_count: curseforge
                                .as_ref()
                                .map(|meta| meta.file_count)
                                .unwrap_or(state.files.len()),
                        };
                        app.local_pack_name_value = info.name.clone();
                        app.local_pack_name
                            .update(cx, |input, cx| input.set_value(info.name.clone(), cx));
                        app.local_pack_info = Some(info);
                    }
                    Ok(Err(error)) => {
                        app.create_error = Some(error);
                        app.local_pack_path = None;
                    }
                    Err(error) => {
                        app.create_error = Some(error.to_string());
                        app.local_pack_path = None;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn confirm_local_modpack(&mut self, cx: &mut Context<Self>) {
        if self.create_modal_busy() {
            return;
        }
        let Some(path) = self.local_pack_path.clone() else {
            return;
        };
        let name = self.local_pack_name_value.trim().to_string();
        if let Some(error) = self.validate_create_name_value(&name) {
            self.create_error = Some(error);
            cx.notify();
            return;
        }
        self.create_busy = true;
        self.create_error = None;
        cx.notify();
        let format = self
            .local_pack_info
            .as_ref()
            .map(|info| info.format.clone())
            .unwrap_or_else(|| "modrinth".to_string());
        let handle = crate::services::tasks::spawn(async move {
            let meta = Some(versions::PackInstallMeta {
                source: "local".to_string(),
                project_id: None,
                version_id: None,
                icon_url: None,
            });
            if format == "curseforge" {
                crate::services::curseforge_modpack::import_curseforge_modpack_named(
                    path,
                    Some(name),
                    meta,
                    None,
                )
                .await
            } else {
                versions::import_mrpack_named(path, Some(name), meta).await
            }
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            let instance = match result {
                Ok(Ok(instance)) => instance,
                Ok(Err(error)) => {
                    this.update(cx, |app, cx| {
                        app.create_busy = false;
                        app.create_error = Some(error);
                        cx.notify();
                    })
                    .ok();
                    return;
                }
                Err(error) => {
                    this.update(cx, |app, cx| {
                        app.create_busy = false;
                        app.create_error = Some(error.to_string());
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            this.update(cx, |app, cx| {
                let uuid = instance.uuid.clone();
                app.instances.push(instance);
                sort_instances(&mut app.instances);
                app.create_busy = false;
                app.create_modal_open = false;
                app.create_error = None;
                app.select_instance(uuid, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn choose_instance_zip(&mut self, cx: &mut Context<Self>) {
        if self.instance_import_loading || self.create_modal_busy() {
            return;
        }
        let handle = crate::services::tasks::spawn_blocking(move || {
            rfd::FileDialog::new()
                .add_filter(crate::services::i18n::t("filePicker.instanceZip"), &["zip"])
                .pick_file()
                .map(|path| path.to_string_lossy().to_string())
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some(path)) = handle.await else {
                return;
            };
            this.update(cx, |app, cx| {
                app.instance_import_loading = true;
                app.create_error = None;
                app.instance_import = None;
                cx.notify();
            })
            .ok();
            let analyze_path = path.clone();
            let result = crate::services::tasks::spawn_blocking(move || {
                let file = std::fs::File::open(&analyze_path).map_err(|e| e.to_string())?;
                let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
                let mut cub_name = None;
                for index in 0..archive.len() {
                    let entry = archive.by_index(index).map_err(|e| e.to_string())?;
                    let name = entry
                        .name()
                        .map(|name| name.replace('\\', "/"))
                        .unwrap_or_default();
                    if name == "instance.cub" || name.ends_with("/instance.cub") {
                        cub_name = Some(name);
                        break;
                    }
                }
                let mut detected_name = std::path::Path::new(&analyze_path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Instancia importada".to_string());
                let mut version_id = String::new();
                let mut warnings = Vec::new();
                let format_name = if let Some(cub_name) = cub_name {
                    let mut entry = archive
                        .by_name(&cub_name)
                        .map_err(|e| e.to_string())?;
                    let mut content = String::new();
                    std::io::Read::read_to_string(&mut entry, &mut content)
                        .map_err(|e| e.to_string())?;
                    let value: serde_json::Value =
                        serde_json::from_str(&content).map_err(|e| e.to_string())?;
                    if let Some(name) = value.get("name").and_then(|v| v.as_str()) {
                        detected_name = name.to_string();
                    }
                    if let Some(version) = value.get("version").and_then(|v| v.as_str()) {
                        version_id = version.to_string();
                    }
                    "CubicLauncher".to_string()
                } else {
                    warnings.push(
                        "El ZIP no contiene instance.cub; puede que no se pueda importar como instancia de CubicLauncher."
                            .to_string(),
                    );
                    "ZIP".to_string()
                };
                let game = if version_id.is_empty() {
                    None
                } else {
                    Some(zellkern::GameVersion::from_version_id(&version_id))
                };
                let loader = game.as_ref().map(|game| game.loader.name().to_string());
                let loader_version = game.as_ref().and_then(|game| match &game.loader {
                    zellkern::Loader::Fabric(v)
                    | zellkern::Loader::Quilt(v)
                    | zellkern::Loader::Forge(v)
                    | zellkern::Loader::NeoForge(v)
                    | zellkern::Loader::OptiFine(v) => Some(v.clone()),
                    zellkern::Loader::Vanilla => None,
                });
                Ok::<_, String>((
                    InstanceImportData {
                        file_path: Some(analyze_path),
                        format_name,
                        minecraft_version: game.map(|game| game.mc_version),
                        loader,
                        loader_version,
                        warnings,
                    },
                    detected_name,
                ))
            })
            .await;
            this.update(cx, |app, cx| {
                app.instance_import_loading = false;
                match result {
                    Ok(Ok((data, name))) => {
                        app.instance_import_name_value = name.clone();
                        app.instance_import_name
                            .update(cx, |input, cx| input.set_value(name, cx));
                        app.instance_import = Some(data);
                    }
                    Ok(Err(error)) => app.create_error = Some(error),
                    Err(error) => app.create_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn confirm_instance_import(&mut self, cx: &mut Context<Self>) {
        if self.create_modal_busy() {
            return;
        }
        let Some(data) = self.instance_import.clone() else {
            return;
        };
        let Some(path) = data.file_path.clone() else {
            return;
        };
        let name = self.instance_import_name_value.trim().to_string();
        if let Some(error) = self.validate_create_name_value(&name) {
            self.create_error = Some(error);
            cx.notify();
            return;
        }
        self.create_busy = true;
        self.create_error = None;
        cx.notify();
        let handle = crate::services::tasks::spawn(versions::import_instance_zip(path));
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            let instance = match result {
                Ok(Ok(mut instance)) => {
                    if instance.name != name
                        && let Ok(renamed) =
                            crate::services::instances::rename_instance(&instance.path, &name)
                    {
                        instance = renamed;
                    }
                    instance
                }
                Ok(Err(error)) => {
                    this.update(cx, |app, cx| {
                        app.create_busy = false;
                        app.create_error = Some(error);
                        cx.notify();
                    })
                    .ok();
                    return;
                }
                Err(error) => {
                    this.update(cx, |app, cx| {
                        app.create_busy = false;
                        app.create_error = Some(error.to_string());
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            this.update(cx, |app, cx| {
                app.instances.push(instance);
                sort_instances(&mut app.instances);
                app.create_busy = false;
                app.create_modal_open = false;
                app.create_error = None;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn cancel_instance_import(&mut self, cx: &mut Context<Self>) {
        self.instance_import = None;
        self.instance_import_loading = false;
        self.instance_import_name_value.clear();
        self.instance_import_name
            .update(cx, |input, cx| input.set_value("", cx));
        self.create_error = None;
        cx.notify();
    }

    pub(super) fn migration_names_valid(&self) -> bool {
        let mut used: HashSet<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let mut count = 0;
        for row in self.migration_rows.iter().filter(|row| row.selected) {
            count += 1;
            let trimmed = row.target_name.trim();
            if crate::services::instances::validate_instance_name(trimmed).is_err()
                || !used.insert(trimmed.to_string())
            {
                return false;
            }
        }
        count > 0
    }

    pub(super) fn migration_can_import(&self) -> bool {
        !self.migration_token.is_empty()
            && !self.migration_scanning
            && !self.migration_importing
            && self.migration_names_valid()
    }

    fn apply_migration_progress(&mut self, progress: migration::Progress) {
        let name = self
            .migration_rows
            .iter()
            .find(|row| row.id == progress.id)
            .map(|row| row.target_name.clone())
            .unwrap_or_default();
        let percent = if progress.total > 0 {
            ((progress.copied as f64 / progress.total as f64) * 100.0)
                .round()
                .min(100.0) as u8
        } else {
            0
        };
        self.migration_progress = Some(MigrationProgress {
            index: progress.index,
            count: progress.count,
            name,
            phase: progress.phase.to_string(),
            percent,
            file: (!progress.file.is_empty()).then_some(progress.file),
        });
    }

    fn apply_migration_scan(&mut self, scan: migration::Scan, cx: &mut Context<Self>) {
        let migration::Scan {
            token,
            candidates,
            issues,
        } = scan;
        self.migration_token = token;
        self.migration_issues = issues;
        let existing: Vec<String> = self.instances.iter().map(|i| i.name.clone()).collect();
        let names: Vec<String> = candidates
            .iter()
            .map(|candidate| candidate.suggested_name.clone())
            .collect();
        let suggestions = suggest_migration_names(&names, &existing, "Importada");
        self.migration_rows.clear();
        self.migration_name_inputs.clear();
        for (candidate, suggested) in candidates.into_iter().zip(suggestions) {
            let (mc_version, loader, loader_version) = match candidate.version.as_ref() {
                Some(version) => (
                    Some(version.mc_version.clone()),
                    Some(version.loader.name().to_string()),
                    version.loader.version().map(str::to_string),
                ),
                None => (None, None, None),
            };
            let selected = candidate.error.is_none() && candidate.version.is_some();
            let row = MigrationRow {
                id: candidate.id.clone(),
                name: candidate.name,
                mc_version,
                loader,
                loader_version,
                source: candidate.source.to_string_lossy().into_owned(),
                selected,
                target_name: suggested.clone(),
                error: candidate.error,
                reinstalls_components: candidate.reinstalls_components,
                shared_directory: candidate.shared_directory,
            };
            let row_id = row.id.clone();
            // Input solo para filas seleccionadas: una Entity por candidato escaneado,
            // sin importar cuántas se importen, era memoria retenida sin uso visible.
            if selected {
                let input = self.migration_name_input(cx, &row_id, &suggested);
                self.migration_name_inputs.insert(row_id, input);
            }
            self.migration_rows.push(row);
        }
        cx.notify();
    }

    fn migration_name_input(
        &self,
        cx: &mut Context<Self>,
        row_id: &str,
        suggested: &str,
    ) -> gpui::Entity<TextInput> {
        let tokens = self.tokens;
        let weak = cx.entity().downgrade();
        let input_id = row_id.to_string();
        let change_id = row_id.to_string();
        cx.new(|cx| {
            TextInput::new(
                cx,
                tokens,
                format!("migration-name-{input_id}"),
                "",
                suggested.to_string(),
            )
            .dense()
            .on_change(move |value, _window, app| {
                let truncated: String = value
                    .chars()
                    .take(crate::services::instances::MAX_INSTANCE_NAME_LEN)
                    .collect();
                if let Some(entity) = weak.upgrade() {
                    entity.update(app, |app, cx| {
                        let input_handle = app.migration_name_inputs.get(&change_id).cloned();
                        let needs_update = input_handle
                            .as_ref()
                            .is_some_and(|input| input.read(cx).value() != truncated.as_str());
                        if let Some(row) = app
                            .migration_rows
                            .iter_mut()
                            .find(|row| row.id == change_id)
                        {
                            row.target_name = truncated.clone();
                        }
                        if needs_update && let Some(input_handle) = input_handle {
                            cx.defer(move |cx| {
                                input_handle.update(cx, |input, cx| input.set_value(truncated, cx));
                            });
                        }
                        cx.notify();
                    });
                }
            })
        })
    }

    pub(super) fn select_migration_provider(&mut self, provider: String, cx: &mut Context<Self>) {
        if self.migration_importing || self.migration_scanning {
            return;
        }
        self.migration_provider = provider;
        self.reset_migration_session();
        cx.notify();
    }

    pub(super) fn scan_migration_provider(&mut self, cx: &mut Context<Self>) {
        self.start_migration_scan(None, cx);
    }

    fn start_migration_scan(&mut self, root: Option<String>, cx: &mut Context<Self>) {
        if self.migration_scanning || self.migration_importing {
            return;
        }
        self.release_migration_preview();
        self.migration_scan_generation = self.migration_scan_generation.wrapping_add(1);
        let generation = self.migration_scan_generation;
        self.migration_scanning = true;
        self.migration_scanned = false;
        self.migration_rows.clear();
        self.migration_name_inputs.clear();
        self.migration_issues.clear();
        self.migration_results.clear();
        self.create_error = None;
        self.migration_progress = None;
        self.migration_location = root.clone();
        cx.notify();
        let provider = migration::Provider::from_id(&self.migration_provider)
            .unwrap_or(migration::Provider::Official);
        let handle =
            crate::services::tasks::spawn(async move { migration::scan(provider, root).await });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if generation != app.migration_scan_generation || !app.create_modal_open {
                    if let Ok(Ok(scan)) = result {
                        migration::cancel(&scan.token);
                    }
                    return;
                }
                app.migration_scanning = false;
                app.migration_scanned = true;
                match result {
                    Ok(Ok(scan)) => app.apply_migration_scan(scan, cx),
                    Ok(Err(error)) => app.create_error = Some(error),
                    Err(error) => app.create_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn browse_migration_provider(&mut self, cx: &mut Context<Self>) {
        if self.migration_importing || self.migration_scanning {
            return;
        }
        let handle = crate::services::tasks::spawn_blocking(move || {
            rfd::FileDialog::new()
                .set_title(crate::services::i18n::t("migration.browse"))
                .pick_folder()
                .map(|path| path.to_string_lossy().to_string())
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Some(path)) = handle.await {
                this.update(cx, |app, cx| {
                    if app.create_modal_open && !app.migration_importing && !app.migration_scanning
                    {
                        app.start_migration_scan(Some(path), cx);
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn toggle_migration_row(&mut self, id: String, cx: &mut Context<Self>) {
        if self.migration_scanning || self.migration_importing || self.migration_token.is_empty() {
            return;
        }
        let (now_selected, target_name) = {
            let Some(row) = self.migration_rows.iter_mut().find(|row| row.id == id) else {
                return;
            };
            if !row.is_selectable() {
                return;
            }
            row.selected = !row.selected;
            (row.selected, row.target_name.clone())
        };
        if now_selected {
            if !self.migration_name_inputs.contains_key(&id) {
                let input = self.migration_name_input(cx, &id, &target_name);
                self.migration_name_inputs.insert(id, input);
            }
        } else {
            self.migration_name_inputs.remove(&id);
        }
        cx.notify();
    }

    pub(super) fn toggle_all_migration_rows(&mut self, cx: &mut Context<Self>) {
        if self.migration_scanning || self.migration_importing || self.migration_token.is_empty() {
            return;
        }
        let all_selected = self
            .migration_rows
            .iter()
            .all(|row| !row.is_selectable() || row.selected);
        let turning_on = !all_selected;
        for row in &mut self.migration_rows {
            row.selected = turning_on && row.is_selectable();
        }
        if turning_on {
            let missing: Vec<(String, String)> = self
                .migration_rows
                .iter()
                .filter(|row| row.selected && !self.migration_name_inputs.contains_key(&row.id))
                .map(|row| (row.id.clone(), row.target_name.clone()))
                .collect();
            for (id, target_name) in missing {
                let input = self.migration_name_input(cx, &id, &target_name);
                self.migration_name_inputs.insert(id, input);
            }
        } else {
            let _ = std::mem::take(&mut self.migration_name_inputs);
        }
        cx.notify();
    }

    pub(super) fn import_migration_rows(&mut self, cx: &mut Context<Self>) {
        if !self.migration_can_import() {
            return;
        }
        let selections: Vec<migration::Selection> = self
            .migration_rows
            .iter()
            .filter(|row| row.selected)
            .map(|row| migration::Selection {
                id: row.id.clone(),
                name: row.target_name.trim().to_string(),
            })
            .collect();
        if selections.is_empty() {
            return;
        }
        let token = self.migration_token.clone();
        self.migration_importing = true;
        self.migration_cancelling = false;
        self.create_error = None;
        self.migration_results.clear();
        for input in self.migration_name_inputs.values() {
            input.update(cx, |input, cx| input.set_disabled(true, cx));
        }
        cx.notify();
        let (progress_tx, mut progress_rx) =
            tokio::sync::mpsc::unbounded_channel::<migration::Progress>();
        let token_for_task = token.clone();
        let mut handle = crate::services::tasks::spawn(async move {
            migration::migrate(token_for_task, selections, move |progress| {
                let _ = progress_tx.send(progress);
            })
            .await
        });
        cx.spawn(async move |this, cx| {
            let mut rx_open = true;
            let result = loop {
                tokio::select! {
                    progress = progress_rx.recv(), if rx_open => {
                        match progress {
                            Some(progress) => {
                                this.update(cx, |app, cx| {
                                    if !app.migration_importing || app.migration_token != token {
                                        return;
                                    }
                                    app.apply_migration_progress(progress);
                                    cx.notify();
                                })
                                .ok();
                            }
                            None => rx_open = false,
                        }
                    }
                    result = &mut handle => break result,
                }
            };
            this.update(cx, |app, cx| {
                app.migration_importing = false;
                app.migration_cancelling = false;
                app.release_migration_preview();
                for input in app.migration_name_inputs.values() {
                    input.update(cx, |input, cx| input.set_disabled(true, cx));
                }
                match result {
                    Ok(Ok(items)) => {
                        app.migration_results = items
                            .into_iter()
                            .map(|item| MigrationResultItem {
                                id: item.id,
                                name: item.name,
                                status: item.status.to_string(),
                                error: item.error,
                            })
                            .collect();
                        app.migration_progress = None;
                        app.refresh_instances(cx);
                    }
                    Ok(Err(error)) => {
                        app.create_error = Some(error);
                        app.migration_progress = None;
                    }
                    Err(error) => {
                        app.create_error = Some(error.to_string());
                        app.migration_progress = None;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn cancel_migration(&mut self, cx: &mut Context<Self>) {
        if !self.migration_importing || self.migration_token.is_empty() || self.migration_cancelling
        {
            return;
        }
        migration::cancel(&self.migration_token);
        self.migration_cancelling = true;
        cx.notify();
    }

    pub(super) fn finish_migration(&mut self, cx: &mut Context<Self>) {
        self.reset_migration_session();
        self.create_mode = "choose".to_string();
        self.create_modal_open = false;
        cx.notify();
    }

    pub(super) fn submit_create_instance(&mut self, cx: &mut Context<Self>) {
        if self.create_busy {
            return;
        }
        let name = self.create_name.read(cx).value().trim().to_string();
        if let Some(message) = self.validate_create_name_value(&name) {
            self.create_name_error = Some(message.clone());
            self.create_error = Some(message);
            cx.notify();
            return;
        }
        let Some(mc_version) = self.create_mc.clone() else {
            self.create_error = Some("Selecciona una versión de Minecraft".to_string());
            cx.notify();
            return;
        };
        let loader = self.create_loader.clone();
        let loader_version = self.create_loader_version.clone();
        if loader != "vanilla" && loader_version.is_none() {
            self.create_error = Some("Selecciona una versión del loader".to_string());
            cx.notify();
            return;
        }
        let version_id =
            versions::final_version_id(&loader, &mc_version, loader_version.as_deref());
        let custom_icon = self.create_custom_icon.clone();
        let icon = if custom_icon.is_some() {
            None
        } else {
            self.create_icon.clone().or_else(|| {
                Some(match loader.as_str() {
                    "fabric" => "/images/instances/fabric.png".to_string(),
                    "forge" => "/images/instances/forge.png".to_string(),
                    "neoforge" => "/images/instances/neoforged.png".to_string(),
                    "quilt" => "/images/instances/quilt.png".to_string(),
                    "optifine" => "/images/instances/optifine.png".to_string(),
                    _ => "/images/instances/vanilla.png".to_string(),
                })
            })
        };
        self.create_busy = true;
        self.create_error = None;
        cx.notify();
        let handle =
            crate::services::tasks::spawn(versions::create_instance(name, version_id, icon));
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            let created = match result {
                Ok(Ok(mut instance)) => {
                    if let Some(source) = custom_icon.as_ref()
                        && let Ok(updated) =
                            crate::services::instances::upload_instance_icon(&instance.path, source)
                    {
                        instance = updated;
                    }
                    instance
                }
                Ok(Err(error)) => {
                    this.update(cx, |app, cx| {
                        app.create_busy = false;
                        app.create_error = Some(error);
                        cx.notify();
                    })
                    .ok();
                    return;
                }
                Err(error) => {
                    this.update(cx, |app, cx| {
                        app.create_busy = false;
                        app.create_error = Some(error.to_string());
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            this.update(cx, |app, cx| {
                app.instances.push(created);
                app.instances.sort_by(|a, b| {
                    b.pinned
                        .cmp(&a.pinned)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
                app.create_busy = false;
                app.create_modal_open = false;
                app.create_error = None;
                cx.notify();
            })
            .ok();
            crate::services::tasks::spawn(versions::install_version(
                loader,
                mc_version,
                loader_version,
            ));
        })
        .detach();
    }
}

fn suggest_migration_names(names: &[String], existing: &[String], fallback: &str) -> Vec<String> {
    let mut used: HashSet<String> = existing.iter().cloned().collect();
    let max_len = crate::services::instances::MAX_INSTANCE_NAME_LEN;
    names
        .iter()
        .map(|name| {
            let trimmed = name.trim();
            let base = if trimmed.is_empty() {
                fallback.to_string()
            } else {
                trimmed.chars().take(max_len).collect::<String>()
            };
            let mut candidate = base.clone();
            let mut index = 2;
            while used.contains(&candidate) {
                let suffix = format!(" ({index})");
                index += 1;
                let prefix_len = max_len.saturating_sub(suffix.chars().count());
                let prefix: String = base.chars().take(prefix_len).collect();
                candidate = format!("{}{}", prefix.trim_end(), suffix);
            }
            used.insert(candidate.clone());
            candidate
        })
        .collect()
}
