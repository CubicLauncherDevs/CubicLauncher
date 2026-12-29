use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnimationExt, AnyElement, App, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, SpringAnimation, SpringConfig, Styled, Window, div, percentage,
    px, svg,
};

use crate::callbacks::*;
use crate::theme::Tokens;

pub struct Collapsible {
    id: SharedString,
    title: SharedString,
    icon: Option<SharedString>,
    open: bool,
    content_visible: bool,
    content_fixed: bool,
    content_height: f32,
    dynamic_height: bool,
    divider: bool,
    on_toggle: Option<BoxRefCallback2<bool, gpui::MouseDownEvent>>,
    on_measure: Option<Callback1<f32>>,
}

impl Collapsible {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            open: true,
            content_visible: false,
            content_fixed: false,
            content_height: 320.0,
            dynamic_height: false,
            divider: false,
            on_toggle: None,
            on_measure: None,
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

    pub fn content_visible(mut self, visible: bool) -> Self {
        self.content_visible = visible;
        self
    }

    pub fn content_fixed(mut self, fixed: bool) -> Self {
        self.content_fixed = fixed;
        self
    }

    pub fn content_height(mut self, height: f32) -> Self {
        self.content_height = height.max(0.0);
        self
    }

    /// Con esto abierto, el recorte sigue al alto medido al instante en vez
    /// de esperar al spring: adentro hay un textarea redimensionable y el
    /// lag esconde el handle apenas empezás el drag.
    pub fn dynamic_height(mut self, dynamic: bool) -> Self {
        self.dynamic_height = dynamic;
        self
    }

    pub fn on_measure(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_measure = Some(Rc::new(handler));
        self
    }

    pub fn divider(mut self, divider: bool) -> Self {
        self.divider = divider;
        self
    }

    pub fn on_toggle(
        mut self,
        handler: impl Fn(bool, &gpui::MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }

    pub fn render(self, tokens: &Tokens, content: impl FnOnce() -> AnyElement) -> AnyElement {
        let next_open = !self.open;
        let open = self.open;
        let show_content = open || self.content_visible;
        let divider = self.divider;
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
            .cursor_pointer()
            .hover(|style| style.bg(tokens.surface_selected))
            .when(open, |this| {
                this.rounded_tl(tokens.radius_sm)
                    .rounded_tr(tokens.radius_sm)
                    .border_b_1()
                    .border_color(tokens.border)
            })
            .when(!open, |this| {
                this.rounded_tl(tokens.radius_sm)
                    .rounded_tr(tokens.radius_sm)
                    .rounded_bl(tokens.radius_sm)
                    .rounded_br(tokens.radius_sm)
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                cx.stop_propagation();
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
                                .flex_shrink_0()
                                .text_color(tokens.text_secondary),
                        )
                    })
                    .child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(12.0))
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_primary)
                            .child(title.to_uppercase()),
                    ),
            )
            .child(
                svg()
                    .path("icons/ui/chevron-down.svg")
                    .size(px(16.0))
                    .flex_shrink_0()
                    .text_color(tokens.accent)
                    .with_spring(
                        ElementId::Name(SharedString::from(format!("{id}-chevron"))),
                        SpringAnimation::new(SpringConfig::new(1200.0, 69.0, 1.0))
                            .to(if open { 0.5 } else { 0.0 })
                            .from(if open { 0.5 } else { 0.0 }),
                        |this, turn| {
                            this.with_transformation(gpui::Transformation::rotate(percentage(turn)))
                        },
                    ),
            );

        let root = div()
            .flex()
            .flex_col()
            .w_full()
            .flex_shrink_0()
            .overflow_hidden()
            .bg(tokens.bg_card)
            .when(divider, |this| {
                this.border_b_1().border_color(tokens.border)
            })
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

        let full_height = self.content_height;
        let on_measure = self.on_measure;
        let mut body = div()
            .flex()
            .flex_col()
            .w_full()
            .flex_shrink_0()
            .min_h(px(0.0))
            .overflow_hidden();
        if show_content {
            let content_wrapper = div()
                .flex_shrink_0()
                .px(px(10.0))
                .pt(px(4.0))
                .pb(px(10.0))
                .child(content());
            let content_wrapper = if self.content_fixed && full_height > 0.0 {
                content_wrapper.h(px(full_height))
            } else {
                content_wrapper
            };
            body = body
                .child(content_wrapper)
                .when_some(on_measure, |this, on_measure| {
                    this.on_children_prepainted(move |bounds, window, cx| {
                        if let Some(bounds) = bounds.first() {
                            let height = f32::from(bounds.size.height);
                            if (height - full_height).abs() > 0.5 {
                                on_measure(height, window, cx);
                            }
                        }
                    })
                });
        }
        let denominator = full_height.max(1.0);
        let dynamic_height = self.dynamic_height;
        let body = body
            .with_spring(
                ElementId::Name(SharedString::from(format!("{id}-height"))),
                SpringAnimation::new(SpringConfig::new(1200.0, 69.0, 1.0))
                    .with_epsilon(0.5)
                    .to(if open { full_height } else { 0.0 })
                    .from(0.0),
                move |this, height| {
                    let height = height.clamp(0.0, full_height);
                    let clip = if dynamic_height && open {
                        height.max(full_height)
                    } else {
                        height
                    };
                    this.max_h(px(clip))
                        .opacity((height / denominator).clamp(0.0, 1.0))
                },
            )
            .into_any_element();

        root.child(body).into_any_element()
    }
}

fn last(len: usize) -> usize {
    len.saturating_sub(1)
}
