use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, App, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    ScrollEvent, SharedString, StatefulInteractiveElement, Styled, Window, anchored, deferred, div,
    point, px, svg,
};

use crate::callbacks::*;
use crate::theme::Tokens;

pub struct Modal {
    id: SharedString,
    title: Option<SharedString>,
    width: PixelsOrPercent,
    close_disabled: bool,
    scroll_body: bool,
    on_body_scroll: Option<BoxRefCallback<ScrollEvent>>,
    on_close: Option<BoxCallback>,
}

#[derive(Clone, Copy)]
pub enum PixelsOrPercent {
    Pixels(gpui::Pixels),
    Percent(f32),
}

impl Modal {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: None,
            width: PixelsOrPercent::Pixels(px(400.0)),
            close_disabled: false,
            scroll_body: false,
            on_body_scroll: None,
            on_close: None,
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn width(mut self, width: PixelsOrPercent) -> Self {
        self.width = width;
        self
    }

    pub fn close_disabled(mut self, disabled: bool) -> Self {
        self.close_disabled = disabled;
        self
    }

    pub fn scroll_body(mut self, scroll_body: bool) -> Self {
        self.scroll_body = scroll_body;
        self
    }

    pub fn on_body_scroll(
        mut self,
        handler: impl Fn(&ScrollEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_body_scroll = Some(Box::new(handler));
        self
    }

    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Box::new(handler));
        self
    }

    pub fn render(
        self,
        tokens: &Tokens,
        window: &Window,
        body: impl IntoElement,
        footer: Option<AnyElement>,
        header_actions: Option<AnyElement>,
    ) -> AnyElement {
        let close_disabled = self.close_disabled;
        let on_close: Option<Callback> = self.on_close.map(Rc::from);
        let on_key_close = on_close.clone();
        let on_click_close = on_close.clone();
        let on_close_button = on_close;
        let overlay_id = SharedString::from(format!("{}-overlay", self.id));
        let modal_id = SharedString::from(format!("{}-modal", self.id));

        let modal_width = match self.width {
            PixelsOrPercent::Pixels(width) => width,
            PixelsOrPercent::Percent(percent) => {
                px(f32::from(tokens.modal_default_width) * percent)
            }
        };

        // Backdrop global: deferred anclado a la esquina de la ventana con
        // tamaño explícito del viewport, para que ningún ancestro con
        // overflow lo recorte a su propio área.
        let viewport = window.viewport_size();
        let overlay = div()
            .id(overlay_id)
            .occlude()
            .w(viewport.width)
            .h(viewport.height)
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .bg(tokens.bg_overlay)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape"
                    && !close_disabled
                    && let Some(handler) = on_key_close.as_ref()
                {
                    handler(window, cx);
                }
            })
            .on_click(move |_event, window, cx| {
                if !close_disabled && let Some(handler) = on_click_close.as_ref() {
                    handler(window, cx);
                }
            });

        let header_title = self.title.map(|title| {
            div()
                .text_size(px(16.0))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary)
                .child(title)
        });

        let close_button = div()
            .id(SharedString::from(format!("{}-close", self.id)))
            .flex()
            .items_center()
            .justify_center()
            .px(tokens.space_xs)
            .py(tokens.space_xs)
            .rounded(tokens.radius_sm)
            .cursor_pointer()
            .hover(|style| style.bg(tokens.surface_hover))
            .when(!close_disabled, |this| {
                this.on_click(move |_event, window, cx| {
                    if let Some(handler) = on_close_button.as_ref() {
                        handler(window, cx);
                    }
                })
            })
            .child(
                svg()
                    .path("icons/ui/close.svg")
                    .size(px(20.0))
                    .text_color(tokens.text_muted),
            );

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .gap(tokens.space_sm)
            .when_some(header_title, |this, title| this.child(title))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(tokens.space_sm)
                    .ml_auto()
                    .when_some(header_actions, |this, actions| this.child(actions))
                    .child(close_button),
            );

        let on_body_scroll = self.on_body_scroll;
        let body = div()
            .id(SharedString::from(format!("{}-body", self.id)))
            .flex()
            .flex_col()
            .gap(tokens.space_md)
            .when(self.scroll_body, |this| {
                this.flex_1().min_h(px(0.0)).overflow_y_scroll().pr(px(8.0))
            })
            .when_some(on_body_scroll, |this, handler| {
                this.on_scroll(move |event, window, cx| handler(event, window, cx))
            })
            .child(body);

        let content = div()
            .flex()
            .flex_col()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_hidden()
            .gap(tokens.modal_gap)
            .p(tokens.modal_padding)
            .child(header)
            .child(body)
            .when_some(footer, |this, footer| {
                this.child(
                    div()
                        .flex()
                        .justify_end()
                        .flex_shrink_0()
                        .gap(tokens.modal_footer_gap)
                        .child(footer),
                )
            });

        let modal = div()
            .id(modal_id)
            .occlude()
            .w(modal_width)
            .max_w(gpui::relative(0.95))
            .max_h(gpui::relative(0.9))
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(tokens.bg_sidebar)
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius)
            .shadow(vec![tokens.shadow_lg.to_box_shadow()])
            .text_color(tokens.text_primary)
            .font(tokens.font(tokens.font_weight_normal))
            .child(content);

        deferred(
            anchored()
                .anchor(Anchor::TopLeft)
                .position(point(px(0.0), px(0.0)))
                .child(overlay.child(modal)),
        )
        .priority(400)
        .into_any_element()
    }
}
