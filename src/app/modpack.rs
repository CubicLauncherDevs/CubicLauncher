use std::path::Path;

use gpui::Context;

use super::CubicApp;
use crate::services::launch::LaunchStatus;
use crate::services::modpack;
use crate::services::modpack_update;

impl CubicApp {
    pub(super) fn modpack_busy(&self) -> bool {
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

    pub(super) fn clear_modpack_state(&mut self) {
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

    pub(super) fn load_modpack(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn toggle_modpack_lock(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn restore_modpack_inventory(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn open_modpack_update(&mut self, cx: &mut Context<Self>) {
        let Some(pack) = self.modpack_pack.clone() else {
            return;
        };
        if self.modpack_changing || self.modpack_busy() {
            return;
        }
        self.modpack_update_open = true;
        tracing::info!(
            "modal actualizar modpack {} · {}MB",
            pack.name,
            crate::services::system::process_memory_mb()
        );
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

    pub(super) fn clear_modpack_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(preview) = self.modpack_preview.take()
            && let Some((uuid, _)) = self.selected_instance_info()
        {
            let _ = modpack_update::cancel(&uuid, &preview.token);
        }
        self.modpack_resolutions.clear();
        self.modpack_update_error = None;
        cx.notify();
    }

    pub(super) fn close_modpack_update(&mut self, cx: &mut Context<Self>) {
        if self.modpack_working {
            return;
        }
        self.clear_modpack_preview(cx);
        self.modpack_update_open = false;
        cx.notify();
    }

    pub(super) fn load_modpack_versions(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn set_modpack_source(&mut self, remote: bool, cx: &mut Context<Self>) {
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

    pub(super) fn select_modpack_version(&mut self, id: String, cx: &mut Context<Self>) {
        self.modpack_version_id = Some(id);
        self.clear_modpack_preview(cx);
        cx.notify();
    }

    pub(super) fn choose_modpack_update_file(&mut self, cx: &mut Context<Self>) {
        if self.modpack_working {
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

    pub(super) fn prepare_modpack_update(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn resolve_modpack_conflict(
        &mut self,
        path: String,
        resolution: String,
        cx: &mut Context<Self>,
    ) {
        self.modpack_resolutions.insert(path, resolution);
        cx.notify();
    }

    pub(super) fn apply_modpack_update(&mut self, cx: &mut Context<Self>) {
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
}
