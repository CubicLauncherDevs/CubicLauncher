use gpui::{
    AnyElement, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, Window, div,
    px,
};

use crate::callbacks::*;
use crate::components::Modal;
use crate::components::modal::PixelsOrPercent;
use crate::theme::Tokens;

#[derive(Clone)]
pub struct JavaPromptState {
    pub version: u8,
    pub instance_uuid: String,
    pub server_address: Option<String>,
}

pub struct JavaPromptHandlers {
    pub on_cancel: Callback,
    pub on_install: Callback,
}

pub fn render(
    tokens: &Tokens,
    window: &Window,
    state: &JavaPromptState,
    handlers: &JavaPromptHandlers,
) -> AnyElement {
    let on_cancel = handlers.on_cancel.clone();
    let close_cancel = handlers.on_cancel.clone();
    let on_install = handlers.on_install.clone();

    let body = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w_full()
        .text_size(px(14.4))
        .line_height(px(21.6))
        .text_color(tokens.text_secondary)
        .child(crate::services::i18n::t_params(
            "launch.jreMissingBody",
            &[("version", &state.version.to_string())],
        ));

    let cancel = div()
        .id("java-prompt-cancel")
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_input)
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(tokens.text_primary)
        .cursor_pointer()
        .hover(|style| style.bg(tokens.surface_hover))
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            on_cancel(window, cx);
        })
        .child("Cancelar");

    let install = div()
        .id("java-prompt-install")
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .bg(tokens.accent)
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.accent_text)
        .cursor_pointer()
        .hover(|style| style.opacity(0.9))
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            on_install(window, cx);
        })
        .child("Instalar");

    let footer = div()
        .flex()
        .items_center()
        .justify_end()
        .w_full()
        .gap(px(10.0))
        .child(cancel)
        .child(install);

    Modal::new("java-missing-prompt")
        .title(crate::services::i18n::t("launch.jreMissingTitle"))
        .width(PixelsOrPercent::Pixels(px(460.0)))
        .on_close(move |window, cx| close_cancel(window, cx))
        .render(tokens, window, body, Some(footer.into_any_element()), None)
}
