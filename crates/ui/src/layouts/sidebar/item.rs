use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, ElementId, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled, StyledImage, div,
    ease_in_out, img, px, svg,
};

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use super::HoverHandler;
use crate::services::instances::{ActiveUser, Instance, InstanceIcon};
use crate::theme::Tokens;

pub fn render(
    tokens: &Tokens,
    instance: &Instance,
    selected: bool,
    hovered: bool,
    on_select: Rc<dyn Fn(String, &mut gpui::Window, &mut gpui::App)>,
    on_hover: HoverHandler,
    on_delete: Rc<dyn Fn(String, &mut gpui::Window, &mut gpui::App)>,
    on_edit: Rc<dyn Fn(String, &mut gpui::Window, &mut gpui::App)>,
    on_pin: Rc<dyn Fn(String, bool, &mut gpui::Window, &mut gpui::App)>,
    on_context: super::ContextHandler,
) -> AnyElement {
    let uuid_for_select = instance.uuid.clone();
    let uuid_for_context = instance.uuid.clone();
    let uuid_for_hover = instance.uuid.clone();
    let uuid_for_delete = instance.uuid.clone();
    let uuid_for_edit = instance.uuid.clone();
    let uuid_for_pin = instance.uuid.clone();
    let pinned = instance.pinned;
    let show_actions = selected || hovered;

    let item_bg = if selected {
        Some(tokens.bg_item_active)
    } else if hovered {
        Some(mix_surface_with_sidebar(tokens, 0.06))
    } else {
        None
    };

    let icon = match instance.icon.as_ref() {
        Some(InstanceIcon::Asset(path)) => img(path.clone())
            .object_fit(ObjectFit::Contain)
            .size(px(24.0))
            .into_any_element(),
        Some(InstanceIcon::File(path)) => img(path.clone())
            .object_fit(ObjectFit::Contain)
            .size(px(24.0))
            .into_any_element(),
        None => svg()
            .path("icons/brand/cubic.svg")
            .size(px(24.0))
            .text_color(tokens.text_primary)
            .into_any_element(),
    };

    let icon_wrapper = div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .flex_shrink_0()
        .ml(px(12.0))
        .rounded(tokens.radius_sm)
        .child(icon);

    let actions = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .flex_shrink_0()
        .opacity(if show_actions { 1.0 } else { 0.0 })
        .child(
            div()
                .id(SharedString::from(format!(
                    "instance-pin-{}",
                    instance.uuid
                )))
                .flex()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .rounded(tokens.radius_sm)
                .cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover))
                .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    on_pin(uuid_for_pin.clone(), !pinned, window, cx);
                })
                .child(
                    svg()
                        .path("icons/ui/pin.svg")
                        .size(px(14.0))
                        .text_color(if pinned {
                            tokens.warning
                        } else {
                            tokens.text_tertiary
                        }),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!(
                    "instance-edit-{}",
                    instance.uuid
                )))
                .flex()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .rounded(tokens.radius_sm)
                .cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover))
                .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    on_edit(uuid_for_edit.clone(), window, cx);
                })
                .child(
                    svg()
                        .path("icons/nav/edit.svg")
                        .size(px(14.0))
                        .text_color(tokens.text_tertiary),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!(
                    "instance-delete-{}",
                    instance.uuid
                )))
                .flex()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .rounded(tokens.radius_sm)
                .cursor_pointer()
                .hover(|style| style.bg(tokens.error_rgb.with_alpha(0.12)))
                .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    on_delete(uuid_for_delete.clone(), window, cx);
                })
                .child(
                    svg()
                        .path("icons/ui/trash.svg")
                        .size(px(14.0))
                        .text_color(tokens.text_tertiary),
                ),
        );

    let name_length = instance.name.chars().count();
    let overflows = name_length > 12;
    let scroll_distance = ((name_length as f32 - 12.0) * 7.0).max(28.0);
    let scroll_duration = (1500.0 + scroll_distance * 32.0).clamp(3000.0, 7000.0) as u64;
    let scrolling = overflows && (selected || hovered);
    let name_content = if scrolling {
        div()
            .flex()
            .flex_shrink_0()
            .whitespace_nowrap()
            .px(px(8.0))
            .child(instance.name.clone())
            .with_animation(
                ElementId::Name(SharedString::from(format!(
                    "{}-instance-name-scroll",
                    instance.uuid
                ))),
                Animation::new(Duration::from_millis(scroll_duration * 2)).repeat(),
                move |this, delta| {
                    let phase = if delta < 0.5 {
                        delta * 2.0
                    } else {
                        (1.0 - delta) * 2.0
                    };
                    this.ml(px(-scroll_distance * ease_in_out(phase)))
                },
            )
            .into_any_element()
    } else {
        div()
            .w_full()
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .child(instance.name.clone())
            .into_any_element()
    };

    let row = div()
        .id(instance.uuid.clone())
        .relative()
        .flex()
        .items_center()
        .w_full()
        .h(px(44.0))
        .mb(px(8.0))
        .flex_shrink_0()
        .rounded(tokens.radius_lg)
        .border_1()
        .border_color(if selected {
            tokens.accent
        } else {
            gpui::hsla(0.0, 0.0, 0.0, 0.0)
        })
        .when_some(item_bg, |this, bg| this.bg(bg))
        .when(selected, |this| {
            this.shadow(vec![gpui::BoxShadow {
                color: tokens.accent_rgb.with_alpha(0.08),
                offset: gpui::point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(2.0),
                inset: false,
            }])
        })
        .cursor_pointer()
        .on_hover(move |is_hovered, window, cx| {
            on_hover(Some(uuid_for_hover.clone()), *is_hovered, window, cx);
        })
        .on_click(move |_event, window, cx| {
            on_select(uuid_for_select.clone(), window, cx);
        })
        .on_mouse_down(gpui::MouseButton::Right, move |event, window, cx| {
            cx.stop_propagation();
            on_context(
                uuid_for_context.clone(),
                f32::from(event.position.x),
                f32::from(event.position.y),
                window,
                cx,
            );
        })
        .child(icon_wrapper)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .flex_1()
                .min_w(px(0.0))
                .pl(px(12.0))
                .pr(px(10.0))
                .child(
                    div()
                        .relative()
                        .flex()
                        .w_full()
                        .overflow_hidden()
                        .text_size(px(13.6))
                        .font(tokens.font(gpui::FontWeight(600.0)))
                        .text_color(tokens.text_primary)
                        .child(name_content),
                )
                .child(
                    div()
                        .w_full()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(11.2))
                        .text_color(if selected || hovered {
                            tokens.text_secondary
                        } else {
                            tokens.text_tertiary
                        })
                        .child(instance.subtitle()),
                ),
        )
        .child(actions);

    let row = if instance.pinned {
        row.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(16.0))
                .mr(px(8.0))
                .flex_shrink_0()
                .rounded_full()
                .bg(tokens.bg_sidebar)
                .border_1()
                .border_color(tokens.border)
                .shadow(vec![tokens.shadow_sm.to_box_shadow()])
                .child(
                    svg()
                        .path("icons/ui/pin.svg")
                        .size(px(11.0))
                        .text_color(tokens.warning),
                ),
        )
    } else {
        row
    };

    row.into_any_element()
}

fn mix_surface_with_sidebar(tokens: &Tokens, fraction: f32) -> gpui::Hsla {
    let base: gpui::Rgba = tokens.bg_sidebar.into();
    let surface = tokens.surface_rgb;
    let mix =
        |base: f32, channel: u8| base * (1.0 - fraction) + (channel as f32 / 255.0) * fraction;
    gpui::Rgba {
        r: mix(base.r, surface.r),
        g: mix(base.g, surface.g),
        b: mix(base.b, surface.b),
        a: base.a,
    }
    .into()
}

pub fn user_profile(
    tokens: &Tokens,
    user: &ActiveUser,
    avatar: Option<&Arc<RenderImage>>,
    width: f32,
    on_click: crate::layouts::sidebar::ToggleHandler,
) -> AnyElement {
    let avatar_element: AnyElement = if user.user_type == "Cracked" {
        img("images/offline-avatar.png")
            .size_full()
            .object_fit(ObjectFit::Fill)
            .into_any_element()
    } else if let Some(image) = avatar {
        img(image.clone())
            .size_full()
            .object_fit(ObjectFit::Fill)
            .into_any_element()
    } else {
        svg()
            .path("icons/brand/cubic.svg")
            .size(px(28.0))
            .text_color(tokens.text_primary)
            .into_any_element()
    };
    div()
        .id("sidebar-user-profile")
        .flex()
        .items_center()
        .gap(px(10.0))
        .p(px(10.0))
        .w(px(width.max(0.0)))
        .ml(px(-12.0))
        .bg(tokens.bg_item_active)
        .cursor_pointer()
        .hover(|style| style.bg(tokens.surface_hover))
        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            on_click(window, cx);
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .flex_shrink_0()
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_card)
                .overflow_hidden()
                .child(avatar_element),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .overflow_hidden()
                .child(
                    div()
                        .text_size(px(11.5))
                        .font(tokens.font(gpui::FontWeight(600.0)))
                        .text_color(tokens.text_primary)
                        .child(user.username.clone()),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(if user.premium {
                            tokens.accent
                        } else {
                            tokens.text_secondary
                        })
                        .child(user.status.clone()),
                ),
        )
        .into_any_element()
}
