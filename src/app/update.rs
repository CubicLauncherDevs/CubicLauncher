use std::time::{SystemTime, UNIX_EPOCH};

use futures::StreamExt as _;
use gpui::Context;

use super::CubicApp;

impl CubicApp {
    pub(super) fn check_for_updates(&self, cx: &mut Context<Self>) {
        if self.update_available.is_some() {
            return;
        }
        let settings = crate::services::tasks::settings_document();
        let channel = settings
            .get("update_channel")
            .and_then(serde_json::Value::as_str)
            .filter(|channel| *channel == "stable" || *channel == "prerelease")
            .unwrap_or("prerelease")
            .to_string();
        let last = settings
            .get("update_last_check")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        if last != 0 && now.saturating_sub(last) < 24 * 3600 {
            return;
        }
        crate::services::tasks::queue_setting(
            "update_last_check".to_string(),
            serde_json::json!(now),
        );
        // reqwest y tokio::fs necesitan el reactor de Tokio: el trabajo va al
        // pool y el executor de GPUI solo espera el resultado.
        let handle = crate::services::tasks::spawn(async move {
            crate::services::updates::check(env!("CARGO_PKG_VERSION"), &channel).await
        });
        cx.spawn(async move |this, cx| {
            let found = handle.await.ok().flatten();
            this.update(cx, |app, cx| {
                if let Some(info) = found {
                    tracing::info!("update disponible: {}", info.version);
                    app.update_available = Some(info);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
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
                    cx.notify();
                })
                .ok();
            }
            let reset_busy = |this: &gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                this.update(cx, |app, cx| {
                    app.update_busy = false;
                    app.update_progress = None;
                    cx.notify();
                })
                .ok();
            };
            if !matches!(handle.await, Ok(Ok(()))) {
                tracing::warn!("falló la descarga del update");
                reset_busy(&this, cx);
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
                reset_busy(&this, cx);
                return;
            }
            this.update(cx, |app, cx| {
                app.update_busy = false;
                app.update_progress = None;
                #[cfg(target_os = "windows")]
                {
                    if std::process::Command::new(&dest).spawn().is_err() {
                        tracing::warn!("no se pudo abrir el instalador descargado");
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
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
