use gpui::{
    AnyElement, Font, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, px, rgb,
};

use super::{BG_MAIN, BORDER, FONT_FAMILY, TEXT_SECONDARY, View};

pub fn font(weight: FontWeight) -> Font {
    Font {
        family: SharedString::from(FONT_FAMILY),
        weight,
        ..Default::default()
    }
}

pub fn render(view: View) -> AnyElement {
    let title = match view {
        View::Home => "",
        View::CreateInstance => "Crear instancia",
        View::Versions => "Descargar versiones",
        View::Settings => "Configuración",
    };

    div()
        .flex()
        .items_center()
        .justify_between()
        .h(px(52.0))
        .px(px(20.0))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(BORDER))
        .bg(rgb(BG_MAIN))
        .child(
            div()
                .text_size(px(11.0))
                .font(font(FontWeight::BOLD))
                .text_color(rgb(TEXT_SECONDARY))
                .child("CUBICLAUNCHER"),
        )
        .child(
            div()
                .text_size(px(12.0))
                .font(font(FontWeight::MEDIUM))
                .text_color(rgb(TEXT_SECONDARY))
                .child(title),
        )
        .into_any_element()
}
