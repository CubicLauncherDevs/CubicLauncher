use std::rc::Rc;

use crate::components::select::Select;
use crate::theme::Tokens;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnimationExt, AnyElement, App, Entity, InteractiveElement, IntoElement, MouseButton, ObjectFit,
    ParentElement, SpringAnimation, SpringConfig, StatefulInteractiveElement, Styled, StyledImage,
    Window, div, img, px,
};

pub struct VersionSelectorState<'a> {
    pub tokens: &'a Tokens,
    pub loader: &'a str,
    pub mc_version: &'a str,
    pub loader_version: &'a str,
    pub mc_select: &'a Entity<Select>,
    pub loader_select: &'a Entity<Select>,
    pub loading: bool,
    pub compact: bool,
    pub source_error: Option<&'a str>,
    pub hovered_loader: Option<&'a str>,
}

pub struct VersionSelectorHandlers {
    pub on_select_loader: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_hover_loader: Rc<dyn Fn(String, bool, &mut Window, &mut App)>,
}

const LOADERS: [(&str, &str, &str); 6] = [
    ("vanilla", "Vanilla", "images/instances/vanilla.png"),
    ("fabric", "Fabric", "images/instances/fabric.png"),
    ("forge", "Forge", "images/instances/forge.png"),
    ("neoforge", "NeoForge", "images/instances/neoforged.png"),
    ("quilt", "Quilt", "images/instances/quilt.png"),
    ("optifine", "OptiFine", "images/instances/optifine.png"),
];

pub fn render_version_selector(
    state: VersionSelectorState,
    handlers: VersionSelectorHandlers,
) -> AnyElement {
    let tokens = state.tokens;
    let compact = state.compact;

    let loader_buttons = LOADERS
        .into_iter()
        .enumerate()
        .map(|(index, (id, label, logo))| {
            let selected = state.loader == id;
            let hovered = state.hovered_loader == Some(id);
            let handler = handlers.on_select_loader.clone();
            let hover_handler = handlers.on_hover_loader.clone();
            let hover_id = id.to_string();
            let is_first = index == 0;
            let is_last = index + 1 == LOADERS.len();
            let icon_size = if compact { 16.0 } else { 20.0 };

            let button = div()
                .id(gpui::SharedString::from(format!(
                    "instance-drawer-loader-{id}"
                )))
                .flex()
                .when(compact, |this| this.flex_shrink_0())
                .when(!compact, |this| this.flex_1().min_w(px(0.0)))
                .items_center()
                .justify_center()
                .when(!compact, |this| this.gap(px(8.0)))
                .when(compact, |this| this.px(px(8.0)).py(px(6.0)))
                .when(!compact, |this| this.px(px(8.0)).py(px(12.0)))
                .when(is_first, |this| {
                    this.rounded_tl(tokens.radius_sm)
                        .rounded_bl(tokens.radius_sm)
                })
                .when(is_last, |this| {
                    this.rounded_tr(tokens.radius_sm)
                        .rounded_br(tokens.radius_sm)
                })
                .border_1()
                .border_color(if selected {
                    tokens.accent
                } else {
                    tokens.border
                })
                .bg(if selected {
                    tokens.accent_rgb.with_alpha(0.1)
                } else {
                    tokens.accent_rgb.with_alpha(0.03)
                })
                .text_size(if compact { px(11.2) } else { px(12.8) })
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(if selected {
                    tokens.text_primary
                } else {
                    tokens.text_secondary
                })
                .cursor_pointer()
                .hover(move |style| {
                    if selected {
                        style
                    } else {
                        style
                            .bg(tokens.accent_rgb.with_alpha(0.06))
                            .text_color(tokens.text_primary)
                    }
                })
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    handler(id.to_string(), window, cx);
                })
                .on_hover(move |is_hovered, window, cx| {
                    hover_handler(hover_id.clone(), *is_hovered, window, cx);
                })
                .child(
                    img(logo)
                        .object_fit(ObjectFit::Contain)
                        .size(px(icon_size))
                        .flex_shrink_0(),
                )
                .when(!compact, |this| {
                    this.child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(label),
                    )
                })
                .when(compact, |this| {
                    this.child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .with_spring(
                                gpui::ElementId::Name(gpui::SharedString::from(format!(
                                    "instance-drawer-loader-label-{id}"
                                ))),
                                SpringAnimation::new(SpringConfig::new(200.0, 29.0, 1.0))
                                    .to(if hovered { 1.0 } else { 0.0 })
                                    .from(0.0),
                                move |this, progress| {
                                    let factor = progress.clamp(0.0, 1.0);
                                    this.max_w(px(120.0 * factor))
                                        .ml(px(4.0 * factor))
                                        .opacity(factor)
                                },
                            )
                            .child(label),
                    )
                });

            button.into_any_element()
        });

    let root = div()
        .flex()
        .flex_col()
        .gap(if compact { px(8.0) } else { px(16.0) })
        .w_full()
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .w_full()
                .when(compact, |this| this.justify_center())
                .children(loader_buttons),
        )
        .child(
            div()
                .flex()
                .w_full()
                .child(div().flex_1().min_w(px(0.0)).child(state.mc_select.clone()))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(state.loader_select.clone()),
                ),
        );

    let root = match state.source_error {
        Some(message) => root.child(
            div()
                .id("instance-drawer-version-error")
                .role(gpui::Role::Alert)
                .text_size(px(12.8))
                .text_color(tokens.error)
                .child(message.to_string()),
        ),
        None => root,
    };

    root.into_any_element()
}
