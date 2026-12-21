use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, ClickEvent, Corners, InteractiveElement,
    IntoElement, ObjectFit, ParentElement, RenderImage, StatefulInteractiveElement, Styled,
    StyledImage, Window, canvas, div, img, point, px, size,
};

use super::View;
use crate::components::cubic_bezier;
use crate::services::i18n;
use crate::theme::Tokens;

pub struct MainLayoutProps<'a> {
    pub tokens: &'a Tokens,
    pub background_image: Option<&'a Arc<RenderImage>>,
    pub background_revision: u64,
    pub view: View,
    pub sidebar: AnyElement,
    pub instance_view: Option<AnyElement>,
    pub profile_view: Option<AnyElement>,
}

pub fn render(
    props: MainLayoutProps<'_>,
    on_home: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let MainLayoutProps {
        tokens,
        background_image,
        background_revision,
        view,
        sidebar,
        instance_view,
        profile_view,
    } = props;
    let content = if let Some(profile_view) = profile_view {
        profile_view
    } else {
        match instance_view {
            Some(instance_view) => div()
                .flex()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .child(instance_view)
                .into_any_element(),
            None => view_content(tokens, view, on_home),
        }
    };
    div()
        .flex()
        .size_full()
        .bg(tokens.bg_main)
        .text_color(tokens.text_primary)
        .font(tokens.font(tokens.font_weight_normal))
        .child(sidebar)
        .child(
            div()
                .relative()
                .flex()
                .flex_1()
                .flex_col()
                .min_w(px(0.0))
                .h_full()
                .child(background_layer(
                    tokens,
                    background_image,
                    background_revision,
                ))
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .overflow_hidden()
                        .child(content),
                ),
        )
        .into_any_element()
}

fn background_layer(
    tokens: &Tokens,
    background_image: Option<&Arc<RenderImage>>,
    background_revision: u64,
) -> AnyElement {
    let mut layer = div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .bg(tokens.bg_main);

    if let Some(source) = background_image {
        let target_opacity = tokens.bg_image_opacity;
        let image = background_image_element(
            source.clone(),
            tokens.bg_image_size.clone(),
            tokens.bg_image_position.clone(),
        );
        layer = layer.child(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .opacity(0.0)
                .with_animation(
                    ("bg-image-fade", background_revision as usize),
                    Animation::new(Duration::from_millis(260))
                        .with_easing(|t| cubic_bezier(t, 0.25, 0.1, 0.25, 1.0)),
                    move |this, progress| this.opacity(target_opacity * progress.clamp(0.0, 1.0)),
                )
                .child(image),
        );
    }
    layer.into_any_element()
}

fn background_image_element(
    image: Arc<RenderImage>,
    size_mode: gpui::SharedString,
    position: gpui::SharedString,
) -> AnyElement {
    let frame = image.size(0);
    let natural_width = frame.width.0.max(1) as f32;
    let natural_height = frame.height.0.max(1) as f32;
    let paint_image = image.clone();

    canvas(
        move |_bounds, _window, _cx| {},
        move |bounds, _state: (), window, _cx| {
            let container_width = f32::from(bounds.size.width);
            let container_height = f32::from(bounds.size.height);
            if container_width <= 0.0 || container_height <= 0.0 {
                return;
            }
            let (scaled_width, scaled_height) = compute_background_size(
                &size_mode,
                natural_width,
                natural_height,
                container_width,
                container_height,
            );
            let (fx, fy) = parse_background_position(&position);
            let origin_x = bounds.left() + px((container_width - scaled_width) * fx);
            let origin_y = bounds.top() + px((container_height - scaled_height) * fy);
            let image_bounds = Bounds::new(
                point(origin_x, origin_y),
                size(px(scaled_width), px(scaled_height)),
            );
            let _ = window.paint_image(
                bounds,
                image_bounds,
                Corners::default(),
                paint_image.clone(),
                0,
                false,
            );
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}

fn compute_background_size(
    mode: &str,
    natural_width: f32,
    natural_height: f32,
    container_width: f32,
    container_height: f32,
) -> (f32, f32) {
    let mode = mode.trim().to_lowercase();
    match mode.as_str() {
        "cover" => {
            let scale = (container_width / natural_width).max(container_height / natural_height);
            (natural_width * scale, natural_height * scale)
        }
        "contain" => {
            let scale = (container_width / natural_width).min(container_height / natural_height);
            (natural_width * scale, natural_height * scale)
        }
        "auto" | "" => (natural_width, natural_height),
        "100% 100%" | "fill" => (container_width, container_height),
        other => {
            let parts: Vec<&str> = other.split_whitespace().collect();
            let width = parts
                .first()
                .and_then(|part| resolve_size_part(part, container_width, natural_width))
                .unwrap_or(container_width);
            let height = parts
                .get(1)
                .and_then(|part| resolve_size_part(part, container_height, natural_height))
                .unwrap_or_else(|| width * natural_height / natural_width);
            (width, height)
        }
    }
}

fn resolve_size_part(part: &str, container: f32, natural: f32) -> Option<f32> {
    if part == "auto" {
        Some(natural)
    } else if let Some(percent) = part.strip_suffix('%') {
        percent
            .trim()
            .parse::<f32>()
            .ok()
            .map(|value| container * value / 100.0)
    } else if let Some(length) = part.strip_suffix("px") {
        length.trim().parse::<f32>().ok()
    } else {
        None
    }
}

fn parse_background_position(position: &str) -> (f32, f32) {
    let parts: Vec<&str> = position.split_whitespace().collect();
    match parts.as_slice() {
        [] => (0.5, 0.5),
        [one] if matches!(*one, "top" | "bottom") => (0.5, position_axis(one, 0.5)),
        [one] => (position_axis(one, 0.5), 0.5),
        [x, y, ..] => (position_axis(x, 0.5), position_axis(y, 0.5)),
    }
}

fn position_axis(value: &str, fallback: f32) -> f32 {
    match value {
        "left" | "top" => 0.0,
        "center" => 0.5,
        "right" | "bottom" => 1.0,
        other => other
            .strip_suffix('%')
            .and_then(|percent| percent.trim().parse::<f32>().ok())
            .map(|percent| percent / 100.0)
            .unwrap_or(fallback),
    }
}

fn view_content(
    tokens: &Tokens,
    view: View,
    on_home: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    if view == View::Home {
        return home(tokens);
    }

    let (title, subtitle) = match view {
        View::Home => unreachable!(),
        View::Settings => (i18n::t("settings.title"), i18n::t("main.settingsSubtitle")),
    };

    div()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .p(tokens.space_xl)
                .rounded(tokens.radius_lg)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_card)
                .child(
                    div()
                        .text_size(tokens.font_size_lg)
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(tokens.text_primary)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(tokens.font_size_sm)
                        .text_color(tokens.text_muted)
                        .child(subtitle),
                )
                .child(
                    div()
                        .id("back-home")
                        .mt(px(8.0))
                        .px(tokens.space_md)
                        .py(px(6.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .text_size(tokens.font_size_sm)
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(tokens.text_secondary)
                        .hover(|style| {
                            style
                                .bg(tokens.bg_item_active)
                                .border_color(tokens.border_hover)
                                .text_color(tokens.text_primary)
                        })
                        .on_click(on_home)
                        .child("Volver"),
                ),
        )
        .into_any_element()
}

fn home(tokens: &Tokens) -> AnyElement {
    div()
        .flex()
        .flex_1()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .child(
            img(crate::components::image_source_for_path(
                tokens.cubic_logo.as_ref(),
            ))
            .size(px(120.0))
            .object_fit(ObjectFit::Contain)
            .opacity(0.5),
        )
        .child(
            div()
                .text_size(tokens.font_size_lg)
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_primary)
                .child("No se ha seleccionado ninguna instancia"),
        )
        .child(
            div()
                .text_size(tokens.font_size_sm)
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_secondary)
                .child(i18n::t("main.noInstanceDesc").to_uppercase()),
        )
        .into_any_element()
}
