use std::collections::HashSet;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, ClipboardItem, Context, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, ScrollStrategy, SharedString, Styled, Window, div, px, svg,
    uniform_list,
};

use crate::components::input::TextInput;
use crate::services::logs::{LogLevel, LogLine};
use crate::theme::Tokens;

#[derive(Clone, Copy, PartialEq, Eq)]
enum LevelFilter {
    All,
    Warnings,
    Errors,
}

impl LevelFilter {
    fn accepts(self, level: LogLevel) -> bool {
        match self {
            Self::All => true,
            Self::Warnings => level.is_warning_or_error(),
            Self::Errors => level.is_error(),
        }
    }
}

pub struct LogWindowView {
    tokens: Tokens,
    instance_id: String,
    instance_name: String,
    crash_mode: bool,
    lines: Vec<LogLine>,
    pending: Vec<LogLine>,
    flushing: bool,
    query_input: gpui::Entity<TextInput>,
    query: String,
    filter: LevelFilter,
    show_level_tags: bool,
    scroll_handle: gpui::UniformListScrollHandle,
    stick_bottom: bool,
    match_cursor: usize,
}

impl LogWindowView {
    pub fn new(
        cx: &mut Context<Self>,
        tokens: Tokens,
        instance_id: String,
        instance_name: String,
        crash_mode: bool,
    ) -> Self {
        let show_level_tags = crate::services::tasks::settings_document()
            .get("console_show_level_tags")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true);
        let weak = cx.weak_entity();
        let query_input = cx.new(|cx| {
            TextInput::new(
                cx,
                tokens,
                "log-search",
                crate::services::i18n::t("logWindow.search"),
                "",
            )
            .dense()
            .on_change(move |value, window, cx| {
                let value = value.to_string();
                let weak = weak.clone();
                window.defer(cx, move |_window, cx| {
                    let _ = weak.update(cx, |view, cx| view.set_query(value, cx));
                });
            })
        });
        Self {
            tokens,
            instance_id,
            instance_name,
            crash_mode,
            lines: Vec::new(),
            pending: Vec::new(),
            flushing: false,
            query_input,
            query: String::new(),
            filter: LevelFilter::All,
            show_level_tags,
            scroll_handle: gpui::UniformListScrollHandle::new(),
            stick_bottom: true,
            match_cursor: 0,
        }
    }

    pub fn set_lines(&mut self, history: Vec<LogLine>, cx: &mut Context<Self>) {
        if self.lines.is_empty() && self.pending.is_empty() {
            self.lines = history;
        } else {
            let known: HashSet<u64> = self
                .lines
                .iter()
                .chain(self.pending.iter())
                .map(|line| line.id)
                .collect();
            let prefix: Vec<LogLine> = history
                .into_iter()
                .filter(|line| !known.contains(&line.id))
                .collect();
            self.lines.splice(0..0, prefix);
        }
        self.trim(cx);
        if self.stick_bottom {
            self.scroll_handle.scroll_to_bottom();
        }
        cx.notify();
    }

    pub fn append_lines(&mut self, new_lines: Vec<LogLine>, cx: &mut Context<Self>) {
        self.pending.extend(new_lines);
        if self.flushing {
            return;
        }
        self.flushing = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let keep = this
                    .update(cx, |view, cx| {
                        if view.pending.is_empty() {
                            view.flushing = false;
                            return false;
                        }
                        let taken = std::mem::take(&mut view.pending);
                        view.lines.extend(taken);
                        view.trim(cx);
                        if view.stick_bottom {
                            view.scroll_handle.scroll_to_bottom();
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn trim(&mut self, _cx: &mut Context<Self>) {
        let cap = crate::services::logs::history_limit();
        if self.lines.len() > cap {
            let excess = self.lines.len() - cap;
            self.lines.drain(0..excess);
        }
    }

    fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.query = query;
        self.match_cursor = 0;
        self.goto_match(0, cx);
        cx.notify();
    }

    fn filtered_indices(&self) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                self.filter.accepts(line.level)
                    && (query.is_empty() || line.text.to_lowercase().contains(&query))
            })
            .map(|(index, _)| index)
            .collect()
    }

    fn goto_match(&mut self, delta: i32, _cx: &mut Context<Self>) {
        let filtered = self.filtered_indices();
        if filtered.is_empty() {
            return;
        }
        let total = filtered.len() as i32;
        self.match_cursor = (self.match_cursor as i32 + delta).rem_euclid(total) as usize;
        self.stick_bottom = false;
        self.scroll_handle
            .scroll_to_item(filtered[self.match_cursor], ScrollStrategy::Center);
    }

    fn copy_filtered(&self, cx: &mut Context<Self>) {
        let filtered = self.filtered_indices();
        let text = filtered
            .iter()
            .map(|index| self.lines[*index].text.as_ref())
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    fn clear_logs(&mut self, cx: &mut Context<Self>) {
        self.lines.clear();
        self.pending.clear();
        self.match_cursor = 0;
        crate::services::logs::clear(&self.instance_id);
        cx.notify();
    }
}

fn level_color(tokens: &Tokens, level: LogLevel) -> gpui::Hsla {
    match level {
        LogLevel::Error | LogLevel::Fatal => tokens.error,
        LogLevel::Warn => tokens.warning_rgb.with_alpha(1.0),
        LogLevel::Info => tokens.text_secondary,
        LogLevel::Debug | LogLevel::Trace => tokens.text_muted,
        LogLevel::Launcher => tokens.accent,
        LogLevel::Unknown | LogLevel::Stderr | LogLevel::Message => tokens.text_primary,
    }
}

impl Render for LogWindowView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens;
        let filtered_indices = self.filtered_indices();
        let filtered: Vec<LogLine> = filtered_indices
            .iter()
            .map(|index| self.lines[*index].clone())
            .collect();
        let query = self.query.trim().to_lowercase();
        let match_positions: Vec<usize> = if query.is_empty() {
            Vec::new()
        } else {
            filtered
                .iter()
                .enumerate()
                .filter(|(_, line)| line.text.to_lowercase().contains(&query))
                .map(|(position, _)| position)
                .collect()
        };
        let current_match = if match_positions.is_empty() {
            None
        } else {
            Some(match_positions[self.match_cursor.min(match_positions.len() - 1)])
        };
        let match_set: HashSet<usize> = match_positions.iter().copied().collect();
        let show_level_tags = self.show_level_tags;
        let total = filtered.len();

        let filter_button =
            |value: LevelFilter, label: String, id: &'static str, cx: &mut Context<Self>| {
                let active = self.filter == value;
                div()
                    .id(SharedString::from(format!("log-filter-{id}")))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(tokens.radius_sm)
                    .text_size(px(11.2))
                    .when(active, |this| {
                        this.bg(tokens.accent).text_color(tokens.accent_text)
                    })
                    .when(!active, |this| {
                        this.text_color(tokens.text_muted).cursor_pointer()
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event, _window, cx| {
                            this.filter = value;
                            this.match_cursor = 0;
                            cx.notify();
                        }),
                    )
                    .child(label)
            };

        let mut root = div()
            .id("log-window")
            .flex()
            .flex_col()
            .size_full()
            .bg(tokens.bg_main)
            .text_color(tokens.text_primary);

        root = root.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(14.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(tokens.border)
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(tokens.font(gpui::FontWeight::BOLD))
                        .text_color(tokens.text_primary)
                        .child(self.instance_name.clone()),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .id("log-copy")
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .text_size(px(11.2))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _event, _window, cx| {
                                this.copy_filtered(cx);
                            }),
                        )
                        .child(
                            svg()
                                .path("icons/log/copy.svg")
                                .size(px(13.0))
                                .text_color(tokens.text_secondary),
                        )
                        .child(crate::services::i18n::t("logWindow.copy")),
                )
                .child(
                    div()
                        .id("log-clear")
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .text_size(px(11.2))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _event, _window, cx| {
                                this.clear_logs(cx);
                            }),
                        )
                        .child(
                            svg()
                                .path("icons/log/clear.svg")
                                .size(px(13.0))
                                .text_color(tokens.text_secondary),
                        )
                        .child(crate::services::i18n::t("logWindow.clear")),
                ),
        );

        if self.crash_mode {
            root = root.child(
                div()
                    .px(px(14.0))
                    .py(px(8.0))
                    .bg(tokens.error.alpha(0.15))
                    .text_size(px(11.9))
                    .text_color(tokens.error)
                    .child(crate::services::i18n::t("errors.title")),
            );
        }

        root = root.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(14.0))
                .py(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(self.query_input.clone()),
                )
                .child(
                    div()
                        .id("log-match-prev")
                        .size(px(26.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _event, _window, cx| {
                                this.goto_match(-1, cx);
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("icons/log/chevron-down.svg")
                                .size(px(14.0))
                                .text_color(tokens.text_secondary)
                                .with_transformation(gpui::Transformation::rotate(
                                    gpui::percentage(0.5),
                                )),
                        ),
                )
                .child(
                    div()
                        .id("log-match-next")
                        .size(px(26.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _event, _window, cx| {
                                this.goto_match(1, cx);
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("icons/log/chevron-down.svg")
                                .size(px(14.0))
                                .text_color(tokens.text_secondary),
                        ),
                )
                .when(!query.is_empty(), |this| {
                    this.child(
                        div()
                            .text_size(px(11.2))
                            .text_color(tokens.text_muted)
                            .child(if match_positions.is_empty() {
                                "0 / 0".to_string()
                            } else {
                                format!(
                                    "{} / {}",
                                    self.match_cursor.min(match_positions.len() - 1) + 1,
                                    match_positions.len()
                                )
                            }),
                    )
                }),
        );
        root = root.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(14.0))
                .pb(px(10.0))
                .child(filter_button(
                    LevelFilter::All,
                    crate::services::i18n::t("logWindow.all"),
                    "all",
                    cx,
                ))
                .child(filter_button(
                    LevelFilter::Warnings,
                    crate::services::i18n::t("logWindow.warnings"),
                    "warnings",
                    cx,
                ))
                .child(filter_button(
                    LevelFilter::Errors,
                    crate::services::i18n::t("logWindow.errors"),
                    "errors",
                    cx,
                ))
                .when(!self.stick_bottom, |this| {
                    this.child(div().flex_1()).child(
                        div()
                            .id("log-scroll-bottom")
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(tokens.radius_sm)
                            .border_1()
                            .border_color(tokens.border)
                            .bg(tokens.bg_input)
                            .text_size(px(11.2))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _event, _window, cx| {
                                    this.stick_bottom = true;
                                    this.scroll_handle.scroll_to_bottom();
                                    cx.notify();
                                }),
                            )
                            .child(
                                svg()
                                    .path("icons/log/arrow-down.svg")
                                    .size(px(13.0))
                                    .text_color(tokens.text_secondary),
                            )
                            .child(crate::services::i18n::t("logWindow.scrollBottom")),
                    )
                }),
        );

        let list = uniform_list(
            "log-lines",
            total,
            cx.processor(move |_this, range: std::ops::Range<usize>, _window, _cx| {
                range
                    .map(|position| {
                        let line = &filtered[position];
                        let mut row = div()
                            .id(position)
                            .h(px(18.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .px(px(8.0));
                        if Some(position) == current_match {
                            row = row.bg(tokens.accent_rgb.with_alpha(0.3));
                        } else if match_set.contains(&position) {
                            row = row.bg(tokens.accent_rgb.with_alpha(0.12));
                        }
                        if show_level_tags {
                            row = row.child(
                                div()
                                    .w(px(52.0))
                                    .flex_shrink_0()
                                    .text_size(px(9.0))
                                    .font(tokens.mono_font())
                                    .text_color(level_color(&tokens, line.level))
                                    .child(line.level.label()),
                            );
                        }
                        row.child(
                            div()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.2))
                                .font(tokens.mono_font())
                                .text_color(level_color(&tokens, line.level))
                                .child(gpui::SharedString::from(line.text.as_ref())),
                        )
                        .into_any_element()
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.scroll_handle);

        root.child(
            div()
                .flex_1()
                .min_h(px(0.0))
                .on_scroll(
                    cx.listener(|this, event: &gpui::ScrollEvent, _window, _cx| {
                        let delta_y = match event.delta {
                            gpui::ScrollDelta::Pixels(delta) => f32::from(delta.y),
                            gpui::ScrollDelta::Lines(delta) => delta.y,
                        };
                        if delta_y < 0.0 {
                            this.stick_bottom = false;
                        }
                    }),
                )
                .child(list),
        )
    }
}
