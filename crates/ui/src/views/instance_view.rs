use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, App, ElementId, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, SharedString, SpringAnimation, SpringConfig,
    StatefulInteractiveElement, Styled, StyledImage, Transformation, Window, canvas, div, img,
    percentage, point, px, svg,
};

use crate::services::instances::{Instance, InstanceIcon};
use crate::services::launch::LaunchStatus;
use crate::theme::{Shadow, Tokens};

pub type BoolHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;
pub type ActionHoverHandler = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;
pub type ClickHandler = Rc<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>;

pub struct InstanceViewState {
    pub nav_hovered: bool,
    pub status_hovered: bool,
    pub action_hovered: Option<usize>,
    pub play_hovered: bool,
    pub play_pressed: bool,
    pub download_progress: Option<f32>,
    pub launch: LaunchStatus,
    pub last_log: Option<String>,
}

pub struct InstanceViewHandlers {
    pub on_nav_hover: BoolHandler,
    pub on_status_hover: BoolHandler,
    pub on_action_hover: ActionHoverHandler,
    pub on_play_hover: BoolHandler,
    pub on_play_pressed: BoolHandler,
    pub on_play: ClickHandler,
    pub on_open_dir: Rc<dyn Fn(Option<&'static str>, &mut Window, &mut App)>,
}

pub fn render(
    tokens: &Tokens,
    instance: &Instance,
    state: &InstanceViewState,
    handlers: &InstanceViewHandlers,
    available_width: f32,
) -> AnyElement {
    let padding = if available_width < 400.0 {
        12.0
    } else if available_width < 700.0 {
        16.0
    } else {
        24.0
    };
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .child(header(tokens, instance, state, handlers, available_width))
        .child(
            div()
                .relative()
                .flex()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
                .p(px(padding))
                .child(nav_card(
                    tokens,
                    instance,
                    state,
                    handlers,
                    available_width,
                    padding,
                )),
        )
        .into_any_element()
}

fn loader_logo(loader: &str) -> &'static str {
    match loader.to_lowercase().as_str() {
        "fabric" => "images/instances/fabric.png",
        "forge" => "images/instances/forge.png",
        "neoforge" => "images/instances/neoforged.png",
        "quilt" => "images/instances/quilt.png",
        "optifine" => "images/instances/optifine.png",
        _ => "images/instances/vanilla.png",
    }
}

fn format_playtime(seconds: u64) -> String {
    if seconds < 60 {
        return format!("{seconds} s");
    }
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{days} d"));
    }
    if hours > 0 {
        parts.push(format!("{hours} h"));
    }
    if minutes > 0 {
        parts.push(format!("{minutes} min"));
    }
    parts.join(" ")
}

fn progress_border(progress: f32, color: gpui::Hsla, radius: f32) -> AnyElement {
    let progress = progress.clamp(0.0, 1.0);
    canvas(
        move |_bounds, _window, _cx| progress,
        move |bounds, progress, window, _cx| {
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            if width <= 0.0 || height <= 0.0 || progress <= 0.0 {
                return;
            }
            let inset = 1.0;
            let left = f32::from(bounds.left()) + inset;
            let top = f32::from(bounds.top()) + inset;
            let right = left + width - inset * 2.0;
            let bottom = top + height - inset * 2.0;
            let inner_width = right - left;
            let inner_height = bottom - top;
            let radius = radius
                .min(inner_width / 2.0)
                .min(inner_height / 2.0)
                .max(0.0);
            let perimeter = 2.0 * (inner_width - 2.0 * radius)
                + 2.0 * (inner_height - 2.0 * radius)
                + 2.0 * std::f32::consts::PI * radius;
            let dash = perimeter * progress;
            if dash <= 0.01 {
                return;
            }
            let mut builder = gpui::PathBuilder::stroke(px(2.0))
                .dash_array(&[px(dash), px(perimeter + 4.0)]);
            builder.move_to(point(px(left + radius), px(top)));
            builder.line_to(point(px(right - radius), px(top)));
            builder.arc_to(
                point(px(radius), px(radius)),
                px(0.0),
                false,
                true,
                point(px(right), px(top + radius)),
            );
            builder.line_to(point(px(right), px(bottom - radius)));
            builder.arc_to(
                point(px(radius), px(radius)),
                px(0.0),
                false,
                true,
                point(px(right - radius), px(bottom)),
            );
            builder.line_to(point(px(left + radius), px(bottom)));
            builder.arc_to(
                point(px(radius), px(radius)),
                px(0.0),
                false,
                true,
                point(px(left), px(bottom - radius)),
            );
            builder.line_to(point(px(left), px(top + radius)));
            builder.arc_to(
                point(px(radius), px(radius)),
                px(0.0),
                false,
                true,
                point(px(left + radius), px(top)),
            );
            builder.close();
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .top(px(0.0))
    .left(px(0.0))
    .size_full()
    .into_any_element()
}

fn lerp_hsla(a: gpui::Hsla, b: gpui::Hsla, t: f32) -> gpui::Hsla {
    let mut delta_h = b.h - a.h;
    if delta_h > 0.5 {
        delta_h -= 1.0;
    } else if delta_h < -0.5 {
        delta_h += 1.0;
    }
    gpui::Hsla {
        h: (a.h + delta_h * t).rem_euclid(1.0),
        s: a.s + (b.s - a.s) * t,
        l: a.l + (b.l - a.l) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn lerp_shadow(a: Shadow, b: Shadow, t: f32) -> Shadow {
    let lerp = |from: gpui::Pixels, to: gpui::Pixels| {
        px(f32::from(from) + (f32::from(to) - f32::from(from)) * t)
    };
    Shadow {
        offset_x: lerp(a.offset_x, b.offset_x),
        offset_y: lerp(a.offset_y, b.offset_y),
        blur: lerp(a.blur, b.blur),
        spread: lerp(a.spread, b.spread),
        color: lerp_hsla(a.color, b.color, t),
        inset: a.inset,
    }
}

fn header(
    tokens: &Tokens,
    instance: &Instance,
    state: &InstanceViewState,
    handlers: &InstanceViewHandlers,
    available_width: f32,
) -> AnyElement {
    let icon = match instance.icon.as_ref() {
        Some(InstanceIcon::Asset(path)) => img(path.clone())
            .object_fit(ObjectFit::Contain)
            .size(px(36.0))
            .rounded(px(6.0))
            .into_any_element(),
        Some(InstanceIcon::File(path)) => img(path.clone())
            .object_fit(ObjectFit::Contain)
            .size(px(36.0))
            .rounded(px(6.0))
            .into_any_element(),
        None => svg()
            .path("icons/brand/cubic.svg")
            .size(px(36.0))
            .text_color(tokens.text_primary)
            .into_any_element(),
    };

    let header_bg = div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .w_full()
        .h(px(180.0))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .w_full()
                .h(px(54.0))
                .bg(tokens.bg_sidebar),
        )
        .child(
            div()
                .absolute()
                .top(px(54.0))
                .left(px(0.0))
                .w_full()
                .h(px(90.0))
                .bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(tokens.bg_sidebar, 0.0),
                    gpui::linear_color_stop(tokens.bg_sidebar.opacity(0.0), 1.0),
                )),
        );

    let action_button = |index: usize,
                         path: &'static str,
                         label: &'static str,
                         sub_dir: Option<&'static str>| {
        let hovered = state.action_hovered == Some(index);
        let hover_handler = handlers.on_action_hover.clone();
        let open_dir = handlers.on_open_dir.clone();
        let label = div()
            .flex_shrink_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(9.5))
            .font(tokens.font(gpui::FontWeight(500.0)))
            .child(label)
            .with_spring(
                ElementId::Name(SharedString::from(format!("instance-action-{index}"))),
                SpringAnimation::new(SpringConfig::new(110.0, 21.0, 1.0))
                    .to(if hovered { 1.0 } else { 0.0 })
                    .from(0.0),
                move |this, progress| {
                    let factor = progress.clamp(0.0, 1.0);
                    this.max_w(px(120.0 * factor))
                        .ml(px(4.0 * factor))
                        .opacity(factor)
                },
            )
            .into_any_element();

        div()
            .id(("instance-action", index))
            .flex()
            .items_center()
            .justify_center()
            .h(px(30.0))
            .px(px(6.0))
            .rounded(px(7.0))
            .border_1()
            .border_color(tokens.border)
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(tokens.bg_card)
                    .border_color(tokens.text_tertiary)
            })
            .on_hover(move |is_hovered, window, cx| {
                hover_handler(index, *is_hovered, window, cx);
            })
            .on_click(move |_event, window, cx| {
                open_dir(sub_dir, window, cx);
            })
            .child(
                svg()
                    .path(path.to_string())
                    .size(px(15.0))
                    .flex_shrink_0()
                    .text_color(tokens.text_tertiary),
            )
            .child(label)
            .into_any_element()
    };

    let title_row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .w_full()
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .flex_1()
                .min_w(px(0.0))
                .child(icon)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(32.0))
                        .font(gpui::Font {
                            family: tokens.font_family.clone(),
                            weight: gpui::FontWeight(800.0),
                            ..Default::default()
                        })
                        .text_color(tokens.text_primary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(instance.name.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .flex_shrink_0()
                .child(action_button(
                    0,
                    "icons/instance/folder.svg",
                    "Abrir Carpeta",
                    None,
                ))
                .child(action_button(
                    1,
                    "icons/instance/grid.svg",
                    "Mods",
                    Some("mods"),
                ))
                .child(action_button(
                    2,
                    "icons/instance/image.svg",
                    "Capturas",
                    Some("screenshots"),
                ))
                .child(action_button(
                    3,
                    "icons/instance/resources.svg",
                    "Recursos",
                    Some("resourcepacks"),
                ))
                .child(action_button(
                    4,
                    "icons/instance/code.svg",
                    "Registros",
                    Some("logs"),
                )),
        );

    let (status_label, status_color) = match &state.launch {
        LaunchStatus::Starting => ("Iniciando", tokens.status_starting),
        LaunchStatus::Started => ("Version iniciada", tokens.status_started),
        LaunchStatus::Error(_) => ("Error", tokens.error),
        LaunchStatus::Idle => ("Inactivo", tokens.text_tertiary),
    };
    let error_message = match &state.launch {
        LaunchStatus::Error(message) => Some(message.clone()),
        _ => None,
    };
    let is_error = error_message.is_some();
    let snippet_text = error_message
        .clone()
        .or_else(|| state.last_log.clone())
        .unwrap_or_else(|| "nada por aqui ^_^".to_string());

    let downloading = state.download_progress.is_some()
        && matches!(state.launch, LaunchStatus::Idle | LaunchStatus::Error(_));
    let (button_label, show_play, button_disabled) = match &state.launch {
        LaunchStatus::Starting => ("INICIANDO...", false, true),
        LaunchStatus::Started => ("FORZAR CIERRE", false, false),
        LaunchStatus::Idle | LaunchStatus::Error(_) if downloading => {
            ("DESCARGANDO VERSIÓN", false, true)
        }
        LaunchStatus::Idle | LaunchStatus::Error(_) => ("JUGAR", true, false),
    };
    let play_handler = handlers.on_play.clone();
    let play_hover = handlers.on_play_hover.clone();
    let play_pressed = handlers.on_play_pressed.clone();
    let mut base_button = div()
        .id("instance-launch")
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .min_w(px(145.0))
        .px(px(28.0))
        .py(px(10.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(if button_disabled {
            tokens.border
        } else {
            gpui::hsla(0.0, 0.0, 0.0, 0.0)
        })
        .text_size(px(12.8))
        .font(gpui::Font {
            family: tokens.font_family.clone(),
            weight: gpui::FontWeight(800.0),
            ..Default::default()
        })
        .text_color(if button_disabled {
            tokens.text_muted
        } else {
            tokens.accent_text
        });
    if show_play {
        base_button = base_button.child(
            svg()
                .path("icons/ui/play.svg")
                .size(px(16.0))
                .text_color(tokens.accent_text),
        );
    }
    if downloading {
        base_button = base_button
            .child(
                svg()
                    .path("icons/ui/loader.svg")
                    .size(px(16.0))
                    .text_color(tokens.text_secondary)
                    .with_animation(
                        ("instance-launch-spinner", 0usize),
                        Animation::new(Duration::from_millis(900)).repeat_synced(),
                        |svg, delta| {
                            svg.with_transformation(Transformation::rotate(percentage(delta)))
                        },
                    ),
            )
            .child(button_label)
            .child(format!(
                "{}%",
                state.download_progress.unwrap_or(0.0).round().clamp(0.0, 100.0) as i32
            ));
    } else {
        base_button = base_button.child(button_label);
    }
    let launch_button = if button_disabled {
        let mut disabled = base_button
            .bg(tokens.surface_hover)
            .cursor_not_allowed();
        if downloading {
            disabled = disabled.px(px(16.0)).text_color(tokens.text_secondary);
        }
        disabled.into_any_element()
    } else {
        let shadow_sm = tokens.shadow_sm;
        let shadow_md = tokens.shadow_md;
        let shadow_lg = tokens.shadow_lg;
        let accent = tokens.accent;
        let accent_hover = tokens.accent_hover;
        let target = if state.play_pressed {
            2.0
        } else if state.play_hovered {
            1.0
        } else {
            0.0
        };
        base_button
            .cursor_pointer()
            .on_hover(move |hovered, window, cx| {
                play_hover(*hovered, window, cx);
            })
            .on_mouse_down(gpui::MouseButton::Left, {
                let play_pressed = play_pressed.clone();
                move |_event, window, cx| {
                    play_pressed(true, window, cx);
                }
            })
            .on_mouse_up(gpui::MouseButton::Left, move |_event, window, cx| {
                play_pressed(false, window, cx);
            })
            .on_click(move |event, window, cx| play_handler(event, window, cx))
            .with_spring(
                ("instance-play-button", 0usize),
                SpringAnimation::new(SpringConfig::new(420.0, 38.0, 1.0))
                    .to(target)
                    .from(0.0),
                move |this, progress| {
                    let hover_t = progress.clamp(0.0, 1.0);
                    let press_t = (progress - 1.0).clamp(0.0, 1.0);
                    let shadow = lerp_shadow(
                        lerp_shadow(shadow_md, shadow_lg, hover_t),
                        shadow_sm,
                        press_t,
                    );
                    this.px(px(28.0 - 1.5 * press_t))
                        .py(px(10.0 - 0.5 * press_t))
                        .bg(lerp_hsla(accent, accent_hover, hover_t))
                        .shadow(vec![shadow.to_box_shadow()])
                },
            )
            .into_any_element()
    };
    let launch_button = if downloading {
        let target = state.download_progress.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
        let accent = tokens.accent;
        let border_radius = f32::from(tokens.radius_sm);
        div()
            .relative()
            .flex()
            .child(launch_button)
            .child(
                div()
                    .with_spring(
                        ("instance-download-progress", 0usize),
                        SpringAnimation::new(SpringConfig::new(300.0, 30.0, 1.0))
                            .to(target)
                            .from(target),
                        move |_this, progress| {
                            div()
                                .absolute()
                                .top(px(0.0))
                                .left(px(0.0))
                                .size_full()
                                .child(progress_border(progress, accent, border_radius))
                        },
                    )
                    .into_any_element(),
            )
            .into_any_element()
    } else {
        launch_button
    };

    let meta_chip = div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(5.0))
        .bg(tokens.bg_card)
        .border_1()
        .border_color(tokens.border)
        .text_size(px(11.2))
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(tokens.text_secondary)
        .child(
            img(loader_logo(&instance.loader))
                .object_fit(ObjectFit::Contain)
                .size(px(14.0))
                .rounded(px(2.0)),
        )
        .child(instance.version.clone());

    let status_hover = handlers.on_status_hover.clone();
    let status_color_value = status_color;
    let inline_status = div()
        .id("instance-inline-status")
        .flex()
        .items_center()
        .gap(px(5.0))
        .flex_1()
        .min_w(px(0.0))
        .overflow_hidden()
        .text_color(status_color_value)
        .on_hover(move |is_hovered, window, cx| {
            status_hover(*is_hovered, window, cx);
        })
        .child(
            div()
                .text_size(px(11.2))
                .font(tokens.font(tokens.font_weight_medium))
                .whitespace_nowrap()
                .flex_shrink_0()
                .child(status_label),
        )
        .child(
            div()
                .text_size(px(10.4))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .with_spring(
                    "instance-status-snippet",
                    SpringAnimation::new(SpringConfig::new(500.0, 45.0, 1.0))
                        .to(if state.status_hovered || is_error {
                            1.0
                        } else {
                            0.0
                        })
                        .from(0.0),
                    move |this, progress| {
                        let factor = progress.clamp(0.0, 1.0);
                        this.max_w(px(360.0 * factor))
                            .ml(px(2.0 * factor))
                            .opacity(if is_error { factor } else { 0.7 * factor })
                    },
                )
                .child(snippet_text),
        );

    let extension_row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .w_full()
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .child(meta_chip)
                .child(
                    div()
                        .text_size(px(11.2))
                        .text_color(tokens.text_tertiary)
                        .child("·"),
                )
                .child(inline_status),
        )
        .child(div().flex_shrink_0().child(launch_button));

    let path_max_width = if available_width < 550.0 { 160.0 } else { 300.0 };
    let details_row = div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .flex_1()
                .min_w(px(0.0))
                .text_color(tokens.text_tertiary)
                .text_size(px(10.4))
                .child(
                    svg()
                        .path("icons/instance/folder.svg")
                        .size(px(12.0))
                        .flex_shrink_0()
                        .text_color(tokens.text_tertiary),
                )
                .child(
                    div()
                        .min_w(px(0.0))
                        .max_w(px(path_max_width))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(instance.path.clone()),
                )
                .child({
                    let open_dir = handlers.on_open_dir.clone();
                    div()
                        .id("instance-open-dir")
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|style| style.text_color(tokens.text_primary))
                        .on_click(move |_event, window, cx| {
                            open_dir(None, window, cx);
                        })
                        .child(
                            svg()
                                .path("icons/instance/external-link.svg")
                                .size(px(13.0))
                                .text_color(tokens.text_tertiary),
                        )
                }),
        )
        .when(instance.playtime_seconds >= 1, |this| {
            this.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .flex_shrink_0()
                    .text_size(px(10.4))
                    .text_color(tokens.text_tertiary)
                    .whitespace_nowrap()
                    .child(
                        svg()
                            .path("icons/instance/clock.svg")
                            .size(px(12.0))
                            .text_color(tokens.text_tertiary),
                    )
                    .child(format!(
                        "Tiempo jugado: {}",
                        format_playtime(instance.playtime_seconds)
                    )),
            )
        });

    div()
        .relative()
        .flex()
        .flex_col()
        .h(px(180.0))
        .w_full()
        .min_w(px(0.0))
        .flex_shrink_0()
        .overflow_hidden()
        .child(header_bg)
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .h_full()
                .w_full()
                .min_w(px(0.0))
                .px(px(24.0))
                .pt(px(24.0))
                .pb(px(16.0))
                .text_color(tokens.text_primary)
                .font(tokens.font(tokens.font_weight_normal))
                .child(title_row)
                .child(extension_row)
                .child(details_row),
        )
        .into_any_element()
}

fn nav_card(
    tokens: &Tokens,
    instance: &Instance,
    state: &InstanceViewState,
    handlers: &InstanceViewHandlers,
    available_width: f32,
    padding: f32,
) -> AnyElement {
    let loader = instance.loader.to_lowercase();
    let supports_mods = loader != "vanilla" && loader != "optifine";
    let supports_shaders = loader != "vanilla";

    let nav_item = |icon: &'static str, label: &'static str| {
        div()
            .id(SharedString::from(format!("nav-item-{label}")))
            .flex()
            .items_center()
            .gap(px(10.0))
            .w_full()
            .min_h(px(40.0))
            .px(px(14.0))
            .py(px(10.0))
            .cursor_pointer()
            .text_size(px(11.5))
            .font(tokens.font(tokens.font_weight_medium))
            .text_color(tokens.text_secondary)
            .hover(|style| {
                style
                    .bg(tokens.bg_sidebar)
                    .text_color(tokens.text_primary)
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(20.0))
                    .flex_shrink_0()
                    .opacity(0.7)
                    .child(
                        svg()
                            .path(icon.to_string())
                            .size(px(18.0))
                            .text_color(tokens.text_secondary),
                    ),
            )
            .child(div().flex_1().min_w(px(0.0)).child(label))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(16.0))
                    .h(px(20.0))
                    .flex_shrink_0()
                    .opacity(0.4)
                    .child(
                        svg()
                            .path("icons/ui/chevron-right.svg")
                            .size(px(14.0))
                            .text_color(tokens.text_secondary),
                    ),
            )
            .into_any_element()
    };

    let mut items: Vec<AnyElement> = Vec::new();
    let mut item_count = 0usize;
    if supports_mods {
        items.push(nav_item("icons/instance/grid.svg", "Market"));
        item_count += 1;
    }
    items.push(nav_item("icons/instance/resources.svg", "Recursos"));
    item_count += 1;
    if supports_shaders {
        items.push(nav_item("icons/ui/shaders.svg", "Shader Packs"));
        item_count += 1;
    }
    items.push(
        div()
            .h(px(1.0))
            .mx(px(14.0))
            .my(px(6.0))
            .bg(tokens.border)
            .into_any_element(),
    );
    items.push(nav_item("icons/instance/worlds.svg", "Mundos"));
    items.push(nav_item("icons/instance/servers.svg", "Servidores"));
    items.push(nav_item("icons/instance/image.svg", "Capturas"));
    items.push(nav_item("icons/instance/check-square.svg", "Diagnóstico"));
    item_count += 4;

    let expanded_height = (item_count as f32 * 40.0 + 13.0).min(360.0);
    let items_wrapper = div()
        .flex()
        .flex_col()
        .w_full()
        .overflow_hidden()
        .children(items)
        .with_spring(
            "instance-nav-height",
            SpringAnimation::new(SpringConfig::new(300.0, 34.0, 1.0))
                .to(if state.nav_hovered {
                    expanded_height
                } else {
                    82.0
                })
                .from(82.0),
            move |this, value| this.h(px(value.clamp(0.0, expanded_height))),
        )
        .into_any_element();

    let hover_handler = handlers.on_nav_hover.clone();
    let nav_width = 340.0_f32.min((available_width - padding * 2.0).max(0.0));

    div()
        .id("instance-nav-card")
        .absolute()
        .bottom(px(padding))
        .left(px(padding))
        .w(px(nav_width))
        .max_w(px(600.0))
        .rounded(tokens.radius)
        .bg(tokens.bg_card)
        .border_1()
        .border_color(tokens.border)
        .overflow_hidden()
        .when(state.nav_hovered, |this| {
            this.shadow(vec![tokens.shadow_lg.to_box_shadow()])
        })
        .on_hover(move |is_hovered, window, cx| {
            hover_handler(*is_hovered, window, cx);
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(14.0))
                .py(px(9.0))
                .text_size(px(11.5))
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_tertiary)
                .child("DETALLES"),
        )
        .child(items_wrapper)
        .into_any_element()
}
