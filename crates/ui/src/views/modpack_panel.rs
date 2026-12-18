use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Styled, TimedTransformation,
    Transformation, Window, div, px, svg,
};

use crate::services::modpack::PackSummary;
use crate::theme::Tokens;

pub struct ModpackBarState<'a> {
    pub pack: Option<&'a PackSummary>,
    pub loading: bool,
    pub changing: bool,
    pub busy: bool,
    pub error: Option<&'a str>,
}

pub struct ModpackBarHandlers {
    pub on_toggle_lock: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_open_update: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_retry: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_restore_inventory: Rc<dyn Fn(&mut Window, &mut App)>,
}

fn spinner(tokens: &Tokens) -> AnyElement {
    svg()
        .path("icons/ui/loader.svg")
        .size(px(14.0))
        .text_color(tokens.accent)
        .with_timed_transformation(TimedTransformation::rotation(
            Duration::from_millis(700),
            Transformation::default(),
        ))
        .into_any_element()
}

fn chip_button(
    tokens: &Tokens,
    id: &'static str,
    icon: &'static str,
    warn: bool,
    disabled: bool,
    handler: Rc<dyn Fn(&mut Window, &mut App)>,
) -> AnyElement {
    let color = if warn {
        tokens.error
    } else {
        tokens.text_tertiary
    };
    let base = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(26.0))
        .flex_shrink_0()
        .rounded(px(6.0))
        .border_1()
        .border_color(if warn {
            tokens.error_rgb.with_alpha(0.35)
        } else {
            tokens.border
        })
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(tokens.bg_card)
                .border_color(tokens.text_tertiary)
                .text_color(tokens.text_primary)
        });
    let base = if disabled {
        base.opacity(0.5).cursor_not_allowed()
    } else {
        base.on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            handler(window, cx);
        })
    };
    base.child(svg().path(icon).size(px(14.0)).text_color(color))
        .into_any_element()
}

pub fn render_bar(
    tokens: &Tokens,
    state: &ModpackBarState,
    handlers: &ModpackBarHandlers,
) -> AnyElement {
    let mut root = div().flex().items_center().gap(px(6.0)).min_w(px(0.0));

    if state.loading {
        root = root.child(spinner(tokens));
    }

    if let Some(error) = state.error {
        root = root.child(
            div()
                .min_w(px(0.0))
                .max_w(px(220.0))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(px(11.2))
                .text_color(tokens.error)
                .child(error.to_string()),
        );
        root = root.child(chip_button(
            tokens,
            "modpack-retry",
            "icons/ui/refresh.svg",
            true,
            state.loading || state.changing,
            handlers.on_retry.clone(),
        ));
    }

    if let Some(pack) = state.pack {
        let chip = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .min_w(px(0.0))
            .max_w(px(180.0))
            .px(px(8.0))
            .py(px(3.0))
            .border_1()
            .border_color(tokens.border)
            .rounded(px(5.0))
            .bg(tokens.bg_card)
            .text_size(px(11.2))
            .font(tokens.font(tokens.font_weight_medium))
            .text_color(tokens.text_secondary)
            .child(
                svg()
                    .path("icons/instance/puzzle.svg")
                    .size(px(13.0))
                    .flex_shrink_0()
                    .text_color(tokens.text_secondary),
            )
            .child(
                div()
                    .min_w(px(0.0))
                    .text_color(tokens.text_primary)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(pack.name.clone()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .size(px(6.0))
                    .rounded_full()
                    .bg(if pack.locked {
                        tokens.accent
                    } else {
                        tokens.text_tertiary
                    }),
            );
        root = root.child(chip);

        let disabled = state.busy || state.changing || state.loading;
        let lock_icon = if pack.locked {
            "icons/ui/lock.svg"
        } else {
            "icons/ui/unlock.svg"
        };
        root = root.child(chip_button(
            tokens,
            "modpack-toggle-lock",
            lock_icon,
            false,
            disabled,
            handlers.on_toggle_lock.clone(),
        ));
        root = root.child(chip_button(
            tokens,
            "modpack-open-update",
            "icons/ui/refresh.svg",
            false,
            disabled,
            handlers.on_open_update.clone(),
        ));
        if pack.needs_inventory {
            root = root.child(chip_button(
                tokens,
                "modpack-restore-inventory",
                "icons/ui/download.svg",
                true,
                disabled,
                handlers.on_restore_inventory.clone(),
            ));
        }
    }

    root.into_any_element()
}
