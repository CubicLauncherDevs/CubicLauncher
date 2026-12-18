use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, ClickEvent, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, svg,
};

use crate::theme::Tokens;

pub struct Collapsible {
    id: SharedString,
    title: SharedString,
    icon: Option<SharedString>,
    open: bool,
    on_toggle: Option<Box<dyn Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static>>,
}

impl Collapsible {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            open: true,
            on_toggle: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn on_toggle(
        mut self,
        handler: impl Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }

    pub fn render(self, tokens: &Tokens, content: impl IntoElement) -> AnyElement {
        let next_open = !self.open;
        let open = self.open;
        let on_toggle = self.on_toggle;
        let id = self.id.clone();
        let title = self.title.clone();
        let icon = self.icon.clone();

        let header = div()
            .id(SharedString::from(format!("{id}-header")))
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .px(px(10.0))
            .py(px(8.0))
            .rounded(tokens.radius_sm)
            .cursor_pointer()
            .hover(|style| style.bg(tokens.surface_selected))
            .when(open, |this| this.border_b_1().border_color(tokens.border))
            .on_click(move |event, window, cx| {
                if let Some(handler) = on_toggle.as_ref() {
                    handler(next_open, event, window, cx);
                }
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .flex_1()
                    .min_w(px(0.0))
                    .when_some(icon.clone(), |this, icon| {
                        this.child(
                            svg()
                                .path(icon.to_string())
                                .size(px(18.0))
                                .text_color(tokens.text_secondary),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_primary)
                            .child(title),
                    ),
            )
            .child(
                svg()
                    .path(if open {
                        "icons/ui/chevron-down.svg"
                    } else {
                        "icons/ui/chevron-right.svg"
                    })
                    .size(px(16.0))
                    .text_color(tokens.accent),
            );

        let root = div()
            .flex()
            .flex_col()
            .bg(tokens.bg_card)
            .when_some(tokens.card_gradient.clone(), |this, gradient| {
                if gradient.stops.len() >= 2 {
                    this.bg(gpui::linear_gradient(
                        gradient.angle,
                        gpui::linear_color_stop(gradient.stops[0].1, gradient.stops[0].0),
                        gpui::linear_color_stop(
                            gradient.stops[last(gradient.stops.len())].1,
                            gradient.stops[last(gradient.stops.len())].0,
                        ),
                    ))
                } else {
                    this
                }
            })
            .child(header);

        if open {
            root.child(div().px(px(10.0)).pt(px(4.0)).pb(px(10.0)).child(content))
                .into_any_element()
        } else {
            root.into_any_element()
        }
    }
}

fn last(len: usize) -> usize {
    len.saturating_sub(1)
}
