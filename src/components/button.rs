use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, ClickEvent, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, svg,
};

use crate::callbacks::*;
use crate::theme::Tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Danger,
    Action,
    Detect,
    Storage,
}

pub struct Button {
    id: SharedString,
    label: SharedString,
    icon: Option<SharedString>,
    variant: ButtonVariant,
    disabled: bool,
    full_width: bool,
    on_click: Option<BoxRefCallback<ClickEvent>>,
}

impl Button {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            variant: ButtonVariant::Secondary,
            disabled: false,
            full_width: false,
            on_click: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    pub fn render(self, tokens: &Tokens) -> AnyElement {
        let (bg, border, text, weight) = match self.variant {
            ButtonVariant::Primary => (
                Some(tokens.accent),
                None,
                tokens.accent_text,
                tokens.font_weight_bold,
            ),
            ButtonVariant::Secondary => (
                None,
                Some(tokens.border),
                tokens.text_secondary,
                tokens.font_weight_medium,
            ),
            ButtonVariant::Danger => (
                Some(tokens.error_rgb.with_alpha(0.1)),
                Some(tokens.error_rgb.with_alpha(0.25)),
                tokens.error,
                tokens.font_weight_medium,
            ),
            ButtonVariant::Action => (None, None, tokens.text_secondary, tokens.font_weight_medium),
            ButtonVariant::Detect => (
                Some(tokens.bg_input),
                Some(tokens.border),
                tokens.text_secondary,
                tokens.font_weight_medium,
            ),
            ButtonVariant::Storage => (
                None,
                Some(tokens.border),
                tokens.text_primary,
                tokens.font_weight_medium,
            ),
        };

        let (padding_x, padding_y, font_size) = match self.variant {
            ButtonVariant::Action => (tokens.space_xs, tokens.space_xs, tokens.font_size_sm),
            ButtonVariant::Detect => (px(12.0), px(6.0), tokens.font_size_xs),
            ButtonVariant::Storage => (px(12.0), px(8.0), tokens.font_size_sm),
            _ => (
                tokens.button_padding_x,
                tokens.button_padding_y,
                tokens.font_size_sm,
            ),
        };

        let hover = match self.variant {
            ButtonVariant::Primary => tokens.accent_hover,
            ButtonVariant::Secondary | ButtonVariant::Action => tokens.bg_item_active,
            ButtonVariant::Danger => tokens.error_rgb.with_alpha(0.18),
            ButtonVariant::Detect => tokens.bg_input,
            ButtonVariant::Storage => tokens.surface_hover,
        };
        let hover_text = match self.variant {
            ButtonVariant::Secondary | ButtonVariant::Action => tokens.text_primary,
            ButtonVariant::Detect => tokens.text_primary,
            ButtonVariant::Storage => tokens.text_primary,
            _ => text,
        };

        let button = div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(7.0))
            .px(padding_x)
            .py(padding_y)
            .rounded(tokens.radius_sm)
            .border_1()
            .text_size(font_size)
            .font(tokens.font(weight))
            .text_color(text)
            .cursor_pointer()
            .when(self.full_width, |this| this.w_full());

        let button = match bg {
            Some(bg) => button.bg(bg),
            None => button.bg(gpui::hsla(0.0, 0.0, 0.0, 0.0)),
        };
        let button = match border {
            Some(border) => button.border_color(border),
            None => button.border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0)),
        };
        let button = if self.disabled {
            button.opacity(tokens.disabled_opacity).cursor_default()
        } else {
            button
                .hover(move |style| style.bg(hover).text_color(hover_text))
                .when_some(self.on_click, |this, handler| this.on_click(handler))
        };

        let button = button.when_some(self.icon.clone(), |this, icon| {
            this.child(svg().path(icon.to_string()).size(px(14.0)).text_color(text))
        });

        button.child(self.label).into_any_element()
    }
}
