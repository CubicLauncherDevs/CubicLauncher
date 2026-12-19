use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, App, Bounds, ElementId, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, SharedString, Styled, Window, anchored, deferred,
    div, point, px,
};

use crate::theme::Tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooltipPlacement {
    Right,
    Left,
    Top,
    Bottom,
}

pub struct Tooltip {
    id: SharedString,
    content: AnyElement,
    open: bool,
    x: Pixels,
    y: Pixels,
    placement: TooltipPlacement,
}

impl Tooltip {
    pub fn new(id: impl Into<SharedString>, content: impl Into<SharedString>) -> Self {
        Self::element(id, content.into())
    }

    pub fn element(id: impl Into<SharedString>, content: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            content: content.into_any_element(),
            open: false,
            x: px(0.0),
            y: px(0.0),
            placement: TooltipPlacement::Right,
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn at(mut self, x: Pixels, y: Pixels) -> Self {
        self.x = x;
        self.y = y;
        self
    }

    pub fn placement(mut self, placement: TooltipPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn render(self, tokens: &Tokens, _window: &Window, _cx: &App) -> AnyElement {
        if !self.open {
            return div().into_any_element();
        }
        const GAP: Pixels = px(8.0);
        const WIDTH: Pixels = px(190.0);
        const HEIGHT: Pixels = px(40.0);
        let (nx, ny) = match self.placement {
            TooltipPlacement::Right => (self.x + GAP, self.y),
            TooltipPlacement::Left => (self.x - WIDTH - GAP, self.y),
            TooltipPlacement::Bottom => (self.x, self.y + GAP),
            TooltipPlacement::Top => (self.x, self.y - HEIGHT - GAP),
        };
        let anchor_point: Point<Pixels> = point(nx.max(px(8.0)), ny.max(px(8.0)));

        deferred(
            anchored()
                .anchor(Anchor::TopLeft)
                .position(anchor_point)
                .snap_to_window_with_margin(px(8.0))
                .child(
                    div()
                        .id(self.id.clone())
                        .min_w(px(140.0))
                        .max_w(px(220.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .bg(tokens.bg_surface)
                        .border_1()
                        .border_color(tokens.border)
                        .rounded(tokens.radius_sm)
                        .shadow(vec![tokens.shadow_floating.to_box_shadow()])
                        .text_size(tokens.font_size_sm)
                        .font(tokens.font(tokens.font_weight_normal))
                        .text_color(tokens.text_primary)
                        .child(self.content)
                        .with_animation(
                            ElementId::Name(SharedString::from(format!("{}-anim", self.id))),
                            Animation::new(Duration::from_millis(120)),
                            move |this, progress| {
                                this.mt(px(-4.0 * (1.0 - progress))).opacity(progress)
                            },
                        ),
                ),
        )
        .priority(9999)
        .into_any_element()
    }

    pub fn clamp_to(
        bounds: Bounds<Pixels>,
        x: Pixels,
        y: Pixels,
        width: Pixels,
        height: Pixels,
    ) -> Point<Pixels> {
        point(
            x.clamp(
                bounds.left() + px(8.0),
                (bounds.right() - width - px(8.0)).max(bounds.left()),
            ),
            y.clamp(
                bounds.top() + px(8.0),
                (bounds.bottom() - height - px(8.0)).max(bounds.top()),
            ),
        )
    }
}
