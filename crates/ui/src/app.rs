use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnimationExt, App, Bounds, ClickEvent, Context, Entity, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Render, RenderImage, Styled,
    Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use gpui_platform::application;

use crate::assets::Assets;
use crate::components::drawer::{
    DrawerDirection, DrawerHandlers, DrawerState, render as render_drawer,
};
use crate::components::input::TextInput;
use crate::components::select::{Select, SelectOption};
use crate::components::textarea::TextArea;
use crate::layouts::View;
use crate::layouts::main_layout;
use crate::layouts::sidebar::{
    self, SIDEBAR_COMPACT_WIDTH, SIDEBAR_MIN_WIDTH, SidebarHandlers, SidebarState,
    clamp_expanded_width, clamp_sidebar_width,
};
use crate::services::accounts;
use crate::services::curseforge::{self, CurseForgeFile, CurseForgeProject};
use crate::services::instances::{
    ActiveUser, Instance, LauncherState, load_launcher_state, load_saved_settings,
    load_settings_document, save_sidebar_prefs,
};
use crate::services::instances::{InstOverrides, RamOverrides};
use crate::services::launch::{LaunchEvent, LaunchStatus, start_launch};
use crate::services::market_types::{
    ContentType, DownloadInfo, LocalOperationReport, LocalSort, LocalSourceFilter,
    LocalStatusFilter, MarketFilters, MarketProject, MarketSort, MarketSource, MarketVersion,
    ModDto, ModOwnership, ModUpdateReport, ReplaceModRequest, UpdatePhase,
};
use crate::services::minecraft_jar::{self, JarAction, MinecraftJarConfig};
use crate::services::modpack::{self, PackSummary};
use crate::services::modpack_update::{self, PackVersion, Preview};
use crate::services::modrinth::{self, ModrinthProject, ModrinthVersion};
use crate::services::options_profiles::{self, OptionsProfile};
use crate::services::versions::{self, McVersion};
use crate::theme::Tokens;
use crate::views::create_instance::{
    InstanceImportData, LocalPackInfo, MigrationProgress, MigrationResultItem, MigrationRow,
};
use crate::views::market::state::{MarketState, MarketView, QuickInstallState, QuickStatus};
use crate::views::profile::ProfileView;
use crate::views::servers::ServersView;
use crate::views::settings::SettingsView;
use crate::views::worlds::WorldsView;

pub struct CubicApp {
    view: View,
    tokens: Tokens,
    background_image: Option<Arc<RenderImage>>,
    instances: Vec<Instance>,
    selected_instance: Option<String>,
    hovered_instance: Option<String>,
    user: ActiveUser,
    user_avatar: Option<Arc<RenderImage>>,
    user_avatar_uuid: String,
    sidebar: SidebarState,
    instance_nav_hovered: bool,
    instance_status_hovered: bool,
    instance_action_hovered: Option<usize>,
    instance_play_hovered: bool,
    instance_play_pressed: bool,
    launch_state: LaunchStatus,
    kill_tx: Option<tokio::sync::oneshot::Sender<()>>,
    last_log: Option<String>,
    drawer: DrawerState,
    settings_view: Entity<SettingsView>,
    servers_view: Entity<ServersView>,
    worlds_view: Entity<WorldsView>,
    profile_view: Option<Entity<ProfileView>>,
    create_modal_open: bool,
    create_mode: String,
    create_name: Entity<TextInput>,
    create_name_value: String,
    create_name_error: Option<String>,
    create_custom_icon: Option<String>,
    create_icon_picker_open: bool,
    create_mc_select: Entity<Select>,
    create_loader_select: Entity<Select>,
    create_loader: String,
    create_icon: Option<String>,
    create_mc: Option<String>,
    create_loader_version: Option<String>,
    create_versions: Vec<McVersion>,
    create_show_snapshots: bool,
    create_show_alpha: bool,
    create_versions_loading: bool,
    create_versions_loaded: bool,
    create_loader_versions_loading: bool,
    create_loader_versions_key: String,
    create_busy: bool,
    create_error: Option<String>,
    create_tab: String,
    modrinth_query: Entity<TextInput>,
    modrinth_version_select: Entity<Select>,
    modrinth_readme: Option<String>,
    modrinth_readme_loading: bool,
    modrinth_readme_images: HashMap<String, Arc<RenderImage>>,
    modrinth_results: Vec<ModrinthProject>,
    modrinth_selected_project: Option<String>,
    modrinth_versions: Vec<ModrinthVersion>,
    modrinth_selected_version: Option<String>,
    modrinth_loading: bool,
    modrinth_versions_loading: bool,
    modrinth_busy: bool,
    modrinth_error: Option<String>,
    modrinth_request_id: u64,
    modrinth_search_debounce: u64,
    modrinth_top_requested: bool,
    curseforge_request_id: u64,
    curseforge_search_debounce: u64,
    curseforge_top_requested: bool,
    curseforge_query: Entity<TextInput>,
    curseforge_version_select: Entity<Select>,
    curseforge_results: Vec<CurseForgeProject>,
    curseforge_selected_project: Option<String>,
    curseforge_versions: Vec<CurseForgeFile>,
    curseforge_selected_version: Option<String>,
    curseforge_loading: bool,
    curseforge_versions_loading: bool,
    curseforge_busy: bool,
    curseforge_error: Option<String>,
    curseforge_description: Option<String>,
    curseforge_description_loading: bool,
    curseforge_description_images: HashMap<String, Arc<RenderImage>>,
    modpack_custom_name: Entity<TextInput>,
    modpack_custom_name_value: String,
    pack_needs_custom_name: bool,
    pack_custom_name_error: Option<String>,
    local_pack_name: Entity<TextInput>,
    local_pack_name_value: String,
    local_pack_path: Option<String>,
    local_pack_info: Option<LocalPackInfo>,
    local_pack_parsing: bool,
    instance_import_name: Entity<TextInput>,
    instance_import_name_value: String,
    instance_import: Option<InstanceImportData>,
    instance_import_loading: bool,
    migration_provider: String,
    migration_rows: Vec<MigrationRow>,
    migration_issues: Vec<String>,
    migration_scanned: bool,
    migration_scanning: bool,
    migration_importing: bool,
    migration_cancelling: bool,
    migration_location: Option<String>,
    migration_progress: Option<MigrationProgress>,
    migration_results: Vec<MigrationResultItem>,
    delete_target: Option<(String, String, String)>,
    delete_busy: bool,
    delete_error: Option<String>,
    session_uuid: Option<String>,
    session_started: Option<Instant>,
    session_base_playtime: u64,
    session_ticker_running: bool,
    instance_section: String,
    section_entries: Vec<(String, bool)>,
    section_loading: bool,
    section_error: Option<String>,
    context_menu: Option<sidebar::context_menu::ContextMenuTarget>,
    market: MarketState,
    instance_drawer: DrawerState,
    instance_editor: InstanceEditorState,
    modpack_pack: Option<PackSummary>,
    modpack_loading: bool,
    modpack_changing: bool,
    modpack_error: Option<String>,
    modpack_generation: u64,
    modpack_update_open: bool,
    modpack_source_remote: bool,
    modpack_versions: Vec<PackVersion>,
    modpack_version_id: Option<String>,
    modpack_loading_versions: bool,
    modpack_local_path: Option<String>,
    modpack_working: bool,
    modpack_preview: Option<Preview>,
    modpack_resolutions: BTreeMap<String, String>,
    modpack_applied: bool,
    modpack_update_error: Option<String>,
}

struct InstanceEditorState {
    uuid: String,
    path: String,
    name_input: Entity<TextInput>,
    selected_icon: Option<String>,
    loader: String,
    mc_version: String,
    loader_version: String,
    mc_select: Entity<Select>,
    loader_select: Entity<Select>,
    mc_versions: Vec<String>,
    loader_versions: Vec<String>,
    mc_versions_loading: bool,
    loader_versions_loading: bool,
    versions_error: Option<String>,
    versions_gen: u64,
    loader_versions_gen: u64,
    repairing: bool,
    use_overrides: bool,
    java_select: Entity<Select>,
    java_version: String,
    jvm_args: Entity<TextArea>,
    min_mem: Entity<TextInput>,
    max_mem: Entity<TextInput>,
    min_mem_value: f32,
    max_mem_value: f32,
    saving: bool,
    saving_gen: u64,
    sections: [bool; 4],
    options_profile_select: Entity<Select>,
    profiles: Vec<OptionsProfile>,
    options_profile_id: String,
    options_auto_apply: bool,
    options_busy: bool,
    options_show_save_form: bool,
    options_new_name: Entity<TextInput>,
    options_new_name_value: String,
    options_gen: u64,
    jar_config: Option<MinecraftJarConfig>,
    jar_loading: bool,
    jar_working: bool,
    jar_error: Option<String>,
    jar_gen: u64,
    error: Option<String>,
    show_snapshots: bool,
    show_alpha: bool,
    hovered_loader: Option<String>,
    version_installed: bool,
}

enum MarketBatchAction {
    Delete,
    Toggle { enabled: bool },
    Add { source_path: String },
}

struct MarketBatchItem {
    filename: String,
    action: MarketBatchAction,
    pre_error: Option<String>,
}

fn instance_icon_string(icon: Option<&crate::services::instances::InstanceIcon>) -> Option<String> {
    match icon? {
        crate::services::instances::InstanceIcon::Asset(path) => Some(format!("/{path}")),
        crate::services::instances::InstanceIcon::File(path) => {
            Some(path.to_string_lossy().to_string())
        }
    }
}

fn format_mem_gb(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 0.05 {
        format!("{:.0}", rounded)
    } else {
        format!("{:.1}", rounded)
    }
}

fn clamp_mem_gb(value: f32, min: f32, max: f32) -> f32 {
    let clamped = value.clamp(min, max);
    (clamped * 10.0).round() / 10.0
}

fn compare_version_strings(a: &str, b: &str) -> std::cmp::Ordering {
    let a_parts: Vec<u32> = a
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect();
    let b_parts: Vec<u32> = b
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect();
    for index in 0..a_parts.len().max(b_parts.len()) {
        let left = a_parts.get(index).copied().unwrap_or(0);
        let right = b_parts.get(index).copied().unwrap_or(0);
        match left.cmp(&right) {
            std::cmp::Ordering::Equal => {}
            order => return order,
        }
    }
    a.cmp(b)
}

fn instance_editor_installed_mc(
    loader: &str,
    installed_loader: &str,
    installed_mc: &str,
) -> Option<String> {
    let matches = match loader {
        "vanilla" => installed_loader == "vanilla",
        "fabric" | "quilt" => installed_loader == loader || installed_loader == "vanilla",
        other => installed_loader == other,
    };
    matches.then(|| installed_mc.to_string())
}

fn sort_instances(instances: &mut [Instance]) {
    instances.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

impl CubicApp {
    fn clear_instance_hover(&mut self) {
        self.instance_nav_hovered = false;
        self.instance_status_hovered = false;
        self.instance_action_hovered = None;
        self.instance_play_hovered = false;
        self.instance_play_pressed = false;
    }

    fn select(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        self.clear_instance_hover();
        cx.notify();
    }

    fn persist_sidebar(&self) {
        save_sidebar_prefs(&self.sidebar.prefs());
    }

    fn toggle_instance_pin(&mut self, uuid: String, pinned: bool, cx: &mut Context<Self>) {
        let Some(index) = self
            .instances
            .iter()
            .position(|instance| instance.uuid == uuid)
        else {
            return;
        };
        let path = self.instances[index].path.clone();
        self.instances[index].pinned = pinned;
        sort_instances(&mut self.instances);
        cx.notify();
        let handle = crate::services::tasks::spawn_blocking(move || {
            crate::services::instances::set_instance_pinned(&path, pinned)
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            match result {
                Ok(Ok(updated)) => {
                    this.update(cx, |app, cx| {
                        if let Some(instance) = app
                            .instances
                            .iter_mut()
                            .find(|instance| instance.uuid == updated.uuid)
                        {
                            instance.pinned = updated.pinned;
                            instance.playtime_seconds = updated.playtime_seconds;
                            instance.icon = updated.icon;
                        }
                        sort_instances(&mut app.instances);
                        cx.notify();
                    })
                    .ok();
                }
                Ok(Err(error)) => eprintln!("No se pudo cambiar el pin: {error}"),
                Err(error) => eprintln!("No se pudo cambiar el pin: {error}"),
            }
        })
        .detach();
    }

    fn refresh_instances(&mut self, cx: &mut Context<Self>) {
        let handle =
            crate::services::tasks::spawn_blocking(crate::services::instances::load_all_instances);
        cx.spawn(async move |this, cx| {
            let instances = handle.await.unwrap_or_default();
            this.update(cx, |app, cx| {
                if app.instances == instances {
                    return;
                }
                app.instances = instances;
                if let Some(selected) = app.selected_instance.clone()
                    && !app
                        .instances
                        .iter()
                        .any(|instance| instance.uuid == selected)
                {
                    app.selected_instance = None;
                }
                if let Some(hovered) = app.hovered_instance.clone()
                    && !app
                        .instances
                        .iter()
                        .any(|instance| instance.uuid == hovered)
                {
                    app.hovered_instance = None;
                }
                if app.selected_instance.is_some() {
                    app.load_modpack(cx);
                } else {
                    app.clear_modpack_state();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_context_menu(&mut self, uuid: String, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(instance) = self.instances.iter().find(|inst| inst.uuid == uuid) else {
            return;
        };
        self.context_menu = Some(sidebar::context_menu::ContextMenuTarget {
            uuid,
            pinned: instance.pinned,
            x,
            y,
        });
        cx.notify();
    }

    fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
        }
    }

    fn open_instance_folder_by_uuid(&mut self, uuid: String) {
        let Some(path) = self
            .instances
            .iter()
            .find(|inst| inst.uuid == uuid)
            .map(|inst| inst.path.clone())
        else {
            return;
        };
        crate::services::tasks::spawn_blocking(move || {
            crate::services::instances::open_instance_dir(&path, None);
        });
    }

    fn export_instance_by_uuid(&mut self, uuid: String, cx: &mut Context<Self>) {
        let Some(instance) = self
            .instances
            .iter()
            .find(|inst| inst.uuid == uuid)
            .cloned()
        else {
            return;
        };
        let handle = crate::services::tasks::spawn_blocking(move || {
            let destination = rfd::FileDialog::new()
                .set_file_name(format!("{}.zip", instance.name))
                .add_filter("ZIP", &["zip"])
                .save_file();
            let Some(destination) = destination else {
                return Ok::<(), String>(());
            };
            crate::services::instances::export_instance_zip(
                &instance.path,
                &destination.to_string_lossy(),
            )
        });
        cx.spawn(async move |_this, _cx| {
            let _ = handle.await;
        })
        .detach();
    }

    fn update_instance_in_state(&mut self, updated: Instance, cx: &mut Context<Self>) {
        let old_index = self
            .instances
            .iter()
            .position(|instance| instance.uuid == updated.uuid);
        if let Some(index) = old_index {
            self.instances[index] = updated;
        } else {
            self.instances.push(updated);
        }
        sort_instances(&mut self.instances);
        cx.notify();
    }

    fn flush_playtime(&mut self, cx: &mut Context<Self>) {
        let Some(started) = self.session_started else {
            return;
        };
        let Some(uuid) = self.session_uuid.clone() else {
            return;
        };
        let Some(instance) = self
            .instances
            .iter_mut()
            .find(|instance| instance.uuid == uuid)
        else {
            return;
        };
        let elapsed = started.elapsed().as_secs();
        instance.playtime_seconds = self.session_base_playtime.saturating_add(elapsed);
        let seconds = instance.playtime_seconds;
        let path = instance.path.clone();
        cx.notify();
        crate::services::tasks::spawn_blocking(move || {
            let _ = crate::services::instances::set_instance_playtime(&path, seconds);
        });
    }

    fn start_playtime_ticker(&mut self, cx: &mut Context<Self>) {
        if self.session_ticker_running {
            return;
        }
        self.session_ticker_running = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                let stop = this
                    .update(cx, |app, cx| {
                        if app.session_started.is_none() {
                            app.session_ticker_running = false;
                            return true;
                        }
                        app.flush_playtime(cx);
                        false
                    })
                    .unwrap_or(true);
                if stop {
                    break;
                }
            }
        })
        .detach();
    }

    fn finish_playtime_session(&mut self, cx: &mut Context<Self>) {
        self.flush_playtime(cx);
        self.session_uuid = None;
        self.session_started = None;
        self.session_ticker_running = false;
    }

    fn selected_instance_info(&self) -> Option<(String, String)> {
        let uuid = self.selected_instance.as_deref()?;
        let instance = self.instances.iter().find(|inst| inst.uuid == uuid)?;
        Some((instance.uuid.clone(), instance.path.clone()))
    }

    fn modpack_busy(&self) -> bool {
        if matches!(
            self.launch_state,
            LaunchStatus::Starting | LaunchStatus::Started
        ) {
            return true;
        }
        self.selected_instance
            .as_deref()
            .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
            .is_some_and(|instance| {
                let modpack_key = format!("modpack-{}", instance.uuid);
                crate::services::downloads::snapshot().iter().any(|item| {
                    (item.key == instance.version || item.key == modpack_key)
                        && !item.done
                        && item.error.is_none()
                })
            })
    }

    fn clear_modpack_state(&mut self) {
        self.modpack_generation = self.modpack_generation.wrapping_add(1);
        self.modpack_pack = None;
        self.modpack_loading = false;
        self.modpack_changing = false;
        self.modpack_error = None;
        self.modpack_update_open = false;
        self.modpack_source_remote = false;
        self.modpack_versions.clear();
        self.modpack_version_id = None;
        self.modpack_loading_versions = false;
        self.modpack_local_path = None;
        self.modpack_working = false;
        self.modpack_preview = None;
        self.modpack_resolutions.clear();
        self.modpack_applied = false;
        self.modpack_update_error = None;
    }

    fn load_modpack(&mut self, cx: &mut Context<Self>) {
        let Some((_, path)) = self.selected_instance_info() else {
            self.clear_modpack_state();
            return;
        };
        self.modpack_generation = self.modpack_generation.wrapping_add(1);
        let token = self.modpack_generation;
        self.modpack_loading = true;
        self.modpack_error = None;
        cx.notify();
        let handle =
            crate::services::tasks::spawn(
                async move { modpack::read_state(Path::new(&path)).await },
            );
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if token != app.modpack_generation {
                    return;
                }
                app.modpack_loading = false;
                match result {
                    Ok(Ok(state)) => app.modpack_pack = state.map(|state| state.summary()),
                    Ok(Err(error)) => app.modpack_error = Some(error),
                    Err(error) => app.modpack_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn toggle_modpack_lock(&mut self, cx: &mut Context<Self>) {
        let Some(pack) = self.modpack_pack.clone() else {
            return;
        };
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        if self.modpack_changing || self.modpack_busy() {
            return;
        }
        let token = self.modpack_generation;
        self.modpack_changing = true;
        self.modpack_error = None;
        cx.notify();
        let locked = !pack.locked;
        let handle = crate::services::tasks::spawn(async move {
            modpack::set_locked(Path::new(&path), locked).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if token != app.modpack_generation {
                    return;
                }
                app.modpack_changing = false;
                match result {
                    Ok(Ok(summary)) => app.modpack_pack = Some(summary),
                    Ok(Err(error)) => app.modpack_error = Some(error),
                    Err(error) => app.modpack_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn restore_modpack_inventory(&mut self, cx: &mut Context<Self>) {
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        if self.modpack_changing || self.modpack_busy() {
            return;
        }
        let token = self.modpack_generation;
        self.modpack_changing = true;
        self.modpack_error = None;
        cx.notify();
        let handle = crate::services::tasks::spawn(async move {
            modpack::restore_inventory(Path::new(&path)).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if token != app.modpack_generation {
                    return;
                }
                app.modpack_changing = false;
                match result {
                    Ok(Ok(summary)) => app.modpack_pack = Some(summary),
                    Ok(Err(error)) => app.modpack_error = Some(error),
                    Err(error) => app.modpack_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_modpack_update(&mut self, cx: &mut Context<Self>) {
        let Some(pack) = self.modpack_pack.clone() else {
            return;
        };
        if self.modpack_changing || self.modpack_busy() {
            return;
        }
        self.modpack_update_open = true;
        self.modpack_applied = false;
        self.modpack_update_error = None;
        self.modpack_versions.clear();
        self.modpack_version_id = None;
        self.modpack_local_path = None;
        self.modpack_preview = None;
        self.modpack_resolutions.clear();
        self.modpack_source_remote =
            pack.source != "local" && pack.project_id.as_deref().is_some_and(|id| !id.is_empty());
        if self.modpack_source_remote {
            self.load_modpack_versions(cx);
        }
        cx.notify();
    }

    fn clear_modpack_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(preview) = self.modpack_preview.take()
            && let Some((uuid, _)) = self.selected_instance_info()
        {
            let _ = modpack_update::cancel(&uuid, &preview.token);
        }
        self.modpack_resolutions.clear();
        self.modpack_update_error = None;
        cx.notify();
    }

    fn close_modpack_update(&mut self, cx: &mut Context<Self>) {
        if self.modpack_working {
            return;
        }
        self.clear_modpack_preview(cx);
        self.modpack_update_open = false;
        cx.notify();
    }

    fn load_modpack_versions(&mut self, cx: &mut Context<Self>) {
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let current = self
            .modpack_pack
            .as_ref()
            .and_then(|pack| pack.version_id.clone());
        self.modpack_loading_versions = true;
        self.modpack_versions.clear();
        self.modpack_version_id = None;
        self.modpack_update_error = None;
        cx.notify();
        let handle = crate::services::tasks::spawn(async move {
            let state = modpack::read_state(Path::new(&path))
                .await?
                .ok_or_else(|| "La instancia no está basada en un modpack".to_string())?;
            modpack_update::versions(&state).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                app.modpack_loading_versions = false;
                match result {
                    Ok(Ok(versions)) => {
                        app.modpack_versions = versions
                            .into_iter()
                            .filter(|version| Some(&version.id) != current.as_ref())
                            .collect();
                        app.modpack_version_id = app
                            .modpack_versions
                            .first()
                            .map(|version| version.id.clone());
                    }
                    Ok(Err(error)) => app.modpack_update_error = Some(error),
                    Err(error) => app.modpack_update_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn set_modpack_source(&mut self, remote: bool, cx: &mut Context<Self>) {
        if self.modpack_working || self.modpack_source_remote == remote {
            return;
        }
        self.modpack_source_remote = remote;
        self.clear_modpack_preview(cx);
        if remote && self.modpack_versions.is_empty() && !self.modpack_loading_versions {
            self.load_modpack_versions(cx);
        }
        cx.notify();
    }

    fn select_modpack_version(&mut self, id: String, cx: &mut Context<Self>) {
        self.modpack_version_id = Some(id);
        self.clear_modpack_preview(cx);
        cx.notify();
    }

    fn choose_modpack_update_file(&mut self, cx: &mut Context<Self>) {
        if self.modpack_working {
            return;
        }
        let handle = crate::services::tasks::spawn_blocking(move || {
            rfd::FileDialog::new()
                .add_filter("Modpack", &["mrpack", "zip"])
                .pick_file()
                .map(|path| path.to_string_lossy().to_string())
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Some(path)) = handle.await {
                this.update(cx, |app, cx| {
                    app.modpack_local_path = Some(path);
                    app.clear_modpack_preview(cx);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn prepare_modpack_update(&mut self, cx: &mut Context<Self>) {
        if self.modpack_working || self.modpack_busy() {
            return;
        }
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let version_id = if self.modpack_source_remote {
            self.modpack_version_id.clone()
        } else {
            None
        };
        let local_path = if self.modpack_source_remote {
            None
        } else {
            self.modpack_local_path.clone()
        };
        if self.modpack_source_remote && version_id.is_none() {
            return;
        }
        if !self.modpack_source_remote && local_path.is_none() {
            return;
        }
        self.modpack_working = true;
        self.modpack_preview = None;
        self.modpack_resolutions.clear();
        self.modpack_update_error = None;
        self.modpack_applied = false;
        cx.notify();
        let handle = crate::services::tasks::spawn(async move {
            modpack_update::prepare(Path::new(&path), version_id, local_path).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                app.modpack_working = false;
                match result {
                    Ok(Ok(preview)) => {
                        app.modpack_preview = Some(preview);
                        app.modpack_resolutions.clear();
                    }
                    Ok(Err(error)) => app.modpack_update_error = Some(error),
                    Err(error) => app.modpack_update_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn resolve_modpack_conflict(
        &mut self,
        path: String,
        resolution: String,
        cx: &mut Context<Self>,
    ) {
        self.modpack_resolutions.insert(path, resolution);
        cx.notify();
    }

    fn apply_modpack_update(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = self.modpack_preview.clone() else {
            return;
        };
        if self.modpack_working || self.modpack_busy() {
            return;
        }
        if preview
            .conflicts
            .iter()
            .any(|conflict| !self.modpack_resolutions.contains_key(conflict))
        {
            return;
        }
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        self.modpack_working = true;
        self.modpack_update_error = None;
        cx.notify();
        let token = preview.token.clone();
        let resolutions = self.modpack_resolutions.clone();
        let handle = crate::services::tasks::spawn(async move {
            modpack_update::apply(Path::new(&path), token, resolutions).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                app.modpack_working = false;
                match result {
                    Ok(Ok(())) => {
                        app.modpack_applied = true;
                        app.modpack_preview = None;
                        app.modpack_resolutions.clear();
                        app.load_modpack(cx);
                        app.refresh_instances(cx);
                    }
                    Ok(Err(error)) => app.modpack_update_error = Some(error),
                    Err(error) => app.modpack_update_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_profile(&mut self, cx: &mut Context<Self>) {
        if self.profile_view.is_some() {
            return;
        }
        let weak_close = cx.weak_entity();
        let on_close: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_window, cx| {
            if let Some(app) = weak_close.upgrade() {
                app.update(cx, |app, cx| {
                    app.profile_view = None;
                    cx.notify();
                });
            }
        });
        let weak_changed = cx.weak_entity();
        let on_accounts_changed: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_window, cx| {
            if let Some(app) = weak_changed.upgrade() {
                app.update(cx, |app, cx| {
                    app.refresh_active_user(cx);
                    cx.notify();
                });
            }
        });
        let tokens = self.tokens.clone();
        self.profile_view =
            Some(cx.new(|cx| ProfileView::new(cx, tokens, on_close, on_accounts_changed)));
        cx.notify();
    }

    fn refresh_active_user(&mut self, cx: &mut Context<Self>) {
        let snapshot = accounts::snapshot();
        let Some(account) = snapshot.active() else {
            return;
        };
        let (status, premium) = match account.user_type.as_str() {
            "Microsoft" => ("Cuenta Premium".to_string(), true),
            "Yggdrasil" => ("Ely.by y más".to_string(), false),
            _ => ("No Premium".to_string(), false),
        };
        self.user = ActiveUser {
            username: account.username.clone(),
            status,
            premium,
            user_type: account.user_type.clone(),
        };
        if account.user_type == "Cracked" || account.uuid.is_empty() {
            self.user_avatar = None;
            self.user_avatar_uuid.clear();
            return;
        }
        if self.user_avatar_uuid == account.uuid && self.user_avatar.is_some() {
            return;
        }
        let uuid = account.uuid.clone();
        self.user_avatar_uuid = uuid.clone();
        let avatar_uuid = uuid.clone();
        let handle = crate::services::tasks::spawn(async move {
            crate::services::profile::avatar_image(&avatar_uuid).await
        });
        cx.spawn(async move |this, cx| {
            let image = handle.await.ok().flatten();
            this.update(cx, |app, cx| {
                if app.user_avatar_uuid == uuid {
                    app.user_avatar = image;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn select_instance(&mut self, uuid: String, cx: &mut Context<Self>) {
        if self.session_started.is_some() {
            self.finish_playtime_session(cx);
        }
        self.leave_market(cx);
        self.profile_view = None;
        if self.selected_instance.as_deref() == Some(uuid.as_str()) {
            self.selected_instance = None;
        } else {
            self.selected_instance = Some(uuid);
        }
        self.clear_instance_hover();
        self.launch_state = LaunchStatus::Idle;
        self.kill_tx = None;
        self.last_log = None;
        self.instance_section = "detalles".to_string();
        self.section_entries.clear();
        self.section_loading = false;
        self.section_error = None;
        if self.selected_instance.is_some() {
            if let Some(preview) = self.modpack_preview.take() {
                if let Some((uuid, _)) = self.selected_instance_info() {
                    let _ = modpack_update::cancel(&uuid, &preview.token);
                }
            }
            self.modpack_update_open = false;
            self.load_modpack(cx);
        } else {
            self.clear_modpack_state();
        }
        cx.notify();
    }

    fn select_instance_section(&mut self, section: String, cx: &mut Context<Self>) {
        self.clear_instance_hover();
        if !matches!(section.as_str(), "market" | "resources" | "shaderpacks") {
            self.leave_market(cx);
        }
        let loader = self
            .selected_instance
            .as_deref()
            .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
            .map(|instance| instance.loader.to_lowercase())
            .unwrap_or_default();
        if (section == "market" && matches!(loader.as_str(), "vanilla" | "optifine"))
            || (section == "shaderpacks" && loader == "vanilla")
        {
            self.instance_section = "detalles".to_string();
            cx.notify();
            return;
        }
        self.instance_section = section.clone();
        self.section_entries.clear();
        self.section_error = None;
        self.section_loading = false;
        if section == "detalles" {
            cx.notify();
            return;
        }
        if matches!(section.as_str(), "market" | "resources" | "shaderpacks") {
            self.enter_market(&section, cx);
            return;
        }
        if matches!(section.as_str(), "servers" | "worlds") {
            if let Some((uuid, name, path)) = self
                .selected_instance
                .as_deref()
                .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
                .map(|inst| (inst.uuid.clone(), inst.name.clone(), inst.path.clone()))
            {
                if section == "servers" {
                    self.servers_view.update(cx, |view, cx| {
                        view.set_instance(uuid, name, path, cx);
                    });
                } else {
                    self.worlds_view.update(cx, |view, cx| {
                        view.set_instance(uuid, name, path, cx);
                    });
                }
                self.sync_servers_runtime(cx);
            }
            cx.notify();
            return;
        }
        let Some(path) = self
            .selected_instance
            .as_deref()
            .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
            .map(|inst| inst.path.clone())
        else {
            cx.notify();
            return;
        };
        let sub = match section.as_str() {
            "market" => "mods",
            "resources" => "resourcepacks",
            "shaderpacks" => "shaderpacks",
            "worlds" => "saves",
            "screenshots" => "screenshots",
            "diagnostics" => "logs",
            _ => "",
        };
        self.section_loading = true;
        let wait_section = section.clone();
        let is_servers = section == "servers";
        let handle = crate::services::tasks::spawn_blocking(move || {
            if is_servers {
                return crate::services::instances::read_servers(&path)
                    .into_iter()
                    .map(|(name, ip)| {
                        let label = if name.is_empty() {
                            ip
                        } else if ip.is_empty() {
                            name
                        } else {
                            format!("{name} — {ip}")
                        };
                        (label, false)
                    })
                    .collect();
            }
            let dir = std::path::Path::new(&path).join(sub);
            let Ok(entries) = std::fs::read_dir(&dir) else {
                return Vec::new();
            };
            let mut entries: Vec<(String, bool)> = entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') {
                        return None;
                    }
                    let is_dir = entry.file_type().ok().is_some_and(|t| t.is_dir());
                    Some((name, is_dir))
                })
                .collect();
            entries.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
            });
            entries
        });
        cx.spawn(async move |this, cx| {
            let entries = handle.await.unwrap_or_default();
            this.update(cx, |app, cx| {
                if app.instance_section != wait_section {
                    return;
                }
                app.section_loading = false;
                app.section_entries = entries;
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn sync_servers_runtime(&mut self, cx: &mut Context<Self>) {
        let running = matches!(
            self.launch_state,
            LaunchStatus::Starting | LaunchStatus::Started
        );
        let downloading = self
            .selected_instance
            .as_deref()
            .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
            .is_some_and(|instance| {
                let modpack_key = format!("modpack-{}", instance.uuid);
                crate::services::downloads::snapshot().iter().any(|item| {
                    (item.key == instance.version || item.key == modpack_key)
                        && !item.done
                        && item.error.is_none()
                })
            });
        let servers_view = self.servers_view.clone();
        let worlds_view = self.worlds_view.clone();
        cx.defer(move |cx| {
            servers_view.update(cx, |view, cx| {
                view.set_runtime(running, downloading, cx);
            });
            worlds_view.update(cx, |view, cx| {
                view.set_running(running, cx);
            });
        });
    }

    fn launch_selected(&mut self, server: Option<String>, cx: &mut Context<Self>) {
        if server.is_some()
            && matches!(
                self.launch_state,
                LaunchStatus::Starting | LaunchStatus::Started
            )
        {
            return;
        }
        match &self.launch_state {
            LaunchStatus::Starting => {}
            LaunchStatus::Started => {
                if let Some(kill) = self.kill_tx.take() {
                    let _ = kill.send(());
                }
            }
            LaunchStatus::Idle | LaunchStatus::Error(_) => {
                let Some(instance) = self
                    .selected_instance
                    .as_deref()
                    .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
                    .cloned()
                else {
                    return;
                };
                let instance_uuid = instance.uuid.clone();
                let base_playtime = instance.playtime_seconds;
                match start_launch(instance.name, PathBuf::from(instance.path), server) {
                    Ok(handle) => {
                        self.session_uuid = Some(instance_uuid);
                        self.session_base_playtime = base_playtime;
                        self.session_started = None;
                        self.session_ticker_running = false;
                        self.launch_state = LaunchStatus::Starting;
                        self.kill_tx = Some(handle.kill);
                        let mut events = handle.events;
                        cx.spawn(async move |this, cx| {
                            while let Some(event) = events.recv().await {
                                let failed = this
                                    .update(cx, |app, cx| app.on_launch_event(event, cx))
                                    .is_err();
                                if failed {
                                    break;
                                }
                            }
                        })
                        .detach();
                        self.sync_servers_runtime(cx);
                        cx.notify();
                    }
                    Err(error) => {
                        self.launch_state = LaunchStatus::Error(error);
                        self.sync_servers_runtime(cx);
                        cx.notify();
                    }
                }
            }
        }
    }

    fn play_or_kill(&mut self, cx: &mut Context<Self>) {
        match &self.launch_state {
            LaunchStatus::Starting => {}
            LaunchStatus::Started => {
                if let Some(kill) = self.kill_tx.take() {
                    let _ = kill.send(());
                }
            }
            LaunchStatus::Idle | LaunchStatus::Error(_) => self.launch_selected(None, cx),
        }
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer.open {
            return;
        }
        self.drawer.open_drawer(DrawerDirection::Right, true);
        let entity = cx.entity();
        window.on_next_frame(move |_window, cx| {
            entity.update(cx, |app, cx| {
                app.drawer.start_open();
                cx.notify();
            });
        });
        self.animate_drawer(cx);
        cx.notify();
    }

    fn open_create_modal(&mut self, cx: &mut Context<Self>) {
        self.create_modal_open = true;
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
        self.create_busy = false;
        self.create_error = None;
        self.create_tab = "manual".to_string();
        self.modrinth_results.clear();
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
        self.modrinth_top_requested = false;
        self.curseforge_request_id = self.curseforge_request_id.wrapping_add(1);
        self.curseforge_search_debounce = self.curseforge_search_debounce.wrapping_add(1);
        self.curseforge_top_requested = false;
        self.curseforge_results.clear();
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
        self.migration_provider = "official".to_string();
        self.migration_rows.clear();
        self.migration_issues.clear();
        self.migration_scanned = false;
        self.migration_scanning = false;
        self.migration_importing = false;
        self.migration_cancelling = false;
        self.migration_location = None;
        self.migration_progress = None;
        self.migration_results.clear();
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
        self.ensure_modrinth_top(cx);
        self.ensure_curseforge_top(cx);
        cx.notify();
    }

    fn create_modal_busy(&self) -> bool {
        self.create_busy
            || self.modrinth_busy
            || self.curseforge_busy
            || self.local_pack_parsing
            || self.instance_import_loading
            || self.migration_importing
    }

    fn close_create_modal(&mut self, cx: &mut Context<Self>) {
        if self.create_modal_busy() {
            return;
        }
        self.create_modal_open = false;
        self.create_error = None;
        self.create_icon_picker_open = false;
        self.modrinth_request_id = self.modrinth_request_id.wrapping_add(1);
        self.curseforge_request_id = self.curseforge_request_id.wrapping_add(1);
        self.modrinth_results.clear();
        self.curseforge_results.clear();
        self.modrinth_versions.clear();
        self.curseforge_versions.clear();
        self.modrinth_readme = None;
        self.modrinth_readme_loading = false;
        self.modrinth_readme_images.clear();
        self.reset_pack_custom_name(cx);
        cx.notify();
    }

    fn select_create_mode(&mut self, mode: String, cx: &mut Context<Self>) {
        if self.create_modal_busy() && mode != self.create_mode {
            return;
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
            match self.create_tab.as_str() {
                "curseforge" => self.ensure_curseforge_top(cx),
                "modrinth" => self.ensure_modrinth_top(cx),
                _ => {}
            }
        }
        cx.notify();
    }

    fn select_create_tab(&mut self, tab: String, cx: &mut Context<Self>) {
        self.create_tab = tab;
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

    fn toggle_create_icon_picker(&mut self, cx: &mut Context<Self>) {
        self.create_icon_picker_open = !self.create_icon_picker_open;
        cx.notify();
    }

    fn select_modrinth_back(&mut self, cx: &mut Context<Self>) {
        self.reset_pack_custom_name(cx);
        self.modrinth_selected_project = None;
        self.modrinth_versions.clear();
        self.modrinth_selected_version = None;
        self.modrinth_readme = None;
        self.modrinth_readme_loading = false;
        self.modrinth_versions_loading = false;
        self.modrinth_error = None;
        self.modrinth_version_select.update(cx, |select, cx| {
            select.set_options(Vec::new(), cx);
            select.set_value("", cx);
            select.set_loading(false, cx);
        });
        cx.notify();
    }

    fn reset_pack_custom_name(&mut self, cx: &mut Context<Self>) {
        self.pack_needs_custom_name = false;
        self.pack_custom_name_error = None;
        self.modpack_custom_name_value.clear();
        self.modpack_custom_name
            .update(cx, |input, cx| input.set_value("", cx));
    }

    fn cancel_pack_custom_name(&mut self, cx: &mut Context<Self>) {
        self.reset_pack_custom_name(cx);
        cx.notify();
    }

    fn default_pack_name(&self, base: &str) -> String {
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

    fn validate_create_name_value(&self, name: &str) -> Option<String> {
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

    fn schedule_modrinth_search(&mut self, cx: &mut Context<Self>) {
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

    fn ensure_modrinth_top(&mut self, cx: &mut Context<Self>) {
        if self.modrinth_top_requested || !self.modrinth_results.is_empty() || self.modrinth_loading
        {
            return;
        }
        self.modrinth_top_requested = true;
        self.search_modrinth_modpacks(cx);
    }

    fn load_modrinth_icons(&mut self, cx: &mut Context<Self>) {
        let urls: Vec<String> = self
            .modrinth_results
            .iter()
            .filter_map(|project| project.icon_url.clone())
            .collect();
        if urls.is_empty() {
            return;
        }
        let handle = crate::services::tasks::spawn(async move {
            let results = futures::future::join_all(urls.into_iter().map(|url| async move {
                let image = crate::services::modpack_icons::fetch_image(&url).await;
                (url, image)
            }))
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

    fn search_modrinth_modpacks(&mut self, cx: &mut Context<Self>) {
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

    fn select_modrinth_project(&mut self, id: String, cx: &mut Context<Self>) {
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
                let fetched = futures::future::join_all(urls.into_iter().map(|url| async move {
                    let image = crate::services::modpack_icons::fetch_image(&url).await;
                    (url, image)
                }))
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

    fn install_modrinth_modpack(&mut self, cx: &mut Context<Self>) {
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

    fn confirm_modrinth_install_modpack(&mut self, cx: &mut Context<Self>) {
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

    fn apply_create_mc_options(&mut self, versions: Vec<McVersion>, cx: &mut Context<Self>) {
        self.create_versions = versions;
        let filtered: Vec<&McVersion> = self
            .create_versions
            .iter()
            .filter(|version| match version.version_type.as_str() {
                "snapshot" => self.create_show_snapshots,
                "old_alpha" | "old_beta" => self.create_show_alpha,
                _ => true,
            })
            .collect();
        let options: Vec<SelectOption> = filtered
            .iter()
            .map(|version| SelectOption::new(version.id.clone(), version.id.clone()))
            .collect();
        let first = filtered.first().map(|version| version.id.clone());
        self.create_mc = first.clone();
        self.create_loader_version = None;
        self.create_mc_select.update(cx, |select, cx| {
            select.set_loading(false, cx);
            select.set_options(options, cx);
            match first {
                Some(id) => {
                    select.set_disabled(false, cx);
                    select.set_value(id, cx);
                }
                None => {
                    select.set_disabled(true, cx);
                }
            }
        });
        self.load_create_loader_versions(cx);
    }

    fn load_create_versions(&mut self, cx: &mut Context<Self>) {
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

    fn select_create_loader(&mut self, loader: String, cx: &mut Context<Self>) {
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

    fn select_create_mc(&mut self, mc: String, cx: &mut Context<Self>) {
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

    fn load_create_loader_versions(&mut self, cx: &mut Context<Self>) {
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

    fn open_delete_modal(&mut self, uuid: String, cx: &mut Context<Self>) {
        let Some(instance) = self.instances.iter().find(|instance| instance.uuid == uuid) else {
            return;
        };
        self.delete_target = Some((
            instance.uuid.clone(),
            instance.name.clone(),
            instance.path.clone(),
        ));
        self.delete_busy = false;
        self.delete_error = None;
        cx.notify();
    }

    fn close_delete_modal(&mut self, cx: &mut Context<Self>) {
        if self.delete_busy {
            return;
        }
        self.delete_target = None;
        self.delete_error = None;
        cx.notify();
    }

    fn confirm_delete_instance(&mut self, cx: &mut Context<Self>) {
        if self.delete_busy {
            return;
        }
        let Some((uuid, _, path)) = self.delete_target.clone() else {
            return;
        };
        if self.selected_instance.as_deref() == Some(uuid.as_str())
            && matches!(
                self.launch_state,
                LaunchStatus::Starting | LaunchStatus::Started
            )
        {
            self.delete_error =
                Some("No se puede eliminar una instancia mientras está en ejecución".to_string());
            cx.notify();
            return;
        }
        self.delete_busy = true;
        self.delete_error = None;
        cx.notify();
        let handle =
            crate::services::tasks::spawn(crate::services::instances::delete_instance(path));
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                app.delete_busy = false;
                match result {
                    Ok(Ok(())) => {
                        app.instances.retain(|instance| instance.uuid != uuid);
                        if app.selected_instance.as_deref() == Some(uuid.as_str()) {
                            app.selected_instance = None;
                            app.launch_state = LaunchStatus::Idle;
                            app.kill_tx = None;
                            app.last_log = None;
                        }
                        if app.instance_editor.uuid == uuid {
                            app.instance_editor.uuid.clear();
                            app.instance_drawer.open = false;
                            app.instance_drawer.dismissed = true;
                        }
                        app.delete_target = None;
                        app.delete_error = None;
                    }
                    Ok(Err(error)) => app.delete_error = Some(error),
                    Err(error) => app.delete_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn schedule_curseforge_search(&mut self, cx: &mut Context<Self>) {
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

    fn ensure_curseforge_top(&mut self, cx: &mut Context<Self>) {
        if self.curseforge_top_requested
            || !self.curseforge_results.is_empty()
            || self.curseforge_loading
        {
            return;
        }
        self.curseforge_top_requested = true;
        self.search_curseforge_modpacks(cx);
    }

    fn load_curseforge_icons(&mut self, cx: &mut Context<Self>) {
        let urls: Vec<String> = self
            .curseforge_results
            .iter()
            .filter_map(|project| project.logo.clone())
            .collect();
        if urls.is_empty() {
            return;
        }
        let handle = crate::services::tasks::spawn(async move {
            let results = futures::future::join_all(urls.into_iter().map(|url| async move {
                let image = crate::services::modpack_icons::fetch_image(&url).await;
                (url, image)
            }))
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

    fn search_curseforge_modpacks(&mut self, cx: &mut Context<Self>) {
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

    fn select_curseforge_back(&mut self, cx: &mut Context<Self>) {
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

    fn select_curseforge_project(&mut self, id: String, cx: &mut Context<Self>) {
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
                let fetched = futures::future::join_all(urls.into_iter().map(|url| async move {
                    let image = crate::services::modpack_icons::fetch_image(&url).await;
                    (url, image)
                }))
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

    fn select_curseforge_version(&mut self, id: String, cx: &mut Context<Self>) {
        self.curseforge_selected_version = Some(id);
        cx.notify();
    }

    fn install_curseforge_modpack(&mut self, cx: &mut Context<Self>) {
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

    fn confirm_curseforge_install_modpack(&mut self, cx: &mut Context<Self>) {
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

    fn choose_local_modpack(&mut self, cx: &mut Context<Self>) {
        if self.local_pack_parsing || self.create_modal_busy() {
            return;
        }
        let handle = crate::services::tasks::spawn_blocking(move || {
            rfd::FileDialog::new()
                .add_filter("Modpack", &["mrpack", "zip"])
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

    fn confirm_local_modpack(&mut self, cx: &mut Context<Self>) {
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

    fn choose_instance_zip(&mut self, cx: &mut Context<Self>) {
        if self.instance_import_loading || self.create_modal_busy() {
            return;
        }
        let handle = crate::services::tasks::spawn_blocking(move || {
            rfd::FileDialog::new()
                .add_filter("Instancia ZIP", &["zip"])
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

    fn confirm_instance_import(&mut self, cx: &mut Context<Self>) {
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
                    if instance.name != name {
                        if let Ok(renamed) =
                            crate::services::instances::rename_instance(&instance.path, &name)
                        {
                            instance = renamed;
                        }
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

    fn cancel_instance_import(&mut self, cx: &mut Context<Self>) {
        self.instance_import = None;
        self.instance_import_loading = false;
        self.instance_import_name_value.clear();
        self.instance_import_name
            .update(cx, |input, cx| input.set_value("", cx));
        self.create_error = None;
        cx.notify();
    }

    fn select_migration_provider(&mut self, provider: String, cx: &mut Context<Self>) {
        if self.migration_importing || self.migration_scanning {
            return;
        }
        self.migration_provider = provider;
        self.migration_rows.clear();
        self.migration_issues.clear();
        self.migration_results.clear();
        self.migration_scanned = false;
        self.migration_location = None;
        cx.notify();
    }

    fn scan_migration_provider(&mut self, cx: &mut Context<Self>) {
        if self.migration_scanning || self.migration_importing {
            return;
        }
        self.migration_scanning = true;
        self.migration_scanned = false;
        self.migration_rows.clear();
        self.migration_issues.clear();
        self.migration_results.clear();
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            this.update(cx, |app, cx| {
                app.migration_scanning = false;
                app.migration_scanned = true;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn browse_migration_provider(&mut self, cx: &mut Context<Self>) {
        if self.migration_importing || self.migration_scanning {
            return;
        }
        let handle = crate::services::tasks::spawn_blocking(move || {
            rfd::FileDialog::new()
                .pick_folder()
                .map(|path| path.to_string_lossy().to_string())
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Some(path)) = handle.await {
                this.update(cx, |app, cx| {
                    app.migration_location = Some(path);
                    app.migration_scanned = true;
                    app.migration_rows.clear();
                    app.migration_issues.clear();
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn toggle_migration_row(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(row) = self.migration_rows.iter_mut().find(|row| row.id == id) {
            row.selected = !row.selected;
            cx.notify();
        }
    }

    fn toggle_all_migration_rows(&mut self, cx: &mut Context<Self>) {
        let all_selected = self.migration_rows.iter().all(|row| row.selected);
        for row in &mut self.migration_rows {
            row.selected = !all_selected && row.error.is_none();
        }
        cx.notify();
    }

    fn import_migration_rows(&mut self, cx: &mut Context<Self>) {
        if self.migration_importing || self.migration_rows.is_empty() {
            return;
        }
        self.migration_results.clear();
        cx.notify();
    }

    fn finish_migration(&mut self, cx: &mut Context<Self>) {
        self.migration_results.clear();
        self.migration_rows.clear();
        self.migration_scanned = false;
        self.create_mode = "choose".to_string();
        cx.notify();
    }

    fn submit_create_instance(&mut self, cx: &mut Context<Self>) {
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

    fn close_drawer(&mut self, cx: &mut Context<Self>) {
        if !self.drawer.open {
            return;
        }
        self.drawer.close_drawer();
        self.animate_drawer(cx);
        cx.notify();
    }

    fn animate_drawer(&mut self, cx: &mut Context<Self>) {
        if self.drawer.open || self.drawer.dismissed {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(220))
                .await;
            this.update(cx, |app, cx| {
                if !app.drawer.open && !app.drawer.dismissed {
                    app.drawer.dismissed = true;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn sync_market_selects(&mut self, cx: &mut Context<Self>) {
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
                    " · Instalada"
                } else {
                    ""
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

    fn enter_market(&mut self, section: &str, cx: &mut Context<Self>) {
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

    fn leave_market(&mut self, cx: &mut Context<Self>) {
        if self.market.key.is_empty() && self.market.selected_id.is_none() {
            return;
        }
        self.market
            .reset_for(String::new(), ContentType::Mods, MarketFilters::new("", ""));
        self.market.clear_images();
        cx.notify();
    }

    fn market_start_scan(&mut self, silent: bool, cx: &mut Context<Self>) {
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

    fn market_start_enrich(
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

    fn market_apply_local(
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
                self.market.detail_readme_images.clear();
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

    fn market_perform_search(
        &mut self,
        reset: bool,
        page_offset: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        if self.market.key.is_empty() {
            return;
        }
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
            let result = match source {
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
            };
            result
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

    fn market_schedule_search(&mut self, cx: &mut Context<Self>) {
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

    fn market_on_query_change(&mut self, value: String, cx: &mut Context<Self>) {
        if self.market.filters.query == value {
            return;
        }
        self.market.filters.query = value;
        if self.market.filters.source == MarketSource::Local {
            self.market.select_project(None, &[]);
            self.market.checked_files.clear();
            self.sync_market_selects(cx);
            cx.notify();
        } else {
            self.market_schedule_search(cx);
        }
    }

    fn market_clear_query(&mut self, cx: &mut Context<Self>) {
        self.market
            .query
            .update(cx, |input, cx| input.set_value("", cx));
        self.market_on_query_change(String::new(), cx);
    }

    fn market_set_source(&mut self, source: MarketSource, cx: &mut Context<Self>) {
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

    fn market_on_sort_change(&mut self, value: String, cx: &mut Context<Self>) {
        if self.market.filters.source == MarketSource::Local {
            let sort = match value.as_str() {
                "name-desc" => LocalSort::NameDesc,
                _ => LocalSort::NameAsc,
            };
            if self.market.filters.local_sort != sort {
                self.market.filters.local_sort = sort;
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

    fn market_on_category_change(&mut self, value: String, cx: &mut Context<Self>) {
        let category = if value.is_empty() { None } else { Some(value) };
        if self.market.filters.category == category {
            return;
        }
        self.market.filters.category = category;
        self.market_schedule_search(cx);
    }

    fn market_on_local_source_change(&mut self, value: String, cx: &mut Context<Self>) {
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
        self.sync_market_selects(cx);
        cx.notify();
    }

    fn market_on_version_change(&mut self, value: String, cx: &mut Context<Self>) {
        if value.is_empty() {
            return;
        }
        self.market.override_version_id = Some(value);
        self.sync_market_selects(cx);
        cx.notify();
    }

    fn market_set_ownership(&mut self, ownership: ModOwnership, cx: &mut Context<Self>) {
        if self.market.filters.local_ownership == ownership || self.market.local_busy {
            return;
        }
        self.market.filters.local_ownership = ownership;
        self.market.checked_files.clear();
        self.market.select_project(None, &[]);
        cx.notify();
    }

    fn market_set_status(&mut self, status: LocalStatusFilter, cx: &mut Context<Self>) {
        if !self.market.content_type.is_mods()
            || self.market.filters.local_status == status
            || self.market.local_busy
        {
            return;
        }
        self.market.filters.local_status = status;
        self.market.checked_files.clear();
        self.market.select_project(None, &[]);
        cx.notify();
    }

    fn market_clear_filters(&mut self, cx: &mut Context<Self>) {
        self.market.filters.category = None;
        self.market.filters.sort = MarketSort::Auto;
        self.market.filters.local_sort = LocalSort::NameAsc;
        self.market.filters.local_source = LocalSourceFilter::All;
        self.market.filters.local_status = LocalStatusFilter::All;
        self.market.filters.local_ownership = ModOwnership::Own;
        self.market.checked_files.clear();
        if self.market.filters.source == MarketSource::Local {
            self.sync_market_selects(cx);
            cx.notify();
        } else {
            self.market_schedule_search(cx);
        }
    }

    fn market_toggle_checked(&mut self, filename: String, cx: &mut Context<Self>) {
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

    fn market_select_all_local(&mut self, cx: &mut Context<Self>) {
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

    fn market_clear_selection(&mut self, cx: &mut Context<Self>) {
        if !self.market.local_busy {
            self.market.checked_files.clear();
            cx.notify();
        }
    }

    fn market_refresh(&mut self, cx: &mut Context<Self>) {
        if self.market.local_busy {
            return;
        }
        if self.market.filters.source == MarketSource::Local {
            self.market_start_scan(false, cx);
        } else {
            self.market_perform_search(true, None, cx);
        }
    }

    fn market_retry(&mut self, cx: &mut Context<Self>) {
        if self.market.filters.source == MarketSource::Local {
            self.market_start_scan(false, cx);
            return;
        }
        let reset = self.market.remote_items.is_empty();
        let offset = self.market.remote_failed_offset;
        self.market_perform_search(reset, offset, cx);
    }

    fn market_load_more(&mut self, cx: &mut Context<Self>) {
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

    fn market_request_icons(&mut self, urls: Vec<String>, cx: &mut Context<Self>) {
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
            let fetched = futures::future::join_all(pending.into_iter().map(|url| async move {
                let image = crate::services::modpack_icons::fetch_image(&url).await;
                (url, image)
            }))
            .await;
            fetched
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

    fn market_request_readme_images(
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
            futures::future::join_all(urls.into_iter().map(|url| async move {
                let image = crate::services::modpack_icons::fetch_image(&url).await;
                (url, image)
            }))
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
                        app.market.detail_readme_images.insert(url, image);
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

    fn market_select_project(&mut self, id: Option<String>, cx: &mut Context<Self>) {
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

    fn market_load_detail(&mut self, project: MarketProject, cx: &mut Context<Self>) {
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
        self.market.detail_readme_images.clear();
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
                                    app.market.detail_readme = Some(
                                        crate::components::markdown::html_to_markdown(&description),
                                    );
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
                        if let Some(body) = full.body.clone().filter(|body| !body.trim().is_empty())
                        {
                            let urls = crate::components::markdown::extract_image_urls(&body);
                            app.market.detail_readme = Some(body);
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

    fn market_toggle_optional(&mut self, key: String, cx: &mut Context<Self>) {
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

    fn market_cancel_dependencies(&mut self, cx: &mut Context<Self>) {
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

    fn market_close_detail(&mut self, cx: &mut Context<Self>) {
        self.market.select_project(None, &[]);
        self.sync_market_selects(cx);
        cx.notify();
    }

    fn market_open_url(&self, url: String) {
        let _ = open::that_detached(url);
    }

    fn instance_is_busy(&self) -> bool {
        matches!(
            self.launch_state,
            LaunchStatus::Starting | LaunchStatus::Started
        )
    }

    fn market_set_view(&mut self, view: MarketView, cx: &mut Context<Self>) {
        self.market.local_view = view;
        cx.notify();
    }

    fn market_open_folder(&self) {
        let Some((_, path)) = self.selected_instance_info() else {
            return;
        };
        let sub = self.market.content_type.sub_dir();
        crate::services::tasks::spawn_blocking(move || {
            crate::services::instances::open_instance_dir(&path, Some(sub));
        });
    }

    fn market_manage_local(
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

    fn market_run_batch(&mut self, items: Vec<MarketBatchItem>, cx: &mut Context<Self>) {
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

    fn market_import_paths(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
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

    fn market_request_delete(&mut self, filenames: Vec<String>, cx: &mut Context<Self>) {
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
            "¿Eliminar estos {} archivos de la instancia? Esta acción no se puede deshacer.\n\n{}{}",
            filenames.len(),
            preview,
            more
        );
        let handle = crate::services::tasks::spawn_blocking(move || {
            rfd::MessageDialog::new()
                .set_title("Eliminar selección")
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

    fn market_choose_add_files(&mut self, cx: &mut Context<Self>) {
        if self.market.local_busy || self.instance_is_busy() {
            return;
        }
        let mods = self.market.content_type.is_mods();
        let handle = crate::services::tasks::spawn_blocking(move || {
            let extensions: &[&str] = if mods { &["jar", "disabled"] } else { &["zip"] };
            rfd::FileDialog::new()
                .add_filter("Instalados", extensions)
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

    fn market_copy_failures(&mut self, update: bool, cx: &mut Context<Self>) {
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

    fn market_cancel_updates(&mut self, cx: &mut Context<Self>) {
        if self.market.update_busy {
            self.market
                .cancel_updates
                .store(true, std::sync::atomic::Ordering::SeqCst);
            cx.notify();
        }
    }

    fn market_update_mods(&mut self, filenames: Option<Vec<String>>, cx: &mut Context<Self>) {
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

    fn open_market_dependency_prompt(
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

    fn market_install_quick(&mut self, project_id: String, cx: &mut Context<Self>) {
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
                    project: MarketProject,
                    version: MarketVersion,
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
                                project: project.clone(),
                                version,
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
            let project_for_update = project.clone();
            let confirm_handle = crate::services::tasks::spawn(async move {
                crate::services::market_flow::confirm_install(
                    &path,
                    content_type,
                    &loader,
                    &game_version,
                    &project,
                    &version,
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

    fn market_install_detail(&mut self, cx: &mut Context<Self>) {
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
                    &path,
                    content_type,
                    &loader,
                    &game_version,
                    &confirm_project,
                    &confirm_version,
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

    fn market_confirm_dependencies(&mut self, cx: &mut Context<Self>) {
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
                    &path,
                    content_type,
                    &loader,
                    &game_version,
                    &prompt_for_task.project,
                    &prompt_for_task.version,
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

    fn market_enable_dependency(&mut self, filename: String, cx: &mut Context<Self>) {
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

    fn market_copy_value(&mut self, value: String, cx: &mut Context<Self>) {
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

    fn market_update_latest(&mut self, cx: &mut Context<Self>) {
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

    fn render_market_panel(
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
                readme_images: &self.market.detail_readme_images,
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

    fn instance_editor_is_running(&self) -> bool {
        self.selected_instance.as_deref() == Some(self.instance_editor.uuid.as_str())
            && matches!(
                self.launch_state,
                LaunchStatus::Starting | LaunchStatus::Started
            )
    }

    fn instance_editor_final_version(&self) -> String {
        let loader = self.instance_editor.loader.as_str();
        let mc = self.instance_editor.mc_version.as_str();
        let lv = self.instance_editor.loader_version.as_str();
        if loader.is_empty() || mc.is_empty() {
            return String::new();
        }
        match loader {
            "vanilla" => mc.to_string(),
            "fabric" if !lv.is_empty() => format!("fabric-loader-{lv}-{mc}"),
            "quilt" if !lv.is_empty() => format!("quilt-loader-{lv}-{mc}"),
            "forge" if !lv.is_empty() => format!("{mc}-forge-{lv}"),
            "neoforge" if !lv.is_empty() => format!("{mc}-neoforge-{lv}"),
            "optifine" if !lv.is_empty() => format!("{mc}-OptiFine_{lv}"),
            _ => String::new(),
        }
    }

    fn instance_editor_version_valid(&self) -> bool {
        if self.instance_editor.mc_versions_loading || self.instance_editor.loader_versions_loading
        {
            return false;
        }
        let loader = self.instance_editor.loader.as_str();
        if loader.is_empty() || self.instance_editor.mc_version.is_empty() {
            return false;
        }
        loader == "vanilla" || !self.instance_editor.loader_version.is_empty()
    }

    fn refresh_instance_editor_version_installed(&mut self) {
        let final_version = self.instance_editor_final_version();
        self.instance_editor.version_installed =
            !final_version.is_empty() && versions::is_version_installed(&final_version);
    }

    fn sync_instance_editor_version_selects(&mut self, cx: &mut Context<Self>) {
        let mc_versions = self.instance_editor.mc_versions.clone();
        let mc_loading = self.instance_editor.mc_versions_loading;
        let mc_value = self.instance_editor.mc_version.clone();
        let mc_empty = mc_versions.is_empty();
        let mc_options: Vec<SelectOption> = mc_versions
            .into_iter()
            .map(|version| SelectOption::new(version.clone(), version))
            .collect();
        let mc_placeholder = "Seleccionar versión de Minecraft";
        self.instance_editor.mc_select.update(cx, |select, cx| {
            select.set_options(mc_options, cx);
            select.set_value(mc_value, cx);
            select.set_loading(mc_loading, cx);
            select.set_disabled(mc_loading || mc_empty, cx);
            select.set_placeholder(mc_placeholder, cx);
        });

        let loader = self.instance_editor.loader.clone();
        let loader_versions = self.instance_editor.loader_versions.clone();
        let loader_loading = self.instance_editor.loader_versions_loading;
        let loader_value = self.instance_editor.loader_version.clone();
        let loader_empty = loader_versions.is_empty();
        let loader_options: Vec<SelectOption> = loader_versions
            .into_iter()
            .map(|version| SelectOption::new(version.clone(), version))
            .collect();
        let loader_placeholder = if loader == "vanilla" {
            "No se necesita loader"
        } else {
            "Seleccionar versión del loader"
        };
        let loader_disabled = loader == "vanilla" || loader_loading || loader_empty;
        self.instance_editor.loader_select.update(cx, |select, cx| {
            select.set_options(loader_options, cx);
            select.set_value(loader_value, cx);
            select.set_loading(loader_loading, cx);
            select.set_disabled(loader_disabled, cx);
            select.set_placeholder(loader_placeholder, cx);
        });
    }

    fn sync_instance_editor_controls(&mut self, cx: &mut Context<Self>) {
        let overrides_disabled = !self.instance_editor.use_overrides
            || self.instance_editor.saving
            || self.instance_editor.repairing;
        self.instance_editor
            .java_select
            .update(cx, |select, cx| select.set_disabled(overrides_disabled, cx));
        self.instance_editor
            .min_mem
            .update(cx, |input, cx| input.set_disabled(overrides_disabled, cx));
        self.instance_editor
            .max_mem
            .update(cx, |input, cx| input.set_disabled(overrides_disabled, cx));
        let options_locked = self.instance_editor.options_busy || self.instance_editor_is_running();
        self.instance_editor
            .options_profile_select
            .update(cx, |select, cx| select.set_disabled(options_locked, cx));
        self.instance_editor
            .options_new_name
            .update(cx, |input, cx| input.set_disabled(options_locked, cx));
    }

    fn sync_instance_editor_options_select(&mut self, cx: &mut Context<Self>) {
        let mut options = vec![SelectOption::new("", "Ninguno")];
        for profile in &self.instance_editor.profiles {
            options.push(SelectOption::new(profile.id.clone(), profile.name.clone()));
        }
        let value = self.instance_editor.options_profile_id.clone();
        let locked = self.instance_editor.options_busy || self.instance_editor_is_running();
        self.instance_editor
            .options_profile_select
            .update(cx, |select, cx| {
                select.set_options(options, cx);
                select.set_value(value, cx);
                select.set_loading(false, cx);
                select.set_disabled(locked, cx);
            });
    }

    fn animate_instance_drawer(&mut self, cx: &mut Context<Self>) {
        if self.instance_drawer.open || self.instance_drawer.dismissed {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(220))
                .await;
            this.update(cx, |app, cx| {
                if !app.instance_drawer.open && !app.instance_drawer.dismissed {
                    app.instance_drawer.dismissed = true;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn open_instance_editor(&mut self, uuid: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(instance) = self
            .instances
            .iter()
            .find(|instance| instance.uuid == uuid)
            .cloned()
        else {
            return;
        };
        let icon = instance_icon_string(instance.icon.as_ref());
        let (loader, mc_version, loader_version) = versions::parse_version_id(&instance.version);
        let saved = crate::services::instances::load_saved_settings();
        let (use_overrides, java_version, min_value, max_value, jvm_text) =
            match instance.overrides.as_ref() {
                Some(overrides) => {
                    let java = overrides
                        .java_version
                        .map(|version| version.to_string())
                        .unwrap_or_else(|| "default".to_string());
                    let (min, max) = overrides
                        .memory
                        .as_ref()
                        .map(|memory| {
                            (
                                memory.min_mem as f32 / 1024.0,
                                memory.max_mem as f32 / 1024.0,
                            )
                        })
                        .unwrap_or((1.0, 2.0));
                    let args = overrides.jvm_args.clone().unwrap_or_default().join(" ");
                    (true, java, min, max, args)
                }
                None => (false, "default".to_string(), 1.0, 2.0, String::new()),
            };
        let versions_gen = self.instance_editor.versions_gen.wrapping_add(1);
        let loader_versions_gen = self.instance_editor.loader_versions_gen.wrapping_add(1);
        let options_gen = self.instance_editor.options_gen.wrapping_add(1);
        let jar_gen = self.instance_editor.jar_gen.wrapping_add(1);
        let saving_gen = self.instance_editor.saving_gen.wrapping_add(1);
        {
            let editor = &mut self.instance_editor;
            editor.uuid = instance.uuid.clone();
            editor.path = instance.path.clone();
            editor.selected_icon = icon;
            editor.loader = loader;
            editor.mc_version = mc_version;
            editor.loader_version = loader_version;
            editor.mc_versions.clear();
            editor.loader_versions.clear();
            editor.mc_versions_loading = true;
            editor.loader_versions_loading = false;
            editor.versions_error = None;
            editor.versions_gen = versions_gen;
            editor.loader_versions_gen = loader_versions_gen;
            editor.repairing = false;
            editor.use_overrides = use_overrides;
            editor.java_version = java_version.clone();
            editor.min_mem_value = min_value;
            editor.max_mem_value = max_value;
            editor.saving = false;
            editor.saving_gen = saving_gen;
            editor.options_profile_id = instance.options_profile_id.clone().unwrap_or_default();
            editor.options_auto_apply = instance.auto_apply_options;
            editor.options_busy = false;
            editor.options_show_save_form = false;
            editor.options_new_name_value.clear();
            editor.options_gen = options_gen;
            editor.profiles.clear();
            editor.jar_config = None;
            editor.jar_loading = true;
            editor.jar_working = false;
            editor.jar_error = None;
            editor.jar_gen = jar_gen;
            editor.error = None;
            editor.show_snapshots = saved.get("show_snapshots").copied().unwrap_or(false);
            editor.show_alpha = saved.get("show_alpha").copied().unwrap_or(false);
            editor.hovered_loader = None;
        }
        self.refresh_instance_editor_version_installed();
        self.instance_editor
            .name_input
            .update(cx, |input, cx| input.set_value(instance.name.clone(), cx));
        self.instance_editor
            .jvm_args
            .update(cx, |area, cx| area.set_value(jvm_text, cx));
        self.instance_editor.min_mem.update(cx, |input, cx| {
            input.set_value(format_mem_gb(min_value), cx)
        });
        self.instance_editor.max_mem.update(cx, |input, cx| {
            input.set_value(format_mem_gb(max_value), cx)
        });
        let java_value = self.instance_editor.java_version.clone();
        self.instance_editor
            .java_select
            .update(cx, |select, cx| select.set_value(java_value, cx));
        self.instance_editor
            .options_new_name
            .update(cx, |input, cx| input.set_value("", cx));
        let profile_value = self.instance_editor.options_profile_id.clone();
        self.instance_editor
            .options_profile_select
            .update(cx, |select, cx| {
                select.set_options(vec![SelectOption::new("", "Ninguno")], cx);
                select.set_value(profile_value, cx);
                select.set_loading(true, cx);
            });
        self.sync_instance_editor_version_selects(cx);
        self.sync_instance_editor_controls(cx);
        self.instance_editor_load_jar(cx);
        self.instance_editor_load_mc_versions(cx);

        let options_uuid = instance.uuid.clone();
        let profiles_handle =
            crate::services::tasks::spawn_blocking(options_profiles::list_options_profiles);
        cx.spawn(async move |this, cx| {
            let profiles = profiles_handle.await.unwrap_or_default();
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != options_uuid
                    || app.instance_editor.options_gen != options_gen
                {
                    return;
                }
                app.instance_editor.profiles = profiles;
                app.instance_editor
                    .options_profile_select
                    .update(cx, |select, cx| select.set_loading(false, cx));
                app.sync_instance_editor_options_select(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();

        if self.instance_drawer.open && !self.instance_drawer.dismissed {
            cx.notify();
        } else {
            self.instance_drawer.width = 340.0;
            self.instance_drawer
                .open_drawer(DrawerDirection::Right, false);
            let entity = cx.entity();
            window.on_next_frame(move |_window, cx| {
                entity.update(cx, |app, cx| {
                    app.instance_drawer.start_open();
                    cx.notify();
                });
            });
            self.animate_instance_drawer(cx);
            cx.notify();
        }
    }

    fn close_instance_drawer(&mut self, cx: &mut Context<Self>) {
        if !self.instance_drawer.open {
            return;
        }
        self.instance_drawer.close_drawer();
        self.animate_instance_drawer(cx);
        cx.notify();
    }

    fn instance_editor_load_mc_versions(&mut self, cx: &mut Context<Self>) {
        let uuid = self.instance_editor.uuid.clone();
        if uuid.is_empty() {
            return;
        }
        let generation = self.instance_editor.versions_gen.wrapping_add(1);
        {
            let editor = &mut self.instance_editor;
            editor.versions_gen = generation;
            editor.loader_versions_gen = editor.loader_versions_gen.wrapping_add(1);
            editor.mc_versions_loading = true;
            editor.loader_versions_loading = false;
            editor.versions_error = None;
            editor.mc_versions.clear();
            editor.loader_versions.clear();
        }
        let loader = self.instance_editor.loader.clone();
        let show_snapshots = self.instance_editor.show_snapshots;
        let show_alpha = self.instance_editor.show_alpha;
        self.sync_instance_editor_version_selects(cx);
        let handle = crate::services::tasks::spawn(async move {
            let fetched = versions::fetch_mc_versions(&loader, show_snapshots, show_alpha).await;
            let installed = tokio::task::spawn_blocking(versions::installed_versions)
                .await
                .unwrap_or_default();
            (fetched, installed)
        });
        cx.spawn(async move |this, cx| {
            let (result, installed) = handle
                .await
                .unwrap_or_else(|error| (Err(error.to_string()), Vec::new()));
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid
                    || app.instance_editor.versions_gen != generation
                {
                    return;
                }
                app.instance_editor.mc_versions_loading = false;
                match result {
                    Ok(list) => {
                        let target_loader = app.instance_editor.loader.clone();
                        let mut merged = list;
                        for version_id in installed {
                            let (installed_loader, installed_mc, _) =
                                versions::parse_version_id(&version_id);
                            if let Some(mc) = instance_editor_installed_mc(
                                &target_loader,
                                &installed_loader,
                                &installed_mc,
                            ) && !mc.is_empty()
                                && !merged.iter().any(|value| value == &mc)
                            {
                                merged.push(mc);
                            }
                        }
                        merged.sort_by(|a, b| compare_version_strings(b, a));
                        merged.dedup();
                        let current = app.instance_editor.mc_version.clone();
                        let next_mc = if merged.is_empty() {
                            String::new()
                        } else if !current.is_empty()
                            && merged.iter().any(|value| value == &current)
                        {
                            current
                        } else {
                            merged.first().cloned().unwrap_or_default()
                        };
                        app.instance_editor.mc_versions = merged;
                        app.instance_editor.mc_version = next_mc;
                        if app.instance_editor.loader == "vanilla" {
                            app.instance_editor.loader_version.clear();
                            app.instance_editor.loader_versions.clear();
                            app.instance_editor.loader_versions_loading = false;
                            app.sync_instance_editor_version_selects(cx);
                        } else if !app.instance_editor.mc_version.is_empty() {
                            app.instance_editor_load_loader_versions(cx);
                        } else {
                            app.sync_instance_editor_version_selects(cx);
                        }
                    }
                    Err(error) => {
                        app.instance_editor.versions_error = Some(error);
                        app.instance_editor.mc_versions.clear();
                        app.sync_instance_editor_version_selects(cx);
                    }
                }
                app.refresh_instance_editor_version_installed();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_load_loader_versions(&mut self, cx: &mut Context<Self>) {
        let uuid = self.instance_editor.uuid.clone();
        if uuid.is_empty() {
            return;
        }
        let generation = self.instance_editor.loader_versions_gen.wrapping_add(1);
        self.instance_editor.loader_versions_gen = generation;
        let loader = self.instance_editor.loader.clone();
        let mc_version = self.instance_editor.mc_version.clone();
        if loader == "vanilla" || mc_version.is_empty() {
            self.instance_editor.loader_versions.clear();
            self.instance_editor.loader_versions_loading = false;
            self.instance_editor.loader_version.clear();
            self.sync_instance_editor_version_selects(cx);
            self.refresh_instance_editor_version_installed();
            cx.notify();
            return;
        }
        self.instance_editor.loader_versions_loading = true;
        self.instance_editor.loader_versions.clear();
        self.sync_instance_editor_version_selects(cx);
        let handle = crate::services::tasks::spawn(async move {
            versions::fetch_loader_versions(&loader, &mc_version).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid
                    || app.instance_editor.loader_versions_gen != generation
                {
                    return;
                }
                app.instance_editor.loader_versions_loading = false;
                match result {
                    Ok(list) => {
                        let current = app.instance_editor.loader_version.clone();
                        let next = if list.is_empty() {
                            String::new()
                        } else if !current.is_empty() && list.iter().any(|value| value == &current)
                        {
                            current
                        } else {
                            list.first().cloned().unwrap_or_default()
                        };
                        app.instance_editor.loader_versions = list;
                        app.instance_editor.loader_version = next;
                    }
                    Err(error) => {
                        app.instance_editor.versions_error = Some(error);
                        app.instance_editor.loader_versions.clear();
                    }
                }
                app.sync_instance_editor_version_selects(cx);
                app.refresh_instance_editor_version_installed();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_set_hovered_loader(
        &mut self,
        loader: String,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        if hovered {
            if self.instance_editor.hovered_loader.as_deref() != Some(loader.as_str()) {
                self.instance_editor.hovered_loader = Some(loader);
                cx.notify();
            }
        } else if self.instance_editor.hovered_loader.as_deref() == Some(loader.as_str()) {
            self.instance_editor.hovered_loader = None;
            cx.notify();
        }
    }

    fn instance_editor_select_loader(&mut self, loader: String, cx: &mut Context<Self>) {
        if loader.is_empty() || self.instance_editor.loader == loader {
            return;
        }
        self.instance_editor.loader = loader;
        self.instance_editor.mc_version.clear();
        self.instance_editor.loader_version.clear();
        self.instance_editor.loader_versions.clear();
        self.instance_editor.mc_versions.clear();
        self.instance_editor.versions_error = None;
        self.instance_editor_load_mc_versions(cx);
        self.refresh_instance_editor_version_installed();
        cx.notify();
    }

    fn instance_editor_select_mc(&mut self, mc_version: String, cx: &mut Context<Self>) {
        if self.instance_editor.mc_version == mc_version {
            return;
        }
        self.instance_editor.mc_version = mc_version;
        self.instance_editor.loader_version.clear();
        self.instance_editor.loader_versions.clear();
        self.instance_editor_load_loader_versions(cx);
        self.refresh_instance_editor_version_installed();
        cx.notify();
    }

    fn instance_editor_select_loader_version(&mut self, version: String, cx: &mut Context<Self>) {
        if self.instance_editor.loader_version == version {
            return;
        }
        self.instance_editor.loader_version = version.clone();
        self.instance_editor
            .loader_select
            .update(cx, |select, cx| select.set_value(version, cx));
        self.refresh_instance_editor_version_installed();
        cx.notify();
    }

    fn instance_editor_toggle_section(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.instance_editor.sections.len() {
            self.instance_editor.sections[index] = !self.instance_editor.sections[index];
            cx.notify();
        }
    }

    fn instance_editor_select_icon(&mut self, icon: Option<String>, cx: &mut Context<Self>) {
        self.instance_editor.selected_icon = icon;
        cx.notify();
    }

    fn instance_editor_upload_icon(&mut self, cx: &mut Context<Self>) {
        if self.instance_editor_is_running() {
            return;
        }
        let uuid = self.instance_editor.uuid.clone();
        let Some(path) = self
            .instances
            .iter()
            .find(|instance| instance.uuid == uuid)
            .map(|instance| instance.path.clone())
        else {
            return;
        };
        let handle = crate::services::tasks::spawn_blocking(move || {
            let source = rfd::FileDialog::new()
                .add_filter("Imagen", &["png", "jpg", "jpeg", "webp", "gif"])
                .pick_file();
            let Some(source) = source else {
                return Ok::<Option<Instance>, String>(None);
            };
            crate::services::instances::upload_instance_icon(&path, &source.to_string_lossy())
                .map(Some)
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid {
                    return;
                }
                match result {
                    Ok(Ok(Some(updated))) => {
                        app.instance_editor.selected_icon =
                            instance_icon_string(updated.icon.as_ref());
                        app.update_instance_in_state(updated, cx);
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => app.instance_editor.error = Some(error),
                    Err(error) => app.instance_editor.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_set_overrides(&mut self, use_overrides: bool, cx: &mut Context<Self>) {
        self.instance_editor.use_overrides = use_overrides;
        self.sync_instance_editor_controls(cx);
        cx.notify();
    }

    fn instance_editor_java_change(&mut self, value: String, cx: &mut Context<Self>) {
        self.instance_editor.java_version = value;
        if self.instance_editor.use_overrides
            && !self.instance_editor.saving
            && !self.instance_editor.repairing
        {
            self.instance_editor_save(cx);
        } else {
            cx.notify();
        }
    }

    fn instance_editor_min_mem_input(&mut self, value: String, cx: &mut Context<Self>) {
        let normalized = value.trim().replace(',', ".");
        let parsed: Option<f32> = normalized.parse().ok();
        if let Some(parsed) = parsed
            && parsed.is_finite()
        {
            self.instance_editor.min_mem_value =
                clamp_mem_gb(parsed, 0.5, self.instance_editor.max_mem_value.max(0.5));
        }
        cx.notify();
    }

    fn instance_editor_max_mem_input(&mut self, value: String, cx: &mut Context<Self>) {
        let normalized = value.trim().replace(',', ".");
        let parsed: Option<f32> = normalized.parse().ok();
        if let Some(parsed) = parsed
            && parsed.is_finite()
        {
            self.instance_editor.max_mem_value =
                clamp_mem_gb(parsed, self.instance_editor.min_mem_value.min(64.0), 64.0);
        }
        cx.notify();
    }

    fn instance_editor_step_min_mem(&mut self, delta: f32, cx: &mut Context<Self>) {
        let next = clamp_mem_gb(
            self.instance_editor.min_mem_value + delta,
            0.5,
            self.instance_editor.max_mem_value.max(0.5),
        );
        self.instance_editor.min_mem_value = next;
        let text = format_mem_gb(next);
        self.instance_editor
            .min_mem
            .update(cx, |input, cx| input.set_value(text, cx));
        cx.notify();
    }

    fn instance_editor_step_max_mem(&mut self, delta: f32, cx: &mut Context<Self>) {
        let next = clamp_mem_gb(
            self.instance_editor.max_mem_value + delta,
            self.instance_editor.min_mem_value.min(64.0),
            64.0,
        );
        self.instance_editor.max_mem_value = next;
        let text = format_mem_gb(next);
        self.instance_editor
            .max_mem
            .update(cx, |input, cx| input.set_value(text, cx));
        cx.notify();
    }

    fn instance_editor_build_payload(
        &self,
        cx: &Context<Self>,
    ) -> Option<(
        String,
        String,
        String,
        String,
        Option<String>,
        Option<InstOverrides>,
    )> {
        if !self.instance_editor_version_valid() {
            return None;
        }
        let uuid = self.instance_editor.uuid.clone();
        let instance = self.instances.iter().find(|item| item.uuid == uuid)?;
        let path = instance.path.clone();
        let name = self
            .instance_editor
            .name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let version = self.instance_editor_final_version();
        let icon = self.instance_editor.selected_icon.clone();
        let overrides = if self.instance_editor.use_overrides {
            let java_version = if self.instance_editor.java_version.is_empty()
                || self.instance_editor.java_version == "default"
            {
                None
            } else {
                self.instance_editor.java_version.parse::<u8>().ok()
            };
            let min_mem = (self.instance_editor.min_mem_value * 1024.0)
                .round()
                .max(0.0) as u32;
            let max_mem = (self.instance_editor.max_mem_value * 1024.0)
                .round()
                .max(0.0) as u32;
            let args: Vec<String> = self
                .instance_editor
                .jvm_args
                .read(cx)
                .value()
                .split_whitespace()
                .map(str::to_string)
                .collect();
            Some(InstOverrides {
                java_version,
                memory: Some(RamOverrides { min_mem, max_mem }),
                jvm_args: if args.is_empty() { None } else { Some(args) },
            })
        } else {
            None
        };
        Some((uuid, path, name, version, icon, overrides))
    }

    fn instance_editor_save(&mut self, cx: &mut Context<Self>) {
        let Some((uuid, path, name, version, icon, overrides)) =
            self.instance_editor_build_payload(cx)
        else {
            return;
        };
        self.instance_editor.error = None;
        self.instance_editor.saving = true;
        self.sync_instance_editor_controls(cx);
        cx.notify();
        let handle = crate::services::tasks::spawn_blocking(move || {
            crate::services::instances::update_instance(
                &path,
                Some(name),
                Some(version),
                Some(icon),
                overrides,
            )
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid {
                    return;
                }
                match result {
                    Ok(Ok(updated)) => {
                        let new_path = updated.path.clone();
                        app.update_instance_in_state(updated, cx);
                        app.instance_editor.path = new_path;
                        app.sync_instance_editor_controls(cx);
                        let token = app.instance_editor.saving_gen.wrapping_add(1);
                        app.instance_editor.saving_gen = token;
                        let uuid_for_timer = uuid.clone();
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(1000))
                                .await;
                            this.update(cx, |app, cx| {
                                if app.instance_editor.saving_gen == token
                                    && app.instance_editor.uuid == uuid_for_timer
                                {
                                    app.instance_editor.saving = false;
                                    app.sync_instance_editor_controls(cx);
                                    cx.notify();
                                }
                            })
                            .ok();
                        })
                        .detach();
                    }
                    Ok(Err(error)) => {
                        app.instance_editor.saving = false;
                        app.instance_editor.error = Some(error);
                        app.sync_instance_editor_controls(cx);
                    }
                    Err(error) => {
                        app.instance_editor.saving = false;
                        app.instance_editor.error = Some(error.to_string());
                        app.sync_instance_editor_controls(cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_repair(&mut self, cx: &mut Context<Self>) {
        if self.instance_editor.repairing {
            return;
        }
        let Some((uuid, path, name, version, icon, overrides)) =
            self.instance_editor_build_payload(cx)
        else {
            return;
        };
        let original_version = self
            .instances
            .iter()
            .find(|instance| instance.uuid == uuid)
            .map(|instance| instance.version.clone())
            .unwrap_or_default();
        self.instance_editor.error = None;
        self.instance_editor.repairing = true;
        self.sync_instance_editor_controls(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut updated_instance: Option<Instance> = None;
            let mut save_result: Result<(), String> = Ok(());
            if version != original_version {
                let save_version = version.clone();
                let result = crate::services::tasks::spawn_blocking(move || {
                    crate::services::instances::update_instance(
                        &path,
                        Some(name),
                        Some(save_version),
                        Some(icon),
                        overrides,
                    )
                })
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
                match result {
                    Ok(updated) => updated_instance = Some(updated),
                    Err(error) => save_result = Err(error),
                }
            }
            let mut queue_result: Result<(), String> = Ok(());
            if save_result.is_ok() {
                let version_for_check = version.clone();
                let installed = crate::services::tasks::spawn_blocking(move || {
                    versions::is_version_installed(&version_for_check)
                })
                .await
                .unwrap_or(false);
                queue_result = crate::services::tasks::spawn_blocking(move || {
                    versions::enqueue_version_install(version, installed)
                })
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            }
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid {
                    return;
                }
                if let Some(updated) = updated_instance {
                    app.update_instance_in_state(updated, cx);
                }
                match save_result.and_then(|_| queue_result) {
                    Ok(()) => {
                        app.instance_editor.repairing = false;
                        app.sync_instance_editor_controls(cx);
                        app.close_instance_drawer(cx);
                    }
                    Err(error) => {
                        app.instance_editor.repairing = false;
                        app.instance_editor.error = Some(error);
                        app.sync_instance_editor_controls(cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_load_jar(&mut self, cx: &mut Context<Self>) {
        let uuid = self.instance_editor.uuid.clone();
        if uuid.is_empty() {
            return;
        }
        let path = self.instance_editor.path.clone();
        let generation = self.instance_editor.jar_gen.wrapping_add(1);
        self.instance_editor.jar_gen = generation;
        self.instance_editor.jar_loading = true;
        self.instance_editor.jar_error = None;
        cx.notify();
        let handle = crate::services::tasks::spawn_blocking(move || {
            minecraft_jar::load_minecraft_jar(&path)
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid || app.instance_editor.jar_gen != generation {
                    return;
                }
                app.instance_editor.jar_loading = false;
                match result {
                    Ok(config) => {
                        app.instance_editor.jar_config = Some(config);
                        app.instance_editor.jar_error = None;
                    }
                    Err(error) => app.instance_editor.jar_error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_apply_jar_action(&mut self, action: JarAction, cx: &mut Context<Self>) {
        if self.instance_editor.jar_loading || self.instance_editor.jar_working {
            return;
        }
        if self.instance_editor_is_running() {
            return;
        }
        let uuid = self.instance_editor.uuid.clone();
        let path = self.instance_editor.path.clone();
        let generation = self.instance_editor.jar_gen;
        self.instance_editor.jar_working = true;
        self.instance_editor.jar_error = None;
        cx.notify();
        let handle = crate::services::tasks::spawn_blocking(move || {
            minecraft_jar::apply_minecraft_jar_action(&path, action)
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid || app.instance_editor.jar_gen != generation {
                    return;
                }
                app.instance_editor.jar_working = false;
                match result {
                    Ok(config) => {
                        app.instance_editor.jar_config = Some(config);
                        app.instance_editor.jar_error = None;
                    }
                    Err(error) => app.instance_editor.jar_error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_jar_add(&mut self, cx: &mut Context<Self>) {
        if self.instance_editor.jar_loading
            || self.instance_editor.jar_working
            || self.instance_editor_is_running()
            || self.instance_editor.jar_config.is_none()
        {
            return;
        }
        let uuid = self.instance_editor.uuid.clone();
        let path = self.instance_editor.path.clone();
        let generation = self.instance_editor.jar_gen;
        self.instance_editor.jar_working = true;
        self.instance_editor.jar_error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let paths = crate::services::tasks::spawn_blocking(move || {
                rfd::FileDialog::new()
                    .set_title("Agregar a Minecraft.jar")
                    .add_filter("JAR / ZIP", &["jar", "zip"])
                    .pick_files()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|path| path.to_path_buf())
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            if paths.is_empty() {
                this.update(cx, |app, cx| {
                    if app.instance_editor.uuid == uuid && app.instance_editor.jar_gen == generation
                    {
                        app.instance_editor.jar_working = false;
                        cx.notify();
                    }
                })
                .ok();
                return;
            }
            let result = crate::services::tasks::spawn_blocking(move || {
                minecraft_jar::apply_minecraft_jar_action(&path, JarAction::Add { paths })
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid || app.instance_editor.jar_gen != generation {
                    return;
                }
                app.instance_editor.jar_working = false;
                match result {
                    Ok(config) => {
                        app.instance_editor.jar_config = Some(config);
                        app.instance_editor.jar_error = None;
                    }
                    Err(error) => app.instance_editor.jar_error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_jar_replace(&mut self, cx: &mut Context<Self>) {
        if self.instance_editor.jar_loading
            || self.instance_editor.jar_working
            || self.instance_editor_is_running()
            || self.instance_editor.jar_config.is_none()
        {
            return;
        }
        let uuid = self.instance_editor.uuid.clone();
        let path = self.instance_editor.path.clone();
        let generation = self.instance_editor.jar_gen;
        self.instance_editor.jar_working = true;
        self.instance_editor.jar_error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let path_choice = crate::services::tasks::spawn_blocking(move || {
                rfd::FileDialog::new()
                    .set_title("Reemplazar Minecraft.jar")
                    .add_filter("JAR", &["jar"])
                    .pick_file()
                    .map(|path| path.to_path_buf())
            })
            .await
            .unwrap_or(None);
            let Some(path_choice) = path_choice else {
                this.update(cx, |app, cx| {
                    if app.instance_editor.uuid == uuid && app.instance_editor.jar_gen == generation
                    {
                        app.instance_editor.jar_working = false;
                        cx.notify();
                    }
                })
                .ok();
                return;
            };
            let result = crate::services::tasks::spawn_blocking(move || {
                minecraft_jar::apply_minecraft_jar_action(
                    &path,
                    JarAction::Replace { path: path_choice },
                )
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid || app.instance_editor.jar_gen != generation {
                    return;
                }
                app.instance_editor.jar_working = false;
                match result {
                    Ok(config) => {
                        app.instance_editor.jar_config = Some(config);
                        app.instance_editor.jar_error = None;
                    }
                    Err(error) => app.instance_editor.jar_error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_jar_toggle(&mut self, file: String, enabled: bool, cx: &mut Context<Self>) {
        self.instance_editor_apply_jar_action(JarAction::Toggle { file, enabled }, cx);
    }

    fn instance_editor_jar_move(&mut self, file: String, offset: i32, cx: &mut Context<Self>) {
        self.instance_editor_apply_jar_action(JarAction::Move { file, offset }, cx);
    }

    fn instance_editor_jar_remove(&mut self, file: String, cx: &mut Context<Self>) {
        self.instance_editor_apply_jar_action(JarAction::Remove { file }, cx);
    }

    fn instance_editor_jar_restore(&mut self, cx: &mut Context<Self>) {
        self.instance_editor_apply_jar_action(JarAction::Restore, cx);
    }

    fn instance_editor_options_profile_change(&mut self, value: String, cx: &mut Context<Self>) {
        if self.instance_editor.options_busy || self.instance_editor_is_running() {
            self.sync_instance_editor_options_select(cx);
            return;
        }
        self.instance_editor.options_profile_id = value;
        self.instance_editor_persist_options_profile(cx);
    }

    fn instance_editor_persist_options_profile(&mut self, cx: &mut Context<Self>) {
        if self.instance_editor.options_busy {
            return;
        }
        let uuid = self.instance_editor.uuid.clone();
        if uuid.is_empty() {
            return;
        }
        let Some(path) = self
            .instances
            .iter()
            .find(|instance| instance.uuid == uuid)
            .map(|instance| instance.path.clone())
        else {
            return;
        };
        let profile_id = if self.instance_editor.options_profile_id.is_empty() {
            None
        } else {
            Some(self.instance_editor.options_profile_id.clone())
        };
        let auto_apply = self.instance_editor.options_auto_apply;
        let generation = self.instance_editor.options_gen;
        self.instance_editor.options_busy = true;
        self.instance_editor.error = None;
        self.sync_instance_editor_controls(cx);
        cx.notify();
        let handle = crate::services::tasks::spawn_blocking(move || {
            crate::services::instances::set_instance_options_profile(
                &path,
                profile_id.as_deref(),
                auto_apply,
            )
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid || app.instance_editor.options_gen != generation
                {
                    return;
                }
                app.instance_editor.options_busy = false;
                match result {
                    Ok(Ok(updated)) => app.update_instance_in_state(updated, cx),
                    Ok(Err(error)) => app.instance_editor.error = Some(error),
                    Err(error) => app.instance_editor.error = Some(error.to_string()),
                }
                app.sync_instance_editor_controls(cx);
                app.sync_instance_editor_options_select(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_set_options_auto_apply(&mut self, value: bool, cx: &mut Context<Self>) {
        if self.instance_editor.options_busy || self.instance_editor_is_running() {
            return;
        }
        self.instance_editor.options_auto_apply = value;
        self.instance_editor_persist_options_profile(cx);
    }

    fn instance_editor_options_apply_now(&mut self, cx: &mut Context<Self>) {
        if self.instance_editor.options_busy
            || self.instance_editor_is_running()
            || self.instance_editor.options_profile_id.is_empty()
        {
            return;
        }
        let uuid = self.instance_editor.uuid.clone();
        let Some(path) = self
            .instances
            .iter()
            .find(|instance| instance.uuid == uuid)
            .map(|instance| instance.path.clone())
        else {
            return;
        };
        let profile_id = self.instance_editor.options_profile_id.clone();
        let generation = self.instance_editor.options_gen;
        self.instance_editor.options_busy = true;
        self.instance_editor.error = None;
        self.sync_instance_editor_controls(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let path_a = path.clone();
            let uuid_a = uuid.clone();
            let profile_a = profile_id.clone();
            let first = crate::services::tasks::spawn_blocking(move || {
                options_profiles::apply_options_profile(
                    &path_a,
                    &uuid_a,
                    &profile_a,
                    false,
                )
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
            let outcome: Result<Option<options_profiles::ApplyOutcome>, String> = match first {
                Ok(outcome) => Ok(Some(outcome)),
                Err(error) if error == "INST_OPTIONS_EXISTS" => {
                    let message = "Esta instancia ya tiene un options.txt. Se guardará un respaldo antes de reemplazarlo. ¿Continuar?".to_string();
                    let confirmed = crate::services::tasks::spawn_blocking(move || {
                        rfd::MessageDialog::new()
                            .set_title("Sobrescribir options.txt")
                            .set_description(message)
                            .set_buttons(rfd::MessageButtons::OkCancel)
                            .show()
                            == rfd::MessageDialogResult::Ok
                    })
                    .await
                    .unwrap_or(false);
                    if confirmed {
                        let path_b = path.clone();
                        let uuid_b = uuid.clone();
                        let profile_b = profile_id.clone();
                        crate::services::tasks::spawn_blocking(move || {
                            options_profiles::apply_options_profile(
                                &path_b,
                                &uuid_b,
                                &profile_b,
                                true,
                            )
                        })
                        .await
                        .unwrap_or_else(|error| Err(error.to_string()))
                        .map(Some)
                    } else {
                        Ok(None)
                    }
                }
                Err(error) => Err(error),
            };
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid || app.instance_editor.options_gen != generation {
                    return;
                }
                app.instance_editor.options_busy = false;
                if let Err(error) = outcome {
                    app.instance_editor.error = Some(error);
                }
                app.sync_instance_editor_controls(cx);
                app.sync_instance_editor_options_select(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn instance_editor_options_start_save(&mut self, cx: &mut Context<Self>) {
        if self.instance_editor.options_busy || self.instance_editor_is_running() {
            return;
        }
        let instance_name = self
            .instances
            .iter()
            .find(|instance| instance.uuid == self.instance_editor.uuid)
            .map(|instance| instance.name.clone())
            .unwrap_or_else(|| "Instancia".to_string());
        let default_name = format!("Opciones de {instance_name}");
        self.instance_editor.options_show_save_form = true;
        self.instance_editor.options_new_name_value = default_name.clone();
        self.instance_editor
            .options_new_name
            .update(cx, |input, cx| input.set_value(default_name, cx));
        cx.notify();
    }

    fn instance_editor_options_cancel_save(&mut self, cx: &mut Context<Self>) {
        if self.instance_editor.options_busy {
            return;
        }
        self.instance_editor.options_show_save_form = false;
        self.instance_editor.options_new_name_value.clear();
        self.instance_editor
            .options_new_name
            .update(cx, |input, cx| input.set_value("", cx));
        cx.notify();
    }

    fn instance_editor_new_profile_change(&mut self, value: String, cx: &mut Context<Self>) {
        self.instance_editor.options_new_name_value = value;
        cx.notify();
    }

    fn instance_editor_options_save_current(&mut self, cx: &mut Context<Self>) {
        if self.instance_editor.options_busy || self.instance_editor_is_running() {
            return;
        }
        let name = self
            .instance_editor
            .options_new_name_value
            .trim()
            .to_string();
        if name.is_empty() {
            return;
        }
        let uuid = self.instance_editor.uuid.clone();
        let Some(path) = self
            .instances
            .iter()
            .find(|instance| instance.uuid == uuid)
            .map(|instance| instance.path.clone())
        else {
            return;
        };
        let generation = self.instance_editor.options_gen;
        self.instance_editor.options_busy = true;
        self.instance_editor.error = None;
        self.sync_instance_editor_controls(cx);
        cx.notify();
        let handle = crate::services::tasks::spawn_blocking(move || {
            options_profiles::create_options_profile_from_instance(&path, &name)
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                if app.instance_editor.uuid != uuid || app.instance_editor.options_gen != generation
                {
                    return;
                }
                app.instance_editor.options_busy = false;
                match result {
                    Ok(Ok(profile)) => {
                        app.instance_editor.profiles.push(profile);
                        app.instance_editor.options_show_save_form = false;
                        app.instance_editor.options_new_name_value.clear();
                        app.instance_editor
                            .options_new_name
                            .update(cx, |input, cx| input.set_value("", cx));
                    }
                    Ok(Err(error)) => app.instance_editor.error = Some(error),
                    Err(error) => app.instance_editor.error = Some(error.to_string()),
                }
                app.sync_instance_editor_controls(cx);
                app.sync_instance_editor_options_select(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn render_instance_drawer_panel(
        &self,
        _cx: &mut Context<Self>,
        entity: &Entity<CubicApp>,
        viewport_width: f32,
        viewport_height: f32,
    ) -> Option<gpui::AnyElement> {
        if self.instance_drawer.dismissed || self.instance_editor.uuid.is_empty() {
            return None;
        }
        let instance = self
            .instances
            .iter()
            .find(|instance| instance.uuid == self.instance_editor.uuid)?;
        let drawer_handlers = DrawerHandlers {
            on_close: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.close_instance_drawer(cx));
                })
            },
            on_drag_start: {
                let entity = entity.clone();
                Rc::new(move |event, window, cx| {
                    let viewport = window.viewport_size();
                    entity.update(cx, |app, cx| {
                        app.instance_drawer.handle_drag_start(
                            f32::from(event.position.x),
                            f32::from(event.position.y),
                            f32::from(viewport.width),
                            f32::from(viewport.height),
                        );
                        cx.notify();
                    });
                })
            },
            on_resize_start: Rc::new(
                |_event: &MouseDownEvent, _window: &mut Window, _cx: &mut App| {},
            ) as Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>,
            on_resize_step: Rc::new(|_amount: f32, _window: &mut Window, _cx: &mut App| {})
                as Rc<dyn Fn(f32, &mut Window, &mut App)>,
        };
        let version_installed = self.instance_editor.version_installed;
        let versions_loading = self.instance_editor.mc_versions_loading
            || self.instance_editor.loader_versions_loading;
        let running = self.instance_editor_is_running();
        let state = crate::views::instance_drawer::InstanceDrawerState {
            tokens: &self.tokens,
            instance_name: &instance.name,
            name_input: &self.instance_editor.name_input,
            selected_icon: self.instance_editor.selected_icon.as_deref(),
            hovered_loader: self.instance_editor.hovered_loader.as_deref(),
            loader: &self.instance_editor.loader,
            mc_version: &self.instance_editor.mc_version,
            loader_version: &self.instance_editor.loader_version,
            mc_select: &self.instance_editor.mc_select,
            loader_select: &self.instance_editor.loader_select,
            versions_loading,
            versions_error: self.instance_editor.versions_error.as_deref(),
            version_installed,
            repairing: self.instance_editor.repairing,
            use_overrides: self.instance_editor.use_overrides,
            java_select: &self.instance_editor.java_select,
            jvm_args: &self.instance_editor.jvm_args,
            min_mem: &self.instance_editor.min_mem,
            max_mem: &self.instance_editor.max_mem,
            saving: self.instance_editor.saving,
            version_valid: self.instance_editor_version_valid(),
            sections: self.instance_editor.sections,
            options_profile_select: &self.instance_editor.options_profile_select,
            options_auto_apply: self.instance_editor.options_auto_apply,
            options_busy: self.instance_editor.options_busy,
            options_running: running,
            options_has_profile: !self.instance_editor.options_profile_id.is_empty(),
            options_show_save_form: self.instance_editor.options_show_save_form,
            options_new_name: &self.instance_editor.options_new_name,
            jar_loading: self.instance_editor.jar_loading,
            jar_working: self.instance_editor.jar_working,
            jar_error: self.instance_editor.jar_error.as_deref(),
            jar_config: self.instance_editor.jar_config.as_ref(),
            instance_running: running,
            error: self.instance_editor.error.as_deref(),
        };
        let handlers = crate::views::instance_drawer::InstanceDrawerHandlers {
            on_close: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.close_instance_drawer(cx));
                })
            },
            on_toggle_section: {
                let entity = entity.clone();
                Rc::new(move |index, _window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_toggle_section(index, cx));
                })
            },
            on_select_icon: {
                let entity = entity.clone();
                Rc::new(move |icon, _window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_select_icon(icon, cx));
                })
            },
            on_upload_icon: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_upload_icon(cx));
                })
            },
            on_select_loader: {
                let entity = entity.clone();
                Rc::new(move |loader, _window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_select_loader(loader, cx));
                })
            },
            on_hover_loader: {
                let entity = entity.clone();
                Rc::new(move |loader, hovered, _window, cx| {
                    entity.update(cx, |app, cx| {
                        app.instance_editor_set_hovered_loader(loader, hovered, cx)
                    });
                })
            },
            on_repair: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_repair(cx));
                })
            },
            on_toggle_overrides: {
                let entity = entity.clone();
                Rc::new(move |value, _window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_set_overrides(value, cx));
                })
            },
            on_java_change: {
                let entity = entity.clone();
                Rc::new(move |value, _window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_java_change(value, cx));
                })
            },
            on_min_mem_step: {
                let entity = entity.clone();
                Rc::new(move |delta, _window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_step_min_mem(delta, cx));
                })
            },
            on_max_mem_step: {
                let entity = entity.clone();
                Rc::new(move |delta, _window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_step_max_mem(delta, cx));
                })
            },
            on_options_auto_apply: {
                let entity = entity.clone();
                Rc::new(move |value, _window, cx| {
                    entity.update(cx, |app, cx| {
                        app.instance_editor_set_options_auto_apply(value, cx)
                    });
                })
            },
            on_options_apply_now: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_options_apply_now(cx));
                })
            },
            on_options_start_save: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_options_start_save(cx));
                })
            },
            on_options_cancel_save: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_options_cancel_save(cx));
                })
            },
            on_options_save_current: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_options_save_current(cx));
                })
            },
            on_jar_retry: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_load_jar(cx));
                })
            },
            on_jar_add: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_jar_add(cx));
                })
            },
            on_jar_replace: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_jar_replace(cx));
                })
            },
            on_jar_restore: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_jar_restore(cx));
                })
            },
            on_jar_toggle: {
                let entity = entity.clone();
                Rc::new(move |file, enabled, _window, cx| {
                    entity.update(cx, |app, cx| {
                        app.instance_editor_jar_toggle(file, enabled, cx)
                    });
                })
            },
            on_jar_move: {
                let entity = entity.clone();
                Rc::new(move |file, offset, _window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_jar_move(file, offset, cx));
                })
            },
            on_jar_remove: {
                let entity = entity.clone();
                Rc::new(move |file, _window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_jar_remove(file, cx));
                })
            },
            on_save: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |app, cx| app.instance_editor_save(cx));
                })
            },
        };
        let content = crate::views::instance_drawer::render(&self.tokens, &state, &handlers);
        render_drawer(
            &self.tokens,
            &self.instance_drawer,
            &drawer_handlers,
            viewport_width,
            viewport_height,
            content,
        )
    }

    fn on_launch_event(&mut self, event: LaunchEvent, cx: &mut Context<Self>) {
        match event {
            LaunchEvent::Started => {
                self.launch_state = LaunchStatus::Started;
                if self.session_uuid.is_some() && self.session_started.is_none() {
                    self.session_started = Some(Instant::now());
                    self.start_playtime_ticker(cx);
                }
            }
            LaunchEvent::Exited => {
                self.finish_playtime_session(cx);
                self.launch_state = LaunchStatus::Idle;
                self.kill_tx = None;
                self.last_log = None;
            }
            LaunchEvent::Failed(message) => {
                eprintln!("[launch error] {message}");
                self.finish_playtime_session(cx);
                self.launch_state = LaunchStatus::Error(message);
                self.kill_tx = None;
                self.last_log = None;
            }
            LaunchEvent::Log { line } => {
                self.last_log = Some(line);
            }
        }
        self.sync_servers_runtime(cx);
        cx.notify();
    }
}

impl Render for CubicApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let on_home = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.select(View::Home, cx);
        });

        let on_create: sidebar::ClickHandler = {
            let entity = entity.clone();
            Rc::new(move |_event: &MouseDownEvent, _window, cx| {
                entity.update(cx, |app, cx| app.open_create_modal(cx));
            })
        };
        let on_settings: sidebar::ClickHandler = {
            let entity = entity.clone();
            Rc::new(move |_event: &MouseDownEvent, window, cx| {
                entity.update(cx, |app, cx| app.open_settings(window, cx));
            })
        };

        let on_select: Rc<dyn Fn(String, &mut Window, &mut App)> = {
            let entity = entity.clone();
            Rc::new(move |uuid, _window, cx| {
                entity.update(cx, |app, cx| app.select_instance(uuid, cx));
            })
        };
        let on_hover: Rc<dyn Fn(Option<String>, bool, &mut Window, &mut App)> = {
            let entity = entity.clone();
            Rc::new(move |uuid, hovering, _window, cx| {
                entity.update(cx, |app, cx| {
                    if hovering {
                        if app.hovered_instance != uuid {
                            app.hovered_instance = uuid;
                            cx.notify();
                        }
                    } else if app.hovered_instance == uuid {
                        app.hovered_instance = None;
                        cx.notify();
                    }
                });
            })
        };
        let on_toggle_tools: Rc<dyn Fn(&mut Window, &mut App)> = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |app, cx| {
                    app.sidebar.tools_open = !app.sidebar.tools_open;
                    app.persist_sidebar();
                    cx.notify();
                });
            })
        };
        let on_toggle_downloads: Rc<dyn Fn(&mut Window, &mut App)> = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |app, cx| {
                    app.sidebar.downloads_open = !app.sidebar.downloads_open;
                    app.persist_sidebar();
                    cx.notify();
                });
            })
        };
        let on_toggle_compact: Rc<dyn Fn(&mut Window, &mut App)> = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |app, cx| {
                    app.sidebar.toggle_compact();
                    app.persist_sidebar();
                    cx.notify();
                });
            })
        };
        let on_resize_start: Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)> = {
            let entity = entity.clone();
            Rc::new(move |event, _window, cx| {
                entity.update(cx, |app, cx| {
                    app.sidebar.dragging = true;
                    app.sidebar.drag_start_x = event.position.x;
                    app.sidebar.drag_start_width = app.sidebar.width;
                    cx.notify();
                });
            })
        };

        let toggle_compact = on_toggle_compact.clone();
        let resize_start = on_resize_start.clone();
        let on_delete_instance: Rc<dyn Fn(String, &mut Window, &mut App)> = {
            let entity = entity.clone();
            Rc::new(move |uuid, _window, cx| {
                entity.update(cx, |app, cx| app.open_delete_modal(uuid, cx));
            })
        };
        let on_edit_instance: Rc<dyn Fn(String, &mut Window, &mut App)> = {
            let entity = entity.clone();
            Rc::new(move |uuid, window, cx| {
                entity.update(cx, |app, cx| app.open_instance_editor(uuid, window, cx));
            })
        };
        let on_pin_instance: Rc<dyn Fn(String, bool, &mut Window, &mut App)> = {
            let entity = entity.clone();
            Rc::new(move |uuid, pinned, _window, cx| {
                entity.update(cx, |app, cx| app.toggle_instance_pin(uuid, pinned, cx));
            })
        };
        let on_context: sidebar::ContextHandler = {
            let entity = entity.clone();
            Rc::new(move |uuid, x, y, _window, cx| {
                entity.update(cx, |app, cx| app.open_context_menu(uuid, x, y, cx));
            })
        };
        let on_profile: sidebar::ToggleHandler = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |app, cx| app.open_profile(cx));
            })
        };
        let handlers = SidebarHandlers {
            on_select,
            on_hover,
            on_create,
            on_settings,
            on_delete: on_delete_instance,
            on_edit: on_edit_instance,
            on_pin: on_pin_instance,
            on_profile,
            on_toggle_tools,
            on_toggle_downloads,
            on_toggle_compact,
            on_resize_start,
            on_context,
        };

        let downloads = crate::services::downloads::snapshot();
        let sidebar_element = sidebar::render(
            &self.tokens,
            &self.sidebar,
            self.view,
            &self.instances,
            self.selected_instance.as_deref(),
            self.hovered_instance.as_deref(),
            &self.user,
            self.user_avatar.as_ref(),
            &downloads,
            &handlers,
        );

        let on_nav_hover: crate::views::instance_view::BoolHandler = {
            let entity = entity.clone();
            Rc::new(move |hovered, _window, cx| {
                entity.update(cx, |app, cx| {
                    if app.instance_nav_hovered != hovered {
                        app.instance_nav_hovered = hovered;
                        cx.notify();
                    }
                });
            })
        };
        let on_status_hover: crate::views::instance_view::BoolHandler = {
            let entity = entity.clone();
            Rc::new(move |hovered, _window, cx| {
                entity.update(cx, |app, cx| {
                    if app.instance_status_hovered != hovered {
                        app.instance_status_hovered = hovered;
                        cx.notify();
                    }
                });
            })
        };
        let on_action_hover: crate::views::instance_view::ActionHoverHandler = {
            let entity = entity.clone();
            Rc::new(move |index, hovered, _window, cx| {
                entity.update(cx, |app, cx| {
                    let next = if hovered { Some(index) } else { None };
                    if app.instance_action_hovered != next {
                        app.instance_action_hovered = next;
                        cx.notify();
                    }
                });
            })
        };
        let on_play_hover: crate::views::instance_view::BoolHandler = {
            let entity = entity.clone();
            Rc::new(move |hovered, _window, cx| {
                entity.update(cx, |app, cx| {
                    if app.instance_play_hovered != hovered {
                        app.instance_play_hovered = hovered;
                        cx.notify();
                    }
                });
            })
        };
        let on_play_pressed: crate::views::instance_view::BoolHandler = {
            let entity = entity.clone();
            Rc::new(move |pressed, _window, cx| {
                entity.update(cx, |app, cx| {
                    if app.instance_play_pressed != pressed {
                        app.instance_play_pressed = pressed;
                        cx.notify();
                    }
                });
            })
        };
        let on_play: crate::views::instance_view::ClickHandler = {
            let entity = entity.clone();
            Rc::new(move |_event, _window, cx| {
                entity.update(cx, |app, cx| app.play_or_kill(cx));
            })
        };
        let on_section: Rc<dyn Fn(String, &mut Window, &mut App)> = {
            let entity = entity.clone();
            Rc::new(move |section, _window, cx| {
                entity.update(cx, |app, cx| app.select_instance_section(section, cx));
            })
        };
        let on_open_dir: Rc<dyn Fn(Option<&'static str>, &mut Window, &mut App)> = {
            let path = self
                .selected_instance
                .as_deref()
                .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
                .map(|inst| inst.path.clone());
            Rc::new(move |sub_dir, _window, _cx| {
                if let Some(path) = path.clone() {
                    crate::services::tasks::spawn_blocking(move || {
                        crate::services::instances::open_instance_dir(&path, sub_dir);
                    });
                }
            })
        };
        let download_state = self
            .selected_instance
            .as_deref()
            .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
            .and_then(|instance| {
                let modpack_key = format!("modpack-{}", instance.uuid);
                let active = |key: &str| {
                    downloads
                        .iter()
                        .find(|item| item.key == key && !item.done && item.error.is_none())
                        .map(|item| item.progress)
                };
                active(&modpack_key)
                    .map(|progress| {
                        (
                            Some(crate::views::instance_view::DownloadKind::Modpack),
                            progress,
                        )
                    })
                    .or_else(|| {
                        active(&instance.version).map(|progress| {
                            (
                                Some(crate::views::instance_view::DownloadKind::Minecraft),
                                progress,
                            )
                        })
                    })
            });
        let (download_kind, download_progress) = download_state.unwrap_or((None, 0.0));
        let view_state = crate::views::instance_view::InstanceViewState {
            nav_hovered: self.instance_nav_hovered,
            status_hovered: self.instance_status_hovered,
            action_hovered: self.instance_action_hovered,
            play_hovered: self.instance_play_hovered,
            play_pressed: self.instance_play_pressed,
            download_kind,
            download_progress,
            launch: self.launch_state.clone(),
            last_log: self.last_log.clone(),
            active_section: self.instance_section.clone(),
            section_entries: self.section_entries.clone(),
            section_loading: self.section_loading,
            section_error: self.section_error.clone(),
            servers_view: if self.instance_section == "servers" {
                Some(self.servers_view.clone())
            } else {
                None
            },
            worlds_view: if self.instance_section == "worlds" {
                Some(self.worlds_view.clone())
            } else {
                None
            },
        };
        let view_handlers = crate::views::instance_view::InstanceViewHandlers {
            on_nav_hover,
            on_status_hover,
            on_action_hover,
            on_play_hover,
            on_play_pressed,
            on_play,
            on_open_dir,
            on_section,
        };
        let modpack_bar = if self.selected_instance.is_some()
            && (self.modpack_pack.is_some() || self.modpack_loading || self.modpack_error.is_some())
        {
            let pack_state = crate::views::modpack_panel::ModpackBarState {
                pack: self.modpack_pack.as_ref(),
                loading: self.modpack_loading,
                changing: self.modpack_changing,
                busy: self.modpack_busy(),
                error: self.modpack_error.as_deref(),
            };
            let pack_handlers = crate::views::modpack_panel::ModpackBarHandlers {
                on_toggle_lock: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.toggle_modpack_lock(cx));
                    })
                },
                on_open_update: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.open_modpack_update(cx));
                    })
                },
                on_retry: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.load_modpack(cx));
                    })
                },
                on_restore_inventory: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.restore_modpack_inventory(cx));
                    })
                },
            };
            Some(crate::views::modpack_panel::render_bar(
                &self.tokens,
                &pack_state,
                &pack_handlers,
            ))
        } else {
            None
        };
        let available_width = f32::from(window.viewport_size().width) - self.sidebar.width;
        let mut market_panel = if self.selected_instance.is_some()
            && matches!(
                self.instance_section.as_str(),
                "market" | "resources" | "shaderpacks"
            ) {
            Some(self.render_market_panel(cx, &entity, available_width.max(0.0)))
        } else {
            None
        };
        let instance_view = self.selected_instance.as_deref().and_then(|uuid| {
            self.instances
                .iter()
                .find(|instance| instance.uuid == uuid)
                .map(|instance| {
                    crate::views::instance_view::render(
                        &self.tokens,
                        instance,
                        &view_state,
                        &view_handlers,
                        available_width.max(0.0),
                        window,
                        modpack_bar,
                        market_panel.take(),
                    )
                })
        });

        let viewport = window.viewport_size();
        let viewport_width = f32::from(viewport.width);
        let viewport_height = f32::from(viewport.height);

        let drawer_entity = entity.clone();
        let drawer_handlers = DrawerHandlers {
            on_close: Rc::new(move |_window, cx| {
                drawer_entity.update(cx, |app, cx| app.close_drawer(cx));
            }),
            on_drag_start: {
                let entity = entity.clone();
                Rc::new(move |event, window, cx| {
                    let viewport = window.viewport_size();
                    entity.update(cx, |app, cx| {
                        app.drawer.handle_drag_start(
                            f32::from(event.position.x),
                            f32::from(event.position.y),
                            f32::from(viewport.width),
                            f32::from(viewport.height),
                        );
                        cx.notify();
                    });
                })
            },
            on_resize_start: {
                let entity = entity.clone();
                Rc::new(move |event, _window, cx| {
                    entity.update(cx, |app, cx| {
                        app.drawer.handle_resize_start(f32::from(event.position.x));
                        cx.notify();
                    });
                })
            },
            on_resize_step: {
                let entity = entity.clone();
                Rc::new(move |amount, window, cx| {
                    let width = f32::from(window.viewport_size().width);
                    entity.update(cx, |app, cx| {
                        app.drawer.resize_step(amount, width);
                        cx.notify();
                    });
                })
            },
        };

        let drawer_element = if self.drawer.dismissed {
            None
        } else {
            let settings_element = self
                .settings_view
                .clone()
                .cached(gpui::StyleRefinement::default().size_full())
                .into_any_element();
            render_drawer(
                &self.tokens,
                &self.drawer,
                &drawer_handlers,
                viewport_width,
                viewport_height,
                settings_element,
            )
        };

        let instance_drawer_element =
            self.render_instance_drawer_panel(cx, &entity, viewport_width, viewport_height);

        let create_modal = if self.create_modal_open {
            let local_name_valid = !self.local_pack_name_value.trim().is_empty()
                && self
                    .validate_create_name_value(self.local_pack_name_value.trim())
                    .is_none();
            let instance_name_valid = !self.instance_import_name_value.trim().is_empty()
                && self
                    .validate_create_name_value(self.instance_import_name_value.trim())
                    .is_none();
            let can_create = !self.create_name_value.trim().is_empty()
                && self.create_mc.is_some()
                && (self.create_loader == "vanilla" || self.create_loader_version.is_some());
            let migration_can_import = self
                .migration_rows
                .iter()
                .any(|row| row.selected && row.error.is_none());
            let state = crate::views::create_instance::CreateInstanceState {
                name: &self.create_name,
                name_error: self.create_name_error.as_deref(),
                can_create,
                loader: &self.create_loader,
                version_loading: self.create_loader_versions_loading
                    || self.create_versions_loading,
                icon: self.create_icon.as_deref(),
                custom_icon: self.create_custom_icon.as_deref(),
                icon_picker_open: self.create_icon_picker_open,
                mc_select: &self.create_mc_select,
                loader_select: &self.create_loader_select,
                busy: self.create_modal_busy(),
                error: self.create_error.as_deref(),
                mode: &self.create_mode,
                tab: &self.create_tab,
                modrinth_query: &self.modrinth_query,
                modrinth_version_select: &self.modrinth_version_select,
                modpack_custom_name: &self.modpack_custom_name,
                pack_needs_custom_name: self.pack_needs_custom_name,
                pack_custom_name_valid: !self.modpack_custom_name_value.trim().is_empty(),
                pack_custom_name_error: self.pack_custom_name_error.as_deref(),
                modrinth_readme: self.modrinth_readme.as_deref(),
                modrinth_readme_loading: self.modrinth_readme_loading,
                modrinth_readme_images: &self.modrinth_readme_images,
                modrinth_results: &self.modrinth_results,
                modrinth_selected_project: self.modrinth_selected_project.as_deref(),
                modrinth_versions: &self.modrinth_versions,
                modrinth_selected_version: self.modrinth_selected_version.as_deref(),
                modrinth_loading: self.modrinth_loading,
                modrinth_versions_loading: self.modrinth_versions_loading,
                modrinth_busy: self.modrinth_busy,
                modrinth_error: self.modrinth_error.as_deref(),
                curseforge_query: &self.curseforge_query,
                curseforge_version_select: &self.curseforge_version_select,
                curseforge_results: &self.curseforge_results,
                curseforge_selected_project: self.curseforge_selected_project.as_deref(),
                curseforge_versions: &self.curseforge_versions,
                curseforge_selected_version: self.curseforge_selected_version.as_deref(),
                curseforge_loading: self.curseforge_loading,
                curseforge_versions_loading: self.curseforge_versions_loading,
                curseforge_busy: self.curseforge_busy,
                curseforge_error: self.curseforge_error.as_deref(),
                curseforge_description: self.curseforge_description.as_deref(),
                curseforge_description_loading: self.curseforge_description_loading,
                curseforge_description_images: &self.curseforge_description_images,
                local_pack_name: &self.local_pack_name,
                local_pack_name_valid: local_name_valid,
                local_pack_path: self.local_pack_path.as_deref(),
                local_pack_info: self.local_pack_info.as_ref(),
                local_pack_parsing: self.local_pack_parsing,
                instance_import: self.instance_import.as_ref(),
                instance_name: &self.instance_import_name,
                instance_name_valid,
                instance_import_loading: self.instance_import_loading,
                migration_provider: &self.migration_provider,
                migration_rows: &self.migration_rows,
                migration_issues: &self.migration_issues,
                migration_scanned: self.migration_scanned,
                migration_scanning: self.migration_scanning,
                migration_importing: self.migration_importing,
                migration_cancelling: self.migration_cancelling,
                migration_location: self.migration_location.as_deref(),
                migration_progress: self.migration_progress.as_ref(),
                migration_results: &self.migration_results,
                migration_can_import,
            };
            let handlers = crate::views::create_instance::CreateInstanceHandlers {
                on_close: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.close_create_modal(cx));
                    })
                },
                on_select_mode: {
                    let entity = entity.clone();
                    Rc::new(move |mode, _window, cx| {
                        entity.update(cx, |app, cx| app.select_create_mode(mode, cx));
                    })
                },
                on_tab: {
                    let entity = entity.clone();
                    Rc::new(move |tab, _window, cx| {
                        entity.update(cx, |app, cx| app.select_create_tab(tab, cx));
                    })
                },
                on_select_loader: {
                    let entity = entity.clone();
                    Rc::new(move |loader, _window, cx| {
                        entity.update(cx, |app, cx| app.select_create_loader(loader, cx));
                    })
                },
                on_select_icon: {
                    let entity = entity.clone();
                    Rc::new(move |icon, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.create_icon = icon.clone();
                            if icon.is_none() {
                                app.create_custom_icon = None;
                            } else {
                                app.create_custom_icon = None;
                            }
                            cx.notify();
                        });
                    })
                },
                on_toggle_icon_picker: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.toggle_create_icon_picker(cx));
                    })
                },
                on_upload_icon: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        let handle = crate::services::tasks::spawn_blocking(move || {
                            rfd::FileDialog::new()
                                .add_filter("Imagen", &["png", "jpg", "jpeg", "webp", "gif"])
                                .pick_file()
                                .map(|path| path.to_string_lossy().to_string())
                        });
                        let entity = entity.clone();
                        cx.spawn(async move |cx| {
                            if let Ok(Some(path)) = handle.await {
                                entity.update(cx, |app, cx| {
                                    app.create_icon = Some(path.clone());
                                    app.create_custom_icon = Some(path);
                                    cx.notify();
                                });
                            }
                        })
                        .detach();
                    })
                },
                on_create: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.submit_create_instance(cx));
                    })
                },
                on_import_mrpack: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.choose_local_modpack(cx));
                    })
                },
                on_mrpack_confirm: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.confirm_local_modpack(cx));
                    })
                },
                on_import_instance: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.choose_instance_zip(cx));
                    })
                },
                on_instance_confirm: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.confirm_instance_import(cx));
                    })
                },
                on_instance_cancel: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.cancel_instance_import(cx));
                    })
                },
                on_modrinth_search: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.search_modrinth_modpacks(cx));
                    })
                },
                on_modrinth_select_project: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.select_modrinth_project(id, cx));
                    })
                },
                on_modrinth_select_version: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.modrinth_selected_version = Some(id);
                            cx.notify();
                        });
                    })
                },
                on_modrinth_install: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.install_modrinth_modpack(cx));
                    })
                },
                on_modrinth_confirm_custom_name: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.confirm_modrinth_install_modpack(cx));
                    })
                },
                on_modrinth_cancel_custom_name: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.cancel_pack_custom_name(cx));
                    })
                },
                on_modrinth_back: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.select_modrinth_back(cx));
                    })
                },
                on_curseforge_search: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.search_curseforge_modpacks(cx));
                    })
                },
                on_curseforge_select_project: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.select_curseforge_project(id, cx));
                    })
                },
                on_curseforge_select_version: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.select_curseforge_version(id, cx));
                    })
                },
                on_curseforge_install: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.install_curseforge_modpack(cx));
                    })
                },
                on_curseforge_confirm_custom_name: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.confirm_curseforge_install_modpack(cx));
                    })
                },
                on_curseforge_cancel_custom_name: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.cancel_pack_custom_name(cx));
                    })
                },
                on_curseforge_back: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.select_curseforge_back(cx));
                    })
                },
                on_migrate_provider: {
                    let entity = entity.clone();
                    Rc::new(move |provider, _window, cx| {
                        entity.update(cx, |app, cx| app.select_migration_provider(provider, cx));
                    })
                },
                on_migrate_detect: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.scan_migration_provider(cx));
                    })
                },
                on_migrate_browse: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.browse_migration_provider(cx));
                    })
                },
                on_migrate_toggle: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.toggle_migration_row(id, cx));
                    })
                },
                on_migrate_toggle_all: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.toggle_all_migration_rows(cx));
                    })
                },
                on_migrate_import: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.import_migration_rows(cx));
                    })
                },
                on_migrate_cancel: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| {
                            app.migration_cancelling = false;
                            app.migration_importing = false;
                            app.migration_progress = None;
                            cx.notify();
                        });
                    })
                },
                on_migrate_done: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.finish_migration(cx));
                    })
                },
            };
            Some(crate::views::create_instance::render(
                &self.tokens,
                &state,
                &handlers,
                window.viewport_size(),
            ))
        } else {
            None
        };

        let delete_modal = self.delete_target.as_ref().map(|(_, name, _)| {
            let handlers = crate::views::delete_instance::DeleteInstanceHandlers {
                on_cancel: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.close_delete_modal(cx));
                    })
                },
                on_confirm: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.confirm_delete_instance(cx));
                    })
                },
            };
            crate::views::delete_instance::render(
                &self.tokens,
                name,
                self.delete_busy,
                self.delete_error.as_deref(),
                &handlers,
            )
        });

        let modpack_update_modal = if self.modpack_update_open {
            let has_remote = self.modpack_pack.as_ref().is_some_and(|pack| {
                pack.source != "local"
                    && pack
                        .project_id
                        .as_deref()
                        .is_some_and(|project| !project.is_empty())
            });
            let state = crate::views::modpack_update::ModpackUpdateState {
                open: true,
                pack: self.modpack_pack.as_ref(),
                source_remote: self.modpack_source_remote,
                has_remote,
                versions: &self.modpack_versions,
                selected_version: self.modpack_version_id.as_deref(),
                loading_versions: self.modpack_loading_versions,
                local_path: self.modpack_local_path.as_deref(),
                working: self.modpack_working,
                busy: self.modpack_busy(),
                error: self
                    .modpack_update_error
                    .as_deref()
                    .or(self.modpack_error.as_deref()),
                preview: self.modpack_preview.as_ref(),
                resolutions: &self.modpack_resolutions,
                applied: self.modpack_applied,
            };
            let handlers = crate::views::modpack_update::ModpackUpdateHandlers {
                on_close: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.close_modpack_update(cx));
                    })
                },
                on_source: {
                    let entity = entity.clone();
                    Rc::new(move |remote, _window, cx| {
                        entity.update(cx, |app, cx| app.set_modpack_source(remote, cx));
                    })
                },
                on_select_version: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.select_modpack_version(id, cx));
                    })
                },
                on_choose_file: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.choose_modpack_update_file(cx));
                    })
                },
                on_prepare: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.prepare_modpack_update(cx));
                    })
                },
                on_resolve: {
                    let entity = entity.clone();
                    Rc::new(move |path, resolution, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.resolve_modpack_conflict(path, resolution, cx);
                        });
                    })
                },
                on_apply: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.apply_modpack_update(cx));
                    })
                },
                on_clear_preview: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.clear_modpack_preview(cx));
                    })
                },
            };
            Some(crate::views::modpack_update::render(
                &self.tokens,
                &state,
                &handlers,
            ))
        } else {
            None
        };

        let market_deps_modal =
            if self.selected_instance.is_some() && self.market.dependency_prompt.is_some() {
                let handlers = crate::views::market::deps::DependencyModalHandlers {
                    on_confirm: {
                        let entity = entity.clone();
                        Rc::new(move |_window, cx| {
                            entity.update(cx, |app, cx| app.market_confirm_dependencies(cx));
                        })
                    },
                    on_cancel: {
                        let entity = entity.clone();
                        Rc::new(move |_window, cx| {
                            entity.update(cx, |app, cx| app.market_cancel_dependencies(cx));
                        })
                    },
                    on_toggle_optional: {
                        let entity = entity.clone();
                        Rc::new(move |key, _window, cx| {
                            entity.update(cx, |app, cx| app.market_toggle_optional(key, cx));
                        })
                    },
                    on_enable_dependency: {
                        let entity = entity.clone();
                        Rc::new(move |filename, _window, cx| {
                            entity.update(cx, |app, cx| app.market_enable_dependency(filename, cx));
                        })
                    },
                };
                crate::views::market::deps::render_dependencies_modal(
                    &self.tokens,
                    self.market.dependency_prompt.as_ref(),
                    &self.market.selected_optional_keys,
                    &self.market.icons,
                    &handlers,
                )
            } else {
                None
            };

        let context_menu = self.context_menu.as_ref().map(|target| {
            let target = target.clone();
            let uuid = target.uuid.clone();
            let handlers = sidebar::context_menu::ContextMenuHandlers {
                on_pin: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |pinned, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.toggle_instance_pin(uuid.clone(), pinned, cx);
                        });
                    })
                },
                on_edit: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |window, cx| {
                        entity.update(cx, |app, cx| {
                            app.open_instance_editor(uuid.clone(), window, cx)
                        });
                    })
                },
                on_open_folder: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, _cx| {
                            app.open_instance_folder_by_uuid(uuid.clone())
                        });
                    })
                },
                on_export: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.export_instance_by_uuid(uuid.clone(), cx));
                    })
                },
                on_delete: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.open_delete_modal(uuid.clone(), cx));
                    })
                },
                on_close: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.close_context_menu(cx));
                    })
                },
            };
            sidebar::context_menu::render(&self.tokens, &target, window.viewport_size(), &handlers)
        });

        div()
            .id("app-root")
            .relative()
            .size_full()
            .bg(self.tokens.bg_main)
            .text_color(self.tokens.text_primary)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.instance_drawer.dragging {
                    let height = f32::from(window.viewport_size().height);
                    this.instance_drawer.handle_drag_move(
                        f32::from(event.position.x),
                        f32::from(event.position.y),
                        height,
                    );
                    cx.notify();
                    return;
                }
                if this.drawer.dragging {
                    let height = f32::from(window.viewport_size().height);
                    this.drawer.handle_drag_move(
                        f32::from(event.position.x),
                        f32::from(event.position.y),
                        height,
                    );
                    cx.notify();
                    return;
                }
                if this.drawer.resizing {
                    let width = f32::from(window.viewport_size().width);
                    this.drawer
                        .handle_resize_move(f32::from(event.position.x), width);
                    cx.notify();
                    return;
                }
                if !this.sidebar.dragging {
                    return;
                }
                let delta = f32::from(event.position.x - this.sidebar.drag_start_x);
                let width = clamp_sidebar_width(this.sidebar.drag_start_width + delta);
                let next = if width <= SIDEBAR_COMPACT_WIDTH {
                    SIDEBAR_MIN_WIDTH
                } else {
                    width
                };
                if (this.sidebar.width - next).abs() > f32::EPSILON {
                    this.sidebar.width = next;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    if this.instance_play_pressed {
                        this.instance_play_pressed = false;
                        cx.notify();
                    }
                    if this.drawer.resizing {
                        this.drawer.handle_resize_end();
                        cx.notify();
                        return;
                    }
                    if this.drawer.dragging {
                        let height = f32::from(window.viewport_size().height);
                        let should_close = this.drawer.handle_drag_end(
                            f32::from(event.position.x),
                            f32::from(event.position.y),
                            height,
                        );
                        if should_close {
                            this.drawer.close_drawer();
                        }
                        this.animate_drawer(cx);
                        cx.notify();
                        return;
                    }
                    if this.instance_drawer.dragging {
                        let height = f32::from(window.viewport_size().height);
                        let should_close = this.instance_drawer.handle_drag_end(
                            f32::from(event.position.x),
                            f32::from(event.position.y),
                            height,
                        );
                        if should_close {
                            this.instance_drawer.close_drawer();
                        }
                        this.animate_instance_drawer(cx);
                        cx.notify();
                        return;
                    }
                    if !this.sidebar.dragging {
                        return;
                    }
                    this.sidebar.dragging = false;
                    this.sidebar.width_from = this.sidebar.width;
                    if this.sidebar.width > SIDEBAR_MIN_WIDTH + 0.5 {
                        this.sidebar.last_expanded_width = clamp_expanded_width(this.sidebar.width);
                    }
                    this.persist_sidebar();
                    cx.notify();
                }),
            )
            .child(main_layout::render(
                &self.tokens,
                self.background_image.as_ref(),
                self.view,
                sidebar_element,
                instance_view,
                self.profile_view.as_ref().map(|view| {
                    view.clone()
                        .cached(gpui::StyleRefinement::default().size_full())
                        .into_any_element()
                }),
                on_home,
            ))
            .child(sidebar::render_resize_handle(
                &self.tokens,
                &self.sidebar,
                resize_start,
            ))
            .child(sidebar::render_toggle(
                &self.tokens,
                &self.sidebar,
                toggle_compact,
            ))
            .when_some(drawer_element, |this, drawer| this.child(drawer))
            .when_some(instance_drawer_element, |this, drawer| this.child(drawer))
            .when_some(create_modal, |this, modal| this.child(modal))
            .when_some(delete_modal, |this, modal| this.child(modal))
            .when_some(modpack_update_modal, |this, modal| this.child(modal))
            .when_some(context_menu, |this, menu| this.child(menu))
            .when_some(market_deps_modal, |this, modal| this.child(modal))
    }
}

pub fn run(static_dir: PathBuf, load_fonts: fn(&App) -> bool) {
    let theme_json =
        std::fs::read_to_string(static_dir.join("themes/dark/dark.json")).unwrap_or_default();
    let tokens = Tokens::from_theme_json(&theme_json);
    let background_image = tokens.bg_image.as_ref().and_then(|image| {
        let path = static_dir.join(image.trim_start_matches('/'));
        let brightness = if tokens.bg_image_filter_disabled {
            1.0
        } else {
            tokens.bg_image_brightness
        };
        crate::assets::load_background(&path, tokens.bg_image_blur, brightness)
    });

    application()
        .with_assets(Assets::new(static_dir))
        .run(move |cx: &mut App| {
            crate::components::input::register_key_bindings(cx);
            crate::components::textarea::register_key_bindings(cx);
            if !load_fonts(cx) {
                tracing::warn!("Continuando sin las fuentes empaquetadas");
            }

            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let bounds = Bounds::centered(None, size(px(1180.0), px(760.0)), cx);
            let tokens = tokens.clone();
            let background_image = background_image.clone();
            let LauncherState {
                instances,
                user,
                sidebar,
                ..
            } = load_launcher_state();
            let sidebar = SidebarState::from_prefs(&sidebar);
            let version = std::fs::read_to_string(
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../package.json"),
            )
            .ok()
            .and_then(|content| serde_json::from_str::<serde_json::Value>(&content).ok())
            .and_then(|value| {
                value
                    .get("version")
                    .and_then(|v| v.as_str())
                    .map(String::from)
            })
            .unwrap_or_else(|| "0.0.0".to_string());
            let saved_settings = load_saved_settings();
            let settings_doc = load_settings_document();
            let open_window = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("CubicLauncher".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    let settings_view = cx.new(|cx| {
                        SettingsView::new(
                            cx,
                            tokens.clone(),
                            version.clone(),
                            &settings_doc,
                            saved_settings,
                        )
                    });
                    let name_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let create_name = {
                        let callback = name_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens.clone(),
                                "create-instance-name",
                                "Mi instancia",
                                "",
                            )
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let modrinth_query_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let modrinth_query = {
                        let callback = modrinth_query_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens.clone(),
                                "modrinth-query",
                                "Buscar modpacks en Modrinth",
                                "",
                            )
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let curseforge_query_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let curseforge_query = {
                        let callback = curseforge_query_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens.clone(),
                                "curseforge-query",
                                "Buscar modpacks en CurseForge",
                                "",
                            )
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let modpack_name_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let modpack_custom_name = {
                        let callback = modpack_name_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens.clone(),
                                "create-modpack-custom-name",
                                "Mi instancia",
                                "",
                            )
                            .dense()
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let modrinth_version_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let modrinth_version_select = {
                        let callback = modrinth_version_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens.clone(),
                                "modrinth-version-select",
                                "",
                                Vec::new(),
                            )
                            .placeholder("Seleccionar versión")
                            .dense(true)
                            .menu_width(px(604.0))
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let curseforge_version_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let curseforge_version_select = {
                        let callback = curseforge_version_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens.clone(),
                                "curseforge-version-select",
                                "",
                                Vec::new(),
                            )
                            .placeholder("Seleccionar versión")
                            .dense(true)
                            .menu_width(px(604.0))
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let local_name_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let local_pack_name = {
                        let callback = local_name_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens.clone(),
                                "create-local-pack-name",
                                "Nombre de la instancia",
                                "",
                            )
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let instance_name_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let instance_import_name = {
                        let callback = instance_name_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens.clone(),
                                "create-instance-import-name",
                                "Nombre de la instancia",
                                "",
                            )
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let market_query_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let market_query = {
                        let callback = market_query_change.clone();
                        cx.new(|cx| {
                            TextInput::new(cx, tokens.clone(), "market-query", "Buscar...", "")
                                .bare()
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let market_sort_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let market_sort_select = {
                        let callback = market_sort_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens.clone(), "market-sort-select", "", Vec::new())
                                .compact(true)
                                .placeholder("Ordenar por")
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let market_category_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let market_category_select = {
                        let callback = market_category_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens.clone(),
                                "market-category-select",
                                "",
                                Vec::new(),
                            )
                            .compact(true)
                            .placeholder("Categoría")
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let market_local_source_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let market_local_source_select = {
                        let callback = market_local_source_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens.clone(),
                                "market-local-source-select",
                                "",
                                Vec::new(),
                            )
                            .compact(true)
                            .placeholder("Fuente")
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let market_version_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let market_version_select = {
                        let callback = market_version_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens.clone(), "market-version-select", "", Vec::new())
                                .placeholder("Seleccionar versión")
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let instance_editor_name = cx.new(|cx| {
                        TextInput::new(
                            cx,
                            tokens.clone(),
                            "instance-editor-name",
                            "Mi instancia",
                            "",
                        )
                    });
                    let instance_editor_mc_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let instance_editor_mc_select = {
                        let callback = instance_editor_mc_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens.clone(),
                                "instance-editor-mc-version",
                                "",
                                Vec::new(),
                            )
                            .placeholder("Seleccionar versión de Minecraft")
                            .loading_placeholder("Cargando...")
                            .dense(true)
                            .joined_left()
                            .disabled(true)
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let instance_editor_loader_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let instance_editor_loader_select = {
                        let callback = instance_editor_loader_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens.clone(),
                                "instance-editor-loader-version",
                                "",
                                Vec::new(),
                            )
                            .placeholder("Seleccionar versión del loader")
                            .loading_placeholder("Cargando...")
                            .dense(true)
                            .joined_right()
                            .disabled(true)
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let instance_editor_java_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let instance_editor_java_select = {
                        let callback = instance_editor_java_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens.clone(),
                                "instance-editor-java",
                                "default",
                                vec![
                                    SelectOption::new("default", "Default").badge("Recomendado"),
                                    SelectOption::new("8", "Java 8"),
                                    SelectOption::new("17", "Java 17"),
                                    SelectOption::new("21", "Java 21"),
                                    SelectOption::new("25", "Java 25"),
                                ],
                            )
                            .placeholder("Versión de Java")
                            .disabled(true)
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let instance_editor_jvm_args = cx.new(|cx| {
                        TextArea::new(
                            cx,
                            tokens.clone(),
                            "instance-editor-jvm-args",
                            "-XX:+UseG1GC -Dsun.rmi.dgc.server.gcInterval=...",
                            "",
                        )
                    });
                    let instance_editor_min_mem_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let instance_editor_min_mem = {
                        let callback = instance_editor_min_mem_change.clone();
                        cx.new(|cx| {
                            TextInput::new(cx, tokens.clone(), "instance-editor-min-mem", "1", "1")
                                .align_center()
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let instance_editor_max_mem_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let instance_editor_max_mem = {
                        let callback = instance_editor_max_mem_change.clone();
                        cx.new(|cx| {
                            TextInput::new(cx, tokens.clone(), "instance-editor-max-mem", "2", "2")
                                .align_center()
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let instance_editor_options_profile_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let instance_editor_options_profile_select = {
                        let callback = instance_editor_options_profile_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens.clone(),
                                "instance-editor-options-profile",
                                "",
                                Vec::new(),
                            )
                            .placeholder("Perfil")
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let instance_editor_new_profile_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let instance_editor_new_profile = {
                        let callback = instance_editor_new_profile_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens.clone(),
                                "instance-editor-new-profile",
                                "Nombre del nuevo perfil",
                                "",
                            )
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let mc_change: Rc<RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>> =
                        Rc::new(RefCell::new(None));
                    let loader_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let create_mc_select = {
                        let callback = mc_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens.clone(), "create-instance-mc", "", Vec::new())
                                .placeholder("Seleccionar versión de Minecraft")
                                .loading_placeholder("Cargando...")
                                .joined_left()
                                .disabled(true)
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let create_loader_select = {
                        let callback = loader_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens.clone(),
                                "create-instance-loader-version",
                                "",
                                Vec::new(),
                            )
                            .placeholder("Seleccionar versión del loader")
                            .loading_placeholder("Cargando...")
                            .joined_right()
                            .disabled(true)
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let servers_view = cx.new(|cx| {
                        ServersView::new(
                            cx,
                            tokens.clone(),
                            String::new(),
                            String::new(),
                            String::new(),
                        )
                    });
                    let worlds_view = cx.new(|cx| {
                        WorldsView::new(
                            cx,
                            tokens.clone(),
                            String::new(),
                            String::new(),
                            String::new(),
                        )
                    });
                    let view = cx.new(|_| CubicApp {
                        view: View::Home,
                        tokens,
                        background_image,
                        instances,
                        selected_instance: None,
                        hovered_instance: None,
                        user,
                        user_avatar: None,
                        user_avatar_uuid: String::new(),
                        sidebar,
                        instance_nav_hovered: false,
                        instance_status_hovered: false,
                        instance_action_hovered: None,
                        instance_play_hovered: false,
                        instance_play_pressed: false,
                        launch_state: LaunchStatus::Idle,
                        kill_tx: None,
                        last_log: None,
                        drawer: DrawerState::default(),
                        settings_view: settings_view.clone(),
                        servers_view: servers_view.clone(),
                        worlds_view: worlds_view.clone(),
                        profile_view: None,
                        create_modal_open: false,
                        create_mode: "choose".to_string(),
                        create_name,
                        create_name_value: String::new(),
                        create_name_error: None,
                        create_custom_icon: None,
                        create_icon_picker_open: false,
                        create_mc_select,
                        create_loader_select,
                        create_loader: "vanilla".to_string(),
                        create_icon: None,
                        create_mc: None,
                        create_loader_version: None,
                        create_versions: Vec::new(),
                        create_show_snapshots: false,
                        create_show_alpha: false,
                        create_versions_loading: false,
                        create_versions_loaded: false,
                        create_loader_versions_loading: false,
                        create_loader_versions_key: String::new(),
                        create_busy: false,
                        create_error: None,
                        create_tab: "manual".to_string(),
                        modrinth_query,
                        modrinth_version_select,
                        modrinth_readme: None,
                        modrinth_readme_loading: false,
                        modrinth_readme_images: HashMap::new(),
                        modrinth_results: Vec::new(),
                        modrinth_selected_project: None,
                        modrinth_versions: Vec::new(),
                        modrinth_selected_version: None,
                        modrinth_loading: false,
                        modrinth_versions_loading: false,
                        modrinth_busy: false,
                        modrinth_error: None,
                        modrinth_request_id: 0,
                        modrinth_search_debounce: 0,
                        modrinth_top_requested: false,
                        curseforge_request_id: 0,
                        curseforge_search_debounce: 0,
                        curseforge_top_requested: false,
                        curseforge_query,
                        curseforge_version_select,
                        curseforge_results: Vec::new(),
                        curseforge_selected_project: None,
                        curseforge_versions: Vec::new(),
                        curseforge_selected_version: None,
                        curseforge_loading: false,
                        curseforge_versions_loading: false,
                        curseforge_busy: false,
                        curseforge_error: None,
                        curseforge_description: None,
                        curseforge_description_loading: false,
                        curseforge_description_images: HashMap::new(),
                        modpack_custom_name,
                        modpack_custom_name_value: String::new(),
                        pack_needs_custom_name: false,
                        pack_custom_name_error: None,
                        local_pack_name,
                        local_pack_name_value: String::new(),
                        local_pack_path: None,
                        local_pack_info: None,
                        local_pack_parsing: false,
                        instance_import_name,
                        instance_import_name_value: String::new(),
                        instance_import: None,
                        instance_import_loading: false,
                        migration_provider: "official".to_string(),
                        migration_rows: Vec::new(),
                        migration_issues: Vec::new(),
                        migration_scanned: false,
                        migration_scanning: false,
                        migration_importing: false,
                        migration_cancelling: false,
                        migration_location: None,
                        migration_progress: None,
                        migration_results: Vec::new(),
                        delete_target: None,
                        delete_busy: false,
                        delete_error: None,
                        session_uuid: None,
                        session_started: None,
                        session_base_playtime: 0,
                        session_ticker_running: false,
                        instance_section: "detalles".to_string(),
                        section_entries: Vec::new(),
                        section_loading: false,
                        section_error: None,
                        context_menu: None,
                        market: MarketState::new(
                            market_query,
                            market_sort_select,
                            market_category_select,
                            market_local_source_select,
                            market_version_select,
                        ),
                        instance_drawer: DrawerState::default(),
                        instance_editor: InstanceEditorState {
                            uuid: String::new(),
                            path: String::new(),
                            name_input: instance_editor_name,
                            selected_icon: None,
                            loader: "vanilla".to_string(),
                            mc_version: String::new(),
                            loader_version: String::new(),
                            mc_select: instance_editor_mc_select,
                            loader_select: instance_editor_loader_select,
                            mc_versions: Vec::new(),
                            loader_versions: Vec::new(),
                            mc_versions_loading: false,
                            loader_versions_loading: false,
                            versions_error: None,
                            versions_gen: 0,
                            loader_versions_gen: 0,
                            repairing: false,
                            use_overrides: false,
                            java_select: instance_editor_java_select,
                            java_version: "default".to_string(),
                            jvm_args: instance_editor_jvm_args,
                            min_mem: instance_editor_min_mem,
                            max_mem: instance_editor_max_mem,
                            min_mem_value: 1.0,
                            max_mem_value: 2.0,
                            saving: false,
                            saving_gen: 0,
                            sections: [true; 4],
                            options_profile_select: instance_editor_options_profile_select,
                            profiles: Vec::new(),
                            options_profile_id: String::new(),
                            options_auto_apply: false,
                            options_busy: false,
                            options_show_save_form: false,
                            options_new_name: instance_editor_new_profile,
                            options_new_name_value: String::new(),
                            options_gen: 0,
                            jar_config: None,
                            jar_loading: false,
                            jar_working: false,
                            jar_error: None,
                            jar_gen: 0,
                            error: None,
                            show_snapshots: false,
                            show_alpha: false,
                            hovered_loader: None,
                            version_installed: false,
                        },
                        modpack_pack: None,
                        modpack_loading: false,
                        modpack_changing: false,
                        modpack_error: None,
                        modpack_generation: 0,
                        modpack_update_open: false,
                        modpack_source_remote: false,
                        modpack_versions: Vec::new(),
                        modpack_version_id: None,
                        modpack_loading_versions: false,
                        modpack_local_path: None,
                        modpack_working: false,
                        modpack_preview: None,
                        modpack_resolutions: BTreeMap::new(),
                        modpack_applied: false,
                        modpack_update_error: None,
                    });
                    let weak_view = view.downgrade();
                    {
                        let weak = weak_view.clone();
                        *name_change.borrow_mut() = Some(Rc::new(move |value, _window, cx| {
                            if let Some(app) = weak.upgrade() {
                                app.update(cx, |app, cx| {
                                    app.create_name_value = value;
                                    app.create_name_error = None;
                                    cx.notify();
                                });
                            }
                        }));
                    }
                    {
                        let weak = weak_view.clone();
                        *modrinth_query_change.borrow_mut() =
                            Some(Rc::new(move |_value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| app.schedule_modrinth_search(cx));
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *curseforge_query_change.borrow_mut() =
                            Some(Rc::new(move |_value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| app.schedule_curseforge_search(cx));
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *modpack_name_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| {
                                        app.modpack_custom_name_value = value;
                                        app.pack_custom_name_error = None;
                                        cx.notify();
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *modrinth_version_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| {
                                        if !value.is_empty() {
                                            app.modrinth_selected_version = Some(value);
                                        }
                                        cx.notify();
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *curseforge_version_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| {
                                        if !value.is_empty() {
                                            app.curseforge_selected_version = Some(value);
                                        }
                                        cx.notify();
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *market_query_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    cx.defer(move |cx| {
                                        app.update(cx, |app, cx| {
                                            app.market_on_query_change(value, cx);
                                        });
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *market_sort_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    cx.defer(move |cx| {
                                        app.update(cx, |app, cx| {
                                            app.market_on_sort_change(value, cx);
                                        });
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *market_category_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    cx.defer(move |cx| {
                                        app.update(cx, |app, cx| {
                                            app.market_on_category_change(value, cx);
                                        });
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *market_local_source_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    cx.defer(move |cx| {
                                        app.update(cx, |app, cx| {
                                            app.market_on_local_source_change(value, cx);
                                        });
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *market_version_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    cx.defer(move |cx| {
                                        app.update(cx, |app, cx| {
                                            app.market_on_version_change(value, cx);
                                        });
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *instance_editor_mc_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    cx.defer(move |cx| {
                                        app.update(cx, |app, cx| {
                                            app.instance_editor_select_mc(value, cx);
                                        });
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *instance_editor_loader_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    cx.defer(move |cx| {
                                        app.update(cx, |app, cx| {
                                            app.instance_editor_select_loader_version(value, cx);
                                        });
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *instance_editor_java_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    cx.defer(move |cx| {
                                        app.update(cx, |app, cx| {
                                            app.instance_editor_java_change(value, cx);
                                        });
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *instance_editor_min_mem_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| {
                                        app.instance_editor_min_mem_input(value, cx);
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *instance_editor_max_mem_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| {
                                        app.instance_editor_max_mem_input(value, cx);
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *instance_editor_options_profile_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    cx.defer(move |cx| {
                                        app.update(cx, |app, cx| {
                                            app.instance_editor_options_profile_change(value, cx);
                                        });
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *instance_editor_new_profile_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| {
                                        app.instance_editor_new_profile_change(value, cx);
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *local_name_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| {
                                        app.local_pack_name_value = value;
                                        cx.notify();
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *instance_name_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| {
                                        app.instance_import_name_value = value;
                                        cx.notify();
                                    });
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        servers_view.update(cx, |servers, _cx| {
                            servers.set_on_connect(Rc::new(move |address, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| {
                                        app.launch_selected(Some(address), cx);
                                    });
                                }
                            }));
                        });
                    }
                    {
                        let weak = weak_view.clone();
                        *mc_change.borrow_mut() = Some(Rc::new(move |value, _window, cx| {
                            if let Some(app) = weak.upgrade() {
                                app.update(cx, |app, cx| app.select_create_mc(value, cx));
                            }
                        }));
                    }
                    {
                        let weak = weak_view.clone();
                        *loader_change.borrow_mut() = Some(Rc::new(move |value, _window, cx| {
                            if let Some(app) = weak.upgrade() {
                                app.update(cx, |app, cx| {
                                    app.create_loader_version = Some(value);
                                    cx.notify();
                                });
                            }
                        }));
                    }
                    settings_view.update(cx, |settings, cx| {
                        settings.set_on_close(Rc::new(move |_window, cx| {
                            if let Some(app) = weak_view.upgrade() {
                                app.update(cx, |app, cx| app.close_drawer(cx));
                            }
                        }));
                        cx.notify();
                    });
                    view.update(cx, |app, cx| {
                        app.refresh_active_user(cx);
                        cx.observe_window_bounds(window, |_, _, cx| cx.notify())
                            .detach();
                        let mut instance_changes = crate::services::instances::watch_instances();
                        cx.spawn(async move |this, cx| {
                            while instance_changes.recv().await.is_some() {
                                this.update(cx, |app, cx| app.refresh_instances(cx)).ok();
                            }
                        })
                        .detach();
                        let mut downloads = crate::services::downloads::subscribe();
                        cx.spawn(async move |this, cx| {
                            while downloads.changed().await.is_ok() {
                                let active = crate::services::downloads::active_count() > 0;
                                this.update(cx, |app, cx| {
                                    if active && !app.sidebar.downloads_open {
                                        app.sidebar.downloads_open = true;
                                    }
                                    app.sync_servers_runtime(cx);
                                    cx.notify();
                                })
                                .ok();
                            }
                        })
                        .detach();
                    });
                    view
                },
            );
            cx.spawn(async move |cx| {
                if let Err(error) = open_window.await {
                    eprintln!("No se pudo abrir la ventana: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}
