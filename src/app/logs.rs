use gpui::{AppContext, Bounds, Context, WindowBounds, WindowOptions, px, size};

use super::CubicApp;
use crate::views::log_window::LogWindowView;

impl CubicApp {
    pub(super) fn record_log_line(&mut self, line: &str, cx: &mut Context<Self>) {
        let Some(uuid) = self.session_uuid.clone() else {
            return;
        };
        let username = self.user.username.clone();
        let entry = crate::services::logs::push_line(&uuid, line, Some(&username));
        if let Some(handle) = self.log_windows.get(&uuid).cloned() {
            handle
                .update(cx, |view, _window, cx| view.append_lines(vec![entry], cx))
                .ok();
        }
    }

    pub(super) fn open_log_window(&mut self, cx: &mut Context<Self>) {
        let Some(uuid) = self.selected_instance.clone() else {
            return;
        };
        let Some(instance) = self
            .instances
            .iter()
            .find(|instance| instance.uuid == uuid)
            .cloned()
        else {
            return;
        };
        self.open_log_window_for(
            uuid,
            instance.name.clone(),
            std::path::PathBuf::from(instance.path.clone()),
            false,
            cx,
        );
    }

    pub(super) fn open_log_window_for(
        &mut self,
        uuid: String,
        name: String,
        instance_dir: std::path::PathBuf,
        crash: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(handle) = self.log_windows.get(&uuid).cloned() {
            let updated = handle.update(cx, |view, _window, cx| {
                if crash {
                    view.show_crash_analysis(cx);
                } else {
                    cx.notify();
                }
            });
            if updated.is_ok() {
                return;
            }
        }
        self.log_windows.remove(&uuid);
        // Con sesión activa el ring es la fuente de verdad: si está vacío la
        // sesión recién empezó (o se limpió a mano) y el disco solo resucitaría
        // líneas de sesiones anteriores.
        let session_active = self.session_uuid.as_deref() == Some(uuid.as_str());
        let history_handle = crate::services::tasks::spawn_blocking({
            let uuid = uuid.clone();
            let name = name.clone();
            move || {
                let ring = crate::services::logs::snapshot(&uuid);
                if ring.is_empty() && !session_active {
                    crate::services::logs::history_from_disk(
                        &name,
                        crate::services::logs::history_limit(),
                    )
                } else {
                    ring
                }
            }
        });
        let tokens = self.tokens;
        let view_uuid = uuid.clone();
        let view_name = name.clone();
        let view_dir = instance_dir.clone();
        let title: gpui::SharedString = format!(
            "{} — {}",
            crate::services::i18n::t("instanceView.options.logs"),
            name
        )
        .into();
        let bounds = Bounds::centered(None, size(px(800.0), px(500.0)), cx);
        let open = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(400.0), px(300.0))),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(title),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |_window, cx| {
                cx.new(|cx| {
                    LogWindowView::new(
                        cx,
                        tokens,
                        view_uuid.clone(),
                        view_name.clone(),
                        view_dir.clone(),
                        crash,
                    )
                })
            },
        );
        cx.spawn(async move |this, cx| {
            let handle = match open.await {
                Ok(handle) => handle,
                Err(error) => {
                    tracing::warn!("no se pudo abrir la ventana de logs: {error}");
                    return;
                }
            };
            let history = history_handle.await.unwrap_or_default();
            this.update(cx, |app, _cx| {
                app.log_windows.insert(uuid.clone(), handle);
            })
            .ok();
            handle
                .update(cx, |view, _window, cx| view.set_lines(history, cx))
                .ok();
        })
        .detach();
    }
}
