use gpui::{AnyElement, App, Bounds, ParentElement, Pixels, Styled, Window, div, px};

use crate::components::{Tooltip, TooltipPlacement};
use crate::services::i18n;
use crate::services::instances::Instance;
use crate::theme::Tokens;

pub fn render(
    tokens: &Tokens,
    instance: &Instance,
    bounds: Bounds<Pixels>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let version_label = i18n::t("instanceView.details.version");
    let loader_label = i18n::t("instanceView.details.loader");
    let content = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(13.12))
                .font(tokens.font(gpui::FontWeight::BOLD))
                .text_color(tokens.text_primary)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(instance.name.clone()),
        )
        .child(
            div()
                .text_size(px(11.52))
                .text_color(tokens.text_secondary)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(format!("{version_label}: {}", instance.version)),
        )
        .child(
            div()
                .text_size(px(11.52))
                .text_color(tokens.text_secondary)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(format!("{loader_label}: {}", instance.loader)),
        );

    Tooltip::element(
        format!("sidebar-instance-tooltip-{}", instance.uuid),
        content,
    )
    .open(true)
    .at(bounds.right(), bounds.top())
    .placement(TooltipPlacement::Right)
    .render(tokens, window, cx)
}
