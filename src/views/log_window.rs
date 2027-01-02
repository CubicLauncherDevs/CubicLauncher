use std::collections::HashSet;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, ClipboardItem, Context, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Render, ScrollStrategy, SharedString, Styled,
    StyledText, TextRun, Window, div, px, svg, uniform_list,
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

#[derive(Clone, Copy)]
enum MenuAction {
    Copy,
    Upload,
    Clear,
    PrevMatch,
    NextMatch,
    ClearQuery,
    ResetView,
}

pub struct LogWindowView {
    tokens: Tokens,
    instance_id: String,
    instance_name: String,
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
    uploading: bool,
    upload_error: Option<String>,
    feedback: Option<String>,
    feedback_gen: u64,
}

impl LogWindowView {
    pub fn new(
        cx: &mut Context<Self>,
        tokens: Tokens,
        instance_id: String,
        instance_name: String,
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
            uploading: false,
            upload_error: None,
            feedback: None,
            feedback_gen: 0,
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

    fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.filter = LevelFilter::All;
        self.clear_query(cx);
    }

    // Mismo patrón de feedback temporal que crash_handler: el mensaje se
    // limpia solo si ningún feedback posterior lo reemplazó.
    fn set_feedback(&mut self, message: String, cx: &mut Context<Self>) {
        self.feedback_gen = self.feedback_gen.wrapping_add(1);
        let token = self.feedback_gen;
        self.feedback = Some(message);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2_500))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.feedback_gen == token {
                    view.feedback = None;
                }
                cx.notify();
            });
        })
        .detach();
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

    fn copy_all(&mut self, cx: &mut Context<Self>) {
        let text = self
            .lines
            .iter()
            .map(|line| line.text.as_ref())
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.set_feedback(crate::services::i18n::t("logWindow.copied"), cx);
    }

    pub(crate) fn clear_logs(&mut self, cx: &mut Context<Self>) {
        self.lines.clear();
        self.pending.clear();
        self.match_cursor = 0;
        crate::services::logs::clear(&self.instance_id);
        self.scroll_handle.scroll_to_bottom();
        self.set_feedback(crate::services::i18n::t("logWindow.cleared"), cx);
    }

    fn start_upload(&mut self, cx: &mut Context<Self>) {
        if self.uploading || self.lines.is_empty() {
            return;
        }
        self.uploading = true;
        self.upload_error = None;
        self.set_feedback(crate::services::i18n::t("logWindow.uploading"), cx);
        let content = self
            .lines
            .iter()
            .map(|line| line.text.as_ref())
            .collect::<Vec<_>>()
            .join("\n");
        // reqwest exige contexto Tokio: la subida corre en el runtime de
        // workers y acá solo se espera el JoinHandle (patrón del proyecto).
        let handle = crate::services::tasks::spawn(async move {
            crate::services::logs::upload_to_mclogs(content).await
        });
        cx.spawn(async move |this, cx| {
            let result = match handle.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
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
                        view.set_feedback(crate::services::i18n::t("logWindow.uploaded"), cx);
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
        match action {
            MenuAction::Copy => self.copy_all(cx),
            MenuAction::Upload => self.start_upload(cx),
            MenuAction::Clear => self.clear_logs(cx),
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
            MenuAction::ResetView => {
                self.reset_view(cx);
                self.refocus_search(window, cx);
            }
        }
    }

    fn refocus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.query_input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }
}

// El color va en el badge y el borde de la fila, no en todo el texto:
// teñir líneas largas completas de rojo/ámbar fatiga la lectura.
fn level_text_color(tokens: &Tokens, level: LogLevel) -> gpui::Hsla {
    match level {
        LogLevel::Trace | LogLevel::Debug => tokens.text_secondary,
        LogLevel::Fatal => tokens.error,
        LogLevel::Unknown => tokens.text_muted,
        _ => tokens.text_primary,
    }
}

// Badge solo para avisos/errores: etiquetar cada línea INFO satura la
// vista sin aportar información (el filtro ya separa por nivel).
fn level_badge_label(level: LogLevel) -> Option<&'static str> {
    match level {
        LogLevel::Warn => Some("WARN"),
        LogLevel::Error => Some("ERROR"),
        LogLevel::Fatal => Some("FATAL"),
        LogLevel::Stderr => Some("STDERR"),
        _ => None,
    }
}

fn level_badge_color(tokens: &Tokens, level: LogLevel) -> gpui::Hsla {
    match level {
        LogLevel::Warn => tokens.warning,
        LogLevel::Error | LogLevel::Fatal | LogLevel::Stderr => tokens.error,
        _ => tokens.text_muted,
    }
}

fn level_edge_color(tokens: &Tokens, level: LogLevel) -> gpui::Hsla {
    match level {
        LogLevel::Warn => tokens.warning_rgb.with_alpha(0.35),
        LogLevel::Error | LogLevel::Fatal | LogLevel::Stderr => tokens.error_rgb.with_alpha(0.35),
        _ => gpui::hsla(0.0, 0.0, 0.0, 0.0),
    }
}

fn highlighted_text(
    tokens: &Tokens,
    line: &LogLine,
    query_lower: &str,
    base_size: f32,
) -> AnyElement {
    let text: &str = line.text.as_ref();
    let color = level_text_color(tokens, line.level);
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
            background_color: Some(tokens.accent_rgb.with_alpha(0.18)),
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
                    if this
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

        // Header en una sola fila: título, buscador, filtro y acciones
        // ghost con icono + etiqueta corta (sin texto no se adivinan).
        let title = div()
            .w(px(100.0))
            .flex_shrink_1()
            .min_w(px(0.0))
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
                           icon: &'static str,
                           color: gpui::Hsla,
                           disabled: bool,
                           cx: &mut Context<Self>,
                           action: MenuAction| {
            div()
                .id(SharedString::from(format!("log-{id}")))
                .w(px(32.0))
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
                .child(
                    svg()
                        .path(icon.to_string())
                        .size(px(14.0))
                        .text_color(color),
                )
        };

        // Botón ghost con icono + etiqueta corta: visible sin ocupar
        // tanto como un botón con borde.
        let toolbar_button = |id: &'static str,
                              icon: &'static str,
                              label: String,
                              disabled: bool,
                              cx: &mut Context<Self>,
                              action: MenuAction| {
            div()
                .id(SharedString::from(format!("log-{id}")))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(7.0))
                .min_h(px(32.0))
                .px(px(10.0))
                .py(px(6.0))
                .flex_shrink_0()
                .rounded(tokens.radius_sm)
                .whitespace_nowrap()
                .text_size(tokens.font_size_sm)
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_secondary)
                .when(disabled, |this| {
                    this.opacity(tokens.disabled_opacity).cursor_default()
                })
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
                .child(
                    svg()
                        .path(icon.to_string())
                        .size(px(14.0))
                        .flex_shrink_0()
                        .text_color(tokens.text_secondary),
                )
                .child(label)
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
                    .flex_shrink_0()
                    .text_color(tokens.text_tertiary),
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
                    "icons/log/chevron-up.svg",
                    tokens.text_secondary,
                    matches.is_empty(),
                    cx,
                    MenuAction::PrevMatch,
                ))
                .child(icon_button(
                    "match-next",
                    "icons/log/chevron-down.svg",
                    tokens.text_secondary,
                    matches.is_empty(),
                    cx,
                    MenuAction::NextMatch,
                ))
                .child(icon_button(
                    "clear-search",
                    "icons/ui/close.svg",
                    tokens.text_secondary,
                    false,
                    cx,
                    MenuAction::ClearQuery,
                ));
        }

        let empty = self.lines.is_empty();

        // Filtro de nivel como tabs de texto planos, siempre visible.
        let filter_chip = |filter: LevelFilter, cx: &mut Context<Self>| {
            let selected = self.filter == filter;
            let (id, label_key) = match filter {
                LevelFilter::All => ("log-filter-all", "logWindow.all"),
                LevelFilter::Warnings => ("log-filter-warnings", "logWindow.warningsShort"),
                LevelFilter::Errors => ("log-filter-errors", "logWindow.errorsShort"),
            };
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .min_w(px(0.0))
                .min_h(px(28.0))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(tokens.radius_sm)
                .whitespace_nowrap()
                .text_size(tokens.font_size_sm)
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(if selected {
                    tokens.text_primary
                } else {
                    tokens.text_muted
                })
                .when(selected, |this| this.bg(tokens.surface_selected))
                .when(!selected, |this| {
                    this.cursor_pointer().hover(|style| {
                        style
                            .bg(tokens.surface_hover)
                            .text_color(tokens.text_primary)
                    })
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _event, _window, cx| {
                        this.filter = filter;
                        this.match_cursor = 0;
                        cx.notify();
                    }),
                )
                .child(crate::services::i18n::t(label_key))
        };
        let filter_group = div()
            .id("log-filter-group")
            .flex()
            .gap(px(2.0))
            .flex_shrink_0()
            .child(filter_chip(LevelFilter::All, cx))
            .child(filter_chip(LevelFilter::Warnings, cx))
            .child(filter_chip(LevelFilter::Errors, cx));

        let controls = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .flex_1()
            .min_w(px(120.0))
            .child(search_group);

        root = root.child(
            div()
                .id("log-header")
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(8.0))
                .gap_y(px(6.0))
                .px(px(14.0))
                .py(px(8.0))
                .bg(tokens.bg_card)
                .border_b_1()
                .border_color(tokens.border)
                .flex_shrink_0()
                .child(
                    svg()
                        .path("icons/log/logs.svg")
                        .size(px(16.0))
                        .flex_shrink_0()
                        .text_color(tokens.text_muted),
                )
                .child(title)
                .child(controls)
                .child(filter_group)
                .child(toolbar_button(
                    "copy",
                    "icons/log/copy.svg",
                    crate::services::i18n::t("logWindow.copyShort"),
                    empty,
                    cx,
                    MenuAction::Copy,
                ))
                .child(toolbar_button(
                    "upload",
                    "icons/log/upload.svg",
                    crate::services::i18n::t("logWindow.uploadShort"),
                    empty || self.uploading,
                    cx,
                    MenuAction::Upload,
                ))
                .child(toolbar_button(
                    "clear",
                    "icons/log/clear.svg",
                    crate::services::i18n::t("logWindow.clearShort"),
                    empty,
                    cx,
                    MenuAction::Clear,
                )),
        );

        if let Some(error) = self.upload_error.clone() {
            root = root.child(
                div()
                    .id("log-upload-error")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_shrink_0()
                    .px(px(14.0))
                    .py(px(8.0))
                    .bg(tokens.error_rgb.with_alpha(0.08))
                    .text_size(tokens.font_size_sm)
                    .text_color(tokens.error)
                    .child(
                        svg()
                            .path("icons/ui/status-error.svg")
                            .size(px(16.0))
                            .flex_shrink_0()
                            .text_color(tokens.error),
                    )
                    .child(div().flex_1().min_w(px(0.0)).child(error))
                    .child(
                        div()
                            .id("log-dismiss-error")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .rounded(tokens.radius_sm)
                            .cursor_pointer()
                            .hover(|style| style.bg(tokens.error_rgb.with_alpha(0.18)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _e, _w, cx| {
                                    this.upload_error = None;
                                    cx.notify();
                                }),
                            )
                            .child(
                                svg()
                                    .path("icons/ui/close.svg")
                                    .size(px(14.0))
                                    .text_color(tokens.error),
                            ),
                    ),
            );
        }

        let line_tokens = tokens;
        let query_for_rows = query_lower.clone();
        let show_tags = self.show_level_tags;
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
                            .gap(px(8.0))
                            .px(px(14.0))
                            .border_l(px(2.0))
                            .border_color(if active {
                                line_tokens.accent
                            } else {
                                level_edge_color(&line_tokens, line.level)
                            })
                            .hover(|style| style.bg(line_tokens.surface_hover));
                        if active {
                            row = row.bg(line_tokens.accent_rgb.with_alpha(0.10));
                        }
                        row = row.child(
                            div()
                                .w(px(60.0))
                                .flex_shrink_0()
                                .text_right()
                                .whitespace_nowrap()
                                .text_size(px(base_size * 0.65))
                                .font(line_tokens.mono_font())
                                .text_color(line_tokens.text_muted)
                                .child(gpui::SharedString::from(line.time.as_ref())),
                        );
                        if show_tags {
                            // Columna fija: con o sin badge el texto queda
                            // alineado en la misma x en todas las filas.
                            let badge_slot =
                                div().w(px(56.0)).flex_shrink_0().flex().justify_center();
                            row = row.child(match level_badge_label(line.level) {
                                Some(label) => badge_slot.child(
                                    div()
                                        .w(px(52.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(line_tokens.radius_pill)
                                        .bg(line_tokens.surface_hover)
                                        .py(px(2.0))
                                        .whitespace_nowrap()
                                        .text_size(px(base_size * 0.6))
                                        .font(line_tokens.mono_font())
                                        .text_color(level_badge_color(&line_tokens, line.level))
                                        .child(label),
                                ),
                                None => badge_slot,
                            });
                        }
                        row.child(highlighted_text(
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

        let list_area: AnyElement = if total == 0 {
            let is_empty = self.lines.is_empty();
            let mut state = div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(tokens.space_sm)
                .px(tokens.space_lg)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(
                            svg()
                                .path(if is_empty {
                                    "icons/log/logs.svg"
                                } else {
                                    "icons/log/search.svg"
                                })
                                .size(px(28.0))
                                .text_color(tokens.text_muted),
                        ),
                )
                .child(
                    div()
                        .text_size(tokens.font_size_sm)
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(tokens.text_primary)
                        .child(crate::services::i18n::t(if is_empty {
                            "logWindow.empty"
                        } else {
                            "logWindow.noResults"
                        })),
                )
                .child(
                    div()
                        .max_w(px(340.0))
                        .text_center()
                        .text_size(tokens.font_size_xs)
                        .text_color(tokens.text_muted)
                        .child(crate::services::i18n::t(if is_empty {
                            "logWindow.emptyHint"
                        } else {
                            "logWindow.noResultsHint"
                        })),
                );
            if !is_empty {
                state = state.child(toolbar_button(
                    "reset-view",
                    "icons/log/clear.svg",
                    crate::services::i18n::t("logWindow.resetView"),
                    false,
                    cx,
                    MenuAction::ResetView,
                ));
            }
            state.into_any_element()
        } else {
            list.into_any_element()
        };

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
                .child(list_area),
        );

        // Barra de estado mínima: solo texto, sin chips ni iconos.
        let line_count = self.lines.len();
        let mut status_left = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_shrink_0()
            .child(crate::services::i18n::t_params(
                "logWindow.linesCount",
                &[("count", &line_count.to_string())],
            ));
        if total != line_count && !narrow {
            status_left = status_left
                .child("·")
                .child(crate::services::i18n::t_params(
                    "logWindow.showing",
                    &[("count", &total.to_string())],
                ));
        }
        let status_right = match &self.feedback {
            Some(feedback) => div()
                .id("log-feedback")
                .flex_shrink_0()
                .text_color(tokens.text_secondary)
                .child(feedback.clone())
                .into_any_element(),
            None => div()
                .flex_shrink_0()
                .child(crate::services::i18n::t(if self.stick_bottom {
                    "logWindow.following"
                } else {
                    "logWindow.paused"
                }))
                .into_any_element(),
        };
        root = root.child(
            div()
                .id("log-status-bar")
                .flex()
                .items_center()
                .gap(tokens.space_sm)
                .flex_shrink_0()
                .px(px(14.0))
                .py(px(6.0))
                .bg(tokens.bg_card)
                .border_t_1()
                .border_color(tokens.border)
                .whitespace_nowrap()
                .text_size(tokens.font_size_xs)
                .text_color(tokens.text_muted)
                .child(status_left)
                .child(div().flex_1())
                .child(status_right),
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
                    // Por encima de la barra de estado (~30px + margen).
                    .bottom(px(44.0))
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
                    .child(
                        svg()
                            .path("icons/log/arrow-down.svg")
                            .size(px(14.0))
                            .text_color(tokens.text_primary),
                    )
                    .child(label),
            );
        }

        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_labels_only_for_warn_and_error_levels() {
        assert_eq!(level_badge_label(LogLevel::Warn), Some("WARN"));
        assert_eq!(level_badge_label(LogLevel::Error), Some("ERROR"));
        assert_eq!(level_badge_label(LogLevel::Fatal), Some("FATAL"));
        assert_eq!(level_badge_label(LogLevel::Stderr), Some("STDERR"));
        assert_eq!(level_badge_label(LogLevel::Info), None);
        assert_eq!(level_badge_label(LogLevel::Launcher), None);
        assert_eq!(level_badge_label(LogLevel::Message), None);
        assert_eq!(level_badge_label(LogLevel::Unknown), None);
    }
}
