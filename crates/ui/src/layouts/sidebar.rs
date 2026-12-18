use gpui::{
    AnyElement, App, ClickEvent, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px, rgb, svg,
};

use super::{
    BG_CARD, BG_ITEM_ACTIVE, BG_SIDEBAR, BORDER, BORDER_HOVER, FONT_FAMILY, SUCCESS, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, View, header,
};

pub fn render(
    active: View,
    on_create: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_versions: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_settings: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .h_full()
        .w(px(260.0))
        .flex_shrink_0()
        .px(px(12.0))
        .pt(px(14.0))
        .bg(rgb(BG_SIDEBAR))
        .text_color(rgb(TEXT_PRIMARY))
        .font(gpui::Font {
            family: gpui::SharedString::from(FONT_FAMILY),
            ..Default::default()
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pb(px(10.0))
                .mb(px(6.0))
                .border_b_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .text_size(px(10.4))
                        .font(header::font(FontWeight::BOLD))
                        .text_color(rgb(TEXT_SECONDARY))
                        .child("CUBICLAUNCHER"),
                )
                .child(div().size(px(7.0)).rounded_full().bg(rgb(SUCCESS))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .py(px(4.0))
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(10.4))
                        .font(header::font(FontWeight::BOLD))
                        .text_color(rgb(TEXT_SECONDARY))
                        .child("TUS INSTANCIAS"),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .p(px(10.0))
                        .mt(px(4.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_dashed()
                        .border_color(rgb(BORDER))
                        .text_size(px(12.0))
                        .text_color(rgb(TEXT_MUTED))
                        .child("No tienes instancias"),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .w_full()
                .border_t_1()
                .border_color(rgb(BORDER))
                .py(px(10.0))
                .child(tool_button(
                    "icons/nav/create.svg",
                    "Crear instancia",
                    active == View::CreateInstance,
                    on_create,
                ))
                .child(tool_button(
                    "icons/ui/download.svg",
                    "Descargar versiones",
                    active == View::Versions,
                    on_versions,
                ))
                .child(tool_button(
                    "icons/nav/settings.svg",
                    "Configuración",
                    active == View::Settings,
                    on_settings,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .py(px(10.0))
                .border_t_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.0))
                        .rounded(px(8.0))
                        .bg(rgb(BG_CARD))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .child(
                            svg()
                                .path("icons/ui/user.svg")
                                .size(px(18.0))
                                .text_color(rgb(TEXT_SECONDARY)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font(header::font(FontWeight::SEMIBOLD))
                                .text_color(rgb(TEXT_PRIMARY))
                                .child("Steve"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(TEXT_MUTED))
                                .child("Offline"),
                        ),
                ),
        )
        .into_any_element()
}

fn tool_button(
    icon: &'static str,
    label: &'static str,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let (background, text, border) = if selected {
        (Some(BG_ITEM_ACTIVE), TEXT_PRIMARY, BORDER_HOVER)
    } else {
        (None, TEXT_SECONDARY, BORDER)
    };

    let button = div()
        .id(label)
        .flex()
        .items_center()
        .gap(px(6.0))
        .w_full()
        .px(px(8.0))
        .py(px(5.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(rgb(border))
        .text_size(px(11.0))
        .font(header::font(FontWeight::MEDIUM))
        .text_color(rgb(text))
        .hover(|style| {
            style
                .bg(rgb(BG_ITEM_ACTIVE))
                .border_color(rgb(BORDER_HOVER))
                .text_color(rgb(TEXT_PRIMARY))
        })
        .on_click(on_click)
        .child(
            svg()
                .path(icon.to_string())
                .size(px(14.0))
                .text_color(rgb(text)),
        )
        .child(label);

    match background {
        Some(background) => button.bg(rgb(background)).into_any_element(),
        None => button.into_any_element(),
    }
}
