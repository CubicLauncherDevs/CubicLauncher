use std::rc::Rc;

use gpui::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::skin3d::Skin3dViewer;
use super::svg_icon;
use crate::theme::Tokens;

pub struct SkinPreviewProps<'a> {
    pub tokens: &'a Tokens,
    pub viewer: Entity<Skin3dViewer>,
    pub has_skin: bool,
    pub dragging_png: bool,
    pub drop_target_active: bool,
    pub rotate: bool,
    pub on_toggle_rotate: Rc<dyn Fn(&mut Window, &mut App)>,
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
    let active = props.rotate;
    let toggle = props.on_toggle_rotate;
    root = root.child(
        div()
            .absolute()
            .top(px(8.0))
            .left(px(8.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .id("skin-preview-rotate")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .bg(if active {
                        tokens.accent
                    } else {
                        tokens.bg_overlay
                    })
                    .border_1()
                    .border_color(if active { tokens.accent } else { tokens.border })
                    .rounded(tokens.radius_sm)
                    .text_color(if active {
                        tokens.accent_text
                    } else {
                        tokens.text_primary
                    })
                    .cursor_pointer()
                    .hover(move |style| {
                        if active {
                            style.bg(tokens.accent_hover)
                        } else {
                            style
                                .bg(tokens.surface_hover)
                                .text_color(tokens.text_primary)
                        }
                    })
                    .aria_label("Girar")
                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        toggle(window, cx);
                    })
                    .child(svg_icon(
                        "icons/ui/refresh.svg",
                        14.0,
                        if active {
                            tokens.accent_text
                        } else {
                            tokens.text_primary
                        },
                    )),
            ),
    );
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
