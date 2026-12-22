use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, IntoElement, ParentElement, RenderImage, Styled, Window, div, px};

use super::catalog::{catalog_card, over_window};
use super::spinner;
use crate::callbacks::*;
use crate::components::{Modal, PixelsOrPercent};
use crate::services::i18n;
use crate::services::profile::ProfileCape;
use crate::theme::Tokens;

pub struct AccountCapesProps<'a> {
    pub tokens: &'a Tokens,
    pub capes: &'a [ProfileCape],
    pub active_cape_id: Option<&'a str>,
    pub images: &'a HashMap<String, Option<Arc<RenderImage>>>,
    pub loading: bool,
    pub on_pick: Callback1<String>,
    pub on_close: Callback,
}

/// Catálogo de las capas que Mojang le dio a la cuenta: una premium no admite otras.
pub fn render_account_capes(props: AccountCapesProps<'_>, window: &Window) -> AnyElement {
    let tokens = props.tokens;
    let on_close = props.on_close;
    let modal = Modal::new("account-capes-modal")
        .title(i18n::t("userMenu.skinCape.catalog.capesTitle"))
        .width(PixelsOrPercent::Pixels(px(620.0)))
        .scroll_body(true)
        .on_close(move |window, cx| on_close(window, cx));
    let notice = |child: AnyElement| {
        div()
            .flex()
            .justify_center()
            .w_full()
            .py(px(32.0))
            .text_size(px(11.2))
            .text_color(tokens.text_muted)
            .child(child)
    };
    let body = div().flex().flex_col().gap(px(12.0)).w_full().child(
        div()
            .text_size(px(10.5))
            .text_color(tokens.text_secondary)
            .child(i18n::t("userMenu.skinCape.accountCapes")),
    );
    let body = if props.capes.is_empty() && props.loading {
        body.child(notice(spinner(tokens.text_secondary, 22.0)))
    } else if props.capes.is_empty() {
        body.child(notice(
            div()
                .child(i18n::t("userMenu.skinCape.noCapes"))
                .into_any_element(),
        ))
    } else {
        body.child(div().grid().grid_cols(4).gap(px(10.0)).w_full().children(
            props.capes.iter().map(|cape| {
                let active = props.active_cape_id == Some(cape.id.as_str());
                let on_pick = props.on_pick.clone();
                let cape_id = cape.id.clone();
                catalog_card(
                    tokens,
                    &cape.id,
                    props.images.get(&cape.id),
                    &cape.alias,
                    active.then(|| i18n::t("userMenu.skinCape.active")),
                    active,
                    Rc::new(move |window, cx| on_pick(cape_id.clone(), window, cx)),
                )
            }),
        ))
    };
    over_window(
        window.viewport_size(),
        modal.render(tokens, body, None, None),
    )
    .into_any_element()
}
