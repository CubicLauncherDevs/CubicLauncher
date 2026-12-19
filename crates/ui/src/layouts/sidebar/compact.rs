use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels,
    RenderImage, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px, svg,
};

use super::{ClickHandler, HoverHandler, ToggleHandler};
use crate::services::instances::{ActiveUser, Instance, InstanceIcon};
use crate::theme::Tokens;

pub struct CompactHandlers {
    pub on_select: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_hover: HoverHandler,
    pub on_create: ClickHandler,
    pub on_settings: ClickHandler,
    pub on_profile: ToggleHandler,
    pub on_context: super::ContextHandler,
}

pub fn render(
    tokens: &Tokens,
    instances: &[Instance],
    selected: Option<&str>,
    hovered: Option<&str>,
    user: &ActiveUser,
    avatar: Option<&Arc<RenderImage>>,
    handlers: CompactHandlers,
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
    let icon_button = |tokens: &Tokens, icon: &'static str, handler: ClickHandler| {
        div()
            .id(icon)
            .flex()
            .items_center()
            .justify_center()
            .size(px(32.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(tokens.border)
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(tokens.bg_item_active)
                    .text_color(tokens.text_primary)
            })
            .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                handler(event, window, cx)
            })
            .child(
                svg()
                    .path(icon.to_string())
                    .size(px(16.0))
                    .text_color(tokens.text_secondary),
            )
            .into_any_element()
    };

    let list = div()
        .id("compact-instance-list")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(4.0))
        .px(px(6.0))
        .py(px(2.0))
        .overflow_y_scroll()
        .when(instances.is_empty(), |this| {
            this.child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .text_color(tokens.text_muted)
                    .child("—"),
            )
        })
        .children(instances.iter().map(|instance| {
            let is_selected = selected == Some(instance.uuid.as_str());
            let is_hovered = hovered == Some(instance.uuid.as_str());
            let select = handlers.on_select.clone();
            let hover = handlers.on_hover.clone();
            let context = handlers.on_context.clone();
            let uuid_select = instance.uuid.clone();
            let uuid_hover = instance.uuid.clone();
            let uuid_context = instance.uuid.clone();
            let bounds = Rc::new(RefCell::new(None::<Bounds<Pixels>>));
            let bounds_for_paint = bounds.clone();
            let bounds_for_hover = bounds;
            let icon = match instance.icon.as_ref() {
                Some(InstanceIcon::Asset(path)) => img(path.clone())
                    .object_fit(ObjectFit::Contain)
                    .size(px(32.0))
                    .into_any_element(),
                Some(InstanceIcon::File(path)) => img(path.clone())
                    .object_fit(ObjectFit::Contain)
                    .size(px(32.0))
                    .into_any_element(),
                None => svg()
                    .path("icons/brand/cubic.svg")
                    .size(px(32.0))
                    .text_color(tokens.text_primary)
                    .into_any_element(),
            };

            div()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .child(
                    div()
                        .id(instance.uuid.clone())
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(42.0))
                        .max_w(px(52.0))
                        .rounded(tokens.radius_lg)
                        .border_1()
                        .border_color(if is_selected {
                            tokens.accent
                        } else {
                            gpui::hsla(0.0, 0.0, 0.0, 0.0)
                        })
                        .when(is_selected, |this| this.bg(tokens.bg_item_active))
                        .when(is_hovered && !is_selected, |this| {
                            this.bg(tokens.surface_hover)
                        })
                        .cursor_pointer()
                        .child(
                            gpui::canvas(
                                move |bounds, _window, _cx| {
                                    *bounds_for_paint.borrow_mut() = Some(bounds);
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .top(px(0.0))
                            .left(px(0.0))
                            .size_full(),
                        )
                        .on_hover(move |hovered_now, window, cx| {
                            let bounds = *bounds_for_hover.borrow();
                            hover(Some(uuid_hover.clone()), *hovered_now, bounds, window, cx);
                        })
                        .on_click(move |_event, window, cx| {
                            select(uuid_select.clone(), window, cx);
                        })
                        .on_mouse_down(gpui::MouseButton::Right, move |event, window, cx| {
                            cx.stop_propagation();
                            context(
                                uuid_context.clone(),
                                f32::from(event.position.x),
                                f32::from(event.position.y),
                                window,
                                cx,
                            );
                        })
                        .child(icon)
                        .when(instance.pinned, |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .top(px(3.0))
                                    .right(px(3.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(16.0))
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
                        }),
                )
                .into_any_element()
        }));

    let tools = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.0))
        .py(px(8.0))
        .mx(px(8.0))
        .border_t_1()
        .border_color(tokens.border)
        .child(icon_button(
            tokens,
            "icons/nav/create.svg",
            handlers.on_create,
        ))
        .child(icon_button(
            tokens,
            "icons/nav/settings.svg",
            handlers.on_settings,
        ));

    let on_profile = handlers.on_profile;

    div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .h_full()
        .min_h(px(0.0))
        .pt(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .pb(px(10.0))
                .mb(px(6.0))
                .border_b_1()
                .border_color(tokens.border)
                .child(
                    svg()
                        .path("icons/brand/cubic.svg")
                        .size(px(20.0))
                        .text_color(tokens.text_secondary),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .child(list),
        )
        .child(tools)
        .child(
            div()
                .id("compact-user-profile")
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .py(px(8.0))
                .bg(tokens.bg_item_active)
                .cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover))
                .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    on_profile(window, cx);
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_card)
                        .overflow_hidden()
                        .child(avatar_element),
                ),
        )
        .into_any_element()
}
