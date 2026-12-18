use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, ClickEvent, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::theme::Tokens;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentedOption {
    pub value: SharedString,
    pub label: SharedString,
}

impl SegmentedOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

pub struct SegmentedControl {
    id: SharedString,
    value: SharedString,
    options: Vec<SegmentedOption>,
    disabled: bool,
    on_change: Option<Box<dyn Fn(SharedString, &ClickEvent, &mut Window, &mut App) + 'static>>,
}

impl SegmentedControl {
    pub fn new(
        id: impl Into<SharedString>,
        value: impl Into<SharedString>,
        options: Vec<SegmentedOption>,
    ) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            options,
            disabled: false,
            on_change: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(SharedString, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    pub fn render(self, tokens: &Tokens) -> AnyElement {
        let on_change: Option<
            std::rc::Rc<dyn Fn(SharedString, &ClickEvent, &mut Window, &mut App)>,
        > = self.on_change.map(std::rc::Rc::from);
        let disabled = self.disabled;
        let value = self.value;
        let id = self.id;
        let options = self.options;

        div()
            .flex()
            .gap(px(3.0))
            .p(px(3.0))
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .bg(tokens.bg_input)
            .shadow(vec![tokens.shadow_inset.to_box_shadow()])
            .children(options.into_iter().map(|option| {
                let selected = option.value == value;
                let option_value = option.value.clone();
                let on_change = on_change.clone().map(|handler| {
                    move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                        handler(option_value.clone(), event, window, cx);
                    }
                });
                let button = div()
                    .id(SharedString::from(format!("{id}-{}", option.value)))
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .min_w(px(0.0))
                    .min_h(px(32.0))
                    .px(px(6.0))
                    .py(px(7.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(if selected {
                        tokens.border_hover
                    } else {
                        gpui::hsla(0.0, 0.0, 0.0, 0.0)
                    })
                    .text_size(tokens.font_size_sm)
                    .font(tokens.font(if selected {
                        tokens.font_weight_medium
                    } else {
                        tokens.font_weight_medium
                    }))
                    .text_color(if selected {
                        tokens.text_primary
                    } else {
                        tokens.text_secondary
                    })
                    .when(selected, |this| {
                        this.bg(tokens.surface_selected)
                            .shadow(vec![tokens.shadow_sm.to_box_shadow()])
                    })
                    .when(!selected && !disabled, |this| {
                        this.hover(|style| {
                            style
                                .bg(tokens.surface_hover)
                                .text_color(tokens.text_primary)
                        })
                    });

                let button = if disabled {
                    button.opacity(tokens.disabled_opacity).cursor_default()
                } else {
                    button
                        .cursor_pointer()
                        .when_some(on_change, |this, handler| this.on_click(handler))
                };

                button.child(option.label).into_any_element()
            }))
            .into_any_element()
    }
}
