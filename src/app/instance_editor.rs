use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, Entity, MouseDownEvent, Window};

use crate::components::drawer::{DrawerDirection, DrawerHandlers, render as render_drawer};
use crate::components::input::TextInput;
use crate::components::select::{Select, SelectOption};
use crate::components::textarea::TextArea;
use crate::services::instances::{InstOverrides, Instance, RamOverrides};
use crate::services::launch::LaunchStatus;
use crate::services::minecraft_jar::{self, JarAction, MinecraftJarConfig};
use crate::services::options_profiles::{self, OptionsProfile};
use crate::services::versions;

use super::CubicApp;
use crate::callbacks::*;

type InstanceEditorPayload = (
    String,
    String,
    String,
    String,
    Option<String>,
    Option<InstOverrides>,
);

pub(super) struct InstanceEditorState {
    pub(super) uuid: String,
    pub(super) path: String,
    pub(super) name_input: Entity<TextInput>,
    pub(super) selected_icon: Option<String>,
    pub(super) loader: String,
    pub(super) mc_version: String,
    pub(super) loader_version: String,
    pub(super) mc_select: Entity<Select>,
    pub(super) loader_select: Entity<Select>,
    pub(super) mc_versions: Vec<String>,
    pub(super) loader_versions: Vec<String>,
    pub(super) mc_versions_loading: bool,
    pub(super) loader_versions_loading: bool,
    pub(super) versions_error: Option<String>,
    pub(super) versions_gen: u64,
    pub(super) loader_versions_gen: u64,
    pub(super) repairing: bool,
    pub(super) use_overrides: bool,
    pub(super) java_select: Entity<Select>,
    pub(super) java_version: String,
    pub(super) jvm_args: Entity<TextArea>,
    pub(super) min_mem: Entity<TextInput>,
    pub(super) max_mem: Entity<TextInput>,
    pub(super) min_mem_value: f32,
    pub(super) max_mem_value: f32,
    pub(super) saving: bool,
    pub(super) saving_gen: u64,
    pub(super) sections: [bool; 4],
    pub(super) advanced_height: f32,
    pub(super) options_profile_select: Entity<Select>,
    pub(super) profiles: Vec<OptionsProfile>,
    pub(super) options_profile_id: String,
    pub(super) options_auto_apply: bool,
    pub(super) options_busy: bool,
    pub(super) options_show_save_form: bool,
    pub(super) options_new_name: Entity<TextInput>,
    pub(super) options_new_name_value: String,
    pub(super) options_gen: u64,
    pub(super) jar_config: Option<MinecraftJarConfig>,
    pub(super) jar_loading: bool,
    pub(super) jar_working: bool,
    pub(super) jar_error: Option<String>,
    pub(super) jar_gen: u64,
    pub(super) error: Option<String>,
    pub(super) show_snapshots: bool,
    pub(super) show_alpha: bool,
    pub(super) hovered_loader: Option<String>,
    pub(super) version_installed: bool,
}

pub(super) fn instance_icon_string(
    icon: Option<&crate::services::instances::InstanceIcon>,
) -> Option<String> {
    match icon? {
        crate::services::instances::InstanceIcon::Asset(path) => Some(format!("/{path}")),
        crate::services::instances::InstanceIcon::File(path) => {
            Some(path.to_string_lossy().to_string())
        }
    }
}

pub(super) fn format_mem_gb(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 0.05 {
        format!("{:.0}", rounded)
    } else {
        format!("{:.1}", rounded)
    }
}

pub(super) fn clamp_mem_gb(value: f32, min: f32, max: f32) -> f32 {
    let clamped = value.clamp(min, max);
    (clamped * 10.0).round() / 10.0
}

pub(super) fn compare_version_strings(a: &str, b: &str) -> std::cmp::Ordering {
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

pub(super) fn instance_editor_installed_mc(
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

impl CubicApp {
    pub(super) fn instance_editor_is_running(&self) -> bool {
        self.selected_instance.as_deref() == Some(self.instance_editor.uuid.as_str())
            && matches!(
                self.launch_state,
                LaunchStatus::Starting | LaunchStatus::Started
            )
    }

    pub(super) fn instance_editor_final_version(&self) -> String {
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

    pub(super) fn instance_editor_version_valid(&self) -> bool {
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

    pub(super) fn refresh_instance_editor_version_installed(&mut self) {
        let final_version = self.instance_editor_final_version();
        self.instance_editor.version_installed =
            !final_version.is_empty() && versions::is_version_installed(&final_version);
    }

    pub(super) fn sync_instance_editor_version_selects(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn sync_instance_editor_controls(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn sync_instance_editor_options_select(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn animate_instance_drawer(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn open_instance_editor(
        &mut self,
        uuid: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(instance) = self
            .instances
            .iter()
            .find(|instance| instance.uuid == uuid)
            .cloned()
        else {
            return;
        };
        let icon = instance_icon_string(instance.icon.as_ref());
        tracing::info!(
            "editor instancia {} · {}MB",
            instance.name,
            crate::services::system::process_memory_mb()
        );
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
            editor.mc_versions = Vec::new();
            editor.loader_versions = Vec::new();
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
            editor.profiles = Vec::new();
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

    pub(super) fn close_instance_drawer(&mut self, cx: &mut Context<Self>) {
        if !self.instance_drawer.open {
            return;
        }
        self.instance_drawer.close_drawer();
        // Soltar listas y config cargada: clear() conserva la capacidad y el
        // drawer cerrado retenía decenas de MB entre aperturas.
        let editor = &mut self.instance_editor;
        editor.versions_gen = editor.versions_gen.wrapping_add(1);
        editor.loader_versions_gen = editor.loader_versions_gen.wrapping_add(1);
        editor.jar_gen = editor.jar_gen.wrapping_add(1);
        editor.options_gen = editor.options_gen.wrapping_add(1);
        editor.mc_versions_loading = false;
        editor.loader_versions_loading = false;
        editor.jar_loading = false;
        let _ = std::mem::take(&mut editor.mc_versions);
        let _ = std::mem::take(&mut editor.loader_versions);
        let _ = std::mem::take(&mut editor.profiles);
        editor.jar_config = None;
        tracing::info!(
            "memoria tras cerrar editor instancia: {}MB",
            crate::services::system::process_memory_mb()
        );
        self.animate_instance_drawer(cx);
        cx.notify();
    }

    pub(super) fn instance_editor_load_mc_versions(&mut self, cx: &mut Context<Self>) {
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
            editor.mc_versions = Vec::new();
            editor.loader_versions = Vec::new();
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

    pub(super) fn instance_editor_load_loader_versions(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_set_hovered_loader(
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

    pub(super) fn instance_editor_select_loader(&mut self, loader: String, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_select_mc(&mut self, mc_version: String, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_select_loader_version(
        &mut self,
        version: String,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn instance_editor_toggle_section(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.instance_editor.sections.len() {
            self.instance_editor.sections[index] = !self.instance_editor.sections[index];
            cx.notify();
        }
    }

    pub(super) fn instance_editor_select_icon(
        &mut self,
        icon: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.instance_editor.selected_icon = icon;
        cx.notify();
    }

    pub(super) fn instance_editor_upload_icon(&mut self, cx: &mut Context<Self>) {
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
                .add_filter(
                    crate::services::i18n::t("filePicker.image"),
                    &["png", "jpg", "jpeg", "webp", "gif"],
                )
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

    pub(super) fn instance_editor_set_overrides(
        &mut self,
        use_overrides: bool,
        cx: &mut Context<Self>,
    ) {
        self.instance_editor.use_overrides = use_overrides;
        self.sync_instance_editor_controls(cx);
        cx.notify();
    }

    pub(super) fn instance_editor_java_change(&mut self, value: String, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_min_mem_input(&mut self, value: String, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_max_mem_input(&mut self, value: String, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_step_min_mem(&mut self, delta: f32, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_step_max_mem(&mut self, delta: f32, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_build_payload(
        &self,
        cx: &Context<Self>,
    ) -> Option<InstanceEditorPayload> {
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

    pub(super) fn instance_editor_save(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_repair(&mut self, cx: &mut Context<Self>) {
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
                match save_result.and(queue_result) {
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

    pub(super) fn instance_editor_load_jar(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_apply_jar_action(
        &mut self,
        action: JarAction,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn instance_editor_jar_add(&mut self, cx: &mut Context<Self>) {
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
                    .set_title(crate::services::i18n::t("minecraftJar.add"))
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

    pub(super) fn instance_editor_jar_replace(&mut self, cx: &mut Context<Self>) {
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
                    .set_title(crate::services::i18n::t("minecraftJar.replace"))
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

    pub(super) fn instance_editor_jar_toggle(
        &mut self,
        file: String,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        self.instance_editor_apply_jar_action(JarAction::Toggle { file, enabled }, cx);
    }

    pub(super) fn instance_editor_jar_move(
        &mut self,
        file: String,
        offset: i32,
        cx: &mut Context<Self>,
    ) {
        self.instance_editor_apply_jar_action(JarAction::Move { file, offset }, cx);
    }

    pub(super) fn instance_editor_jar_remove(&mut self, file: String, cx: &mut Context<Self>) {
        self.instance_editor_apply_jar_action(JarAction::Remove { file }, cx);
    }

    pub(super) fn instance_editor_jar_restore(&mut self, cx: &mut Context<Self>) {
        self.instance_editor_apply_jar_action(JarAction::Restore, cx);
    }

    pub(super) fn instance_editor_options_profile_change(
        &mut self,
        value: String,
        cx: &mut Context<Self>,
    ) {
        if self.instance_editor.options_busy || self.instance_editor_is_running() {
            self.sync_instance_editor_options_select(cx);
            return;
        }
        self.instance_editor.options_profile_id = value;
        self.instance_editor_persist_options_profile(cx);
    }

    pub(super) fn instance_editor_persist_options_profile(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_set_options_auto_apply(
        &mut self,
        value: bool,
        cx: &mut Context<Self>,
    ) {
        if self.instance_editor.options_busy || self.instance_editor_is_running() {
            return;
        }
        self.instance_editor.options_auto_apply = value;
        self.instance_editor_persist_options_profile(cx);
    }

    pub(super) fn instance_editor_options_apply_now(&mut self, cx: &mut Context<Self>) {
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
                options_profiles::apply_options_profile(&path_a, &uuid_a, &profile_a, false)
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
            let outcome: Result<Option<options_profiles::ApplyOutcome>, String> = match first {
                Ok(outcome) => Ok(Some(outcome)),
                Err(error) if error == "INST_OPTIONS_EXISTS" => {
                    let message = crate::services::i18n::t("instanceEditor.options.overwriteDesc");
                    let confirmed = crate::services::tasks::spawn_blocking(move || {
                        rfd::MessageDialog::new()
                            .set_title(crate::services::i18n::t(
                                "instanceEditor.options.overwriteTitle",
                            ))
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
                                &path_b, &uuid_b, &profile_b, true,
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
                if app.instance_editor.uuid != uuid || app.instance_editor.options_gen != generation
                {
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

    pub(super) fn instance_editor_options_start_save(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_options_cancel_save(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn instance_editor_new_profile_change(
        &mut self,
        value: String,
        cx: &mut Context<Self>,
    ) {
        self.instance_editor.options_new_name_value = value;
        cx.notify();
    }

    pub(super) fn instance_editor_options_save_current(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn render_instance_drawer_panel(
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
            ) as RefCallback<MouseDownEvent>,
            on_resize_step: Rc::new(|_amount: f32, _window: &mut Window, _cx: &mut App| {})
                as Callback1<f32>,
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
            advanced_height: self.instance_editor.advanced_height,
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
            on_measure_advanced: {
                let entity = entity.clone();
                Rc::new(move |height, _window, cx| {
                    entity.update(cx, |app, cx| {
                        if (app.instance_editor.advanced_height - height).abs() > 0.5 {
                            app.instance_editor.advanced_height = height;
                            cx.notify();
                        }
                    });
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
}
