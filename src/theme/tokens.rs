use std::collections::HashMap;
use std::ops::Deref;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{LazyLock, Mutex};

use gpui::{Font, FontWeight, Hsla, Pixels, SharedString, px, rgb, rgba};

static INTERFACE_FONT: Mutex<Option<String>> = Mutex::new(None);

pub fn set_interface_font(family: Option<String>) {
    *INTERFACE_FONT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = family;
}

fn interface_font() -> Option<String> {
    INTERFACE_FONT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

use super::colors::{ColorRgb, Gradient, Shadow, contrast_ink, ensure_contrast, is_light_surface};

const TEXT_CONTRAST: f32 = 4.5;
const MUTED_TEXT_CONTRAST: f32 = 3.0;
use super::parse::{
    expand_vars, parse_color_text_with_rgb, parse_f32, parse_padding, parse_px, parse_rgb,
    parse_seconds, parse_shadow,
};

#[derive(Clone)]
pub struct ThemeSnapshot {
    pub bg_main: Hsla,
    pub bg_sidebar: Hsla,
    pub bg_card: Hsla,
    pub bg_surface: Hsla,
    pub bg_input: Hsla,
    pub bg_item_active: Hsla,
    pub bg_overlay: Hsla,
    pub surface_subtle: Hsla,
    pub surface_raised: Hsla,
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub surface_selected: Hsla,
    pub surface_dropdown: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub text_tertiary: Hsla,
    pub border: Hsla,
    pub border_hover: Hsla,
    pub border_focus: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_text: Hsla,
    pub success: Hsla,
    pub error: Hsla,
    pub warning: Hsla,
    pub info: Hsla,
    pub on_success: Hsla,
    pub on_error: Hsla,
    pub on_warning: Hsla,
    pub on_info: Hsla,
    pub status_starting: Hsla,
    pub status_started: Hsla,
    pub loader_vanilla: Hsla,
    pub loader_fabric: Hsla,
    pub loader_forge: Hsla,
    pub loader_quilt: Hsla,
    pub scrollbar_track: Hsla,
    pub scrollbar_thumb: Hsla,
    pub scrollbar_thumb_hover: Hsla,
    pub toast_bg: Hsla,
    pub toast_border: Hsla,
    pub market_hover_bg: Hsla,
    pub accent_rgb: ColorRgb,
    pub surface_rgb: ColorRgb,
    pub error_rgb: ColorRgb,
    pub success_rgb: ColorRgb,
    pub warning_rgb: ColorRgb,
    pub info_rgb: ColorRgb,
    pub sidebar_gradient: Option<Gradient>,
    pub card_gradient: Option<Gradient>,
    pub shadow_sm: Shadow,
    pub shadow_md: Shadow,
    pub shadow_lg: Shadow,
    pub shadow_floating: Shadow,
    pub shadow_inset: Shadow,
    pub focus_ring: Shadow,
    pub glow_accent: Shadow,
    pub space_xs: Pixels,
    pub space_sm: Pixels,
    pub space_md: Pixels,
    pub space_lg: Pixels,
    pub space_xl: Pixels,
    pub control_padding_x: Pixels,
    pub control_padding_y: Pixels,
    pub button_padding_x: Pixels,
    pub button_padding_y: Pixels,
    pub select_padding_x: Pixels,
    pub select_padding_y: Pixels,
    pub select_menu_padding: Pixels,
    pub modal_padding: Pixels,
    pub modal_gap: Pixels,
    pub modal_footer_gap: Pixels,
    pub modal_header_padding_x: Pixels,
    pub modal_header_padding_y_top: Pixels,
    pub modal_header_padding_y_bottom: Pixels,
    pub modal_footer_padding_x: Pixels,
    pub modal_footer_padding_y: Pixels,
    pub input_group_gap: Pixels,
    pub section_title_spacing: Pixels,
    pub border_width: Pixels,
    pub radius_sm: Pixels,
    pub radius: Pixels,
    pub radius_lg: Pixels,
    pub radius_pill: Pixels,
    pub sidebar_width: Pixels,
    pub sidebar_compact_width: Pixels,
    pub sidebar_row_height: Pixels,
    pub sidebar_row_gap: Pixels,
    pub sidebar_padding_x: Pixels,
    pub sidebar_padding_top: Pixels,
    pub scrollbar_size: Pixels,
    pub select_max_height: Pixels,
    pub modal_default_width: Pixels,
    pub modal_max_width_vw: f32,
    pub modal_max_height_vh: f32,
    pub disabled_opacity: f32,
    pub backdrop_blur_modal: Pixels,
    pub backdrop_blur_dropdown: Pixels,
    pub font_family: SharedString,
    pub font_family_mono: SharedString,
    pub font_size_base: Pixels,
    pub font_size_sm: Pixels,
    pub font_size_lg: Pixels,
    pub font_size_control: Pixels,
    pub font_size_label: Pixels,
    pub font_size_xs: Pixels,
    pub sidebar_title_size: Pixels,
    pub sidebar_title_letter_spacing: Pixels,
    pub section_label_letter_spacing: Pixels,
    pub font_weight_normal: FontWeight,
    pub font_weight_medium: FontWeight,
    pub font_weight_bold: FontWeight,
    pub line_height: f32,
    pub transition_fast: f32,
    pub transition_normal: f32,
    pub bg_image: Option<SharedString>,
    pub bg_image_blur: f32,
    pub bg_image_opacity: f32,
    pub bg_image_brightness: f32,
    pub bg_image_filter_disabled: bool,
    pub bg_image_size: SharedString,
    pub bg_image_position: SharedString,
    pub cubic_logo: SharedString,
    pub icons: HashMap<String, String>,
    pub fonts: Vec<String>,
}

impl Default for ThemeSnapshot {
    fn default() -> Self {
        Self::from_variables(HashMap::new())
    }
}

impl ThemeSnapshot {
    pub fn dark() -> Self {
        Self::default()
    }

    pub(crate) fn from_theme_json(json: &str) -> Self {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
            return Self::default();
        };
        let mut variables = HashMap::new();
        if let Some(object) = value
            .get("variables")
            .and_then(serde_json::Value::as_object)
        {
            for (key, value) in object {
                if let Some(text) = value.as_str() {
                    variables.insert(key.clone(), text.to_string());
                }
            }
        }
        let has_blur_var = variables.contains_key("--bg-image-blur");
        let has_opacity_var = variables.contains_key("--bg-image-opacity");
        let has_brightness_var = variables.contains_key("--bg-image-brightness");
        let has_size_var = variables.contains_key("--bg-image-size");
        let has_position_var = variables.contains_key("--bg-image-position");
        let mut tokens = Self::from_variables(variables);
        tokens.bg_image = value
            .get("bg_image")
            .and_then(serde_json::Value::as_str)
            .filter(|image| !image.trim().is_empty())
            .map(SharedString::from);
        if !has_blur_var
            && let Some(blur) = value
                .get("bg_image_blur")
                .and_then(serde_json::Value::as_f64)
        {
            tokens.bg_image_blur = blur.max(0.0) as f32;
        }
        if !has_opacity_var
            && let Some(opacity) = value
                .get("bg_image_opacity")
                .and_then(serde_json::Value::as_f64)
        {
            tokens.bg_image_opacity = opacity.clamp(0.0, 1.0) as f32;
        }
        if !has_brightness_var
            && let Some(brightness) = value
                .get("bg_image_brightness")
                .and_then(serde_json::Value::as_f64)
        {
            tokens.bg_image_brightness = brightness.max(0.0) as f32;
        }
        if !has_size_var
            && let Some(size) = value
                .get("bg_image_size")
                .and_then(serde_json::Value::as_str)
        {
            tokens.bg_image_size = SharedString::from(size);
        }
        if !has_position_var
            && let Some(position) = value
                .get("bg_image_position")
                .and_then(serde_json::Value::as_str)
        {
            tokens.bg_image_position = SharedString::from(position);
        }
        if let Some(icons) = value.get("icons").and_then(serde_json::Value::as_object) {
            for (key, path) in icons {
                if let Some(path) = path.as_str().filter(|path| !path.is_empty()) {
                    tokens.icons.insert(key.clone(), path.to_string());
                }
            }
        }
        if let Some(logo) = tokens.icons.get("brand:cubic").cloned() {
            tokens.cubic_logo = SharedString::from(logo);
        }
        if let Some(fonts) = value.get("fonts").and_then(serde_json::Value::as_array) {
            for font in fonts {
                if let Some(src) = font
                    .get("src")
                    .and_then(serde_json::Value::as_str)
                    .filter(|src| !src.is_empty())
                {
                    tokens.fonts.push(src.to_string());
                }
            }
        }
        tokens
    }

    pub fn from_variables(mut vars: HashMap<String, String>) -> Self {
        let snapshot = vars.clone();
        for value in vars.values_mut() {
            *value = expand_vars(value, &snapshot, 0);
        }
        let raw = |key: &str| -> Option<String> { vars.get(key).cloned() };
        let color = |key: &str, default: Hsla| -> Hsla {
            raw(key)
                .and_then(|value| parse_color_text_with_rgb(&value).map(|(color, _)| color))
                .unwrap_or(default)
        };
        let rgb_of = |key: &str, default: ColorRgb| -> ColorRgb {
            raw(key)
                .and_then(|value| parse_rgb(&value))
                .or_else(|| {
                    let plain = key.replace("-rgb", "");
                    raw(&plain)
                        .and_then(|value| parse_color_text_with_rgb(&value).map(|(_, rgb)| rgb))
                })
                .unwrap_or(default)
        };
        let length = |key: &str, default: Pixels| -> Pixels {
            raw(key)
                .and_then(|value| parse_px(&value))
                .unwrap_or(default)
        };
        let padding = |key: &str, default: (Pixels, Pixels)| -> (Pixels, Pixels) {
            raw(key)
                .and_then(|value| parse_padding(&value))
                .unwrap_or(default)
        };
        let number = |key: &str, default: f32| -> f32 {
            raw(key)
                .and_then(|value| parse_f32(&value))
                .unwrap_or(default)
        };
        let seconds = |key: &str, default: f32| -> f32 {
            raw(key)
                .and_then(|value| parse_seconds(&value))
                .unwrap_or(default)
        };
        let shadow = |key: &str, default: Shadow| -> Shadow {
            raw(key)
                .and_then(|value| parse_shadow(&value))
                .unwrap_or(default)
        };
        let family = raw("--font-family")
            .and_then(|value| value.split(',').next().map(str::trim).map(str::to_string))
            .map(|name| normalize_font_family(name.trim_matches(['"', '\'']).to_string()))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Cantarell".to_string());

        let bg_main = color("--bg-main", rgb(0x0c0c0c).into());
        let light_surface = is_light_surface(bg_main);
        let pick = |light: Hsla, dark: Hsla| if light_surface { light } else { dark };
        let bg_sidebar = color(
            "--bg-sidebar",
            pick(rgb(0xffffff).into(), rgb(0x0f1010).into()),
        );
        let bg_card = color(
            "--bg-card",
            pick(rgb(0xffffff).into(), rgb(0x16161a).into()),
        );
        let bg_item_active = color(
            "--bg-item-active",
            pick(rgb(0xe2e8f0).into(), rgb(0x1c1d1d).into()),
        );
        let bg_input = color(
            "--bg-input",
            pick(rgb(0xf1f4f8).into(), rgb(0x1c1c1c).into()),
        );
        let bg_surface = color(
            "--bg-surface",
            pick(rgb(0xffffff).into(), rgb(0x1e1e1e).into()),
        );
        let surface_hover = color(
            "--surface-hover",
            pick(rgb(0xeaf0f8).into(), rgb(0x242424).into()),
        );
        let surface_active = color(
            "--surface-active",
            pick(rgb(0xe2e8f0).into(), rgb(0x2c2c2c).into()),
        );
        let surface_selected = color(
            "--surface-selected",
            pick(rgb(0xe2e8f0).into(), rgb(0x1c1d1d).into()),
        );
        let surface_dropdown = color(
            "--surface-dropdown",
            pick(rgb(0xffffff).into(), rgb(0x1e1e1e).into()),
        );
        let text_backgrounds = [
            bg_main,
            bg_sidebar,
            bg_card,
            bg_surface,
            bg_input,
            bg_item_active,
            surface_hover,
            surface_active,
            surface_selected,
            surface_dropdown,
        ];
        let text_primary = ensure_contrast(
            color(
                "--text-primary",
                pick(rgb(0x1a1a1a).into(), rgb(0xf0f0f2).into()),
            ),
            bg_main,
            &text_backgrounds,
            TEXT_CONTRAST,
        );
        let text_secondary = ensure_contrast(
            color(
                "--text-secondary",
                pick(rgb(0x454d5c).into(), rgb(0xb8b8c0).into()),
            ),
            bg_main,
            &text_backgrounds,
            TEXT_CONTRAST,
        );
        let text_muted = ensure_contrast(
            color(
                "--text-muted",
                pick(rgb(0x5c6370).into(), rgb(0xa0a0aa).into()),
            ),
            bg_main,
            &text_backgrounds,
            MUTED_TEXT_CONTRAST,
        );
        let text_tertiary = ensure_contrast(
            color(
                "--text-tertiary",
                pick(rgb(0x5c6370).into(), rgb(0xa0a0aa).into()),
            ),
            bg_main,
            &text_backgrounds,
            MUTED_TEXT_CONTRAST,
        );
        let accent = color("--accent", rgb(0xffffff).into());
        let accent_text = ensure_contrast(
            color("--accent-text", contrast_ink(accent)),
            accent,
            &[accent],
            TEXT_CONTRAST,
        );
        let success = color("--color-success", rgb(0x3fb950).into());
        let error = color("--color-error", rgb(0xff817a).into());
        let warning = color("--color-warning", rgb(0xd29922).into());
        let info = color("--color-info", rgb(0x8ab4e8).into());
        let on_success = ensure_contrast(
            color("--color-on-success", contrast_ink(success)),
            success,
            &[success],
            TEXT_CONTRAST,
        );
        let on_error = ensure_contrast(
            color("--color-on-error", contrast_ink(error)),
            error,
            &[error],
            TEXT_CONTRAST,
        );
        let on_warning = ensure_contrast(
            color("--color-on-warning", contrast_ink(warning)),
            warning,
            &[warning],
            TEXT_CONTRAST,
        );
        let on_info = ensure_contrast(
            color("--color-on-info", contrast_ink(info)),
            info,
            &[info],
            TEXT_CONTRAST,
        );

        let control_padding = padding("--control-padding", (px(10.0), px(12.0)));
        let button_padding = padding("--button-padding", (px(8.0), px(16.0)));
        let select_padding = padding("--select-padding", control_padding);
        let modal_header_padding = padding("--modal-header-padding", (px(20.0), px(20.0)));
        let modal_footer_padding = padding("--modal-footer-padding", (px(15.0), px(20.0)));

        let shadow_sm = shadow(
            "--shadow-sm",
            Shadow {
                offset_x: px(0.0),
                offset_y: px(1.0),
                blur: px(3.0),
                spread: px(0.0),
                color: rgba(0x000000b3).into(),
                inset: false,
            },
        );
        let shadow_md = shadow(
            "--shadow-md",
            Shadow {
                offset_x: px(0.0),
                offset_y: px(4.0),
                blur: px(12.0),
                spread: px(0.0),
                color: rgba(0x000000cc).into(),
                inset: false,
            },
        );
        let shadow_lg = shadow(
            "--shadow-lg",
            Shadow {
                offset_x: px(0.0),
                offset_y: px(8.0),
                blur: px(28.0),
                spread: px(0.0),
                color: rgba(0x000000e6).into(),
                inset: false,
            },
        );

        Self {
            bg_main,
            bg_sidebar,
            bg_card,
            bg_surface,
            bg_input,
            bg_item_active,
            bg_overlay: color("--bg-overlay", rgba(0x000000b3).into()),
            surface_subtle: color("--surface-subtle", rgba(0xffffff08).into()),
            surface_raised: color("--surface-raised", rgba(0xffffff0d).into()),
            surface_hover,
            surface_active,
            surface_selected,
            surface_dropdown,
            text_primary,
            text_secondary,
            text_muted,
            text_tertiary,
            border: raw("--border")
                .and_then(|value| parse_color_text_with_rgb(&value).map(|(color, _)| color))
                .or_else(|| {
                    raw("--border-color")
                        .and_then(|value| parse_color_text_with_rgb(&value).map(|(color, _)| color))
                })
                .unwrap_or_else(|| rgb(0x414148).into()),
            border_hover: color("--border-hover", rgb(0x686872).into()),
            border_focus: color("--border-focus", rgb(0xffffff).into()),
            accent,
            accent_hover: color("--accent-hover", rgb(0xe0e0e0).into()),
            accent_text,
            success,
            error,
            warning,
            info,
            on_success,
            on_error,
            on_warning,
            on_info,
            status_starting: color("--color-status-starting", rgb(0x8ab4e8).into()),
            status_started: color("--color-status-started", rgb(0x8fbc8f).into()),
            loader_vanilla: color("--clr-loader-vanilla", rgb(0x78909c).into()),
            loader_fabric: color("--clr-loader-fabric", rgb(0x66bb6a).into()),
            loader_forge: color("--clr-loader-forge", rgb(0xffa726).into()),
            loader_quilt: color("--clr-loader-quilt", rgb(0xc77dd6).into()),
            scrollbar_track: color("--scrollbar-track", rgb(0x0c0c0c).into()),
            scrollbar_thumb: color("--scrollbar-thumb", rgb(0x686872).into()),
            scrollbar_thumb_hover: color("--scrollbar-thumb-hover", rgb(0xa0a0aa).into()),
            toast_bg: color("--toast-bg", rgb(0x1c1c1c).into()),
            toast_border: color("--toast-border", rgb(0x414148).into()),
            market_hover_bg: color("--market-hover-bg", rgb(0x202024).into()),
            accent_rgb: rgb_of(
                "--accent-rgb",
                ColorRgb {
                    r: 255,
                    g: 255,
                    b: 255,
                },
            ),
            surface_rgb: rgb_of(
                "--surface-rgb",
                ColorRgb {
                    r: 255,
                    g: 255,
                    b: 255,
                },
            ),
            error_rgb: rgb_of(
                "--color-error-rgb",
                ColorRgb {
                    r: 255,
                    g: 129,
                    b: 122,
                },
            ),
            success_rgb: rgb_of(
                "--color-success-rgb",
                ColorRgb {
                    r: 63,
                    g: 185,
                    b: 80,
                },
            ),
            warning_rgb: rgb_of(
                "--color-warning-rgb",
                ColorRgb {
                    r: 210,
                    g: 153,
                    b: 34,
                },
            ),
            info_rgb: rgb_of(
                "--color-info-rgb",
                ColorRgb {
                    r: 138,
                    g: 180,
                    b: 232,
                },
            ),
            sidebar_gradient: raw("--bg-sidebar-gradient")
                .and_then(|value| super::parse::parse_linear_gradient(&value)),
            card_gradient: raw("--bg-card-gradient")
                .and_then(|value| super::parse::parse_linear_gradient(&value)),
            shadow_sm,
            shadow_md,
            shadow_lg,
            shadow_floating: raw("--shadow-floating")
                .and_then(|value| parse_shadow(&value))
                .unwrap_or(shadow_lg),
            shadow_inset: shadow(
                "--shadow-inset",
                Shadow {
                    offset_x: px(0.0),
                    offset_y: px(1.0),
                    blur: px(2.0),
                    spread: px(0.0),
                    color: rgba(0x00000033).into(),
                    inset: true,
                },
            ),
            focus_ring: shadow(
                "--control-focus-shadow",
                Shadow {
                    offset_x: px(0.0),
                    offset_y: px(0.0),
                    blur: px(0.0),
                    spread: px(3.0),
                    color: rgba(0xffffff29).into(),
                    inset: false,
                },
            ),
            glow_accent: shadow(
                "--glow-accent",
                Shadow {
                    offset_x: px(0.0),
                    offset_y: px(0.0),
                    blur: px(12.0),
                    spread: px(0.0),
                    color: rgba(0xffffff26).into(),
                    inset: false,
                },
            ),
            space_xs: length("--space-xs", px(4.0)),
            space_sm: length("--space-sm", px(8.0)),
            space_md: length("--space-md", px(12.0)),
            space_lg: length("--space-lg", px(16.0)),
            space_xl: length("--space-xl", px(24.0)),
            control_padding_x: control_padding.1,
            control_padding_y: control_padding.0,
            button_padding_x: button_padding.1,
            button_padding_y: button_padding.0,
            select_padding_x: select_padding.1,
            select_padding_y: select_padding.0,
            select_menu_padding: length("--select-menu-padding", px(6.0)),
            modal_padding: length("--modal-padding", px(24.0)),
            modal_gap: length("--modal-gap", px(20.0)),
            modal_footer_gap: length("--modal-footer-gap", px(10.0)),
            modal_header_padding_x: modal_header_padding.1,
            modal_header_padding_y_top: modal_header_padding.0,
            modal_header_padding_y_bottom: modal_header_padding.0,
            modal_footer_padding_x: modal_footer_padding.1,
            modal_footer_padding_y: modal_footer_padding.0,
            input_group_gap: length("--input-group-gap", px(6.0)),
            section_title_spacing: length("--section-title-spacing", px(18.0)),
            border_width: length("--border-width", px(1.0)),
            radius_sm: length("--border-radius-sm", px(4.0)),
            radius: length("--border-radius", px(8.0)),
            radius_lg: length("--border-radius-lg", px(12.0)),
            radius_pill: length("--border-radius-pill", px(999.0)),
            sidebar_width: length("--sidebar-width", px(260.0)),
            sidebar_compact_width: length("--sidebar-compact-width", px(70.0)),
            sidebar_row_height: length("--sidebar-row-height", px(52.0)),
            sidebar_row_gap: length("--sidebar-row-gap", px(8.0)),
            sidebar_padding_x: length("--sidebar-padding-x", px(12.0)),
            sidebar_padding_top: length("--sidebar-padding-top", px(14.0)),
            scrollbar_size: length("--scrollbar-size", px(8.0)),
            select_max_height: length("--select-max-height", px(240.0)),
            modal_default_width: px(400.0),
            modal_max_width_vw: 0.9,
            modal_max_height_vh: 0.9,
            disabled_opacity: number("--disabled-opacity", 0.5),
            backdrop_blur_modal: length("--backdrop-blur-modal", px(4.0)),
            backdrop_blur_dropdown: length("--backdrop-blur-dropdown", px(4.0)),
            font_family: SharedString::from(family),
            font_family_mono: SharedString::from(
                raw("--font-family-mono")
                    .and_then(|value| value.split(',').next().map(str::trim).map(str::to_string))
                    .map(|name| normalize_font_family(name.trim_matches(['"', '\'']).to_string()))
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| normalize_font_family("monospace".to_string())),
            ),
            font_size_base: length("--font-size-base", px(14.0)),
            font_size_sm: length("--font-size-sm", px(12.0)),
            font_size_lg: length("--font-size-lg", px(16.0)),
            font_size_control: length("--font-size-control", px(13.6)),
            font_size_label: length("--font-size-label", px(11.0)),
            font_size_xs: length("--font-size-xs", px(10.4)),
            sidebar_title_size: length("--sidebar-title-size", px(14.4)),
            sidebar_title_letter_spacing: length("--sidebar-title-letter-spacing", px(2.0)),
            section_label_letter_spacing: length("--section-label-letter-spacing", px(1.5)),
            font_weight_normal: FontWeight(number("--font-weight-normal", 400.0)),
            font_weight_medium: FontWeight(number("--font-weight-medium", 600.0)),
            font_weight_bold: FontWeight(number("--font-weight-bold", 700.0)),
            line_height: number("--line-height", 1.5),
            transition_fast: seconds("--transition-fast", 0.15),
            transition_normal: seconds("--transition-normal", 0.2),
            bg_image: None,
            bg_image_blur: raw("--bg-image-blur")
                .and_then(|value| parse_px(&value))
                .map(f32::from)
                .or_else(|| {
                    let filter = raw("--bg-image-filter")?;
                    css_filter_px(&filter, "blur")
                })
                .unwrap_or(8.0),
            bg_image_opacity: number("--bg-image-opacity", 0.3),
            bg_image_brightness: {
                let filter = raw("--bg-image-filter").unwrap_or_default();
                if filter.trim().eq_ignore_ascii_case("none") {
                    1.0
                } else {
                    raw("--bg-image-brightness")
                        .and_then(|value| parse_f32(&value))
                        .or_else(|| css_filter_number(&filter, "brightness"))
                        .unwrap_or(1.0)
                }
            },
            bg_image_filter_disabled: raw("--bg-image-filter")
                .is_some_and(|filter| filter.trim().eq_ignore_ascii_case("none")),
            bg_image_size: SharedString::from(
                raw("--bg-image-size").unwrap_or_else(|| "cover".to_string()),
            ),
            bg_image_position: SharedString::from(
                raw("--bg-image-position").unwrap_or_else(|| "center".to_string()),
            ),
            cubic_logo: SharedString::from(
                raw("--cubic-logo")
                    .map(|value| extract_url(&value))
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "icons/brand/cubic-white.svg".to_string()),
            ),
            icons: HashMap::new(),
            fonts: Vec::new(),
        }
    }

    pub fn effective_font_family(&self) -> SharedString {
        interface_font()
            .map(|family| SharedString::from(normalize_font_family(family)))
            .unwrap_or_else(|| self.font_family.clone())
    }

    pub fn font(&self, weight: FontWeight) -> Font {
        Font {
            family: self.effective_font_family(),
            weight,
            ..Default::default()
        }
    }

    pub fn mono_font(&self) -> Font {
        Font {
            family: self.font_family_mono.clone(),
            ..Default::default()
        }
    }
}

static CURRENT_THEME: AtomicPtr<ThemeSnapshot> = AtomicPtr::new(std::ptr::null_mut());
static FALLBACK_THEME: LazyLock<ThemeSnapshot> = LazyLock::new(ThemeSnapshot::default);

#[derive(Clone, Copy, Default)]
pub struct Tokens;

pub fn theme_snapshot(json: &str) -> ThemeSnapshot {
    ThemeSnapshot::from_theme_json(json)
}

fn normalize_font_family(name: String) -> String {
    // fontdb matchea familias por nombre exacto: los genéricos CSS
    // (monospace, sans-serif) y los nombres solo-SO no existen como familia
    // fuera de su plataforma, y GPUI loguea un WARN por cada uno.
    let clean = name.trim_matches(['"', '\'']);
    let lower = clean.to_ascii_lowercase();
    if lower == "monospace" || lower == "ui-monospace" {
        if cfg!(target_os = "windows") {
            "Consolas".to_string()
        } else if cfg!(target_os = "macos") {
            "Menlo".to_string()
        } else {
            "DejaVu Sans Mono".to_string()
        }
    } else if lower == "sans-serif" || clean == ".SystemUIFont" {
        if cfg!(target_os = "windows") {
            "Segoe UI".to_string()
        } else if cfg!(target_os = "macos") {
            "Helvetica Neue".to_string()
        } else {
            "Cantarell".to_string()
        }
    } else if clean == "-apple-system" {
        if cfg!(target_os = "windows") {
            "Segoe UI".to_string()
        } else if cfg!(target_os = "macos") {
            name
        } else {
            "Cantarell".to_string()
        }
    } else {
        name
    }
}

pub fn install_theme(snapshot: ThemeSnapshot) -> Tokens {
    let pointer = Box::leak(Box::new(snapshot)) as *mut ThemeSnapshot;
    CURRENT_THEME.store(pointer, Ordering::Release);
    Tokens
}

impl Tokens {
    pub fn from_theme_json(json: &str) -> Self {
        install_theme(theme_snapshot(json))
    }
}

impl Deref for Tokens {
    type Target = ThemeSnapshot;

    fn deref(&self) -> &Self::Target {
        let pointer = CURRENT_THEME.load(Ordering::Acquire);
        if pointer.is_null() {
            &FALLBACK_THEME
        } else {
            unsafe { &*pointer }
        }
    }
}

fn css_filter_value(filter: &str, name: &str) -> Option<String> {
    let lower = filter.to_ascii_lowercase();
    let marker = format!("{name}(");
    let start = lower.find(&marker)? + marker.len();
    let rest = &lower[start..];
    let end = rest.find(')')?;
    Some(rest[..end].trim().to_string())
}

fn css_filter_number(filter: &str, name: &str) -> Option<f32> {
    css_filter_value(filter, name).and_then(|value| parse_f32(&value))
}

fn css_filter_px(filter: &str, name: &str) -> Option<f32> {
    css_filter_value(filter, name)
        .and_then(|value| parse_px(&value))
        .map(f32::from)
}

fn extract_url(value: &str) -> String {
    let value = value.trim();
    let inner = value
        .strip_prefix("url(")
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(value)
        .trim()
        .trim_matches(['"', '\'']);
    if let Some(path) = inner.strip_prefix("file:") {
        return path.to_string();
    }
    // En los temas builtin "/icons/..." y "/themes/..." son la raíz de assets,
    // no del filesystem (misma convención que resolve_background); sin esto
    // GPUI intenta leer "/icons/brand/cubic-white.svg" de la raíz del disco.
    if inner.starts_with("/icons/") || inner.starts_with("/themes/") {
        return inner.trim_start_matches('/').to_string();
    }
    // En Windows "/home/..." no es absoluto para Path (falta la unidad),
    // pero en un tema esa ruta va tal cual, sin relativizar a assets.
    if inner.starts_with('/') || std::path::Path::new(inner).is_absolute() {
        return inner.to_string();
    }
    inner.trim_start_matches('/').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::colors::{contrast_ratio, relative_luminance};

    fn snapshot(vars: &[(&str, &str)]) -> ThemeSnapshot {
        ThemeSnapshot::from_variables(
            vars.iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .collect(),
        )
    }

    #[test]
    fn missing_text_tokens_follow_background_polarity() {
        let light = snapshot(&[("--bg-main", "#f5f5f5"), ("--bg-card", "#ffffff")]);
        assert!(contrast_ratio(light.text_primary, light.bg_card) >= TEXT_CONTRAST);
        assert!(relative_luminance(light.text_primary) < 0.2);

        let dark = snapshot(&[("--bg-main", "#0c0c0c")]);
        assert!(contrast_ratio(dark.text_primary, dark.bg_main) >= TEXT_CONTRAST);
        assert!(relative_luminance(dark.text_primary) > 0.8);
    }

    #[test]
    fn preserves_readable_theme_colors() {
        let theme = snapshot(&[
            ("--bg-main", "#0c0c0c"),
            ("--text-primary", "#f0f0f2"),
            ("--accent", "#ffffff"),
            ("--accent-text", "#0c0c0c"),
        ]);
        assert_eq!(theme.text_primary, gpui::rgb(0xf0f0f2).into());
        assert_eq!(theme.accent_text, gpui::rgb(0x0c0c0c).into());
    }

    #[test]
    fn fixes_low_contrast_text_on_both_polarities() {
        let light = snapshot(&[
            ("--bg-main", "#ffffff"),
            ("--bg-card", "#ffffff"),
            ("--text-primary", "#eeeeee"),
            ("--text-secondary", "#eeeeee"),
            ("--text-muted", "#eeeeee"),
        ]);
        assert!(contrast_ratio(light.text_primary, light.bg_main) >= TEXT_CONTRAST);
        assert!(contrast_ratio(light.text_secondary, light.bg_card) >= TEXT_CONTRAST);
        assert!(contrast_ratio(light.text_muted, light.bg_main) >= MUTED_TEXT_CONTRAST);
        assert!(relative_luminance(light.text_primary) < 0.2);

        let dark = snapshot(&[
            ("--bg-main", "#101010"),
            ("--surface-hover", "#181818"),
            ("--text-primary", "#151515"),
        ]);
        assert!(contrast_ratio(dark.text_primary, dark.surface_hover) >= TEXT_CONTRAST);
        assert!(relative_luminance(dark.text_primary) > 0.25);
    }

    #[test]
    fn transparent_surfaces_do_not_flip_text_polarity() {
        let theme = snapshot(&[
            ("--bg-main", "#ffffff"),
            ("--text-primary", "#1a1a1a"),
            ("--surface-hover", "rgba(0,0,0,0)"),
        ]);
        assert!(relative_luminance(theme.text_primary) < 0.2);
        assert!(contrast_ratio(theme.text_primary, theme.bg_main) >= TEXT_CONTRAST);
    }

    #[test]
    fn accent_and_status_text_follow_their_colors() {
        let light_accent = snapshot(&[("--bg-main", "#101010"), ("--accent", "#ffffff")]);
        assert!(relative_luminance(light_accent.accent_text) < 0.1);

        let dark_accent = snapshot(&[
            ("--bg-main", "#101010"),
            ("--accent", "#1d4ed8"),
            ("--accent-text", "#1f2937"),
        ]);
        assert!(contrast_ratio(dark_accent.accent_text, dark_accent.accent) >= TEXT_CONTRAST);
        assert!(relative_luminance(dark_accent.accent_text) > 0.5);

        let status = snapshot(&[
            ("--color-success", "#f5f5f5"),
            ("--color-on-success", "#ffffff"),
        ]);
        assert!(contrast_ratio(status.on_success, status.success) >= TEXT_CONTRAST);
    }

    #[test]
    fn generic_font_families_resolve_to_concrete_names() {
        let expected_mono = if cfg!(target_os = "windows") {
            "Consolas"
        } else if cfg!(target_os = "macos") {
            "Menlo"
        } else {
            "DejaVu Sans Mono"
        };
        assert_eq!(
            normalize_font_family("monospace".to_string()),
            expected_mono
        );
        assert_eq!(
            normalize_font_family("\"monospace\"".to_string()),
            expected_mono
        );
        assert_eq!(
            normalize_font_family("ui-monospace".to_string()),
            expected_mono
        );
        assert_ne!(
            normalize_font_family("sans-serif".to_string()),
            "sans-serif"
        );
        assert_ne!(
            normalize_font_family(".SystemUIFont".to_string()),
            ".SystemUIFont"
        );
        if !cfg!(target_os = "macos") {
            assert_ne!(
                normalize_font_family("-apple-system".to_string()),
                "-apple-system"
            );
        }
    }

    #[test]
    fn mono_family_takes_first_token_and_normalizes_generic() {
        let expected_mono = if cfg!(target_os = "windows") {
            "Consolas"
        } else if cfg!(target_os = "macos") {
            "Menlo"
        } else {
            "DejaVu Sans Mono"
        };
        let theme = snapshot(&[("--font-family-mono", "ui-monospace, monospace")]);
        assert_eq!(theme.font_family_mono.as_ref(), expected_mono);
        let theme = snapshot(&[("--font-family-mono", "monospace")]);
        assert_eq!(theme.font_family_mono.as_ref(), expected_mono);
    }

    #[test]
    fn extract_url_treats_asset_roots_as_relative() {
        assert_eq!(
            extract_url("url(\"/icons/brand/cubic-white.svg\")"),
            "icons/brand/cubic-white.svg"
        );
        assert_eq!(
            extract_url("url(\"/themes/dark/logo.svg\")"),
            "themes/dark/logo.svg"
        );
        assert_eq!(
            extract_url("url(\"file:/home/user/logo.svg\")"),
            "/home/user/logo.svg"
        );
        assert_eq!(
            extract_url("url(\"/home/user/logo.svg\")"),
            "/home/user/logo.svg"
        );
        assert_eq!(
            extract_url("url(\"icons/brand/cubic.svg\")"),
            "icons/brand/cubic.svg"
        );
    }

    #[test]
    fn builtin_logo_url_resolves_to_embedded_asset_path() {
        let theme = snapshot(&[("--cubic-logo", "url(\"/icons/brand/cubic-white.svg\")")]);
        assert_eq!(theme.cubic_logo.as_ref(), "icons/brand/cubic-white.svg");
        assert!(!std::path::Path::new(theme.cubic_logo.as_ref()).is_absolute());
    }
}
