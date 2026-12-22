use gpui::{
    AnyElement, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::cubview::CubView;
use super::svg_icon;
use crate::callbacks::*;
use crate::theme::Tokens;

pub struct SkinPreviewProps<'a> {
    pub tokens: &'a Tokens,
    pub viewer: Entity<CubView>,
    pub has_skin: bool,
    pub dragging_png: bool,
    pub drop_target_active: bool,
    pub rotate: bool,
    pub motion_allowed: bool,
    pub on_toggle_rotate: Callback,
}

pub fn render_skin_preview(props: SkinPreviewProps) -> AnyElement {
    let tokens = props.tokens;
    if !props.has_skin {
        return div()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .text_size(px(11.9))
            .text_color(tokens.text_muted)
            .child("No hay skin activa")
            .into_any_element();
    }
    let mut root = div()
        .relative()
        .min_w(px(0.0))
        .min_h(px(260.0))
        .size_full()
        .overflow_hidden()
        .child(props.viewer.clone());
    if props.motion_allowed {
        root = root.child(rotate_button(tokens, props.rotate, props.on_toggle_rotate));
    }
    if props.dragging_png && props.drop_target_active {
        root = root.child(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .bg(tokens.bg_overlay)
                .text_size(px(11.9))
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_primary)
                .child(svg_icon("icons/ui/upload.svg", 32.0, tokens.text_primary))
                .child("Suelta la skin aquí"),
        );
    }
    root.into_any_element()
}

/// Botón que para o reanuda el giro del visor.
pub fn rotate_button(tokens: &Tokens, active: bool, on_toggle: Callback) -> AnyElement {
    let (bg, border, color) = if active {
        (tokens.accent, tokens.accent, tokens.accent_text)
    } else {
        (tokens.bg_overlay, tokens.border, tokens.text_primary)
    };
    let hover = if active {
        tokens.accent_hover
    } else {
        tokens.surface_hover
    };
    div()
        .id("skin-preview-rotate")
        .absolute()
        .top(px(8.0))
        .left(px(8.0))
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .rounded(tokens.radius_sm)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .aria_label("Girar")
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            on_toggle(window, cx);
        })
        .child(svg_icon("icons/ui/refresh.svg", 14.0, color))
        .into_any_element()
}
