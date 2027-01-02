use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Entity, InteractiveElement, IntoElement, ObjectFit, ParentElement, Styled,
    StyledImage, Window, div, img, px,
};

use crate::callbacks::*;
use crate::components::Modal;
use crate::components::input::TextInput;
use crate::components::modal::PixelsOrPercent;
use crate::services::i18n;
use crate::theme::Tokens;

pub const INSTANCE_LOGOS: [&str; 7] = [
    "vanilla.png",
    "fabric.png",
    "forge.png",
    "neoforged.png",
    "quilt.png",
    "optifine.png",
    "modth.png",
];

pub struct EditInstanceState<'a> {
    pub name: &'a Entity<TextInput>,
    pub version: &'a str,
    pub icon: Option<&'a str>,
    pub busy: bool,
    pub error: Option<&'a str>,
}

pub struct EditInstanceHandlers {
    pub on_cancel: Callback,
    pub on_save: Callback,
    pub on_duplicate: Callback,
    pub on_export: Callback,
    pub on_upload_icon: Callback,
    pub on_select_icon: Callback1<Option<String>>,
}

fn logo_asset(icon: &str) -> String {
    icon.trim_start_matches('/').to_string()
}

fn button_style(tokens: &Tokens, element: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    element
        .flex()
        .items_center()
        .justify_center()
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
}

pub fn render(
    tokens: &Tokens,
    window: &Window,
    state: &EditInstanceState,
    handlers: &EditInstanceHandlers,
) -> AnyElement {
    let close_cancel = handlers.on_cancel.clone();
    let busy = state.busy;

    let mut body = div().flex().flex_col().gap(px(20.0)).min_w(px(0.0));

    if let Some(error) = state.error {
        body = body.child(
            div()
                .w_full()
                .p(px(10.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(tokens.error_rgb.with_alpha(0.2))
                .bg(tokens.error_rgb.with_alpha(0.1))
                .text_size(px(12.8))
                .font(tokens.font(gpui::FontWeight(500.0)))
                .text_color(tokens.error)
                .text_center()
                .child(error.to_string()),
        );
    }

    let current_icon = state.icon.unwrap_or("").to_string();
    let preview_path = if current_icon.is_empty() {
        "icons/brand/cubic.svg".to_string()
    } else {
        logo_asset(&current_icon)
    };

    let identity_row = div()
        .flex()
        .items_center()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(88.0))
                .p(px(12.0))
                .flex_shrink_0()
                .rounded(tokens.radius)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_input)
                .child(
                    img(preview_path)
                        .object_fit(ObjectFit::Contain)
                        .size(px(64.0)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    div()
                        .mb(px(5.0))
                        .text_size(px(11.2))
                        .font(tokens.font(gpui::FontWeight(600.0)))
                        .text_color(tokens.text_secondary)
                        .child(i18n::t("createInstance.nameLabel").to_uppercase()),
                )
                .child(state.name.clone())
                .child(
                    div()
                        .mt(px(6.0))
                        .text_size(px(11.2))
                        .text_color(tokens.text_muted)
                        .child(format!(
                            "{}: {}",
                            i18n::t("sidebar.modals.versionLabel"),
                            state.version
                        )),
                ),
        );

    let upload_handler = handlers.on_upload_icon.clone();
    let upload_button = button_style(tokens, div().id("edit-instance-upload-icon"))
        .when(busy, |this| this.opacity(0.5).cursor_not_allowed())
        .when(!busy, |this| {
            this.on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                upload_handler(window, cx);
            })
        })
        .child(i18n::t("createInstance.uploadIconBtn"));

    let logo_buttons = INSTANCE_LOGOS.into_iter().map(|file| {
        let value = format!("/images/instances/{file}");
        let selected = current_icon == value;
        let handler = handlers.on_select_icon.clone();
        let value_for_click = value.clone();
        div()
            .id(gpui::SharedString::from(format!("edit-icon-{file}")))
            .flex()
            .items_center()
            .justify_center()
            .size(px(52.0))
            .p(px(7.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(if selected {
                tokens.accent
            } else {
                tokens.border
            })
            .bg(if selected {
                tokens.accent_rgb.with_alpha(0.1)
            } else {
                tokens.bg_input
            })
            .cursor_pointer()
            .hover(|style| {
                style
                    .border_color(tokens.accent)
                    .bg(tokens.accent_rgb.with_alpha(0.1))
            })
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(Some(value_for_click.clone()), window, cx);
            })
            .child(
                img(format!("images/instances/{file}"))
                    .object_fit(ObjectFit::Contain)
                    .size(px(36.0)),
            )
            .into_any_element()
    });

    let icon_section = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .text_size(px(11.2))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(tokens.text_secondary)
                .child(i18n::t("createInstance.iconLabel").to_uppercase()),
        )
        .child(div().flex().flex_wrap().gap(px(6.0)).children(logo_buttons))
        .child(upload_button);

    body = body.child(identity_row).child(icon_section);

    let on_cancel_btn = handlers.on_cancel.clone();
    let on_save = handlers.on_save.clone();
    let on_duplicate = handlers.on_duplicate.clone();
    let on_export = handlers.on_export.clone();

    let cancel = div()
        .id("edit-instance-cancel")
        .flex()
        .items_center()
        .justify_center()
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
                on_cancel_btn(window, cx);
            })
        })
        .child("Cancelar");

    let export = div()
        .id("edit-instance-export")
        .flex()
        .items_center()
        .justify_center()
        .px(px(12.0))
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
                on_export(window, cx);
            })
        })
        .child("Exportar ZIP");

    let duplicate = div()
        .id("edit-instance-duplicate")
        .flex()
        .items_center()
        .justify_center()
        .px(px(12.0))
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
                on_duplicate(window, cx);
            })
        })
        .child("Duplicar");

    let save = div()
        .id("edit-instance-save")
        .flex()
        .items_center()
        .justify_center()
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .bg(tokens.accent)
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.accent_text)
        .cursor_pointer()
        .hover(|style| style.bg(tokens.accent_hover))
        .when(busy, |this| this.opacity(0.5).cursor_not_allowed())
        .when(!busy, |this| {
            this.on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                on_save(window, cx);
            })
        })
        .child(if busy {
            "Guardando...".to_string()
        } else {
            i18n::t("optionsProfiles.save")
        });

    let footer = div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .child(cancel)
                .child(export)
                .child(duplicate),
        )
        .child(save);

    Modal::new("edit-instance")
        .title("Editar Instancia")
        .width(PixelsOrPercent::Pixels(px(520.0)))
        .close_disabled(busy)
        .on_close(move |window, cx| close_cancel(window, cx))
        .render(tokens, window, body, Some(footer.into_any_element()), None)
}
