use std::collections::HashMap;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement, Pixels,
    RenderImage, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    Window, div, img, px,
};

use super::svg_icon;
use crate::callbacks::*;
use crate::services::profile::ProfileCape;
use crate::theme::Tokens;

pub async fn fetch_cape_thumb(url: &str) -> Option<Arc<RenderImage>> {
    let image = crate::services::modpack_icons::fetch_image(url).await?;
    cape_thumb(image)
}

pub fn cape_thumb(image: Arc<RenderImage>) -> Option<Arc<RenderImage>> {
    let size = image.size(0);
    let width = size.width.0.max(0) as usize;
    let height = size.height.0.max(0) as usize;
    if width == 0 || height == 0 {
        return Some(image);
    }
    let bytes = image.as_bytes(0)?;
    let scale_x = width as f32 / 64.0;
    let scale_y = height as f32 / 32.0;
    let crop_x = scale_x;
    let crop_y = scale_y;
    let crop_w = 10.0 * scale_x;
    let crop_h = 16.0 * scale_y;
    if crop_x + crop_w > width as f32 || crop_y + crop_h > height as f32 {
        return Some(image);
    }
    let out_width = 100usize;
    let out_height = 160usize;
    let mut out = vec![0u8; out_width * out_height * 4];
    for y in 0..out_height {
        let src_y = (crop_y + (y as f32 + 0.5) / out_height as f32 * crop_h).floor() as usize;
        for x in 0..out_width {
            let src_x = (crop_x + (x as f32 + 0.5) / out_width as f32 * crop_w).floor() as usize;
            let src = (src_y * width + src_x) * 4;
            let dst = (y * out_width + x) * 4;
            if src + 4 <= bytes.len() {
                out[dst..dst + 4].copy_from_slice(&bytes[src..src + 4]);
            }
        }
    }
    let buffer = image::RgbaImage::from_raw(out_width as u32, out_height as u32, out)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

const CAPE_WIDTH: f32 = 56.0;
const CAPE_GAP: f32 = 10.0;

pub struct CapeListProps<'a> {
    pub capes: &'a [ProfileCape],
    pub selected_cape_id: Option<&'a str>,
    pub active_cape_id: Option<&'a str>,
    pub processing: bool,
    pub images: &'a HashMap<String, Option<Arc<RenderImage>>>,
    pub scroll: &'a ScrollHandle,
    pub on_select: Callback1<Option<String>>,
    pub on_delete: Option<Callback1<String>>,
}

/// Desplaza la tira; `false` si ya estaba en el borde.
fn slide(scroll: &ScrollHandle, by: Pixels) -> bool {
    let mut offset = scroll.offset();
    let next = (offset.x + by).clamp(-scroll.max_offset().x.abs(), px(0.0));
    if next == offset.x {
        return false;
    }
    offset.x = next;
    scroll.set_offset(offset);
    true
}

fn arrow(tokens: &Tokens, scroll: &ScrollHandle, forward: bool, enabled: bool) -> AnyElement {
    let (id, icon) = if forward {
        ("cape-strip-next", "icons/ui/chevron-right.svg")
    } else {
        ("cape-strip-previous", "icons/ui/chevron-left.svg")
    };
    let scroll = scroll.clone();
    div()
        .id(id)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .w(px(24.0))
        .h(px(86.0))
        .bg(tokens.bg_card)
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .child(svg_icon(icon, 14.0, tokens.text_primary))
        .when(!enabled, |this| this.opacity(tokens.disabled_opacity))
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover).border_color(tokens.accent))
        })
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            // Casi una tira entera, para no perder de vista la última.
            let step = CAPE_WIDTH + CAPE_GAP;
            let seen = (f32::from(scroll.bounds().size.width) / step).floor();
            let page = px((seen - 1.0).max(1.0) * step);
            if slide(&scroll, if forward { -page } else { page }) {
                window.refresh();
            }
        })
        .into_any_element()
}

pub fn render_cape_list(
    tokens: &Tokens,
    props: CapeListProps<'_>,
    window: &mut Window,
) -> AnyElement {
    let CapeListProps {
        capes,
        selected_cape_id,
        active_cape_id,
        processing,
        images,
        scroll,
        on_select,
        on_delete,
    } = props;
    if capes.is_empty() {
        return div().into_any_element();
    }
    let wheel = scroll.clone();
    let mut strip = div()
        .id("cape-strip-scroll")
        .flex()
        .items_center()
        .gap(px(CAPE_GAP))
        .min_w(px(0.0))
        .flex_1()
        .p(px(3.0))
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .track_scroll(scroll)
        // La rueda mueve la tira; al llegar al borde sigue con la página.
        .on_scroll(move |event, window, cx| {
            let delta = event.delta.pixel_delta(px(CAPE_WIDTH));
            let moved = if delta.x.abs() > delta.y.abs() {
                delta.x
            } else {
                delta.y
            };
            if slide(&wheel, moved) {
                cx.stop_propagation();
                window.refresh();
            }
        });
    for (index, cape) in capes.iter().enumerate() {
        let selected = selected_cape_id == Some(cape.id.as_str());
        let active = active_cape_id == Some(cape.id.as_str());
        let thumb = images
            .get(&cape.id)
            .and_then(|image| image.as_ref().cloned());
        let thumb_el: AnyElement = if let Some(image) = thumb {
            img(image)
                .size_full()
                .object_fit(ObjectFit::Fill)
                .into_any_element()
        } else if cape.url.is_empty() {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size_full()
                .child(
                    img(crate::components::image_source_for_path(
                        tokens.cubic_logo.as_ref(),
                    ))
                    .size(px(16.0))
                    .object_fit(ObjectFit::Contain),
                )
                .into_any_element()
        } else {
            div().size_full().into_any_element()
        };
        let thumb = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(tokens.bg_card)
            .rounded(tokens.radius_sm)
            .child(thumb_el);
        let mut button = div()
            .id(SharedString::from(format!("cape-btn-{index}")))
            .group("cape-btn")
            .relative()
            .flex_shrink_0()
            .w(px(56.0))
            .h(px(86.0))
            .p(px(3.0))
            .bg(if selected {
                tokens.accent_rgb.with_alpha(0.1)
            } else {
                tokens.bg_input
            })
            .border_2()
            .border_color(if selected {
                tokens.accent
            } else {
                tokens.border
            })
            .rounded(tokens.radius)
            .overflow_hidden()
            .when(selected, |this| {
                this.shadow(vec![tokens.focus_ring.to_box_shadow()])
            })
            .when(!selected && !processing, |this| {
                this.hover(|style| style.bg(tokens.surface_hover))
            })
            .child(thumb);
        if active {
            button = button.child(
                div()
                    .absolute()
                    .top(px(5.0))
                    .left(px(5.0))
                    .size(px(7.0))
                    .rounded_full()
                    .bg(tokens.accent)
                    .border_1()
                    .border_color(tokens.bg_input),
            );
        }
        if let Some(handler) = on_delete.clone().filter(|_| !processing) {
            let cape_id = cape.id.clone();
            button = button.child(
                div()
                    .id(SharedString::from(format!("cape-delete-{index}")))
                    .absolute()
                    .top(px(4.0))
                    .right(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(20.0))
                    .rounded(tokens.radius_sm)
                    .bg(tokens.bg_card)
                    .border_1()
                    .border_color(tokens.border)
                    .opacity(0.75)
                    .cursor_pointer()
                    .group_hover("cape-btn", |style| style.opacity(1.0))
                    .hover(|style| style.border_color(tokens.error))
                    .aria_label(crate::services::i18n::t("userMenu.skinCape.deleteCape"))
                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        handler(cape_id.clone(), window, cx);
                    })
                    .child(svg_icon("icons/ui/trash.svg", 12.0, tokens.error)),
            );
        }
        let label = if cape.alias.is_empty() {
            "Capa".to_string()
        } else {
            cape.alias.clone()
        };
        let button = button.aria_label(label);
        let button = if processing {
            button.opacity(tokens.disabled_opacity).cursor_not_allowed()
        } else {
            let cape_id = cape.id.clone();
            let handler = on_select.clone();
            button
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    handler(Some(cape_id.clone()), window, cx);
                })
        };
        strip = strip.child(button);
    }
    let selected_none = selected_cape_id.is_none();
    let active_none = active_cape_id.is_none();
    let mut unequip = div()
        .id("cape-btn-none")
        .relative()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .w(px(56.0))
        .h(px(86.0))
        .p(px(3.0))
        .bg(if selected_none {
            tokens.accent_rgb.with_alpha(0.1)
        } else {
            tokens.bg_input
        })
        .border_2()
        .border_color(if selected_none {
            tokens.accent
        } else {
            tokens.border
        })
        .rounded(tokens.radius)
        .text_color(tokens.text_secondary)
        .child(
            div()
                .text_size(px(9.1))
                .font(tokens.font(tokens.font_weight_bold))
                .child("Ninguna"),
        );
    if active_none {
        unequip = unequip.child(
            div()
                .absolute()
                .top(px(5.0))
                .left(px(5.0))
                .size(px(7.0))
                .rounded_full()
                .bg(tokens.accent)
                .border_1()
                .border_color(tokens.bg_input),
        );
    }
    let unequip = unequip.aria_label("Desequipar");
    let unequip = if processing {
        unequip
            .opacity(tokens.disabled_opacity)
            .cursor_not_allowed()
    } else {
        let handler = on_select;
        unequip
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(tokens.surface_hover)
                    .text_color(tokens.text_primary)
            })
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(None, window, cx);
            })
    };
    // Hasta la primera pintada no se sabe si las capas entran.
    if scroll.bounds().size.width == px(0.0) {
        window.on_next_frame(|window, _cx| window.refresh());
    }
    let hidden = scroll.max_offset().x.abs();
    let offset = -scroll.offset().x;
    let overflows = hidden > px(1.0);
    div()
        .id("cape-strip")
        .flex()
        .items_center()
        .gap(px(CAPE_GAP))
        .w_full()
        .min_w(px(0.0))
        .aria_label("Capas")
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(9.8))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_secondary)
                .whitespace_nowrap()
                .child(crate::services::i18n::t("userMenu.skinCape.capes").to_uppercase()),
        )
        .child(unequip)
        .when(overflows, |this| {
            this.child(arrow(tokens, scroll, false, offset > px(1.0)))
        })
        .child(strip)
        .when(overflows, |this| {
            this.child(arrow(tokens, scroll, true, offset < hidden - px(1.0)))
        })
        .into_any_element()
}
