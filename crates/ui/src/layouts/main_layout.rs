use gpui::{
    AnyElement, App, ClickEvent, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px, rgb,
};

use super::{
    BG_CARD, BG_MAIN, BORDER, BORDER_HOVER, FONT_FAMILY, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
    View, header, sidebar,
};

pub fn render(
    view: View,
    on_create: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_versions: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_settings: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_home: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .size_full()
        .bg(rgb(BG_MAIN))
        .text_color(rgb(TEXT_PRIMARY))
        .font(gpui::Font {
            family: gpui::SharedString::from(FONT_FAMILY),
            ..Default::default()
        })
        .child(sidebar::render(view, on_create, on_versions, on_settings))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .child(header::render(view))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .child(view_content(view, on_home)),
                ),
        )
        .into_any_element()
}

fn view_content(
    view: View,
    on_home: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let (title, subtitle) = match view {
        View::Home => ("CubicLauncher", "Selecciona o crea una instancia"),
        View::CreateInstance => (
            "Crear instancia",
            "Acá va el asistente de creación de instancias",
        ),
        View::Versions => (
            "Descargar versiones",
            "Acá va el selector de versiones y modloaders",
        ),
        View::Settings => ("Configuración", "Acá van las preferencias del launcher"),
    };

    let card = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.0))
        .p(px(24.0))
        .rounded_lg()
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(BG_CARD))
        .child(
            div()
                .text_size(px(16.0))
                .font(header::font(FontWeight::SEMIBOLD))
                .text_color(rgb(TEXT_PRIMARY))
                .child(title),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(TEXT_MUTED))
                .child(subtitle),
        );

    let card = if view == View::Home {
        card
    } else {
        card.child(
            div()
                .id("back-home")
                .mt(px(8.0))
                .px(px(12.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(super::BG_INPUT))
                .text_size(px(12.0))
                .font(header::font(FontWeight::MEDIUM))
                .text_color(rgb(TEXT_SECONDARY))
                .hover(|style| {
                    style
                        .bg(rgb(super::BG_ITEM_ACTIVE))
                        .border_color(rgb(BORDER_HOVER))
                        .text_color(rgb(TEXT_PRIMARY))
                })
                .on_click(on_home)
                .child("Volver"),
        )
    };

    card.into_any_element()
}
