use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::app::MrpackExportState;
use crate::callbacks::*;
use crate::components::Modal;
use crate::components::input::Checkbox;
use crate::components::modal::PixelsOrPercent;
use crate::services::i18n;
use crate::theme::Tokens;

pub struct MrpackExportHandlers {
    pub on_close: Callback,
    pub on_confirm: Callback,
    pub on_toggle_file: Callback2<String, bool>,
    pub on_toggle_dir: Callback2<String, bool>,
    pub on_reset: Callback,
    pub on_set_all: Callback1<bool>,
}

fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

fn field_label(tokens: &Tokens, text: String) -> AnyElement {
    div()
        .text_size(px(10.5))
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.text_secondary)
        .mb(px(4.0))
        .child(text.to_uppercase())
        .into_any_element()
}

fn footer_button(
    tokens: &Tokens,
    id: &'static str,
    label: String,
    primary: bool,
    disabled: bool,
    handler: Callback,
) -> AnyElement {
    let base = div()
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
        .child(label);
    base.into_any_element()
}

pub(crate) fn render(
    tokens: &Tokens,
    window: &Window,
    state: &MrpackExportState,
    handlers: &MrpackExportHandlers,
) -> AnyElement {
    let on_close = handlers.on_close.clone();
    let close = handlers.on_close.clone();
    let confirm = handlers.on_confirm.clone();
    let busy = state.working || state.loading;

    let mut body = div().flex().flex_col().gap(px(10.0)).w_full();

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
    if let Some(done) = state.done.as_ref() {
        body = body.child(
            div()
                .w_full()
                .p(px(10.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(tokens.success_rgb.with_alpha(0.35))
                .bg(tokens.success_rgb.with_alpha(0.1))
                .text_size(px(12.8))
                .text_color(tokens.success)
                .child(done.clone()),
        );
    }

    if state.loading {
        body = body.child(
            div()
                .text_size(px(12.8))
                .text_color(tokens.text_secondary)
                .py(px(16.0))
                .child(i18n::t("mrpackExport.loading")),
        );
    } else if state.preview.is_none() {
        if state.error.is_none() {
            body = body.child(
                div()
                    .text_size(px(12.8))
                    .text_color(tokens.text_secondary)
                    .py(px(16.0))
                    .child(i18n::t("mrpackExport.empty")),
            );
        }
    } else {
        let preview = state.preview.as_ref().unwrap();
        let selected_count = preview
            .entries
            .iter()
            .filter(|entry| !entry.is_dir && state.selected.contains(&entry.path))
            .count();
        let selected_size: u64 = preview
            .entries
            .iter()
            .filter(|entry| !entry.is_dir && state.selected.contains(&entry.path))
            .map(|entry| entry.size)
            .sum();
        let total_files = preview.entries.iter().filter(|entry| !entry.is_dir).count();

        body = body
            .child(
                div()
                    .text_size(px(11.9))
                    .line_height(px(17.0))
                    .text_color(tokens.text_secondary)
                    .child(i18n::t("mrpackExport.hint")),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(
                        div().flex_1().min_w(px(0.0)).child(
                            div()
                                .child(field_label(tokens, i18n::t("mrpackExport.name")))
                                .child(state.name_input.clone()),
                        ),
                    )
                    .child(
                        div().flex_1().min_w(px(0.0)).child(
                            div()
                                .child(field_label(tokens, i18n::t("mrpackExport.version")))
                                .child(state.version_input.clone()),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(
                        div().flex_1().min_w(px(0.0)).child(
                            div()
                                .child(field_label(tokens, i18n::t("mrpackExport.summary")))
                                .child(state.summary_input.clone()),
                        ),
                    )
                    .child(
                        div().flex_1().min_w(px(0.0)).child(
                            div()
                                .child(field_label(tokens, i18n::t("mrpackExport.authorOptional")))
                                .child(state.author_input.clone()),
                        ),
                    ),
            );

        let on_toggle_file = handlers.on_toggle_file.clone();
        let on_toggle_dir = handlers.on_toggle_dir.clone();
        let mut list = div()
            .id("mrpack-entries-scroll")
            .flex()
            .flex_col()
            .w_full()
            .max_h(px(240.0))
            .overflow_y_scroll()
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(tokens.border)
            .bg(tokens.bg_input)
            .p(px(6.0))
            .gap(px(2.0));
        for entry in &preview.entries {
            let depth = entry.path.matches('/').count();
            let label = entry
                .path
                .rsplit('/')
                .next()
                .unwrap_or(&entry.path)
                .to_string();
            let (checked, toggle): (bool, Callback1<bool>) = if entry.is_dir {
                let prefix = format!("{}/", entry.path);
                let leaves: Vec<&String> = preview
                    .entries
                    .iter()
                    .filter(|leaf| !leaf.is_dir && leaf.path.starts_with(&prefix))
                    .map(|leaf| &leaf.path)
                    .collect();
                let all =
                    !leaves.is_empty() && leaves.iter().all(|path| state.selected.contains(*path));
                let handler = on_toggle_dir.clone();
                let path = entry.path.clone();
                (
                    all,
                    Rc::new(move |value: bool, window, cx| {
                        handler(path.clone(), value, window, cx);
                    }),
                )
            } else {
                let handler = on_toggle_file.clone();
                let path = entry.path.clone();
                (
                    state.selected.contains(&entry.path),
                    Rc::new(move |value: bool, window, cx| {
                        handler(path.clone(), value, window, cx);
                    }),
                )
            };
            let display = if entry.is_dir {
                label
            } else {
                entry.path.clone()
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .pl(px(depth as f32 * 14.0))
                    .py(px(2.0))
                    .child(
                        Checkbox::new(
                            gpui::SharedString::from(format!("mrpack-check-{}", entry.path)),
                            checked,
                        )
                        .on_toggle(move |value, window, cx| toggle(value, window, cx))
                        .render(tokens),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(12.0))
                            .text_color(if entry.is_dir {
                                tokens.text_primary
                            } else {
                                tokens.text_secondary
                            })
                            .font(tokens.font(if entry.is_dir {
                                tokens.font_weight_bold
                            } else {
                                tokens.font_weight_normal
                            }))
                            .child(display),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .text_color(tokens.text_muted)
                            .child(format_size(entry.size)),
                    ),
            );
        }

        let on_reset = handlers.on_reset.clone();
        let on_all = handlers.on_set_all.clone();
        let on_none = handlers.on_set_all.clone();
        body = body
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.9))
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_primary)
                            .child(i18n::t("mrpackExport.files")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(12.0))
                            .text_size(px(11.5))
                            .text_color(tokens.accent)
                            .child(
                                div()
                                    .id("mrpack-select-reset")
                                    .cursor_pointer()
                                    .hover(|style| style.text_color(tokens.text_primary))
                                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                                        cx.stop_propagation();
                                        on_reset(window, cx);
                                    })
                                    .child(i18n::t("mrpackExport.defaults")),
                            )
                            .child(
                                div()
                                    .id("mrpack-select-all")
                                    .cursor_pointer()
                                    .hover(|style| style.text_color(tokens.text_primary))
                                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                                        cx.stop_propagation();
                                        on_all(true, window, cx);
                                    })
                                    .child(i18n::t("mrpackExport.selectAll")),
                            )
                            .child(
                                div()
                                    .id("mrpack-select-none")
                                    .cursor_pointer()
                                    .hover(|style| style.text_color(tokens.text_primary))
                                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                                        cx.stop_propagation();
                                        on_none(false, window, cx);
                                    })
                                    .child(i18n::t("mrpackExport.selectNone")),
                            ),
                    ),
            )
            .child(list)
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(tokens.text_muted)
                    .child(i18n::t_params(
                        "mrpackExport.selection",
                        &[
                            ("count", &selected_count.to_string()),
                            ("size", &format_size(selected_size)),
                        ],
                    ))
                    .when(total_files == 0, |this| {
                        this.child(format!(" {}", i18n::t("mrpackExport.empty")))
                    }),
            );
    }

    if state.working {
        body = body.child(
            div()
                .text_size(px(11.5))
                .text_color(tokens.text_secondary)
                .child(i18n::t("mrpackExport.exporting")),
        );
    }

    let footer = div()
        .flex()
        .items_center()
        .justify_end()
        .w_full()
        .gap(px(10.0))
        .child(footer_button(
            tokens,
            "mrpack-cancel",
            i18n::t("mrpackExport.cancel"),
            false,
            state.working,
            on_close,
        ))
        .child(footer_button(
            tokens,
            "mrpack-confirm",
            if state.working {
                i18n::t("mrpackExport.exporting")
            } else {
                i18n::t("mrpackExport.export")
            },
            true,
            busy,
            confirm,
        ));

    Modal::new("mrpack-export")
        .title(i18n::t("mrpackExport.title"))
        .width(PixelsOrPercent::Pixels(px(560.0)))
        .close_disabled(state.working)
        .on_close(move |window, cx| close(window, cx))
        .render(tokens, window, body, Some(footer.into_any_element()), None)
}
