use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, ElementId, Entity, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    TimedTransformation, Transformation, div, img, px, svg,
};

use crate::callbacks::*;
use crate::components::input::TextInput;
use crate::components::select::Select;
use crate::services::curseforge::{CurseForgeFile, CurseForgeProject};
use crate::services::i18n;
use crate::theme::Tokens;

pub struct CurseForgePanelState<'a> {
    pub query: &'a Entity<TextInput>,
    pub version_select: &'a Entity<Select>,
    pub custom_name: &'a Entity<TextInput>,
    pub needs_custom_name: bool,
    pub custom_name_valid: bool,
    pub custom_name_error: Option<&'a str>,
    pub description: Option<&'a str>,
    pub description_loading: bool,
    pub description_images:
        &'a std::collections::HashMap<String, std::sync::Arc<gpui::RenderImage>>,
    pub results: &'a [CurseForgeProject],
    pub selected_project: Option<&'a str>,
    pub versions: &'a [CurseForgeFile],
    pub selected_version: Option<&'a str>,
    pub loading: bool,
    pub versions_loading: bool,
    pub busy: bool,
    pub error: Option<&'a str>,
}

pub struct CurseForgePanelHandlers {
    pub on_search: Callback,
    pub on_select_project: Callback1<String>,
    pub on_select_version: Callback1<String>,
    pub on_install: Callback,
    pub on_confirm_custom_name: Callback,
    pub on_cancel_custom_name: Callback,
    /// Clears the selected project so the results list is shown again.
    pub on_back: Callback,
}

fn format_downloads(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

fn spinner(color: gpui::Hsla) -> AnyElement {
    svg()
        .path("icons/ui/loader.svg")
        .size(px(13.0))
        .text_color(color)
        .with_timed_transformation(TimedTransformation::rotation(
            Duration::from_millis(700),
            Transformation::default(),
        ))
        .into_any_element()
}

fn primary_button(tokens: &Tokens, id: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(tokens.button_padding_x)
        .py(px(6.0))
        .rounded(tokens.radius_sm)
        .bg(tokens.accent)
        .text_size(px(11.5))
        .font(tokens.font(gpui::FontWeight(600.0)))
        .text_color(tokens.accent_text)
}

fn error_banner(tokens: &Tokens, error: &str) -> AnyElement {
    div()
        .p(px(8.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.error_rgb.with_alpha(0.2))
        .bg(tokens.error_rgb.with_alpha(0.1))
        .text_size(px(11.5))
        .text_color(tokens.error)
        .child(error.to_string())
        .into_any_element()
}

fn panel_icon(
    tokens: &Tokens,
    project: Option<&CurseForgeProject>,
    size: f32,
    icon_size: f32,
) -> AnyElement {
    let mut wrap = div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .text_color(tokens.text_muted)
        .child(
            svg()
                .path("icons/instance/box.svg")
                .size(px(icon_size))
                .text_color(tokens.text_muted),
        );
    if let Some(image) = project.and_then(|project| project.icon_image.clone()) {
        wrap = wrap.child(
            img(image)
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .object_fit(ObjectFit::Cover)
                .bg(tokens.bg_card),
        );
    }
    wrap.into_any_element()
}

fn detail_view(
    tokens: &Tokens,
    state: &CurseForgePanelState,
    handlers: &CurseForgePanelHandlers,
    project: Option<&CurseForgeProject>,
    selected_id: &str,
) -> AnyElement {
    let back = handlers.on_back.clone();
    let install = if state.needs_custom_name {
        handlers.on_confirm_custom_name.clone()
    } else {
        handlers.on_install.clone()
    };
    let cancel_custom = handlers.on_cancel_custom_name.clone();
    let busy = state.busy;
    let can_install = state.selected_version.is_some()
        && !state.versions_loading
        && !busy
        && !state.versions.is_empty()
        && (!state.needs_custom_name || state.custom_name_valid);

    let title = project
        .map(|project| project.name.clone())
        .unwrap_or_else(|| selected_id.to_string());
    let summary = project
        .map(|project| project.summary.clone())
        .unwrap_or_default();
    let downloads = project.map(|project| project.downloads);

    let mut title_group = div()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .flex_1()
        .min_w(px(0.0))
        .child(
            div()
                .text_size(px(17.5))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary)
                .whitespace_normal()
                .child(title),
        );
    if !summary.is_empty() {
        title_group = title_group.child(
            div()
                .text_size(px(10.92))
                .text_color(tokens.text_secondary)
                .line_height(px(14.8))
                .line_clamp(2)
                .child(summary),
        );
    }
    if let Some(downloads) = downloads {
        title_group = title_group.child(
            div()
                .text_size(px(9.8))
                .text_color(tokens.text_muted)
                .child(i18n::t_params(
                    "common.downloadsCount",
                    &[("count", &format_downloads(downloads))],
                )),
        );
    }

    let confirm_custom = handlers.on_confirm_custom_name.clone();
    let install_button = div()
        .id("curseforge-install-btn")
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .w_full()
        .h_full()
        .px(px(8.0))
        .py(px(8.0))
        .text_size(px(10.5))
        .font(tokens.font(gpui::FontWeight(600.0)))
        .text_color(tokens.text_secondary)
        .when(can_install, |this| {
            this.cursor_pointer().hover(|style| {
                style
                    .bg(tokens.surface_selected)
                    .text_color(tokens.text_primary)
            })
        })
        .when(!can_install, |this| this.opacity(0.4).cursor_not_allowed())
        .when(busy, |this| this.child(spinner(tokens.text_secondary)))
        .when(!busy, |this| {
            this.child(
                svg()
                    .path("icons/ui/download.svg")
                    .size(px(16.0))
                    .text_color(tokens.text_secondary),
            )
            .child("Instalar")
        })
        .when(can_install, move |this| {
            let handler = install.clone();
            this.on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(window, cx);
            })
        });

    let install_left = if state.needs_custom_name {
        let enter_confirm = confirm_custom.clone();
        div()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.0))
            .flex_1()
            .min_w(px(0.0))
            .p(px(8.0))
            .child(
                div()
                    .text_size(px(8.4))
                    .font(tokens.font(gpui::FontWeight(600.0)))
                    .text_color(tokens.text_muted)
                    .child(i18n::t("createInstance.nameLabel").to_uppercase()),
            )
            .child(
                div()
                    .on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "enter" && can_install {
                            cx.stop_propagation();
                            enter_confirm(window, cx);
                        }
                    })
                    .child(state.custom_name.clone()),
            )
            .when_some(state.custom_name_error, |this, error| {
                this.child(
                    div()
                        .text_size(px(9.8))
                        .text_color(tokens.error)
                        .child(error.to_string()),
                )
            })
    } else {
        div()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(4.0))
            .flex_1()
            .min_w(px(0.0))
            .p(px(8.0))
            .child(
                div()
                    .text_size(px(8.4))
                    .font(tokens.font(gpui::FontWeight(600.0)))
                    .text_color(tokens.text_muted)
                    .child(i18n::t("createInstance.versionLabel").to_uppercase()),
            )
            .child(state.version_select.clone())
    };
    let install_action = if state.needs_custom_name {
        let cancel_button = div()
            .id("curseforge-cancel-custom-name")
            .flex()
            .items_center()
            .justify_center()
            .w(px(42.0))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(tokens.border)
            .cursor_pointer()
            .hover(|style| style.bg(tokens.surface_selected))
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                cancel_custom(window, cx);
            })
            .child(
                svg()
                    .path("icons/ui/close.svg")
                    .size(px(14.0))
                    .text_color(tokens.text_secondary),
            );
        div()
            .flex()
            .items_stretch()
            .flex_shrink_0()
            .w(px(138.0))
            .border_l_1()
            .border_color(tokens.border)
            .child(cancel_button)
            .child(div().flex().flex_1().min_w(px(0.0)).child(install_button))
    } else {
        div()
            .flex()
            .flex_shrink_0()
            .w(px(96.0))
            .border_l_1()
            .border_color(tokens.border)
            .child(install_button)
    };
    let install_card = div()
        .flex()
        .flex_col()
        .w_full()
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_stretch()
                .w_full()
                .child(install_left)
                .child(install_action),
        )
        .with_animation(
            ElementId::Name(SharedString::from(format!(
                "curseforge-install-card-{}",
                state.needs_custom_name
            ))),
            Animation::new(Duration::from_millis(150)),
            |this, progress| this.opacity(progress),
        );
    title_group = title_group.child(install_card);

    let back_button = div()
        .id("curseforge-back-btn")
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
        .text_size(px(10.5))
        .text_color(tokens.text_secondary)
        .cursor_pointer()
        .hover(|style| {
            style
                .border_color(tokens.text_secondary)
                .text_color(tokens.text_primary)
        })
        .when(busy, |this| this.opacity(0.4).cursor_not_allowed())
        .when(!busy, move |this| {
            this.on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                back(window, cx);
            })
        })
        .child(
            svg()
                .path("icons/ui/chevron-left.svg")
                .size(px(16.0))
                .text_color(tokens.text_secondary),
        )
        .child("Volver");

    let separator = div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .w_full()
        .child(div().w(px(20.0)).h(px(1.0)).bg(tokens.border))
        .child(
            div()
                .text_size(px(10.5))
                .text_color(tokens.text_muted)
                .child("Detalles"),
        )
        .child(div().flex_1().h(px(1.0)).bg(tokens.border));

    let description = if state.description_loading {
        div()
            .text_size(px(11.0))
            .text_color(tokens.text_muted)
            .child(i18n::t("createInstance.loadingDescription"))
            .into_any_element()
    } else if let Some(body) = state.description.filter(|body| !body.trim().is_empty()) {
        crate::components::markdown::render_markdown_with_images(
            tokens,
            body,
            state.description_images,
        )
    } else {
        div().into_any_element()
    };

    div()
        .id("curseforge-detail-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(14.0))
        .w_full()
        .min_w(px(0.0))
        .overflow_y_scroll()
        .pr(px(4.0))
        .child(back_button)
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(18.0))
                .child(panel_icon(tokens, project, 112.0, 40.0))
                .child(title_group),
        )
        .child(separator)
        .child(description)
        .into_any_element()
}

pub fn render(
    tokens: &Tokens,
    state: &CurseForgePanelState,
    handlers: &CurseForgePanelHandlers,
) -> AnyElement {
    let mut panel = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .w_full();

    if let Some(selected_id) = state.selected_project {
        let project = state
            .results
            .iter()
            .find(|project| project.id == selected_id);
        if let Some(error) = state.error {
            panel = panel.child(error_banner(tokens, error));
        }
        return panel
            .child(detail_view(tokens, state, handlers, project, selected_id))
            .into_any_element();
    }

    let search = handlers.on_search.clone();
    panel = panel.child(
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(8.0))
            .child(div().flex_1().min_w(px(0.0)).child(state.query.clone()))
            .child(
                primary_button(tokens, "curseforge-search-btn")
                    .cursor_pointer()
                    .hover(|style| style.bg(tokens.accent_hover))
                    .when(state.loading, |this| this.opacity(0.5).cursor_not_allowed())
                    .when(!state.loading, |this| {
                        this.on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            search(window, cx);
                        })
                    })
                    .when(state.loading, |this| {
                        this.child(spinner(tokens.accent_text))
                            .child(i18n::t("createInstance.searching"))
                    })
                    .when(!state.loading, |this| {
                        this.child(
                            svg()
                                .path("icons/ui/search.svg")
                                .size(px(13.0))
                                .text_color(tokens.accent_text),
                        )
                        .child("Buscar")
                    }),
            ),
    );

    if let Some(error) = state.error {
        panel = panel.child(error_banner(tokens, error));
    }

    let mut results_panel = div()
        .id("curseforge-results")
        .flex()
        .flex_col()
        .gap(px(6.0))
        .w_full()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .pr(px(4.0));

    if state.loading && state.results.is_empty() {
        results_panel = results_panel.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .w_full()
                .py(px(40.0))
                .text_size(px(11.5))
                .text_color(tokens.text_muted)
                .child(spinner(tokens.text_muted))
                .child("Buscando modpacks..."),
        );
    } else if state.results.is_empty() {
        results_panel = results_panel.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .py(px(40.0))
                .px(px(16.0))
                .text_size(px(11.5))
                .text_color(tokens.text_muted)
                .child("No se encontraron modpacks"),
        );
    } else {
        let results = state.results.iter().map(|project| {
            let handler = handlers.on_select_project.clone();
            let id = project.id.clone();
            let logo = match project.icon_image.clone() {
                Some(image) => img(image)
                    .object_fit(ObjectFit::Cover)
                    .size(px(38.0))
                    .rounded(tokens.radius_sm)
                    .into_any_element(),
                None => div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(38.0))
                    .rounded(tokens.radius_sm)
                    .bg(tokens.bg_input)
                    .text_size(px(14.0))
                    .font(tokens.font(gpui::FontWeight(700.0)))
                    .text_color(tokens.text_muted)
                    .child(
                        project
                            .name
                            .chars()
                            .next()
                            .unwrap_or('?')
                            .to_uppercase()
                            .to_string(),
                    )
                    .into_any_element(),
            };
            div()
                .id(gpui::SharedString::from(format!(
                    "curseforge-project-{}",
                    project.id
                )))
                .flex()
                .items_center()
                .gap(px(10.0))
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_input)
                .cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover))
                .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    handler(id.clone(), window, cx);
                })
                .child(div().flex_shrink_0().child(logo))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font(tokens.font(gpui::FontWeight(600.0)))
                                .text_color(tokens.text_primary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(project.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(tokens.text_secondary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(project.summary.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .text_size(px(10.5))
                                .text_color(tokens.text_muted)
                                .child(
                                    svg()
                                        .path("icons/ui/download.svg")
                                        .size(px(11.0))
                                        .text_color(tokens.text_muted),
                                )
                                .child(i18n::t_params(
                                    "common.downloadsCount",
                                    &[("count", &format_downloads(project.downloads))],
                                )),
                        ),
                )
                .into_any_element()
        });
        results_panel = results_panel.children(results);
    }

    panel.child(results_panel).into_any_element()
}
