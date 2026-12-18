use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, ClickEvent, Context, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent,
    ParentElement, Render, RenderImage, Styled, Window, WindowBounds, WindowOptions, div, prelude::*,
    px, size,
};
use gpui_platform::application;

use crate::assets::Assets;
use crate::layouts::View;
use crate::layouts::main_layout;
use crate::layouts::sidebar::{
    self, SidebarHandlers, SidebarState, clamp_expanded_width, clamp_sidebar_width,
    SIDEBAR_COMPACT_WIDTH, SIDEBAR_MIN_WIDTH,
};
use crate::services::instances::{
    ActiveUser, Instance, LauncherState, load_launcher_state, save_sidebar_prefs,
};
use crate::services::launch::{LaunchEvent, LaunchStatus, start_launch};
use crate::theme::Tokens;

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
    launch_state: LaunchStatus,
    kill_tx: Option<tokio::sync::oneshot::Sender<()>>,
    last_log: Option<String>,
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

        let make_click = |view: View| {
            let entity = entity.clone();
            Rc::new(move |_event: &ClickEvent, _window: &mut Window, cx: &mut App| {
                entity.update(cx, |app, cx| app.select(view, cx));
            }) as sidebar::ClickHandler
        };
        let on_create = make_click(View::CreateInstance);
        let on_versions = make_click(View::Versions);
        let on_settings = make_click(View::Settings);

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
        let handlers = SidebarHandlers {
            on_select,
            on_hover,
            on_create,
            on_versions,
            on_settings,
            on_toggle_tools,
            on_toggle_downloads,
            on_toggle_compact,
            on_resize_start,
        };

        let sidebar_element = sidebar::render(
            &self.tokens,
            &self.sidebar,
            self.view,
            &self.instances,
            self.selected_instance.as_deref(),
            self.hovered_instance.as_deref(),
            &self.user,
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
                    let current_matches = match (app.instance_action_hovered, next) {
                        (Some(a), Some(b)) => a == b,
                        (None, None) => true,
                        _ => false,
                    };
                    if !current_matches {
                        app.instance_action_hovered = next;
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
        let view_state = crate::views::instance_view::InstanceViewState {
            nav_hovered: self.instance_nav_hovered,
            status_hovered: self.instance_status_hovered,
            action_hovered: self.instance_action_hovered,
            launch: self.launch_state.clone(),
            last_log: self.last_log.clone(),
        };
        let view_handlers = crate::views::instance_view::InstanceViewHandlers {
            on_nav_hover,
            on_status_hover,
            on_action_hover,
            on_play,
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

        div()
            .id("app-root")
            .relative()
            .size_full()
            .bg(self.tokens.bg_main)
            .text_color(self.tokens.text_primary)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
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
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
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
            }))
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
                        launch_state: LaunchStatus::Idle,
                        kill_tx: None,
                        last_log: None,
                    });
                    view.update(cx, |_, cx| {
                        cx.observe_window_bounds(window, |_, _, cx| cx.notify())
                            .detach();
                    });
                    view
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
