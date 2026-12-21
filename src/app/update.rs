use std::time::{SystemTime, UNIX_EPOCH};

use futures::StreamExt as _;
use gpui::Context;

use super::CubicApp;
use crate::views::settings::UpdateCardSnapshot;

impl CubicApp {
    fn update_status_key(&self) -> &'static str {
        if self.update_error.is_some() {
            "updater.status.error"
        } else if self.update_busy {
            "updater.status.downloading"
        } else if self.update_checking {
            "updater.status.checking"
        } else if self.update_available.is_some() {
            "updater.status.available"
        } else if self.update_checked_ok {
            "updater.status.updated"
        } else {
            "updater.status.idle"
        }
    }

    fn sync_update_card(&self, cx: &mut Context<Self>) {
        let doc = crate::services::tasks::settings_document();
        let channel = doc
            .get("update_channel")
            .and_then(serde_json::Value::as_str)
            .filter(|channel| *channel == "stable" || *channel == "prerelease")
            .unwrap_or("prerelease")
            .to_string();
        let progress_percent = match (self.update_progress, self.update_available.as_ref()) {
            (Some(downloaded), Some(info)) if info.asset.size > 0 => {
                Some((downloaded * 100 / info.asset.size).min(100))
            }
            _ => None,
        };
        let blocked = self.update_checking
            || self.update_busy
            || (self.update_error.is_some() && self.update_error != Some("check"));
        let snapshot = UpdateCardSnapshot {
            channel,
            status_key: self.update_status_key(),
            available_version: self
                .update_available
                .as_ref()
                .map(|info| info.version.clone()),
            progress_percent,
            last_checked: doc
                .get("update_last_check")
                .and_then(serde_json::Value::as_i64),
            error_check: self.update_error == Some("check"),
            actions_blocked: blocked,
            show_retry: self.update_available.is_some() || self.update_error.is_some(),
        };
        self.settings_view
            .update(cx, |view, cx| view.set_update_snapshot(snapshot, cx));
    }

    pub(super) fn check_for_updates(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.update_checking || self.update_busy {
            return;
        }
        if !force && self.update_available.is_some() {
            return;
        }
        let doc = crate::services::tasks::settings_document();
        if !force
            && !doc
                .get("auto_updates")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true)
        {
            return;
        }
        let channel = doc
            .get("update_channel")
            .and_then(serde_json::Value::as_str)
            .filter(|channel| *channel == "stable" || *channel == "prerelease")
            .unwrap_or("prerelease")
            .to_string();
        let last = doc
            .get("update_last_check")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        if !force && last != 0 && now.saturating_sub(last) < 24 * 3600 {
            return;
        }
        self.update_checking = true;
        self.update_error = None;
        self.sync_update_card(cx);
        // reqwest necesita el reactor de Tokio: el trabajo va al pool y el
        // executor de GPUI solo espera el resultado.
        let handle = crate::services::tasks::spawn(async move {
            crate::services::updates::check(env!("CARGO_PKG_VERSION"), &channel).await
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |app, cx| {
                app.update_checking = false;
                match result {
                    Ok(Ok(found)) => {
                        app.update_checked_ok = true;
                        crate::services::tasks::queue_setting(
                            "update_last_check".to_string(),
                            serde_json::json!(now),
                        );
                        if let Some(info) = found {
                            tracing::info!("update disponible: {}", info.version);
                            app.update_available = Some(info);
                            app.update_dismissed = false;
                        }
                    }
                    Ok(Err(error)) => {
                        tracing::warn!("No se pudo leer el manifiesto de updates: {error}");
                        app.update_error = Some("check");
                    }
                    Err(error) => {
                        tracing::warn!("No se pudo leer el manifiesto de updates: {error}");
                        app.update_error = Some("check");
                    }
                }
                app.sync_update_card(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn set_update_channel(&mut self, channel: String, cx: &mut Context<Self>) {
        crate::services::tasks::queue_setting(
            "update_channel".to_string(),
            serde_json::Value::String(channel),
        );
        self.update_available = None;
        self.update_checked_ok = false;
        self.update_error = None;
        self.update_dismissed = false;
        self.check_for_updates(true, cx);
    }

    pub(super) fn dismiss_update(&mut self, cx: &mut Context<Self>) {
        self.update_dismissed = true;
        cx.notify();
    }

    pub(super) fn install_update(&mut self, cx: &mut Context<Self>) {
        if self.update_busy {
            return;
        }
        let Some(info) = self.update_available.clone() else {
            return;
        };
        // Siempre explícito: se descarga y se abre el instalador; la app no se
        // reemplaza sola ni se cierra sin que el usuario lo vea.
        let download_and_open = cfg!(target_os = "windows")
            || (cfg!(target_os = "linux") && info.asset.kind == "appimage")
            || (cfg!(target_os = "linux") && info.asset.kind == "deb")
            || (cfg!(target_os = "linux") && info.asset.kind == "rpm");
        if !download_and_open {
            let _ = open::that(&info.asset.url);
            self.update_dismissed = true;
            cx.notify();
            return;
        }
        self.update_busy = true;
        self.update_progress = Some(0);
        self.update_error = None;
        self.sync_update_card(cx);
        cx.notify();
        let dest = crate::services::updates::download_destination(&info.asset);
        let url = info.asset.url.clone();
        let asset = info.asset.clone();
        cx.spawn(async move |this, cx| {
            let (tx, mut rx) = futures::channel::mpsc::unbounded::<u64>();
            let download_dest = dest.clone();
            let handle = crate::services::tasks::spawn(async move {
                crate::services::updates::download_asset(&url, &download_dest, tx).await
            });
            while let Some(downloaded) = rx.next().await {
                this.update(cx, |app, cx| {
                    app.update_progress = Some(downloaded);
                    app.sync_update_card(cx);
                    cx.notify();
                })
                .ok();
            }
            if !matches!(handle.await, Ok(Ok(()))) {
                tracing::warn!("falló la descarga del update");
                this.update(cx, |app, cx| {
                    app.update_busy = false;
                    app.update_progress = None;
                    app.update_error = Some("download");
                    app.sync_update_card(cx);
                    cx.notify();
                })
                .ok();
                return;
            }
            let asset_for_verify = asset.clone();
            let dest_for_verify = dest.clone();
            let verified = crate::services::tasks::spawn_blocking(move || {
                crate::services::updates::verify_asset(&dest_for_verify, &asset_for_verify)
            })
            .await;
            if !matches!(verified, Ok(Ok(()))) {
                tracing::warn!("la firma del update no validó; no se instala");
                this.update(cx, |app, cx| {
                    app.update_busy = false;
                    app.update_progress = None;
                    app.update_error = Some("install");
                    app.sync_update_card(cx);
                    cx.notify();
                })
                .ok();
                return;
            }
            this.update(cx, |app, cx| {
                app.update_busy = false;
                app.update_progress = None;
                #[cfg(target_os = "windows")]
                {
                    if std::process::Command::new(&dest).spawn().is_err() {
                        tracing::warn!("no se pudo abrir el instalador descargado");
                        app.update_error = Some("install");
                        app.update_dismissed = true;
                    }
                }
                #[cfg(target_os = "linux")]
                {
                    if info.asset.kind == "appimage" {
                        match crate::services::updates::install_appimage(&dest) {
                            Ok(path) => {
                                let args: Vec<String> = std::env::args().skip(1).collect();
                                let _ = std::process::Command::new(&path).args(&args).spawn();
                                cx.quit();
                            }
                            Err(error) => {
                                tracing::warn!("no se pudo reemplazar el AppImage: {error}");
                                app.update_error = Some("install");
                                app.update_dismissed = true;
                            }
                        }
                    } else {
                        let _ = std::process::Command::new("xdg-open").arg(&dest).spawn();
                        app.update_dismissed = true;
                    }
                }
                #[cfg(not(any(target_os = "windows", target_os = "linux")))]
                {
                    let _ = open::that(&asset.url);
                    app.update_dismissed = true;
                }
                app.sync_update_card(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
