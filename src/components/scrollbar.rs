use gpui::{AnyElement, InteractiveElement, IntoElement, ParentElement, Styled, div, px};

use crate::theme::Tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollbarOrientation {
    Vertical,
    Horizontal,
}

pub struct Scrollbar {
    viewport_fraction: f32,
    offset_fraction: f32,
    orientation: ScrollbarOrientation,
}

impl Scrollbar {
    pub fn new(viewport_fraction: f32, offset_fraction: f32) -> Self {
        Self {
            viewport_fraction: viewport_fraction.clamp(0.05, 1.0),
            offset_fraction: offset_fraction.clamp(0.0, 1.0),
            orientation: ScrollbarOrientation::Vertical,
        }
    }

    pub fn orientation(mut self, orientation: ScrollbarOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn render(self, tokens: &Tokens) -> AnyElement {
        let thumb_ratio = self.viewport_fraction;
        let available = 1.0 - thumb_ratio;
        let offset = (self.offset_fraction * available).clamp(0.0, available);

        let (track, thumb) = match self.orientation {
            ScrollbarOrientation::Vertical => (
                div()
                    .id("scrollbar-track-v")
                    .relative()
                    .w(tokens.scrollbar_size)
                    .h_full()
                    .bg(tokens.scrollbar_track)
                    .rounded(tokens.radius_sm),
                div()
                    .id("scrollbar-thumb-v")
                    .absolute()
                    .left(px(0.0))
                    .right(px(0.0))
                    .w(tokens.scrollbar_size)
                    .h(relative_length(thumb_ratio))
                    .top(relative_length(offset))
                    .bg(tokens.scrollbar_thumb)
                    .hover(|style| style.bg(tokens.scrollbar_thumb_hover))
                    .rounded(tokens.radius_sm),
            ),
            ScrollbarOrientation::Horizontal => (
                div()
                    .id("scrollbar-track-h")
                    .relative()
                    .h(tokens.scrollbar_size)
                    .w_full()
                    .bg(tokens.scrollbar_track)
                    .rounded(tokens.radius_sm),
                div()
                    .id("scrollbar-thumb-h")
                    .absolute()
                    .top(px(0.0))
                    .bottom(px(0.0))
                    .h(tokens.scrollbar_size)
                    .w(relative_length(thumb_ratio))
                    .left(relative_length(offset))
                    .bg(tokens.scrollbar_thumb)
                    .hover(|style| style.bg(tokens.scrollbar_thumb_hover))
                    .rounded(tokens.radius_sm),
            ),
        };
        track.child(thumb).into_any_element()
    }
}

fn relative_length(fraction: f32) -> gpui::DefiniteLength {
    gpui::relative(fraction.clamp(0.0, 1.0))
}
