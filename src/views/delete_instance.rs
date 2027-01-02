use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, InteractiveElement, IntoElement, ParentElement, Styled, Window, div, px};

use crate::callbacks::*;
use crate::components::Modal;
use crate::components::modal::PixelsOrPercent;
use crate::theme::Tokens;

pub struct DeleteInstanceHandlers {
    pub on_cancel: Callback,
    pub on_confirm: Callback,
}

pub fn render(
    tokens: &Tokens,
    window: &Window,
    instance_name: &str,
    busy: bool,
    error: Option<&str>,
    handlers: &DeleteInstanceHandlers,
) -> AnyElement {
    let on_cancel = handlers.on_cancel.clone();
    let close_cancel = handlers.on_cancel.clone();
    let on_confirm = handlers.on_confirm.clone();

    let mut body = div().flex().flex_col().gap(px(12.0));
    body = body.child(
        div()
            .text_size(px(14.4))
            .text_color(tokens.text_secondary)
            .line_height(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.0))
                    .child("¿Estás seguro de que deseas eliminar la instancia")
                    .child(
                        div()
                            .text_color(tokens.text_primary)
                            .font(tokens.font(gpui::FontWeight::BOLD))
                            .child(format!("\"{instance_name}\"")),
                    )
                    .child("? Esta acción no se puede deshacer."),
            ),
    );
    if let Some(error) = error {
        body = body.child(
            div()
                .w_full()
                .p(px(10.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(tokens.error_rgb.with_alpha(0.2))
                .bg(tokens.error_rgb.with_alpha(0.1))
                .text_size(px(12.8))
                .text_color(tokens.error)
                .child(error.to_string()),
        );
    }

    let cancel = div()
        .id("delete-instance-cancel")
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(tokens.text_secondary)
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(tokens.bg_item_active)
                .text_color(tokens.text_primary)
        })
        .when(busy, |this| this.opacity(0.5).cursor_not_allowed())
        .when(!busy, |this| {
            this.on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                on_cancel(window, cx);
            })
        })
        .child("Cancelar");

    let confirm = div()
        .id("delete-instance-confirm")
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .bg(tokens.error)
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.on_error)
        .when(busy, |this| this.opacity(0.5).cursor_not_allowed())
        .when(!busy, |this| {
            this.cursor_pointer()
                .hover(|style| style.opacity(0.9))
                .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    on_confirm(window, cx);
                })
        })
        .child(if busy {
            crate::services::i18n::t("common.deleting")
        } else {
            "Eliminar".to_string()
        });

    let footer = div()
        .flex()
        .items_center()
        .justify_end()
        .w_full()
        .gap(px(10.0))
        .child(cancel)
        .child(confirm);

    Modal::new("delete-instance")
        .title("Eliminar Instancia")
        .width(PixelsOrPercent::Pixels(px(480.0)))
        .close_disabled(busy)
        .on_close(move |window, cx| close_cancel(window, cx))
        .render(tokens, window, body, Some(footer.into_any_element()), None)
}
