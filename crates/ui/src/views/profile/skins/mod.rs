pub mod cape_list;
pub mod catalog;
pub mod cubic_auth;
pub mod cubview;
pub mod ely;
pub mod fresh_eyes;
pub mod skin_cape;
pub mod skin_preview;
pub mod tag_picker;
pub mod texture;

pub use cubic_auth::CubicAuthSkinManager;
pub use ely::ElySkinManager;
pub use skin_cape::SkinCapeManager;

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, TimedTransformation,
    Transformation, Window, div, px, svg,
};

use self::texture::{SkinModel, TextureSource};
use crate::theme::Tokens;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NoticeKind {
    Success,
    Error,
}

#[derive(Clone)]
pub(super) struct Notice {
    pub kind: NoticeKind,
    pub title: String,
    pub message: String,
}

impl Notice {
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Error,
            title: "Error".to_string(),
            message: message.into(),
        }
    }

    pub fn titled(kind: NoticeKind, title: &str, message: &str) -> Self {
        Self {
            kind,
            title: title.to_string(),
            message: message.to_string(),
        }
    }
}

#[derive(Clone)]
pub(super) struct PendingSkin {
    pub file_path: Option<String>,
    pub source_url: Option<String>,
    pub preview: TextureSource,
}

pub(super) fn spinner(color: Hsla, size: f32) -> AnyElement {
    svg()
        .path("icons/ui/loader.svg")
        .size(px(size))
        .text_color(color)
        .with_timed_transformation(TimedTransformation::rotation(
            Duration::from_millis(700),
            Transformation::default(),
        ))
        .into_any_element()
}

pub(super) fn svg_icon(
    path: impl Into<gpui::SharedString>,
    size: f32,
    color: Hsla,
) -> AnyElement {
    svg()
        .path(path)
        .size(px(size))
        .text_color(color)
        .into_any_element()
}

pub(super) fn model_locked_notice(tokens: &Tokens) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(8.0))
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .border_1()
        .border_color(tokens.accent_rgb.with_alpha(0.35))
        .rounded(tokens.radius_sm)
        .bg(tokens.accent_rgb.with_alpha(0.08))
        .text_size(px(10.08))
        .line_height(px(14.112))
        .text_color(tokens.text_primary)
        .child(svg_icon("icons/ui/lock.svg", 14.0, tokens.accent))
        .child(
            div()
                .min_w(px(0.0))
                .child("Skin delgada (Alex): no se puede cambiar a Clásico para evitar franjas negras en los brazos."),
        )
        .into_any_element()
}

pub(super) fn render_notice(tokens: &Tokens, notice: &Notice) -> AnyElement {
    let success = notice.kind == NoticeKind::Success;
    let color = if success {
        tokens.success
    } else {
        tokens.error
    };
    let rgb = if success {
        tokens.success_rgb
    } else {
        tokens.error_rgb
    };
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .w_full()
        .min_w(px(0.0))
        .p(px(9.0))
        .border_1()
        .border_color(rgb.with_alpha(0.3))
        .rounded(tokens.radius_sm)
        .bg(rgb.with_alpha(0.1))
        .child(
            div()
                .text_size(px(11.2))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(color)
                .child(notice.title.clone()),
        )
        .child(
            div()
                .text_size(px(10.5))
                .line_height(px(14.7))
                .text_color(tokens.text_secondary)
                .child(notice.message.clone()),
        )
        .into_any_element()
}

fn model_button(
    tokens: &Tokens,
    id: String,
    label: &'static str,
    active: bool,
    disabled: bool,
    locked_hint: bool,
    handler: Rc<dyn Fn(&mut Window, &mut App)>,
) -> Stateful<Div> {
    let mut button = div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .justify_center()
        .px(px(10.0))
        .py(px(4.0))
        .border_1()
        .border_color(if active {
            tokens.accent
        } else {
            gpui::hsla(0.0, 0.0, 0.0, 0.0)
        })
        .rounded(tokens.radius_sm)
        .when(active, |this| this.bg(tokens.accent_rgb.with_alpha(0.15)))
        .text_size(px(9.1))
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(if active {
            tokens.accent
        } else {
            tokens.text_secondary
        })
        .child(label);
    if locked_hint {
        button =
            button.aria_label("Una skin delgada (Alex) no se puede guardar como Clásico (Steve).");
    }
    if disabled {
        button.opacity(tokens.disabled_opacity).cursor_not_allowed()
    } else {
        let button = button.cursor_pointer();
        let button = if active {
            button
        } else {
            button.hover(|style| {
                style
                    .bg(tokens.surface_hover)
                    .text_color(tokens.text_primary)
            })
        };
        button.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            handler(window, cx);
        })
    }
}

pub(super) fn model_selector(
    tokens: &Tokens,
    prefix: &str,
    model: SkinModel,
    processing: bool,
    classic_locked: bool,
    handler: Rc<dyn Fn(SkinModel, &mut Window, &mut App)>,
) -> AnyElement {
    let classic_handler = handler.clone();
    let slim_handler = handler;
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .p(px(3.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_card)
        .child(model_button(
            tokens,
            format!("{prefix}-classic"),
            "Clásico",
            model == SkinModel::Classic,
            processing || classic_locked,
            classic_locked,
            Rc::new(move |window, cx| classic_handler(SkinModel::Classic, window, cx)),
        ))
        .child(model_button(
            tokens,
            format!("{prefix}-slim"),
            "Delgado",
            model == SkinModel::Slim,
            processing,
            false,
            Rc::new(move |window, cx| slim_handler(SkinModel::Slim, window, cx)),
        ))
        .into_any_element()
}

pub(super) fn preview_cta(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    icon_path: &'static str,
    label: impl Into<SharedString>,
    active: bool,
    disabled: bool,
    handler: Rc<dyn Fn(&mut Window, &mut App)>,
) -> AnyElement {
    let label: SharedString = label.into();
    let (border, bg, color) = if active {
        (
            tokens.accent,
            tokens.accent_rgb.with_alpha(0.16),
            tokens.accent,
        )
    } else {
        (tokens.border, tokens.bg_card, tokens.text_primary)
    };
    let button = div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(px(6.0))
        .min_w(px(0.0))
        .px(px(12.0))
        .py(px(7.0))
        .border_1()
        .border_color(border)
        .rounded(tokens.radius_sm)
        .bg(bg)
        .text_size(px(9.8))
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(color)
        .child(svg_icon(icon_path, 15.0, color))
        .child(
            div()
                .min_w(px(0.0))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(label),
        );
    let button = if disabled {
        button.opacity(tokens.disabled_opacity).cursor_not_allowed()
    } else {
        let button = button.cursor_pointer();
        let button = if active {
            button
        } else {
            button.hover(|style| style.border_color(tokens.accent).text_color(tokens.accent))
        };
        button.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            handler(window, cx);
        })
    };
    button.into_any_element()
}

pub(super) fn round_icon_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    primary: bool,
    disabled: bool,
    icon_path: &'static str,
    label: &'static str,
    handler: Rc<dyn Fn(&mut Window, &mut App)>,
) -> AnyElement {
    let busy = primary && disabled;
    let color = if primary {
        tokens.accent_text
    } else {
        tokens.text_secondary
    };
    let icon = if busy {
        spinner(
            if primary {
                tokens.accent_text
            } else {
                tokens.text_secondary
            },
            14.0,
        )
    } else {
        svg_icon(icon_path, 14.0, color)
    };
    let button = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .size(px(32.0))
        .rounded_full()
        .border_1()
        .border_color(if primary {
            tokens.accent
        } else {
            tokens.border
        })
        .bg(if primary {
            tokens.accent
        } else {
            tokens.bg_card
        })
        .text_color(color)
        .aria_label(label)
        .child(icon);
    let button = if disabled {
        button.opacity(tokens.disabled_opacity).cursor_not_allowed()
    } else {
        let button = button.cursor_pointer();
        button
            .hover(move |style| {
                if primary {
                    style
                        .bg(tokens.accent_hover)
                        .border_color(tokens.accent_hover)
                } else {
                    style
                        .bg(tokens.surface_hover)
                        .text_color(tokens.text_primary)
                }
            })
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(window, cx);
            })
    };
    button.into_any_element()
}
