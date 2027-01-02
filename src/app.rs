use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{Bounds, Context, Entity, Pixels, RenderImage};

use crate::components::drawer::DrawerState;
use crate::components::input::TextInput;
use crate::components::select::Select;
use crate::layouts::View;
use crate::layouts::sidebar;
use crate::layouts::sidebar::SidebarState;
use crate::services::curseforge::{CurseForgeFile, CurseForgeProject};
use crate::services::instances::{ActiveUser, Instance};
use crate::services::launch::LaunchStatus;
use crate::services::modpack::PackSummary;
use crate::services::modpack_update::{PackVersion, Preview};
use crate::services::modrinth::{ModrinthProject, ModrinthVersion};
use crate::services::versions::McVersion;
use crate::theme::Tokens;
use crate::views::create_instance::{
    InstanceImportData, LocalPackInfo, MigrationProgress, MigrationResultItem, MigrationRow,
};
use crate::views::java_prompt::JavaPromptState;
use crate::views::market::state::MarketState;
use crate::views::profile::ProfileView;
use crate::views::servers::ServersView;
use crate::views::settings::SettingsView;
use crate::views::worlds::WorldsView;

const THEME_RIPPLE_MS: u64 = 500;

// El reveal dura 500ms: una captura a resolución completa (1920x1080 ≈ 8MB)
// sobra para tapar el fondo mientras expande el círculo.
const MAX_SCREENSHOT_DIMENSION: u32 = 1024;

fn downscale_screenshot(image: gpui::RenderImage) -> gpui::RenderImage {
    if image.frame_count() != 1 {
        return image;
    }
    let size = image.size(0);
    let width = size.width.0.max(0) as u32;
    let height = size.height.0.max(0) as u32;
    let longest = width.max(height);
    if longest <= MAX_SCREENSHOT_DIMENSION || width == 0 || height == 0 {
        return image;
    }
    let Some(bytes) = image.as_bytes(0) else {
        return image;
    };
    let Some(source) = image::RgbaImage::from_raw(width, height, bytes.to_vec()) else {
        return image;
    };
    let scale = MAX_SCREENSHOT_DIMENSION as f32 / longest as f32;
    let target_width = ((width as f32 * scale).round() as u32).max(1);
    let target_height = ((height as f32 * scale).round() as u32).max(1);
    // Nearest: el reveal dura 500ms y el screenshot tiene que estar listo en
    // este mismo frame; asíncrono aparecía tarde y el theme nuevo flasheaba antes.
    let resized = image::imageops::resize(
        &source,
        target_width,
        target_height,
        image::imageops::FilterType::Nearest,
    );
    gpui::RenderImage::from_bgra(target_width, target_height, resized.into_raw()).unwrap_or(image)
}

pub(super) struct ThemeRipple {
    pub origin: gpui::Point<gpui::Pixels>,
    pub screenshot: Option<Arc<gpui::RenderImage>>,
    pub id: u64,
}

enum PendingInstance {
    Select(String),
    Deselect,
}

pub struct CubicApp {
    view: View,
    tokens: Tokens,
    background_image: Option<Arc<RenderImage>>,
    background_revision: u64,
    drag_overlay: bool,
    instances: Vec<Instance>,
    selected_instance: Option<String>,
    instance_view_fade: u64,
    instance_view_fading_out: bool,
    pending_instance: Option<PendingInstance>,
    hovered_instance: Option<String>,
    hovered_instance_bounds: Option<Bounds<Pixels>>,
    user: ActiveUser,
    user_avatar: Option<Arc<RenderImage>>,
    user_avatar_uuid: String,
    sidebar: SidebarState,
    instance_nav_hovered: bool,
    instance_status_hovered: bool,
    instance_action_hovered: Option<usize>,
    instance_play_hovered: bool,
    instance_play_pressed: bool,
    instance_logs_hovered: bool,
    launch_state: LaunchStatus,
    kill_tx: Option<tokio::sync::oneshot::Sender<()>>,
    last_log: Option<String>,
    log_windows: std::collections::HashMap<
        String,
        gpui::WindowHandle<crate::views::log_window::LogWindowView>,
    >,
    launch_server: Option<String>,
    launch_presence: Option<crate::services::discord_presence::InstancePresence>,
    launch_hide_on_launch: bool,
    launch_open_console_on_launch: bool,
    launch_hidden: bool,
    launch_hide_generation: u64,
    theme_generation: u64,
    theme_ripple: Option<ThemeRipple>,
    theme_ripple_id: u64,
    update_available: Option<crate::services::updates::UpdateInfo>,
    update_dismissed: bool,
    update_busy: bool,
    update_progress: Option<u64>,
    update_checking: bool,
    update_error: Option<&'static str>,
    update_checked_ok: bool,
    window_handle: gpui::AnyWindowHandle,
    java_prompt: Option<JavaPromptState>,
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
    create_only_installed: bool,
    create_installed_mc: HashSet<String>,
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
    migration_token: String,
    migration_scan_generation: u64,
    migration_rows: Vec<MigrationRow>,
    migration_name_inputs: HashMap<String, Entity<TextInput>>,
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
    mrpack_export: Option<instance::MrpackExportState>,
    shortcut_modal: Option<instance::ShortcutModalState>,
    session_uuid: Option<String>,
    session_started: Option<Instant>,
    session_base_playtime: u64,
    session_ticker_running: bool,
    instance_section: String,
    section_entries: Vec<(String, bool)>,
    section_loading: bool,
    section_error: Option<String>,
    screenshot_viewer: Option<crate::views::instance_view::ScreenshotViewer>,
    screenshot_generation: u64,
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

mod crash_handler;
mod create;
pub(crate) mod instance;
mod instance_editor;
mod logs;
mod market;
mod modpack;
mod profile;
mod render;
mod run;
mod update;

pub(crate) use instance::{MrpackExportState, ShortcutModalState};

pub use crash_handler::run_crash_handler;
pub use run::run;

use instance_editor::InstanceEditorState;
fn sort_instances(instances: &mut [Instance]) {
    instances.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

impl CubicApp {
    pub(super) fn refresh_appearance(&mut self, cx: &mut Context<Self>) {
        self.settings_view.update(cx, |_, cx| cx.notify());
        self.servers_view.update(cx, |_, cx| cx.notify());
        self.worlds_view.update(cx, |_, cx| cx.notify());
        if let Some(profile_view) = self.profile_view.as_ref() {
            profile_view.update(cx, |_, cx| cx.notify());
        }
        cx.refresh_windows();
        cx.notify();
    }

    pub(super) fn apply_theme(
        &mut self,
        id: &str,
        origin: Option<gpui::Point<gpui::Pixels>>,
        window: Option<&mut gpui::Window>,
        cx: &mut Context<Self>,
    ) {
        self.theme_generation = self.theme_generation.wrapping_add(1);
        let token = self.theme_generation;
        if let Some(origin) = origin {
            // Un solo reveal en vuelo: recapturar mientras el anterior anima
            // hornea su círculo en el screenshot nuevo y se ven anidados.
            if self.theme_ripple.is_none()
                && let Some(screenshot) = window
                    .and_then(|window| window.capture_scene().ok())
                    .map(|image| Arc::new(downscale_screenshot(image)))
            {
                self.theme_ripple_id = self.theme_ripple_id.wrapping_add(1);
                let ripple_id = self.theme_ripple_id;
                self.theme_ripple = Some(ThemeRipple {
                    origin,
                    screenshot: Some(screenshot),
                    id: ripple_id,
                });
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(THEME_RIPPLE_MS + 20))
                        .await;
                    this.update(cx, |app, cx| {
                        if app
                            .theme_ripple
                            .as_ref()
                            .is_some_and(|ripple| ripple.id == ripple_id)
                        {
                            app.theme_ripple = None;
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
        } else {
            self.theme_ripple = None;
        }
        if let Some(cached) = crate::services::theme::cached_theme(id) {
            let fonts = cached.snapshot.fonts.clone();
            self.tokens = crate::theme::install_theme(cached.snapshot);
            self.background_image = None;
            self.background_revision = self.background_revision.wrapping_add(1);
            self.spawn_theme_fonts(fonts, token, cx);
            self.spawn_theme_background(id.to_string(), token, cx);
            tracing::info!(
                "memoria tras aplicar theme {id}: {}MB",
                crate::services::system::process_memory_mb()
            );
            self.refresh_appearance(cx);
            return;
        }
        if let Some(snapshot) = crate::services::theme::snapshot_for(id) {
            let fonts = snapshot.fonts.clone();
            self.tokens = crate::theme::install_theme(snapshot);
            self.background_image = None;
            self.background_revision = self.background_revision.wrapping_add(1);
            self.spawn_theme_fonts(fonts, token, cx);
            self.refresh_appearance(cx);
        }
        // El fondo de este camino lo decodifica prepare_theme_with_background:
        // lanzarlo también por spawn_theme_background lo decodificaba dos veces.
        let id = id.to_string();
        let handle = crate::services::tasks::spawn_blocking(move || {
            crate::services::theme::prepare_theme_with_background(&id)
        });
        cx.spawn(async move |this, cx| {
            let prepared = handle.await.ok().flatten();
            this.update(cx, |app, cx| {
                if app.theme_generation != token {
                    return;
                }
                if let Some((snapshot, background)) = prepared {
                    let fonts = snapshot.fonts.clone();
                    app.background_image = background;
                    app.tokens = crate::theme::install_theme(snapshot);
                    app.background_revision = app.background_revision.wrapping_add(1);
                    app.spawn_theme_fonts(fonts, token, cx);
                    tracing::info!(
                        "memoria tras aplicar theme: {}MB",
                        crate::services::system::process_memory_mb()
                    );
                    app.refresh_appearance(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn spawn_theme_background(&self, id: String, token: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let handle = crate::services::tasks::spawn_blocking(move || {
                crate::services::theme::background_request(&id)
                    .and_then(|request| crate::services::theme::decode_background(&request))
            });
            let background = handle.await.ok().flatten();
            this.update(cx, |app, cx| {
                if app.theme_generation != token {
                    return;
                }
                app.background_image = background;
                app.background_revision = app.background_revision.wrapping_add(1);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn spawn_theme_fonts(&self, fonts: Vec<String>, token: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let handle = crate::services::tasks::spawn_blocking(move || {
                crate::services::theme::read_theme_font_files(&fonts)
            });
            let pending = handle.await.ok();
            this.update(cx, |app, cx| {
                if app.theme_generation != token {
                    return;
                }
                if let Some(pending) = pending {
                    crate::services::theme::register_theme_fonts(cx, pending);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn import_dropped_themes(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let handle = crate::services::tasks::spawn_blocking(move || {
                crate::services::theme_import::import_paths(&paths)
            });
            let imported = handle.await.ok().and_then(|result| result.ok()).flatten();
            if let Some(id) = imported {
                this.update(cx, |app, cx| {
                    let theme_id = format!("user:{id}");
                    crate::services::instances::save_setting_value(
                        "theme",
                        serde_json::Value::String(theme_id.clone()),
                    );
                    app.settings_view.update(cx, |view, cx| {
                        view.set_theme_id(theme_id.clone(), cx);
                    });
                    app.apply_theme(&theme_id, None, None, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn apply_language(&mut self, code: &str, cx: &mut Context<Self>) {
        let code = code.to_string();
        let loaded = crate::services::i18n::set_language(&code);
        if !loaded && !matches!(code.as_str(), "es" | "en") {
            self.settings_view.update(cx, |view, cx| {
                view.set_language_downloading(Some(code.clone()), cx)
            });
            let download_code = code.clone();
            let handle = crate::services::tasks::spawn(async move {
                crate::services::i18n::download_language(&download_code).await
            });
            cx.spawn(async move |this, cx| {
                let downloaded = handle.await.unwrap_or(false);
                this.update(cx, |app, cx| {
                    if downloaded {
                        crate::services::i18n::set_language(&code);
                        crate::services::discord_presence::refresh_activity();
                        app.refresh_appearance(cx);
                    }
                    app.settings_view
                        .update(cx, |view, cx| view.set_language_downloading(None, cx));
                })
                .ok();
            })
            .detach();
        }
        self.settings_view
            .update(cx, |view, cx| view.refresh_language_options(cx));
        crate::services::discord_presence::refresh_activity();
        self.refresh_appearance(cx);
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
}
