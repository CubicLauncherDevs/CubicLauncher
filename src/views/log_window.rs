use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, AppContext, Bounds, ClipboardItem, Context, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Render, ScrollStrategy,
    SharedString, StatefulInteractiveElement, Styled, StyledText, TextRun, Window, anchored,
    deferred, div, point, px, svg, uniform_list,
};

use crate::components::input::TextInput;
use crate::services::crash_analysis::{CrashAnalysis, CrashFinding, CrashSeverity};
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
    instance_dir: PathBuf,
    crash_mode: bool,
    crash_analysis: Option<CrashAnalysis>,
    analyzing: bool,
    crash_collapsed: bool,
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
        instance_dir: PathBuf,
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
        let mut view = Self {
            tokens,
            instance_id,
            instance_name,
            instance_dir,
            crash_mode,
            crash_analysis: None,
            analyzing: false,
            crash_collapsed: false,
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
        };
        if view.crash_mode {
            view.start_analysis(cx);
        }
        view
    }

    pub fn show_crash_analysis(&mut self, cx: &mut Context<Self>) {
        if self.crash_mode {
            cx.notify();
            return;
        }
        self.crash_mode = true;
        self.start_analysis(cx);
    }

    fn start_analysis(&mut self, cx: &mut Context<Self>) {
        if self.analyzing {
            return;
        }
        self.analyzing = true;
        let instance_id = self.instance_id.clone();
        let instance_dir = self.instance_dir.clone();
        let task = crate::services::tasks::spawn_blocking(move || {
            crate::services::crash_analysis::analyze(&instance_id, &instance_dir)
        });
        cx.spawn(async move |this, cx| {
            let analysis = task.await.ok();
            let _ = this.update(cx, |view, cx| {
                view.analyzing = false;
                if let Some(analysis) = analysis {
                    view.crash_analysis = Some(analysis);
                    view.crash_collapsed = false;
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn jump_to_evidence(&mut self, text: &str, cx: &mut Context<Self>) {
        let snippet: String = text.chars().take(60).collect::<String>().trim().to_string();
        if snippet.is_empty() {
            return;
        }
        self.query = snippet.clone();
        self.match_cursor = 0;
        let input = self.query_input.clone();
        input.update(cx, |input, cx| input.set_value(snippet.clone(), cx));
        let filtered: Vec<LogLine> = self
            .filtered_indices()
            .iter()
            .map(|index| self.lines[*index].clone())
            .collect();
        let matches = self.match_positions(&filtered);
        if let Some(first) = matches.first() {
            self.stick_bottom = false;
            self.scroll_handle
                .scroll_to_item(*first, ScrollStrategy::Center);
        }
        cx.notify();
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

    pub(crate) fn clear_logs(&mut self, cx: &mut Context<Self>) {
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

fn sorted_findings(analysis: &CrashAnalysis) -> Vec<CrashFinding> {
    let mut findings = analysis.findings.clone();
    findings.sort_by(|a, b| {
        (a.code == "unknown")
            .cmp(&(b.code == "unknown"))
            .then(a.severity.rank().cmp(&b.severity.rank()))
    });
    findings
}

fn finding_title(finding: &CrashFinding) -> String {
    let key = format!("diagnostics.crash.findings.{}", finding.code);
    let params: Vec<(&str, &str)> = finding
        .params
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let label = crate::services::i18n::t_params(&key, &params);
    if label == key {
        crate::services::i18n::t_params(
            "diagnostics.crash.unknownCode",
            &[("code", finding.code.as_str())],
        )
    } else {
        label
    }
}

fn format_analysis(analysis: &CrashAnalysis) -> String {
    let mut lines: Vec<String> = Vec::new();
    let exit = analysis.exit_code.or(analysis.context.exit_code);
    if let Some(name) = &analysis.report_name {
        lines.push(format!("# {name}"));
    }
    if let Some(description) = &analysis.context.description {
        lines.push(format!("Description: {description}"));
    }
    if let Some(version) = &analysis.context.minecraft_version {
        lines.push(format!("Minecraft: {version}"));
    }
    if let Some(java) = &analysis.context.java_version {
        lines.push(format!("Java: {java}"));
    }
    if let Some(exit) = exit {
        lines.push(format!("Exit code: {exit}"));
    }
    for finding in sorted_findings(analysis) {
        lines.push(format!("- {} ({})", finding.code, finding.severity.name()));
        for evidence in &finding.evidence {
            lines.push(format!("  L{}: {}", evidence.line, evidence.text));
        }
    }
    lines.join("\n")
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
            let analysis = self.crash_analysis.clone();
            let findings = analysis.as_ref().map(sorted_findings).unwrap_or_default();
            let lead = findings
                .iter()
                .find(|finding| finding.code != "unknown")
                .or_else(|| findings.first())
                .cloned();
            let tone = match lead.as_ref().map(|finding| finding.severity) {
                Some(CrashSeverity::Error) => tokens.error,
                Some(CrashSeverity::Warning) => tokens.warning,
                _ => tokens.info,
            };
            let expandable = analysis.is_some() && !self.analyzing;
            let collapsed = self.crash_collapsed && expandable;
            let headline = if self.analyzing && analysis.is_none() {
                crate::services::i18n::t("diagnostics.crash.analyzing")
            } else if let Some(lead) = &lead {
                if lead.code == "unknown" {
                    crate::services::i18n::t("diagnostics.crash.noKnownCause")
                } else {
                    finding_title(lead)
                }
            } else {
                crate::services::i18n::t("diagnostics.crash.idle")
            };
            let exit_code = analysis
                .as_ref()
                .and_then(|a| a.exit_code.or(a.context.exit_code));
            let has_meta = analysis.as_ref().is_some_and(|a| {
                a.context.minecraft_version.is_some()
                    || a.context.java_version.is_some()
                    || a.context.loader.is_some()
                    || exit_code.is_some()
            });
            let ghost_button = |id: &'static str,
                                label: Option<String>,
                                icon: Option<&'static str>,
                                disabled: bool,
                                analyze: bool,
                                cx: &mut Context<Self>| {
                let mut button = div()
                    .id(SharedString::from(format!("log-crash-{id}")))
                    .h(px(26.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(5.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(tokens.border)
                    .text_size(px(base_size * 0.72))
                    .text_color(tokens.text_secondary)
                    .when(label.is_some(), |this| this.px(px(9.0)))
                    .when(label.is_none(), |this| this.w(px(26.0)).px(px(0.0)))
                    .when(disabled, |this| this.opacity(0.45).cursor_not_allowed())
                    .when(!disabled, |this| {
                        this.cursor_pointer().hover(|style| {
                            style
                                .text_color(tokens.text_primary)
                                .border_color(tokens.border_hover)
                        })
                    });
                if !disabled {
                    button = button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _e, _w, cx| {
                            if analyze {
                                this.start_analysis(cx);
                            } else if let Some(analysis) = &this.crash_analysis {
                                let text = format_analysis(analysis);
                                cx.write_to_clipboard(ClipboardItem::new_string(text));
                            }
                        }),
                    );
                }
                button = button.when_some(icon, |this, icon| {
                    this.child(svg().path(icon.to_string()).size(px(13.0)))
                });
                button
                    .when_some(label, |this, label| this.child(label))
                    .into_any_element()
            };

            let mut section = div()
                .id("log-crash-panel")
                .relative()
                .flex()
                .flex_col()
                .rounded(tokens.radius)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_card)
                .overflow_hidden()
                .text_size(px(base_size * 0.8))
                .text_color(tokens.text_primary)
                .child(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .left(px(0.0))
                        .w(px(2.0))
                        .bg(tone),
                );
            let mut heading = div()
                .id("log-crash-heading")
                .flex()
                .flex_1()
                .min_w(px(0.0))
                .items_center()
                .gap(px(10.0))
                .when(expandable, |this| {
                    this.cursor_pointer().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _e, _w, cx| {
                            if this.crash_analysis.is_some() && !this.analyzing {
                                this.crash_collapsed = !this.crash_collapsed;
                                cx.notify();
                            }
                        }),
                    )
                })
                .child(
                    div()
                        .size(px(26.0))
                        .flex_shrink_0()
                        .rounded(tokens.radius_sm)
                        .bg(tone.alpha(0.12))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .path("icons/instance/terminal.svg")
                                .size(px(15.0))
                                .text_color(tone),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .min_w(px(0.0))
                        .child(
                            div()
                                .text_size(px(base_size * 0.66))
                                .font(tokens.font(gpui::FontWeight(600.0)))
                                .text_color(tokens.text_tertiary)
                                .child(
                                    crate::services::i18n::t("diagnostics.crash.title")
                                        .to_uppercase(),
                                ),
                        )
                        .child(
                            div()
                                .font(tokens.font(gpui::FontWeight(600.0)))
                                .text_color(tokens.text_primary)
                                .line_height(px(base_size * 0.8 * 1.35))
                                .child(headline.clone()),
                        ),
                );
            if expandable {
                heading = heading.child(
                    div()
                        .ml_auto()
                        .flex_shrink_0()
                        .text_color(tokens.text_tertiary)
                        .when(!collapsed, |this| {
                            this.child(
                                svg()
                                    .path("icons/log/chevron-down.svg")
                                    .size(px(16.0))
                                    .with_transformation(gpui::Transformation::rotate(
                                        gpui::percentage(0.5),
                                    )),
                            )
                        })
                        .when(collapsed, |this| {
                            this.child(svg().path("icons/log/chevron-down.svg").size(px(16.0)))
                        }),
                );
            }
            section = section.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .pl(px(14.0))
                    .pr(px(12.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(tokens.border)
                    .child(heading)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_shrink_0()
                            .child(ghost_button(
                                "analyze",
                                Some(crate::services::i18n::t("diagnostics.crash.analyzeAgain")),
                                None,
                                self.analyzing,
                                true,
                                cx,
                            ))
                            .child(ghost_button(
                                "copy",
                                None,
                                Some("icons/log/copy.svg"),
                                analysis.is_none(),
                                false,
                                cx,
                            )),
                    ),
            );

            if !collapsed && let Some(analysis) = &analysis {
                if has_meta {
                    let meta_item = |label: String, value: String, mono: bool| {
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(6.0))
                            .child(div().child(label))
                            .child(
                                div()
                                    .font(if mono {
                                        tokens.mono_font()
                                    } else {
                                        tokens.font(tokens.font_weight_medium)
                                    })
                                    .text_color(tokens.text_secondary)
                                    .child(value),
                            )
                            .into_any_element()
                    };
                    let mut meta = div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x(px(14.0))
                        .gap_y(px(4.0))
                        .px(px(14.0))
                        .py(px(9.0))
                        .border_b_1()
                        .border_color(tokens.border)
                        .text_size(px(base_size * 0.72))
                        .text_color(tokens.text_tertiary)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().size(px(6.0)).rounded_full().bg(
                                    if analysis.report_name.is_some() {
                                        tokens.success
                                    } else {
                                        tokens.text_tertiary
                                    },
                                ))
                                .child(crate::services::i18n::t(analysis.source.label_key())),
                        );
                    if let Some(version) = &analysis.context.minecraft_version {
                        meta = meta.child(meta_item(
                            crate::services::i18n::t("diagnostics.crash.minecraft"),
                            version.clone(),
                            false,
                        ));
                    }
                    if let Some(java) = &analysis.context.java_version {
                        meta = meta.child(meta_item(
                            crate::services::i18n::t("diagnostics.crash.java"),
                            java.clone(),
                            false,
                        ));
                    }
                    if let Some(loader) = &analysis.context.loader {
                        meta = meta.child(meta_item(
                            crate::services::i18n::t("diagnostics.crash.loader"),
                            loader.clone(),
                            false,
                        ));
                    }
                    if let Some(exit) = exit_code {
                        meta = meta.child(meta_item(
                            crate::services::i18n::t("diagnostics.crash.exitCode"),
                            exit.to_string(),
                            true,
                        ));
                    }
                    section = section.child(meta);
                }
                if let Some(description) = &analysis.context.description {
                    section = section.child(
                        div()
                            .px(px(14.0))
                            .py(px(10.0))
                            .border_b_1()
                            .border_color(tokens.border)
                            .bg(tokens.surface_subtle)
                            .text_size(px(base_size * 0.8))
                            .line_height(px(base_size * 0.8 * 1.45))
                            .child(
                                div()
                                    .mb(px(2.0))
                                    .text_size(px(base_size * 0.66))
                                    .font(tokens.font(gpui::FontWeight(600.0)))
                                    .text_color(tokens.text_tertiary)
                                    .child(
                                        crate::services::i18n::t("diagnostics.crash.description")
                                            .to_uppercase(),
                                    ),
                            )
                            .child(description.clone()),
                    );
                }
                if !findings.is_empty() {
                    let mut list = div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .px(px(12.0))
                        .py(px(10.0));
                    for finding in &findings {
                        let is_lead = lead.as_ref().is_some_and(|lead| lead.code == finding.code);
                        let dot = match finding.severity {
                            CrashSeverity::Error => tokens.error,
                            CrashSeverity::Warning => tokens.warning,
                            CrashSeverity::Info => tokens.text_tertiary,
                        };
                        let mut card = div()
                            .flex()
                            .flex_col()
                            .rounded(tokens.radius_sm)
                            .border_1()
                            .border_color(if is_lead {
                                tone.alpha(0.35)
                            } else {
                                tokens.border
                            })
                            .bg(if is_lead {
                                tone.alpha(0.06)
                            } else {
                                tokens.bg_surface
                            })
                            .px(px(11.0))
                            .py(px(9.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div().size(px(6.0)).flex_shrink_0().rounded_full().bg(dot),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .when(is_lead, |this| {
                                                this.child(
                                                    div()
                                                        .text_size(px(base_size * 0.64))
                                                        .font(tokens.font(gpui::FontWeight(600.0)))
                                                        .text_color(tone)
                                                        .child(
                                                            crate::services::i18n::t(
                                                                "diagnostics.crash.lead",
                                                            )
                                                            .to_uppercase(),
                                                        ),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .font(tokens.font(gpui::FontWeight(600.0)))
                                                    .text_color(tokens.text_primary)
                                                    .line_height(px(base_size * 0.8 * 1.35))
                                                    .child(finding_title(finding)),
                                            ),
                                    ),
                            );
                        if !finding.evidence.is_empty() {
                            let mut evidence_list =
                                div().flex().flex_col().gap(px(2.0)).mt(px(8.0));
                            for evidence in &finding.evidence {
                                let text = evidence.text.clone();
                                evidence_list = evidence_list.child(
                                    div()
                                        .id(SharedString::from(format!(
                                            "log-crash-evidence-{}-{}",
                                            finding.code, evidence.line
                                        )))
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .w_full()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(tokens.radius_sm)
                                        .border_1()
                                        .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
                                        .bg(tokens.bg_input)
                                        .text_color(tokens.text_secondary)
                                        .cursor_pointer()
                                        .hover(|style| {
                                            style
                                                .border_color(tokens.border_hover)
                                                .text_color(tokens.text_primary)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener({
                                                let text = text.clone();
                                                move |this, _e, _w, cx| {
                                                    this.jump_to_evidence(&text, cx)
                                                }
                                            }),
                                        )
                                        .child(
                                            div()
                                                .w(px(28.0))
                                                .flex_shrink_0()
                                                .pr(px(8.0))
                                                .border_r_1()
                                                .border_color(tokens.border)
                                                .text_size(px(base_size * 0.68))
                                                .font(tokens.mono_font())
                                                .text_color(tokens.text_muted)
                                                .child(format!("L{}", evidence.line)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .text_size(px(base_size * 0.71))
                                                .font(tokens.mono_font())
                                                .line_height(px(base_size * 0.71 * 1.45))
                                                .child(text),
                                        )
                                        .child(
                                            svg()
                                                .path("icons/instance/external-link.svg")
                                                .size(px(11.0))
                                                .flex_shrink_0()
                                                .text_color(tokens.text_muted),
                                        ),
                                );
                            }
                            card = card.child(evidence_list);
                        }
                        list = list.child(card);
                    }
                    section = section.child(list);
                }
                if analysis.truncated || analysis.report_name.is_some() {
                    let mut foot = div()
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .gap_x(px(12.0))
                        .gap_y(px(4.0))
                        .px(px(14.0))
                        .pb(px(10.0))
                        .text_size(px(base_size * 0.7))
                        .text_color(tokens.text_tertiary);
                    if analysis.truncated {
                        foot = foot.child(
                            div().child(crate::services::i18n::t("diagnostics.crash.truncated")),
                        );
                    }
                    if let Some(name) = &analysis.report_name {
                        foot = foot.child(div().font(tokens.mono_font()).child(name.clone()));
                    }
                    section = section.child(foot);
                }
            }

            root = root.child(
                div()
                    .id("log-crash-scroll")
                    .flex_shrink_0()
                    .px(px(12.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(tokens.border)
                    .max_h(px(f32::from(viewport.height) * 0.5))
                    .overflow_y_scroll()
                    .child(section),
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
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .track_scroll(&self.scroll_handle);

        root = root.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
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
