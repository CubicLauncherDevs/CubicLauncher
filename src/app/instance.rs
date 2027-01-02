use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{AppContext, Context, Entity, Window};

use crate::components::input::TextInput;

use super::sort_instances;
use super::{CubicApp, PendingInstance};
use crate::components::drawer::DrawerDirection;
use crate::layouts::View;
use crate::layouts::sidebar;
use crate::services::instances::{Instance, load_saved_settings, save_sidebar_prefs};
use crate::services::launch::{LaunchEvent, LaunchStatus, start_launch};
use crate::services::modpack_update;

pub(crate) struct MrpackExportState {
    pub(crate) uuid: String,
    pub(crate) input: Option<crate::services::mrpack_export::ExportInput>,
    pub(crate) name_input: Entity<TextInput>,
    pub(crate) version_input: Entity<TextInput>,
    pub(crate) summary_input: Entity<TextInput>,
    pub(crate) author_input: Entity<TextInput>,
    pub(crate) preview: Option<crate::services::mrpack_export::ExportPreview>,
    pub(crate) selected: HashSet<String>,
    pub(crate) loading: bool,
    pub(crate) working: bool,
    pub(crate) error: Option<String>,
    pub(crate) done: Option<String>,
}

pub(crate) struct ShortcutModalState {
    pub(crate) uuid: String,
    pub(crate) name: String,
    pub(crate) icon_path: Option<PathBuf>,
    pub(crate) desktop: bool,
    pub(crate) applications: bool,
    pub(crate) existing: Vec<crate::services::shortcut::ShortcutEntry>,
    pub(crate) loading: bool,
    pub(crate) working: bool,
    pub(crate) error: Option<String>,
}

impl CubicApp {
    pub(super) fn clear_instance_hover(&mut self) {
        self.instance_nav_hovered = false;
        self.instance_status_hovered = false;
        self.instance_action_hovered = None;
        self.instance_play_hovered = false;
        self.instance_play_pressed = false;
    }

    pub(super) fn select(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        tracing::info!("vista {:?}", self.view);
        self.clear_instance_hover();
        cx.notify();
    }

    pub(super) fn persist_sidebar(&self) {
        save_sidebar_prefs(&self.sidebar.prefs());
    }

    pub(super) fn toggle_instance_pin(
        &mut self,
        uuid: String,
        pinned: bool,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn refresh_instances(&mut self, cx: &mut Context<Self>) {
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
                    app.hovered_instance_bounds = None;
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

    pub(super) fn open_context_menu(
        &mut self,
        uuid: String,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
        }
    }

    pub(super) fn open_instance_folder_by_uuid(&mut self, uuid: String) {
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

    pub(super) fn export_instance_by_uuid(&mut self, uuid: String, cx: &mut Context<Self>) {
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

    pub(super) fn open_mrpack_export(&mut self, uuid: String, cx: &mut Context<Self>) {
        let Some(instance) = self
            .instances
            .iter()
            .find(|inst| inst.uuid == uuid)
            .cloned()
        else {
            return;
        };
        let tokens = self.tokens;
        let name_input = cx.new(|cx| {
            TextInput::new(
                cx,
                tokens,
                "mrpack-name",
                "Nombre del modpack",
                instance.name.clone(),
            )
        });
        let version_input =
            cx.new(|cx| TextInput::new(cx, tokens, "mrpack-version", "1.0.0", "1.0.0"));
        let summary_input =
            cx.new(|cx| TextInput::new(cx, tokens, "mrpack-summary", "Resumen (opcional)", ""));
        let author_input =
            cx.new(|cx| TextInput::new(cx, tokens, "mrpack-author", "Autor (opcional)", ""));
        let (input, prepare_error) = match crate::services::mrpack_export::prepare_export(&instance)
        {
            Ok(input) => (Some(input), None),
            Err(error) => (None, Some(error)),
        };
        self.mrpack_export = Some(MrpackExportState {
            uuid: uuid.clone(),
            input,
            name_input,
            version_input,
            summary_input,
            author_input,
            preview: None,
            selected: HashSet::new(),
            loading: prepare_error.is_none(),
            working: false,
            error: prepare_error,
            done: None,
        });
        cx.notify();
        let Some(input) = self.mrpack_export.as_ref().and_then(|s| s.input.clone()) else {
            return;
        };
        let handle = crate::services::tasks::spawn_blocking(move || {
            crate::services::mrpack_export::preview(&input)
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                let Some(state) = app.mrpack_export.as_mut() else {
                    return;
                };
                if state.uuid != uuid {
                    return;
                }
                state.loading = false;
                match result {
                    Ok(preview) => {
                        state.selected = preview
                            .entries
                            .iter()
                            .filter(|entry| !entry.is_dir && entry.default_selected)
                            .map(|entry| entry.path.clone())
                            .collect();
                        state.name_input.update(cx, |input, cx| {
                            input.set_value(preview.name.clone(), cx);
                        });
                        state.version_input.update(cx, |input, cx| {
                            input.set_value(preview.version_id.clone(), cx);
                        });
                        state.author_input.update(cx, |input, cx| {
                            input.set_value(preview.author.clone(), cx);
                        });
                        state.preview = Some(preview);
                    }
                    Err(error) => state.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn close_mrpack_export(&mut self, cx: &mut Context<Self>) {
        if self
            .mrpack_export
            .as_ref()
            .is_some_and(|state| state.working)
        {
            return;
        }
        self.mrpack_export = None;
        cx.notify();
    }

    pub(super) fn toggle_mrpack_entry(
        &mut self,
        path: String,
        checked: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.mrpack_export.as_mut() else {
            return;
        };
        if checked {
            state.selected.insert(path);
        } else {
            state.selected.remove(&path);
        }
        cx.notify();
    }

    pub(super) fn toggle_mrpack_dir(
        &mut self,
        path: String,
        checked: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.mrpack_export.as_mut() else {
            return;
        };
        let Some(preview) = state.preview.as_ref() else {
            return;
        };
        let prefix = format!("{path}/");
        for entry in preview
            .entries
            .iter()
            .filter(|entry| !entry.is_dir && entry.path.starts_with(&prefix))
        {
            if checked {
                state.selected.insert(entry.path.clone());
            } else {
                state.selected.remove(&entry.path);
            }
        }
        cx.notify();
    }

    pub(super) fn reset_mrpack_selection(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.mrpack_export.as_mut() else {
            return;
        };
        let Some(preview) = state.preview.as_ref() else {
            return;
        };
        state.selected = preview
            .entries
            .iter()
            .filter(|entry| !entry.is_dir && entry.default_selected)
            .map(|entry| entry.path.clone())
            .collect();
        cx.notify();
    }

    pub(super) fn set_all_mrpack_selection(&mut self, checked: bool, cx: &mut Context<Self>) {
        let Some(state) = self.mrpack_export.as_mut() else {
            return;
        };
        let Some(preview) = state.preview.as_ref() else {
            return;
        };
        state.selected = if checked {
            preview
                .entries
                .iter()
                .filter(|entry| !entry.is_dir)
                .map(|entry| entry.path.clone())
                .collect()
        } else {
            HashSet::new()
        };
        cx.notify();
    }

    pub(super) fn confirm_mrpack_export(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.mrpack_export.as_mut() else {
            return;
        };
        if state.working || state.loading {
            return;
        }
        let Some(input) = state.input.clone() else {
            return;
        };
        let request = crate::services::mrpack_export::ExportRequest {
            name: state.name_input.read(cx).value().to_string(),
            version_id: state.version_input.read(cx).value().to_string(),
            summary: state.summary_input.read(cx).value().to_string(),
            author: state.author_input.read(cx).value().to_string(),
            selected_paths: state.selected.iter().cloned().collect(),
        };
        let default_name = request.name.trim().to_string();
        state.working = true;
        state.error = None;
        state.done = None;
        cx.notify();
        let uuid = state.uuid.clone();
        let prepare = crate::services::tasks::spawn_blocking(move || {
            let destination = rfd::FileDialog::new()
                .set_file_name(format!(
                    "{}.mrpack",
                    if default_name.is_empty() {
                        "modpack"
                    } else {
                        default_name.as_str()
                    }
                ))
                .add_filter("Modrinth Pack", &["mrpack"])
                .save_file();
            let Some(destination) = destination else {
                return Ok::<Option<crate::services::mrpack_export::Snapshot>, String>(None);
            };
            crate::services::mrpack_export::snapshot(&input, request, &destination).map(Some)
        });
        cx.spawn(async move |this, cx| {
            let prepared = prepare.await.unwrap_or_else(|error| Err(error.to_string()));
            let snapshot = match prepared {
                Ok(Some(snapshot)) => snapshot,
                Ok(None) => {
                    this.update(cx, |app, cx| {
                        if let Some(state) = app.mrpack_export.as_mut()
                            && state.uuid == uuid
                        {
                            state.working = false;
                            cx.notify();
                        }
                    })
                    .ok();
                    return;
                }
                Err(message) => {
                    this.update(cx, |app, cx| {
                        if let Some(state) = app.mrpack_export.as_mut()
                            && state.uuid == uuid
                        {
                            state.working = false;
                            state.error = Some(message);
                            cx.notify();
                        }
                    })
                    .ok();
                    return;
                }
            };
            // resolve_downloads usa reqwest: corre en el runtime de workers
            // y devuelve el snapshot para seguir con la escritura.
            let snapshot = snapshot;
            let resolved = crate::services::tasks::spawn(async move {
                let mut snapshot = snapshot;
                let _ = crate::services::mrpack_export::resolve_downloads(&mut snapshot).await;
                snapshot
            })
            .await;
            let snapshot = match resolved {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    this.update(cx, |app, cx| {
                        if let Some(state) = app.mrpack_export.as_mut()
                            && state.uuid == uuid
                        {
                            state.working = false;
                            state.error = Some(error.to_string());
                            cx.notify();
                        }
                    })
                    .ok();
                    return;
                }
            };
            let written = crate::services::tasks::spawn_blocking(move || {
                crate::services::mrpack_export::write_archive(snapshot)
            })
            .await;
            this.update(cx, |app, cx| {
                let Some(state) = app.mrpack_export.as_mut() else {
                    return;
                };
                if state.uuid != uuid {
                    return;
                }
                state.working = false;
                match written {
                    Ok(Ok(path)) => {
                        state.done = Some(format!("Exportado a {}", path.display()));
                    }
                    Ok(Err(error)) => state.error = Some(error),
                    Err(error) => state.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn open_shortcut_modal(&mut self, uuid: String, cx: &mut Context<Self>) {
        let Some(instance) = self
            .instances
            .iter()
            .find(|inst| inst.uuid == uuid)
            .cloned()
        else {
            return;
        };
        let icon_path = match &instance.icon {
            Some(crate::services::instances::InstanceIcon::File(path)) => Some(path.clone()),
            _ => None,
        };
        self.shortcut_modal = Some(ShortcutModalState {
            uuid: uuid.clone(),
            name: instance.name.clone(),
            icon_path,
            desktop: true,
            applications: true,
            existing: Vec::new(),
            loading: true,
            working: false,
            error: None,
        });
        cx.notify();
        let uuid_job = uuid.clone();
        let handle = crate::services::tasks::spawn_blocking(move || {
            crate::services::shortcut::list_instance_shortcuts(&uuid_job)
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                let Some(state) = app.shortcut_modal.as_mut() else {
                    return;
                };
                if state.uuid != uuid {
                    return;
                }
                state.loading = false;
                match result {
                    Ok(entries) => state.existing = entries,
                    Err(error) => state.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn close_shortcut_modal(&mut self, cx: &mut Context<Self>) {
        if self
            .shortcut_modal
            .as_ref()
            .is_some_and(|state| state.working)
        {
            return;
        }
        self.shortcut_modal = None;
        cx.notify();
    }

    pub(super) fn set_shortcut_desktop(&mut self, checked: bool, cx: &mut Context<Self>) {
        if let Some(state) = self.shortcut_modal.as_mut() {
            state.desktop = checked;
            cx.notify();
        }
    }

    pub(super) fn set_shortcut_applications(&mut self, checked: bool, cx: &mut Context<Self>) {
        if let Some(state) = self.shortcut_modal.as_mut() {
            state.applications = checked;
            cx.notify();
        }
    }

    pub(super) fn create_shortcut(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.shortcut_modal.as_mut() else {
            return;
        };
        if state.working || state.loading {
            return;
        }
        let mut targets = Vec::new();
        if state.desktop {
            targets.push(crate::services::shortcut::ShortcutTarget::Desktop);
        }
        if state.applications {
            targets.push(crate::services::shortcut::ShortcutTarget::Applications);
        }
        if targets.is_empty() {
            state.error = Some("seleccioná al menos un destino".to_string());
            cx.notify();
            return;
        }
        let uuid = state.uuid.clone();
        let name = state.name.clone();
        let icon_path = state.icon_path.clone();
        state.working = true;
        state.error = None;
        cx.notify();
        let uuid_job = uuid.clone();
        let job = crate::services::tasks::spawn_blocking(move || {
            let icon = icon_path
                .as_deref()
                .and_then(|path| std::fs::read(path).ok());
            crate::services::shortcut::create_instance_shortcuts(
                &name,
                &uuid_job,
                icon.as_deref(),
                &targets,
            )?;
            crate::services::shortcut::list_instance_shortcuts(&uuid_job)
        });
        cx.spawn(async move |this, cx| {
            let result = job.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                let Some(state) = app.shortcut_modal.as_mut() else {
                    return;
                };
                if state.uuid != uuid {
                    return;
                }
                state.working = false;
                match result {
                    Ok(entries) => state.existing = entries,
                    Err(error) => state.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn delete_shortcut_entry(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(state) = self.shortcut_modal.as_mut() else {
            return;
        };
        if state.working {
            return;
        }
        let uuid = state.uuid.clone();
        state.working = true;
        state.error = None;
        cx.notify();
        let uuid_job = uuid.clone();
        let job = crate::services::tasks::spawn_blocking(move || {
            crate::services::shortcut::delete_instance_shortcut(&uuid_job, &path)?;
            crate::services::shortcut::list_instance_shortcuts(&uuid_job)
        });
        cx.spawn(async move |this, cx| {
            let result = job.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |app, cx| {
                let Some(state) = app.shortcut_modal.as_mut() else {
                    return;
                };
                if state.uuid != uuid {
                    return;
                }
                state.working = false;
                match result {
                    Ok(entries) => state.existing = entries,
                    Err(error) => state.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn update_instance_in_state(&mut self, updated: Instance, cx: &mut Context<Self>) {
        let old_index = self
            .instances
            .iter()
            .position(|instance| instance.uuid == updated.uuid);
        if let Some(index) = old_index {
            let old_icon =
                super::instance_editor::instance_icon_string(self.instances[index].icon.as_ref());
            let new_icon = super::instance_editor::instance_icon_string(updated.icon.as_ref());
            if old_icon.as_deref() != new_icon.as_deref()
                && let Some(old_icon) = old_icon
            {
                Self::remove_instance_icon_asset(cx, &old_icon);
            }
            self.instances[index] = updated;
        } else {
            self.instances.push(updated);
        }
        sort_instances(&mut self.instances);
        cx.notify();
    }

    fn remove_instance_icon_asset(cx: &mut Context<Self>, icon: &str) {
        // La asset cache de GPUI no evicta sola: sin esto, el icono viejo
        // queda retenido aunque la instancia ya no lo use.
        cx.remove_asset::<gpui::ImageAssetLoader>(&gpui::Resource::Embedded(icon.into()));
    }

    pub(super) fn flush_playtime(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn start_playtime_ticker(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn finish_playtime_session(&mut self, cx: &mut Context<Self>) {
        self.flush_playtime(cx);
        self.session_uuid = None;
        self.session_started = None;
        self.session_ticker_running = false;
    }

    pub(super) fn selected_instance_info(&self) -> Option<(String, String)> {
        let uuid = self.selected_instance.as_deref()?;
        let instance = self.instances.iter().find(|inst| inst.uuid == uuid)?;
        Some((instance.uuid.clone(), instance.path.clone()))
    }

    pub(super) fn select_instance(&mut self, uuid: String, cx: &mut Context<Self>) {
        let pending = if self.selected_instance.as_deref() == Some(uuid.as_str()) {
            PendingInstance::Deselect
        } else {
            PendingInstance::Select(uuid)
        };
        if self.selected_instance.is_none() {
            let selection = match pending {
                PendingInstance::Select(uuid) => Some(uuid),
                PendingInstance::Deselect => None,
            };
            self.apply_instance_selection(selection, cx);
            return;
        }
        self.clear_instance_hover();
        self.pending_instance = Some(pending);
        if self.instance_view_fading_out {
            cx.notify();
            return;
        }
        self.instance_view_fading_out = true;
        self.instance_view_fade = self.instance_view_fade.wrapping_add(1);
        let token = self.instance_view_fade;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(160))
                .await;
            this.update(cx, |app, cx| {
                if app.instance_view_fade != token {
                    return;
                }
                app.instance_view_fading_out = false;
                match app.pending_instance.take() {
                    Some(PendingInstance::Select(uuid)) => {
                        app.apply_instance_selection(Some(uuid), cx);
                    }
                    Some(PendingInstance::Deselect) => {
                        app.apply_instance_selection(None, cx);
                    }
                    None => {
                        app.instance_view_fade = app.instance_view_fade.wrapping_add(1);
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn apply_instance_selection(&mut self, selection: Option<String>, cx: &mut Context<Self>) {
        if self.session_started.is_some() {
            self.finish_playtime_session(cx);
        }
        self.leave_market(cx);
        self.profile_view = None;
        if let Some(preview) = self.modpack_preview.take()
            && let Some((old_uuid, _)) = self.selected_instance_info()
        {
            let _ = modpack_update::cancel(&old_uuid, &preview.token);
        }
        self.selected_instance = selection;
        self.instance_view_fade = self.instance_view_fade.wrapping_add(1);
        self.clear_instance_hover();
        self.launch_state = LaunchStatus::Idle;
        self.kill_tx = None;
        self.last_log = None;
        self.instance_section = "detalles".to_string();
        self.section_entries.clear();
        self.section_loading = false;
        self.section_error = None;
        self.screenshot_viewer = None;
        self.screenshot_generation = self.screenshot_generation.wrapping_add(1);
        if self.selected_instance.is_some() {
            self.modpack_update_open = false;
            self.load_modpack(cx);
        } else {
            self.clear_modpack_state();
        }
        cx.notify();
    }

    pub(super) fn select_instance_section(&mut self, section: String, cx: &mut Context<Self>) {
        tracing::info!(
            "sección {section} · {}MB",
            crate::services::system::process_memory_mb()
        );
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
        self.screenshot_viewer = None;
        self.screenshot_generation = self.screenshot_generation.wrapping_add(1);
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

    pub(super) fn open_screenshot(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(path) = self
            .selected_instance
            .as_deref()
            .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
            .map(|inst| inst.path.clone())
        else {
            return;
        };
        self.screenshot_generation = self.screenshot_generation.wrapping_add(1);
        let generation = self.screenshot_generation;
        self.screenshot_viewer = Some(crate::views::instance_view::ScreenshotViewer {
            name: name.clone(),
            image: None,
            error: false,
        });
        let handle = crate::services::tasks::spawn_blocking(move || {
            crate::services::instances::load_screenshot(&path, &name)
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            let _ = this.update(cx, |app, cx| {
                if app.screenshot_generation != generation {
                    return;
                }
                if let Some(viewer) = &mut app.screenshot_viewer {
                    match result {
                        Ok(image) => viewer.image = Some(image),
                        Err(_) => viewer.error = true,
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn close_screenshot(&mut self, cx: &mut Context<Self>) {
        self.screenshot_generation = self.screenshot_generation.wrapping_add(1);
        self.screenshot_viewer = None;
        cx.notify();
    }

    pub(super) fn sync_servers_runtime(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn launch_selected(&mut self, server: Option<String>, cx: &mut Context<Self>) {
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
                self.begin_launch(instance, server, cx);
            }
        }
    }

    pub(super) fn begin_launch(
        &mut self,
        instance: Instance,
        server: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.launch_server = server.clone();
        self.launch_presence =
            Some(crate::services::discord_presence::InstancePresence::from_instance(&instance));
        let saved = load_saved_settings();
        self.launch_hide_on_launch = saved.get("hide_on_launch").copied().unwrap_or(false);
        self.launch_open_console_on_launch = saved
            .get("open_console_on_launch")
            .copied()
            .unwrap_or(false);
        self.launch_hidden = false;
        self.launch_hide_generation = self.launch_hide_generation.wrapping_add(1);
        let instance_uuid = instance.uuid.clone();
        let base_playtime = instance.playtime_seconds;
        match start_launch(instance.name, PathBuf::from(instance.path), server) {
            Ok(handle) => {
                // Nueva sesión: se descarta el ring anterior al lanzar, no al
                // salir, para conservar el log de un crash hasta este momento.
                crate::services::logs::clear(&instance_uuid);
                if let Some(view) = self.log_windows.get(&instance_uuid).cloned() {
                    view.update(cx, |view, _window, cx| view.clear_logs(cx))
                        .ok();
                }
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
                self.launch_presence = None;
                self.launch_hide_on_launch = false;
                self.launch_open_console_on_launch = false;
                self.launch_state = LaunchStatus::Error(error);
                self.sync_servers_runtime(cx);
                cx.notify();
            }
        }
    }

    fn stop_launch_presence(&mut self) {
        if let Some(presence) = self.launch_presence.take() {
            crate::services::discord_presence::on_instance_stop(&presence.name);
        }
    }

    fn hide_launcher_window(&mut self, cx: &mut Context<Self>) {
        if self.launch_hidden {
            return;
        }
        self.launch_hidden = true;
        let handle = self.window_handle;
        let _ = cx.update_window(handle, |_, window, _| {
            window.minimize_window();
        });
        cx.notify();
    }

    fn restore_launcher_window(&mut self, cx: &mut Context<Self>) {
        self.launch_hide_generation = self.launch_hide_generation.wrapping_add(1);
        self.launch_hide_on_launch = false;
        self.launch_open_console_on_launch = false;
        if self.launch_hidden {
            self.launch_hidden = false;
            let handle = self.window_handle;
            let _ = cx.update_window(handle, |_, window, _| {
                window.activate_window();
            });
        }
    }

    pub(super) fn launch_instance_by_uuid(
        &mut self,
        uuid: &str,
        server: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.launch_state,
            LaunchStatus::Starting | LaunchStatus::Started
        ) {
            return;
        }
        let Some(instance) = self
            .instances
            .iter()
            .find(|instance| instance.uuid == uuid)
            .cloned()
        else {
            return;
        };
        self.begin_launch(instance, server, cx);
    }

    pub(super) fn dismiss_java_prompt(&mut self, cx: &mut Context<Self>) {
        self.java_prompt = None;
        cx.notify();
    }

    pub(super) fn install_prompt_java(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = self.java_prompt.take() else {
            return;
        };
        cx.notify();
        let version = prompt.version;
        let instance_uuid = prompt.instance_uuid;
        let server = prompt.server_address;
        let document = crate::services::instances::load_settings_document();
        let vendor = document
            .get(format!("jre{version}_vendor"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("auto")
            .to_string();
        let handle = crate::services::tasks::spawn(async move {
            let preferred = (vendor != "auto").then_some(vendor);
            let result = crate::services::java::install(version, preferred).await;
            if result.is_ok() {
                let key = format!("jre{version}_managed");
                let _ = crate::services::tasks::spawn_blocking(move || {
                    let _ =
                        crate::services::tasks::write_setting_now(&key, serde_json::json!(true));
                })
                .await;
            }
            result
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            match result {
                Ok(()) => {
                    this.update(cx, |app, cx| {
                        app.launch_instance_by_uuid(&instance_uuid, server, cx);
                    })
                    .ok();
                }
                Err(error) => {
                    eprintln!("No se pudo instalar Java {version}: {error}");
                }
            }
        })
        .detach();
    }

    pub(super) fn play_or_kill(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer.open {
            return;
        }
        self.settings_view.update(cx, |view, cx| view.on_open(cx));
        // Ancho fijo para que las grillas de RAM, opciones y almacenamiento no se aplasten.
        self.drawer.width = 440.0;
        self.drawer.open_drawer(DrawerDirection::Right, false);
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

    pub(super) fn open_delete_modal(&mut self, uuid: String, cx: &mut Context<Self>) {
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
        tracing::info!(
            "modal borrar instancia {} · {}MB",
            instance.name,
            crate::services::system::process_memory_mb()
        );
        cx.notify();
    }

    pub(super) fn close_delete_modal(&mut self, cx: &mut Context<Self>) {
        if self.delete_busy {
            return;
        }
        self.delete_target = None;
        self.delete_error = None;
        cx.notify();
    }

    pub(super) fn confirm_delete_instance(&mut self, cx: &mut Context<Self>) {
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
                        if let Some(icon) = app
                            .instances
                            .iter()
                            .find(|instance| instance.uuid == uuid)
                            .and_then(|instance| {
                                super::instance_editor::instance_icon_string(instance.icon.as_ref())
                            })
                        {
                            Self::remove_instance_icon_asset(cx, &icon);
                        }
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

    pub(super) fn on_launch_event(&mut self, event: LaunchEvent, cx: &mut Context<Self>) {
        match event {
            LaunchEvent::Started => {
                self.launch_state = LaunchStatus::Started;
                if self.session_uuid.is_some() && self.session_started.is_none() {
                    self.session_started = Some(Instant::now());
                    self.start_playtime_ticker(cx);
                }
                if self.launch_open_console_on_launch {
                    self.launch_open_console_on_launch = false;
                    if let Some(uuid) = self.session_uuid.clone()
                        && let Some(instance) = self
                            .instances
                            .iter()
                            .find(|inst| inst.uuid == uuid)
                            .cloned()
                    {
                        self.open_log_window_for(uuid, instance.name.clone(), cx);
                    }
                }
                if let Some(presence) = self.launch_presence.clone() {
                    crate::services::discord_presence::on_instance_start(presence);
                }
                if self.launch_hide_on_launch && !self.launch_hidden {
                    self.launch_hide_generation = self.launch_hide_generation.wrapping_add(1);
                    let generation = self.launch_hide_generation;
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(2000))
                            .await;
                        this.update(cx, |app, cx| {
                            if app.launch_hide_generation == generation
                                && app.launch_hide_on_launch
                                && !app.launch_hidden
                                && matches!(app.launch_state, LaunchStatus::Started)
                            {
                                app.hide_launcher_window(cx);
                            }
                        })
                        .ok();
                    })
                    .detach();
                }
            }
            LaunchEvent::Exited => {
                self.finish_playtime_session(cx);
                self.launch_state = LaunchStatus::Idle;
                self.kill_tx = None;
                self.last_log = None;
                self.launch_server = None;
                self.stop_launch_presence();
                self.restore_launcher_window(cx);
            }
            LaunchEvent::Failed(message) => {
                eprintln!("[launch error] {message}");
                // Token Yggdrasil vencido: el remedio es re-loguear, no hay
                // crash del juego que mostrar.
                let auth_error = crate::services::launch::is_yggdrasil_auth_error(&message);
                // Se captura antes de cerrar la sesión: finish_playtime_session
                // borra session_uuid y sin eso no hay ventana de crash.
                let crashed_uuid = self.session_uuid.clone();
                self.finish_playtime_session(cx);
                self.launch_state = LaunchStatus::Error(message);
                self.kill_tx = None;
                self.last_log = None;
                self.launch_server = None;
                self.stop_launch_presence();
                self.restore_launcher_window(cx);
                if auth_error {
                    self.prompt_yggdrasil_relogin(cx);
                } else if let Some(uuid) = crashed_uuid
                    && let Some(instance) = self
                        .instances
                        .iter()
                        .find(|instance| instance.uuid == uuid)
                        .cloned()
                {
                    self.open_log_window_for(uuid, instance.name.clone(), cx);
                }
            }
            LaunchEvent::JavaMissing { version } => {
                let instance_uuid = self
                    .session_uuid
                    .clone()
                    .or_else(|| self.selected_instance.clone())
                    .unwrap_or_default();
                self.finish_playtime_session(cx);
                self.launch_state = LaunchStatus::Idle;
                self.kill_tx = None;
                self.last_log = None;
                self.stop_launch_presence();
                self.restore_launcher_window(cx);
                self.java_prompt = Some(crate::views::java_prompt::JavaPromptState {
                    version,
                    instance_uuid,
                    server_address: self.launch_server.take(),
                });
                tracing::info!(
                    "modal java requerido · {}MB",
                    crate::services::system::process_memory_mb()
                );
            }
            LaunchEvent::Log { line } => {
                self.record_log_line(&line, cx);
                if self.launch_hide_on_launch
                    && !self.launch_hidden
                    && line.to_ascii_lowercase().contains("setting user")
                {
                    self.hide_launcher_window(cx);
                }
                self.last_log = Some(line);
            }
        }
        self.sync_servers_runtime(cx);
        cx.notify();
    }
}
