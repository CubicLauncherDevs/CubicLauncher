use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Hsla, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
    SharedString, Styled, StyledImage, Window, div, img, px, svg,
};

use crate::services::i18n;
use crate::services::tasks;
use crate::services::theme::{self, ThemeInfo};
use crate::theme::Tokens;

fn open_url(url: &'static str) {
    tasks::spawn_blocking(move || {
        if let Err(error) = open::that_detached(url) {
            eprintln!("No se pudo abrir {url}: {error}");
        }
    });
}

fn theme_name(info: &ThemeInfo) -> String {
    if info.builtin {
        let key = format!("themes.builtin.{}", info.id);
        let label = i18n::t(&key);
        if label == key {
            info.name.clone()
        } else {
            label
        }
    } else {
        info.name.clone()
    }
}

fn icon_button(
    tokens: &Tokens,
    id: SharedString,
    group: SharedString,
    icon: &'static str,
    hover_color: Hsla,
    hover_bg: Hsla,
    on_click: Rc<dyn Fn(gpui::Point<gpui::Pixels>, &mut Window, &mut App)>,
) -> AnyElement {
    let icon_group = group.clone();
    div()
        .id(id)
        .group(group)
        .flex()
        .items_center()
        .justify_center()
        .p(px(4.0))
        .rounded(tokens.radius_sm)
        .cursor_pointer()
        .text_color(tokens.text_muted)
        .hover(move |style| style.bg(hover_bg).text_color(hover_color))
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            cx.stop_propagation();
            on_click(event.position, window, cx);
        })
        .child(
            svg()
                .path(icon)
                .size(px(14.0))
                .text_color(tokens.text_muted)
                .group_hover(icon_group, move |style| style.text_color(hover_color)),
        )
        .into_any_element()
}

pub fn render(
    tokens: &Tokens,
    active_id: &str,
    on_select: Rc<dyn Fn(String, gpui::Point<gpui::Pixels>, &mut Window, &mut App)>,
    on_delete: Rc<dyn Fn(String, gpui::Point<gpui::Pixels>, &mut Window, &mut App)>,
    on_import: Rc<dyn Fn(&mut Window, &mut App)>,
    on_export: Rc<dyn Fn(String, &mut Window, &mut App)>,
) -> AnyElement {
    let transparent = gpui::hsla(0.0, 0.0, 0.0, 0.0);
    let mut root = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w_full()
        .min_w(px(0.0));

    let import_handler = on_import.clone();
    root = root.child(
        div()
            .flex()
            .gap(px(4.0))
            .child(
                div()
                    .id("themes-import")
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_dashed()
                    .border_color(tokens.border)
                    .bg(tokens.surface_hover)
                    .text_size(px(11.2))
                    .font(tokens.font(tokens.font_weight_medium))
                    .text_color(tokens.text_primary)
                    .cursor_pointer()
                    .hover(move |style| {
                        style
                            .bg(tokens.surface_active)
                            .border_color(tokens.accent)
                            .text_color(tokens.accent)
                    })
                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        import_handler(window, cx);
                    })
                    .child(i18n::t("settings.launcher.themesImport")),
            )
            .child(
                div()
                    .id("themes-browse")
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(tokens.accent_rgb.with_alpha(0.3))
                    .bg(tokens.accent_rgb.with_alpha(0.08))
                    .text_size(px(11.2))
                    .font(tokens.font(tokens.font_weight_medium))
                    .text_color(tokens.accent)
                    .cursor_pointer()
                    .hover(move |style| {
                        style
                            .bg(tokens.accent_rgb.with_alpha(0.15))
                            .border_color(tokens.accent)
                    })
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                        open_url("https://www.cubiclauncher.org/themes");
                    })
                    .child(i18n::t("settings.launcher.themesBrowse"))
                    .child(
                        svg()
                            .path("icons/instance/external-link.svg")
                            .size(px(14.0))
                            .text_color(tokens.accent),
                    ),
            ),
    );

    let themes = theme::list_themes();
    let mut groups: Vec<(String, Vec<ThemeInfo>)> = Vec::new();
    for info in themes.iter().cloned() {
        let author = if info.author.trim().is_empty() {
            i18n::t("settings.launcher.themesUnknownAuthor")
        } else {
            info.author.clone()
        };
        if let Some((_, list)) = groups.iter_mut().find(|(name, _)| name == &author) {
            list.push(info);
        } else {
            groups.push((author, vec![info]));
        }
    }

    for (author, entries) in groups {
        let rows = entries.into_iter().map(|info| {
            let active = info.id == active_id || info.id.strip_prefix("user:") == Some(active_id);
            let id = info.id.clone();
            let click_id = info.id.clone();
            let handler = on_select.clone();
            let delete_handler = on_delete.clone();
            let delete_id = info.id.clone();
            let export_handler = on_export.clone();
            let export_id = info.id.clone();
            let deletable = !info.builtin;
            let bg_bar = info.bg;
            let accent_bar = info.accent;
            let text_bar = info.text;
            let preview_icon = info.icon.clone();
            let meta = if info.version.is_empty() {
                info.author.clone()
            } else {
                format!("{} v{}", info.author, info.version)
            };
            let row_bg = if active {
                tokens.surface_active
            } else {
                transparent
            };
            let row_border = if active { tokens.accent } else { transparent };
            let hover_bg = tokens.surface_hover;
            let row = div()
                .id(SharedString::from(format!("theme-row-{id}")))
                .flex()
                .items_center()
                .gap(px(10.0))
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(row_border)
                .bg(row_bg)
                .cursor_pointer()
                .hover(move |style| if active { style } else { style.bg(hover_bg) })
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    cx.stop_propagation();
                    handler(click_id.clone(), event.position, window, cx);
                })
                .child(if let Some(icon) = preview_icon {
                    img(crate::components::image_source_for_path(&icon))
                        .size(px(28.0))
                        .flex_shrink_0()
                        .rounded(tokens.radius_sm)
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .w(px(20.0))
                        .flex_shrink_0()
                        .child(div().h(px(6.0)).rounded(px(2.0)).bg(bg_bar))
                        .child(div().h(px(6.0)).rounded(px(2.0)).bg(accent_bar))
                        .child(div().h(px(6.0)).rounded(px(2.0)).bg(text_bar))
                        .into_any_element()
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            div()
                                .text_size(px(13.6))
                                .font(tokens.font(tokens.font_weight_medium))
                                .text_color(tokens.text_primary)
                                .child(theme_name(&info)),
                        )
                        .child(
                            div()
                                .text_size(px(11.2))
                                .text_color(tokens.text_tertiary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(meta),
                        ),
                )
                .when(active || deletable, |this| {
                    this.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .flex_shrink_0()
                            .when(active, |this| {
                                this.child(
                                    svg()
                                        .path("icons/ui/check.svg")
                                        .size(px(14.0))
                                        .text_color(tokens.accent),
                                )
                            })
                            .when(deletable, |this| {
                                this.child(icon_button(
                                    tokens,
                                    SharedString::from(format!("theme-export-{id}")),
                                    SharedString::from(format!("theme-export-group-{id}")),
                                    "icons/ui/download.svg",
                                    tokens.text_primary,
                                    tokens.surface_hover,
                                    Rc::new(move |_position, window, cx| {
                                        export_handler(export_id.clone(), window, cx);
                                    }),
                                ))
                                .child(icon_button(
                                    tokens,
                                    SharedString::from(format!("theme-delete-{id}")),
                                    SharedString::from(format!("theme-delete-group-{id}")),
                                    "icons/ui/trash.svg",
                                    tokens.error,
                                    tokens.error_rgb.with_alpha(0.1),
                                    Rc::new(move |position, window, cx| {
                                        delete_handler(delete_id.clone(), position, window, cx);
                                    }),
                                ))
                            }),
                    )
                });
            row.into_any_element()
        });
        root = root.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .mb(px(4.0))
                        .text_size(px(10.4))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_secondary)
                        .child(author.to_uppercase()),
                )
                .children(rows),
        );
    }
    root.into_any_element()
}
