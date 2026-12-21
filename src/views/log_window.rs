use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, AppContext, Bounds, ClipboardItem, Context, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Render, ScrollStrategy,
    SharedString, Styled, StyledText, TextRun, Window, anchored, deferred, div, point, px, svg,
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

    fn label_key(self) -> &'static str {
        match self {
            Self::All => "logWindow.all",
            Self::Warnings => "logWindow.warnings",
            Self::Errors => "logWindow.errors",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LogMenuKind {
    Actions,
    Levels,
}

#[derive(Clone, Copy)]
enum MenuAction {
    Copy,
    Upload,
    Clear,
    SetFilter(LevelFilter),
    PrevMatch,
    NextMatch,
    ClearQuery,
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
    open_menu: Option<LogMenuKind>,
    actions_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    levels_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    uploading: bool,
    upload_error: Option<String>,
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
            .bare()
            .small()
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
            open_menu: None,
            actions_bounds: Rc::new(RefCell::new(None)),
            levels_bounds: Rc::new(RefCell::new(None)),
            uploading: false,
            upload_error: None,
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
        self.trim();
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
                        view.trim();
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

    fn trim(&mut self) {
        let cap = crate::services::logs::history_limit();
        if self.lines.len() > cap {
            let excess = self.lines.len() - cap;
            self.lines.drain(0..excess);
        }
    }

    fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.query = query;
        self.match_cursor = 0;
        cx.notify();
    }

    fn clear_query(&mut self, cx: &mut Context<Self>) {
        self.query.clear();
        self.match_cursor = 0;
        let input = self.query_input.clone();
        input.update(cx, |input, cx| input.set_value("", cx));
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

    fn match_positions(&self, filtered: &[LogLine]) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        filtered
            .iter()
            .enumerate()
            .filter(|(_, line)| line.text.to_lowercase().contains(&query))
            .map(|(position, _)| position)
            .collect()
    }

    fn goto_match(&mut self, delta: i32, cx: &mut Context<Self>) {
        let filtered: Vec<LogLine> = self
            .filtered_indices()
            .iter()
            .map(|index| self.lines[*index].clone())
            .collect();
        let matches = self.match_positions(&filtered);
        if matches.is_empty() {
            return;
        }
        let total = matches.len() as i32;
        self.match_cursor = (self.match_cursor as i32 + delta).rem_euclid(total) as usize;
        self.stick_bottom = false;
        self.scroll_handle
            .scroll_to_item(matches[self.match_cursor], ScrollStrategy::Center);
        cx.notify();
    }

    fn copy_all(&self, cx: &mut Context<Self>) {
        let text = self
            .lines
            .iter()
            .map(|line| line.text.as_ref())
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    fn clear_logs(&mut self, cx: &mut Context<Self>) {
        self.lines.clear();
        self.pending.clear();
        self.match_cursor = 0;
        crate::services::logs::clear(&self.instance_id);
        self.scroll_handle.scroll_to_bottom();
        cx.notify();
    }

    fn start_upload(&mut self, cx: &mut Context<Self>) {
        if self.uploading || self.lines.is_empty() {
            return;
        }
        self.uploading = true;
        self.upload_error = None;
        let content = self
            .lines
            .iter()
            .map(|line| line.text.as_ref())
            .collect::<Vec<_>>()
            .join("\n");
        cx.spawn(async move |this, cx| {
            let result = crate::services::logs::upload_to_mclogs(content).await;
            if let Ok(url) = &result {
                let url = url.clone();
                crate::services::tasks::spawn_blocking(move || {
                    let _ = open::that_detached(url);
                });
            }
            let _ = this.update(cx, |view, cx| {
                view.uploading = false;
                match result {
                    Ok(url) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(url));
                    }
                    Err(error) => {
                        view.upload_error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_menu_action(&mut self, action: MenuAction, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu = None;
        match action {
            MenuAction::Copy => self.copy_all(cx),
            MenuAction::Upload => self.start_upload(cx),
            MenuAction::Clear => self.clear_logs(cx),
            MenuAction::SetFilter(filter) => {
                self.filter = filter;
                self.match_cursor = 0;
                cx.notify();
            }
            MenuAction::PrevMatch => {
                self.goto_match(-1, cx);
                self.refocus_search(window, cx);
            }
            MenuAction::NextMatch => {
                self.goto_match(1, cx);
                self.refocus_search(window, cx);
            }
            MenuAction::ClearQuery => {
                self.clear_query(cx);
                self.refocus_search(window, cx);
            }
        }
    }

    fn refocus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.query_input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }
}

fn level_color(tokens: &Tokens, level: LogLevel) -> gpui::Hsla {
    match level {
        LogLevel::Trace | LogLevel::Debug => tokens.text_muted,
        LogLevel::Info | LogLevel::Message | LogLevel::Launcher => tokens.text_primary,
        LogLevel::Warn => tokens.warning,
        LogLevel::Error | LogLevel::Fatal | LogLevel::Stderr => tokens.error,
        LogLevel::Unknown => tokens.text_tertiary,
    }
}

fn highlighted_text(
    tokens: &Tokens,
    line: &LogLine,
    query_lower: &str,
    base_size: f32,
) -> AnyElement {
    let text: &str = line.text.as_ref();
    let color = level_color(tokens, line.level);
    let mut font = tokens.mono_font();
    font.weight = if line.level == LogLevel::Fatal {
        tokens.font_weight_bold
    } else {
        tokens.font_weight_normal
    };
    let wrap = |element: StyledText| {
        div()
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(base_size * 0.75))
            .font(font.clone())
            .text_color(color)
            .child(element)
            .into_any_element()
    };
    if query_lower.is_empty() {
        return wrap(StyledText::new(gpui::SharedString::from(text)));
    }
    let haystack = text.to_lowercase();
    let mut runs: Vec<TextRun> = Vec::new();
    let mut cursor = 0usize;
    let mut valid = true;
    for (start, _) in haystack.match_indices(query_lower) {
        if start < cursor || !text.is_char_boundary(start) || !text.is_char_boundary(cursor) {
            valid = false;
            break;
        }
        if start > cursor {
            runs.push(TextRun {
                len: start - cursor,
                font: font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        let end = start + query_lower.len();
        if end > text.len() || !text.is_char_boundary(end) {
            valid = false;
            break;
        }
        runs.push(TextRun {
            len: end - start,
            font: font.clone(),
            color,
            background_color: Some(tokens.accent_rgb.with_alpha(0.28)),
            underline: None,
            strikethrough: None,
        });
        cursor = end;
    }
    if valid && cursor < text.len() {
        runs.push(TextRun {
            len: text.len() - cursor,
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    if !valid || runs.iter().map(|run| run.len).sum::<usize>() != text.len() {
        return wrap(StyledText::new(gpui::SharedString::from(text)));
    }
    wrap(StyledText::new(gpui::SharedString::from(text)).with_runs(runs))
}

impl Render for LogWindowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens;
        let base_size = f32::from(tokens.font_size_base);
        let log_size = base_size * 0.75;
        let filtered: Vec<LogLine> = self
            .filtered_indices()
            .iter()
            .map(|index| self.lines[*index].clone())
            .collect();
        let query_lower = self.query.trim().to_lowercase();
        let matches = self.match_positions(&filtered);
        let current_match = if matches.is_empty() {
            None
        } else {
            Some(matches[self.match_cursor.min(matches.len() - 1)])
        };
        let total = filtered.len();
        let viewport = window.viewport_size();
        let narrow = f32::from(viewport.width) < 700.0;
        let search_focused = self
            .query_input
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);

        let mut root = div()
            .id("log-window")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(tokens.bg_main)
            .text_color(tokens.text_primary)
            .text_size(px(log_size))
            .font(tokens.font(tokens.font_weight_normal))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                let mods = &event.keystroke.modifiers;
                if (mods.control || mods.platform) && key == "f" {
                    let handle = this.query_input.read(cx).focus_handle(cx);
                    window.focus(&handle, cx);
                    return;
                }
                if key == "escape" {
                    if this.open_menu.is_some() {
                        this.open_menu = None;
                        cx.notify();
                    } else if this
                        .query_input
                        .read(cx)
                        .focus_handle(cx)
                        .is_focused(window)
                        && !this.query.is_empty()
                    {
                        this.clear_query(cx);
                    }
                    return;
                }
                if key == "enter"
                    && this
                        .query_input
                        .read(cx)
                        .focus_handle(cx)
                        .is_focused(window)
                    && !this.query.is_empty()
                {
                    cx.stop_propagation();
                    if mods.shift {
                        this.goto_match(-1, cx);
                    } else {
                        this.goto_match(1, cx);
                    }
                }
            }));

        // Header: igual que el grid original (título fijo, controles,
        // menú de acciones); con ventana angosta los controles bajan.
        let title = div()
            .when(narrow, |this| this.flex_1().min_w(px(0.0)))
            .when(!narrow, |this| {
                this.w(px(160.0)).flex_shrink_1().min_w(px(0.0))
            })
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(base_size * 0.82))
            .font(tokens.font(gpui::FontWeight(600.0)))
            .text_color(tokens.text_primary)
            .child(self.instance_name.clone());

        let match_count = if matches.is_empty() {
            "0/0".to_string()
        } else {
            format!(
                "{}/{}",
                self.match_cursor.min(matches.len() - 1) + 1,
                matches.len()
            )
        };
        let icon_button = |id: &'static str,
                           icon: Option<&'static str>,
                           label: Option<&'static str>,
                           disabled: bool,
                           cx: &mut Context<Self>,
                           action: MenuAction| {
            div()
                .id(SharedString::from(format!("log-{id}")))
                .w(px(28.0))
                .min_h(px(32.0))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .rounded(tokens.radius_sm)
                .text_color(tokens.text_secondary)
                .when(disabled, |this| this.opacity(0.4).cursor_not_allowed())
                .when(!disabled, |this| {
                    this.cursor_pointer()
                        .hover(|style| {
                            style
                                .bg(tokens.surface_hover)
                                .text_color(tokens.text_primary)
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _event, window, cx| {
                                this.run_menu_action(action, window, cx);
                            }),
                        )
                })
                .when_some(icon, |this, icon| {
                    this.child(svg().path(icon.to_string()).size(px(14.0)))
                })
                .when_some(label, |this, label| {
                    this.text_size(px(15.0)).child(label.to_string())
                })
        };

        let mut search_group = div()
            .id("log-search-group")
            .flex()
            .flex_1()
            .min_w(px(0.0))
            .items_center()
            .gap(px(2.0))
            .pl(px(10.0))
            .pr(px(6.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(if search_focused {
                tokens.accent
            } else {
                tokens.border
            })
            .bg(tokens.surface_rgb.with_alpha(0.03))
            .text_color(tokens.text_tertiary)
            .child(
                svg()
                    .path("icons/log/search.svg")
                    .size(px(14.0))
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .py(px(8.0))
                    .child(self.query_input.clone()),
            );
        if !self.query.is_empty() {
            search_group = search_group
                .child(
                    div()
                        .mx(px(4.0))
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .text_size(px(base_size * 0.65))
                        .child(match_count),
                )
                .child(icon_button(
                    "match-prev",
                    Some("icons/log/chevron-up.svg"),
                    None,
                    matches.is_empty(),
                    cx,
                    MenuAction::PrevMatch,
                ))
                .child(icon_button(
                    "match-next",
                    Some("icons/log/chevron-down.svg"),
                    None,
                    matches.is_empty(),
                    cx,
                    MenuAction::NextMatch,
                ))
                .child(icon_button(
                    "clear-search",
                    None,
                    Some("×"),
                    false,
                    cx,
                    MenuAction::ClearQuery,
                ));
        }

        let summary = |kind: LogMenuKind, label: String, filtered: bool, cx: &mut Context<Self>| {
            let open = self.open_menu == Some(kind);
            div()
                .id(SharedString::from(match kind {
                    LogMenuKind::Actions => "log-actions-menu",
                    LogMenuKind::Levels => "log-levels-menu",
                }))
                .flex()
                .items_center()
                .gap(px(8.0))
                .min_h(px(32.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(tokens.radius_sm)
                .whitespace_nowrap()
                .text_size(px(log_size))
                .when(open, |this| {
                    this.bg(tokens.surface_hover)
                        .text_color(tokens.text_primary)
                })
                .when(!open, |this| {
                    this.text_color(if filtered {
                        tokens.accent
                    } else {
                        tokens.text_secondary
                    })
                    .cursor_pointer()
                    .hover(|style| {
                        style
                            .bg(tokens.surface_hover)
                            .text_color(tokens.text_primary)
                    })
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _event, _window, cx| {
                        this.open_menu = if this.open_menu == Some(kind) {
                            None
                        } else {
                            Some(kind)
                        };
                        cx.notify();
                    }),
                )
                .child(label)
                .child(svg().path("icons/log/chevron-down.svg").size(px(12.0)))
        };

        let mut controls = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .when(narrow, |this| this.w_full())
            .when(!narrow, |this| this.flex_1().min_w(px(0.0)))
            .child(search_group);
        if self.show_level_tags {
            let bounds = self.levels_bounds.clone();
            controls = controls.child(
                div()
                    .flex_shrink_0()
                    .on_children_prepainted(move |b, _w, _cx| {
                        if let Some(first) = b.first() {
                            *bounds.borrow_mut() = Some(*first);
                        }
                    })
                    .child(summary(
                        LogMenuKind::Levels,
                        crate::services::i18n::t(self.filter.label_key()),
                        self.filter != LevelFilter::All,
                        cx,
                    )),
            );
        }

        let actions_label = if self.uploading {
            crate::services::i18n::t("logWindow.uploading")
        } else {
            crate::services::i18n::t("logWindow.actions")
        };
        let actions_bounds = self.actions_bounds.clone();
        let actions = div()
            .flex_shrink_0()
            .on_children_prepainted(move |b, _w, _cx| {
                if let Some(first) = b.first() {
                    *actions_bounds.borrow_mut() = Some(*first);
                }
            })
            .child(summary(LogMenuKind::Actions, actions_label, false, cx));

        root = root.child(
            div()
                .id("log-header")
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(12.0))
                .gap_y(px(6.0))
                .px(px(14.0))
                .py(px(8.0))
                .bg(tokens.bg_card)
                .border_b_1()
                .border_color(tokens.border)
                .flex_shrink_0()
                .child(title)
                .child(controls)
                .child(actions),
        );

        if self.crash_mode {
            root = root.child(
                div()
                    .flex_shrink_0()
                    .px(px(12.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(tokens.border)
                    .text_size(px(log_size))
                    .text_color(tokens.error)
                    .child(crate::services::i18n::t("errors.title")),
            );
        }
        if let Some(error) = self.upload_error.clone() {
            root = root.child(
                div()
                    .id("log-upload-error")
                    .flex_shrink_0()
                    .px(px(14.0))
                    .py(px(8.0))
                    .bg(tokens.error.alpha(0.15))
                    .text_size(px(log_size))
                    .text_color(tokens.error)
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _e, _w, cx| {
                            this.upload_error = None;
                            cx.notify();
                        }),
                    )
                    .child(error),
            );
        }

        let line_tokens = tokens;
        let query_for_rows = query_lower.clone();
        let list = uniform_list(
            "log-lines",
            total,
            cx.processor(move |_this, range: std::ops::Range<usize>, _window, _cx| {
                range
                    .map(|position| {
                        let line = &filtered[position];
                        let active = Some(position) == current_match;
                        let mut row = div()
                            .id(position)
                            .h(px(22.0))
                            .flex()
                            .items_center()
                            .gap(line_tokens.space_md)
                            .px(px(14.0))
                            .border_l(px(2.0))
                            .border_color(if active {
                                line_tokens.accent
                            } else {
                                gpui::hsla(0.0, 0.0, 0.0, 0.0)
                            })
                            .hover(|style| style.bg(line_tokens.surface_hover));
                        if active {
                            row = row.bg(line_tokens.accent_rgb.with_alpha(0.10));
                        }
                        row.child(
                            div()
                                .w(px(60.0))
                                .flex_shrink_0()
                                .text_right()
                                .whitespace_nowrap()
                                .text_size(px(base_size * 0.65))
                                .font(line_tokens.mono_font())
                                .text_color(line_tokens.text_muted)
                                .child(gpui::SharedString::from(line.time.as_ref())),
                        )
                        .child(highlighted_text(
                            &line_tokens,
                            line,
                            &query_for_rows,
                            base_size,
                        ))
                        .into_any_element()
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.scroll_handle);

        root = root.child(
            div()
                .flex_1()
                .min_h(px(0.0))
                .bg(tokens.bg_input)
                .py(tokens.space_xs)
                .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _w, _cx| {
                    let delta_y = match event.delta {
                        gpui::ScrollDelta::Pixels(delta) => f32::from(delta.y),
                        gpui::ScrollDelta::Lines(delta) => delta.y,
                    };
                    if delta_y < 0.0 {
                        this.stick_bottom = false;
                    }
                }))
                .child(list),
        );

        if !self.stick_bottom {
            let label = crate::services::i18n::t("logWindow.scrollBottom");
            let run = TextRun {
                len: label.len(),
                font: tokens.font(gpui::FontWeight(600.0)),
                color: tokens.text_primary,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = window.text_system().shape_line(
                gpui::SharedString::from(label.clone()),
                px(base_size * 0.68),
                &[run],
                None,
            );
            let pill_width = f32::from(shaped.width()) + 14.0 + 6.0 + 28.0;
            let left = ((f32::from(viewport.width) - pill_width) / 2.0).max(0.0);
            root = root.child(
                div()
                    .id("log-jump-bottom")
                    .absolute()
                    .bottom(px(12.0))
                    .left(px(left))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(14.0))
                    .py(px(6.0))
                    .rounded(tokens.radius_pill)
                    .border_1()
                    .border_color(tokens.border)
                    .bg(tokens.bg_card)
                    .shadow(vec![tokens.shadow_md.to_box_shadow()])
                    .text_size(px(base_size * 0.68))
                    .font(tokens.font(gpui::FontWeight(600.0)))
                    .text_color(tokens.text_primary)
                    .cursor_pointer()
                    .hover(|style| style.border_color(tokens.accent).text_color(tokens.accent))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _e, _w, cx| {
                            this.stick_bottom = true;
                            this.scroll_handle.scroll_to_bottom();
                            cx.notify();
                        }),
                    )
                    .child(svg().path("icons/log/arrow-down.svg").size(px(14.0)))
                    .child(label),
            );
        }

        if let Some(kind) = self.open_menu {
            let bounds = match kind {
                LogMenuKind::Actions => *self.actions_bounds.borrow(),
                LogMenuKind::Levels => *self.levels_bounds.borrow(),
            };
            if let Some(bounds) = bounds {
                root = root.child(
                    deferred(
                        anchored()
                            .anchor(Anchor::TopLeft)
                            .position(point(px(0.0), px(0.0)))
                            .child(
                                div()
                                    .id("log-menu-backdrop")
                                    .w(viewport.width)
                                    .h(viewport.height)
                                    .occlude()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _e, _w, cx| {
                                            this.open_menu = None;
                                            cx.notify();
                                        }),
                                    ),
                            ),
                    )
                    .priority(1000),
                );

                let menu_item = |id: &'static str,
                                 icon: Option<&'static str>,
                                 label: String,
                                 disabled: bool,
                                 selected: bool,
                                 justify_between: bool,
                                 action: MenuAction,
                                 cx: &mut Context<Self>| {
                    let mut item = div()
                        .id(SharedString::from(format!("log-menu-{id}")))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .w_full()
                        .min_h(px(32.0))
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(tokens.radius_sm)
                        .whitespace_nowrap()
                        .text_size(px(log_size))
                        .when(selected, |this| {
                            this.bg(tokens.surface_selected).text_color(tokens.accent)
                        })
                        .when(!selected, |this| {
                            this.text_color(tokens.text_secondary).hover(|style| {
                                style
                                    .bg(tokens.surface_hover)
                                    .text_color(tokens.text_primary)
                            })
                        })
                        .when(disabled, |this| this.opacity(0.4).cursor_not_allowed())
                        .when(!disabled && !selected, |this| this.cursor_pointer());
                    if justify_between {
                        item = item.justify_between();
                    }
                    if disabled {
                        return item
                            .when_some(icon, |this, icon| {
                                this.child(svg().path(icon.to_string()).size(px(14.0)))
                            })
                            .child(label)
                            .into_any_element();
                    }
                    item.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _e, window, cx| {
                            cx.stop_propagation();
                            this.run_menu_action(action, window, cx);
                        }),
                    )
                    .when_some(icon, |this, icon| {
                        this.child(svg().path(icon.to_string()).size(px(14.0)))
                    })
                    .child(label)
                    .when(selected, |this| {
                        this.child(svg().path("icons/ui/check.svg").size(px(14.0)))
                    })
                    .into_any_element()
                };

                let mut menu = div()
                    .id(match kind {
                        LogMenuKind::Actions => "log-actions-list",
                        LogMenuKind::Levels => "log-levels-list",
                    })
                    .flex()
                    .flex_col()
                    .p(px(4.0))
                    .bg(tokens.bg_card)
                    .border_1()
                    .border_color(tokens.border)
                    .rounded(tokens.radius_sm)
                    .shadow(vec![tokens.shadow_md.to_box_shadow()])
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_e, _w, cx| {
                        cx.stop_propagation();
                    });
                let empty = self.lines.is_empty();
                menu = match kind {
                    LogMenuKind::Actions => menu
                        .child(menu_item(
                            "copy",
                            Some("icons/log/copy.svg"),
                            crate::services::i18n::t("logWindow.copy"),
                            empty,
                            false,
                            false,
                            MenuAction::Copy,
                            cx,
                        ))
                        .child(menu_item(
                            "upload",
                            Some("icons/log/upload.svg"),
                            if self.uploading {
                                crate::services::i18n::t("logWindow.uploading")
                            } else {
                                crate::services::i18n::t("logWindow.upload")
                            },
                            empty || self.uploading,
                            false,
                            false,
                            MenuAction::Upload,
                            cx,
                        ))
                        .child(div().h(px(1.0)).bg(tokens.border).mt(px(4.0)))
                        .child(menu_item(
                            "clear",
                            Some("icons/log/clear.svg"),
                            crate::services::i18n::t("logWindow.clear"),
                            empty,
                            false,
                            false,
                            MenuAction::Clear,
                            cx,
                        )),
                    LogMenuKind::Levels => menu
                        .child(menu_item(
                            "all",
                            None,
                            crate::services::i18n::t(LevelFilter::All.label_key()),
                            false,
                            self.filter == LevelFilter::All,
                            true,
                            MenuAction::SetFilter(LevelFilter::All),
                            cx,
                        ))
                        .child(menu_item(
                            "warnings",
                            None,
                            crate::services::i18n::t(LevelFilter::Warnings.label_key()),
                            false,
                            self.filter == LevelFilter::Warnings,
                            true,
                            MenuAction::SetFilter(LevelFilter::Warnings),
                            cx,
                        ))
                        .child(menu_item(
                            "errors",
                            None,
                            crate::services::i18n::t(LevelFilter::Errors.label_key()),
                            false,
                            self.filter == LevelFilter::Errors,
                            true,
                            MenuAction::SetFilter(LevelFilter::Errors),
                            cx,
                        )),
                };
                root = root.child(
                    deferred(
                        anchored()
                            .anchor(Anchor::TopRight)
                            .position(point(bounds.right(), bounds.bottom() + px(4.0)))
                            .snap_to_window_with_margin(px(8.0))
                            .child(menu),
                    )
                    .priority(1001),
                );
            }
        }

        root
    }
}
