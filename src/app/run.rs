use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{App, AppContext, Bounds, WindowBounds, WindowOptions, px, size};
use gpui_platform::application;

use crate::assets::Assets;
use crate::components::drawer::DrawerState;
use crate::components::input::TextInput;
use crate::components::select::{Select, SelectOption};
use crate::components::textarea::TextArea;
use crate::layouts::View;
use crate::layouts::sidebar::SidebarState;
use crate::services::instances::{
    LauncherState, load_launcher_state, load_saved_settings, load_settings_document,
};
use crate::services::interface::InterfacePreferences;
use crate::services::launch::LaunchStatus;
use crate::theme::Tokens;
use crate::views::market::state::MarketState;
use crate::views::servers::ServersView;
use crate::views::settings::SettingsView;
use crate::views::worlds::WorldsView;

use super::CubicApp;
use super::instance_editor::InstanceEditorState;
use crate::callbacks::*;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn tune_allocator() {
    // Sin esto, cada thread retiene su propia arena con páginas ya liberadas
    // y el RSS crecía ~40MB tras los primeros cambios de theme.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 64 * 1024);
        libc::mallopt(libc::M_TOP_PAD, 0);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn tune_allocator() {}

pub fn run(static_dir: PathBuf, load_fonts: fn(&App) -> bool, launch_instance: Option<String>) {
    tune_allocator();
    crate::services::instances::migrate_legacy_home();
    let crash_test = crate::services::crash_report::dev_crash_trigger();
    // Sin subscriber, todos los tracing::info! del proceso se descartan. El anillo
    // guarda las últimas líneas para el reporte si el proceso muere.
    let ring = crate::services::crash_report::log_ring();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_writer(move || crate::services::crash_report::TeeWriter::new(ring.clone()))
        .init();
    tracing::info!("Directorio de assets: {}", static_dir.display());
    let boot_settings = crate::services::instances::load_settings_document();
    crate::services::crash_report::set_stage("settings");
    let boot_language = boot_settings
        .get("language")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("es")
        .to_string();
    let language_loaded = crate::services::i18n::set_language(&boot_language);
    gpui::set_text_translator(crate::services::i18n::translate_text);
    gpui::set_svg_override_resolver(crate::services::theme::resolve_icon);
    crate::services::theme::init(static_dir.clone());
    let theme_id = boot_settings
        .get("theme")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("dark");
    crate::services::crash_report::set_stage("theme");
    if crash_test.as_deref() == Some("theme") {
        panic!("cubic crash test: theme panic");
    }
    let background_image = crate::services::theme::apply_theme(theme_id)
        .or_else(|| crate::services::theme::apply_theme("dark"))
        .flatten();
    let tokens = Tokens;
    crate::services::crash_report::set_stage("gpui");

    application()
        .with_assets(Assets::new(static_dir))
        .run(move |cx: &mut App| {
            crate::components::input::register_key_bindings(cx);
            crate::components::textarea::register_key_bindings(cx);
            if !load_fonts(cx) {
                tracing::warn!("Continuando sin las fuentes empaquetadas");
            }
            crate::services::theme::ensure_theme_fonts(cx);

            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let bounds = Bounds::centered(None, size(px(1180.0), px(760.0)), cx);
            let background_image = background_image.clone();
            let LauncherState {
                instances,
                user,
                sidebar,
                ..
            } = load_launcher_state();
            let sidebar = SidebarState::from_prefs(&sidebar);
            let version = env!("CARGO_PKG_VERSION").to_string();
            let saved_settings = load_saved_settings();
            let settings_doc = load_settings_document();
            let provider = settings_doc
                .get("download_provider")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("official");
            aqua::set_download_provider(aqua::DownloadProvider::from_id(provider));
            if settings_doc
                .get("discord_presence")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true)
            {
                crate::services::tasks::spawn(async {
                    crate::services::discord_presence::init().await;
                });
            }
            let interface_prefs = InterfacePreferences::from_document(&settings_doc);
            interface_prefs.apply_appearance();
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
                    crate::services::crash_report::set_stage("main-window");
                    match crash_test.as_deref() {
                        Some("after-gpui") => panic!("cubic crash test: after gpui panic"),
                        Some("recovered") => {
                            let _ = std::panic::catch_unwind(|| {
                                panic!("cubic crash test: recovered panic")
                            });
                        }
                        Some("worker") => {
                            std::thread::spawn(|| panic!("cubic crash test: worker panic"));
                        }
                        _ => {}
                    }
                    window.set_zoom_factor(interface_prefs.scale as f32 / 100.0);
                    tracing::info!(
                        "━━━━━━━━━━━━━━━━ CubicLauncher {} ━━━━━━━━━━━━━━━━",
                        version
                    );
                    tracing::info!(
                        "  Sistema: {} ({}) · RAM: {} GB · Proceso: {}MB",
                        std::env::consts::OS,
                        std::env::consts::ARCH,
                        crate::services::system::recommended_ram().total_gb,
                        crate::services::system::process_memory_mb()
                    );
                    match window.gpu_specs() {
                        Some(gpu) => {
                            crate::services::crash_report::set_gpu_info(format!(
                                "{} · driver {}",
                                gpu.device_name, gpu.driver_name
                            ));
                            tracing::info!(
                                "  GPU: {} · driver {}",
                                gpu.device_name,
                                gpu.driver_name
                            );
                            if gpu.is_software_emulated {
                                tracing::warn!("  GPU emulada por software");
                            }
                        }
                        None => tracing::info!("  GPU: no disponible"),
                    }
                    let settings_view = cx.new(|cx| {
                        SettingsView::new(
                            cx,
                            tokens,
                            version.clone(),
                            &settings_doc,
                            saved_settings,
                        )
                    });
                    let name_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let create_name = {
                        let callback = name_change.clone();
                        cx.new(|cx| {
                            TextInput::new(cx, tokens, "create-instance-name", "Mi instancia", "")
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let modrinth_query_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let modrinth_query = {
                        let callback = modrinth_query_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens,
                                "modrinth-query",
                                "Buscar modpacks en Modrinth...",
                                "",
                            )
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let curseforge_query_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let curseforge_query = {
                        let callback = curseforge_query_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens,
                                "curseforge-query",
                                "Buscar modpacks en CurseForge...",
                                "",
                            )
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let modpack_name_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let modpack_custom_name = {
                        let callback = modpack_name_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens,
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
                    let modrinth_version_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let modrinth_version_select = {
                        let callback = modrinth_version_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens, "modrinth-version-select", "", Vec::new())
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
                    let curseforge_version_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let curseforge_version_select = {
                        let callback = curseforge_version_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens, "curseforge-version-select", "", Vec::new())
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
                    let local_name_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let local_pack_name = {
                        let callback = local_name_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens,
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
                    let instance_name_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let instance_import_name = {
                        let callback = instance_name_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens,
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
                    let market_query_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let market_query = {
                        let callback = market_query_change.clone();
                        cx.new(|cx| {
                            TextInput::new(cx, tokens, "market-query", "Buscar...", "")
                                .bare()
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let market_sort_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let market_sort_select = {
                        let callback = market_sort_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens, "market-sort-select", "", Vec::new())
                                .compact(true)
                                .placeholder("Ordenar por")
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let market_category_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let market_category_select = {
                        let callback = market_category_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens, "market-category-select", "", Vec::new())
                                .compact(true)
                                .placeholder("Categoría")
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let market_local_source_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let market_local_source_select = {
                        let callback = market_local_source_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens, "market-local-source-select", "", Vec::new())
                                .compact(true)
                                .placeholder("Fuente")
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let market_version_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let market_version_select = {
                        let callback = market_version_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens, "market-version-select", "", Vec::new())
                                .placeholder("Seleccionar versión")
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let instance_editor_name = cx.new(|cx| {
                        TextInput::new(cx, tokens, "instance-editor-name", "Mi instancia", "")
                    });
                    let instance_editor_mc_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let instance_editor_mc_select = {
                        let callback = instance_editor_mc_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens, "instance-editor-mc-version", "", Vec::new())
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
                    let instance_editor_loader_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let instance_editor_loader_select = {
                        let callback = instance_editor_loader_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens,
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
                    let instance_editor_java_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let instance_editor_java_select = {
                        let callback = instance_editor_java_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens,
                                "instance-editor-java",
                                "default",
                                vec![
                                    SelectOption::new("default", "Predeterminado")
                                        .badge("Recomendado"),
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
                            tokens,
                            "instance-editor-jvm-args",
                            "-XX:+UseG1GC -Dsun.rmi.dgc.server.gcInterval=...",
                            "",
                        )
                    });
                    let instance_editor_min_mem_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let instance_editor_min_mem = {
                        let callback = instance_editor_min_mem_change.clone();
                        cx.new(|cx| {
                            TextInput::new(cx, tokens, "instance-editor-min-mem", "1", "1")
                                .align_center()
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let instance_editor_max_mem_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let instance_editor_max_mem = {
                        let callback = instance_editor_max_mem_change.clone();
                        cx.new(|cx| {
                            TextInput::new(cx, tokens, "instance-editor-max-mem", "2", "2")
                                .align_center()
                                .on_change(move |value, window, cx| {
                                    if let Some(handler) = callback.borrow().as_ref() {
                                        handler(value.to_string(), window, cx);
                                    }
                                })
                        })
                    };
                    let instance_editor_options_profile_change: Rc<
                        RefCell<Option<Callback1<String>>>,
                    > = Rc::new(RefCell::new(None));
                    let instance_editor_options_profile_select = {
                        let callback = instance_editor_options_profile_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens,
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
                    let instance_editor_new_profile_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let instance_editor_new_profile = {
                        let callback = instance_editor_new_profile_change.clone();
                        cx.new(|cx| {
                            TextInput::new(
                                cx,
                                tokens,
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
                    let mc_change: CallbackSlot1<String> = Rc::new(RefCell::new(None));
                    let loader_change: Rc<RefCell<Option<Callback1<String>>>> =
                        Rc::new(RefCell::new(None));
                    let create_mc_select = {
                        let callback = mc_change.clone();
                        cx.new(|cx| {
                            Select::new(cx, tokens, "create-instance-mc", "", Vec::new())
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
                                tokens,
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
                        ServersView::new(cx, tokens, String::new(), String::new(), String::new())
                    });
                    let worlds_view = cx.new(|cx| {
                        WorldsView::new(cx, tokens, String::new(), String::new(), String::new())
                    });
                    let view = cx.new(|_| CubicApp {
                        view: View::Home,
                        tokens,
                        background_image,
                        instances,
                        selected_instance: None,
                        instance_view_fade: 0,
                        instance_view_fading_out: false,
                        pending_instance: None,
                        hovered_instance: None,
                        hovered_instance_bounds: None,
                        user,
                        user_avatar: None,
                        user_avatar_uuid: String::new(),
                        sidebar,
                        instance_nav_hovered: false,
                        instance_status_hovered: false,
                        instance_action_hovered: None,
                        instance_play_hovered: false,
                        instance_play_pressed: false,
                        instance_logs_hovered: false,
                        launch_state: LaunchStatus::Idle,
                        kill_tx: None,
                        last_log: None,
                        log_windows: std::collections::HashMap::new(),
                        launch_server: None,
                        launch_presence: None,
                        launch_hide_on_launch: false,
                        launch_open_console_on_launch: false,
                        background_revision: 0,
                        drag_overlay: false,
                        launch_hidden: false,
                        launch_hide_generation: 0,
                        theme_generation: 0,
                        theme_ripple: None,
                        theme_ripple_id: 0,
                        update_available: None,
                        update_dismissed: false,
                        update_busy: false,
                        update_progress: None,
                        update_checking: false,
                        update_error: None,
                        update_checked_ok: false,
                        window_handle: window.window_handle(),
                        java_prompt: None,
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
                        create_only_installed: false,
                        create_installed_mc: HashSet::new(),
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
                        migration_token: String::new(),
                        migration_scan_generation: 0,
                        migration_rows: Vec::new(),
                        migration_name_inputs: HashMap::new(),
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
                        mrpack_export: None,
                        shortcut_modal: None,
                        session_uuid: None,
                        session_started: None,
                        session_base_playtime: 0,
                        session_ticker_running: false,
                        instance_section: "detalles".to_string(),
                        section_entries: Vec::new(),
                        section_loading: false,
                        section_error: None,
                        screenshot_viewer: None,
                        screenshot_generation: 0,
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
                            advanced_height: 500.0,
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
                        let weak_close = weak_view.clone();
                        settings.set_on_close(Rc::new(move |_window, cx| {
                            if let Some(app) = weak_close.upgrade() {
                                app.update(cx, |app, cx| app.close_drawer(cx));
                            }
                        }));
                        let weak_storage = weak_view.clone();
                        settings.set_on_instances_dir_changed(Rc::new(move |cx| {
                            if let Some(app) = weak_storage.upgrade() {
                                app.update(cx, |app, cx| app.refresh_instances(cx));
                            }
                        }));
                        let weak_theme = weak_view.clone();
                        settings.set_on_theme_change(Rc::new(move |id, origin, window, cx| {
                            if let Some(app) = weak_theme.upgrade() {
                                app.update(cx, |app, cx| {
                                    app.apply_theme(&id, Some(origin), Some(window), cx)
                                });
                            }
                        }));
                        let weak_language = weak_view.clone();
                        settings.set_on_language_change(Rc::new(move |code, _window, cx| {
                            if let Some(app) = weak_language.upgrade() {
                                app.update(cx, |app, cx| app.apply_language(&code, cx));
                            }
                        }));
                        let weak_channel = weak_view.clone();
                        settings.set_on_update_channel(Rc::new(move |channel, _window, cx| {
                            if let Some(app) = weak_channel.upgrade() {
                                app.update(cx, |app, cx| app.set_update_channel(channel, cx));
                            }
                        }));
                        let weak_check = weak_view.clone();
                        settings.set_on_update_check(Rc::new(move |_window, cx| {
                            if let Some(app) = weak_check.upgrade() {
                                app.update(cx, |app, cx| app.check_for_updates(true, cx));
                            }
                        }));
                        let weak_install = weak_view.clone();
                        settings.set_on_update_install(Rc::new(move |_window, cx| {
                            if let Some(app) = weak_install.upgrade() {
                                app.update(cx, |app, cx| app.install_update(cx));
                            }
                        }));
                        cx.notify();
                    });
                    if !language_loaded && !matches!(boot_language.as_str(), "es" | "en") {
                        let weak_language = weak_view.clone();
                        let code = boot_language.clone();
                        let handle = crate::services::tasks::spawn(async move {
                            crate::services::i18n::download_language(&code).await
                        });
                        cx.spawn(async move |cx| {
                            let ok = handle.await.unwrap_or(false);
                            if ok && let Some(app) = weak_language.upgrade() {
                                let code = boot_language.clone();
                                app.update(cx, |app, cx| {
                                    crate::services::i18n::set_language(&code);
                                    app.settings_view
                                        .update(cx, |view, cx| view.refresh_language_options(cx));
                                    app.refresh_appearance(cx);
                                });
                            }
                        })
                        .detach();
                    }
                    view.update(cx, |app, cx| {
                        crate::services::crash_report::set_stage("running");
                        app.refresh_active_user(cx);
                        app.check_for_updates(false, cx);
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
                    if let Some(uuid) = &launch_instance {
                        view.update(cx, |app, cx| {
                            app.launch_instance_by_uuid(uuid, None, cx);
                        });
                    }
                    view
                },
            );
            cx.spawn(async move |_cx| {
                if let Err(error) = open_window.await {
                    eprintln!("No se pudo abrir la ventana: {error:#}");
                    crate::services::crash_report::write_manual_incident(
                        crate::services::crash_report::CrashKind::Gpu,
                        format!("no se pudo abrir la ventana principal: {error:#}"),
                    );
                    // Salir con código != 0: un quit limpio haría que el supervisor
                    // descartara el reporte recién escrito.
                    std::process::exit(1);
                }
            })
            .detach();
            crate::services::tasks::spawn(async {
                tokio::time::sleep(std::time::Duration::from_millis(600)).await;
                crate::services::tasks::spawn_blocking(crate::services::theme::warm_cache)
                    .await
                    .ok();
            });
            cx.activate(true);
        });
}
