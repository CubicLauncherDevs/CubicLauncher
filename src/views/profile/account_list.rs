use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ObjectFit, ParentElement, SharedString, Styled, StyledImage, div, img, px,
};

use super::{AccountRow, ProfileView, brand_image, svg_icon};

pub(super) const PROVIDERS: [&str; 5] = ["offline", "premium", "ely", "cubicAuth", "authinject"];

pub(super) fn provider_label(provider: &str) -> &'static str {
    match provider {
        "premium" => "Premium (Microsoft)",
        "offline" => "Offline",
        "ely" => "Ely.by",
        "cubicAuth" => "CubicAuth",
        "authinject" => "Authinject",
        _ => "Offline",
    }
}

fn provider_description(provider: &str) -> &'static str {
    match provider {
        "offline" => "Usá un nombre de jugador",
        "premium" => "Iniciá sesión con Microsoft",
        "ely" => "Conectá tu cuenta Ely.by",
        "cubicAuth" => "auth.cubiclauncher.org",
        "authinject" => "Usá un servidor personalizado",
        _ => "",
    }
}

pub(super) fn server_preset(provider: &str) -> &'static str {
    match provider {
        "ely" => "https://account.ely.by/api/authlib-injector",
        "cubicAuth" => "https://auth.cubiclauncher.org",
        _ => "",
    }
}

pub(super) fn render_add_card(view: &ProfileView, cx: &mut Context<ProfileView>) -> AnyElement {
    let tokens = &view.tokens;
    let mut options = Vec::new();
    for provider in PROVIDERS {
        let icon: AnyElement = match provider {
            "premium" => brand_image("icons/brand/microsoft.svg", 22.0),
            "cubicAuth" => brand_image("icons/brand/cubic.svg", 24.0),
            "ely" => div()
                .text_size(px(17.5))
                .font(tokens.font(FontWeight(800.0)))
                .text_color(tokens.accent)
                .child("E")
                .into_any_element(),
            "offline" => svg_icon("icons/ui/user.svg", 22.0, tokens.accent),
            _ => svg_icon("icons/instance/servers.svg", 22.0, tokens.accent),
        };
        let icon_wrap = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(32.0))
            .flex_shrink_0()
            .rounded(tokens.radius_sm)
            .bg(tokens.surface_selected)
            .child(icon);
        let name = div()
            .text_size(px(11.2))
            .font(tokens.font(FontWeight(650.0)))
            .line_height(px(15.68))
            .text_color(tokens.text_primary)
            .child(provider_label(provider));
        let description = div()
            .text_size(px(9.8))
            .line_height(px(14.7))
            .text_color(tokens.text_secondary)
            .child(provider_description(provider));
        let custom = provider == "authinject";
        let option_id = SharedString::from(format!("profile-provider-{provider}"));
        let option = div()
            .id(option_id)
            .min_w(px(0.0))
            .p(px(12.0))
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .bg(tokens.bg_input)
            .text_color(tokens.text_primary)
            .cursor_pointer()
            .hover(|style| style.bg(tokens.surface_hover).border_color(tokens.accent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_setup(provider, window, cx);
                }),
            );
        let option = if custom {
            option
                .col_span(2)
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(icon_wrap)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(name)
                        .child(description),
                )
        } else {
            option
                .flex()
                .flex_col()
                .items_start()
                .gap(px(6.0))
                .child(icon_wrap)
                .child(name)
                .child(description)
        };
        options.push(option.into_any_element());
    }

    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .min_w(px(0.0))
        .p(px(16.0))
        .bg(tokens.bg_card)
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .mb(px(14.0))
                .child(
                    div()
                        .text_size(px(12.6))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .child("Agregar cuenta"),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .line_height(px(15.75))
                        .text_color(tokens.text_secondary)
                        .child("Elegí cómo querés iniciar sesión."),
                ),
        )
        .child(div().grid().grid_cols(2).gap(px(8.0)).children(options))
        .into_any_element()
}

pub(super) fn render_account_item(
    view: &ProfileView,
    index: usize,
    row: &AccountRow,
    selected: bool,
    active: bool,
    cx: &mut Context<ProfileView>,
) -> AnyElement {
    let tokens = &view.tokens;
    let avatar: AnyElement = if row.user_type == "Cracked" {
        img("images/offline-avatar.png")
            .size_full()
            .object_fit(ObjectFit::Fill)
            .into_any_element()
    } else if let Some(image) = row.avatar.clone() {
        img(image)
            .size_full()
            .object_fit(ObjectFit::Fill)
            .into_any_element()
    } else {
        img("icons/brand/cubic.svg")
            .size_full()
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    };

    let item = div()
        .id(SharedString::from(format!("profile-account-{index}")))
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(12.0))
        .py(px(10.0))
        .border_1()
        .border_color(if selected {
            tokens.accent
        } else {
            tokens.border
        })
        .rounded(tokens.radius_sm)
        .bg(if selected {
            tokens.bg_item_active
        } else {
            tokens.bg_card
        })
        .cursor_pointer()
        .when(!selected, |this| {
            this.hover(|style| style.bg(tokens.surface_hover).border_color(tokens.border))
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.selected_idx = index;
                this.editing_idx = None;
                this.removing_uuid = None;
                this.editing_name.clear();
                this.sync_skin_uuid(cx);
                cx.notify();
            }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(px(40.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_card)
                .overflow_hidden()
                .child(avatar),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(12.6))
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(tokens.text_primary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(row.username.clone()),
                )
                .child(
                    div()
                        .text_size(px(9.1))
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(tokens.text_secondary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(row.type_label.to_uppercase()),
                ),
        );

    let item = if active {
        item.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .px(px(8.0))
                .py(px(3.0))
                .rounded_full()
                .bg(tokens.accent)
                .text_size(px(8.4))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.accent_text)
                .child(crate::services::i18n::t("userMenu.active").to_uppercase()),
        )
    } else {
        item
    };
    item.into_any_element()
}
