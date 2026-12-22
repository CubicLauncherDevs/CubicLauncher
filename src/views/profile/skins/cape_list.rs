use std::collections::HashMap;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
    RenderImage, SharedString, StatefulInteractiveElement, Styled, StyledImage, div, img, px,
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

pub struct CapeActions {
    pub on_select: Callback1<Option<String>>,
    pub on_delete: Option<Callback1<String>>,
}

pub fn render_cape_list(
    tokens: &Tokens,
    capes: &[ProfileCape],
    selected_cape_id: Option<&str>,
    active_cape_id: Option<&str>,
    processing: bool,
    images: &HashMap<String, Option<Arc<RenderImage>>>,
    actions: CapeActions,
) -> AnyElement {
    let CapeActions {
        on_select,
        on_delete,
    } = actions;
    if capes.is_empty() {
        return div().into_any_element();
    }
    // En filas: una tira con desplazamiento lateral esconde las últimas y no se mueve con la rueda.
    let mut rows = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.0))
        .min_w(px(0.0))
        .flex_1();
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
        rows = rows.child(button);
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
    rows = rows.child(unequip);
    div()
        .id("cape-strip")
        .flex()
        .items_start()
        .gap(px(12.0))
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
        .child(rows)
        .into_any_element()
}
