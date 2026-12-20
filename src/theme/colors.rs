use gpui::{Hsla, Pixels, Rgba, rgb};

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

const CONTRAST_THRESHOLD: f32 = 0.179;

fn linear_channel(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn relative_luminance(color: Hsla) -> f32 {
    let rgb = color.to_rgb();
    0.2126 * linear_channel(rgb.r) + 0.7152 * linear_channel(rgb.g) + 0.0722 * linear_channel(rgb.b)
}

pub(crate) fn is_light_surface(color: Hsla) -> bool {
    relative_luminance(color) >= CONTRAST_THRESHOLD
}

pub(crate) fn contrast_ratio(first: Hsla, second: Hsla) -> f32 {
    let first = relative_luminance(first);
    let second = relative_luminance(second);
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

fn flatten_over(foreground: Hsla, background: Hsla) -> Hsla {
    let foreground = foreground.to_rgb();
    let background = background.to_rgb();
    let alpha = foreground.a.clamp(0.0, 1.0);
    Rgba {
        r: foreground.r * alpha + background.r * (1.0 - alpha),
        g: foreground.g * alpha + background.g * (1.0 - alpha),
        b: foreground.b * alpha + background.b * (1.0 - alpha),
        a: 1.0,
    }
    .into()
}

fn contrast_on(foreground: Hsla, background: Hsla) -> f32 {
    contrast_ratio(flatten_over(foreground, background), background)
}

pub(crate) fn contrast_ink(background: Hsla) -> Hsla {
    if is_light_surface(background) {
        rgb(0x0c0c0c).into()
    } else {
        rgb(0xffffff).into()
    }
}

pub(crate) fn ensure_contrast(
    foreground: Hsla,
    primary: Hsla,
    backgrounds: &[Hsla],
    min_ratio: f32,
) -> Hsla {
    let base = Hsla { a: 1.0, ..primary };
    let backgrounds: Vec<Hsla> = backgrounds
        .iter()
        .map(|background| flatten_over(*background, base))
        .collect();
    let toward_light = !is_light_surface(base);
    let background = if toward_light {
        backgrounds
            .iter()
            .copied()
            .max_by(|a, b| relative_luminance(*a).total_cmp(&relative_luminance(*b)))
    } else {
        backgrounds
            .iter()
            .copied()
            .min_by(|a, b| relative_luminance(*a).total_cmp(&relative_luminance(*b)))
    }
    .unwrap_or(base);
    if contrast_on(foreground, background) >= min_ratio {
        return foreground;
    }
    let edge = if toward_light { 1.0 } else { 0.0 };
    let edge_color = Hsla {
        l: edge,
        ..foreground
    };
    if contrast_on(edge_color, background) < min_ratio {
        return edge_color;
    }
    let mut low = 0.0_f32;
    let mut high = 1.0_f32;
    for _ in 0..16 {
        let t = (low + high) / 2.0;
        let lightness = foreground.l + (edge - foreground.l) * t;
        if contrast_on(
            Hsla {
                l: lightness,
                ..foreground
            },
            background,
        ) >= min_ratio
        {
            high = t;
        } else {
            low = t;
        }
    }
    let lightness = foreground.l + (edge - foreground.l) * high;
    Hsla {
        l: lightness,
        ..foreground
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    pub angle: f32,
    pub stops: Vec<(f32, Hsla)>,
}
