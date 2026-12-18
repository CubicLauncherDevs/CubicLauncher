use gpui::{
    AnyElement, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
    SharedString, Styled, StyledImage, div, img, px, svg,
};

use crate::theme::Tokens;
use crate::views::edit_instance::INSTANCE_LOGOS;

use super::{InstanceDrawerHandlers, InstanceDrawerState};

pub(super) fn render(
    tokens: &Tokens,
    state: &InstanceDrawerState,
    handlers: &InstanceDrawerHandlers,
) -> AnyElement {
    let current_icon = state.selected_icon.unwrap_or("");

    let logo_buttons = INSTANCE_LOGOS.into_iter().map(|file| {
        let value = format!("/images/instances/{file}");
        let selected = current_icon == value;
        let handler = handlers.on_select_icon.clone();
        let click_value = if selected { None } else { Some(value) };
        div()
            .id(SharedString::from(format!("instance-drawer-icon-{file}")))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(px(38.0))
            .p(px(4.0))
            .border_2()
            .border_color(if selected {
                tokens.accent
            } else {
                tokens.border
            })
            .bg(if selected {
                tokens.surface_hover
            } else {
                tokens.surface_raised
            })
            .cursor_pointer()
            .hover(|style| {
                if selected {
                    style
                } else {
                    style
                        .bg(tokens.surface_active)
                        .border_color(tokens.text_secondary)
                }
            })
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(click_value.clone(), window, cx);
            })
            .child(
                img(format!("images/instances/{file}"))
                    .object_fit(ObjectFit::Contain)
                    .size(px(26.0)),
            )
            .into_any_element()
    });

    let upload = handlers.on_upload_icon.clone();
    let upload_button = div()
        .id("instance-drawer-icon-upload")
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(38.0))
        .p(px(4.0))
        .border_2()
        .border_color(tokens.border)
        .bg(tokens.surface_raised)
        .text_color(tokens.text_tertiary)
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(tokens.surface_active)
                .border_color(tokens.accent)
                .text_color(tokens.accent)
        })
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            upload(window, cx);
        })
        .child(
            svg()
                .path("icons/ui/upload.svg")
                .size(px(16.0))
                .text_color(tokens.text_tertiary),
        )
        .into_any_element();

    div()
        .flex()
        .flex_col()
        .w_full()
        .child(
            div()
                .mb(px(4.0))
                .text_size(px(14.0))
                .text_color(tokens.text_primary)
                .child("Logo de la Instancia"),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(0.0))
                .children(logo_buttons)
                .child(upload_button),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .mt(px(10.0))
                .child(
                    div()
                        .mb(px(4.0))
                        .text_size(px(14.0))
                        .text_color(tokens.text_primary)
                        .child("Nombre de la Instancia"),
                )
                .child(
                    div()
                        .w_full()
                        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                            cx.stop_propagation();
                        })
                        .child(state.name_input.clone()),
                ),
        )
        .into_any_element()
}
