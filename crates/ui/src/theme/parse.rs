use std::collections::HashMap;

use gpui::{Hsla, Pixels, Rgba, px};

use super::colors::{ColorRgb, Gradient, Shadow};

const MAX_DEPTH: u8 = 12;

pub(crate) fn expand_vars(input: &str, vars: &HashMap<String, String>, depth: u8) -> String {
    if depth >= MAX_DEPTH || !input.contains("var(") {
        return input.to_string();
    }
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("var(") {
        result.push_str(&rest[..start]);
        let inner_start = start + 4;
        let mut level = 1_usize;
        let mut end = None;
        for (offset, ch) in rest[inner_start..].char_indices() {
            match ch {
                '(' => level += 1,
                ')' => {
                    level -= 1;
                    if level == 0 {
                        end = Some(inner_start + offset);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else {
            result.push_str(&rest[start..]);
            return result;
        };
        let inner = &rest[inner_start..end];
        let (name, fallback) = match inner.split_once(',') {
            Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
            None => (inner.trim(), None),
        };
        let resolved = vars
            .get(name)
            .map(|value| expand_vars(value, vars, depth + 1))
            .or_else(|| fallback.map(|value| expand_vars(value, vars, depth + 1)));
        match resolved {
            Some(value) => result.push_str(&value),
            None => result.push_str("var("),
        }
        rest = &rest[end + 1..];
    }
    result.push_str(rest);
    result
}

pub(crate) fn parse_color_text(value: &str) -> Option<Hsla> {
    let (rgb, alpha) = parse_color_parts(value)?;
    Some(Hsla::from(Rgba {
        r: rgb.r as f32 / 255.0,
        g: rgb.g as f32 / 255.0,
        b: rgb.b as f32 / 255.0,
        a: alpha,
    }))
}

pub(crate) fn parse_color_text_with_rgb(value: &str) -> Option<(Hsla, ColorRgb)> {
    let (rgb, alpha) = parse_color_parts(value)?;
    Some((
        Hsla::from(Rgba {
            r: rgb.r as f32 / 255.0,
            g: rgb.g as f32 / 255.0,
            b: rgb.b as f32 / 255.0,
            a: alpha,
        }),
        rgb,
    ))
}

fn parse_color_parts(value: &str) -> Option<(ColorRgb, f32)> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("transparent") {
        return Some((ColorRgb::default(), 0.0));
    }
    if let Some(hex) = value.strip_prefix('#') {
        return match hex.len() {
            3 | 4 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                let a = if hex.len() == 4 {
                    u8::from_str_radix(&hex[3..4], 16).ok()? as f32 / 15.0
                } else {
                    1.0
                };
                Some((ColorRgb { r, g, b }, a))
            }
            6 | 8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let a = if hex.len() == 8 {
                    u8::from_str_radix(&hex[6..8], 16).ok()? as f32 / 255.0
                } else {
                    1.0
                };
                Some((ColorRgb { r, g, b }, a))
            }
            _ => None,
        };
    }
    let lower = value.to_ascii_lowercase();
    let (prefix, expected) = if lower.starts_with("rgba(") {
        ("rgba(", 4)
    } else if lower.starts_with("rgb(") {
        ("rgb(", 3)
    } else {
        return None;
    };
    let inner = value[prefix.len()..].strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() != expected {
        return None;
    }
    let channel = |part: &str| -> Option<u8> {
        if let Some(pct) = part.strip_suffix('%') {
            let pct = pct.trim().parse::<f32>().ok()? / 100.0;
            Some((pct.clamp(0.0, 1.0) * 255.0).round() as u8)
        } else {
            Some(part.parse::<f32>().ok()?.clamp(0.0, 255.0).round() as u8)
        }
    };
    let r = channel(parts[0])?;
    let g = channel(parts[1])?;
    let b = channel(parts[2])?;
    let alpha = if expected == 4 {
        parts[3].parse::<f32>().ok()?.clamp(0.0, 1.0)
    } else {
        1.0
    };
    Some((ColorRgb { r, g, b }, alpha))
}

pub(crate) fn parse_rgb(value: &str) -> Option<ColorRgb> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return None;
    }
    Some(ColorRgb {
        r: parts[0].parse::<f32>().ok()?.clamp(0.0, 255.0).round() as u8,
        g: parts[1].parse::<f32>().ok()?.clamp(0.0, 255.0).round() as u8,
        b: parts[2].parse::<f32>().ok()?.clamp(0.0, 255.0).round() as u8,
    })
}

pub(crate) fn parse_f32(value: &str) -> Option<f32> {
    value.trim().parse::<f32>().ok()
}

pub(crate) fn parse_seconds(value: &str) -> Option<f32> {
    let value = value.trim();
    if let Some(ms) = value.strip_suffix("ms") {
        return ms.trim().parse::<f32>().ok().map(|v| v / 1000.0);
    }
    value.strip_suffix('s')?.trim().parse::<f32>().ok()
}

pub(crate) fn parse_px(value: &str) -> Option<Pixels> {
    let value = value.trim();
    if value == "0" {
        return Some(px(0.0));
    }
    if let Some(rem) = value.strip_suffix("rem") {
        return rem.trim().parse::<f32>().ok().map(|n| px(n * 16.0));
    }
    let number = value.strip_suffix("px").unwrap_or(value).trim();
    number.parse::<f32>().ok().map(px)
}

pub(crate) fn parse_padding(value: &str) -> Option<(Pixels, Pixels)> {
    let parts = split_top_level(value, ' ');
    match parts.as_slice() {
        [one] => {
            let v = parse_px(one)?;
            Some((v, v))
        }
        [vertical, horizontal] => Some((parse_px(vertical)?, parse_px(horizontal)?)),
        [top, horizontal, bottom] => Some((
            px((f32::from(parse_px(top)?) + f32::from(parse_px(bottom)?)) / 2.0),
            parse_px(horizontal)?,
        )),
        [top, right, bottom, left] => Some((
            px((f32::from(parse_px(top)?) + f32::from(parse_px(bottom)?)) / 2.0),
            px((f32::from(parse_px(right)?) + f32::from(parse_px(left)?)) / 2.0),
        )),
        _ => None,
    }
}

pub(crate) fn parse_shadow(value: &str) -> Option<Shadow> {
    let value = value.trim();
    let color_start = value.find("rgba(").or_else(|| value.find("rgb("))?;
    let color_end = value[color_start..].find(')')? + color_start + 1;
    let color = parse_color_text(&value[color_start..color_end])?;
    let prefix = value[..color_start].trim();
    let inset = prefix.starts_with("inset");
    let lengths = split_top_level(prefix.strip_prefix("inset").unwrap_or(prefix).trim(), ' ');
    if lengths.len() < 2 {
        return None;
    }
    let length = |value: Option<&String>| value.and_then(|v| parse_px(v));
    Some(Shadow {
        offset_x: length(lengths.first())?,
        offset_y: length(lengths.get(1))?,
        blur: length(lengths.get(2)).unwrap_or(px(0.0)),
        spread: length(lengths.get(3)).unwrap_or(px(0.0)),
        color,
        inset,
    })
}

pub(crate) fn parse_linear_gradient(value: &str) -> Option<Gradient> {
    let inner = value
        .trim()
        .strip_prefix("linear-gradient(")?
        .strip_suffix(')')?;
    let parts = split_top_level(inner, ',');
    let (angle, stop_parts) = match parts.first()?.trim().strip_suffix("deg") {
        Some(angle) => (angle.trim().parse::<f32>().ok()?, &parts[1..]),
        None => {
            let first = parts.first()?.trim();
            if let Some(rest) = first.strip_prefix("to ") {
                let angle = match rest.trim() {
                    "top" => 0.0,
                    "right" => 90.0,
                    "bottom" => 180.0,
                    "left" => 270.0,
                    _ => return None,
                };
                (angle, &parts[1..])
            } else {
                (180.0, &parts[..])
            }
        }
    };
    if stop_parts.is_empty() {
        return None;
    }
    let mut stops = Vec::new();
    for (index, part) in stop_parts.iter().enumerate() {
        let part = part.trim();
        let (color_text, percentage) = match part.rsplit_once(char::is_whitespace) {
            Some((color, pct)) if pct.trim().ends_with('%') => {
                let pct = pct.trim().trim_end_matches('%').parse::<f32>().ok()? / 100.0;
                (color.trim(), Some(pct))
            }
            _ => (part, None),
        };
        let color = parse_color_text(color_text)?;
        let percentage = percentage
            .unwrap_or(index as f32 / (stop_parts.len().max(2) - 1) as f32)
            .clamp(0.0, 1.0);
        stops.push((percentage, color));
    }
    Some(Gradient { angle, stops })
}

pub(crate) fn split_top_level(value: &str, separator: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0_usize;
    for ch in value.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            _ if depth == 0 && (ch == separator || (separator == ' ' && ch.is_whitespace())) => {
                if separator != ' ' || !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if separator != ' ' || !current.is_empty() {
        parts.push(current);
    }
    parts
}
