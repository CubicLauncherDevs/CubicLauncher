use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
    Styled, StyledImage, Window, div, img, px, svg,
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

pub fn render(
    tokens: &Tokens,
    active_id: &str,
    on_select: Rc<dyn Fn(String, gpui::Point<gpui::Pixels>, &mut Window, &mut App)>,
    on_delete: Rc<dyn Fn(String, gpui::Point<gpui::Pixels>, &mut Window, &mut App)>,
) -> AnyElement {
    let mut root = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w_full()
        .min_w(px(0.0));

    let hover_bg = tokens.surface_hover;
    let hover_text = tokens.accent;
    let accent_alpha = tokens.accent_rgb.with_alpha(0.3);
    root = root.child(
        div().flex().gap(px(6.0)).child(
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
                .border_color(accent_alpha)
                .bg(tokens.accent_rgb.with_alpha(0.08))
                .text_size(px(11.2))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(tokens.accent)
                .cursor_pointer()
                .hover(move |style| {
                    style
                        .bg(tokens.accent_rgb.with_alpha(0.15))
                        .border_color(tokens.accent)
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
            let row = div()
                .id(gpui::SharedString::from(format!("theme-row-{id}")))
                .flex()
                .items_center()
                .gap(px(10.0))
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(tokens.radius_sm)
                .bg(if active {
                    tokens.surface_active
                } else {
                    gpui::hsla(0.0, 0.0, 0.0, 0.0)
                })
                .when(active, |this| this.border_1().border_color(tokens.accent))
                .cursor_pointer()
                .hover(move |style| {
                    if active {
                        style
                    } else {
                        style.bg(hover_bg).text_color(hover_text)
                    }
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    cx.stop_propagation();
                    handler(click_id.clone(), event.position, window, cx);
                })
                .child(if let Some(icon) = preview_icon {
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(24.0))
                        .h(px(24.0))
                        .flex_shrink_0()
                        .child(
                            img(crate::components::image_source_for_path(&icon))
                                .size(px(22.0))
                                .object_fit(ObjectFit::Contain),
                        )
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
                                .font(tokens.font(gpui::FontWeight(600.0)))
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
                            .gap(px(6.0))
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
                                this.child(
                                    div()
                                        .id(gpui::SharedString::from(format!(
                                            "theme-delete-{id}"
                                        )))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .p(px(4.0))
                                        .rounded(tokens.radius_sm)
                                        .cursor_pointer()
                                        .text_color(tokens.text_tertiary)
                                        .hover(move |style| {
                                            style
                                                .bg(tokens.surface_hover)
                                                .text_color(tokens.error)
                                        })
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            move |event, window, cx| {
                                                cx.stop_propagation();
                                                delete_handler(
                                                    delete_id.clone(),
                                                    event.position,
                                                    window,
                                                    cx,
                                                );
                                            },
                                        )
                                        .child(
                                            svg()
                                                .path("icons/ui/trash.svg")
                                                .size(px(14.0))
                                                .text_color(tokens.text_tertiary),
                                        ),
                                )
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
                        .text_size(px(10.4))
                        .font(tokens.font(gpui::FontWeight::BOLD))
                        .text_color(tokens.text_secondary)
                        .child(author),
                )
                .children(rows),
        );
    }
    root.into_any_element()
}
