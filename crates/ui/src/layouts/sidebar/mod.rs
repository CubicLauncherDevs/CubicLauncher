mod compact;
mod item;

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, ElementId, InteractiveElement,
    IntoElement, MouseDownEvent, ParentElement, Pixels, SharedString, StatefulInteractiveElement,
    Styled, Window, div, ease_in_out, px, svg,
};

use super::View;
use crate::services::instances::{ActiveUser, Instance, SidebarPrefs};
use crate::theme::Tokens;

pub const SIDEBAR_MIN_WIDTH: f32 = 70.0;
pub const SIDEBAR_MAX_WIDTH: f32 = 460.0;
pub const SIDEBAR_COMPACT_RATIO: f32 = 0.3;
pub const SIDEBAR_COMPACT_WIDTH: f32 =
    SIDEBAR_MIN_WIDTH + (SIDEBAR_MAX_WIDTH - SIDEBAR_MIN_WIDTH) * SIDEBAR_COMPACT_RATIO;
pub const SIDEBAR_DEFAULT_WIDTH: f32 = 260.0;

pub type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub type ToggleHandler = Rc<dyn Fn(&mut Window, &mut App)>;
pub type HoverHandler = Rc<dyn Fn(Option<String>, bool, &mut Window, &mut App)>;
pub type ResizeStartHandler = Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;

#[derive(Clone)]
pub struct SidebarHandlers {
    pub on_select: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_hover: Rc<dyn Fn(Option<String>, bool, &mut Window, &mut App)>,
    pub on_create: ClickHandler,
    pub on_versions: ClickHandler,
    pub on_settings: ClickHandler,
    pub on_toggle_tools: ToggleHandler,
    pub on_toggle_downloads: ToggleHandler,
    pub on_toggle_compact: ToggleHandler,
    pub on_resize_start: ResizeStartHandler,
}

pub struct SidebarState {
    pub width: f32,
    pub last_expanded_width: f32,
    pub dragging: bool,
    pub drag_start_x: Pixels,
    pub drag_start_width: f32,
    pub tools_open: bool,
    pub downloads_open: bool,
    pub tools_animation: u64,
    pub downloads_animation: u64,
    pub width_animation: u64,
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
            downloads_open: prefs.downloads_open.unwrap_or(false),
            tools_animation: 0,
            downloads_animation: 0,
            width_animation: 0,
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
        self.width_animation = self.width_animation.wrapping_add(1);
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

pub fn render(
    tokens: &Tokens,
    state: &SidebarState,
    view: View,
    instances: &[Instance],
    selected: Option<&str>,
    hovered: Option<&str>,
    user: &ActiveUser,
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
            compact::CompactHandlers {
                on_select: handlers.on_select.clone(),
                on_hover: handlers.on_hover.clone(),
                on_create: handlers.on_create.clone(),
                on_versions: handlers.on_versions.clone(),
                on_settings: handlers.on_settings.clone(),
            },
        )
    } else {
        render_normal(
            tokens,
            state,
            view,
            instances,
            selected,
            hovered,
            user,
            handlers,
        )
    };

    let container = container.child(content);
    if state.width_animation == 0 {
        container.into_any_element()
    } else {
        let from = state.width_from;
        let to = state.width;
        container
            .with_animation(
                ElementId::Name(SharedString::from(format!(
                    "sidebar-width-{}",
                    state.width_animation
                ))),
                Animation::new(Duration::from_millis(320)).with_easing(sidebar_easing),
                move |this, delta| {
                    let width = from + (to - from) * sidebar_easing(delta);
                    this.w(px(width))
                },
            )
            .into_any_element()
    }
}

fn sidebar_easing(delta: f32) -> f32 {
    let x = delta.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(4)
}

fn animated_edge(
    state: &SidebarState,
    offset: f32,
    base_id: &'static str,
    element: gpui::Stateful<gpui::Div>,
) -> AnyElement {
    if state.width_animation == 0 {
        return element.into_any_element();
    }
    let from = state.width_from + offset;
    let to = state.width + offset;
    element
        .with_animation(
            ElementId::Name(SharedString::from(format!(
                "{base_id}-{}",
                state.width_animation
            ))),
            Animation::new(Duration::from_millis(320)).with_easing(sidebar_easing),
            move |this, delta| {
                let left = from + (to - from) * sidebar_easing(delta);
                this.left(px(left))
            },
        )
        .into_any_element()
}

pub fn render_resize_handle(
    tokens: &Tokens,
    state: &SidebarState,
    resize_start: ResizeStartHandler,
) -> AnyElement {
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
        .on_click(move |_event, window, cx| compact_click(window, cx))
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
    handlers: &SidebarHandlers,
) -> AnyElement {
    let on_create = handlers.on_create.clone();
    let on_versions = handlers.on_versions.clone();
    let on_settings = handlers.on_settings.clone();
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
            .on_click(move |event, window, cx| handler(event, window, cx))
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
            )
        }));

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
            this.border_b_1()
                .border_color(tokens.border)
        })
        .on_click(move |_event, window, cx| toggle_downloads(window, cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .flex_1()
                .min_w(px(0.0))
                .child(
                    svg()
                        .path("icons/ui/download.svg")
                        .size(px(18.0))
                        .text_color(tokens.text_primary),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .child("SIN DESCARGAS"),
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

    let downloads_content = div()
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(130.0))
        .p(px(16.0))
        .text_size(px(10.9))
        .text_color(tokens.text_muted)
        .child("Las versiones descargadas aparecerán aquí");

    let downloads_body = {
        let open = state.downloads_open;
        let wrapper = div()
            .w_full()
            .overflow_hidden()
            .child(downloads_content);
        if state.downloads_animation == 0 {
            wrapper
                .h(px(if open { 130.0 } else { 0.0 }))
                .into_any_element()
        } else {
            wrapper
                .with_animation(
                    ElementId::Name(SharedString::from(format!(
                        "downloads-{open}-{}",
                        state.downloads_animation
                    ))),
                    Animation::new(Duration::from_millis(180)).with_easing(ease_in_out),
                    move |this, delta| {
                        let progress = if open { delta } else { 1.0 - delta };
                        this.h(px(130.0 * progress))
                    },
                )
                .into_any_element()
        }
    };

    let tools_content = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .w_full()
        .px(px(10.0))
        .pt(px(4.0))
        .pb(px(10.0))
        .child(tool_button(
            tokens,
            "icons/nav/create.svg",
            "Crear Instancia",
            view == View::CreateInstance,
            on_create,
        ))
        .child(tool_button(
            tokens,
            "icons/ui/download.svg",
            "Descargar versiones",
            view == View::Versions,
            on_versions,
        ))
        .child(tool_button(
            tokens,
            "icons/nav/settings.svg",
            "Ajustes",
            view == View::Settings,
            on_settings,
        ));

    let tools_body = {
        let open = state.tools_open;
        let wrapper = div()
            .w_full()
            .overflow_hidden()
            .child(tools_content);
        if state.tools_animation == 0 {
            wrapper
                .h(px(if open { 108.0 } else { 0.0 }))
                .into_any_element()
        } else {
            wrapper
                .with_animation(
                    ElementId::Name(SharedString::from(format!(
                        "tools-{open}-{}",
                        state.tools_animation
                    ))),
                    Animation::new(Duration::from_millis(150)).with_easing(ease_in_out),
                    move |this, delta| {
                        let progress = if open { delta } else { 1.0 - delta };
                        this.h(px(108.0 * progress))
                    },
                )
                .into_any_element()
        }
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
                .on_click(move |_event, window, cx| toggle_tools(window, cx))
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
                )
                .child(div().size(px(7.0)).rounded_full().bg(tokens.success)),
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
        .child(item::user_profile(tokens, user, state.width - 1.0));

    sidebar_inner.into_any_element()
}
