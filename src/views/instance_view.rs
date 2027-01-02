use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, ElementId, InteractiveElement, IntoElement, MouseButton,
    ObjectFit, ParentElement, SharedString, SpringAnimation, SpringConfig,
    StatefulInteractiveElement, Styled, StyledImage, TextRun, Transformation, Window, canvas, div,
    img, percentage, point, px, svg,
};

use crate::callbacks::*;
use crate::components::modal::PixelsOrPercent;
use crate::components::{Button, ButtonVariant, Modal};
use crate::services::i18n;
use crate::services::instances::{Instance, InstanceIcon};
use crate::services::launch::LaunchStatus;
use crate::theme::Tokens;
use crate::views::servers::ServersView;
use crate::views::worlds::WorldsView;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadKind {
    Minecraft,
    Modpack,
}

pub type BoolHandler = Callback1<bool>;
pub type ActionHoverHandler = Callback2<usize, bool>;
pub type ClickHandler = RefCallback<gpui::ClickEvent>;

#[derive(Clone)]
pub struct ScreenshotViewer {
    pub name: String,
    pub image: Option<Arc<gpui::RenderImage>>,
    pub error: bool,
}

pub struct InstanceViewState {
    pub nav_hovered: bool,
    pub status_hovered: bool,
    pub action_hovered: Option<usize>,
    pub play_hovered: bool,
    pub play_pressed: bool,
    pub logs_hovered: bool,
    pub download_kind: Option<DownloadKind>,
    pub download_progress: f32,
    pub launch: LaunchStatus,
    pub last_log: Option<String>,
    pub active_section: String,
    pub section_entries: Vec<(String, bool)>,
    pub section_loading: bool,
    pub section_error: Option<String>,
    pub screenshot_viewer: Option<ScreenshotViewer>,
    pub servers_view: Option<gpui::Entity<ServersView>>,
    pub worlds_view: Option<gpui::Entity<WorldsView>>,
}

pub struct InstanceViewHandlers {
    pub on_nav_hover: BoolHandler,
    pub on_status_hover: BoolHandler,
    pub on_action_hover: ActionHoverHandler,
    pub on_play_hover: BoolHandler,
    pub on_play_pressed: BoolHandler,
    pub on_logs_hover: BoolHandler,
    pub on_play: ClickHandler,
    pub on_open_logs: Callback,
    pub on_open_dir: Callback1<Option<&'static str>>,
    pub on_section: Callback1<String>,
    pub on_screenshot_open: Callback1<String>,
    pub on_screenshot_close: Callback,
}

pub struct InstanceViewProps<'a> {
    pub tokens: &'a Tokens,
    pub instance: &'a Instance,
    pub state: &'a InstanceViewState,
    pub handlers: &'a InstanceViewHandlers,
    pub available_width: f32,
}

pub fn render(
    props: InstanceViewProps<'_>,
    window: &mut Window,
    modpack_bar: Option<AnyElement>,
    custom_panel: Option<AnyElement>,
) -> AnyElement {
    let InstanceViewProps {
        tokens,
        instance,
        state,
        handlers,
        available_width,
    } = props;
    let padding = if available_width < 400.0 {
        12.0
    } else if available_width < 700.0 {
        16.0
    } else {
        24.0
    };
    let mut root = div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .child(header(
            tokens,
            instance,
            state,
            handlers,
            available_width,
            window,
            modpack_bar,
        ));
    if let Some(panel) = custom_panel {
        root = root.child(panel);
    } else {
        root = root.child(
            div()
                .relative()
                .flex()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
                .p(px(padding))
                .child(if state.active_section == "detalles" {
                    nav_card(tokens, instance, state, handlers, available_width, padding)
                } else {
                    section_panel(tokens, window, instance, state, handlers)
                }),
        );
    }
    root.into_any_element()
}

fn section_title(section: &str) -> &'static str {
    match section {
        "market" => "Market",
        "resources" => "Recursos",
        "shaderpacks" => "Shader Packs",
        "worlds" => "Mundos",
        "servers" => "Servidores",
        "screenshots" => "Capturas",
        _ => "Instancia",
    }
}

fn section_subdir(section: &str) -> &'static str {
    match section {
        "market" => "mods",
        "resources" => "resourcepacks",
        "shaderpacks" => "shaderpacks",
        "worlds" => "saves",
        "screenshots" => "screenshots",
        _ => "",
    }
}

fn section_panel(
    tokens: &Tokens,
    window: &Window,
    instance: &Instance,
    state: &InstanceViewState,
    handlers: &InstanceViewHandlers,
) -> AnyElement {
    let open_dir = handlers.on_open_dir.clone();
    let section = state.active_section.clone();
    let sub = section_subdir(&section);
    let sub_dir = if sub.is_empty() { None } else { Some(sub) };

    if matches!(section.as_str(), "servers" | "worlds") {
        let mut panel = div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_hidden();
        let view = if section == "servers" {
            state.servers_view.as_ref().map(|view| {
                view.clone()
                    .cached(gpui::StyleRefinement::default().size_full())
                    .into_any_element()
            })
        } else {
            state.worlds_view.as_ref().map(|view| {
                view.clone()
                    .cached(gpui::StyleRefinement::default().size_full())
                    .into_any_element()
            })
        };
        if let Some(view) = view {
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .w_full()
                    .child(view),
            );
        }
        return panel.into_any_element();
    }

    let mut panel = div()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .w_full()
                .min_w(px(0.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(px(18.0))
                        .font(tokens.font(gpui::FontWeight(700.0)))
                        .text_color(tokens.text_primary)
                        .child(section_title(&section)),
                )
                .child({
                    div()
                        .id("instance-section-open-dir")
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .gap(px(6.0))
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_card)
                        .text_size(px(11.2))
                        .text_color(tokens.text_secondary)
                        .cursor_pointer()
                        .hover(|style| style.text_color(tokens.text_primary))
                        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            open_dir(sub_dir, window, cx);
                        })
                        .child("Abrir carpeta")
                }),
        );

    let body: AnyElement = if section == "market" {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(tokens.text_muted)
                    .child(i18n::t("instanceView.marketNotImplemented")),
            )
            .child(entries_list(
                tokens, instance, &section, sub, state, handlers, false,
            ))
            .into_any_element()
    } else if state.section_loading {
        div()
            .flex()
            .items_center()
            .justify_center()
            .flex_1()
            .min_h(px(0.0))
            .text_size(px(12.0))
            .text_color(tokens.text_muted)
            .child("Cargando...")
            .into_any_element()
    } else if let Some(error) = state.section_error.as_ref() {
        div()
            .p(px(10.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(tokens.error_rgb.with_alpha(0.2))
            .bg(tokens.error_rgb.with_alpha(0.1))
            .text_size(px(12.0))
            .text_color(tokens.error)
            .child(error.clone())
            .into_any_element()
    } else if state.section_entries.is_empty() {
        div()
            .flex()
            .items_center()
            .justify_center()
            .flex_1()
            .min_h(px(0.0))
            .text_size(px(12.0))
            .text_color(tokens.text_muted)
            .child(match section.as_str() {
                "market" => i18n::t("instanceView.noInstalledMods"),
                "servers" => i18n::t("instanceView.noSavedServers"),
                "screenshots" => i18n::t("instanceView.noScreenshotsFound"),
                "worlds" => i18n::t("instanceView.noWorlds"),
                "resources" => i18n::t("instanceView.noResourcePacks"),
                "shaderpacks" => i18n::t("instanceView.noShaderPacks"),
                _ => i18n::t("settings.storage.empty"),
            })
            .into_any_element()
    } else {
        entries_list(
            tokens,
            instance,
            &section,
            sub,
            state,
            handlers,
            section == "screenshots",
        )
    };
    panel = panel.child(body);
    if let Some(viewer) = &state.screenshot_viewer {
        let open_dir = handlers.on_open_dir.clone();
        let close = handlers.on_screenshot_close.clone();
        let close_footer = handlers.on_screenshot_close.clone();
        let body = if viewer.error {
            div()
                .py(px(48.0))
                .text_center()
                .text_size(px(13.0))
                .text_color(tokens.text_muted)
                .child(i18n::t("instanceView.screenshotError"))
        } else if let Some(image) = &viewer.image {
            div()
                .w_full()
                .h(px(540.0))
                .rounded(tokens.radius_sm)
                .overflow_hidden()
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_card)
                .child(
                    img(image.clone())
                        .object_fit(ObjectFit::Contain)
                        .size_full(),
                )
        } else {
            div()
                .w_full()
                .py(px(64.0))
                .text_center()
                .text_size(px(13.0))
                .text_color(tokens.text_secondary)
                .child(i18n::t("common.loading"))
        };
        let footer = div()
            .flex()
            .items_center()
            .gap(tokens.space_sm)
            .child(
                Button::new("screenshot-open-folder", i18n::t("instanceView.openFolder"))
                    .variant(ButtonVariant::Secondary)
                    .on_click(move |_event, window, cx| {
                        open_dir(Some("screenshots"), window, cx);
                    })
                    .render(tokens),
            )
            .child(
                Button::new("screenshot-close", i18n::t("instanceView.close"))
                    .variant(ButtonVariant::Secondary)
                    .on_click(move |_event, window, cx| {
                        close_footer(window, cx);
                    })
                    .render(tokens),
            );
        let modal = Modal::new("screenshot-viewer")
            .title(viewer.name.clone())
            .width(PixelsOrPercent::Pixels(px(960.0)))
            .scroll_body(true)
            .on_close(move |window, cx| close(window, cx))
            .render(tokens, window, body, Some(footer.into_any_element()), None);
        panel = panel.child(modal);
    }
    panel.into_any_element()
}

fn format_file_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

fn entry_icon(section: &str, is_dir: bool) -> &'static str {
    if is_dir {
        return if section == "worlds" {
            "icons/instance/worlds.svg"
        } else {
            "icons/instance/folder.svg"
        };
    }
    match section {
        "market" => "icons/instance/grid.svg",
        "resources" => "icons/instance/resources.svg",
        "shaderpacks" => "icons/ui/shaders.svg",
        "servers" => "icons/instance/servers.svg",
        "screenshots" => "icons/instance/image.svg",
        _ => "icons/instance/folder.svg",
    }
}

fn entries_list(
    tokens: &Tokens,
    instance: &Instance,
    section: &str,
    sub: &str,
    state: &InstanceViewState,
    handlers: &InstanceViewHandlers,
    gallery: bool,
) -> AnyElement {
    let root = std::path::Path::new(&instance.path).join(sub);
    if gallery {
        div()
            .id("instance-section-scroll")
            .flex()
            .flex_wrap()
            .items_start()
            .gap(px(10.0))
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_y_scroll()
            .children(state.section_entries.iter().filter_map(|(name, is_dir)| {
                if *is_dir {
                    return None;
                }
                let path = root.join(name);
                let on_open = handlers.on_screenshot_open.clone();
                let name_for_click = name.clone();
                Some(
                    div()
                        .id(SharedString::from(format!("screenshot-thumb-{name}")))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .w(px(190.0))
                        .min_w(px(190.0))
                        .rounded(tokens.radius_sm)
                        .cursor_pointer()
                        .hover(|style| style.bg(tokens.surface_hover))
                        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            on_open(name_for_click.clone(), window, cx);
                        })
                        .child(
                            div()
                                .w_full()
                                .h(px(107.0))
                                .rounded(tokens.radius_sm)
                                .overflow_hidden()
                                .border_1()
                                .border_color(tokens.border)
                                .bg(tokens.bg_card)
                                .child(img(path).object_fit(ObjectFit::Cover).size_full()),
                        )
                        .child(
                            div()
                                .px(px(2.0))
                                .text_size(px(10.8))
                                .text_color(tokens.text_secondary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(name.clone()),
                        )
                        .into_any_element(),
                )
            }))
            .into_any_element()
    } else {
        div()
            .id("instance-section-scroll")
            .flex()
            .flex_col()
            .gap(px(4.0))
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_y_scroll()
            .children(state.section_entries.iter().map(|(name, is_dir)| {
                let path = root.join(name);
                let icon = if *is_dir && section == "worlds" {
                    let icon_path = path.join("icon.png");
                    if icon_path.is_file() {
                        img(icon_path)
                            .object_fit(ObjectFit::Cover)
                            .size(px(28.0))
                            .rounded(px(4.0))
                            .into_any_element()
                    } else {
                        svg()
                            .path(entry_icon(section, true))
                            .size(px(18.0))
                            .text_color(tokens.text_secondary)
                            .into_any_element()
                    }
                } else {
                    svg()
                        .path(entry_icon(section, *is_dir))
                        .size(px(18.0))
                        .text_color(tokens.text_secondary)
                        .into_any_element()
                };

                let (primary, secondary) = if section == "servers" {
                    match name.split_once(" — ") {
                        Some((server_name, address)) => {
                            (server_name.to_string(), Some(address.to_string()))
                        }
                        None => (name.clone(), None),
                    }
                } else if *is_dir {
                    let label = if section == "worlds" {
                        i18n::t("instanceView.worldSingular")
                    } else {
                        i18n::t("worlds.folder")
                    };
                    (name.clone(), Some(label))
                } else {
                    let size = std::fs::metadata(&path)
                        .ok()
                        .filter(|meta| meta.is_file())
                        .map(|meta| format_file_size(meta.len()));
                    (name.clone(), size)
                };

                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .w_full()
                    .min_w(px(0.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(tokens.border)
                    .bg(tokens.bg_card)
                    .hover(|style| style.border_color(tokens.border_hover))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(34.0))
                            .flex_shrink_0()
                            .rounded(tokens.radius_sm)
                            .border_1()
                            .border_color(tokens.border)
                            .bg(tokens.surface_subtle)
                            .child(icon),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(1.0))
                            .child(
                                div()
                                    .w_full()
                                    .text_size(px(12.0))
                                    .text_color(tokens.text_primary)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(primary),
                            )
                            .when_some(secondary, |this, secondary| {
                                this.child(
                                    div()
                                        .w_full()
                                        .text_size(px(10.0))
                                        .text_color(tokens.text_muted)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(secondary),
                                )
                            }),
                    )
                    .into_any_element()
            }))
            .into_any_element()
    }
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
        return i18n::t_params(
            "instanceView.playtimeSeconds",
            &[("seconds", &seconds.to_string())],
        );
    }
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(i18n::t_params(
            "instanceView.playtimeDays",
            &[("days", &days.to_string())],
        ));
    }
    if hours > 0 {
        parts.push(i18n::t_params(
            "instanceView.playtimeHours",
            &[("hours", &hours.to_string())],
        ));
    }
    if minutes > 0 {
        parts.push(i18n::t_params(
            "instanceView.playtimeMinutes",
            &[("minutes", &minutes.to_string())],
        ));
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
            let mut builder =
                gpui::PathBuilder::stroke(px(2.0)).dash_array(&[px(dash), px(perimeter + 4.0)]);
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

fn instance_icon(tokens: &Tokens, instance: &Instance, size: f32, radius: f32) -> AnyElement {
    match instance.icon.as_ref() {
        Some(InstanceIcon::Asset(path)) => img(path.clone())
            .object_fit(ObjectFit::Contain)
            .size(px(size))
            .rounded(px(radius))
            .into_any_element(),
        Some(InstanceIcon::File(path)) => img(path.clone())
            .object_fit(ObjectFit::Contain)
            .size(px(size))
            .rounded(px(radius))
            .into_any_element(),
        None => svg()
            .path("icons/brand/cubic.svg")
            .size(px(size))
            .text_color(tokens.text_primary)
            .into_any_element(),
    }
}

fn measure_button_text(tokens: &Tokens, window: &Window, text: &str) -> f32 {
    let text: SharedString = crate::services::i18n::translate_text(text)
        .unwrap_or_else(|| text.to_string())
        .into();
    let run = TextRun {
        len: text.len(),
        font: tokens.font(gpui::FontWeight(800.0)),
        color: tokens.text_primary,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text, px(12.8), &[run], None);
    f32::from(line.width())
}

fn logs_segment(
    tokens: &Tokens,
    state: &InstanceViewState,
    handlers: &InstanceViewHandlers,
    suffix: &'static str,
    window: &mut Window,
) -> AnyElement {
    let handler = handlers.on_open_logs.clone();
    let hover_handler = handlers.on_logs_hover.clone();
    let label = i18n::t("instanceView.options.logs").to_uppercase();
    let label_width = measure_button_text(tokens, window, &label);
    let collapsed_width = 38.0;
    let target_width = if state.logs_hovered {
        collapsed_width + 8.0 + label_width + 14.0
    } else {
        collapsed_width
    };
    let suffix = format!("-{suffix}");
    div()
        .id(SharedString::from(format!("instance-open-logs{suffix}")))
        .flex()
        .items_center()
        .overflow_hidden()
        .flex_shrink_0()
        .rounded(tokens.radius_sm)
        .rounded_tr(px(0.0))
        .rounded_br(px(0.0))
        .border_1()
        .border_r_0()
        .border_color(tokens.border)
        .bg(tokens.bg_input)
        .cursor_pointer()
        .hover(|style| style.bg(tokens.surface_hover).border_color(tokens.accent))
        .on_hover(move |is_hovered, window, cx| {
            hover_handler(*is_hovered, window, cx);
        })
        .on_click(move |_event, window, cx| {
            handler(window, cx);
        })
        .child(
            div()
                .w(px(38.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path("icons/log/logs.svg")
                        .size(px(16.0))
                        .text_color(tokens.text_secondary),
                ),
        )
        .child(
            div()
                .ml(px(8.0))
                .mr(px(14.0))
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_size(px(12.8))
                .font(tokens.font(gpui::FontWeight(800.0)))
                .text_color(tokens.text_primary)
                .child(label),
        )
        .with_spring(
            ElementId::Name(SharedString::from(format!("instance-logs-width{suffix}"))),
            SpringAnimation::new(SpringConfig::new(1600.0, 70.0, 1.0))
                .to(target_width)
                .from(target_width),
            move |this, width| this.w(px(width)).flex_shrink_0(),
        )
        .into_any_element()
}

fn launch_group(
    tokens: &Tokens,
    state: &InstanceViewState,
    handlers: &InstanceViewHandlers,
    suffix: &'static str,
    window: &mut Window,
) -> AnyElement {
    div()
        .flex()
        .items_stretch()
        .flex_shrink_0()
        .child(logs_segment(tokens, state, handlers, suffix, window))
        .child(launch_button(tokens, state, handlers, suffix, window))
        .into_any_element()
}

fn launch_button(
    tokens: &Tokens,
    state: &InstanceViewState,
    handlers: &InstanceViewHandlers,
    suffix: &'static str,
    window: &mut Window,
) -> AnyElement {
    let downloading = state.download_kind.is_some()
        && matches!(
            state.launch,
            LaunchStatus::Idle | LaunchStatus::Starting | LaunchStatus::Error(_)
        );
    let download_label = match state.download_kind {
        Some(DownloadKind::Minecraft) => {
            i18n::t("instanceView.downloadingMinecraft").to_uppercase()
        }
        Some(DownloadKind::Modpack) => i18n::t("instanceView.downloadingModpack").to_uppercase(),
        None => String::new(),
    };
    let starting_label = format!(
        "{}...",
        i18n::t("instanceView.status.starting").to_uppercase()
    );
    let (button_label, show_play, button_disabled) = match &state.launch {
        LaunchStatus::Starting if !downloading => (starting_label.clone(), false, true),
        LaunchStatus::Started => (i18n::t("instanceView.close").to_uppercase(), false, false),
        LaunchStatus::Idle | LaunchStatus::Starting | LaunchStatus::Error(_) if downloading => {
            (download_label, false, true)
        }
        LaunchStatus::Idle | LaunchStatus::Error(_) => {
            (i18n::t("instanceView.playBtn").to_uppercase(), true, false)
        }
        LaunchStatus::Starting => (starting_label, false, true),
    };
    let play_handler = handlers.on_play.clone();
    let suffix = if suffix.is_empty() {
        String::new()
    } else {
        format!("-{suffix}")
    };
    let percent_text = if downloading {
        format!(
            "{}%",
            state.download_progress.round().clamp(0.0, 100.0) as i32
        )
    } else {
        String::new()
    };
    let padding_x = if downloading { 16.0 } else { 28.0 };
    let mut content_width = measure_button_text(tokens, window, &button_label);
    let has_icon = show_play || downloading;
    if has_icon {
        content_width += 16.0 + 8.0;
    }
    if downloading {
        content_width += 8.0 + measure_button_text(tokens, window, &percent_text);
    }
    let target_width = (content_width + padding_x * 2.0 + 2.0).max(145.0);
    let mut base_button = div()
        .id(SharedString::from(format!("instance-launch{suffix}")))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .min_w(px(145.0))
        .px(px(padding_x))
        .py(px(10.0))
        .rounded(tokens.radius_sm)
        .rounded_tl(px(0.0))
        .rounded_bl(px(0.0))
        .border_1()
        .border_color(if button_disabled {
            tokens.border
        } else {
            gpui::hsla(0.0, 0.0, 0.0, 0.0)
        })
        .text_size(px(12.8))
        .font(tokens.font(gpui::FontWeight(800.0)))
        .text_color(if button_disabled {
            tokens.text_muted
        } else {
            tokens.accent_text
        })
        .whitespace_nowrap()
        .when(button_disabled, |this| {
            this.bg(tokens.surface_hover).cursor_not_allowed()
        })
        .when(!button_disabled, |this| {
            this.bg(tokens.accent)
                .shadow(vec![tokens.shadow_md.to_box_shadow()])
                .cursor_pointer()
                .hover(|style| {
                    style
                        .bg(tokens.accent_hover)
                        .shadow(vec![tokens.shadow_lg.to_box_shadow()])
                })
                .on_click(move |event, window, cx| play_handler(event, window, cx))
        });
    if downloading {
        base_button = base_button.text_color(tokens.text_secondary);
    }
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
                        ElementId::Name(SharedString::from(format!(
                            "instance-launch-spinner{suffix}"
                        ))),
                        Animation::new(Duration::from_millis(900)).repeat_synced(),
                        |svg, delta| {
                            svg.with_transformation(Transformation::rotate(percentage(delta)))
                        },
                    ),
            )
            .child(button_label)
            .child(div().text_color(tokens.accent).child(percent_text));
    } else {
        base_button = base_button.child(button_label);
    }
    let launch_button = base_button
        .with_spring(
            ElementId::Name(SharedString::from(format!("instance-launch-width{suffix}"))),
            SpringAnimation::new(SpringConfig::new(1600.0, 70.0, 1.0))
                .to(target_width)
                .from(target_width),
            move |this, width| this.w(px(width)).flex_shrink_0(),
        )
        .into_any_element();
    if downloading {
        let target = state.download_progress.clamp(0.0, 100.0) / 100.0;
        let accent = tokens.accent;
        let border_radius = f32::from(tokens.radius_sm);
        div()
            .relative()
            .flex()
            .child(launch_button)
            .child(
                div()
                    .with_spring(
                        ElementId::Name(SharedString::from(format!(
                            "instance-download-progress{suffix}"
                        ))),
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
    }
}

fn header(
    tokens: &Tokens,
    instance: &Instance,
    state: &InstanceViewState,
    handlers: &InstanceViewHandlers,
    available_width: f32,
    window: &mut Window,
    modpack_bar: Option<AnyElement>,
) -> AnyElement {
    let details = state.active_section == "detalles";
    let icon = instance_icon(tokens, instance, 36.0, 6.0);

    let header_bg = details.then(|| {
        div()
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
            )
    });

    let action_button =
        |index: usize, path: &'static str, label: &'static str, sub_dir: Option<&'static str>| {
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
                .hover(|style| style.bg(tokens.bg_card).border_color(tokens.text_tertiary))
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
                        .font(tokens.font(gpui::FontWeight(800.0)))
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

    let (status_label, status_color) = match (state.download_kind, &state.launch) {
        (
            Some(DownloadKind::Minecraft),
            LaunchStatus::Idle | LaunchStatus::Starting | LaunchStatus::Error(_),
        ) => (i18n::t("instanceView.downloadingMinecraft"), tokens.accent),
        (
            Some(DownloadKind::Modpack),
            LaunchStatus::Idle | LaunchStatus::Starting | LaunchStatus::Error(_),
        ) => (i18n::t("instanceView.downloadingModpack"), tokens.accent),
        (_, LaunchStatus::Starting) => (
            i18n::t("instanceView.status.starting"),
            tokens.status_starting,
        ),
        (_, LaunchStatus::Started) => (
            i18n::t("instanceView.status.started"),
            tokens.status_started,
        ),
        (_, LaunchStatus::Error(_)) => (i18n::t("errors.title"), tokens.error),
        (_, LaunchStatus::Idle) => (i18n::t("instanceView.status.idle"), tokens.text_tertiary),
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
        .child(launch_group(tokens, state, handlers, "full", window));

    let path_max_width = if available_width < 550.0 {
        160.0
    } else {
        300.0
    };
    let details_row = div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .min_w(px(0.0))
        .when_some(modpack_bar, |this, bar| this.child(bar))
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
                    .child(i18n::t_params(
                        "instanceView.playtime",
                        &[("time", &format_playtime(instance.playtime_seconds))],
                    )),
            )
        });

    let full_progress = if details { 1.0 } else { 0.0 };
    let full_content = div()
        .id("instance-header-content")
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .size_full()
        .min_w(px(0.0))
        .px(px(24.0))
        .pt(px(24.0))
        .pb(px(16.0))
        .text_color(tokens.text_primary)
        .font(tokens.font(tokens.font_weight_normal))
        .child(title_row)
        .child(extension_row)
        .child(details_row)
        .with_spring(
            ElementId::Name(SharedString::from("instance-header-full")),
            SpringAnimation::new(SpringConfig::new(280.0, 34.0, 1.0))
                .to(full_progress)
                .from(1.0),
            move |this, progress| {
                let t = progress.clamp(0.0, 1.0);
                this.left(px(-available_width * (1.0 - t))).opacity(t)
            },
        );

    let compact_progress = if details { 0.0 } else { 1.0 };
    let back = {
        let on_section = handlers.on_section.clone();
        div()
            .id("instance-header-back")
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .p(px(4.0))
            .rounded(px(6.0))
            .cursor_pointer()
            .hover(|style| style.text_color(tokens.text_primary))
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                on_section("detalles".to_string(), window, cx);
            })
            .child(
                svg()
                    .path("icons/ui/chevron-left.svg")
                    .size(px(18.0))
                    .text_color(tokens.text_tertiary),
            )
    };
    let compact_icon = instance_icon(tokens, instance, 28.0, 5.0);
    let compact_title = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_w(px(0.0))
        .child(
            div()
                .min_w(px(0.0))
                .text_size(px(14.0))
                .font(tokens.font(gpui::FontWeight(700.0)))
                .text_color(tokens.text_primary)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(instance.name.clone()),
        )
        .child(
            div()
                .flex_shrink_0()
                .px(px(7.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_card)
                .text_size(px(9.52))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(tokens.text_secondary)
                .whitespace_nowrap()
                .child(instance.version.clone()),
        );
    let compact_content = div()
        .id("instance-header-compact")
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .size_full()
        .min_w(px(0.0))
        .px(px(24.0))
        .py(px(12.0))
        .text_color(tokens.text_primary)
        .font(tokens.font(tokens.font_weight_normal))
        .child(back)
        .child(compact_icon)
        .child(compact_title)
        .child(div().flex_1().min_w(px(8.0)))
        .child(launch_group(tokens, state, handlers, "compact", window))
        .with_spring(
            ElementId::Name(SharedString::from("instance-header-compact-slide")),
            SpringAnimation::new(SpringConfig::new(280.0, 34.0, 1.0))
                .to(compact_progress)
                .from(0.0),
            move |this, progress| {
                let t = progress.clamp(0.0, 1.0);
                this.left(px(available_width * (1.0 - t))).opacity(t)
            },
        );

    let header_target = if details { 180.0 } else { 56.0 };
    div()
        .relative()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .flex_shrink_0()
        .overflow_hidden()
        .when_some(header_bg, |this, header_bg| this.child(header_bg))
        .child(full_content)
        .child(compact_content)
        .with_spring(
            ElementId::Name(SharedString::from("instance-header-height")),
            SpringAnimation::new(SpringConfig::new(300.0, 34.0, 1.0))
                .to(header_target)
                .from(180.0),
            move |this, value| this.h(px(value.clamp(56.0, 180.0))),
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

    let nav_item = |icon: &'static str, label: &'static str, section: &'static str| {
        let on_section = handlers.on_section.clone();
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
            .hover(|style| style.bg(tokens.bg_sidebar).text_color(tokens.text_primary))
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                on_section(section.to_string(), window, cx);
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
        items.push(nav_item("icons/instance/grid.svg", "Market", "market"));
        item_count += 1;
    }
    items.push(nav_item(
        "icons/instance/resources.svg",
        "Recursos",
        "resources",
    ));
    item_count += 1;
    if supports_shaders {
        items.push(nav_item(
            "icons/ui/shaders.svg",
            "Shader Packs",
            "shaderpacks",
        ));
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
    items.push(nav_item("icons/instance/worlds.svg", "Mundos", "worlds"));
    items.push(nav_item(
        "icons/instance/servers.svg",
        "Servidores",
        "servers",
    ));
    items.push(nav_item(
        "icons/instance/image.svg",
        "Capturas",
        "screenshots",
    ));
    item_count += 3;

    const NAV_HEADER_HEIGHT: f32 = 35.0;
    let expanded_height = (item_count as f32 * 40.0 + 13.0).min(360.0);
    let items_wrapper = div()
        .flex()
        .flex_col()
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .children(items)
        .into_any_element();

    let hover_handler = handlers.on_nav_hover.clone();
    let nav_width = 340.0_f32.min((available_width - padding * 2.0).max(0.0));
    let nav_hovered = state.nav_hovered && state.active_section == "detalles";
    let max_card_height = expanded_height + NAV_HEADER_HEIGHT;
    let closed_card_height = 82.0 + NAV_HEADER_HEIGHT;

    div()
        .id("instance-nav-card")
        .absolute()
        .bottom(px(padding))
        .left(px(padding))
        .w(px(nav_width))
        .max_w(px(600.0))
        .flex()
        .flex_col()
        .rounded(tokens.radius)
        .bg(tokens.bg_card)
        .border_1()
        .border_color(tokens.border)
        .overflow_hidden()
        .when(nav_hovered, |this| {
            this.shadow(vec![tokens.shadow_lg.to_box_shadow()])
        })
        .on_hover(move |is_hovered, window, cx| {
            hover_handler(*is_hovered, window, cx);
        })
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(8.0))
                .px(px(14.0))
                .py(px(9.0))
                .text_size(px(11.5))
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_tertiary)
                .child(i18n::t("instanceView.details.title").to_uppercase()),
        )
        .child(items_wrapper)
        .with_spring(
            "instance-nav-height",
            SpringAnimation::new(SpringConfig::new(300.0, 34.0, 1.0))
                .to(if nav_hovered {
                    max_card_height
                } else {
                    closed_card_height
                })
                .from(closed_card_height),
            move |this, value| this.h(px(value.clamp(closed_card_height, max_card_height))),
        )
        .into_any_element()
}
