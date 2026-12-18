use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Bounds, ClickEvent, Context, Entity, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Render, RenderImage, Styled, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use gpui_platform::application;

use crate::assets::Assets;
use crate::components::drawer::{
    DrawerDirection, DrawerHandlers, DrawerState, render as render_drawer,
};
use crate::components::input::TextInput;
use crate::components::select::{Select, SelectOption};
use crate::services::versions::{self, McVersion};
use crate::layouts::View;
use crate::layouts::main_layout;
use crate::layouts::sidebar::{
    self, SidebarHandlers, SidebarState, clamp_expanded_width, clamp_sidebar_width,
    SIDEBAR_COMPACT_WIDTH, SIDEBAR_MIN_WIDTH,
};
use crate::services::instances::{
    ActiveUser, Instance, LauncherState, load_launcher_state, load_saved_settings,
    load_settings_document, save_sidebar_prefs,
};
use crate::services::launch::{LaunchEvent, LaunchStatus, start_launch};
use crate::theme::Tokens;
use crate::views::settings::SettingsView;

pub struct CubicApp {
    view: View,
    tokens: Tokens,
    background_image: Option<Arc<RenderImage>>,
    instances: Vec<Instance>,
    selected_instance: Option<String>,
    hovered_instance: Option<String>,
    user: ActiveUser,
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
    version: String,
    create_modal_open: bool,
    create_name: Entity<TextInput>,
    create_mc_select: Entity<Select>,
    create_loader_select: Entity<Select>,
    create_loader: String,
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
    delete_target: Option<(String, String, String)>,
    delete_busy: bool,
    delete_error: Option<String>,
}

impl CubicApp {
    fn select(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    fn persist_sidebar(&self) {
        save_sidebar_prefs(&self.sidebar.prefs());
    }

    fn select_instance(&mut self, uuid: String, cx: &mut Context<Self>) {
        if self.selected_instance.as_deref() == Some(uuid.as_str()) {
            self.selected_instance = None;
        } else {
            self.selected_instance = Some(uuid);
        }
        self.instance_nav_hovered = false;
        self.instance_status_hovered = false;
        self.instance_action_hovered = None;
        self.instance_play_hovered = false;
        self.instance_play_pressed = false;
        self.launch_state = LaunchStatus::Idle;
        self.kill_tx = None;
        self.last_log = None;
        cx.notify();
    }

    fn play_or_kill(&mut self, cx: &mut Context<Self>) {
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
                match start_launch(instance.name, PathBuf::from(instance.path)) {
                    Ok(handle) => {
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
                        cx.notify();
                    }
                    Err(error) => {
                        self.launch_state = LaunchStatus::Error(error);
                        cx.notify();
                    }
                }
            }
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
        self.create_loader = "vanilla".to_string();
        self.create_mc = None;
        self.create_loader_version = None;
        self.create_loader_versions_key.clear();
        self.create_loader_versions_loading = false;
        self.create_busy = false;
        self.create_error = None;
        self.create_name
            .update(cx, |input, cx| input.set_value("", cx));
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
        cx.notify();
    }

    fn close_create_modal(&mut self, cx: &mut Context<Self>) {
        if self.create_busy {
            return;
        }
        self.create_modal_open = false;
        self.create_error = None;
        cx.notify();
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
                    select.set_placeholder("No se encontraron versiones", cx);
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
                            select.set_placeholder("No se encontraron versiones", cx);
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
                            .map(|version| {
                                SelectOption::new(version.clone(), version)
                            })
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
                                    select.set_placeholder("No se encontraron versiones", cx);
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
        let handle = crate::services::tasks::spawn(
            crate::services::instances::delete_instance(path),
        );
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

    fn submit_create_instance(&mut self, cx: &mut Context<Self>) {
        if self.create_busy {
            return;
        }
        let name = self.create_name.read(cx).value().trim().to_string();
        if let Err(message) = versions::validate_instance_name(&name) {
            self.create_error = Some(message.to_string());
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
        self.create_busy = true;
        self.create_error = None;
        cx.notify();
        let handle = crate::services::tasks::spawn(versions::create_instance(name, version_id));
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            let created = match result {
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

    fn on_launch_event(&mut self, event: LaunchEvent, cx: &mut Context<Self>) {
        match event {
            LaunchEvent::Started => self.launch_state = LaunchStatus::Started,
            LaunchEvent::Exited => {
                self.launch_state = LaunchStatus::Idle;
                self.kill_tx = None;
                self.last_log = None;
            }
            LaunchEvent::Failed(message) => {
                eprintln!("[launch error] {message}");
                self.launch_state = LaunchStatus::Error(message);
                self.kill_tx = None;
                self.last_log = None;
            }
            LaunchEvent::Log { line } => {
                self.last_log = Some(line);
            }
        }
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
        let handlers = SidebarHandlers {
            on_select,
            on_hover,
            on_create,
            on_settings,
            on_delete: on_delete_instance,
            on_toggle_tools,
            on_toggle_downloads,
            on_toggle_compact,
            on_resize_start,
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
        let download_progress = self
            .selected_instance
            .as_deref()
            .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
            .and_then(|instance| {
                let modpack_key = format!("modpack-{}", instance.uuid);
                downloads
                    .iter()
                    .find(|item| {
                        (item.key == instance.version || item.key == modpack_key)
                            && !item.done
                            && item.error.is_none()
                    })
                    .map(|item| item.progress)
            });
        let view_state = crate::views::instance_view::InstanceViewState {
            nav_hovered: self.instance_nav_hovered,
            status_hovered: self.instance_status_hovered,
            action_hovered: self.instance_action_hovered,
            play_hovered: self.instance_play_hovered,
            play_pressed: self.instance_play_pressed,
            download_progress,
            launch: self.launch_state.clone(),
            last_log: self.last_log.clone(),
        };
        let view_handlers = crate::views::instance_view::InstanceViewHandlers {
            on_nav_hover,
            on_status_hover,
            on_action_hover,
            on_play_hover,
            on_play_pressed,
            on_play,
            on_open_dir,
        };
        let available_width = f32::from(window.viewport_size().width) - self.sidebar.width;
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

        let create_modal = if self.create_modal_open {
            let state = crate::views::create_instance::CreateInstanceState {
                name: &self.create_name,
                loader: &self.create_loader,
                mc_select: &self.create_mc_select,
                loader_select: &self.create_loader_select,
                busy: self.create_busy,
                error: self.create_error.as_deref(),
            };
            let handlers = crate::views::create_instance::CreateInstanceHandlers {
                on_close: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.close_create_modal(cx));
                    })
                },
                on_select_loader: {
                    let entity = entity.clone();
                    Rc::new(move |loader, _window, cx| {
                        entity.update(cx, |app, cx| app.select_create_loader(loader, cx));
                    })
                },
                on_create: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.submit_create_instance(cx));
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

        let delete_modal = self
            .delete_target
            .as_ref()
            .map(|(_, name, _)| {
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

        div()
            .id("app-root")
            .relative()
            .size_full()
            .bg(self.tokens.bg_main)
            .text_color(self.tokens.text_primary)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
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
                    if !this.sidebar.dragging {
                        return;
                    }
                    this.sidebar.dragging = false;
                    this.sidebar.width_from = this.sidebar.width;
                    if this.sidebar.width > SIDEBAR_MIN_WIDTH + 0.5 {
                        this.sidebar.last_expanded_width =
                            clamp_expanded_width(this.sidebar.width);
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
            .when_some(create_modal, |this, modal| this.child(modal))
            .when_some(delete_modal, |this, modal| this.child(modal))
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
            .and_then(|value| value.get("version").and_then(|v| v.as_str()).map(String::from))
            .unwrap_or_else(|| "0.0.0".to_string());
            let saved_settings = load_saved_settings();
            let settings_doc = load_settings_document();
            cx.open_window(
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
                    let create_name = cx.new(|cx| {
                        TextInput::new(
                            cx,
                            tokens.clone(),
                            "create-instance-name",
                            "Mi instancia",
                            "",
                        )
                    });
                    let mc_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let loader_change: Rc<
                        RefCell<Option<Rc<dyn Fn(String, &mut Window, &mut App)>>>,
                    > = Rc::new(RefCell::new(None));
                    let create_mc_select = {
                        let callback = mc_change.clone();
                        cx.new(|cx| {
                            Select::new(
                                cx,
                                tokens.clone(),
                                "create-instance-mc",
                                "",
                                Vec::new(),
                            )
                            .placeholder("Seleccionar versión de Minecraft")
                            .loading_placeholder("Cargando...")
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
                            .disabled(true)
                            .on_change(move |value, window, cx| {
                                if let Some(handler) = callback.borrow().as_ref() {
                                    handler(value.to_string(), window, cx);
                                }
                            })
                        })
                    };
                    let view = cx.new(|_| CubicApp {
                        view: View::Home,
                        tokens,
                        background_image,
                        instances,
                        selected_instance: None,
                        hovered_instance: None,
                        user,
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
                        version,
                        create_modal_open: false,
                        create_name,
                        create_mc_select,
                        create_loader_select,
                        create_loader: "vanilla".to_string(),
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
                        delete_target: None,
                        delete_busy: false,
                        delete_error: None,
                    });
                    let weak_view = view.downgrade();
                    {
                        let weak = weak_view.clone();
                        *mc_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |app, cx| app.select_create_mc(value, cx));
                                }
                            }));
                    }
                    {
                        let weak = weak_view.clone();
                        *loader_change.borrow_mut() =
                            Some(Rc::new(move |value, _window, cx| {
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
                    view.update(cx, |_, cx| {
                        cx.observe_window_bounds(window, |_, _, cx| cx.notify())
                            .detach();
                        let mut downloads = crate::services::downloads::subscribe();
                        cx.spawn(async move |this, cx| {
                            while downloads.changed().await.is_ok() {
                                let active = crate::services::downloads::active_count() > 0;
                                this.update(cx, |app, cx| {
                                    if active && !app.sidebar.downloads_open {
                                        app.sidebar.downloads_open = true;
                                    }
                                    cx.notify();
                                })
                                .ok();
                            }
                        })
                        .detach();
                    });
                    view
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
