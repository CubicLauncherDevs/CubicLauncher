use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, ObjectFit, ParentElement, Styled,
    StyledImage, TimedTransformation, Transformation, Window, div, img, px, svg,
};

use crate::components::Modal;
use crate::components::input::TextInput;
use crate::components::modal::PixelsOrPercent;
use crate::components::select::Select;
use crate::theme::Tokens;

pub struct CreateInstanceState<'a> {
    pub name: &'a Entity<TextInput>,
    pub loader: &'a str,
    pub mc_select: &'a Entity<Select>,
    pub loader_select: &'a Entity<Select>,
    pub busy: bool,
    pub error: Option<&'a str>,
}

pub struct CreateInstanceHandlers {
    pub on_close: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_select_loader: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_create: Rc<dyn Fn(&mut Window, &mut App)>,
}

const LOADERS: [(&str, &str, &str); 6] = [
    ("vanilla", "Vanilla", "images/instances/vanilla.png"),
    ("fabric", "Fabric", "images/instances/fabric.png"),
    ("forge", "Forge", "images/instances/forge.png"),
    ("neoforge", "NeoForge", "images/instances/neoforged.png"),
    ("quilt", "Quilt", "images/instances/quilt.png"),
    ("optifine", "OptiFine", "images/instances/optifine.png"),
];

fn loader_icon(loader: &str) -> &'static str {
    LOADERS
        .iter()
        .find(|(id, _, _)| *id == loader)
        .map(|(_, _, icon)| *icon)
        .unwrap_or("images/instances/vanilla.png")
}

fn spinner(color: gpui::Hsla) -> AnyElement {
    svg()
        .path("icons/ui/loader.svg")
        .size(px(14.0))
        .text_color(color)
        .with_timed_transformation(TimedTransformation::rotation(
            Duration::from_millis(700),
            Transformation::default(),
        ))
        .into_any_element()
}

fn field_label(tokens: &Tokens, text: impl Into<String>) -> AnyElement {
    div()
        .mb(px(5.0))
        .text_size(px(11.2))
        .font(tokens.font(gpui::FontWeight(600.0)))
        .text_color(tokens.text_secondary)
        .child(text.into())
        .into_any_element()
}

pub fn render(
    tokens: &Tokens,
    state: &CreateInstanceState,
    handlers: &CreateInstanceHandlers,
    viewport: gpui::Size<gpui::Pixels>,
) -> AnyElement {
    let close = handlers.on_close.clone();
    let close_disabled = state.busy;
    let modal = Modal::new("create-instance")
        .title("Crear Instancia")
        .width(PixelsOrPercent::Pixels(px(700.0)))
        .close_disabled(close_disabled)
        .on_close(move |window, cx| close(window, cx));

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

    let icon_trigger = div()
        .id("create-icon")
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
        .cursor_pointer()
        .hover(|style| {
            style
                .border_color(tokens.accent)
                .bg(tokens.bg_item_active)
        })
        .child(
            img(loader_icon(state.loader))
                .object_fit(ObjectFit::Contain)
                .size(px(64.0)),
        );

    let identity_row = div()
        .flex()
        .items_center()
        .gap(px(16.0))
        .child(icon_trigger)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(field_label(tokens, "NOMBRE DE LA INSTANCIA"))
                .child(state.name.clone()),
        );

    let loader_buttons = LOADERS.into_iter().enumerate().map(|(index, (id, label, icon))| {
        let selected = state.loader == id;
        let handler = handlers.on_select_loader.clone();
        let id_owned = id.to_string();
        let is_first = index == 0;
        let is_last = index + 1 == LOADERS.len();
        div()
            .id(("create-loader", index))
            .flex()
            .flex_1()
            .min_w(px(0.0))
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .px(px(8.0))
            .py(px(12.0))
            .when(!is_first, |this| this.ml(px(-1.0)))
            .when(is_first, |this| this.rounded_l(tokens.radius_sm))
            .when(is_last, |this| this.rounded_r(tokens.radius_sm))
            .border_1()
            .border_color(if selected {
                tokens.accent
            } else {
                tokens.border
            })
            .bg(if selected {
                tokens.accent_rgb.with_alpha(0.1)
            } else {
                tokens.accent_rgb.with_alpha(0.03)
            })
            .text_size(px(12.8))
            .font(tokens.font(gpui::FontWeight(600.0)))
            .text_color(if selected {
                tokens.text_primary
            } else {
                tokens.text_secondary
            })
            .cursor_pointer()
            .hover(move |style| {
                if selected {
                    style
                } else {
                    style
                        .bg(tokens.accent_rgb.with_alpha(0.06))
                        .text_color(tokens.text_primary)
                }
            })
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(id_owned.clone(), window, cx);
            })
            .child(
                img(icon)
                    .object_fit(ObjectFit::Contain)
                    .size(px(20.0))
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(label),
            )
            .into_any_element()
    });

    let linked_selects = div()
        .flex()
        .gap(px(12.0))
        .w_full()
        .child(div().flex_1().min_w(px(0.0)).child(state.mc_select.clone()))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .child(state.loader_select.clone()),
        );

    let version_selector = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .min_w(px(0.0))
        .child(div().flex().w_full().children(loader_buttons))
        .child(linked_selects);

    body = body.child(identity_row).child(version_selector);

    let on_close = handlers.on_close.clone();
    let on_create = handlers.on_create.clone();
    let busy = state.busy;
    let cancel = div()
        .id("create-cancel")
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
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
                on_close(window, cx);
            })
        })
        .child("Cancelar");

    let create = div()
        .id("create-submit")
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .bg(tokens.accent)
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.accent_text)
        .when(busy, |this| this.opacity(0.5).cursor_not_allowed())
        .when(!busy, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(tokens.accent_hover))
                .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    on_create(window, cx);
                })
        })
        .when(busy, |this| {
            this.child(spinner(tokens.accent_text))
                .child("Creando...")
        })
        .when(!busy, |this| this.child("Crear Instancia"));

    let footer = div()
        .flex()
        .items_center()
        .justify_end()
        .w_full()
        .gap(px(10.0))
        .child(cancel)
        .child(create);
    let _ = viewport;

    modal.render(tokens, body, Some(footer.into_any_element()), None)
}
