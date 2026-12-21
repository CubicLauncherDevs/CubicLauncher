use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnimationExt, App, Context, Entity, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::components::select::SelectOption;
use crate::services::launch::LaunchStatus;
use crate::services::market_types::{
    ContentType, DownloadInfo, LocalOperationReport, LocalSort, LocalSourceFilter,
    LocalStatusFilter, MarketFilters, MarketProject, MarketSort, MarketSource, MarketVersion,
    ModDto, ModOwnership, ModUpdateReport, ReplaceModRequest, UpdatePhase,
};
use crate::services::modpack::PackSummary;
use crate::views::market::state::{MarketState, MarketView, QuickInstallState, QuickStatus};

use super::CubicApp;

pub(super) enum MarketBatchAction {
    Delete,
    Toggle { enabled: bool },
    Add { source_path: String },
}

pub(super) struct MarketBatchItem {
    filename: String,
    action: MarketBatchAction,
    pre_error: Option<String>,
}

impl CubicApp {
    pub(super) fn sync_market_selects(&mut self, cx: &mut Context<Self>) {
        let filters = self.market.filters.clone();
        let local = filters.source == MarketSource::Local;
        let mods = self.market.content_type.is_mods();
        let active = self.market.selected_id.is_none() && !self.market.local_busy;
        let placeholder = if local {
            "Buscar por nombre, archivo o autor..."
        } else if filters.source == MarketSource::CurseForge {
            "Buscar en CurseForge..."
        } else {
            "Buscar en Modrinth..."
        };
        self.market
            .query
            .update(cx, |input, cx| input.set_placeholder(placeholder, cx));

        let (sort_options, sort_value) = if local {
            (
                vec![
                    SelectOption::new("name-asc", "Nombre A–Z"),
                    SelectOption::new("name-desc", "Nombre Z–A"),
                ],
                match filters.local_sort {
                    LocalSort::NameAsc => "name-asc",
                    LocalSort::NameDesc => "name-desc",
                }
                .to_string(),
            )
        } else {
            (
                vec![
                    SelectOption::new("auto", "Automático"),
                    SelectOption::new("relevance", "Relevancia"),
                    SelectOption::new("downloads", "Descargas"),
                    SelectOption::new("newest", "Más nuevos"),
                ],
                filters.sort.as_str().to_string(),
            )
        };
        self.market.sort_select.update(cx, |select, cx| {
            select.set_options(sort_options, cx);
            select.set_value(sort_value, cx);
            select.set_disabled(!active, cx);
        });

        let mut category_options = vec![SelectOption::new("", "Todas")];
        for category in crate::services::market_types::MARKET_CATEGORIES {
            category_options.push(SelectOption::new(
                category,
                crate::services::market_types::category_label(category),
            ));
        }
        let category_value = filters.category.clone().unwrap_or_default();
        self.market.category_select.update(cx, |select, cx| {
            select.set_options(category_options, cx);
            select.set_value(category_value, cx);
            select.set_disabled(!active || local || !mods, cx);
        });

        let local_source_options = vec![
            SelectOption::new("all", "Todas"),
            SelectOption::new("modrinth", "Modrinth"),
            SelectOption::new("curseforge", "CurseForge"),
            SelectOption::new("local", "Local"),
        ];
        let local_source_value = match filters.local_source {
            LocalSourceFilter::All => "all",
            LocalSourceFilter::Modrinth => "modrinth",
            LocalSourceFilter::CurseForge => "curseforge",
            LocalSourceFilter::Local => "local",
        }
        .to_string();
        self.market.local_source_select.update(cx, |select, cx| {
            select.set_options(local_source_options, cx);
            select.set_value(local_source_value, cx);
            select.set_disabled(!active || !local, cx);
        });

        let selected = self
            .market
            .selected_version(&filters.loader, &filters.game_version);
        let can_manage = self
            .market
            .selected_project
            .as_ref()
            .is_some_and(|project| {
                mods && project.installed.as_ref().is_some_and(|installed| {
                    installed.pack_name.is_none()
                        && !installed.pack_locked
                        && installed.project_id.is_some()
                        && matches!(
                            project.source,
                            MarketSource::Modrinth | MarketSource::CurseForge
                        )
                })
            });
        let compatible: Vec<MarketVersion> = self
            .market
            .detail_versions
            .iter()
            .filter(|version| {
                version.is_compatible_for(
                    self.market.content_type,
                    &filters.loader,
                    &filters.game_version,
                )
            })
            .cloned()
            .collect();
        let versions_to_show = if can_manage || !compatible.is_empty() {
            compatible.clone()
        } else {
            self.market.detail_versions.clone()
        };
        let version_options: Vec<SelectOption> = versions_to_show
            .iter()
            .map(|version| {
                let installed_suffix = if version.is_installed {
                    crate::services::i18n::t("market.modVersions.installedSuffix")
                } else {
                    String::new()
                };
                let subtitle = if compatible.is_empty() {
                    version
                        .game_versions
                        .iter()
                        .take(2)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                } else {
                    "Compatible".to_string()
                };
                SelectOption::new(
                    version.id.clone(),
                    format!(
                        "{}{} — {}",
                        version.version_number, installed_suffix, version.name
                    ),
                )
                .subtitle(subtitle)
            })
            .collect();
        let version_value = selected.map(|version| version.id).unwrap_or_default();
        let loading_versions = self.market.detail_loading;
        self.market.version_select.update(cx, |select, cx| {
            select.set_options(version_options, cx);
            select.set_value(version_value, cx);
            select.set_loading(loading_versions, cx);
        });
    }

    pub(super) fn enter_market(&mut self, section: &str, cx: &mut Context<Self>) {
        let Some(instance) = self
            .selected_instance
            .as_deref()
            .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
            .cloned()
        else {
            return;
        };
        let content_type = ContentType::parse(section);
        let (loader, game_version) =
            crate::services::market_types::parse_instance_version(&instance);
        let key = format!("{}:{}", instance.uuid, content_type.sub_dir());
        self.market.reset_for(
            key,
            content_type,
            MarketFilters::new(&loader, &game_version),
        );
        self.market
            .query
            .update(cx, |input, cx| input.set_value("", cx));
        self.sync_market_selects(cx);
        self.market_start_scan(true, cx);
        self.market_perform_search(true, None, cx);
        cx.notify();
    }

    pub(super) fn leave_market(&mut self, cx: &mut Context<Self>) {
        if self.market.key.is_empty() && self.market.selected_id.is_none() {
            return;
        }
        self.market
            .reset_for(String::new(), ContentType::Mods, MarketFilters::new("", ""));
        self.market.clear_images();
        cx.notify();
    }

    pub(super) fn market_start_scan(&mut self, silent: bool, cx: &mut Context<Self>) {
        let key = self.market.key.clone();
        if key.is_empty() {
            return;
        }
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let content_type = self.market.content_type;
        let generation = self.market.local_gen.wrapping_add(1);
        self.market.local_gen = generation;
        if !silent {
            self.market.local_loading = true;
        }
        self.market.error = None;
        let path_for_enrich = path.clone();
        let handle = crate::services::tasks::spawn(async move {
            let mods = crate::services::market_mods::list_local(&path, content_type).await;
            let pack = if content_type.is_mods() {
                crate::services::market_mods::modpack_summary(&path)
                    .await
                    .ok()
                    .flatten()
            } else {
                None
            };
            (mods, pack)
        });
        cx.spawn(async move |this, cx| {
            let (mods_result, pack) = handle
                .await
                .unwrap_or_else(|error| (Err(error.to_string()), None));
            this.update(cx, |app, cx| {
                if app.market.key != key || app.market.local_gen != generation {
                    return;
                }
                app.market.local_loading = false;
                match mods_result {
                    Ok(mods) => {
                        let needs_enrich = content_type.is_mods()
                            && mods
                                .iter()
                                .any(|item| item.source == "local" && !item.sha1.is_empty());
                        app.market_apply_local(mods, pack, cx);
                        if needs_enrich {
                            app.market_start_enrich(
                                key.clone(),
                                path_for_enrich.clone(),
                                content_type,
                                generation,
                                cx,
                            );
                        }
                    }
                    Err(error) => {
                        app.market.error = Some(error);
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_start_enrich(
        &mut self,
        key: String,
        path: String,
        content_type: ContentType,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        let handle = crate::services::tasks::spawn(async move {
            let _ = crate::services::market_mods::enrich_sources(&path, content_type).await;
            let mods = crate::services::market_mods::list_local(&path, content_type).await;
            let pack = if content_type.is_mods() {
                crate::services::market_mods::modpack_summary(&path)
                    .await
                    .ok()
                    .flatten()
            } else {
                None
            };
            (mods, pack)
        });
        cx.spawn(async move |this, cx| {
            let (mods_result, pack) = handle
                .await
                .unwrap_or_else(|error| (Err(error.to_string()), None));
            this.update(cx, |app, cx| {
                if app.market.key != key || app.market.local_gen != generation {
                    return;
                }
                if let Ok(mods) = mods_result {
                    app.market_apply_local(mods, pack, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_apply_local(
        &mut self,
        mods: Vec<ModDto>,
        pack: Option<PackSummary>,
        cx: &mut Context<Self>,
    ) {
        self.market.has_modpack = pack.is_some();
        let allowed: std::collections::HashSet<String> = mods
            .iter()
            .filter(|item| !item.pack_locked)
            .map(|item| item.filename.clone())
            .collect();
        self.market
            .checked_files
            .retain(|filename| allowed.contains(filename));
        self.market.local_projects = mods
            .iter()
            .cloned()
            .map(MarketProject::from_local_mod)
            .collect();
        self.market.local_mods = mods;
        if let Some(selected) = self.market.selected_project.clone() {
            if let Some(local) = self
                .market
                .local_projects
                .iter()
                .find(|item| item.id == selected.id)
                .cloned()
            {
                self.market.selected_project = Some(local);
            } else if selected.id.starts_with("local-") {
                self.market.selected_id = None;
                self.market.selected_project = None;
                self.market.detail_versions.clear();
                self.market.detail_full = None;
                self.market.detail_readme = None;
                self.market.detail_readme_base_url = None;
                self.market.detail_readme_images.clear();
                self.market.detail_readme_image_errors.clear();
                self.market.detail_loading = false;
                self.market.detail_error = None;
                self.market.override_version_id = None;
            } else if selected.source != MarketSource::Local {
                let project_key = selected.owner_project_id();
                let installed = self.market.local_mods.iter().find(|item| {
                    item.source_kind() == selected.source
                        && item.project_id.as_deref() == Some(project_key.as_str())
                });
                let mut updated = selected;
                updated.disabled = installed.is_some_and(|item| !item.enabled);
                updated.installed = installed.cloned();
                self.market.selected_project = Some(updated);
            }
        }
        self.sync_market_selects(cx);
        cx.notify();
    }

    pub(super) fn market_perform_search(
        &mut self,
        reset: bool,
        page_offset: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        if self.market.key.is_empty() {
            return;
        }
        tracing::info!(
            "market search reset={reset} · {}MB",
            crate::services::system::process_memory_mb()
        );
        if self.market.filters.source == MarketSource::Local {
            self.market.error = None;
            self.sync_market_selects(cx);
            cx.notify();
            return;
        }
        if !reset && (self.market.remote_loading || self.market.remote_loading_more) {
            return;
        }
        if reset {
            self.market.reset_remote();
            self.market.select_project(None, &[]);
        } else if (page_offset.is_none() && !self.market.remote_has_more)
            || self.market.remote_loading_more
        {
            return;
        }
        let key = self.market.key.clone();
        let generation = self.market.search_gen.wrapping_add(1);
        self.market.search_gen = generation;
        let offset = page_offset.unwrap_or(self.market.remote_offset);
        if reset {
            self.market.remote_loading = true;
        } else {
            self.market.remote_loading_more = true;
        }
        self.market.remote_pending = false;
        self.market.error = None;
        let filters = self.market.filters.clone();
        let content_type = self.market.content_type;
        let source = filters.source;
        let query = filters.query.trim().to_string();
        let loader = if content_type.is_mods() {
            filters.loader.clone()
        } else {
            String::new()
        };
        let game_version = filters.game_version.clone();
        let index = filters.sort.effective(&query).to_string();
        let category = filters.category.clone();
        let handle = crate::services::tasks::spawn(async move {
            match source {
                MarketSource::CurseForge => {
                    let category_id = if content_type.is_mods() {
                        category
                            .as_deref()
                            .and_then(crate::services::market_types::curseforge_category_id)
                            .map(|id| id.to_string())
                    } else {
                        None
                    };
                    crate::services::market_api::search_curseforge(
                        &query,
                        &loader,
                        &game_version,
                        category_id.as_deref(),
                        &index,
                        crate::services::market_types::PAGE_SIZE,
                        offset as u32,
                        content_type.curseforge_class_id(),
                    )
                    .await
                }
                _ => {
                    crate::services::market_api::search_modrinth(
                        &query,
                        &loader,
                        &game_version,
                        category.as_deref(),
                        &index,
                        crate::services::market_types::PAGE_SIZE,
                        offset as u32,
                        content_type.project_type(),
                    )
                    .await
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                if app.market.key != key || app.market.search_gen != generation {
                    return;
                }
                match result {
                    Ok((mapped, total)) => {
                        let count = mapped.len() as u64;
                        if reset {
                            app.market.remote_items = mapped;
                        } else {
                            for project in mapped {
                                if !app
                                    .market
                                    .remote_items
                                    .iter()
                                    .any(|existing| existing.id == project.id)
                                {
                                    app.market.remote_items.push(project);
                                }
                            }
                        }
                        app.market.remote_total = total;
                        app.market.remote_offset = offset + count;
                        app.market.remote_has_more = count > 0 && offset + count < total;
                        app.market.remote_failed_offset = None;
                        app.market.remote_loading = false;
                        app.market.remote_loading_more = false;
                        app.market.remote_pending = false;
                        let urls: Vec<String> = app
                            .market
                            .remote_items
                            .iter()
                            .filter_map(|project| project.icon_url.clone())
                            .collect();
                        app.market_request_icons(urls, cx);
                    }
                    Err(error) => {
                        app.market.remote_failed_offset = Some(offset);
                        app.market.error = Some(error);
                        app.market.remote_loading = false;
                        app.market.remote_loading_more = false;
                        app.market.remote_pending = false;
                    }
                }
                app.sync_market_selects(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_schedule_search(&mut self, cx: &mut Context<Self>) {
        if self.market.filters.source == MarketSource::Local {
            self.sync_market_selects(cx);
            cx.notify();
            return;
        }
        self.market.invalidate_search();
        let token = self.market.search_debounce.wrapping_add(1);
        self.market.search_debounce = token;
        self.market.remote_pending = true;
        self.market.select_project(None, &[]);
        self.sync_market_selects(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            this.update(cx, |app, cx| {
                if app.market.search_debounce == token {
                    app.market.remote_pending = false;
                    app.market_perform_search(true, None, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_on_query_change(&mut self, value: String, cx: &mut Context<Self>) {
        if self.market.filters.query == value {
            return;
        }
        self.market.filters.query = value;
        if self.market.filters.source == MarketSource::Local {
            self.market.select_project(None, &[]);
            self.market.checked_files.clear();
            self.market.reset_catalog_scroll();
            self.sync_market_selects(cx);
            cx.notify();
        } else {
            self.market_schedule_search(cx);
        }
    }

    pub(super) fn market_clear_query(&mut self, cx: &mut Context<Self>) {
        self.market
            .query
            .update(cx, |input, cx| input.set_value("", cx));
        self.market_on_query_change(String::new(), cx);
    }

    pub(super) fn market_set_source(&mut self, source: MarketSource, cx: &mut Context<Self>) {
        if self.market.filters.source == source {
            return;
        }
        self.market.invalidate_search();
        self.market.reset_remote();
        self.market.filters.source = source;
        self.market.checked_files.clear();
        self.market.select_project(None, &[]);
        let token = self.market.search_debounce.wrapping_add(1);
        self.market.search_debounce = token;
        self.market.remote_pending = true;
        let key = self.market.key.clone();
        self.sync_market_selects(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            this.update(cx, |app, cx| {
                if app.market.key != key || app.market.search_debounce != token {
                    return;
                }
                app.market.remote_pending = false;
                if source == MarketSource::Local {
                    if app.market.local_projects.is_empty() {
                        app.market_start_scan(false, cx);
                    } else {
                        app.sync_market_selects(cx);
                        cx.notify();
                    }
                } else {
                    app.market_start_scan(true, cx);
                    app.market_perform_search(true, None, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_on_sort_change(&mut self, value: String, cx: &mut Context<Self>) {
        if self.market.filters.source == MarketSource::Local {
            let sort = match value.as_str() {
                "name-desc" => LocalSort::NameDesc,
                _ => LocalSort::NameAsc,
            };
            if self.market.filters.local_sort != sort {
                self.market.filters.local_sort = sort;
                self.market.reset_catalog_scroll();
                cx.notify();
            }
            self.sync_market_selects(cx);
        } else {
            let sort = match value.as_str() {
                "relevance" => MarketSort::Relevance,
                "downloads" => MarketSort::Downloads,
                "newest" => MarketSort::Newest,
                _ => MarketSort::Auto,
            };
            if self.market.filters.sort != sort {
                self.market.filters.sort = sort;
                self.market_schedule_search(cx);
            }
        }
    }

    pub(super) fn market_on_category_change(&mut self, value: String, cx: &mut Context<Self>) {
        let category = if value.is_empty() { None } else { Some(value) };
        if self.market.filters.category == category {
            return;
        }
        self.market.filters.category = category;
        self.market_schedule_search(cx);
    }

    pub(super) fn market_on_local_source_change(&mut self, value: String, cx: &mut Context<Self>) {
        let source = match value.as_str() {
            "modrinth" => LocalSourceFilter::Modrinth,
            "curseforge" => LocalSourceFilter::CurseForge,
            "local" => LocalSourceFilter::Local,
            _ => LocalSourceFilter::All,
        };
        if self.market.filters.local_source == source {
            return;
        }
        self.market.filters.local_source = source;
        self.market.checked_files.clear();
        self.market.select_project(None, &[]);
        self.market.reset_catalog_scroll();
        self.sync_market_selects(cx);
        cx.notify();
    }

    pub(super) fn market_on_version_change(&mut self, value: String, cx: &mut Context<Self>) {
        if value.is_empty() {
            return;
        }
        self.market.override_version_id = Some(value);
        self.sync_market_selects(cx);
        cx.notify();
    }

    pub(super) fn market_set_ownership(&mut self, ownership: ModOwnership, cx: &mut Context<Self>) {
        if self.market.filters.local_ownership == ownership || self.market.local_busy {
            return;
        }
        self.market.filters.local_ownership = ownership;
        self.market.checked_files.clear();
        self.market.select_project(None, &[]);
        self.market.reset_catalog_scroll();
        cx.notify();
    }

    pub(super) fn market_set_status(&mut self, status: LocalStatusFilter, cx: &mut Context<Self>) {
        if !self.market.content_type.is_mods()
            || self.market.filters.local_status == status
            || self.market.local_busy
        {
            return;
        }
        self.market.filters.local_status = status;
        self.market.checked_files.clear();
        self.market.select_project(None, &[]);
        self.market.reset_catalog_scroll();
        cx.notify();
    }

    pub(super) fn market_clear_filters(&mut self, cx: &mut Context<Self>) {
        self.market.filters.category = None;
        self.market.filters.sort = MarketSort::Auto;
        self.market.filters.local_sort = LocalSort::NameAsc;
        self.market.filters.local_source = LocalSourceFilter::All;
        self.market.filters.local_status = LocalStatusFilter::All;
        self.market.filters.local_ownership = ModOwnership::Own;
        self.market.checked_files.clear();
        self.market.reset_catalog_scroll();
        if self.market.filters.source == MarketSource::Local {
            self.sync_market_selects(cx);
            cx.notify();
        } else {
            self.market_schedule_search(cx);
        }
    }

    pub(super) fn market_toggle_checked(&mut self, filename: String, cx: &mut Context<Self>) {
        if self.market.local_busy {
            return;
        }
        if self.market.checked_files.contains(&filename) {
            self.market.checked_files.remove(&filename);
        } else if self.market.local_projects.iter().any(|item| {
            item.installed
                .as_ref()
                .is_some_and(|installed| installed.filename == filename && !installed.pack_locked)
        }) {
            self.market.checked_files.insert(filename);
        }
        cx.notify();
    }

    pub(super) fn market_select_all_local(&mut self, cx: &mut Context<Self>) {
        if self.market.local_busy || self.market.filters.source != MarketSource::Local {
            return;
        }
        for item in self.market.local_filtered_items() {
            if let Some(installed) = item.installed
                && !installed.pack_locked
            {
                self.market.checked_files.insert(installed.filename);
            }
        }
        cx.notify();
    }

    pub(super) fn market_clear_selection(&mut self, cx: &mut Context<Self>) {
        if !self.market.local_busy {
            self.market.checked_files.clear();
            cx.notify();
        }
    }

    pub(super) fn market_refresh(&mut self, cx: &mut Context<Self>) {
        if self.market.local_busy {
            return;
        }
        if self.market.filters.source == MarketSource::Local {
            self.market_start_scan(false, cx);
        } else {
            self.market_perform_search(true, None, cx);
        }
    }

    pub(super) fn market_retry(&mut self, cx: &mut Context<Self>) {
        if self.market.filters.source == MarketSource::Local {
            self.market_start_scan(false, cx);
            return;
        }
        let reset = self.market.remote_items.is_empty();
        let offset = self.market.remote_failed_offset;
        self.market_perform_search(reset, offset, cx);
    }

    pub(super) fn market_load_more(&mut self, cx: &mut Context<Self>) {
        if self.market.selected_id.is_some()
            || self.market.error.is_some()
            || !self.market.remote_has_more
            || self.market.remote_loading
            || self.market.remote_loading_more
            || self.market.filters.source == MarketSource::Local
        {
            return;
        }
        self.market_perform_search(false, None, cx);
    }

    pub(super) fn market_request_icons(&mut self, urls: Vec<String>, cx: &mut Context<Self>) {
        let mut pending = Vec::new();
        for url in urls {
            if url.is_empty()
                || self.market.icons.contains_key(&url)
                || self.market.icon_requests.contains(&url)
            {
                continue;
            }
            if pending.iter().any(|existing: &String| existing == &url) {
                continue;
            }
            pending.push(url);
        }
        if pending.is_empty() {
            return;
        }
        let key = self.market.key.clone();
        for url in &pending {
            self.market.icon_requests.insert(url.clone());
        }
        let handle = crate::services::tasks::spawn(async move {
            crate::services::modpack_icons::fetch_images(
                pending,
                crate::services::modpack_icons::ICON_MAX_DIMENSION,
            )
            .await
        });
        cx.spawn(async move |this, cx| {
            let fetched = handle.await.unwrap_or_default();
            this.update(cx, |app, cx| {
                if app.market.key != key {
                    return;
                }
                let mut changed = false;
                for (url, image) in fetched {
                    app.market.icon_requests.remove(&url);
                    if let Some(image) = image {
                        // Cap: la grilla crece por páginas y sin límite retenía todos los iconos vistos.
                        if !app.market.icons.contains_key(&url)
                            && app.market.icons.len() >= 64
                            && let Some(oldest) = app.market.icons.keys().next().cloned()
                        {
                            app.market.icons.remove(&oldest);
                        }
                        app.market.icons.insert(url, image);
                        changed = true;
                    }
                }
                if changed {
                    if let Some(prompt) = app.market.dependency_prompt.as_mut() {
                        for dependency in &mut prompt.dependencies {
                            if let Some(url) = dependency.icon_url.as_ref()
                                && let Some(image) = app.market.icons.get(url).cloned()
                            {
                                dependency.icon_image = Some(image);
                            }
                        }
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_request_readme_images(
        &mut self,
        urls: Vec<String>,
        project_id: String,
        detail_gen: u64,
        cx: &mut Context<Self>,
    ) {
        if urls.is_empty() {
            return;
        }
        let key = self.market.key.clone();
        let handle = crate::services::tasks::spawn(async move {
            crate::services::modpack_icons::fetch_images(
                urls,
                crate::services::modpack_icons::IMAGE_MAX_DIMENSION,
            )
            .await
        });
        cx.spawn(async move |this, cx| {
            let fetched = handle.await.unwrap_or_default();
            this.update(cx, |app, cx| {
                if app.market.key != key
                    || app.market.detail_gen != detail_gen
                    || app.market.selected_id.as_deref() != Some(project_id.as_str())
                {
                    return;
                }
                let mut changed = false;
                for (url, image) in fetched {
                    if let Some(image) = image {
                        app.market.detail_readme_image_errors.remove(&url);
                        app.market.detail_readme_images.insert(url, image);
                        changed = true;
                    } else if app.market.detail_readme_image_errors.insert(url) {
                        changed = true;
                    }
                }
                if changed {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_select_project(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let items = self.market.display_items();
        self.market.select_project(id, &items);
        self.sync_market_selects(cx);
        if let Some(project) = self.market.selected_project.clone() {
            let urls = project.icon_url.iter().cloned().collect();
            self.market_request_icons(urls, cx);
            self.market_load_detail(project, cx);
        }
        cx.notify();
    }

    pub(super) fn market_load_detail(&mut self, project: MarketProject, cx: &mut Context<Self>) {
        let key = self.market.key.clone();
        if key.is_empty() {
            return;
        }
        let generation = self.market.detail_gen.wrapping_add(1);
        self.market.detail_gen = generation;
        self.market.detail_loading = true;
        self.market.detail_error = None;
        self.market.override_version_id = None;
        self.market.detail_full = None;
        self.market.detail_readme = None;
        self.market.detail_readme_base_url = None;
        self.market.detail_readme_images.clear();
        self.market.detail_readme_image_errors.clear();
        self.market.detail_versions.clear();
        self.market.detail_action_error = None;
        self.market.detail_installing = false;
        self.sync_market_selects(cx);
        cx.notify();

        let filters = self.market.filters.clone();
        let content_type = self.market.content_type;
        let mods = content_type.is_mods();
        let loader = if mods {
            filters.loader.clone()
        } else {
            String::new()
        };
        let game_version = filters.game_version.clone();
        let project_id_for_images = project.id.clone();
        let project_slug = project.slug.clone();
        let content_type_path = content_type.project_type();
        let source = project.source;

        if source == MarketSource::CurseForge {
            let project_id = project
                .curseforge_project_id
                .clone()
                .unwrap_or_else(|| project.id.clone());
            if project_id.is_empty() || project_id.parse::<u32>().is_err() {
                self.market.detail_loading = false;
                cx.notify();
                return;
            }
            let installed_file_id = project.curseforge_version_id.clone().or_else(|| {
                project
                    .installed
                    .as_ref()
                    .and_then(|md| md.version_id.clone())
            });
            let installed_sha1 = project
                .installed
                .as_ref()
                .map(|md| md.sha1.clone())
                .filter(|sha1| !sha1.is_empty());
            let handle = crate::services::tasks::spawn(async move {
                let full = crate::services::market_api::get_curseforge_project(&project_id).await;
                let distribution = full
                    .as_ref()
                    .map(|full| full.allow_mod_distribution)
                    .unwrap_or(true);
                let files = crate::services::market_api::get_curseforge_files(
                    &project_id,
                    &loader,
                    &game_version,
                    installed_file_id.as_deref(),
                    installed_sha1.as_deref(),
                    distribution,
                )
                .await;
                let description =
                    crate::services::market_api::get_curseforge_description(&project_id)
                        .await
                        .unwrap_or_default();
                (full, files, description)
            });
            cx.spawn(async move |this, cx| {
                let result = handle.await.unwrap_or_else(|error| {
                    (Err(error.to_string()), Err(String::new()), String::new())
                });
                this.update(cx, |app, cx| {
                    if app.market.key != key
                        || app.market.detail_gen != generation
                        || app.market.selected_id.as_deref() != Some(project_id_for_images.as_str())
                    {
                        return;
                    }
                    app.market.detail_loading = false;
                    match result {
                        (Ok(full), Ok(files), description) => {
                            app.market.detail_full = Some(full);
                            app.market.detail_versions = files;
                            if !description.trim().is_empty() {
                                let markdown =
                                    crate::components::markdown::html_to_markdown(&description);
                                let urls =
                                    crate::components::markdown::extract_image_urls(&markdown);
                                app.market.detail_readme = Some(markdown);
                                if !urls.is_empty() {
                                    app.market_request_readme_images(
                                        urls,
                                        project_id_for_images.clone(),
                                        generation,
                                        cx,
                                    );
                                }
                            }
                        }
                        (full, files, description) => {
                            if let Ok(full) = full {
                                app.market.detail_full = Some(full);
                            }
                            if let Ok(files) = files {
                                app.market.detail_versions = files;
                                if !description.trim().is_empty() {
                                    let markdown =
                                        crate::components::markdown::html_to_markdown(&description);
                                    let urls =
                                        crate::components::markdown::extract_image_urls(&markdown);
                                    app.market.detail_readme = Some(markdown);
                                    if !urls.is_empty() {
                                        app.market_request_readme_images(
                                            urls,
                                            project_id_for_images.clone(),
                                            generation,
                                            cx,
                                        );
                                    }
                                }
                            } else {
                                app.market.detail_error = Some(
                                    "No se pudieron cargar los detalles del proyecto.".to_string(),
                                );
                            }
                        }
                    }
                    app.sync_market_selects(cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
            return;
        }

        let modrinth_project_id = project
            .modrinth_project_id
            .clone()
            .or_else(|| (source == MarketSource::Modrinth).then(|| project.id.clone()));
        let Some(modrinth_project_id) = modrinth_project_id else {
            self.market.detail_loading = false;
            cx.notify();
            return;
        };
        let installed_version_id = project.modrinth_version_id.clone().or_else(|| {
            project
                .installed
                .as_ref()
                .and_then(|md| md.version_id.clone())
        });
        let installed_sha1 = project
            .installed
            .as_ref()
            .map(|md| md.sha1.clone())
            .filter(|sha1| !sha1.is_empty());
        let handle = crate::services::tasks::spawn(async move {
            let full =
                crate::services::market_api::get_modrinth_project(&modrinth_project_id).await;
            let versions = crate::services::market_api::get_modrinth_versions(
                &modrinth_project_id,
                &loader,
                &game_version,
                installed_version_id.as_deref(),
                installed_sha1.as_deref(),
            )
            .await;
            (full, versions)
        });
        cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| (Err(error.to_string()), Err(String::new())));
            this.update(cx, |app, cx| {
                if app.market.key != key
                    || app.market.detail_gen != generation
                    || app.market.selected_id.as_deref() != Some(project_id_for_images.as_str())
                {
                    return;
                }
                app.market.detail_loading = false;
                match result {
                    (Ok(full), Ok(versions)) => {
                        let base_url = full
                            .slug
                            .as_deref()
                            .or(project_slug.as_deref())
                            .map(|slug| format!("https://modrinth.com/{content_type_path}/{slug}"));
                        if let Some(body) = full.body.clone().filter(|body| !body.trim().is_empty())
                        {
                            let urls = crate::components::markdown::extract_image_urls_with_base(
                                &body,
                                base_url.as_deref(),
                            );
                            app.market.detail_readme = Some(body);
                            app.market.detail_readme_base_url = base_url;
                            if !urls.is_empty() {
                                app.market_request_readme_images(
                                    urls,
                                    project_id_for_images.clone(),
                                    generation,
                                    cx,
                                );
                            }
                        }
                        app.market.detail_full = Some(full);
                        app.market.detail_versions = versions;
                    }
                    _ => {
                        app.market.detail_error =
                            Some("No se pudieron cargar los detalles del proyecto.".to_string());
                    }
                }
                app.sync_market_selects(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_toggle_optional(&mut self, key: String, cx: &mut Context<Self>) {
        let busy = self
            .market
            .dependency_prompt
            .as_ref()
            .is_some_and(|prompt| prompt.busy);
        if busy {
            return;
        }
        if !self.market.selected_optional_keys.remove(&key) {
            self.market.selected_optional_keys.insert(key);
        }
        cx.notify();
    }

    pub(super) fn market_cancel_dependencies(&mut self, cx: &mut Context<Self>) {
        let busy = self
            .market
            .dependency_prompt
            .as_ref()
            .is_some_and(|prompt| prompt.busy);
        if busy {
            return;
        }
        self.market.dependency_gen = self.market.dependency_gen.wrapping_add(1);
        self.market.dependency_prompt = None;
        self.market.selected_optional_keys.clear();
        cx.notify();
    }

    pub(super) fn market_close_detail(&mut self, cx: &mut Context<Self>) {
        self.market.select_project(None, &[]);
        self.sync_market_selects(cx);
        cx.notify();
    }

    pub(super) fn market_open_url(&self, url: String) {
        let _ = open::that_detached(url);
    }

    pub(super) fn instance_is_busy(&self) -> bool {
        matches!(
            self.launch_state,
            LaunchStatus::Starting | LaunchStatus::Started
        )
    }

    pub(super) fn market_set_view(&mut self, view: MarketView, cx: &mut Context<Self>) {
        self.market.local_view = view;
        self.market.reset_catalog_scroll();
        cx.notify();
    }

    pub(super) fn market_open_folder(&self) {
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let sub = self.market.content_type.sub_dir();
        crate::services::tasks::spawn_blocking(move || {
            crate::services::instances::open_instance_dir(&path, Some(sub));
        });
    }

    pub(super) fn market_manage_local(
        &mut self,
        action: &'static str,
        filenames: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if self.market.local_busy
            || self.market.quick_busy()
            || filenames.is_empty()
            || self.instance_is_busy()
            || (action != "delete" && !self.market.content_type.is_mods())
        {
            return;
        }
        let mut seen = std::collections::HashSet::new();
        let mut items = Vec::new();
        for filename in filenames {
            if !seen.insert(filename.clone()) {
                continue;
            }
            let Some(item) = self
                .market
                .local_projects
                .iter()
                .find(|project| {
                    project
                        .installed
                        .as_ref()
                        .is_some_and(|installed| installed.filename == filename)
                })
                .cloned()
            else {
                continue;
            };
            let Some(installed) = item.installed else {
                continue;
            };
            if action == "delete" {
                let pre_error = installed.pack_locked.then(|| {
                    "Este mod está protegido. Desbloquea el pack para modificarlo.".to_string()
                });
                items.push(MarketBatchItem {
                    filename,
                    action: MarketBatchAction::Delete,
                    pre_error,
                });
                continue;
            }
            let enabled = action == "enable";
            let renamed = crate::services::market_mods::disabled_filename(&filename, enabled);
            let pre_error = if installed.pack_locked {
                Some("Este mod está protegido. Desbloquea el pack para modificarlo.".to_string())
            } else if renamed != filename
                && self.market.local_projects.iter().any(|project| {
                    project
                        .installed
                        .as_ref()
                        .is_some_and(|other| other.filename == renamed)
                })
            {
                Some(
                    "Ya existe un archivo con ese nombre. Se ha omitido para conservar el existente."
                        .to_string(),
                )
            } else {
                None
            };
            items.push(MarketBatchItem {
                filename,
                action: MarketBatchAction::Toggle { enabled },
                pre_error,
            });
        }
        if !items.is_empty() {
            self.market_run_batch(items, cx);
        }
    }

    pub(super) fn market_run_batch(&mut self, items: Vec<MarketBatchItem>, cx: &mut Context<Self>) {
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let content_type = self.market.content_type;
        let key = self.market.key.clone();
        let total = items.len();
        self.market.local_busy = true;
        self.market.local_report = Some(LocalOperationReport {
            total,
            ..Default::default()
        });
        self.sync_market_selects(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            for item in items {
                let still_active = this
                    .update(cx, |app, _| app.market.key == key)
                    .unwrap_or(false);
                if !still_active {
                    break;
                }
                let filename = item.filename;
                let action = item.action;
                let toggle_enabled = match &action {
                    MarketBatchAction::Toggle { enabled } => Some(*enabled),
                    _ => None,
                };
                let result = if let Some(error) = item.pre_error {
                    Err(error)
                } else {
                    let path = path.clone();
                    let filename_for_task = filename.clone();
                    match action {
                        MarketBatchAction::Delete => {
                            let path = path.clone();
                            crate::services::tasks::spawn(async move {
                                crate::services::market_mods::delete_file(
                                    &path,
                                    content_type,
                                    &filename_for_task,
                                )
                                .await
                            })
                            .await
                            .unwrap_or_else(|error| Err(error.to_string()))
                        }
                        MarketBatchAction::Toggle { enabled } => {
                            let path = path.clone();
                            crate::services::tasks::spawn(async move {
                                crate::services::market_mods::toggle_mod(
                                    &path,
                                    &filename_for_task,
                                    enabled,
                                )
                                .await
                            })
                            .await
                            .unwrap_or_else(|error| Err(error.to_string()))
                        }
                        MarketBatchAction::Add { source_path } => {
                            let path = path.clone();
                            crate::services::tasks::spawn(async move {
                                crate::services::market_mods::add_file(
                                    &path,
                                    content_type,
                                    &source_path,
                                )
                                .await
                            })
                            .await
                            .unwrap_or_else(|error| Err(error.to_string()))
                        }
                    }
                };
                this.update(cx, |app, cx| {
                    if app.market.key != key {
                        return;
                    }
                    let Some(report) = app.market.local_report.as_mut() else {
                        return;
                    };
                    report.completed += 1;
                    match result {
                        Ok(()) => {
                            report.succeeded += 1;
                            app.market.checked_files.remove(&filename);
                            if let Some(enabled) = toggle_enabled {
                                let renamed = crate::services::market_mods::disabled_filename(
                                    &filename, enabled,
                                );
                                let old_id = format!("local-{filename}");
                                if app.market.selected_id.as_deref() == Some(old_id.as_str()) {
                                    let new_id = format!("local-{renamed}");
                                    app.market.selected_id = Some(new_id.clone());
                                    if let Some(selected) = app.market.selected_project.as_mut() {
                                        selected.id = new_id;
                                    }
                                }
                            }
                        }
                        Err(error) => {
                            report.failures.push((filename, error));
                        }
                    }
                    cx.notify();
                })
                .ok();
            }
            this.update(cx, |app, cx| {
                if app.market.key != key {
                    return;
                }
                app.market.local_busy = false;
                app.sync_market_selects(cx);
                app.market_start_scan(true, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_import_paths(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        if self.market.local_busy || self.instance_is_busy() || paths.is_empty() {
            return;
        }
        let mods = self.market.content_type.is_mods();
        let mut existing: std::collections::HashSet<String> = self
            .market
            .local_mods
            .iter()
            .map(|item| item.filename.clone())
            .collect();
        let mut seen = std::collections::HashSet::new();
        let mut items = Vec::new();
        for source_path in paths {
            if !seen.insert(source_path.clone()) {
                continue;
            }
            let filename = std::path::Path::new(&source_path)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            let lower = filename.to_lowercase();
            let valid_extension = if mods {
                lower.ends_with(".jar") || lower.ends_with(".jar.disabled")
            } else {
                lower.ends_with(".zip")
            };
            let pre_error = if filename.is_empty() || !valid_extension {
                Some(
                    "Formato no compatible con este apartado. Usa .jar para mods y .zip para paquetes."
                        .to_string(),
                )
            } else if crate::services::market_deps::targets_protected_mod(
                &self.market.local_mods,
                &filename,
                None,
            ) {
                Some("Este mod está protegido. Desbloquea el pack para modificarlo.".to_string())
            } else if existing.contains(&filename) {
                Some(
                    "Ya existe un archivo con ese nombre. Se ha omitido para conservar el existente."
                        .to_string(),
                )
            } else {
                existing.insert(filename.clone());
                None
            };
            items.push(MarketBatchItem {
                filename,
                action: MarketBatchAction::Add { source_path },
                pre_error,
            });
        }
        if !items.is_empty() {
            self.market_run_batch(items, cx);
        }
    }

    pub(super) fn market_request_delete(&mut self, filenames: Vec<String>, cx: &mut Context<Self>) {
        if self.market.local_busy
            || self.market.quick_busy()
            || filenames.is_empty()
            || self.instance_is_busy()
        {
            return;
        }
        let mut seen = std::collections::HashSet::new();
        let filenames: Vec<String> = filenames
            .into_iter()
            .filter(|filename| seen.insert(filename.clone()))
            .collect();
        let preview = filenames
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        let more = if filenames.len() > 5 { "\n…" } else { "" };
        let message = format!(
            "{}\n\n{}{}",
            crate::services::i18n::t_params(
                "market.manage.deleteConfirm",
                &[("count", &filenames.len().to_string())]
            ),
            preview,
            more
        );
        let handle = crate::services::tasks::spawn_blocking(move || {
            rfd::MessageDialog::new()
                .set_title(crate::services::i18n::t("market.manage.deleteSelected"))
                .set_description(message)
                .set_buttons(rfd::MessageButtons::OkCancel)
                .show()
                == rfd::MessageDialogResult::Ok
        });
        cx.spawn(async move |this, cx| {
            let confirmed = handle.await.unwrap_or(false);
            if confirmed {
                this.update(cx, |app, cx| {
                    app.market_manage_local("delete", filenames, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn market_choose_add_files(&mut self, cx: &mut Context<Self>) {
        if self.market.local_busy || self.instance_is_busy() {
            return;
        }
        let mods = self.market.content_type.is_mods();
        let handle = crate::services::tasks::spawn_blocking(move || {
            let extensions: &[&str] = if mods { &["jar", "disabled"] } else { &["zip"] };
            rfd::FileDialog::new()
                .add_filter(
                    crate::services::i18n::t("market.filter.tabLocal"),
                    extensions,
                )
                .pick_files()
                .unwrap_or_default()
                .into_iter()
                .map(|path| path.to_string_lossy().to_string())
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let paths = handle.await.unwrap_or_default();
            if !paths.is_empty() {
                this.update(cx, |app, cx| app.market_import_paths(paths, cx))
                    .ok();
            }
        })
        .detach();
    }

    pub(super) fn market_copy_failures(&mut self, update: bool, cx: &mut Context<Self>) {
        let text = if update {
            self.market
                .update_report
                .as_ref()
                .map(|report| {
                    report
                        .failures
                        .iter()
                        .map(|(filename, error)| format!("{filename}: {error}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default()
        } else {
            self.market
                .local_report
                .as_ref()
                .map(|report| {
                    report
                        .failures
                        .iter()
                        .map(|(filename, error)| format!("{filename}: {error}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default()
        };
        if !text.is_empty() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
    }

    pub(super) fn market_cancel_updates(&mut self, cx: &mut Context<Self>) {
        if self.market.update_busy {
            self.market
                .cancel_updates
                .store(true, std::sync::atomic::Ordering::SeqCst);
            cx.notify();
        }
    }

    pub(super) fn market_update_mods(
        &mut self,
        filenames: Option<Vec<String>>,
        cx: &mut Context<Self>,
    ) {
        if self.market.local_busy
            || self.market.quick_busy()
            || !self.market.content_type.is_mods()
            || self.instance_is_busy()
        {
            return;
        }
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let key = self.market.key.clone();
        let loader = self.market.filters.loader.clone();
        let game_version = self.market.filters.game_version.clone();
        let cancel_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.market.cancel_updates = cancel_flag.clone();
        self.market.local_busy = true;
        self.market.update_busy = true;
        self.market.local_report = None;
        self.market.update_report = Some(ModUpdateReport {
            phase: Some(UpdatePhase::Checking),
            ..Default::default()
        });
        self.sync_market_selects(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut report = ModUpdateReport {
                phase: Some(UpdatePhase::Checking),
                ..Default::default()
            };
            let list_handle = {
                let path = path.clone();
                crate::services::tasks::spawn(async move {
                    crate::services::market_mods::list_local(&path, ContentType::Mods).await
                })
            };
            let mods_result = list_handle
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            let mods = match mods_result {
                Ok(mods) => mods,
                Err(error) => {
                    report.failures.push(("Instancia".to_string(), error));
                    report.phase = None;
                    this.update(cx, |app, cx| {
                        if app.market.key == key {
                            app.market.update_report = Some(report);
                            app.market.update_busy = false;
                            app.market.local_busy = false;
                            app.sync_market_selects(cx);
                            cx.notify();
                        }
                    })
                    .ok();
                    return;
                }
            };
            let requested_count = match &filenames {
                Some(list) => mods
                    .iter()
                    .filter(|item| list.contains(&item.filename))
                    .count(),
                None => mods.len(),
            };
            let targets: Vec<ModDto> = mods
                .iter()
                .filter(|item| match &filenames {
                    Some(list) => list.contains(&item.filename),
                    None => true,
                })
                .filter(|item| crate::services::market_deps::can_update_own_mod(item))
                .cloned()
                .collect();
            report.total = targets.len();
            report.skipped = requested_count.saturating_sub(targets.len());
            this.update(cx, |app, cx| {
                if app.market.key == key {
                    app.market.update_report = Some(report.clone());
                    cx.notify();
                }
            })
            .ok();

            for target in targets {
                if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let still_active = this
                    .update(cx, |app, _| app.market.key == key)
                    .unwrap_or(false);
                if !still_active {
                    return;
                }
                report.current_file = Some(target.filename.clone());
                report.phase = Some(UpdatePhase::Checking);
                this.update(cx, |app, cx| {
                    if app.market.key == key {
                        app.market.update_report = Some(report.clone());
                        cx.notify();
                    }
                })
                .ok();
                let list_handle = {
                    let path = path.clone();
                    crate::services::tasks::spawn(async move {
                        crate::services::market_mods::list_local(&path, ContentType::Mods).await
                    })
                };
                let fresh = match list_handle.await.unwrap_or_else(|e| Err(e.to_string())) {
                    Ok(mods) => mods,
                    Err(error) => {
                        report.failures.push((target.filename.clone(), error));
                        report.completed += 1;
                        continue;
                    }
                };
                let Some(mod_item) = fresh.into_iter().find(|item| {
                    item.source == target.source && item.project_id == target.project_id
                }) else {
                    report.skipped += 1;
                    report.completed += 1;
                    continue;
                };
                if !crate::services::market_deps::can_update_own_mod(&mod_item) {
                    report.skipped += 1;
                    report.completed += 1;
                    continue;
                }
                report.current_file = Some(mod_item.filename.clone());
                let project = MarketProject::from_local_mod(mod_item.clone());
                let versions_handle = {
                    let project = project.clone();
                    let loader = loader.clone();
                    let game_version = game_version.clone();
                    crate::services::tasks::spawn(async move {
                        crate::services::market_api::get_market_versions(
                            &project,
                            ContentType::Mods,
                            &loader,
                            &game_version,
                        )
                        .await
                    })
                };
                let versions = match versions_handle
                    .await
                    .unwrap_or_else(|error| Err(error.to_string()))
                {
                    Ok(versions) => versions,
                    Err(error) => {
                        report.failures.push((mod_item.filename.clone(), error));
                        report.completed += 1;
                        continue;
                    }
                };
                let (status, candidate) = crate::services::market_deps::latest_mod_update(
                    &versions,
                    &loader,
                    &game_version,
                );
                let Some(version) = candidate else {
                    match status {
                        crate::services::market_deps::UpdateStatus::Current => report.current += 1,
                        _ => report.skipped += 1,
                    }
                    report.completed += 1;
                    continue;
                };
                report.phase = Some(UpdatePhase::Updating);
                report.current_file = Some(mod_item.filename.clone());
                this.update(cx, |app, cx| {
                    if app.market.key == key {
                        app.market.update_report = Some(report.clone());
                        cx.notify();
                    }
                })
                .ok();
                let replace_handle = {
                    let path = path.clone();
                    let request = ReplaceModRequest {
                        filename: mod_item.filename.clone(),
                        expected_sha1: mod_item.sha1.clone(),
                        source: mod_item.source.clone(),
                        project_id: mod_item.project_id.clone().unwrap_or_default(),
                        version_id: version.id.clone(),
                    };
                    crate::services::tasks::spawn(async move {
                        crate::services::market_mods::replace_mod(&path, &request).await
                    })
                };
                match replace_handle
                    .await
                    .unwrap_or_else(|error| Err(error.to_string()))
                {
                    Ok(new_filename) => {
                        report.updated += 1;
                        let old_filename = mod_item.filename.clone();
                        this.update(cx, |app, cx| {
                            if app.market.key != key {
                                return;
                            }
                            app.market.checked_files.remove(&old_filename);
                            let old_id = format!("local-{old_filename}");
                            if app.market.selected_id.as_deref() == Some(old_id.as_str()) {
                                let new_id = format!("local-{new_filename}");
                                app.market.selected_id = Some(new_id.clone());
                                if let Some(selected) = app.market.selected_project.as_mut() {
                                    selected.id = new_id;
                                }
                            }
                            app.market_start_scan(true, cx);
                        })
                        .ok();
                    }
                    Err(error) => {
                        report.failures.push((mod_item.filename.clone(), error));
                    }
                }
                report.completed += 1;
                this.update(cx, |app, cx| {
                    if app.market.key == key {
                        app.market.update_report = Some(report.clone());
                        cx.notify();
                    }
                })
                .ok();
            }
            if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                report.cancelled = true;
                report.skipped += report.total.saturating_sub(report.completed);
            }
            report.current_file = None;
            report.phase = None;
            this.update(cx, |app, cx| {
                if app.market.key != key {
                    return;
                }
                app.market.update_report = Some(report);
                app.market.update_busy = false;
                app.market.local_busy = false;
                app.sync_market_selects(cx);
                app.market_start_scan(true, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn open_market_dependency_prompt(
        &mut self,
        project: MarketProject,
        version: MarketVersion,
        dependencies: Vec<crate::services::market_types::ResolvedDependency>,
        origin: crate::services::market_types::PromptOrigin,
        cx: &mut Context<Self>,
    ) {
        let urls: Vec<String> = dependencies
            .iter()
            .filter_map(|dependency| dependency.icon_url.clone())
            .collect();
        self.market.dependency_gen = self.market.dependency_gen.wrapping_add(1);
        self.market.selected_optional_keys.clear();
        self.market.dependency_prompt = Some(crate::services::market_types::DependencyPrompt {
            project,
            version,
            dependencies,
            origin,
            busy: false,
            error: None,
        });
        self.market_request_icons(urls, cx);
        cx.notify();
    }

    pub(super) fn market_install_quick(&mut self, project_id: String, cx: &mut Context<Self>) {
        if self.market.local_busy
            || self.market.quick_busy()
            || self.market.dependency_prompt.is_some()
            || self.instance_is_busy()
        {
            return;
        }
        let Some(project) = self
            .market
            .display_items()
            .into_iter()
            .find(|project| project.id == project_id)
        else {
            return;
        };
        if project.installed.is_some() {
            return;
        }
        let key = MarketState::install_key(&project);
        if !project.redistribution_allowed {
            self.market.quick_state = Some(QuickInstallState {
                key,
                status: QuickStatus::Error,
                error: Some(
                    "El autor de este mod no permite descargarlo desde otro launcher. Descarganlo desde CurseForge e importalo con «Añadir archivos»."
                        .to_string(),
                ),
            });
            cx.notify();
            return;
        }
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let market_key = self.market.key.clone();
        let content_type = self.market.content_type;
        let loader = self.market.filters.loader.clone();
        let game_version = self.market.filters.game_version.clone();
        self.market.quick_state = Some(QuickInstallState {
            key: key.clone(),
            status: QuickStatus::Preparing,
            error: None,
        });
        cx.notify();
        let plan_project = project.clone();
        let plan_loader = loader.clone();
        let plan_game_version = game_version.clone();
        let plan_handle = crate::services::tasks::spawn(async move {
            crate::services::market_flow::plan_quick(
                &path,
                content_type,
                &plan_loader,
                &plan_game_version,
                &plan_project,
            )
            .await
        });
        cx.spawn(async move |this, cx| {
            let result = plan_handle
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            enum Next {
                Confirm {
                    project: Box<MarketProject>,
                    version: Box<MarketVersion>,
                    queue: Vec<DownloadInfo>,
                    path: String,
                },
                None,
            }
            let next = this
                .update(cx, |app, cx| {
                    if app.market.key != market_key {
                        return Next::None;
                    }
                    match result {
                        Err(error) => {
                            if let Some(state) = app.market.quick_state.as_mut() {
                                state.status = QuickStatus::Error;
                                state.error = Some(error);
                            }
                            cx.notify();
                            Next::None
                        }
                        Ok(crate::services::market_flow::QuickPlan::AlreadyInstalled) => {
                            app.market.quick_state = None;
                            app.market_start_scan(true, cx);
                            cx.notify();
                            Next::None
                        }
                        Ok(crate::services::market_flow::QuickPlan::Ready { version, queue }) => {
                            if let Some(state) = app.market.quick_state.as_mut() {
                                state.status = QuickStatus::Installing;
                                state.error = None;
                            }
                            cx.notify();
                            Next::Confirm {
                                project: Box::new(project.clone()),
                                version: Box::new(version),
                                queue,
                                path: app
                                    .selected_instance_info()
                                    .map(|(_, path)| path)
                                    .unwrap_or_default(),
                            }
                        }
                        Ok(crate::services::market_flow::QuickPlan::Prompt {
                            version,
                            queue: _,
                            dependencies,
                        }) => {
                            app.market.quick_state = None;
                            app.open_market_dependency_prompt(
                                project.clone(),
                                version,
                                dependencies,
                                crate::services::market_types::PromptOrigin::Quick,
                                cx,
                            );
                            cx.notify();
                            Next::None
                        }
                    }
                })
                .unwrap_or(Next::None);
            let Next::Confirm {
                project,
                version,
                queue,
                path,
            } = next
            else {
                return;
            };
            let project_for_update = project.as_ref().clone();
            let confirm_handle = crate::services::tasks::spawn(async move {
                crate::services::market_flow::confirm_install(
                    crate::services::market_flow::InstallTarget {
                        instance_path: &path,
                        content_type,
                        loader: &loader,
                        game_version: &game_version,
                        project: project.as_ref(),
                        version: version.as_ref(),
                    },
                    &queue,
                    &[],
                )
                .await
            });
            let result = confirm_handle
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                if app.market.key != market_key {
                    return;
                }
                match result {
                    Ok(_) => {
                        app.market.quick_state = None;
                        app.market_start_scan(true, cx);
                        if app.market.selected_id.as_deref() == Some(project_for_update.id.as_str())
                        {
                            app.market_load_detail(project_for_update, cx);
                        }
                        cx.notify();
                    }
                    Err(error) => {
                        if let Some(state) = app.market.quick_state.as_mut() {
                            state.status = QuickStatus::Error;
                            state.error = Some(error);
                        }
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_install_detail(&mut self, cx: &mut Context<Self>) {
        if self.market.local_busy
            || self.market.quick_busy()
            || self.market.detail_installing
            || self.instance_is_busy()
        {
            return;
        }
        let Some(project) = self.market.selected_project.clone() else {
            return;
        };
        let loader = self.market.filters.loader.clone();
        let game_version = self.market.filters.game_version.clone();
        let content_type = self.market.content_type;
        let Some(version) = self.market.selected_version(&loader, &game_version) else {
            return;
        };
        let can_manage = self.market.content_type.is_mods()
            && project.installed.as_ref().is_some_and(|installed| {
                installed.pack_name.is_none()
                    && !installed.pack_locked
                    && installed.project_id.is_some()
                    && matches!(
                        project.source,
                        MarketSource::Modrinth | MarketSource::CurseForge
                    )
            });
        if let Some(installed) = project.installed.as_ref() {
            if installed.pack_locked || installed.pack_name.is_some() {
                return;
            }
            if !can_manage
                || version.is_installed
                || !version.is_compatible_for(content_type, &loader, &game_version)
                || installed.sha1.is_empty()
            {
                return;
            }
        }
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let key = self.market.key.clone();
        self.market.detail_installing = true;
        self.market.detail_action_error = None;
        cx.notify();
        let plan_project = project.clone();
        let plan_version = version.clone();
        let plan_loader = loader.clone();
        let plan_game_version = game_version.clone();
        let plan_handle = crate::services::tasks::spawn(async move {
            let prepared = crate::services::market_flow::prepare_install(
                &path,
                content_type,
                &plan_loader,
                &plan_game_version,
                &plan_project,
                &plan_version,
            )
            .await?;
            let dependencies = if content_type.is_mods() {
                crate::services::market_deps::resolve_mod_dependencies(
                    &plan_project,
                    &plan_version,
                    &plan_loader,
                    &plan_game_version,
                    &prepared.mods,
                )
                .await?
            } else {
                Vec::new()
            };
            Ok::<_, String>((prepared, dependencies))
        });
        cx.spawn(async move |this, cx| {
            let result = plan_handle
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            enum Next {
                Confirm(Vec<DownloadInfo>, String),
                None,
            }
            let next = this
                .update(cx, |app, cx| {
                    if app.market.key != key {
                        return Next::None;
                    }
                    match result {
                        Err(error) => {
                            app.market.detail_installing = false;
                            app.market.detail_action_error = Some(error);
                            cx.notify();
                            Next::None
                        }
                        Ok((prepared, dependencies)) => {
                            if content_type.is_mods()
                                && crate::services::market_deps::needs_dependency_prompt(
                                    &dependencies,
                                )
                            {
                                app.market.detail_installing = false;
                                app.open_market_dependency_prompt(
                                    project.clone(),
                                    version.clone(),
                                    dependencies,
                                    crate::services::market_types::PromptOrigin::Detail,
                                    cx,
                                );
                                cx.notify();
                                Next::None
                            } else {
                                Next::Confirm(
                                    prepared.queue,
                                    app.selected_instance_info()
                                        .map(|(_, path)| path)
                                        .unwrap_or_default(),
                                )
                            }
                        }
                    }
                })
                .unwrap_or(Next::None);
            let Next::Confirm(queue, path) = next else {
                return;
            };
            let confirm_project = project.clone();
            let confirm_version = version.clone();
            let confirm_handle = crate::services::tasks::spawn(async move {
                crate::services::market_flow::confirm_install(
                    crate::services::market_flow::InstallTarget {
                        instance_path: &path,
                        content_type,
                        loader: &loader,
                        game_version: &game_version,
                        project: &confirm_project,
                        version: &confirm_version,
                    },
                    &queue,
                    &[],
                )
                .await
            });
            let result = confirm_handle
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                if app.market.key != key {
                    return;
                }
                app.market.detail_installing = false;
                match result {
                    Ok(_) => {
                        app.market.detail_action_error = None;
                        app.market_start_scan(true, cx);
                        if app.market.selected_id.as_deref() == Some(project.id.as_str()) {
                            app.market_load_detail(project.clone(), cx);
                        }
                        cx.notify();
                    }
                    Err(error) => {
                        app.market.detail_action_error = Some(error);
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_confirm_dependencies(&mut self, cx: &mut Context<Self>) {
        let Some(mut prompt) = self.market.dependency_prompt.clone() else {
            return;
        };
        if prompt.busy {
            return;
        }
        if self.instance_is_busy() {
            if let Some(current) = self.market.dependency_prompt.as_mut() {
                current.error = Some("La instancia se está ejecutando".to_string());
            }
            cx.notify();
            return;
        }
        if let Some(current) = self.market.dependency_prompt.as_mut() {
            current.busy = true;
            current.error = None;
        }
        prompt.busy = true;
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let key = self.market.key.clone();
        let generation = self.market.dependency_gen;
        let content_type = self.market.content_type;
        let loader = self.market.filters.loader.clone();
        let game_version = self.market.filters.game_version.clone();
        let selected_optional = self.market.selected_optional_keys.clone();
        let prompt_for_task = prompt.clone();
        cx.spawn(async move |this, cx| {
            let result = crate::services::tasks::spawn(async move {
                let (prepared, dependencies) = crate::services::market_flow::plan_prompt(
                    &path,
                    content_type,
                    &loader,
                    &game_version,
                    &prompt_for_task,
                    &selected_optional,
                )
                .await?;
                crate::services::market_flow::confirm_install(
                    crate::services::market_flow::InstallTarget {
                        instance_path: &path,
                        content_type,
                        loader: &loader,
                        game_version: &game_version,
                        project: &prompt_for_task.project,
                        version: &prompt_for_task.version,
                    },
                    &prepared.queue,
                    &dependencies,
                )
                .await
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                if app.market.key != key || app.market.dependency_gen != generation {
                    return;
                }
                match result {
                    Ok(_) => {
                        app.market.dependency_prompt = None;
                        app.market.selected_optional_keys.clear();
                        app.market.detail_installing = false;
                        app.market_start_scan(true, cx);
                        if app.market.selected_id.as_deref() == Some(prompt.project.id.as_str()) {
                            app.market_load_detail(prompt.project.clone(), cx);
                        }
                        cx.notify();
                    }
                    Err(error) => {
                        if let Some(current) = app.market.dependency_prompt.as_mut() {
                            current.busy = false;
                            current.error = Some(error);
                        }
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_enable_dependency(&mut self, filename: String, cx: &mut Context<Self>) {
        let Some(mut prompt) = self.market.dependency_prompt.clone() else {
            return;
        };
        if prompt.busy {
            return;
        }
        if self.instance_is_busy() {
            if let Some(current) = self.market.dependency_prompt.as_mut() {
                current.error = Some("La instancia se está ejecutando".to_string());
            }
            cx.notify();
            return;
        }
        if let Some(current) = self.market.dependency_prompt.as_mut() {
            current.busy = true;
            current.error = None;
        }
        prompt.busy = true;
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let key = self.market.key.clone();
        let generation = self.market.dependency_gen;
        let loader = self.market.filters.loader.clone();
        let game_version = self.market.filters.game_version.clone();
        let prompt_for_task = prompt.clone();
        cx.spawn(async move |this, cx| {
            let result: Result<Vec<crate::services::market_types::ResolvedDependency>, String> =
                crate::services::tasks::spawn(async move {
                    let mut mods =
                        crate::services::market_mods::list_local(&path, ContentType::Mods).await?;
                    let target = mods
                        .iter()
                        .find(|item| item.filename == filename)
                        .cloned()
                        .ok_or_else(|| {
                            "No se encontró el archivo instalado de esta dependencia.".to_string()
                        })?;
                    if target.pack_locked {
                        return Err(
                            "Este mod está protegido. Desbloquea el pack para modificarlo."
                                .to_string(),
                        );
                    }
                    if !target.enabled {
                        crate::services::market_mods::toggle_mod(&path, &filename, true).await?;
                        mods = crate::services::market_mods::list_local(&path, ContentType::Mods)
                            .await?;
                    }
                    crate::services::market_deps::resolve_mod_dependencies(
                        &prompt_for_task.project,
                        &prompt_for_task.version,
                        &loader,
                        &game_version,
                        &mods,
                    )
                    .await
                })
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                if app.market.key != key || app.market.dependency_gen != generation {
                    return;
                }
                match result {
                    Ok(dependencies) => {
                        let urls: Vec<String> = dependencies
                            .iter()
                            .filter_map(|dependency| dependency.icon_url.clone())
                            .collect();
                        if let Some(current) = app.market.dependency_prompt.as_mut() {
                            current.dependencies = dependencies;
                            current.busy = false;
                            current.error = None;
                        }
                        app.market_request_icons(urls, cx);
                        app.market_start_scan(true, cx);
                        cx.notify();
                    }
                    Err(error) => {
                        if let Some(current) = app.market.dependency_prompt.as_mut() {
                            current.busy = false;
                            current.error = Some(error);
                        }
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_copy_value(&mut self, value: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(value));
        self.market.copy_failed = false;
        self.market.copied_label = Some("Copiado al portapapeles".to_string());
        let token = self.market.copy_timer.wrapping_add(1);
        self.market.copy_timer = token;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2000))
                .await;
            this.update(cx, |app, cx| {
                if app.market.copy_timer == token {
                    app.market.copied_label = None;
                    app.market.copy_failed = false;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn market_update_latest(&mut self, cx: &mut Context<Self>) {
        let loader = self.market.filters.loader.clone();
        let game_version = self.market.filters.game_version.clone();
        let Some(latest) = self.market.latest_version(&loader, &game_version) else {
            return;
        };
        self.market.override_version_id = Some(latest.id);
        self.sync_market_selects(cx);
        cx.notify();
        self.market_install_detail(cx);
    }

    pub(super) fn render_market_panel(
        &self,
        _cx: &mut Context<Self>,
        entity: &Entity<CubicApp>,
        available_width: f32,
    ) -> gpui::AnyElement {
        let tokens = &self.tokens;
        let items = self.market.display_items();
        let (empty_title, empty_subtitle) = self.market.empty_messages();
        let installing_key = self
            .market
            .quick_state
            .as_ref()
            .filter(|state| state.status != QuickStatus::Error)
            .map(|state| state.key.clone());
        let mut quick_errors = HashMap::new();
        if let Some(state) = self.market.quick_state.as_ref()
            && state.status == QuickStatus::Error
            && let Some(error) = state.error.as_ref()
        {
            quick_errors.insert(state.key.clone(), error.clone());
        }
        let local_action_error = self
            .market
            .local_report
            .as_ref()
            .and_then(|report| report.failures.first())
            .map(|(_, error)| error.clone());
        let selected_version = self.market.selected_version(
            &self.market.filters.loader,
            &self.market.filters.game_version,
        );

        let content: gpui::AnyElement = if let Some(project) = self.market.selected_project.as_ref()
        {
            let icon_image = project
                .icon_image
                .clone()
                .or_else(|| {
                    project
                        .icon_url
                        .as_ref()
                        .and_then(|url| self.market.icons.get(url).cloned())
                })
                .or_else(|| {
                    project
                        .installed
                        .as_ref()
                        .and_then(|installed| installed.icon_image.clone())
                });
            let handlers = crate::views::market::detail::MarketDetailHandlers {
                on_close: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_close_detail(cx));
                    })
                },
                on_refresh_versions: {
                    let entity = entity.clone();
                    let project_id = project.id.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| {
                            app.market_select_project(Some(project_id.clone()), cx);
                        });
                    })
                },
                on_install: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_install_detail(cx));
                    })
                },
                on_update_latest: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_update_latest(cx));
                    })
                },
                on_uninstall: {
                    let entity = entity.clone();
                    let filename = project
                        .installed
                        .as_ref()
                        .map(|installed| installed.filename.clone());
                    Rc::new(move |_window, cx| {
                        if let Some(filename) = filename.clone() {
                            entity.update(cx, |app, cx| {
                                app.market_request_delete(vec![filename], cx);
                            });
                        }
                    })
                },
                on_toggle_enabled: {
                    let entity = entity.clone();
                    let filename = project
                        .installed
                        .as_ref()
                        .map(|installed| installed.filename.clone());
                    let action = if project.disabled {
                        "enable"
                    } else {
                        "disable"
                    };
                    Rc::new(move |_window, cx| {
                        if let Some(filename) = filename.clone() {
                            entity.update(cx, |app, cx| {
                                app.market_manage_local(action, vec![filename], cx);
                            });
                        }
                    })
                },
                on_open_url: {
                    let entity = entity.clone();
                    Rc::new(move |url, _window, cx| {
                        entity.update(cx, |app, _cx| app.market_open_url(url));
                    })
                },
                on_copy_value: {
                    let entity = entity.clone();
                    Some(Rc::new(
                        move |value: String, _window: &mut Window, cx: &mut App| {
                            entity.update(cx, |app, cx| app.market_copy_value(value, cx));
                        },
                    ))
                },
            };
            let props = crate::views::market::detail::MarketDetailProps {
                tokens,
                project,
                content_type: self.market.content_type,
                loader: &self.market.filters.loader,
                game_version: &self.market.filters.game_version,
                full_project: self.market.detail_full.as_ref(),
                readme_markdown: self.market.detail_readme.as_deref(),
                readme_base_url: self.market.detail_readme_base_url.as_deref(),
                readme_images: &self.market.detail_readme_images,
                readme_image_errors: &self.market.detail_readme_image_errors,
                versions: &self.market.detail_versions,
                selected_version: selected_version.as_ref(),
                version_select: &self.market.version_select,
                versions_loading: self.market.detail_loading,
                detail_error: self.market.detail_error.as_deref(),
                installing: self.market.detail_installing,
                action_error: self.market.detail_action_error.as_deref(),
                local_action_error: local_action_error.as_deref(),
                local_actions_disabled: self.market.local_busy
                    || self.market.quick_busy()
                    || self.instance_is_busy()
                    || self.market.dependency_prompt.is_some(),
                icon_image,
                available_width,
                copied_label: self.market.copied_label.as_deref(),
                copy_failed: self.market.copy_failed,
            };
            let detail = crate::views::market::detail::render_detail(props, handlers);
            let animation_id = format!("market-detail-{}", project.id);
            div()
                .relative()
                .size_full()
                .child(detail)
                .with_animation(
                    gpui::ElementId::Name(gpui::SharedString::from(animation_id)),
                    gpui::Animation::new(Duration::from_millis(200)),
                    move |this, delta| {
                        let t = delta.clamp(0.0, 1.0);
                        this.opacity(t).left(px(24.0 * (1.0 - t)))
                    },
                )
                .into_any_element()
        } else {
            let handlers = crate::views::market::catalog::MarketCatalogHandlers {
                on_source_change: {
                    let entity = entity.clone();
                    Rc::new(move |source, _window, cx| {
                        entity.update(cx, |app, cx| app.market_set_source(source, cx));
                    })
                },
                on_search: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_refresh(cx));
                    })
                },
                on_retry: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_retry(cx));
                    })
                },
                on_load_more: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_load_more(cx));
                    })
                },
                on_clear_filters: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_clear_filters(cx));
                    })
                },
                on_clear_query: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_clear_query(cx));
                    })
                },
                on_select_project: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.market_select_project(Some(id), cx);
                        });
                    })
                },
                on_install: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.market_install_quick(id, cx));
                    })
                },
                on_open_url: {
                    let entity = entity.clone();
                    Rc::new(move |url, _window, cx| {
                        entity.update(cx, |app, _cx| app.market_open_url(url));
                    })
                },
                on_toggle_checked: {
                    let entity = entity.clone();
                    Rc::new(move |filename, _window, cx| {
                        entity.update(cx, |app, cx| app.market_toggle_checked(filename, cx));
                    })
                },
                on_delete_local: {
                    let entity = entity.clone();
                    Rc::new(move |filename, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.market_request_delete(vec![filename], cx);
                        });
                    })
                },
                on_toggle_local: {
                    let entity = entity.clone();
                    Rc::new(move |filename, _window, cx| {
                        entity.update(cx, |app, cx| {
                            let enabled = app
                                .market
                                .local_mods
                                .iter()
                                .find(|item| item.filename == filename)
                                .is_some_and(|item| item.enabled);
                            let action = if enabled { "disable" } else { "enable" };
                            app.market_manage_local(action, vec![filename], cx);
                        });
                    })
                },
                on_update_local: {
                    let entity = entity.clone();
                    Rc::new(move |filename, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.market_update_mods(Some(vec![filename]), cx);
                        });
                    })
                },
                on_update_all: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_update_mods(None, cx));
                    })
                },
                on_cancel_updates: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_cancel_updates(cx));
                    })
                },
                on_add_files: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_choose_add_files(cx));
                    })
                },
                on_open_folder: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, _cx| app.market_open_folder());
                    })
                },
                on_refresh: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_refresh(cx));
                    })
                },
                on_set_view: {
                    let entity = entity.clone();
                    Rc::new(move |view, _window, cx| {
                        entity.update(cx, |app, cx| app.market_set_view(view, cx));
                    })
                },
                on_select_all: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_select_all_local(cx));
                    })
                },
                on_clear_selection: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_clear_selection(cx));
                    })
                },
                on_ownership_change: {
                    let entity = entity.clone();
                    Rc::new(move |ownership, _window, cx| {
                        entity.update(cx, |app, cx| app.market_set_ownership(ownership, cx));
                    })
                },
                on_status_change: {
                    let entity = entity.clone();
                    Rc::new(move |status, _window, cx| {
                        entity.update(cx, |app, cx| app.market_set_status(status, cx));
                    })
                },
                on_batch_action: {
                    let entity = entity.clone();
                    Rc::new(move |action, _window, cx| {
                        entity.update(cx, |app, cx| {
                            let files: Vec<String> =
                                app.market.checked_files.iter().cloned().collect();
                            if action == "delete" {
                                app.market_request_delete(files, cx);
                            } else {
                                app.market_manage_local(action, files, cx);
                            }
                        });
                    })
                },
                on_copy_failures: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.market_copy_failures(false, cx));
                    })
                },
                on_toggle_failures_report: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| {
                            let next = !app.market.failure_report_open;
                            app.market.failure_report_open = next;
                            app.market.update_failure_open = next;
                            cx.notify();
                        });
                    })
                },
                on_catalog_scroll: {
                    let entity = entity.clone();
                    Rc::new(move |delta, max_scroll, _window, cx| {
                        entity.update(cx, |app, cx| {
                            let next =
                                (app.market.catalog_scroll - delta).clamp(0.0, max_scroll.max(0.0));
                            if (next - app.market.catalog_scroll).abs() > 0.01 {
                                app.market.catalog_scroll = next;
                                cx.notify();
                            }
                        });
                    })
                },
                on_catalog_measure: {
                    let entity = entity.clone();
                    Rc::new(move |height, window, cx| {
                        let entity = entity.clone();
                        window.defer(cx, move |_window, cx| {
                            entity.update(cx, |app, cx| {
                                if (app.market.catalog_viewport_height - height).abs() > 0.5 {
                                    app.market.catalog_viewport_height = height;
                                    cx.notify();
                                }
                            });
                        });
                    })
                },
            };
            let props = crate::views::market::catalog::MarketCatalogProps {
                tokens,
                content_type: self.market.content_type,
                filters: &self.market.filters,
                query: &self.market.query,
                sort_select: &self.market.sort_select,
                category_select: &self.market.category_select,
                local_source_select: &self.market.local_source_select,
                items: &items,
                total: self.market.total(),
                loading: self.market.loading(),
                loading_more: self.market.remote_loading_more,
                has_more: self.market.remote_has_more
                    && self.market.filters.source != MarketSource::Local,
                error: self.market.error.as_deref(),
                selected_id: self.market.selected_id.as_deref(),
                view: self.market.local_view,
                icons: &self.market.icons,
                checked_files: &self.market.checked_files,
                has_modpack: self.market.has_modpack,
                local_count: self.market.local_projects.len(),
                updatable_count: self.market.updatable_mod_count(),
                instance_busy: self.instance_is_busy(),
                local_busy: self.market.local_busy,
                quick_install_busy: self.market.quick_busy(),
                quick_installing_key: installing_key.as_deref(),
                quick_errors: &quick_errors,
                local_report: self.market.local_report.as_ref(),
                update_report: self.market.update_report.as_ref(),
                mod_update_busy: self.market.update_busy,
                updating_file: self
                    .market
                    .update_report
                    .as_ref()
                    .and_then(|report| report.current_file.as_deref()),
                empty_title,
                empty_subtitle,
                available_width,
                failure_report_open: self.market.failure_report_open,
                scroll: self.market.catalog_scroll,
                viewport_height: self.market.catalog_viewport_height,
            };
            crate::views::market::catalog::render_catalog(props, handlers)
        };
        div()
            .relative()
            .flex()
            .flex_1()
            .w_full()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_hidden()
            .bg(self.tokens.bg_main)
            .child(content)
            .into_any_element()
    }
}
