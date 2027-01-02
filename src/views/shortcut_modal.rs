use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, Window, div,
    px, svg,
};

use crate::app::ShortcutModalState;
use crate::callbacks::*;
use crate::components::Modal;
use crate::components::input::Checkbox;
use crate::components::modal::PixelsOrPercent;
use crate::services::i18n;
use crate::theme::Tokens;

pub struct ShortcutModalHandlers {
    pub on_close: Callback,
    pub on_create: Callback,
    pub on_delete: Callback1<String>,
    pub on_toggle_desktop: Callback1<bool>,
    pub on_toggle_applications: Callback1<bool>,
}

fn footer_button(
    tokens: &Tokens,
    id: &'static str,
    label: String,
    primary: bool,
    disabled: bool,
    handler: Callback,
) -> AnyElement {
    div()
        .id(id)
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_bold))
        .when(primary, |this| {
            this.bg(tokens.accent)
                .text_color(tokens.accent_text)
                .hover(|style| style.opacity(0.9))
        })
        .when(!primary, |this| {
            this.border_1()
                .border_color(tokens.border)
                .text_color(tokens.text_secondary)
                .hover(|style| {
                    style
                        .bg(tokens.bg_item_active)
                        .text_color(tokens.text_primary)
                })
        })
        .when(disabled, |this| this.opacity(0.5).cursor_not_allowed())
        .when(!disabled, |this| {
            this.cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    handler(window, cx);
                })
        })
        .child(label)
        .into_any_element()
}

pub(crate) fn render(
    tokens: &Tokens,
    window: &Window,
    state: &ShortcutModalState,
    handlers: &ShortcutModalHandlers,
) -> AnyElement {
    let on_close = handlers.on_close.clone();
    let close = handlers.on_close.clone();
    let create = handlers.on_create.clone();
    let busy = state.working || state.loading;

    let mut body = div().flex().flex_col().gap(px(12.0)).w_full();

    body = body.child(
        div()
            .text_size(px(12.8))
            .line_height(px(18.0))
            .text_color(tokens.text_secondary)
            .child(i18n::t("shortcut.description")),
    );

    if let Some(error) = state.error.as_ref() {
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
                .child(error.clone()),
        );
    }

    let target_row =
        |id: &'static str, checked: bool, title: String, hint: String, handler: Callback1<bool>| {
            div()
                .flex()
                .items_start()
                .gap(px(10.0))
                .p(px(10.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_input)
                .child(
                    Checkbox::new(id, checked)
                        .on_toggle(move |value, window, cx| handler(value, window, cx))
                        .render(tokens),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(12.8))
                                .font(tokens.font(tokens.font_weight_bold))
                                .text_color(tokens.text_primary)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(tokens.text_muted)
                                .child(hint),
                        ),
                )
        };

    body = body
        .child(target_row(
            "shortcut-desktop",
            state.desktop,
            i18n::t("shortcut.desktop"),
            i18n::t("shortcut.desktopHint"),
            handlers.on_toggle_desktop.clone(),
        ))
        .child(target_row(
            "shortcut-applications",
            state.applications,
            i18n::t("shortcut.applications"),
            i18n::t("shortcut.applicationsHint"),
            handlers.on_toggle_applications.clone(),
        ));

    body = body.child(
        div().flex().flex_col().gap(px(8.0)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(12.8))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .child(i18n::t("shortcut.existing")),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(tokens.text_muted)
                        .child(i18n::t_params(
                            "shortcut.count",
                            &[("count", &state.existing.len().to_string())],
                        )),
                ),
        ),
    );

    if state.loading {
        body = body.child(
            div()
                .text_size(px(12.8))
                .text_color(tokens.text_secondary)
                .child(i18n::t("shortcut.loading")),
        );
    } else if state.existing.is_empty() {
        body = body.child(
            div()
                .text_size(px(12.8))
                .text_color(tokens.text_muted)
                .child(i18n::t("shortcut.none")),
        );
    } else {
        let on_delete = handlers.on_delete.clone();
        for entry in &state.existing {
            let path = entry.path.clone();
            let handler = on_delete.clone();
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .p(px(8.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(tokens.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.8))
                                    .font(tokens.font(tokens.font_weight_bold))
                                    .text_color(tokens.text_primary)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(entry.label.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_muted)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(entry.path.clone()),
                            ),
                    )
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!(
                                "shortcut-delete-{}",
                                entry.label
                            )))
                            .flex_shrink_0()
                            .p(px(6.0))
                            .rounded(tokens.radius_sm)
                            .text_color(tokens.error)
                            .cursor_pointer()
                            .hover(|style| style.bg(tokens.error_rgb.with_alpha(0.12)))
                            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                                cx.stop_propagation();
                                handler(path.clone(), window, cx);
                            })
                            .child(
                                svg()
                                    .path("icons/ui/trash.svg")
                                    .size(px(14.0))
                                    .text_color(tokens.error),
                            ),
                    ),
            );
        }
    }

    let footer = div()
        .flex()
        .items_center()
        .justify_end()
        .w_full()
        .gap(px(10.0))
        .child(footer_button(
            tokens,
            "shortcut-cancel",
            i18n::t("shortcut.cancel"),
            false,
            state.working,
            on_close,
        ))
        .child(footer_button(
            tokens,
            "shortcut-create",
            i18n::t("shortcut.create"),
            true,
            busy || (!state.desktop && !state.applications),
            create,
        ));

    Modal::new("shortcut-modal")
        .title(i18n::t("shortcut.title"))
        .width(PixelsOrPercent::Pixels(px(480.0)))
        .close_disabled(state.working)
        .on_close(move |window, cx| close(window, cx))
        .render(tokens, window, body, Some(footer.into_any_element()), None)
}
