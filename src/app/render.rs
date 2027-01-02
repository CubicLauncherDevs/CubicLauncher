use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, ClickEvent, Context, ElementId, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Render, SharedString, Styled,
    Window, div, prelude::*, px, svg,
};

use crate::components::cubic_bezier;
use crate::components::drawer::{DrawerHandlers, render as render_drawer};
use crate::layouts::View;
use crate::layouts::main_layout;
use crate::layouts::sidebar::{
    self, SIDEBAR_COMPACT_WIDTH, SIDEBAR_MIN_WIDTH, SidebarHandlers, clamp_expanded_width,
    clamp_sidebar_width,
};

use super::CubicApp;
use crate::callbacks::*;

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

        let on_select: Callback1<String> = {
            let entity = entity.clone();
            Rc::new(move |uuid, _window, cx| {
                entity.update(cx, |app, cx| app.select_instance(uuid, cx));
            })
        };
        let on_hover: sidebar::HoverHandler = {
            let entity = entity.clone();
            Rc::new(move |uuid, hovering, bounds, _window, cx| {
                entity.update(cx, |app, cx| {
                    if hovering {
                        if app.hovered_instance != uuid || app.hovered_instance_bounds != bounds {
                            app.hovered_instance = uuid;
                            app.hovered_instance_bounds = bounds;
                            cx.notify();
                        }
                    } else if app.hovered_instance == uuid {
                        app.hovered_instance = None;
                        app.hovered_instance_bounds = None;
                        cx.notify();
                    }
                });
            })
        };
        let on_toggle_tools: Callback = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |app, cx| {
                    app.sidebar.tools_open = !app.sidebar.tools_open;
                    app.persist_sidebar();
                    cx.notify();
                });
            })
        };
        let on_toggle_downloads: Callback = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |app, cx| {
                    app.sidebar.downloads_open = !app.sidebar.downloads_open;
                    app.persist_sidebar();
                    cx.notify();
                });
            })
        };
        let on_toggle_compact: Callback = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |app, cx| {
                    app.sidebar.toggle_compact();
                    app.persist_sidebar();
                    cx.notify();
                });
            })
        };
        let on_resize_start: RefCallback<MouseDownEvent> = {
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
        let on_delete_instance: Callback1<String> = {
            let entity = entity.clone();
            Rc::new(move |uuid, _window, cx| {
                entity.update(cx, |app, cx| app.open_delete_modal(uuid, cx));
            })
        };
        let on_edit_instance: Callback1<String> = {
            let entity = entity.clone();
            Rc::new(move |uuid, window, cx| {
                entity.update(cx, |app, cx| app.open_instance_editor(uuid, window, cx));
            })
        };
        let on_context: sidebar::ContextHandler = {
            let entity = entity.clone();
            Rc::new(move |uuid, x, y, _window, cx| {
                entity.update(cx, |app, cx| app.open_context_menu(uuid, x, y, cx));
            })
        };
        let on_profile: sidebar::ToggleHandler = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |app, cx| app.open_profile(cx));
            })
        };
        let on_measure_tools: Callback1<f32> = {
            let entity = entity.clone();
            Rc::new(move |height, window, cx| {
                let entity = entity.clone();
                window.defer(cx, move |_window, cx| {
                    entity.update(cx, |app, cx| {
                        if (app.sidebar.tools_height - height).abs() > 0.5 {
                            app.sidebar.tools_height = height;
                            cx.notify();
                        }
                    });
                });
            })
        };
        let handlers = SidebarHandlers {
            on_select,
            on_hover,
            on_create,
            on_settings,
            on_delete: on_delete_instance,
            on_edit: on_edit_instance,
            on_profile,
            on_toggle_tools,
            on_toggle_downloads,
            on_toggle_compact,
            on_resize_start,
            on_context,
            on_measure_tools,
        };

        let downloads = crate::services::downloads::snapshot();
        let sidebar_element = sidebar::render(sidebar::SidebarRender {
            tokens: &self.tokens,
            state: &self.sidebar,
            view: self.view,
            instances: &self.instances,
            selected: self.selected_instance.as_deref(),
            hovered: self.hovered_instance.as_deref(),
            user: &self.user,
            avatar: self.user_avatar.as_ref(),
            downloads: &downloads,
            handlers: &handlers,
        });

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
        let on_logs_hover: crate::views::instance_view::BoolHandler = {
            let entity = entity.clone();
            Rc::new(move |hovered, _window, cx| {
                entity.update(cx, |app, cx| {
                    if app.instance_logs_hovered != hovered {
                        app.instance_logs_hovered = hovered;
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
        let on_section: Callback1<String> = {
            let entity = entity.clone();
            Rc::new(move |section, _window, cx| {
                entity.update(cx, |app, cx| app.select_instance_section(section, cx));
            })
        };
        let on_screenshot_open: Callback1<String> = {
            let entity = entity.clone();
            Rc::new(move |name, _window, cx| {
                entity.update(cx, |app, cx| app.open_screenshot(name, cx));
            })
        };
        let on_screenshot_close: Callback = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |app, cx| app.close_screenshot(cx));
            })
        };
        let on_open_logs: Callback = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |app, cx| app.open_log_window(cx));
            })
        };
        let on_open_dir: Callback1<Option<&'static str>> = {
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
        let download_state = self
            .selected_instance
            .as_deref()
            .and_then(|uuid| self.instances.iter().find(|inst| inst.uuid == uuid))
            .and_then(|instance| {
                let modpack_key = format!("modpack-{}", instance.uuid);
                let active = |key: &str| {
                    downloads
                        .iter()
                        .find(|item| item.key == key && !item.done && item.error.is_none())
                        .map(|item| item.progress)
                };
                active(&modpack_key)
                    .map(|progress| {
                        (
                            Some(crate::views::instance_view::DownloadKind::Modpack),
                            progress,
                        )
                    })
                    .or_else(|| {
                        active(&instance.version).map(|progress| {
                            (
                                Some(crate::views::instance_view::DownloadKind::Minecraft),
                                progress,
                            )
                        })
                    })
            });
        let (download_kind, download_progress) = download_state.unwrap_or((None, 0.0));
        let view_state = crate::views::instance_view::InstanceViewState {
            nav_hovered: self.instance_nav_hovered,
            status_hovered: self.instance_status_hovered,
            action_hovered: self.instance_action_hovered,
            play_hovered: self.instance_play_hovered,
            play_pressed: self.instance_play_pressed,
            logs_hovered: self.instance_logs_hovered,
            download_kind,
            download_progress,
            launch: self.launch_state.clone(),
            last_log: self.last_log.clone(),
            active_section: self.instance_section.clone(),
            section_entries: self.section_entries.clone(),
            section_loading: self.section_loading,
            section_error: self.section_error.clone(),
            screenshot_viewer: self.screenshot_viewer.clone(),
            servers_view: if self.instance_section == "servers" {
                Some(self.servers_view.clone())
            } else {
                None
            },
            worlds_view: if self.instance_section == "worlds" {
                Some(self.worlds_view.clone())
            } else {
                None
            },
        };
        let view_handlers = crate::views::instance_view::InstanceViewHandlers {
            on_nav_hover,
            on_status_hover,
            on_action_hover,
            on_play_hover,
            on_play_pressed,
            on_logs_hover,
            on_play,
            on_open_logs,
            on_open_dir,
            on_section,
            on_screenshot_open,
            on_screenshot_close,
        };
        let modpack_bar = if self.selected_instance.is_some()
            && (self.modpack_pack.is_some() || self.modpack_loading || self.modpack_error.is_some())
        {
            let pack_state = crate::views::modpack_panel::ModpackBarState {
                pack: self.modpack_pack.as_ref(),
                loading: self.modpack_loading,
                changing: self.modpack_changing,
                busy: self.modpack_busy(),
                error: self.modpack_error.as_deref(),
            };
            let pack_handlers = crate::views::modpack_panel::ModpackBarHandlers {
                on_toggle_lock: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.toggle_modpack_lock(cx));
                    })
                },
                on_open_update: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.open_modpack_update(cx));
                    })
                },
                on_retry: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.load_modpack(cx));
                    })
                },
                on_restore_inventory: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.restore_modpack_inventory(cx));
                    })
                },
            };
            Some(crate::views::modpack_panel::render_bar(
                &self.tokens,
                &pack_state,
                &pack_handlers,
            ))
        } else {
            None
        };
        let available_width = f32::from(window.viewport_size().width) - self.sidebar.width;
        let mut market_panel = if self.selected_instance.is_some()
            && matches!(
                self.instance_section.as_str(),
                "market" | "resources" | "shaderpacks"
            ) {
            Some(self.render_market_panel(cx, &entity, available_width.max(0.0)))
        } else {
            None
        };
        let instance_view = self.selected_instance.as_deref().and_then(|uuid| {
            self.instances
                .iter()
                .find(|instance| instance.uuid == uuid)
                .map(|instance| {
                    let view = crate::views::instance_view::render(
                        crate::views::instance_view::InstanceViewProps {
                            tokens: &self.tokens,
                            instance,
                            state: &view_state,
                            handlers: &view_handlers,
                            available_width: available_width.max(0.0),
                        },
                        window,
                        modpack_bar,
                        market_panel.take(),
                    );
                    let fading_out = self.instance_view_fading_out;
                    let fade_ms = if fading_out { 160 } else { 400 };
                    let (from, to) = if fading_out { (1.0, 0.0) } else { (0.0, 1.0) };
                    let fade_id = format!(
                        "instance-view-fade-{}-{}",
                        self.instance_view_fade,
                        if fading_out { "out" } else { "in" }
                    );
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .w_full()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .overflow_hidden()
                        .child(view)
                        .with_animation(
                            ElementId::Name(SharedString::from(fade_id)),
                            Animation::new(Duration::from_millis(fade_ms)),
                            move |this, delta| {
                                let t = delta.clamp(0.0, 1.0);
                                this.opacity(from + (to - from) * t)
                            },
                        )
                        .into_any_element()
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

        let instance_drawer_element =
            self.render_instance_drawer_panel(cx, &entity, viewport_width, viewport_height);

        let create_modal = if self.create_modal_open {
            let local_name_valid = !self.local_pack_name_value.trim().is_empty()
                && self
                    .validate_create_name_value(self.local_pack_name_value.trim())
                    .is_none();
            let instance_name_valid = !self.instance_import_name_value.trim().is_empty()
                && self
                    .validate_create_name_value(self.instance_import_name_value.trim())
                    .is_none();
            let can_create = !self.create_name_value.trim().is_empty()
                && self.create_mc.is_some()
                && (self.create_loader == "vanilla" || self.create_loader_version.is_some());
            let migration_names_valid = self.migration_names_valid();
            let migration_can_import = self.migration_can_import();
            let state = crate::views::create_instance::CreateInstanceState {
                name: &self.create_name,
                name_error: self.create_name_error.as_deref(),
                can_create,
                loader: &self.create_loader,
                version_loading: self.create_loader_versions_loading
                    || self.create_versions_loading,
                only_installed: self.create_only_installed,
                icon: self.create_icon.as_deref(),
                custom_icon: self.create_custom_icon.as_deref(),
                icon_picker_open: self.create_icon_picker_open,
                mc_select: &self.create_mc_select,
                loader_select: &self.create_loader_select,
                busy: self.create_modal_busy(),
                error: self.create_error.as_deref(),
                mode: &self.create_mode,
                tab: &self.create_tab,
                modrinth_query: &self.modrinth_query,
                modrinth_version_select: &self.modrinth_version_select,
                modpack_custom_name: &self.modpack_custom_name,
                pack_needs_custom_name: self.pack_needs_custom_name,
                pack_custom_name_valid: !self.modpack_custom_name_value.trim().is_empty(),
                pack_custom_name_error: self.pack_custom_name_error.as_deref(),
                modrinth_readme: self.modrinth_readme.as_deref(),
                modrinth_readme_loading: self.modrinth_readme_loading,
                modrinth_readme_images: &self.modrinth_readme_images,
                modrinth_results: &self.modrinth_results,
                modrinth_selected_project: self.modrinth_selected_project.as_deref(),
                modrinth_versions: &self.modrinth_versions,
                modrinth_selected_version: self.modrinth_selected_version.as_deref(),
                modrinth_loading: self.modrinth_loading,
                modrinth_versions_loading: self.modrinth_versions_loading,
                modrinth_busy: self.modrinth_busy,
                modrinth_error: self.modrinth_error.as_deref(),
                curseforge_query: &self.curseforge_query,
                curseforge_version_select: &self.curseforge_version_select,
                curseforge_results: &self.curseforge_results,
                curseforge_selected_project: self.curseforge_selected_project.as_deref(),
                curseforge_versions: &self.curseforge_versions,
                curseforge_selected_version: self.curseforge_selected_version.as_deref(),
                curseforge_loading: self.curseforge_loading,
                curseforge_versions_loading: self.curseforge_versions_loading,
                curseforge_busy: self.curseforge_busy,
                curseforge_error: self.curseforge_error.as_deref(),
                curseforge_description: self.curseforge_description.as_deref(),
                curseforge_description_loading: self.curseforge_description_loading,
                curseforge_description_images: &self.curseforge_description_images,
                local_pack_name: &self.local_pack_name,
                local_pack_name_valid: local_name_valid,
                local_pack_path: self.local_pack_path.as_deref(),
                local_pack_info: self.local_pack_info.as_ref(),
                local_pack_parsing: self.local_pack_parsing,
                instance_import: self.instance_import.as_ref(),
                instance_name: &self.instance_import_name,
                instance_name_valid,
                instance_import_loading: self.instance_import_loading,
                migration_provider: &self.migration_provider,
                migration_token_present: !self.migration_token.is_empty(),
                migration_names_valid,
                migration_rows: &self.migration_rows,
                migration_name_inputs: &self.migration_name_inputs,
                migration_issues: &self.migration_issues,
                migration_scanned: self.migration_scanned,
                migration_scanning: self.migration_scanning,
                migration_importing: self.migration_importing,
                migration_cancelling: self.migration_cancelling,
                migration_location: self.migration_location.as_deref(),
                migration_progress: self.migration_progress.as_ref(),
                migration_results: &self.migration_results,
                migration_can_import,
            };
            let handlers = crate::views::create_instance::CreateInstanceHandlers {
                on_close: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.close_create_modal(cx));
                    })
                },
                on_select_mode: {
                    let entity = entity.clone();
                    Rc::new(move |mode, _window, cx| {
                        entity.update(cx, |app, cx| app.select_create_mode(mode, cx));
                    })
                },
                on_tab: {
                    let entity = entity.clone();
                    Rc::new(move |tab, _window, cx| {
                        entity.update(cx, |app, cx| app.select_create_tab(tab, cx));
                    })
                },
                on_select_loader: {
                    let entity = entity.clone();
                    Rc::new(move |loader, _window, cx| {
                        entity.update(cx, |app, cx| app.select_create_loader(loader, cx));
                    })
                },
                on_toggle_only_installed: {
                    let entity = entity.clone();
                    Rc::new(move |only, _window, cx| {
                        entity.update(cx, |app, cx| app.set_create_only_installed(only, cx));
                    })
                },
                on_select_icon: {
                    let entity = entity.clone();
                    Rc::new(move |icon, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.create_icon = icon.clone();
                            app.create_custom_icon = None;
                            cx.notify();
                        });
                    })
                },
                on_toggle_icon_picker: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.toggle_create_icon_picker(cx));
                    })
                },
                on_upload_icon: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        let handle = crate::services::tasks::spawn_blocking(move || {
                            rfd::FileDialog::new()
                                .add_filter(
                                    crate::services::i18n::t("filePicker.image"),
                                    &["png", "jpg", "jpeg", "webp", "gif"],
                                )
                                .pick_file()
                                .map(|path| path.to_string_lossy().to_string())
                        });
                        let entity = entity.clone();
                        cx.spawn(async move |cx| {
                            if let Ok(Some(path)) = handle.await {
                                entity.update(cx, |app, cx| {
                                    app.create_icon = Some(path.clone());
                                    app.create_custom_icon = Some(path);
                                    cx.notify();
                                });
                            }
                        })
                        .detach();
                    })
                },
                on_create: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.submit_create_instance(cx));
                    })
                },
                on_import_mrpack: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.choose_local_modpack(cx));
                    })
                },
                on_mrpack_confirm: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.confirm_local_modpack(cx));
                    })
                },
                on_import_instance: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.choose_instance_zip(cx));
                    })
                },
                on_instance_confirm: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.confirm_instance_import(cx));
                    })
                },
                on_instance_cancel: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.cancel_instance_import(cx));
                    })
                },
                on_modrinth_search: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.search_modrinth_modpacks(cx));
                    })
                },
                on_modrinth_select_project: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.select_modrinth_project(id, cx));
                    })
                },
                on_modrinth_select_version: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.modrinth_selected_version = Some(id);
                            cx.notify();
                        });
                    })
                },
                on_modrinth_install: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.install_modrinth_modpack(cx));
                    })
                },
                on_modrinth_confirm_custom_name: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.confirm_modrinth_install_modpack(cx));
                    })
                },
                on_modrinth_cancel_custom_name: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.cancel_pack_custom_name(cx));
                    })
                },
                on_modrinth_back: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.select_modrinth_back(cx));
                    })
                },
                on_curseforge_search: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.search_curseforge_modpacks(cx));
                    })
                },
                on_curseforge_select_project: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.select_curseforge_project(id, cx));
                    })
                },
                on_curseforge_select_version: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.select_curseforge_version(id, cx));
                    })
                },
                on_curseforge_install: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.install_curseforge_modpack(cx));
                    })
                },
                on_curseforge_confirm_custom_name: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.confirm_curseforge_install_modpack(cx));
                    })
                },
                on_curseforge_cancel_custom_name: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.cancel_pack_custom_name(cx));
                    })
                },
                on_curseforge_back: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.select_curseforge_back(cx));
                    })
                },
                on_migrate_provider: {
                    let entity = entity.clone();
                    Rc::new(move |provider, _window, cx| {
                        entity.update(cx, |app, cx| app.select_migration_provider(provider, cx));
                    })
                },
                on_migrate_detect: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.scan_migration_provider(cx));
                    })
                },
                on_migrate_browse: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.browse_migration_provider(cx));
                    })
                },
                on_migrate_toggle: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.toggle_migration_row(id, cx));
                    })
                },
                on_migrate_toggle_all: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.toggle_all_migration_rows(cx));
                    })
                },
                on_migrate_import: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.import_migration_rows(cx));
                    })
                },
                on_migrate_cancel: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.cancel_migration(cx));
                    })
                },
                on_migrate_done: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.finish_migration(cx));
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

        let delete_modal = self.delete_target.as_ref().map(|(_, name, _)| {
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
                window,
                name,
                self.delete_busy,
                self.delete_error.as_deref(),
                &handlers,
            )
        });

        let mrpack_modal = self.mrpack_export.as_ref().map(|state| {
            let handlers = crate::views::mrpack_export::MrpackExportHandlers {
                on_close: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.close_mrpack_export(cx));
                    })
                },
                on_confirm: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.confirm_mrpack_export(cx));
                    })
                },
                on_toggle_file: {
                    let entity = entity.clone();
                    Rc::new(move |path, checked, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.toggle_mrpack_entry(path, checked, cx);
                        });
                    })
                },
                on_toggle_dir: {
                    let entity = entity.clone();
                    Rc::new(move |path, checked, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.toggle_mrpack_dir(path, checked, cx);
                        });
                    })
                },
                on_reset: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.reset_mrpack_selection(cx));
                    })
                },
                on_set_all: {
                    let entity = entity.clone();
                    Rc::new(move |checked, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.set_all_mrpack_selection(checked, cx);
                        });
                    })
                },
            };
            crate::views::mrpack_export::render(&self.tokens, window, state, &handlers)
        });

        let shortcut_modal = self.shortcut_modal.as_ref().map(|state| {
            let handlers = crate::views::shortcut_modal::ShortcutModalHandlers {
                on_close: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.close_shortcut_modal(cx));
                    })
                },
                on_create: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.create_shortcut(cx));
                    })
                },
                on_delete: {
                    let entity = entity.clone();
                    Rc::new(move |path, _window, cx| {
                        entity.update(cx, |app, cx| app.delete_shortcut_entry(path, cx));
                    })
                },
                on_toggle_desktop: {
                    let entity = entity.clone();
                    Rc::new(move |checked, _window, cx| {
                        entity.update(cx, |app, cx| app.set_shortcut_desktop(checked, cx));
                    })
                },
                on_toggle_applications: {
                    let entity = entity.clone();
                    Rc::new(move |checked, _window, cx| {
                        entity.update(cx, |app, cx| app.set_shortcut_applications(checked, cx));
                    })
                },
            };
            crate::views::shortcut_modal::render(&self.tokens, window, state, &handlers)
        });

        let java_prompt_modal = self.java_prompt.as_ref().map(|prompt| {
            let handlers = crate::views::java_prompt::JavaPromptHandlers {
                on_cancel: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.dismiss_java_prompt(cx));
                    })
                },
                on_install: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.install_prompt_java(cx));
                    })
                },
            };
            crate::views::java_prompt::render(&self.tokens, window, prompt, &handlers)
        });

        let modpack_update_modal = if self.modpack_update_open {
            let has_remote = self.modpack_pack.as_ref().is_some_and(|pack| {
                pack.source != "local"
                    && pack
                        .project_id
                        .as_deref()
                        .is_some_and(|project| !project.is_empty())
            });
            let state = crate::views::modpack_update::ModpackUpdateState {
                open: true,
                pack: self.modpack_pack.as_ref(),
                source_remote: self.modpack_source_remote,
                has_remote,
                versions: &self.modpack_versions,
                selected_version: self.modpack_version_id.as_deref(),
                loading_versions: self.modpack_loading_versions,
                local_path: self.modpack_local_path.as_deref(),
                working: self.modpack_working,
                busy: self.modpack_busy(),
                error: self
                    .modpack_update_error
                    .as_deref()
                    .or(self.modpack_error.as_deref()),
                preview: self.modpack_preview.as_ref(),
                resolutions: &self.modpack_resolutions,
                applied: self.modpack_applied,
            };
            let handlers = crate::views::modpack_update::ModpackUpdateHandlers {
                on_close: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.close_modpack_update(cx));
                    })
                },
                on_source: {
                    let entity = entity.clone();
                    Rc::new(move |remote, _window, cx| {
                        entity.update(cx, |app, cx| app.set_modpack_source(remote, cx));
                    })
                },
                on_select_version: {
                    let entity = entity.clone();
                    Rc::new(move |id, _window, cx| {
                        entity.update(cx, |app, cx| app.select_modpack_version(id, cx));
                    })
                },
                on_choose_file: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.choose_modpack_update_file(cx));
                    })
                },
                on_prepare: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.prepare_modpack_update(cx));
                    })
                },
                on_resolve: {
                    let entity = entity.clone();
                    Rc::new(move |path, resolution, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.resolve_modpack_conflict(path, resolution, cx);
                        });
                    })
                },
                on_apply: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.apply_modpack_update(cx));
                    })
                },
                on_clear_preview: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.clear_modpack_preview(cx));
                    })
                },
            };
            Some(crate::views::modpack_update::render(
                &self.tokens,
                window,
                &state,
                &handlers,
            ))
        } else {
            None
        };

        let market_deps_modal =
            if self.selected_instance.is_some() && self.market.dependency_prompt.is_some() {
                let handlers = crate::views::market::deps::DependencyModalHandlers {
                    on_confirm: {
                        let entity = entity.clone();
                        Rc::new(move |_window, cx| {
                            entity.update(cx, |app, cx| app.market_confirm_dependencies(cx));
                        })
                    },
                    on_cancel: {
                        let entity = entity.clone();
                        Rc::new(move |_window, cx| {
                            entity.update(cx, |app, cx| app.market_cancel_dependencies(cx));
                        })
                    },
                    on_toggle_optional: {
                        let entity = entity.clone();
                        Rc::new(move |key, _window, cx| {
                            entity.update(cx, |app, cx| app.market_toggle_optional(key, cx));
                        })
                    },
                    on_enable_dependency: {
                        let entity = entity.clone();
                        Rc::new(move |filename, _window, cx| {
                            entity.update(cx, |app, cx| app.market_enable_dependency(filename, cx));
                        })
                    },
                };
                crate::views::market::deps::render_dependencies_modal(
                    &self.tokens,
                    window,
                    self.market.dependency_prompt.as_ref(),
                    &self.market.selected_optional_keys,
                    &self.market.icons,
                    &handlers,
                )
            } else {
                None
            };

        let context_menu = self.context_menu.as_ref().map(|target| {
            let target = target.clone();
            let uuid = target.uuid.clone();
            let handlers = sidebar::context_menu::ContextMenuHandlers {
                on_pin: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |pinned, _window, cx| {
                        entity.update(cx, |app, cx| {
                            app.toggle_instance_pin(uuid.clone(), pinned, cx);
                        });
                    })
                },
                on_edit: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |window, cx| {
                        entity.update(cx, |app, cx| {
                            app.open_instance_editor(uuid.clone(), window, cx)
                        });
                    })
                },
                on_open_folder: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, _cx| {
                            app.open_instance_folder_by_uuid(uuid.clone())
                        });
                    })
                },
                on_export: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.export_instance_by_uuid(uuid.clone(), cx));
                    })
                },
                on_export_mrpack: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.open_mrpack_export(uuid.clone(), cx));
                    })
                },
                on_shortcut: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.open_shortcut_modal(uuid.clone(), cx));
                    })
                },
                on_delete: {
                    let entity = entity.clone();
                    let uuid = uuid.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.open_delete_modal(uuid.clone(), cx));
                    })
                },
                on_close: {
                    let entity = entity.clone();
                    Rc::new(move |_window, cx| {
                        entity.update(cx, |app, cx| app.close_context_menu(cx));
                    })
                },
            };
            sidebar::context_menu::render(&self.tokens, &target, window.viewport_size(), &handlers)
        });

        let sidebar_tooltip = if self.sidebar.is_compact() && self.context_menu.is_none() {
            self.hovered_instance_bounds
                .zip(self.hovered_instance.as_deref())
                .and_then(|(bounds, uuid)| {
                    self.instances
                        .iter()
                        .find(|instance| instance.uuid == uuid)
                        .map(|instance| {
                            let app: &App = cx;
                            sidebar::tooltip::render(&self.tokens, instance, bounds, window, app)
                        })
                })
        } else {
            None
        };

        let drag_tokens = self.tokens;
        let update_banner = if self.update_dismissed {
            None
        } else {
            self.update_available.as_ref().map(|info| {
                let subtitle = if self.update_busy {
                    let percent = self
                        .update_progress
                        .map(|done| (done as f64 / info.asset.size.max(1) as f64 * 100.0) as u64)
                        .unwrap_or(0);
                    format!(
                        "{}… {}%",
                        crate::services::i18n::t("updater.status.downloading"),
                        percent.min(100)
                    )
                } else {
                    info.notes.clone()
                };
                let mut card = div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(14.0))
                    .py(px(10.0))
                    .rounded(drag_tokens.radius_lg)
                    .border_1()
                    .border_color(drag_tokens.border)
                    .bg(drag_tokens.bg_card)
                    .shadow(vec![drag_tokens.shadow_lg.to_box_shadow()])
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.6))
                                    .font(drag_tokens.font(gpui::FontWeight::BOLD))
                                    .text_color(drag_tokens.text_primary)
                                    .child(format!(
                                        "{} · {}",
                                        crate::services::i18n::t("updater.status.available"),
                                        info.version
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(11.2))
                                    .text_color(drag_tokens.text_secondary)
                                    .child(subtitle),
                            ),
                    );
                if !self.update_busy {
                    card = card
                        .child(
                            div()
                                .id("update-install")
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(drag_tokens.radius_sm)
                                .bg(drag_tokens.accent)
                                .text_size(px(11.2))
                                .font(drag_tokens.font(gpui::FontWeight::BOLD))
                                .text_color(drag_tokens.accent_text)
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _event, _window, cx| {
                                        this.install_update(cx);
                                    }),
                                )
                                .child(crate::services::i18n::t("updater.download")),
                        )
                        .child(
                            div()
                                .id("update-dismiss")
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(drag_tokens.radius_sm)
                                .text_size(px(11.2))
                                .font(drag_tokens.font(gpui::FontWeight::BOLD))
                                .text_color(drag_tokens.text_secondary)
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _event, _window, cx| {
                                        this.dismiss_update(cx);
                                    }),
                                )
                                .child(crate::services::i18n::t("updater.notNow")),
                        );
                }
                div()
                    .id("update-banner")
                    .absolute()
                    .top(px(12.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(card)
                    .into_any_element()
            })
        };
        let ripple_overlay = self.theme_ripple.as_ref().and_then(|ripple| {
            let screenshot = ripple.screenshot.clone()?;
            let viewport = window.viewport_size();
            let width = f32::from(viewport.width);
            let height = f32::from(viewport.height);
            let origin_x = f32::from(ripple.origin.x);
            let origin_y = f32::from(ripple.origin.y);
            let dx = origin_x.max(width - origin_x);
            let dy = origin_y.max(height - origin_y);
            let max_radius = (dx * dx + dy * dy).sqrt() + 4.0;
            let id = ripple.id as usize;
            let build_canvas = move |progress: f32| {
                let t = progress.clamp(0.0, 1.0);
                let radius = 8.0 + (max_radius - 8.0) * t;
                let image = screenshot.clone();
                gpui::canvas(
                    |_bounds, _window, _cx| {},
                    move |bounds, _state: (), window, _cx| {
                        paint_old_outside_circle(
                            window,
                            bounds,
                            &image,
                            &RevealCircle {
                                origin_x,
                                origin_y,
                                radius,
                                width,
                                height,
                            },
                        );
                    },
                )
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
            };
            let initial = build_canvas(0.0);
            Some(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .overflow_hidden()
                    .child(
                        initial.with_animation(
                            ("theme-reveal", id),
                            Animation::new(Duration::from_millis(super::THEME_RIPPLE_MS))
                                .with_easing(|t| cubic_bezier(t, 0.4, 0.0, 0.2, 1.0)),
                            move |_this, progress| build_canvas(progress),
                        ),
                    ),
            )
        });

        div()
            .id("app-root")
            .relative()
            .size_full()
            .bg(self.tokens.bg_main)
            .font_family(self.tokens.effective_font_family())
            .text_color(self.tokens.text_primary)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.instance_drawer.dragging {
                    let height = f32::from(window.viewport_size().height);
                    this.instance_drawer.handle_drag_move(
                        f32::from(event.position.x),
                        f32::from(event.position.y),
                        height,
                    );
                    cx.notify();
                    return;
                }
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
                    // Un drag externo termina en MouseUp (Submit) o en Exited; el
                    // Ended posterior no llega a on_file_drop_exit y el overlay
                    // quedaba pegado si el on_drop no consumía el drop.
                    if this.drag_overlay {
                        this.drag_overlay = false;
                        cx.notify();
                    }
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
                    if this.instance_drawer.dragging {
                        let height = f32::from(window.viewport_size().height);
                        let should_close = this.instance_drawer.handle_drag_end(
                            f32::from(event.position.x),
                            f32::from(event.position.y),
                            height,
                        );
                        if should_close {
                            this.instance_drawer.close_drawer();
                        }
                        this.animate_instance_drawer(cx);
                        cx.notify();
                        return;
                    }
                    if !this.sidebar.dragging {
                        return;
                    }
                    this.sidebar.dragging = false;
                    this.sidebar.width_from = this.sidebar.width;
                    if this.sidebar.width > SIDEBAR_MIN_WIDTH + 0.5 {
                        this.sidebar.last_expanded_width = clamp_expanded_width(this.sidebar.width);
                    }
                    this.persist_sidebar();
                    cx.notify();
                }),
            )
            .child(main_layout::render(
                main_layout::MainLayoutProps {
                    tokens: &self.tokens,
                    background_image: self.background_image.as_ref(),
                    background_revision: self.background_revision,
                    view: self.view,
                    sidebar: sidebar_element,
                    instance_view,
                    profile_view: self.profile_view.as_ref().map(|view| {
                        view.clone()
                            .cached(gpui::StyleRefinement::default().size_full())
                            .into_any_element()
                    }),
                },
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
            .when_some(instance_drawer_element, |this, drawer| this.child(drawer))
            .when_some(create_modal, |this, modal| this.child(modal))
            .when_some(delete_modal, |this, modal| this.child(modal))
            .when_some(mrpack_modal, |this, modal| this.child(modal))
            .when_some(shortcut_modal, |this, modal| this.child(modal))
            .when_some(java_prompt_modal, |this, modal| this.child(modal))
            .when_some(modpack_update_modal, |this, modal| this.child(modal))
            .when_some(context_menu, |this, menu| this.child(menu))
            .when_some(sidebar_tooltip, |this, tooltip| this.child(tooltip))
            .when_some(market_deps_modal, |this, modal| this.child(modal))
            .when_some(ripple_overlay, |this, ripple| this.child(ripple))
            .when_some(update_banner, |this, banner| this.child(banner))
            .when(self.drag_overlay, |this| {
                this.child(drag_drop_overlay(&drag_tokens))
            })
            .on_drag_move::<gpui::ExternalPaths>(cx.listener(
                |this, event: &gpui::DragMoveEvent<gpui::ExternalPaths>, _window, cx| {
                    let candidate = event
                        .dragged_item()
                        .downcast_ref::<gpui::ExternalPaths>()
                        .is_some_and(|paths| {
                            paths
                                .paths()
                                .iter()
                                .any(|path| crate::services::theme_import::is_theme_candidate(path))
                        });
                    let active = candidate && event.bounds.contains(&event.event.position);
                    if this.drag_overlay != active {
                        this.drag_overlay = active;
                        cx.notify();
                    }
                },
            ))
            .on_file_drop_exit(
                cx.listener(|this, _event: &gpui::FileDropEvent, _window, cx| {
                    if this.drag_overlay {
                        this.drag_overlay = false;
                        cx.notify();
                    }
                }),
            )
            .on_drop::<gpui::ExternalPaths>(cx.listener(
                |this, paths: &gpui::ExternalPaths, _window, cx| {
                    if this.drag_overlay {
                        this.drag_overlay = false;
                        cx.notify();
                    }
                    this.import_dropped_themes(paths.paths().to_vec(), cx);
                },
            ))
    }
}

fn drag_drop_overlay(tokens: &crate::theme::Tokens) -> gpui::AnyElement {
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(tokens.bg_overlay)
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div().mb(px(16.0)).child(
                        svg()
                            .path("icons/instance/box.svg")
                            .size(px(48.0))
                            .text_color(tokens.text_primary),
                    ),
                )
                .child(
                    div()
                        .text_size(px(24.0))
                        .font(tokens.font(gpui::FontWeight::BOLD))
                        .text_color(tokens.text_primary)
                        .child(crate::services::i18n::t("main.dropOverlayTitle")),
                )
                .child(
                    div()
                        .mt(px(8.0))
                        .text_size(px(14.4))
                        .text_color(tokens.text_secondary)
                        .child(crate::services::i18n::t("main.dropOverlayDesc")),
                ),
        )
        .into_any_element()
}

#[derive(Clone, Copy)]
struct RevealCircle {
    origin_x: f32,
    origin_y: f32,
    radius: f32,
    width: f32,
    height: f32,
}

fn paint_old_outside_circle(
    window: &mut Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    image: &std::sync::Arc<gpui::RenderImage>,
    circle: &RevealCircle,
) {
    let RevealCircle {
        origin_x,
        origin_y,
        radius,
        width,
        height,
    } = *circle;
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let corner = |x: f32, y: f32| (x - origin_x).powi(2) + (y - origin_y).powi(2);
    let max_corner = corner(0.0, 0.0)
        .max(corner(width, 0.0))
        .max(corner(0.0, height))
        .max(corner(width, height));
    if radius * radius >= max_corner {
        return;
    }
    let strips = width.ceil().max(1.0) as usize;
    let strip_width = width / strips as f32;
    let base_x = f32::from(bounds.origin.x);
    let base_y = f32::from(bounds.origin.y);
    for index in 0..strips {
        let x0 = index as f32 * strip_width;
        let x1 = (x0 + strip_width).min(width);
        if x1 <= x0 {
            continue;
        }
        let mid = (x0 + x1) * 0.5 - origin_x;
        if mid.abs() >= radius {
            paint_strip(window, bounds, image, base_x + x0, base_y, x1 - x0, height);
        } else {
            let half = (radius * radius - mid * mid).max(0.0).sqrt();
            let top_end = (origin_y - half).clamp(0.0, height);
            let bottom_start = (origin_y + half).clamp(0.0, height);
            if top_end > 0.0 {
                paint_strip(window, bounds, image, base_x + x0, base_y, x1 - x0, top_end);
            }
            if bottom_start < height {
                paint_strip(
                    window,
                    bounds,
                    image,
                    base_x + x0,
                    base_y + bottom_start,
                    x1 - x0,
                    height - bottom_start,
                );
            }
        }
    }
}

fn paint_strip(
    window: &mut Window,
    image_bounds: gpui::Bounds<gpui::Pixels>,
    image: &std::sync::Arc<gpui::RenderImage>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) {
    let dest = gpui::Bounds::new(gpui::point(px(x), px(y)), gpui::size(px(width), px(height)));
    let _ = window.paint_image(
        dest,
        image_bounds,
        gpui::Corners::default(),
        image.clone(),
        0,
        false,
    );
}
