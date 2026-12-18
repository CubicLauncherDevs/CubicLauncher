use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, App, Context, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, px, svg,
};

use crate::components::cubic_bezier;
use crate::theme::Tokens;

const MENU_OPEN_MS: u64 = 200;
const MENU_CLOSE_MS: u64 = 260;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectStatus {
    Loading,
    Download,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectOption {
    pub value: SharedString,
    pub label: SharedString,
    pub subtitle: Option<SharedString>,
    pub badge: Option<SharedString>,
    pub icon: Option<SharedString>,
    pub status: Option<SelectStatus>,
}

impl SelectOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            subtitle: None,
            badge: None,
            icon: None,
            status: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn badge(mut self, badge: impl Into<SharedString>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn status(mut self, status: SelectStatus) -> Self {
        self.status = Some(status);
        self
    }
}

pub struct Select {
    id: SharedString,
    tokens: Tokens,
    label: Option<SharedString>,
    placeholder: SharedString,
    loading_placeholder: SharedString,
    value: SharedString,
    options: Vec<SelectOption>,
    disabled: bool,
    loading: bool,
    compact: bool,
    open: bool,
    menu_mounted: bool,
    menu_closing: bool,
    menu_animation_id: u64,
    close_started: Option<Instant>,
    close_progress: f32,
    menu_scroll: gpui::Pixels,
    toggle_lock: Option<Instant>,
    active_index: usize,
    focus_handle: FocusHandle,
    on_change: Option<Box<dyn Fn(SharedString, &mut Window, &mut App) + 'static>>,
}

impl Select {
    pub fn new(
        cx: &mut Context<Self>,
        tokens: Tokens,
        id: impl Into<SharedString>,
        value: impl Into<SharedString>,
        options: Vec<SelectOption>,
    ) -> Self {
        Self {
            id: id.into(),
            tokens,
            label: None,
            placeholder: "Seleccionar".into(),
            loading_placeholder: "Cargando...".into(),
            value: value.into(),
            options,
            disabled: false,
            loading: false,
            compact: false,
            open: false,
            menu_mounted: false,
            menu_closing: false,
            menu_animation_id: 0,
            close_started: None,
            close_progress: 0.0,
            menu_scroll: px(0.0),
            toggle_lock: None,
            active_index: 0,
            focus_handle: cx.focus_handle(),
            on_change: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn loading_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.loading_placeholder = placeholder.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_options(&mut self, options: Vec<SelectOption>, cx: &mut Context<Self>) {
        self.options = options;
        self.active_index = self.active_index.min(self.options.len().saturating_sub(1));
        self.menu_scroll = px(0.0);
        cx.notify();
    }

    pub fn set_value(&mut self, value: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.value = value.into();
        cx.notify();
    }

    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        self.loading = loading;
        cx.notify();
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        cx.notify();
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    fn trigger_disabled(&self) -> bool {
        self.disabled || self.loading
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        if self.trigger_disabled() || self.options.is_empty() {
            return;
        }
        self.active_index = self
            .options
            .iter()
            .position(|option| option.value == self.value)
            .unwrap_or(0);
        self.open = true;
        self.menu_mounted = true;
        self.menu_closing = false;
        self.close_started = None;
        self.menu_scroll = px(0.0);
        self.menu_animation_id = self.menu_animation_id.wrapping_add(1);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if !self.open && !self.menu_mounted {
            return;
        }
        if self.menu_closing && !self.open {
            return;
        }
        self.open = false;
        self.menu_closing = true;
        self.close_started = Some(Instant::now());
        self.close_progress = 0.0;
        self.menu_animation_id = self.menu_animation_id.wrapping_add(1);
        let animation_id = self.menu_animation_id;
        cx.notify();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                let finished = this.update(cx, |select, cx| {
                    if select.menu_animation_id != animation_id
                        || !select.menu_closing
                        || select.open
                    {
                        return true;
                    }
                    let elapsed = select
                        .close_started
                        .map(|started| started.elapsed().as_secs_f32())
                        .unwrap_or(0.0);
                    let progress = (elapsed / (MENU_CLOSE_MS as f32 / 1000.0)).clamp(0.0, 1.0);
                    select.close_progress = progress;
                    if progress >= 1.0 {
                        select.menu_closing = false;
                        select.menu_mounted = false;
                        select.close_started = None;
                    }
                    cx.notify();
                    progress >= 1.0
                });
                if !matches!(finished, Ok(false)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(option) = self.options.get(index).cloned() else {
            return;
        };
        self.value = option.value.clone();
        self.close(cx);
        if let Some(handler) = self.on_change.as_ref() {
            handler(option.value, window, cx);
        }
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.trigger_disabled() {
            return;
        }
        let count = self.options.len();
        match event.keystroke.key.as_str() {
            "escape" => {
                if self.open {
                    self.close(cx);
                }
            }
            "arrowdown" => {
                if !self.open {
                    self.open(cx);
                } else if count > 0 {
                    self.active_index = (self.active_index + 1).min(count - 1);
                    cx.notify();
                }
            }
            "arrowup" => {
                if !self.open {
                    self.open(cx);
                } else if count > 0 {
                    self.active_index = self.active_index.saturating_sub(1);
                    cx.notify();
                }
            }
            "home" => {
                self.active_index = 0;
                cx.notify();
            }
            "end" => {
                self.active_index = count.saturating_sub(1);
                cx.notify();
            }
            "enter" | " " => {
                if self.open && count > 0 {
                    self.choose(self.active_index, window, cx);
                } else {
                    self.open(cx);
                }
            }
            key => {
                if let Some(ch) = event
                    .keystroke
                    .key_char
                    .as_deref()
                    .or_else(|| (key.chars().count() == 1).then_some(key))
                {
                    let lower = ch.to_lowercase();
                    if let Some(index) = self.options.iter().position(|option| {
                        option.label.to_lowercase().starts_with(&lower)
                            || option
                                .subtitle
                                .as_ref()
                                .is_some_and(|subtitle| subtitle.to_lowercase().starts_with(&lower))
                    }) {
                        if !self.open {
                            self.open(cx);
                        }
                        self.active_index = index;
                        cx.notify();
                    }
                }
            }
        }
    }

    fn render_option(
        &self,
        index: usize,
        option: &SelectOption,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = &self.tokens;
        let selected = option.value == self.value;
        let highlighted = index == self.active_index;
        let option_id = SharedString::from(format!("{}-option-{index}", self.id));

        let mut content = div().flex().flex_col().gap(px(3.0)).min_w(px(0.0)).flex_1();

        if let Some(icon) = option.icon.as_ref() {
            content = content.child(
                svg()
                    .path(icon.to_string())
                    .size(px(16.0))
                    .text_color(tokens.text_secondary),
            );
        }
        content = content.child(
            div()
                .text_size(tokens.font_size_control)
                .font(tokens.font(if selected {
                    tokens.font_weight_medium
                } else {
                    tokens.font_weight_normal
                }))
                .text_color(if selected {
                    tokens.text_primary
                } else {
                    tokens.text_secondary
                })
                .child(option.label.clone()),
        );
        if let Some(subtitle) = option.subtitle.as_ref() {
            content = content.child(
                div()
                    .text_size(tokens.font_size_label)
                    .text_color(tokens.text_secondary)
                    .child(subtitle.clone()),
            );
        }

        let mut row = div()
            .id(option_id)
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .px(tokens.select_padding_x)
            .py(tokens.select_padding_y)
            .mb(px(2.0))
            .rounded(tokens.radius_sm)
            .text_size(tokens.font_size_control)
            .text_color(if selected {
                tokens.text_primary
            } else {
                tokens.text_secondary
            })
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(tokens.surface_hover)
                    .text_color(tokens.text_primary)
            })
            .when(selected, |this| {
                this.bg(tokens.surface_selected)
                    .border_1()
                    .border_color(tokens.border)
            })
            .when(highlighted && !selected, |this| {
                this.bg(tokens.surface_hover)
                    .border_1()
                    .border_color(tokens.accent)
            })
            .on_click(cx.listener(move |this, _event: &gpui::ClickEvent, window, cx| {
                this.choose(index, window, cx);
            }));

        row = row.child(content);
        if let Some(badge) = option.badge.as_ref() {
            row = row.child(
                div()
                    .text_size(tokens.font_size_label)
                    .text_color(tokens.text_muted)
                    .child(badge.clone()),
            );
        }
        if let Some(status) = option.status.as_ref() {
            let status_el = div().flex().items_center().text_color(tokens.text_muted);
            row = row.child(match status {
                SelectStatus::Loading => status_el.child("…").into_any_element(),
                SelectStatus::Download => status_el
                    .child(
                        svg()
                            .path("icons/ui/download.svg")
                            .size(px(14.0))
                            .text_color(tokens.text_muted),
                    )
                    .into_any_element(),
            });
        }
        if selected {
            row = row.child(
                svg()
                    .path("icons/ui/check.svg")
                    .size(px(14.0))
                    .text_color(tokens.accent),
            );
        }
        row.into_any_element()
    }
}

impl Focusable for Select {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Select {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens.clone();
        let disabled = self.trigger_disabled();
        let open = self.open && !disabled;
        let selected = self
            .options
            .iter()
            .find(|option| option.value == self.value)
            .cloned();
        let selected_label = selected
            .as_ref()
            .map(|option| option.label.clone())
            .unwrap_or_else(|| self.placeholder.clone());
        let trigger_label = if self.loading {
            self.loading_placeholder.clone()
        } else {
            selected_label
        };
        let selected_subtitle = if self.loading {
            None
        } else {
            selected.as_ref().and_then(|option| option.subtitle.clone())
        };
        let selected_icon = selected.as_ref().and_then(|option| option.icon.clone());
        let selected_status_loading = selected
            .as_ref()
            .is_some_and(|option| option.status == Some(SelectStatus::Loading));
        let trigger_id = SharedString::from(format!("{}-trigger", self.id));
        let list_id = SharedString::from(format!("{}-list", self.id));
        let focus_handle = self.focus_handle.clone();
        let border_color = if open {
            tokens.border_focus
        } else {
            tokens.border
        };

        let trigger = div()
            .id(trigger_id.clone())
            .track_focus(&focus_handle)
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .px(tokens.select_padding_x)
            .py(tokens.select_padding_y)
            .bg(if open {
                tokens.surface_active
            } else {
                tokens.bg_input
            })
            .border_1()
            .border_color(border_color)
            .rounded(tokens.radius_sm)
            .text_size(tokens.font_size_control)
            .text_color(tokens.text_primary)
            .font(tokens.font(tokens.font_weight_normal))
            .when(self.compact, |this| {
                this.min_h(px(38.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(tokens.radius)
                    .text_size(tokens.font_size_sm)
                    .font(tokens.font(tokens.font_weight_medium))
                    .bg(if open {
                        tokens.surface_hover
                    } else {
                        tokens.bg_card
                    })
                    .shadow(vec![tokens.shadow_sm.to_box_shadow()])
            })
            .when(open, |this| {
                this.shadow(vec![tokens.focus_ring.to_box_shadow()])
            })
            .when(disabled, |this| {
                this.opacity(tokens.disabled_opacity).cursor_default()
            })
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .hover(|style| {
                        style
                            .bg(tokens.surface_active)
                            .border_color(tokens.border_hover)
                    })
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _event: &gpui::MouseDownEvent, window, cx| {
                            let now = Instant::now();
                            if this
                                .toggle_lock
                                .is_some_and(|until| now < until)
                            {
                                return;
                            }
                            this.toggle_lock = Some(now + Duration::from_millis(80));
                            window.focus(&this.focus_handle, cx);
                            if this.open {
                                this.close(cx);
                            } else {
                                this.open(cx);
                            }
                        }),
                    )
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        this.on_key(event, window, cx);
                    }))
            });

        let mut left = div()
            .flex()
            .items_center()
            .gap(tokens.space_sm)
            .min_w(px(0.0))
            .flex_1();
        if self.loading {
            left = left.child(
                div()
                    .text_size(tokens.font_size_control)
                    .text_color(tokens.text_secondary)
                    .child("·"),
            );
        } else if let Some(icon) = selected_icon.as_ref() {
            left = left.child(
                svg()
                    .path(icon.to_string())
                    .size(px(16.0))
                    .text_color(tokens.text_secondary),
            );
        }
        let mut copy = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .min_w(px(0.0))
            .flex_1()
            .child(
                div()
                    .text_size(tokens.font_size_control)
                    .text_color(if selected.is_some() || self.loading {
                        tokens.text_primary
                    } else {
                        tokens.text_muted
                    })
                    .child(trigger_label),
            );
        if let Some(subtitle) = selected_subtitle {
            copy = copy.child(
                div()
                    .text_size(tokens.font_size_label)
                    .text_color(tokens.text_secondary)
                    .child(subtitle),
            );
        }
        left = left.child(copy);
        if selected_status_loading {
            left = left.child(
                div()
                    .text_size(tokens.font_size_control)
                    .text_color(tokens.text_muted)
                    .child("…"),
            );
        }
        let trigger = trigger.child(left);

        let trigger = if self.loading {
            trigger
        } else {
            trigger.child(
                svg()
                    .path("icons/ui/chevron-down.svg")
                    .size(px(16.0))
                    .text_color(tokens.text_secondary),
            )
        };

        let mut container = div()
            .flex()
            .flex_col()
            .gap(tokens.input_group_gap)
            .w_full();

        if let Some(label) = self.label.clone() {
            container = container.child(
                div()
                    .text_size(tokens.font_size_label)
                    .font(tokens.font(tokens.font_weight_medium))
                    .text_color(tokens.text_secondary)
                    .child(label.to_uppercase()),
            );
        }

        let mut container = container.child(trigger);

        if self.open {
            let backdrop_id = SharedString::from(format!("{}-backdrop", self.id));
            let viewport = window.viewport_size();
            container = container.child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .position(gpui::point(px(0.0), px(0.0)))
                        .snap_to_window()
                        .child(
                            div()
                                .id(backdrop_id)
                                .w(viewport.width)
                                .h(viewport.height)
                                .occlude()
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    cx.listener(
                                        |this, _event: &gpui::MouseDownEvent, _window, cx| {
                                            this.close(cx);
                                        },
                                    ),
                                ),
                        ),
                )
                .priority(999),
            );
        }

        if self.menu_mounted {
            let closing = self.menu_closing;
            let virtualized = self.options.len() > 40
                && self.options.iter().all(|option| {
                    option.subtitle.is_none()
                        && option.badge.is_none()
                        && option.icon.is_none()
                        && option.status.is_none()
                });
            let menu = if virtualized {
                let row_height = f32::from(tokens.select_padding_y) * 2.0 + 22.0;
                let padding = f32::from(tokens.select_menu_padding);
                let content_height = self.options.len() as f32 * row_height;
                let max_height = f32::from(tokens.select_max_height);
                let viewport_height = (content_height + padding * 2.0).min(max_height);
                let visible_height = (viewport_height - padding * 2.0).max(row_height);
                let max_scroll = (content_height - visible_height).max(0.0);
                let scroll = f32::from(self.menu_scroll).clamp(0.0, max_scroll);
                let first = (scroll / row_height).floor() as usize;
                let count = (visible_height / row_height).ceil() as usize + 1;
                let last = (first + count).min(self.options.len());
                let rows = (first..last)
                    .map(|index| {
                        let option = &self.options[index];
                        div()
                            .absolute()
                            .top(px(index as f32 * row_height - scroll))
                            .left(px(0.0))
                            .w_full()
                            .h(px(row_height))
                            .overflow_hidden()
                            .child(self.render_option(index, option, cx))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>();
                div()
                    .id(list_id)
                    .flex()
                    .flex_col()
                    .w_full()
                    .min_w(px(240.0))
                    .h(px(viewport_height))
                    .overflow_hidden()
                    .p(tokens.select_menu_padding)
                    .bg(tokens.surface_dropdown)
                    .border_1()
                    .border_color(tokens.border)
                    .rounded(tokens.radius_sm)
                    .shadow(vec![tokens.shadow_floating.to_box_shadow()])
                    .mt(px(8.0))
                    .occlude()
                    .on_mouse_down(gpui::MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                    })
                    .on_scroll(cx.listener(
                        move |this, event: &gpui::ScrollEvent, _window, cx| {
                            let delta = match event.delta {
                                gpui::ScrollDelta::Pixels(delta) => f32::from(delta.y),
                                gpui::ScrollDelta::Lines(delta) => delta.y * row_height,
                            };
                            let next = (f32::from(this.menu_scroll) - delta)
                                .clamp(0.0, max_scroll);
                            if next != f32::from(this.menu_scroll) {
                                this.menu_scroll = px(next);
                                cx.notify();
                            }
                        },
                    ))
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(content_height))
                            .children(rows),
                    )
            } else {
                div()
                    .id(list_id)
                    .flex()
                    .flex_col()
                    .w_full()
                    .min_w(px(240.0))
                    .max_h(tokens.select_max_height)
                    .overflow_y_scroll()
                    .p(tokens.select_menu_padding)
                    .bg(tokens.surface_dropdown)
                    .border_1()
                    .border_color(tokens.border)
                    .rounded(tokens.radius_sm)
                    .shadow(vec![tokens.shadow_floating.to_box_shadow()])
                    .mt(px(8.0))
                    .occlude()
                    .on_mouse_down(gpui::MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                    })
                    .children(
                        self.options
                            .iter()
                            .enumerate()
                            .map(|(index, option)| self.render_option(index, option, cx))
                            .collect::<Vec<_>>(),
                    )
            };
            // TODO: el cierre del menú todavía se percibe instantáneo en la UI nativa; revisar por qué no se ven los frames.
            let animated_menu = if closing {
                let progress = cubic_bezier(self.close_progress, 0.4, 0.0, 0.2, 1.0);
                menu.mt(px(8.0 + 10.0 * progress))
                    .opacity(1.0 - progress)
                    .into_any_element()
            } else {
                menu.with_animation(
                    ("select-menu-anim", self.menu_animation_id as usize),
                    Animation::new(Duration::from_millis(MENU_OPEN_MS))
                        .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                    move |this, progress| {
                        let offset = 8.0 * (1.0 - progress);
                        this.mt(px(8.0 + offset)).opacity(progress)
                    },
                )
                .into_any_element()
            };

            container.child(
                deferred(
                    anchored()
                        .anchor(Anchor::BottomLeft)
                        .snap_to_window_with_margin(px(8.0))
                        .child(animated_menu),
                )
                .priority(1000),
            )
        } else {
            container
        }
    }
}

pub type Dropdown = Select;
