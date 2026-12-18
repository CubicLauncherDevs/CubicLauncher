use std::rc::Rc;

use gpui::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::cubview::CubView;
use super::svg_icon;
use crate::theme::Tokens;

pub struct SkinPreviewProps<'a> {
    pub tokens: &'a Tokens,
    pub viewer: Entity<CubView>,
    pub has_skin: bool,
    pub dragging_png: bool,
    pub drop_target_active: bool,
    pub rotate: bool,
    pub eyes: bool,
    pub has_eyes: bool,
    pub motion_allowed: bool,
    pub on_toggle_rotate: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_toggle_eyes: Rc<dyn Fn(&mut Window, &mut App)>,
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
        let motion_button = |id: &'static str,
                             active: bool,
                             icon: &'static str,
                             label: &'static str,
                             toggle: Rc<dyn Fn(&mut Window, &mut App)>|
         -> AnyElement {
            div()
                .id(id)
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
                .aria_label(label)
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    toggle(window, cx);
                })
                .child(svg_icon(
                    icon,
                    14.0,
                    if active {
                        tokens.accent_text
                    } else {
                        tokens.text_primary
                    },
                ))
                .into_any_element()
        };
        let mut controls = div()
            .absolute()
            .top(px(8.0))
            .left(px(8.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(motion_button(
                "skin-preview-rotate",
                props.rotate,
                "icons/ui/refresh.svg",
                "Girar",
                props.on_toggle_rotate,
            ));
        if props.has_eyes {
            controls = controls.child(motion_button(
                "skin-preview-eyes",
                props.eyes,
                "icons/ui/eye.svg",
                "Mover los ojos",
                props.on_toggle_eyes,
            ));
        }
        root = root.child(controls);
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
