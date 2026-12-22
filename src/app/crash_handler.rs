use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use gpui::{App, AppContext, Bounds, WindowBounds, WindowOptions, px, size};
use gpui_platform::application;

use crate::assets::Assets;
use crate::services::crash_report;
use crate::services::i18n;
use crate::theme::{ThemeSnapshot, install_theme};
use crate::views::crash_handler::CrashHandlerView;

fn fallback_dialog(message: &str, report_path: Option<&PathBuf>) {
    let mut text = message.to_string();
    if let Some(path) = report_path {
        text.push_str(&format!("\n\n{}", path.display()));
    }
    let _ = rfd::MessageDialog::new()
        .set_title(i18n::t("crashHandler.title"))
        .set_description(text)
        .show();
}

pub fn run_crash_handler(
    static_dir: PathBuf,
    load_fonts: fn(&App) -> bool,
    report_path: Option<PathBuf>,
    loop_count: usize,
) {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .try_init();
    let incident = report_path
        .as_ref()
        .and_then(|p| crash_report::read_incident(p))
        .unwrap_or_else(crash_report::generic_incident);
    if report_path.is_some()
        && !crash_report::claim_incident(&crash_report::crash_dir(), &incident.id)
    {
        return;
    }
    let settings_doc = crate::services::instances::load_settings_document();
    let language = settings_doc
        .get("language")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("es");
    i18n::set_language(language);
    gpui::set_text_translator(i18n::translate_text);
    crate::services::theme::init(static_dir.clone());
    let theme_id = settings_doc
        .get("theme")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("dark");
    // Sin fondo, fuentes a medida ni iconos del tema: cargar recursivamente
    // los recursos del usuario puede repetir el fallo que nos trajo aquí.
    let snapshot = if incident.stage == "theme" {
        ThemeSnapshot::dark()
    } else {
        crate::services::theme::snapshot_for(theme_id).unwrap_or_else(ThemeSnapshot::dark)
    };
    let tokens = install_theme(snapshot);
    let fallback_message = format!("{}\n\n{}", i18n::t("crashHandler.lead"), incident.message);
    let fallback_message_inner = fallback_message.clone();
    let fallback_path = report_path.clone();
    let fallback_path_inner = report_path.clone();
    let zip_path = report_path.clone();
    let zip_incident = incident.clone();
    let zip_txt = crash_report::render_txt(&incident);

    let run = AssertUnwindSafe(move || {
        application()
            .with_assets(Assets::new(static_dir))
            .run(move |cx: &mut App| {
                crate::components::textarea::register_key_bindings(cx);
                if crash_report::dev_crash_trigger().as_deref() == Some("handler-fail") {
                    panic!("cubic crash test: handler panic");
                }
                if !load_fonts(cx) {
                    tracing::warn!("CrashHandler: continuando sin las fuentes empaquetadas");
                }
                // El reporte ya está en disco y este proceso no guarda estado:
                // salir directo al cerrar la única ventana, sin depender de
                // que el loop de GPUI se detenga tras el cierre.
                cx.on_window_closed(|cx, _| {
                    if cx.windows().is_empty() {
                        std::process::exit(0);
                    }
                })
                .detach();
                let bounds = Bounds::centered(None, size(px(680.0), px(480.0)), cx);
                let handler_report_path = report_path.clone();
                let open = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        window_min_size: Some(size(px(560.0), px(420.0))),
                        titlebar: Some(gpui::TitlebarOptions {
                            title: Some("CubicLauncher".into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    move |_window, cx| {
                        cx.new(|cx| {
                            CrashHandlerView::new(
                                cx,
                                tokens,
                                incident.clone(),
                                handler_report_path.clone(),
                                loop_count,
                            )
                        })
                    },
                );
                if let Some(zip_path) = &zip_path {
                    let zip_path = zip_path.clone();
                    cx.spawn(async move |_cx| {
                        let _ = crate::services::tasks::spawn_blocking(move || {
                            crash_report::ensure_zip(&zip_path, &zip_incident, &zip_txt);
                        })
                        .await;
                    })
                    .detach();
                }
                cx.spawn(async move |cx| {
                    if let Err(error) = open.await {
                        eprintln!("CrashHandler: no se pudo abrir la ventana: {error:#}");
                        let message = fallback_message_inner.clone();
                        let path = fallback_path_inner.clone();
                        cx.update(|_cx| {
                            fallback_dialog(&message, path.as_ref());
                            std::process::exit(0);
                        });
                    }
                })
                .detach();
                cx.activate(true);
            });
    });
    if catch_unwind(run).is_err() {
        fallback_dialog(&fallback_message, fallback_path.as_ref());
    }
}
