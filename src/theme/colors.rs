use gpui::{Hsla, Pixels};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ColorRgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl ColorRgb {
    pub fn with_alpha(self, alpha: f32) -> Hsla {
        gpui::Rgba {
            r: self.r as f32 / 255.0,
            g: self.g as f32 / 255.0,
            b: self.b as f32 / 255.0,
            a: alpha,
        }
        .into()
    }

    pub fn opaque(self) -> Hsla {
        self.with_alpha(1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub offset_x: Pixels,
    pub offset_y: Pixels,
    pub blur: Pixels,
    pub spread: Pixels,
    pub color: Hsla,
    pub inset: bool,
}

impl Shadow {
    pub fn to_box_shadow(self) -> gpui::BoxShadow {
        gpui::BoxShadow {
            color: self.color,
            offset: gpui::point(self.offset_x, self.offset_y),
            blur_radius: self.blur,
            spread_radius: self.spread,
            inset: self.inset,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    pub angle: f32,
    pub stops: Vec<(f32, Hsla)>,
}
