use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Hsla, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
    RenderImage, SharedString, Styled, StyledImage, TimedTransformation, Transformation, Window,
    div, img, px, svg,
};

use crate::components::Modal;
use crate::components::modal::PixelsOrPercent;
use crate::services::market_types::{DependencyKind, DependencyPrompt, ResolvedDependency};
use crate::theme::Tokens;

pub struct DependencyModalHandlers {
    pub on_confirm: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_cancel: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_toggle_optional: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_enable_dependency: Rc<dyn Fn(String, &mut Window, &mut App)>,
}

#[derive(Clone, Copy)]
enum ModalButtonKind {
    Primary,
    Secondary,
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

fn modal_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    kind: ModalButtonKind,
    disabled: bool,
    handler: Rc<dyn Fn(&mut Window, &mut App)>,
) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    let base = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(14.0))
        .py(px(8.0))
        .rounded(tokens.radius_sm)
        .text_size(px(10.92))
        .font(tokens.font(tokens.font_weight_bold));
    let styled = match kind {
        ModalButtonKind::Primary => base
            .bg(tokens.accent)
            .text_color(tokens.accent_text)
            .when(!disabled, |this| {
                this.hover(|style| style.bg(tokens.accent_hover))
            }),
        ModalButtonKind::Secondary => base
            .bg(tokens.bg_input)
            .text_color(tokens.text_primary)
            .border_1()
            .border_color(tokens.border)
            .when(!disabled, |this| {
                this.hover(|style| style.bg(tokens.surface_hover))
            }),
    };
    if disabled {
        styled.opacity(0.55).cursor_not_allowed()
    } else {
        styled
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(window, cx);
            })
    }
}

fn version_type_label(version_type: Option<&str>) -> &'static str {
    match version_type {
        Some("beta") => "Beta",
        Some("alpha") => "Alpha",
        _ => "Release",
    }
}

fn cubic_logo(tokens: &Tokens) -> AnyElement {
    svg()
        .path("icons/brand/cubic.svg")
        .size(px(20.0))
        .text_color(tokens.text_muted)
        .into_any_element()
}

fn status_element(
    tokens: &Tokens,
    color: Hsla,
    icon: Option<&'static str>,
    text: &'static str,
    muted: bool,
) -> AnyElement {
    let mut status = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .flex_shrink_0()
        .text_size(px(9.8))
        .font(tokens.font(if muted {
            tokens.font_weight_medium
        } else {
            tokens.font_weight_bold
        }))
        .text_color(color);
    if muted {
        status = status.opacity(0.7);
    }
    if let Some(icon) = icon {
        status = status.child(svg().path(icon).size(px(14.0)).text_color(color));
    }
    status.child(text).into_any_element()
}

fn dependency_row(
    tokens: &Tokens,
    prompt: &DependencyPrompt,
    dependency: &ResolvedDependency,
    selected_optional_keys: &HashSet<String>,
    selectable: bool,
    nested: bool,
    icons: &HashMap<String, Arc<RenderImage>>,
    handlers: &DependencyModalHandlers,
) -> AnyElement {
    let selected = dependency.selected(selected_optional_keys);
    let disabled_file = dependency
        .disabled_file
        .as_deref()
        .filter(|file| !file.is_empty());
    let error_text = dependency
        .error
        .as_deref()
        .filter(|error| !error.is_empty());
    let has_error = error_text.is_some();

    let border_color = if disabled_file.is_some() {
        tokens.warning_rgb.with_alpha(0.30)
    } else if has_error {
        tokens.error_rgb.with_alpha(0.30)
    } else if dependency.installed {
        tokens.success_rgb.with_alpha(0.25)
    } else if selectable && selected {
        tokens.accent_rgb.with_alpha(0.35)
    } else {
        tokens.border
    };

    let mut row = div()
        .flex()
        .items_center()
        .gap(px(9.0))
        .min_w(px(0.0))
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .bg(if nested {
            tokens.bg_card
        } else {
            tokens.bg_input
        })
        .border_1()
        .border_color(border_color)
        .rounded(tokens.radius_sm)
        .when(nested, |this| this.ml(px(26.0)));

    if selectable {
        let checked = selected || dependency.installed;
        let checkbox_disabled = prompt.busy
            || dependency.installed
            || (!selected
                && (disabled_file.is_some() || dependency.version.is_none() || has_error));
        let toggle = handlers.on_toggle_optional.clone();
        let key = dependency.key.clone();
        let checkbox_id = SharedString::from(format!("dependency-check-{}", dependency.key));
        let mut checkbox = div()
            .id(checkbox_id)
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .flex_shrink_0()
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(if checked {
                tokens.accent
            } else {
                tokens.border
            })
            .bg(if checked {
                tokens.accent
            } else {
                tokens.bg_input
            });
        if checked {
            checkbox = checkbox.child(
                svg()
                    .path("icons/ui/check.svg")
                    .size(px(11.0))
                    .text_color(tokens.accent_text),
            );
        }
        if checkbox_disabled {
            checkbox = checkbox.opacity(0.6).cursor_not_allowed();
        } else {
            checkbox = checkbox.cursor_pointer().on_mouse_down(
                MouseButton::Left,
                move |_event, window, cx| {
                    cx.stop_propagation();
                    toggle(key.clone(), window, cx);
                },
            );
        }
        row = row.child(checkbox);
    } else {
        row = row.child(
            div()
                .flex()
                .flex_shrink_0()
                .text_color(tokens.text_secondary)
                .child(
                    svg()
                        .path("icons/ui/lock.svg")
                        .size(px(13.0))
                        .text_color(tokens.text_secondary),
                ),
        );
    }

    let icon = dependency
        .icon_url
        .as_deref()
        .and_then(|url| icons.get(url))
        .cloned()
        .or_else(|| dependency.icon_image.clone());
    let mut icon_box = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(32.0))
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_card)
        .border_1()
        .border_color(tokens.border);
    if let Some(image) = icon {
        icon_box = icon_box.child(img(image).size_full().object_fit(ObjectFit::Contain));
    } else {
        icon_box = icon_box.child(cubic_logo(tokens));
    }
    row = row.child(icon_box);

    let mut meta = dependency.source.label().to_string();
    if dependency.installed {
        meta.push_str(" · Ya instalada");
    } else if disabled_file.is_some() {
        meta.push_str(" · Deshabilitada");
    } else if let Some(version) = dependency.version.as_ref() {
        meta.push_str(&format!(
            " · {} · {}",
            version.version_number,
            version_type_label(version.version_type.as_deref())
        ));
    } else if let Some(error) = error_text {
        meta.push_str(&format!(" · {error}"));
    }

    let mut info = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .flex_1()
        .min_w(px(0.0))
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(11.48))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary)
                .child(dependency.title.clone()),
        )
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(10.08))
                .text_color(tokens.text_secondary)
                .child(meta),
        );
    if dependency.pinned_mismatch
        && let Some(version) = dependency.version.as_ref()
    {
        info = info.child(
            div()
                .w_full()
                .text_size(px(9.8))
                .line_height(px(13.72))
                .text_color(tokens.warning)
                .whitespace_normal()
                .child(format!(
                    "La versión fijada por el autor no es compatible; se usará {}.",
                    version.version_number
                )),
        );
    }
    row = row.child(info);

    if let Some(filename) = disabled_file {
        let enable = handlers.on_enable_dependency.clone();
        let file = filename.to_string();
        let mut button = div()
            .id(SharedString::from(format!(
                "dependency-enable-{}",
                dependency.key
            )))
            .flex_shrink_0()
            .px(px(8.0))
            .py(px(4.0))
            .text_size(px(9.8))
            .font(tokens.font(tokens.font_weight_bold))
            .text_color(tokens.text_primary)
            .bg(tokens.bg_card)
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm);
        if prompt.busy {
            button = button.opacity(0.55).cursor_not_allowed();
        } else {
            button = button
                .cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover))
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    enable(file.clone(), window, cx);
                });
        }
        row = row.child(button.child("Habilitar"));
    }

    let status = if dependency.installed {
        status_element(
            tokens,
            tokens.success,
            Some("icons/ui/check-circle.svg"),
            "Ya instalada",
            false,
        )
    } else if disabled_file.is_some() {
        status_element(
            tokens,
            tokens.warning,
            Some("icons/ui/status-warning.svg"),
            "Deshabilitada",
            false,
        )
    } else if has_error {
        status_element(
            tokens,
            tokens.error,
            Some("icons/ui/error.svg"),
            "No disponible",
            false,
        )
    } else if selectable && !selected {
        status_element(tokens, tokens.text_secondary, None, "Opcional", true)
    } else {
        status_element(
            tokens,
            tokens.text_secondary,
            Some("icons/ui/download.svg"),
            "Se instalará",
            false,
        )
    };
    row.child(status).into_any_element()
}

pub fn render_dependencies_modal(
    tokens: &Tokens,
    prompt: Option<&DependencyPrompt>,
    selected_optional_keys: &HashSet<String>,
    icons: &HashMap<String, Arc<RenderImage>>,
    handlers: &DependencyModalHandlers,
) -> Option<AnyElement> {
    let prompt = prompt?;

    let required: Vec<&ResolvedDependency> = prompt
        .dependencies
        .iter()
        .filter(|dependency| {
            dependency.kind == DependencyKind::Required && dependency.optional_ancestor.is_none()
        })
        .collect();
    let optional: Vec<&ResolvedDependency> = prompt
        .dependencies
        .iter()
        .filter(|dependency| dependency.kind == DependencyKind::Optional)
        .collect();
    let gated: Vec<&ResolvedDependency> = prompt
        .dependencies
        .iter()
        .filter(|dependency| {
            dependency.kind == DependencyKind::Required && dependency.optional_ancestor.is_some()
        })
        .collect();

    let selected_missing = prompt
        .dependencies
        .iter()
        .filter(|dependency| {
            dependency.selected(selected_optional_keys)
                && !dependency.installed
                && dependency
                    .disabled_file
                    .as_deref()
                    .is_none_or(str::is_empty)
                && dependency.version.is_some()
                && dependency.error.as_deref().is_none_or(str::is_empty)
        })
        .count();
    let blocked = prompt.dependencies.iter().any(|dependency| {
        dependency.selected(selected_optional_keys)
            && !dependency.installed
            && (dependency.version.is_none()
                || dependency
                    .error
                    .as_deref()
                    .is_some_and(|error| !error.is_empty())
                || dependency
                    .disabled_file
                    .as_deref()
                    .is_some_and(|file| !file.is_empty()))
    });

    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w_full()
        .min_w(px(0.0))
        .child(
            div()
                .text_size(px(11.9))
                .line_height(px(17.85))
                .text_color(tokens.text_secondary)
                .whitespace_normal()
                .child(format!(
                    "«{}» necesita estos complementos para funcionar.",
                    prompt.project.title
                )),
        );

    if !required.is_empty() {
        body = body.child(
            div()
                .mt(px(4.0))
                .text_size(px(9.52))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_secondary)
                .child("REQUERIDAS"),
        );
        let mut list = div().flex().flex_col().gap(px(6.0)).w_full().min_w(px(0.0));
        for dependency in required {
            list = list.child(dependency_row(
                tokens,
                prompt,
                dependency,
                selected_optional_keys,
                false,
                false,
                icons,
                handlers,
            ));
        }
        body = body.child(list);
    }

    if !optional.is_empty() {
        body = body.child(
            div()
                .mt(px(4.0))
                .text_size(px(9.52))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_secondary)
                .child("OPCIONALES"),
        );
        let mut list = div().flex().flex_col().gap(px(6.0)).w_full().min_w(px(0.0));
        for dependency in optional {
            list = list.child(dependency_row(
                tokens,
                prompt,
                dependency,
                selected_optional_keys,
                true,
                false,
                icons,
                handlers,
            ));
            for child in gated.iter().copied() {
                if child.optional_ancestor.as_deref() == Some(dependency.key.as_str())
                    && child.selected(selected_optional_keys)
                {
                    list = list.child(dependency_row(
                        tokens,
                        prompt,
                        child,
                        selected_optional_keys,
                        false,
                        true,
                        icons,
                        handlers,
                    ));
                }
            }
        }
        body = body.child(list);
    }

    if prompt.dependencies.is_empty() {
        body = body.child(
            div()
                .text_size(px(11.2))
                .text_color(tokens.text_secondary)
                .child("No se encontraron dependencias."),
        );
    }
    if blocked {
        body = body.child(
            div()
                .text_size(px(10.5))
                .line_height(px(15.75))
                .text_color(tokens.error)
                .whitespace_normal()
                .child("Falta una dependencia seleccionada. No se puede completar la instalación."),
        );
    }
    if let Some(error) = prompt.error.as_deref().filter(|error| !error.is_empty()) {
        body = body.child(
            div()
                .text_size(px(10.5))
                .line_height(px(15.75))
                .text_color(tokens.error)
                .whitespace_normal()
                .child(error.to_string()),
        );
    }

    let mut footer = div().flex().items_center().gap(tokens.modal_footer_gap);
    let cancel = modal_button(
        tokens,
        "market-dependencies-cancel",
        ModalButtonKind::Secondary,
        prompt.busy,
        handlers.on_cancel.clone(),
    )
    .child("Cancelar");
    footer = footer.child(cancel);

    let confirm_disabled = prompt.busy || blocked;
    let mut confirm = modal_button(
        tokens,
        "market-dependencies-confirm",
        ModalButtonKind::Primary,
        confirm_disabled,
        handlers.on_confirm.clone(),
    );
    if prompt.busy {
        confirm = confirm.child(spinner(tokens.accent_text));
    }
    confirm = confirm.child(format!("Instalar {} archivos", selected_missing + 1));
    footer = footer.child(confirm);

    let close = handlers.on_cancel.clone();
    let modal = Modal::new("market-dependencies")
        .title("Dependencias")
        .width(PixelsOrPercent::Pixels(px(560.0)))
        .scroll_body(true)
        .close_disabled(prompt.busy)
        .on_close(move |window, cx| close(window, cx));

    Some(modal.render(tokens, body, Some(footer.into_any_element()), None))
}
