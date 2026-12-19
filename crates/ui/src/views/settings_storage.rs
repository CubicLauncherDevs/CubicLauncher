use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnimationExt, AnyElement, App, Div, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, Stateful, Styled, Window, div, px, relative, svg,
};

use crate::services::i18n;
use crate::services::interface::density_spacing;
use crate::services::storage::{
    CacheInfo, DirUsage, InstancesDirInfo, MoveProgress, MoveResult, SharedDirInfo,
};
use crate::theme::Tokens;

#[derive(Default)]
pub struct StorageState {
    pub instances_loading: bool,
    pub instances_info: Option<InstancesDirInfo>,
    pub instances_moving: bool,
    pub instances_cancelling: bool,
    pub instances_error: String,
    pub instances_progress: Option<MoveProgress>,
    pub instances_result: Option<MoveResult>,
    pub shared_loading: bool,
    pub shared_info: Option<SharedDirInfo>,
    pub shared_busy: bool,
    pub shared_error: String,
    pub shared_result: String,
    pub cache_loading: bool,
    pub cache_info: Option<CacheInfo>,
    pub cache_busy: bool,
    pub cache_error: String,
    pub cache_result: String,
    pub copied_path: Option<String>,
    pub copy_token: u64,
    pub loaded: bool,
    pub instances_gen: u64,
    pub shared_gen: u64,
    pub cache_gen: u64,
    pub move_gen: u64,
}

pub struct StorageHandlers {
    pub on_copy: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_instances_pick: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_instances_reset: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_instances_cancel: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_shared_pick: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_shared_reset: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_shared_purge: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_cache_purge: Rc<dyn Fn(&mut Window, &mut App)>,
}

pub fn format_bytes(bytes: u64) -> String {
    let value = bytes as f64;
    let unit = ((value.max(1.0).log2() / 10.0).floor() as usize).min(4);
    let scaled = value / 1024f64.powi(unit as i32);
    let rounded = (scaled * 10.0).round() / 10.0;
    let number = if (rounded - rounded.round()).abs() < f64::EPSILON {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    };
    format!("{number} {}", ["B", "KiB", "MiB", "GiB", "TiB"][unit])
}

pub fn files_label(files: u64) -> String {
    i18n::t_params("settings.storage.files", &[("count", &files.to_string())])
}

pub fn usage_label(usage: DirUsage) -> String {
    if usage.files == 0 {
        i18n::t("settings.storage.empty")
    } else {
        format!(
            "{} · {}",
            format_bytes(usage.bytes),
            files_label(usage.files)
        )
    }
}

fn category_label(name: &str) -> String {
    let key = match name {
        "versions" => Some("versions"),
        "libraries" => Some("libraries"),
        "assets" => Some("assets"),
        "runtimes" => Some("runtimes"),
        "natives" => Some("natives"),
        "manifests" => Some("manifests"),
        "i18n" => Some("i18n"),
        "market-icons" => Some("marketIcons"),
        _ => None,
    };
    match key {
        Some(key) => i18n::t(&format!("settings.storage.categories.{key}")),
        None => {
            let mut chars = name.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

fn breakdown_color(tokens: &Tokens, index: usize) -> gpui::Hsla {
    match index % 6 {
        0 => tokens.accent,
        1 => tokens.info,
        2 => tokens.success,
        3 => tokens.warning,
        4 => tokens.error,
        _ => tokens.text_muted,
    }
}

pub fn render(tokens: &Tokens, state: &StorageState, handlers: &StorageHandlers) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .child(instances_group(tokens, state, handlers))
        .child(shared_group(tokens, state, handlers))
        .child(cache_group(tokens, state, handlers))
        .into_any_element()
}

fn storage_group(
    tokens: &Tokens,
    first: bool,
    last: bool,
    children: Vec<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(density_spacing(11.0))
        .pt(if first {
            px(2.0)
        } else {
            density_spacing(10.0)
        })
        .pb(if last { px(0.0) } else { density_spacing(10.0) })
        .when(!first, |this| this.border_t_1().border_color(tokens.border))
        .children(children)
        .into_any_element()
}

fn group_header(
    tokens: &Tokens,
    icon: &'static str,
    title: String,
    badge: Option<usize>,
    location: Option<(bool, String)>,
    hint: Option<String>,
) -> AnyElement {
    let mut title_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(7.0))
        .min_w(px(0.0))
        .child(
            svg()
                .path(icon)
                .size(px(15.0))
                .flex_shrink_0()
                .text_color(tokens.text_primary),
        )
        .child(
            div()
                .text_size(px(11.52))
                .line_height(px(15.0))
                .font(tokens.font(gpui::FontWeight::BOLD))
                .text_color(tokens.text_primary)
                .child(title),
        );
    if let Some(count) = badge {
        title_row = title_row.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .min_w(px(20.0))
                .px(px(6.0))
                .py(px(2.0))
                .rounded(tokens.radius_pill)
                .bg(tokens.surface_hover)
                .text_size(px(10.88))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(tokens.text_secondary)
                .child(count.to_string()),
        );
    }
    if let Some((custom, label)) = location {
        title_row = title_row.child(
            div()
                .text_size(px(10.4))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(if custom {
                    tokens.accent
                } else {
                    tokens.text_muted
                })
                .child(format!("· {label}")),
        );
    }
    let mut header = div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .min_w(px(0.0))
        .child(title_row);
    if let Some(hint) = hint {
        header = header.child(
            div()
                .text_size(px(12.8))
                .line_height(px(19.2))
                .text_color(tokens.text_secondary)
                .child(hint),
        );
    }
    header.into_any_element()
}

fn field_label(tokens: &Tokens, text: &str) -> AnyElement {
    div()
        .text_size(px(10.24))
        .font(tokens.font(gpui::FontWeight::BOLD))
        .text_color(tokens.text_muted)
        .child(text.to_string())
        .into_any_element()
}

fn copyable_path(
    tokens: &Tokens,
    id: &'static str,
    path: &str,
    copied: bool,
    on_copy: Rc<dyn Fn(String, &mut Window, &mut App)>,
) -> AnyElement {
    let path_owned = path.to_string();
    let text_color = if copied {
        tokens.accent
    } else {
        tokens.text_muted
    };
    let hover_bg = tokens.surface_hover;
    let hover_text = tokens.text_primary;
    div()
        .flex()
        .items_center()
        .gap(px(7.0))
        .min_w(px(0.0))
        .py(px(2.0))
        .child(
            svg()
                .path("icons/instance/folder.svg")
                .size(px(13.0))
                .flex_shrink_0()
                .text_color(tokens.text_muted),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .font(tokens.mono_font())
                .text_size(px(11.2))
                .line_height(px(15.0))
                .text_color(tokens.text_secondary)
                .child(path.to_string()),
        )
        .child(
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(5.0))
                .flex_shrink_0()
                .px(px(5.0))
                .py(px(3.0))
                .rounded(tokens.radius_sm)
                .text_size(px(10.56))
                .line_height(px(13.0))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(text_color)
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).text_color(hover_text))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    on_copy(path_owned.clone(), window, cx);
                })
                .child(
                    svg()
                        .path(if copied {
                            "icons/ui/check.svg"
                        } else {
                            "icons/ui/copy.svg"
                        })
                        .size(px(13.0))
                        .text_color(text_color),
                )
                .child(if copied {
                    i18n::t("settings.storage.copied")
                } else {
                    i18n::t("settings.storage.copyPath")
                }),
        )
        .into_any_element()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Primary,
    Secondary,
    Danger,
}

fn storage_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    label: String,
    icon: Option<&'static str>,
    kind: ButtonKind,
    disabled: bool,
    handler: Rc<dyn Fn(&mut Window, &mut App)>,
) -> Stateful<Div> {
    let text_color = match kind {
        ButtonKind::Primary => tokens.accent,
        ButtonKind::Secondary | ButtonKind::Danger => tokens.text_secondary,
    };
    let border_color = match kind {
        ButtonKind::Primary => tokens.accent_rgb.with_alpha(0.3),
        _ => tokens.border,
    };
    let hover_bg = match kind {
        ButtonKind::Primary => tokens.accent_rgb.with_alpha(0.08),
        ButtonKind::Danger => tokens.error_rgb.with_alpha(0.08),
        ButtonKind::Secondary => tokens.surface_hover,
    };
    let hover_border = match kind {
        ButtonKind::Primary => tokens.accent,
        ButtonKind::Danger => tokens.error_rgb.with_alpha(0.45),
        ButtonKind::Secondary => tokens.text_muted,
    };
    let hover_text = match kind {
        ButtonKind::Danger => tokens.error,
        _ => text_color,
    };

    let id: SharedString = id.into();
    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(7.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(border_color)
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
        .text_size(px(12.0))
        .line_height(px(15.0))
        .font(tokens.font(gpui::FontWeight(600.0)))
        .text_color(if disabled {
            text_color.opacity(tokens.disabled_opacity)
        } else {
            text_color
        });
    if let Some(icon) = icon {
        button = button.child(svg().path(icon).size(px(15.0)).flex_shrink_0().text_color(
            if disabled {
                text_color.opacity(tokens.disabled_opacity)
            } else {
                text_color
            },
        ));
    }
    button = button.child(
        div()
            .min_w(px(0.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(label),
    );
    if disabled {
        button.opacity(tokens.disabled_opacity).cursor_not_allowed()
    } else {
        let handler = handler;
        button
            .cursor_pointer()
            .hover(move |style| {
                style
                    .bg(hover_bg)
                    .border_color(hover_border)
                    .text_color(hover_text)
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(window, cx);
            })
    }
}

fn progress_bar(
    tokens: &Tokens,
    id: &'static str,
    fraction: Option<f32>,
    height: f32,
    radius: gpui::Pixels,
) -> AnyElement {
    let mut track = div()
        .relative()
        .w_full()
        .h(px(height))
        .overflow_hidden()
        .rounded(radius)
        .bg(tokens.bg_input);
    match fraction {
        Some(fraction) => {
            track = track.child(
                div()
                    .h_full()
                    .w(relative(fraction.clamp(0.0, 1.0)))
                    .rounded(radius)
                    .bg(tokens.accent),
            );
        }
        None => {
            track = track.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .h_full()
                    .w(relative(0.35))
                    .rounded(radius)
                    .bg(tokens.accent)
                    .with_animation(
                        id,
                        gpui::Animation::new(std::time::Duration::from_millis(1100))
                            .repeat_synced(),
                        |this, delta| {
                            let offset = -0.35 + delta.clamp(0.0, 1.0) * 1.35;
                            this.left(relative(offset))
                        },
                    ),
            );
        }
    }
    track.into_any_element()
}

fn status_message(
    _tokens: &Tokens,
    color: gpui::Hsla,
    icon: &'static str,
    text: String,
    failures: &[String],
) -> AnyElement {
    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .min_w(px(0.0))
        .child(text);
    if !failures.is_empty() {
        body = body.child(div().flex().flex_col().gap(px(2.0)).pl(px(16.0)).children(
            failures.iter().map(|failure| {
                div()
                    .text_size(px(10.88))
                    .text_color(color)
                    .child(format!("• {failure}"))
            }),
        ));
    }
    div()
        .flex()
        .items_start()
        .gap(px(7.0))
        .text_size(px(12.0))
        .line_height(px(17.4))
        .text_color(color)
        .child(
            svg()
                .path(icon)
                .size(px(15.0))
                .flex_shrink_0()
                .mt(px(1.0))
                .text_color(color),
        )
        .child(body)
        .into_any_element()
}

fn meta_line(tokens: &Tokens, usage: DirUsage) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap(px(4.0))
        .text_size(px(12.0))
        .text_color(tokens.text_secondary)
        .child(
            div()
                .font(tokens.font(gpui::FontWeight::BOLD))
                .text_color(tokens.text_primary)
                .child(format_bytes(usage.bytes)),
        )
        .child(
            div()
                .text_color(tokens.text_muted)
                .child(i18n::t("settings.storage.diskSpace")),
        )
        .child(div().text_color(tokens.text_muted).child("·"))
        .child(
            div()
                .text_color(tokens.text_muted)
                .child(files_label(usage.files)),
        )
        .into_any_element()
}

fn skeleton_block(tokens: &Tokens, height: f32, width: Option<f32>) -> AnyElement {
    let mut block = div()
        .h(px(height))
        .rounded(tokens.radius_sm)
        .bg(tokens.text_secondary.opacity(0.14));
    if let Some(width) = width {
        block = block.w(px(width));
    } else {
        block = block.w_full();
    }
    block.into_any_element()
}

fn skeleton_line(tokens: &Tokens, width: f32, height: f32) -> AnyElement {
    skeleton_block(tokens, height, Some(width))
}

fn skeleton_field(tokens: &Tokens, meta_width: f32) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(density_spacing(11.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(skeleton_line(tokens, 96.0, 10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .py(px(2.0))
                        .child(skeleton_block(tokens, 13.0, Some(13.0)))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(skeleton_block(tokens, 12.0, None)),
                        )
                        .child(skeleton_block(tokens, 22.0, Some(64.0))),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(skeleton_line(tokens, meta_width, 10.0)),
        )
        .into_any_element()
}

fn skeleton_pulse(id: &'static str, element: impl IntoElement) -> AnyElement {
    div()
        .child(element)
        .with_animation(
            id,
            gpui::Animation::new(std::time::Duration::from_millis(1100)).repeat_synced(),
            |this, delta| {
                let wave = (delta * std::f32::consts::PI * 2.0).sin() * 0.5 + 0.5;
                this.opacity(0.45 + 0.55 * wave)
            },
        )
        .into_any_element()
}

fn loading_spinner(tokens: &Tokens, id: &'static str) -> AnyElement {
    svg()
        .path("icons/ui/loader.svg")
        .size(px(13.0))
        .text_color(tokens.text_muted)
        .with_animation(
            id,
            gpui::Animation::new(std::time::Duration::from_millis(800)).repeat_synced(),
            |svg, delta| {
                svg.with_transformation(gpui::Transformation::rotate(gpui::percentage(delta)))
            },
        )
        .into_any_element()
}

fn instances_group(
    tokens: &Tokens,
    state: &StorageState,
    handlers: &StorageHandlers,
) -> AnyElement {
    if state.instances_loading && state.instances_info.is_none() {
        return storage_group(
            tokens,
            true,
            false,
            vec![
                group_header(
                    tokens,
                    "icons/instance/folder.svg",
                    i18n::t("settings.storage.instancesTitle"),
                    None,
                    None,
                    None,
                ),
                skeleton_pulse("storage-instances-skeleton", skeleton_field(tokens, 78.0)),
            ],
        );
    }
    let Some(info) = state.instances_info.as_ref() else {
        if !state.instances_error.is_empty() {
            return storage_group(
                tokens,
                true,
                false,
                vec![status_message(
                    tokens,
                    tokens.error,
                    "icons/ui/error.svg",
                    state.instances_error.clone(),
                    &[],
                )],
            );
        }
        return storage_group(tokens, true, false, vec![]);
    };

    let mut children = vec![group_header(
        tokens,
        "icons/instance/folder.svg",
        i18n::t("settings.storage.instancesTitle"),
        Some(info.instance_count),
        Some((
            !info.custom_dir.is_empty(),
            if info.custom_dir.is_empty() {
                i18n::t("settings.storage.defaultLocation")
            } else {
                i18n::t("settings.storage.customLocation")
            },
        )),
        Some(i18n::t("settings.storage.description")),
    )];
    children.push(
        div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .min_w(px(0.0))
            .child(copyable_path(
                tokens,
                "storage-copy-instances",
                &info.current_dir,
                state.copied_path.as_deref() == Some(info.current_dir.as_str()),
                handlers.on_copy.clone(),
            ))
            .into_any_element(),
    );

    if state.instances_moving {
        let mut progress_block = div().flex().flex_col().gap(px(8.0)).child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(10.0))
                .text_size(px(12.48))
                .text_color(tokens.text_primary)
                .child(div().font(tokens.font(gpui::FontWeight(600.0))).child(
                    match state.instances_progress.as_ref() {
                        Some(progress) => format!(
                            "{} · {}",
                            i18n::t_params(
                                "settings.storage.progress",
                                &[
                                    ("index", &progress.instance_index.to_string()),
                                    ("count", &progress.instance_count.to_string()),
                                ],
                            ),
                            progress.instance_name
                        ),
                        None => i18n::t("settings.storage.preparing"),
                    },
                ))
                .when_some(
                    state
                        .instances_progress
                        .as_ref()
                        .filter(|progress| progress.bytes_total > 0),
                    |this, progress| {
                        let percent =
                            ((progress.bytes_current as f32 / progress.bytes_total as f32) * 100.0)
                                .min(100.0)
                                .round() as i32;
                        this.child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(11.52))
                                .font(tokens.font(gpui::FontWeight::BOLD))
                                .text_color(tokens.accent)
                                .child(format!("{percent}%")),
                        )
                    },
                ),
        );
        if let Some(progress) = state.instances_progress.as_ref() {
            let strategy = if progress.strategy == "copy" {
                i18n::t("settings.storage.copyingFallback")
            } else {
                i18n::t("settings.storage.linking")
            };
            progress_block = progress_block.child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(4.0))
                    .text_size(px(10.88))
                    .text_color(tokens.text_muted)
                    .child(strategy.to_string())
                    .when(progress.bytes_total > 0, |this| {
                        this.child(format!(
                            "{} / {}",
                            format_bytes(progress.bytes_current),
                            format_bytes(progress.bytes_total)
                        ))
                    }),
            );
            let fraction = (progress.bytes_total > 0)
                .then(|| progress.bytes_current as f32 / progress.bytes_total as f32);
            progress_block = progress_block.child(progress_bar(
                tokens,
                "storage-move-indeterminate",
                fraction,
                5.0,
                tokens.radius_pill,
            ));
            if !progress.file.is_empty() {
                progress_block = progress_block.child(
                    div()
                        .font(tokens.mono_font())
                        .text_size(px(11.2))
                        .text_color(tokens.text_secondary)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(progress.file.clone()),
                );
            }
        } else {
            progress_block = progress_block.child(progress_bar(
                tokens,
                "storage-move-indeterminate",
                None,
                5.0,
                tokens.radius_pill,
            ));
        }
        let cancel = handlers.on_instances_cancel.clone();
        progress_block = progress_block.child(div().flex().justify_end().child(storage_button(
            tokens,
            "storage-instances-cancel",
            if state.instances_cancelling {
                i18n::t("settings.storage.cancelling")
            } else {
                i18n::t("common.cancel")
            },
            None,
            ButtonKind::Secondary,
            state.instances_cancelling,
            cancel,
        )));
        children.push(progress_block.into_any_element());
    } else if let Some(result) = state.instances_result.as_ref() {
        let failed = !result.failed.is_empty();
        children.push(status_message(
            tokens,
            if failed {
                tokens.warning
            } else {
                tokens.accent
            },
            if failed {
                "icons/ui/error.svg"
            } else {
                "icons/ui/check-circle.svg"
            },
            if failed {
                i18n::t_params(
                    "settings.storage.partial",
                    &[("failed", &result.failed.len().to_string())],
                )
            } else {
                i18n::t_params(
                    "settings.storage.done",
                    &[("count", &result.moved.to_string())],
                )
            },
            if failed { &result.failed } else { &[] },
        ));
    }

    if !state.instances_error.is_empty() {
        children.push(status_message(
            tokens,
            tokens.error,
            "icons/ui/error.svg",
            state.instances_error.clone(),
            &[],
        ));
    }

    let pick = handlers.on_instances_pick.clone();
    let reset = handlers.on_instances_reset.clone();
    let mut actions = div()
        .flex()
        .flex_wrap()
        .gap(px(8.0))
        .pt(density_spacing(10.0))
        .border_t_1()
        .border_color(tokens.border)
        .child(
            storage_button(
                tokens,
                "storage-instances-change",
                i18n::t("settings.storage.change"),
                Some("icons/instance/folder.svg"),
                ButtonKind::Primary,
                state.instances_moving,
                pick,
            )
            .flex_1()
            .min_w(px(0.0)),
        );
    if !info.custom_dir.is_empty() {
        actions = actions.child(
            storage_button(
                tokens,
                "storage-instances-reset",
                i18n::t("settings.storage.reset"),
                Some("icons/ui/refresh.svg"),
                ButtonKind::Secondary,
                state.instances_moving,
                reset,
            )
            .flex_1()
            .min_w(px(0.0)),
        );
    }
    children.push(actions.into_any_element());
    storage_group(tokens, true, false, children)
}

fn shared_group(tokens: &Tokens, state: &StorageState, handlers: &StorageHandlers) -> AnyElement {
    let mut children = vec![group_header(
        tokens,
        "icons/instance/database.svg",
        i18n::t("settings.storage.sharedTitle"),
        None,
        state.shared_info.as_ref().map(|info| {
            (
                !info.custom_dir.is_empty(),
                if info.custom_dir.is_empty() {
                    i18n::t("settings.storage.defaultLocation")
                } else {
                    i18n::t("settings.storage.customLocation")
                },
            )
        }),
        Some(i18n::t("settings.storage.sharedHint")),
    )];

    if state.shared_loading && state.shared_info.is_none() {
        let skeleton = div()
            .flex()
            .flex_col()
            .gap(density_spacing(11.0))
            .child(skeleton_field(tokens, 150.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(skeleton_line(tokens, 68.0, 10.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(10.0))
                            .rounded(tokens.radius_pill)
                            .bg(tokens.text_secondary.opacity(0.14)),
                    )
                    .children((0..3).map(|_| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .size(px(8.0))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(tokens.text_secondary.opacity(0.14)),
                            )
                            .child(skeleton_line(tokens, 120.0, 10.0))
                            .into_any_element()
                    })),
            )
            .into_any_element();
        children.push(skeleton_pulse("storage-shared-skeleton", skeleton));
        return storage_group(tokens, false, false, children);
    }

    let Some(info) = state.shared_info.as_ref() else {
        return storage_group(tokens, false, false, children);
    };

    children.push(
        div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .min_w(px(0.0))
            .child(field_label(tokens, &i18n::t("settings.storage.location")))
            .child(copyable_path(
                tokens,
                "storage-copy-shared",
                &info.current_dir,
                state.copied_path.as_deref() == Some(info.current_dir.as_str()),
                handlers.on_copy.clone(),
            ))
            .into_any_element(),
    );
    children.push(meta_line(tokens, info.total));

    if !info.breakdown.is_empty() {
        let total_bytes = info.total.bytes.max(1) as f32;
        let segments = info
            .breakdown
            .iter()
            .enumerate()
            .map(|(index, (_, usage))| {
                div()
                    .h_full()
                    .min_w(px(0.0))
                    .w(relative((usage.bytes as f32 / total_bytes).clamp(0.0, 1.0)))
                    .bg(breakdown_color(tokens, index))
                    .when(index > 0, |this| {
                        this.border_l_2().border_color(tokens.bg_input)
                    })
                    .into_any_element()
            });
        let legend = info
            .breakdown
            .iter()
            .enumerate()
            .map(|(index, (name, usage))| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .size(px(8.0))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(breakdown_color(tokens, index)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.32))
                                    .font(tokens.font(gpui::FontWeight(500.0)))
                                    .text_color(tokens.text_primary)
                                    .child(category_label(name)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.56))
                            .text_color(tokens.text_muted)
                            .whitespace_nowrap()
                            .child(format!(
                                "{} · {}",
                                format_bytes(usage.bytes),
                                files_label(usage.files)
                            )),
                    )
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        children.push(
            div()
                .flex()
                .flex_col()
                .gap(px(9.0))
                .child(field_label(
                    tokens,
                    &i18n::t("settings.storage.spaceByFolder"),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(9.0))
                        .child(
                            div()
                                .flex()
                                .w_full()
                                .h(px(10.0))
                                .overflow_hidden()
                                .rounded(tokens.radius_pill)
                                .bg(tokens.bg_input)
                                .children(segments),
                        )
                        .children(legend),
                )
                .into_any_element(),
        );
    } else {
        children.push(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(12.0))
                .text_color(tokens.text_muted)
                .child(
                    svg()
                        .path("icons/instance/database.svg")
                        .size(px(13.0))
                        .text_color(tokens.text_muted),
                )
                .child(i18n::t("settings.storage.empty"))
                .into_any_element(),
        );
    }

    if state.shared_busy {
        children.push(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .text_size(px(12.0))
                .text_color(tokens.text_muted)
                .child(loading_spinner(tokens, "storage-shared-spinner"))
                .child(i18n::t("settings.storage.updating"))
                .into_any_element(),
        );
    } else if !state.shared_result.is_empty() {
        children.push(status_message(
            tokens,
            tokens.accent,
            "icons/ui/check-circle.svg",
            state.shared_result.clone(),
            &[],
        ));
    }
    if !state.shared_error.is_empty() {
        children.push(status_message(
            tokens,
            tokens.error,
            "icons/ui/error.svg",
            state.shared_error.clone(),
            &[],
        ));
    }

    let pick = handlers.on_shared_pick.clone();
    let reset = handlers.on_shared_reset.clone();
    let purge = handlers.on_shared_purge.clone();
    let mut actions = div()
        .flex()
        .flex_wrap()
        .gap(px(8.0))
        .pt(density_spacing(10.0))
        .border_t_1()
        .border_color(tokens.border)
        .child(storage_button(
            tokens,
            "storage-shared-change",
            i18n::t("settings.storage.change"),
            Some("icons/instance/folder.svg"),
            ButtonKind::Primary,
            state.shared_busy,
            pick,
        ));
    if !info.custom_dir.is_empty() {
        actions = actions.child(storage_button(
            tokens,
            "storage-shared-reset",
            i18n::t("settings.storage.sharedReset"),
            Some("icons/ui/refresh.svg"),
            ButtonKind::Secondary,
            state.shared_busy,
            reset,
        ));
    }
    actions = actions.child(
        storage_button(
            tokens,
            "storage-shared-purge",
            i18n::t("settings.storage.sharedPurgeButton"),
            Some("icons/ui/trash.svg"),
            ButtonKind::Danger,
            state.shared_busy,
            purge,
        )
        .ml_auto(),
    );
    children.push(actions.into_any_element());
    storage_group(tokens, false, false, children)
}

fn cache_group(tokens: &Tokens, state: &StorageState, handlers: &StorageHandlers) -> AnyElement {
    let mut children = vec![group_header(
        tokens,
        "icons/instance/box.svg",
        i18n::t("settings.storage.cacheTitle"),
        None,
        None,
        Some(i18n::t("settings.storage.cacheHint")),
    )];

    if state.cache_loading && state.cache_info.is_none() {
        children.push(skeleton_pulse(
            "storage-cache-skeleton",
            skeleton_field(tokens, 150.0),
        ));
        return storage_group(tokens, false, true, children);
    }

    let Some(info) = state.cache_info.as_ref() else {
        return storage_group(tokens, false, true, children);
    };

    children.push(
        div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .min_w(px(0.0))
            .child(field_label(tokens, &i18n::t("settings.storage.location")))
            .child(copyable_path(
                tokens,
                "storage-copy-cache",
                &info.dir,
                state.copied_path.as_deref() == Some(info.dir.as_str()),
                handlers.on_copy.clone(),
            ))
            .into_any_element(),
    );
    children.push(meta_line(tokens, info.total));

    if !info.breakdown.is_empty() {
        let total_bytes = info.total.bytes.max(1) as f32;
        let rows = info.breakdown.iter().map(|(name, usage)| {
            let ratio = (usage.bytes as f32 / total_bytes).clamp(0.0, 1.0);
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_size(px(12.32))
                                .font(tokens.font(gpui::FontWeight(500.0)))
                                .text_color(tokens.text_primary)
                                .child(category_label(name)),
                        )
                        .child(
                            div()
                                .text_size(px(10.56))
                                .text_color(tokens.text_muted)
                                .whitespace_nowrap()
                                .child(format!(
                                    "{} · {}",
                                    format_bytes(usage.bytes),
                                    files_label(usage.files)
                                )),
                        ),
                )
                .child(progress_bar(
                    tokens,
                    "storage-cache-usage",
                    Some(ratio),
                    5.0,
                    tokens.radius_pill,
                ))
                .into_any_element()
        });
        children.push(
            div()
                .flex()
                .flex_col()
                .gap(px(9.0))
                .child(field_label(
                    tokens,
                    &i18n::t("settings.storage.spaceByFolder"),
                ))
                .child(div().flex().flex_col().gap(px(9.0)).children(rows))
                .into_any_element(),
        );
    }

    if !state.cache_result.is_empty() {
        children.push(status_message(
            tokens,
            tokens.accent,
            "icons/ui/check.svg",
            state.cache_result.clone(),
            &[],
        ));
    }
    if !state.cache_error.is_empty() {
        children.push(status_message(
            tokens,
            tokens.error,
            "icons/ui/error.svg",
            state.cache_error.clone(),
            &[],
        ));
    }

    let purge = handlers.on_cache_purge.clone();
    children.push(
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .pt(density_spacing(10.0))
            .border_t_1()
            .border_color(tokens.border)
            .child(
                storage_button(
                    tokens,
                    "storage-cache-purge",
                    i18n::t("settings.storage.cachePurgeButton"),
                    Some("icons/ui/trash.svg"),
                    ButtonKind::Danger,
                    state.cache_busy || info.total.files == 0,
                    purge,
                )
                .ml_auto(),
            )
            .into_any_element(),
    );
    storage_group(tokens, false, true, children)
}
