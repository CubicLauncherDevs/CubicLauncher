use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Hsla, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, TimedTransformation,
    Transformation, Window, div, img, px, svg,
};

use crate::callbacks::*;
use crate::components::Modal;
use crate::components::modal::PixelsOrPercent;
use crate::services::modpack::PackSummary;
use crate::services::modpack_update::{PackVersion, Preview};
use crate::theme::Tokens;

pub struct ModpackUpdateState<'a> {
    pub open: bool,
    pub pack: Option<&'a PackSummary>,
    pub source_remote: bool,
    pub has_remote: bool,
    pub versions: &'a [PackVersion],
    pub selected_version: Option<&'a str>,
    pub loading_versions: bool,
    pub local_path: Option<&'a str>,
    pub working: bool,
    pub busy: bool,
    pub error: Option<&'a str>,
    pub preview: Option<&'a Preview>,
    pub resolutions: &'a std::collections::BTreeMap<String, String>,
    pub applied: bool,
}

pub struct ModpackUpdateHandlers {
    pub on_close: Callback,
    pub on_source: Callback1<bool>,
    pub on_select_version: Callback1<String>,
    pub on_choose_file: Callback,
    pub on_prepare: Callback,
    pub on_resolve: Callback2<String, String>,
    pub on_apply: Callback,
    pub on_clear_preview: Callback,
}

fn spinner(color: Hsla) -> AnyElement {
    svg()
        .path("icons/ui/loader.svg")
        .size(px(14.0))
        .text_color(color)
        .with_timed_transformation(TimedTransformation::rotation(
            Duration::from_millis(700),
            Transformation::default(),
        ))
        .into_any_element()
}

fn secondary_button(tokens: &Tokens, id: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(tokens.text_secondary)
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(tokens.bg_item_active)
                .text_color(tokens.text_primary)
        })
}

fn primary_button(tokens: &Tokens, id: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .bg(tokens.accent)
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.accent_text)
        .cursor_pointer()
        .hover(|style| style.bg(tokens.accent_hover))
}

fn remote_icon(pack: Option<&PackSummary>, size: f32) -> AnyElement {
    let path = if pack.is_some_and(|pack| pack.source.as_str() == "curseforge") {
        "images/instances/curseforge.png"
    } else {
        "images/instances/modth.png"
    };
    img(path)
        .object_fit(ObjectFit::Contain)
        .size(px(size))
        .into_any_element()
}

struct SourceOption {
    id: &'static str,
    selected: bool,
    disabled: bool,
    icon: AnyElement,
    title: &'static str,
    subtitle: String,
    value: bool,
}

fn source_option(tokens: &Tokens, option: SourceOption, handler: Callback1<bool>) -> AnyElement {
    let SourceOption {
        id,
        selected,
        disabled,
        icon,
        title,
        subtitle,
        value,
    } = option;
    let base = div()
        .id(id)
        .flex()
        .flex_1()
        .items_center()
        .gap(px(10.0))
        .min_w(px(0.0))
        .p(px(10.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(if selected {
            tokens.accent
        } else {
            tokens.border
        })
        .bg(if selected {
            tokens.accent_rgb.with_alpha(0.08)
        } else {
            tokens.bg_card
        })
        .cursor_pointer()
        .hover(move |style| {
            if selected {
                style
            } else {
                style.bg(tokens.surface_hover)
            }
        });
    let base = if disabled {
        base.opacity(tokens.disabled_opacity).cursor_not_allowed()
    } else {
        base.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            handler(value, window, cx);
        })
    };
    let radio = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(16.0))
        .flex_shrink_0()
        .rounded_full()
        .border_1()
        .border_color(if selected {
            tokens.accent
        } else {
            tokens.border
        })
        .bg(if selected {
            tokens.accent
        } else {
            tokens.bg_input
        })
        .when(selected, |this| {
            this.child(div().size(px(6.0)).rounded_full().bg(tokens.accent_text))
        });
    base.child(radio)
        .child(icon)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(tokens.font_size_control)
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(tokens.text_primary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(title),
                )
                .child(
                    div()
                        .text_size(tokens.font_size_sm)
                        .text_color(tokens.text_muted)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(subtitle),
                ),
        )
        .into_any_element()
}

fn diff_row(
    tokens: &Tokens,
    icon: AnyElement,
    label: &'static str,
    from: &str,
    to: &str,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(7.0))
        .min_w(px(0.0))
        .text_size(tokens.font_size_sm)
        .text_color(tokens.text_secondary)
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(label),
        )
        .child(
            div()
                .flex_shrink_0()
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_primary)
                .child(from.to_string()),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_color(tokens.text_muted)
                .child("→"),
        )
        .child(
            div()
                .flex_shrink_0()
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_primary)
                .child(to.to_string()),
        )
        .into_any_element()
}

struct DiffGroup<'a> {
    id: &'static str,
    marker: &'static str,
    label: &'static str,
    files: &'a [String],
    marker_bg: Hsla,
    marker_fg: Hsla,
}

fn diff_group(tokens: &Tokens, group: DiffGroup<'_>, last: bool) -> AnyElement {
    let DiffGroup {
        id,
        marker,
        label,
        files,
        marker_bg,
        marker_fg,
    } = group;
    let mut group = div()
        .flex()
        .flex_col()
        .when(!last, |this| this.border_b_1().border_color(tokens.border))
        .when(files.is_empty(), |this| this.opacity(0.6))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(10.0))
                .py(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(18.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(marker_bg)
                        .text_size(px(11.5))
                        .font(tokens.font(gpui::FontWeight(700.0)))
                        .text_color(marker_fg)
                        .child(marker),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(tokens.font_size_sm)
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(tokens.text_primary)
                        .child(label),
                )
                .child(
                    div()
                        .ml_auto()
                        .px(px(8.0))
                        .py(px(1.0))
                        .rounded_full()
                        .bg(tokens.surface_hover)
                        .text_size(px(10.5))
                        .font(tokens.font(gpui::FontWeight(600.0)))
                        .text_color(tokens.text_secondary)
                        .child(files.len().to_string()),
                ),
        );
    if !files.is_empty() {
        let rows = files.iter().map(|file| {
            div()
                .w_full()
                .px(px(10.0))
                .py(px(5.0))
                .border_t_1()
                .border_color(tokens.border)
                .text_size(tokens.font_size_sm)
                .text_color(tokens.text_secondary)
                .child(file.clone())
                .into_any_element()
        });
        group = group.child(
            div()
                .id(id)
                .flex()
                .flex_col()
                .w_full()
                .max_h(px(160.0))
                .overflow_y_scroll()
                .pb(px(6.0))
                .children(rows),
        );
    }
    group.into_any_element()
}

fn resolve_option(
    tokens: &Tokens,
    file: &str,
    value: &'static str,
    label: &'static str,
    selected: bool,
    disabled: bool,
    handler: Callback2<String, String>,
) -> AnyElement {
    let file_owned = file.to_string();
    let value_owned = value.to_string();
    let base = div()
        .id(SharedString::from(format!(
            "modpack-resolve-{file}-{value}"
        )))
        .flex()
        .items_center()
        .justify_center()
        .min_h(px(28.0))
        .px(px(8.0))
        .py(px(5.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(if selected {
            tokens.border_hover
        } else {
            gpui::hsla(0.0, 0.0, 0.0, 0.0)
        })
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(if selected {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .whitespace_nowrap()
        .when(selected, |this| {
            this.bg(tokens.surface_selected)
                .shadow(vec![tokens.shadow_sm.to_box_shadow()])
        });
    let base = if disabled {
        base.opacity(tokens.disabled_opacity).cursor_default()
    } else {
        base.cursor_pointer()
            .hover(move |style| {
                if selected {
                    style
                } else {
                    style
                        .bg(tokens.surface_hover)
                        .text_color(tokens.text_primary)
                }
            })
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(file_owned.clone(), value_owned.clone(), window, cx);
            })
    };
    base.child(label).into_any_element()
}

fn render_source(
    tokens: &Tokens,
    state: &ModpackUpdateState,
    handlers: &ModpackUpdateHandlers,
) -> AnyElement {
    let disabled = state.working || state.busy;
    let remote_selected = state.source_remote && state.has_remote;
    let mut options = div().flex().gap(px(8.0)).w_full();
    if state.has_remote {
        options = options.child(source_option(
            tokens,
            SourceOption {
                id: "modpack-source-remote",
                selected: remote_selected,
                disabled,
                icon: remote_icon(state.pack, 18.0),
                title: "Versión publicada",
                subtitle: state
                    .pack
                    .map(|pack| pack.source.clone())
                    .unwrap_or_default(),
                value: true,
            },
            handlers.on_source.clone(),
        ));
    }
    options = options.child(source_option(
        tokens,
        SourceOption {
            id: "modpack-source-local",
            selected: !remote_selected,
            disabled,
            icon: svg()
                .path("icons/instance/folder.svg")
                .size(px(18.0))
                .text_color(tokens.text_secondary)
                .into_any_element(),
            title: "Archivo local (.mrpack / .zip)",
            subtitle: ".mrpack / .zip".to_string(),
            value: false,
        },
        handlers.on_source.clone(),
    ));

    let control: AnyElement = if remote_selected {
        if state.loading_versions {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(tokens.font_size_sm)
                .text_color(tokens.text_secondary)
                .child(spinner(tokens.text_secondary))
                .child("Cargando...")
                .into_any_element()
        } else if state.versions.is_empty() {
            div()
                .text_size(tokens.font_size_sm)
                .text_color(tokens.text_secondary)
                .child("No hay otras versiones publicadas disponibles.")
                .into_any_element()
        } else {
            let rows = state.versions.iter().map(|version| {
                let selected = state.selected_version == Some(version.id.as_str());
                let handler = handlers.on_select_version.clone();
                let id = version.id.clone();
                let base = div()
                    .id(SharedString::from(format!(
                        "modpack-update-version-{}",
                        version.id
                    )))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .w_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(if selected {
                        tokens.accent
                    } else {
                        tokens.border
                    })
                    .bg(if selected {
                        tokens.surface_selected
                    } else {
                        tokens.bg_input
                    })
                    .cursor_pointer()
                    .hover(|style| style.bg(tokens.surface_hover));
                let row = if disabled {
                    base.opacity(tokens.disabled_opacity).cursor_not_allowed()
                } else {
                    base.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        handler(id.clone(), window, cx);
                    })
                };
                row.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            div()
                                .w_full()
                                .text_size(tokens.font_size_control)
                                .font(tokens.font(tokens.font_weight_medium))
                                .text_color(tokens.text_primary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(version.name.clone()),
                        )
                        .child(
                            div()
                                .w_full()
                                .text_size(tokens.font_size_sm)
                                .text_color(tokens.text_muted)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(version.version.clone()),
                        ),
                )
                .when(selected, |this| {
                    this.child(
                        svg()
                            .path("icons/ui/check.svg")
                            .size(px(14.0))
                            .flex_shrink_0()
                            .text_color(tokens.accent),
                    )
                })
                .into_any_element()
            });
            div()
                .id("modpack-update-versions")
                .flex()
                .flex_col()
                .gap(px(4.0))
                .w_full()
                .max_h(px(160.0))
                .overflow_y_scroll()
                .children(rows)
                .into_any_element()
        }
    } else {
        let choose_handler = handlers.on_choose_file.clone();
        let choose = secondary_button(tokens, "modpack-choose-file")
            .when(disabled, |this| {
                this.opacity(tokens.disabled_opacity).cursor_not_allowed()
            })
            .when(!disabled, |this| {
                this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    choose_handler(window, cx);
                })
            })
            .child("Elegir archivo");
        let mut column = div().flex().flex_col().gap(px(8.0)).w_full().child(choose);
        if let Some(path) = state.local_path {
            column = column.child(
                div()
                    .text_size(tokens.font_size_sm)
                    .text_color(tokens.text_muted)
                    .child(path.to_string()),
            );
        }
        column.into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(16.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .child(
            div()
                .text_size(tokens.font_size_label)
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_secondary)
                .child(crate::services::i18n::t("modpack.updateSource").to_uppercase()),
        )
        .child(options)
        .child(control)
        .into_any_element()
}

fn render_preview(
    tokens: &Tokens,
    state: &ModpackUpdateState,
    handlers: &ModpackUpdateHandlers,
    preview: &Preview,
) -> AnyElement {
    let source_label = if state.source_remote {
        "Versión publicada"
    } else {
        "Archivo local (.mrpack / .zip)"
    };
    let source_icon = if state.source_remote {
        remote_icon(state.pack, 13.0)
    } else {
        svg()
            .path("icons/instance/folder.svg")
            .size(px(13.0))
            .text_color(tokens.text_secondary)
            .into_any_element()
    };
    let source_chip = div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .flex_shrink_0()
        .px(px(7.0))
        .py(px(3.0))
        .rounded_full()
        .bg(tokens.surface_hover)
        .text_color(tokens.text_secondary)
        .text_size(tokens.font_size_sm)
        .child(source_icon)
        .child(source_label);

    let clear_handler = handlers.on_clear_preview.clone();
    let change_source = div()
        .id("modpack-change-source")
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(6.0))
        .py(px(4.0))
        .rounded(tokens.radius_sm)
        .when(state.working, |this| {
            this.opacity(tokens.disabled_opacity).cursor_not_allowed()
        })
        .when(!state.working, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover))
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    clear_handler(window, cx);
                })
        })
        .child(
            svg()
                .path("icons/nav/edit.svg")
                .size(px(13.0))
                .text_color(tokens.text_secondary),
        )
        .child(
            div()
                .text_size(tokens.font_size_sm)
                .text_color(tokens.text_secondary)
                .child("Cambiar"),
        );

    let mut head = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(12.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(tokens.font_size_lg)
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(tokens.text_primary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(preview.name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .flex_shrink_0()
                        .child(source_chip)
                        .child(change_source),
                ),
        );
    if let Some(pack) = state.pack {
        head = head.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(diff_row(
                    tokens,
                    img("images/instances/vanilla.png")
                        .object_fit(ObjectFit::Contain)
                        .size(px(18.0))
                        .into_any_element(),
                    "Minecraft",
                    &pack.game_version,
                    &preview.game_version,
                ))
                .child(diff_row(
                    tokens,
                    svg()
                        .path("icons/instance/puzzle.svg")
                        .size(px(18.0))
                        .text_color(tokens.text_secondary)
                        .into_any_element(),
                    "Modpack",
                    &pack.version,
                    &preview.version,
                )),
        );
    }

    let diff = div()
        .flex()
        .flex_col()
        .w_full()
        .overflow_hidden()
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .child(diff_group(
            tokens,
            DiffGroup {
                id: "modpack-diff-added",
                marker: "+",
                label: "Archivos añadidos",
                files: &preview.added,
                marker_bg: tokens.success_rgb.with_alpha(0.14),
                marker_fg: tokens.success,
            },
            false,
        ))
        .child(diff_group(
            tokens,
            DiffGroup {
                id: "modpack-diff-changed",
                marker: "~",
                label: "Archivos cambiados",
                files: &preview.changed,
                marker_bg: tokens.accent_rgb.with_alpha(0.14),
                marker_fg: tokens.accent,
            },
            false,
        ))
        .child(diff_group(
            tokens,
            DiffGroup {
                id: "modpack-diff-removed",
                marker: "−",
                label: "Archivos eliminados",
                files: &preview.removed,
                marker_bg: tokens.error_rgb.with_alpha(0.14),
                marker_fg: tokens.error,
            },
            true,
        ));

    let mut conflicts = div().flex().flex_col().gap(px(8.0)).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(tokens.font_size_control)
            .font(tokens.font(tokens.font_weight_medium))
            .text_color(tokens.text_primary)
            .child("Conflictos")
            .child(
                div()
                    .px(px(8.0))
                    .py(px(1.0))
                    .rounded_full()
                    .bg(tokens.surface_hover)
                    .text_size(px(10.5))
                    .font(tokens.font(gpui::FontWeight(600.0)))
                    .text_color(tokens.text_secondary)
                    .child(preview.conflicts.len().to_string()),
            ),
    );
    if !preview.conflicts.is_empty() {
        let disabled = state.working || state.busy;
        conflicts = conflicts.child(
            div()
                .text_size(tokens.font_size_sm)
                .text_color(tokens.text_secondary)
                .child("Elige qué hacer con cada archivo modificado antes de aplicar la actualización."),
        );
        let rows = preview.conflicts.iter().map(|file| {
            let resolution = state.resolutions.get(file).map(String::as_str);
            let segmented = div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap(px(3.0))
                .p(px(3.0))
                .border_1()
                .border_color(tokens.border)
                .rounded(tokens.radius_sm)
                .bg(tokens.bg_input)
                .child(resolve_option(
                    tokens,
                    file,
                    "keep",
                    "Conservar mi archivo",
                    resolution == Some("keep"),
                    disabled,
                    handlers.on_resolve.clone(),
                ))
                .child(resolve_option(
                    tokens,
                    file,
                    "replace",
                    "Usar archivo del pack",
                    resolution == Some("replace"),
                    disabled,
                    handlers.on_resolve.clone(),
                ));
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .p(px(10.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_card)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(tokens.font_size_sm)
                        .text_color(tokens.text_secondary)
                        .child(file.clone()),
                )
                .child(segmented)
                .into_any_element()
        });
        conflicts = conflicts.child(
            div()
                .id("modpack-update-conflicts")
                .flex()
                .flex_col()
                .gap(px(8.0))
                .w_full()
                .max_h(px(260.0))
                .overflow_y_scroll()
                .children(rows),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(head)
        .child(diff)
        .child(conflicts)
        .into_any_element()
}

fn render_footer(
    tokens: &Tokens,
    state: &ModpackUpdateState,
    handlers: &ModpackUpdateHandlers,
) -> AnyElement {
    let close_label = if state.applied { "Cerrar" } else { "Cancelar" };
    let close_handler = handlers.on_close.clone();
    let close = secondary_button(tokens, "modpack-update-close")
        .when(state.working, |this| {
            this.opacity(tokens.disabled_opacity).cursor_not_allowed()
        })
        .when(!state.working, |this| {
            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                close_handler(window, cx);
            })
        })
        .child(close_label);

    let mut footer = div()
        .flex()
        .items_center()
        .justify_end()
        .w_full()
        .gap(px(10.0))
        .child(close);

    if !state.applied {
        let has_preview = state.preview.is_some();
        let can_apply = state.preview.is_some_and(|preview| {
            preview.conflicts.iter().all(|file| {
                matches!(
                    state.resolutions.get(file).map(String::as_str),
                    Some("keep") | Some("replace")
                )
            })
        });
        let can_prepare = !state.loading_versions
            && if state.source_remote && state.has_remote {
                state.selected_version.is_some()
            } else {
                state.local_path.is_some()
            };
        let disabled = state.working
            || state.busy
            || if has_preview {
                !can_apply
            } else {
                !can_prepare
            };
        let action_handler = if has_preview {
            handlers.on_apply.clone()
        } else {
            handlers.on_prepare.clone()
        };
        let label = if has_preview { "Aplicar" } else { "Procesar" };
        let primary = primary_button(tokens, "modpack-update-action")
            .when(disabled, |this| {
                this.opacity(tokens.disabled_opacity).cursor_not_allowed()
            })
            .when(!disabled, |this| {
                this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    action_handler(window, cx);
                })
            })
            .when(state.working, |this| {
                this.child(spinner(tokens.accent_text))
            })
            .when(!state.working, |this| this.child(label));
        footer = footer.child(primary);
    }

    footer.into_any_element()
}

pub fn render(
    tokens: &Tokens,
    window: &Window,
    state: &ModpackUpdateState,
    handlers: &ModpackUpdateHandlers,
) -> AnyElement {
    if !state.open {
        return div().into_any_element();
    }

    let close = handlers.on_close.clone();
    let modal = Modal::new("modpack-update")
        .title("Actualizar modpack")
        .width(PixelsOrPercent::Pixels(px(700.0)))
        .close_disabled(state.working)
        .scroll_body(true)
        .on_close(move |window, cx| close(window, cx));

    let mut body = div().flex().flex_col().gap(tokens.space_md).min_w(px(0.0));

    if state.applied {
        body = body.child(
            div()
                .text_size(tokens.font_size_base)
                .text_color(tokens.text_primary)
                .child("Modpack actualizado correctamente."),
        );
    } else if let Some(preview) = state.preview {
        body = body.child(render_preview(tokens, state, handlers, preview));
    } else {
        body = body.child(render_source(tokens, state, handlers));
    }

    if let Some(error) = state.error {
        body = body.child(
            div()
                .w_full()
                .p(px(10.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(tokens.error_rgb.with_alpha(0.2))
                .bg(tokens.error_rgb.with_alpha(0.1))
                .text_size(tokens.font_size_sm)
                .text_color(tokens.error)
                .child(error.to_string()),
        );
    }

    modal.render(
        tokens,
        window,
        body,
        Some(render_footer(tokens, state, handlers)),
        None,
    )
}
