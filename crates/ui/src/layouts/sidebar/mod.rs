mod compact;
pub mod context_menu;
mod item;
pub mod tooltip;

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, InteractiveElement, IntoElement,
    MouseDownEvent, ParentElement, Pixels, RenderImage, SpringAnimation, SpringConfig,
    SpringPlayback, StatefulInteractiveElement, Styled, Window, div, percentage, px, svg,
};

use super::View;
use crate::services::downloads::DownloadItem;
use crate::services::instances::{ActiveUser, Instance, SidebarPrefs};
use crate::theme::Tokens;

pub const SIDEBAR_MIN_WIDTH: f32 = 70.0;
pub const SIDEBAR_MAX_WIDTH: f32 = 460.0;
pub const SIDEBAR_COMPACT_RATIO: f32 = 0.3;
pub const SIDEBAR_COMPACT_WIDTH: f32 =
    SIDEBAR_MIN_WIDTH + (SIDEBAR_MAX_WIDTH - SIDEBAR_MIN_WIDTH) * SIDEBAR_COMPACT_RATIO;
pub const SIDEBAR_DEFAULT_WIDTH: f32 = 260.0;

pub type ClickHandler = Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;
pub type ToggleHandler = Rc<dyn Fn(&mut Window, &mut App)>;
pub type HoverHandler =
    Rc<dyn Fn(Option<String>, bool, Option<Bounds<Pixels>>, &mut Window, &mut App)>;
pub type ResizeStartHandler = Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;
pub type ContextHandler = Rc<dyn Fn(String, f32, f32, &mut Window, &mut App)>;

#[derive(Clone)]
pub struct SidebarHandlers {
    pub on_select: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_hover: HoverHandler,
    pub on_create: ClickHandler,
    pub on_settings: ClickHandler,
    pub on_delete: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_edit: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_profile: ToggleHandler,
    pub on_toggle_tools: ToggleHandler,
    pub on_toggle_downloads: ToggleHandler,
    pub on_toggle_compact: ToggleHandler,
    pub on_resize_start: ResizeStartHandler,
    pub on_context: ContextHandler,
    pub on_measure_tools: Rc<dyn Fn(f32, &mut Window, &mut App)>,
}

pub struct SidebarState {
    pub width: f32,
    pub last_expanded_width: f32,
    pub dragging: bool,
    pub drag_start_x: Pixels,
    pub drag_start_width: f32,
    pub tools_open: bool,
    pub tools_height: f32,
    pub downloads_open: bool,
    pub width_from: f32,
}

impl SidebarState {
    pub fn from_prefs(prefs: &SidebarPrefs) -> Self {
        let width = prefs
            .sidebar_width
            .map(clamp_sidebar_width)
            .unwrap_or(SIDEBAR_DEFAULT_WIDTH);
        let width = if width <= SIDEBAR_COMPACT_WIDTH {
            SIDEBAR_MIN_WIDTH
        } else {
            width
        };
        let last_expanded_width = prefs
            .sidebar_last_width
            .map(clamp_expanded_width)
            .unwrap_or_else(|| {
                if width > SIDEBAR_COMPACT_WIDTH {
                    width
                } else {
                    SIDEBAR_DEFAULT_WIDTH
                }
            });
        Self {
            width,
            last_expanded_width,
            dragging: false,
            drag_start_x: px(0.0),
            drag_start_width: width,
            tools_open: prefs.tools_open.unwrap_or(true),
            tools_height: 0.0,
            downloads_open: prefs.downloads_open.unwrap_or(false),
            width_from: width,
        }
    }

    pub fn is_compact(&self) -> bool {
        self.width <= SIDEBAR_COMPACT_WIDTH
    }

    pub fn toggle_compact(&mut self) {
        let previous = self.width;
        if self.width <= SIDEBAR_MIN_WIDTH + 0.5 {
            self.width = self.last_expanded_width;
        } else {
            self.last_expanded_width = clamp_expanded_width(self.width);
            self.width = SIDEBAR_MIN_WIDTH;
        }
        self.width_from = previous;
    }

    pub fn prefs(&self) -> SidebarPrefs {
        SidebarPrefs {
            sidebar_width: Some(self.width),
            sidebar_last_width: Some(self.last_expanded_width),
            tools_open: Some(self.tools_open),
            downloads_open: Some(self.downloads_open),
        }
    }
}

pub fn clamp_sidebar_width(width: f32) -> f32 {
    width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH)
}

pub fn clamp_expanded_width(width: f32) -> f32 {
    width.clamp(SIDEBAR_COMPACT_WIDTH + 1.0, SIDEBAR_MAX_WIDTH)
}

fn spinning_loader(
    id: impl Into<gpui::ElementId> + 'static,
    size: f32,
    color: gpui::Hsla,
) -> AnyElement {
    svg()
        .path("icons/ui/loader.svg")
        .size(px(size))
        .text_color(color)
        .with_animation(
            id,
            Animation::new(Duration::from_millis(700)).repeat_synced(),
            |svg, delta| svg.with_transformation(gpui::Transformation::rotate(percentage(delta))),
        )
        .into_any_element()
}

fn download_item(tokens: &Tokens, item: &DownloadItem) -> AnyElement {
    let has_error = item.error.is_some();
    let percent = item.progress.round().clamp(0.0, 100.0) as i32;
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .flex_1()
                .min_w(px(0.0))
                .when(has_error, |this| {
                    this.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(10.0))
                            .rounded_full()
                            .bg(tokens.error)
                            .text_size(px(7.0))
                            .text_color(tokens.on_error)
                            .child("!"),
                    )
                })
                .when(!has_error && item.done, |this| {
                    this.child(
                        svg()
                            .path("icons/ui/check.svg")
                            .size(px(10.0))
                            .text_color(tokens.success),
                    )
                })
                .when(!has_error && !item.done, |this| {
                    this.child(spinning_loader(
                        format!("download-item-loader-{}", item.key),
                        10.0,
                        tokens.text_muted,
                    ))
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font(tokens.font(tokens.font_weight_bold))
                                .text_color(tokens.text_primary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(item.label.clone()),
                        )
                        .when_some(
                            item.status.clone().filter(|_| !item.done && !has_error),
                            |this, status| {
                                this.child(
                                    div()
                                        .text_size(px(9.6))
                                        .text_color(tokens.text_muted)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(status),
                                )
                            },
                        ),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(10.4))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(if has_error {
                    tokens.error
                } else if item.done {
                    tokens.success
                } else {
                    tokens.text_muted
                })
                .child(if has_error {
                    "error".to_string()
                } else {
                    format!("{percent}%")
                }),
        );

    let mut container = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .border_b_1()
        .border_color(tokens.border)
        .when(has_error, |this| this.bg(tokens.error_rgb.with_alpha(0.05)))
        .child(header);
    if let Some(error) = item.error.as_ref() {
        container = container.child(
            div()
                .text_size(px(10.4))
                .text_color(tokens.error)
                .child(error.clone()),
        );
    } else {
        container =
            container.child(
                div()
                    .w_full()
                    .h(px(3.0))
                    .rounded(px(2.0))
                    .bg(tokens.bg_input)
                    .overflow_hidden()
                    .child(div().h_full().w(gpui::relative(percent as f32 / 100.0)).bg(
                        if item.done {
                            tokens.success
                        } else {
                            tokens.accent
                        },
                    )),
            );
    }
    container.into_any_element()
}

pub fn render(
    tokens: &Tokens,
    state: &SidebarState,
    view: View,
    instances: &[Instance],
    selected: Option<&str>,
    hovered: Option<&str>,
    user: &ActiveUser,
    avatar: Option<&Arc<RenderImage>>,
    downloads: &[DownloadItem],
    handlers: &SidebarHandlers,
) -> AnyElement {
    let compact = state.is_compact();

    let container = div()
        .relative()
        .flex()
        .h_full()
        .w(px(state.width))
        .flex_shrink_0()
        .border_r_1()
        .border_color(tokens.border)
        .bg(tokens.bg_sidebar)
        .text_color(tokens.text_primary)
        .font(tokens.font(tokens.font_weight_normal));

    let container = match tokens.sidebar_gradient.as_ref() {
        Some(gradient) if gradient.stops.len() >= 2 => {
            let first = gradient.stops[0];
            let last = *gradient.stops.last().unwrap_or(&first);
            container.bg(gpui::linear_gradient(
                gradient.angle,
                gpui::linear_color_stop(first.1, first.0),
                gpui::linear_color_stop(last.1, last.0),
            ))
        }
        _ => container,
    };

    let content = if compact {
        compact::render(
            tokens,
            instances,
            selected,
            hovered,
            user,
            avatar,
            compact::CompactHandlers {
                on_select: handlers.on_select.clone(),
                on_hover: handlers.on_hover.clone(),
                on_create: handlers.on_create.clone(),
                on_settings: handlers.on_settings.clone(),
                on_profile: handlers.on_profile.clone(),
                on_context: handlers.on_context.clone(),
            },
        )
    } else {
        render_normal(
            tokens, state, view, instances, selected, hovered, user, avatar, downloads, handlers,
        )
    };

    let container = container.child(content);
    let from = state.width_from;
    let to = state.width;
    let playback = if state.dragging {
        SpringPlayback::Completed
    } else {
        SpringPlayback::Running
    };
    container
        .with_spring(
            "sidebar-width",
            SpringAnimation::new(SpringConfig::new(280.0, 33.0, 1.0))
                .playback(playback)
                .to(to)
                .from(from),
            move |this, width| this.w(px(width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH))),
        )
        .into_any_element()
}

fn animated_edge(
    state: &SidebarState,
    offset: f32,
    base_id: &'static str,
    element: gpui::Stateful<gpui::Div>,
) -> AnyElement {
    let from = state.width_from + offset;
    let to = state.width + offset;
    let playback = if state.dragging {
        SpringPlayback::Completed
    } else {
        SpringPlayback::Running
    };
    element
        .with_spring(
            base_id,
            SpringAnimation::new(SpringConfig::new(280.0, 33.0, 1.0))
                .playback(playback)
                .to(to)
                .from(from),
            move |this, left| this.left(px(left)),
        )
        .into_any_element()
}

pub fn render_resize_handle(
    tokens: &Tokens,
    state: &SidebarState,
    resize_start: ResizeStartHandler,
) -> AnyElement {
    if state.is_compact() {
        return div().into_any_element();
    }
    let handle = div()
        .id("sidebar-resize-handle")
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .left(px(state.width - 4.0))
        .w(px(8.0))
        .cursor_col_resize()
        .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
            resize_start(event, window, cx)
        })
        .hover(|style| style.bg(tokens.accent.opacity(0.25)));
    animated_edge(state, -4.0, "sidebar-handle", handle)
}

pub fn render_toggle(
    tokens: &Tokens,
    state: &SidebarState,
    compact_click: ToggleHandler,
) -> AnyElement {
    let compact = state.is_compact();
    let toggle = div()
        .id("sidebar-toggle")
        .absolute()
        .top(gpui::relative(0.5))
        .mt(px(-14.0))
        .left(px(state.width - 12.0))
        .flex()
        .items_center()
        .justify_center()
        .w(px(24.0))
        .h(px(28.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_sidebar)
        .shadow(vec![tokens.shadow_sm.to_box_shadow()])
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(tokens.bg_item_active)
                .text_color(tokens.text_primary)
        })
        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            compact_click(window, cx)
        })
        .child(
            svg()
                .path(if compact {
                    "icons/ui/chevron-right.svg"
                } else {
                    "icons/ui/chevron-left.svg"
                })
                .size(px(14.0))
                .text_color(tokens.text_secondary),
        );
    animated_edge(state, -12.0, "sidebar-toggle", toggle)
}

fn render_normal(
    tokens: &Tokens,
    state: &SidebarState,
    view: View,
    instances: &[Instance],
    selected: Option<&str>,
    hovered: Option<&str>,
    user: &ActiveUser,
    avatar: Option<&Arc<RenderImage>>,
    downloads: &[DownloadItem],
    handlers: &SidebarHandlers,
) -> AnyElement {
    let on_create = handlers.on_create.clone();
    let on_settings = handlers.on_settings.clone();
    let on_delete = handlers.on_delete.clone();
    let on_edit = handlers.on_edit.clone();
    let toggle_tools = handlers.on_toggle_tools.clone();
    let toggle_downloads = handlers.on_toggle_downloads.clone();

    let tool_button = |tokens: &Tokens,
                       icon: &'static str,
                       label: &'static str,
                       active: bool,
                       handler: ClickHandler| {
        div()
            .id(label)
            .flex()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(if active {
                tokens.border_hover
            } else {
                tokens.border
            })
            .text_size(px(11.2))
            .font(tokens.font(gpui::FontWeight(500.0)))
            .text_color(if active {
                tokens.text_primary
            } else {
                tokens.text_secondary
            })
            .when(active, |this| this.bg(tokens.bg_item_active))
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(tokens.bg_item_active)
                    .text_color(tokens.text_primary)
            })
            .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                handler(event, window, cx)
            })
            .child(
                svg()
                    .path(icon.to_string())
                    .size(px(14.0))
                    .text_color(tokens.text_secondary),
            )
            .child(label)
            .into_any_element()
    };

    let instances_list = div()
        .id("sidebar-instance-list")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .p(px(2.0))
        .overflow_y_scroll()
        .when(instances.is_empty(), |this| {
            this.child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .p(px(10.0))
                    .mt(px(4.0))
                    .rounded(tokens.radius)
                    .border_1()
                    .border_dashed()
                    .border_color(tokens.border)
                    .text_size(px(11.2))
                    .text_color(tokens.text_muted)
                    .child("Sin instancias"),
            )
        })
        .children(instances.iter().map(|instance| {
            item::render(
                tokens,
                instance,
                selected == Some(instance.uuid.as_str()),
                hovered == Some(instance.uuid.as_str()),
                handlers.on_select.clone(),
                handlers.on_hover.clone(),
                on_delete.clone(),
                on_edit.clone(),
                handlers.on_context.clone(),
            )
        }));

    let active_downloads = downloads
        .iter()
        .filter(|item| !item.done && item.error.is_none())
        .count();
    let done_downloads = downloads
        .iter()
        .filter(|item| item.done && item.error.is_none())
        .count();
    let downloads_label = if active_downloads > 0 {
        "DESCARGANDO".to_string()
    } else if done_downloads > 0 {
        format!("{done_downloads} COMPLETADAS")
    } else {
        "SIN DESCARGAS".to_string()
    };

    let downloads_header = div()
        .id("downloads-header")
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .rounded(tokens.radius_sm)
        .cursor_pointer()
        .hover(|style| style.bg(tokens.surface_selected))
        .when(state.downloads_open, |this| {
            this.border_b_1().border_color(tokens.border)
        })
        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
            toggle_downloads(window, cx)
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .flex_1()
                .min_w(px(0.0))
                .child(if active_downloads > 0 {
                    spinning_loader("downloads-header-loader", 18.0, tokens.text_primary)
                } else if done_downloads > 0 {
                    svg()
                        .path("icons/ui/check-circle.svg")
                        .size(px(18.0))
                        .text_color(tokens.success)
                        .into_any_element()
                } else {
                    svg()
                        .path("icons/ui/download.svg")
                        .size(px(18.0))
                        .text_color(tokens.text_primary)
                        .into_any_element()
                })
                .child(
                    div()
                        .text_size(px(12.0))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .child(downloads_label),
                ),
        )
        .child(
            svg()
                .path(if state.downloads_open {
                    "icons/ui/chevron-down.svg"
                } else {
                    "icons/ui/chevron-right.svg"
                })
                .size(px(16.0))
                .text_color(tokens.accent),
        );

    let downloads_content: AnyElement = if downloads.is_empty() {
        div()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(130.0))
            .p(px(16.0))
            .text_size(px(10.9))
            .text_color(tokens.text_muted)
            .child("Las versiones descargadas aparecerán aquí")
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .w_full()
            .children(downloads.iter().map(|item| download_item(tokens, item)))
            .into_any_element()
    };

    let downloads_body = {
        let open = state.downloads_open;
        let content_height = if downloads.is_empty() {
            130.0
        } else {
            (downloads.len() as f32 * 68.0).clamp(60.0, 340.0)
        };
        let target = if open { content_height } else { 0.0 };
        div()
            .w_full()
            .overflow_hidden()
            .child(downloads_content)
            .with_spring(
                "sidebar-downloads-height",
                SpringAnimation::new(SpringConfig::new(520.0, 45.0, 1.0))
                    .to(target)
                    .from(target),
                move |this, height| this.h(px(height.clamp(0.0, 340.0))),
            )
            .into_any_element()
    };

    let tools_content = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(px(4.0))
        .w_full()
        .px(px(10.0))
        .pt(px(4.0))
        .pb(px(10.0))
        .child(tool_button(
            tokens,
            "icons/nav/create.svg",
            "Crear Instancia",
            false,
            on_create,
        ))
        .child(tool_button(
            tokens,
            "icons/nav/settings.svg",
            "Ajustes",
            view == View::Settings,
            on_settings,
        ));

    let full_tools_height = state.tools_height;
    let tools_open = state.tools_open;
    let on_measure_tools = handlers.on_measure_tools.clone();
    let tools_body = div()
        .w_full()
        .overflow_hidden()
        .child(tools_content)
        .on_children_prepainted(move |bounds, window, cx| {
            if let Some(bounds) = bounds.first() {
                let height = f32::from(bounds.size.height);
                if (height - full_tools_height).abs() > 0.5 {
                    on_measure_tools(height, window, cx);
                }
            }
        });
    let tools_body = if tools_open && full_tools_height <= 0.0 {
        tools_body.into_any_element()
    } else {
        tools_body
            .with_spring(
                "sidebar-tools-height",
                SpringAnimation::new(SpringConfig::new(600.0, 49.0, 1.0))
                    .to(if tools_open { full_tools_height } else { 0.0 })
                    .from(if tools_open { full_tools_height } else { 0.0 }),
                move |this, height| this.h(px(height.clamp(0.0, full_tools_height))),
            )
            .into_any_element()
    };

    let tools_section = div()
        .flex()
        .flex_col()
        .w_full()
        .bg(tokens.bg_card)
        .border_b_1()
        .border_color(tokens.border)
        .child(
            div()
                .id("tools-header")
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(tokens.radius_sm)
                .cursor_pointer()
                .hover(|style| style.bg(tokens.surface_selected))
                .when(state.tools_open, |this| {
                    this.border_b_1().border_color(tokens.border)
                })
                .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                    toggle_tools(window, cx)
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            svg()
                                .path("icons/nav/sliders.svg")
                                .size(px(18.0))
                                .text_color(tokens.text_secondary),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font(tokens.font(tokens.font_weight_bold))
                                .text_color(tokens.text_primary)
                                .child("HERRAMIENTAS"),
                        ),
                )
                .child(
                    svg()
                        .path(if state.tools_open {
                            "icons/ui/chevron-down.svg"
                        } else {
                            "icons/ui/chevron-right.svg"
                        })
                        .size(px(16.0))
                        .text_color(tokens.accent),
                ),
        )
        .child(tools_body);

    let sections = div()
        .flex()
        .flex_col()
        .w(px((state.width - 1.0).max(0.0)))
        .ml(px(-12.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .border_b_1()
                .border_color(tokens.border)
                .child(downloads_header)
                .child(downloads_body),
        )
        .child(tools_section);

    let sidebar_inner = div()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .px(px(12.0))
        .pt(px(14.0))
        .min_h(px(0.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pb(px(10.0))
                .mb(px(6.0))
                .border_b_1()
                .border_color(tokens.border)
                .child(
                    div()
                        .text_size(px(10.4))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_secondary)
                        .child("CUBICLAUNCHER"),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .py(px(4.0))
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(10.4))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_secondary)
                        .child("TUS INSTANCIAS"),
                )
                .child(instances_list),
        )
        .child(sections)
        .child(item::user_profile(
            tokens,
            user,
            avatar,
            state.width - 1.0,
            handlers.on_profile.clone(),
        ));

    sidebar_inner.into_any_element()
}
