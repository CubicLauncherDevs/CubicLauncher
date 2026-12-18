use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, ClipboardItem, Context, ElementId, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Task, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, point, px, relative, size, svg,
};

use crate::components::cubic_bezier;
use crate::services::notifications::{
    self, Notification, NotificationKind, NotificationPreferences, effective_timeout,
};
use crate::theme::Tokens;

const ENTRY_MS: u64 = 300;
const EXIT_MS: u64 = 340;
const EXIT_CLEANUP_MS: u64 = EXIT_MS + 20;
const COPY_FEEDBACK_MS: u64 = 1500;
const DEFAULT_PROGRESS_DONE_MS: u64 = 1400;

struct TimerEntry {
    delay: u64,
    _task: Task<()>,
}

pub struct NotificationsView {
    tokens: Tokens,
    notifications: Vec<Notification>,
    prefs: NotificationPreferences,
    removing: HashMap<String, u64>,
    copied: HashMap<String, u64>,
    hovered: Option<String>,
    next_token: u64,
    timers: HashMap<String, TimerEntry>,
    _subscription: Option<Task<()>>,
}

impl NotificationsView {
    pub fn new(cx: &mut Context<Self>, tokens: Tokens) -> Self {
        let (notifications, prefs) = notifications::snapshot();
        let mut receiver = notifications::subscribe();
        let subscription = cx.spawn(async move |this, cx| {
            loop {
                if this.update(cx, |view, cx| view.refresh(cx)).is_err() {
                    break;
                }
                if receiver.changed().await.is_err() {
                    break;
                }
            }
        });
        let mut view = Self {
            tokens,
            notifications,
            prefs,
            removing: HashMap::new(),
            copied: HashMap::new(),
            hovered: None,
            next_token: 1,
            timers: HashMap::new(),
            _subscription: Some(subscription),
        };
        view.sync_timers(cx);
        view
    }

    fn token(&mut self) -> u64 {
        let token = self.next_token;
        self.next_token = self.next_token.wrapping_add(1);
        token
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let (notifications, prefs) = notifications::snapshot();
        self.notifications = notifications;
        self.prefs = prefs;
        let ids: HashSet<String> = self
            .notifications
            .iter()
            .map(|notification| notification.id.clone())
            .collect();
        self.removing.retain(|id, _| ids.contains(id));
        self.copied.retain(|id, _| ids.contains(id));
        if self.hovered.as_ref().is_some_and(|id| !ids.contains(id)) {
            self.hovered = None;
        }
        self.sync_timers(cx);
        cx.notify();
    }

    fn dismissal_delay(&self, notification: &Notification) -> Option<u64> {
        if let Some(progress) = notification.progress {
            if !progress.is_finite() || progress < 100.0 {
                return None;
            }
            return Some(if self.prefs.enabled {
                (self.prefs.duration_seconds * 1000.0).max(0.0) as u64
            } else {
                DEFAULT_PROGRESS_DONE_MS
            });
        }
        effective_timeout(notification, &self.prefs).filter(|timeout| *timeout > 0)
    }

    fn sync_timers(&mut self, cx: &mut Context<Self>) {
        let desired: Vec<(String, Option<u64>)> = self
            .notifications
            .iter()
            .filter(|notification| !self.removing.contains_key(&notification.id))
            .map(|notification| (notification.id.clone(), self.dismissal_delay(notification)))
            .collect();
        let desired_map: HashMap<String, Option<u64>> = desired.iter().cloned().collect();
        self.timers.retain(|id, entry| {
            matches!(desired_map.get(id), Some(Some(delay)) if *delay > 0 && *delay == entry.delay)
        });
        for (id, delay) in desired {
            let Some(delay) = delay.filter(|delay| *delay > 0) else {
                continue;
            };
            if self.timers.contains_key(&id) {
                continue;
            }
            let timer_id = id.clone();
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                this.update(cx, |view, cx| view.dismiss(timer_id, cx)).ok();
            });
            self.timers.insert(id, TimerEntry { delay, _task: task });
        }
    }

    fn dismiss(&mut self, id: String, cx: &mut Context<Self>) {
        if self.removing.contains_key(&id)
            || !self
                .notifications
                .iter()
                .any(|notification| notification.id == id)
        {
            return;
        }
        let token = self.token();
        self.removing.insert(id.clone(), token);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(EXIT_CLEANUP_MS))
                .await;
            this.update(cx, |view, cx| {
                if view.removing.get(&id) != Some(&token) {
                    return;
                }
                view.removing.remove(&id);
                view.copied.remove(&id);
                notifications::remove(&id);
                view.refresh(cx);
            })
            .ok();
        })
        .detach();
    }

    fn copy_message(&mut self, id: String, message: String, cx: &mut Context<Self>) {
        if message.is_empty() || self.copied.contains_key(&id) {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(message));
        let token = self.token();
        self.copied.insert(id.clone(), token);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(COPY_FEEDBACK_MS))
                .await;
            this.update(cx, |view, cx| {
                if view.copied.get(&id) == Some(&token) {
                    view.copied.remove(&id);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn render_toast(&self, notification: &Notification, cx: &mut Context<Self>) -> AnyElement {
        let tokens = &self.tokens;
        let customized = self.prefs.enabled;
        let layout = layout_position(&self.prefs);
        let removing = self.removing.contains_key(&notification.id);
        let copied = self.copied.contains_key(&notification.id);
        let hovered = self.hovered.as_deref() == Some(notification.id.as_str());

        let has_progress = notification.progress.is_some();
        let is_done = notification
            .progress
            .is_some_and(|progress| progress.is_finite() && progress >= 100.0);
        let timeout = effective_timeout(notification, &self.prefs);
        let countdown_ms = (!has_progress)
            .then_some(timeout)
            .flatten()
            .filter(|timeout| *timeout > 0);

        let (icon_color, on_color, icon_path) = if is_done
            || notification.kind == NotificationKind::Success
        {
            (
                tokens.success,
                tokens.on_success,
                "icons/ui/status-success.svg",
            )
        } else {
            match notification.kind {
                NotificationKind::Error => {
                    (tokens.error, tokens.on_error, "icons/ui/status-error.svg")
                }
                NotificationKind::Warning => (
                    tokens.warning,
                    tokens.on_warning,
                    "icons/ui/status-warning.svg",
                ),
                NotificationKind::Info => (tokens.info, tokens.on_info, "icons/ui/status-info.svg"),
                NotificationKind::Success => (
                    tokens.success,
                    tokens.on_success,
                    "icons/ui/status-success.svg",
                ),
            }
        };

        let compact_padding = !customized || self.prefs.size == "compact";
        let (pad_t, pad_r, pad_b, pad_l) = if compact_padding {
            (9.0, 16.0, 9.0, 9.0)
        } else {
            (12.0, 18.0, 12.0, 12.0)
        };

        let title_size = if customized {
            px(self.prefs.title_size.max(1.0))
        } else {
            px(13.0)
        };
        let message_size = if customized {
            px(self.prefs.message_size.max(1.0))
        } else {
            px(11.0)
        };
        let title_weight = if customized && self.prefs.bold_title {
            tokens.font_weight_bold
        } else {
            tokens.font_weight_normal
        };
        let title_text = if customized && self.prefs.uppercase_title {
            notification.title.to_uppercase()
        } else {
            notification.title.clone()
        };

        let gloss_alpha = if hovered { 0.5 } else { 0.35 };
        let surface_gloss = tokens.surface_rgb.with_alpha(gloss_alpha);
        let surface_transparent = tokens.surface_rgb.with_alpha(0.0);
        let gloss = canvas(
            |_bounds, _window, _cx| {},
            move |bounds, _state: (), window, _cx| {
                let height = f32::from(bounds.size.height) * 0.5;
                if height <= 0.0 {
                    return;
                }
                let rect = Bounds::new(bounds.origin, size(bounds.size.width, px(height)));
                window.paint_quad(fill(
                    rect,
                    linear_gradient(
                        180.0,
                        linear_color_stop(surface_gloss, 0.0),
                        linear_color_stop(surface_transparent, 1.0),
                    ),
                ));
            },
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full();

        let ring: AnyElement = if has_progress {
            let fraction = notification.progress.unwrap_or(0.0) / 100.0;
            ring_canvas(icon_color, Rc::new(Cell::new(fraction))).into_any_element()
        } else if let Some(countdown_ms) = countdown_ms {
            let fraction = Rc::new(Cell::new(0.0));
            let animated_fraction = fraction.clone();
            ring_canvas(icon_color, fraction)
                .with_animation(
                    ElementId::Name(SharedString::from(format!(
                        "notification-ring-{}-{}",
                        notification.id, countdown_ms
                    ))),
                    Animation::new(Duration::from_millis(countdown_ms)),
                    move |ring, delta| {
                        animated_fraction.set(delta);
                        ring
                    },
                )
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let icon = div()
            .relative()
            .flex_shrink_0()
            .w(px(32.0))
            .h(px(32.0))
            .when(customized, |this| this.self_start())
            .child(ring)
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(px(3.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded_full()
                    .bg(icon_color)
                    .shadow(vec![tokens.shadow_sm.to_box_shadow()])
                    .child(svg().path(icon_path).size(px(13.0)).text_color(on_color)),
            );

        let progress_text = notification.progress.map(|progress| {
            let total = notification.total_mb;
            if let Some(total) = total.filter(|total| *total != 0.0) {
                format!(
                    "{}% · {} / {} MB",
                    progress.round(),
                    ((progress as f64 / 100.0) * total).round(),
                    total
                )
            } else {
                format!("{}%", progress.round())
            }
        });

        let title = div()
            .text_size(title_size)
            .font(tokens.font(title_weight))
            .text_color(tokens.text_primary)
            .line_height(relative(1.35))
            .when(customized, |this| this.whitespace_normal())
            .when(!customized, |this| {
                this.whitespace_nowrap().overflow_hidden().text_ellipsis()
            })
            .child(title_text);

        let message = (!notification.message.is_empty()).then(|| {
            let text = notification.message.clone();
            div()
                .id(SharedString::from(format!(
                    "notification-message-{}",
                    notification.id
                )))
                .text_size(message_size)
                .text_color(tokens.text_secondary)
                .line_height(relative(1.45))
                .when(customized, |this| {
                    this.whitespace_normal()
                        .max_h(px(196.0))
                        .overflow_y_scroll()
                })
                .when(!customized, |this| {
                    this.whitespace_nowrap().overflow_hidden().text_ellipsis()
                })
                .child(text)
        });

        let progress_sub = progress_text.map(|text| {
            div()
                .text_size(message_size)
                .text_color(if is_done {
                    tokens.success
                } else {
                    tokens.text_muted
                })
                .child(text)
        });

        let copy_button = (notification.kind == NotificationKind::Error).then(|| {
            let id = notification.id.clone();
            let message = notification.message.clone();
            let visible = hovered || copied;
            div()
                .id(SharedString::from(format!(
                    "notification-copy-{}",
                    notification.id
                )))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .w(px(24.0))
                .h(px(24.0))
                .rounded_full()
                .cursor_pointer()
                .opacity(if visible { 1.0 } else { 0.0 })
                .when(customized, |this| this.self_start().mt(px(4.0)))
                .hover(|style| style.bg(tokens.surface_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.copy_message(id.clone(), message.clone(), cx);
                    }),
                )
                .child(
                    svg()
                        .path(if copied {
                            "icons/ui/check.svg"
                        } else {
                            "icons/ui/copy.svg"
                        })
                        .size(px(14.0))
                        .text_color(if copied {
                            tokens.success
                        } else {
                            tokens.text_secondary
                        }),
                )
        });

        let card_id = notification.id.clone();
        let hover_id = notification.id.clone();
        let card = div()
            .id(SharedString::from(format!(
                "notification-{}",
                notification.id
            )))
            .relative()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(10.0))
            .pt(px(pad_t))
            .pr(px(pad_r))
            .pb(px(pad_b))
            .pl(px(pad_l))
            .rounded(px(22.0))
            .bg(tokens.toast_bg)
            .border_1()
            .border_color(tokens.toast_border)
            .shadow(vec![tokens.shadow_lg.to_box_shadow()])
            .overflow_hidden()
            .cursor_pointer()
            .when(customized, |this| this.w_full())
            .when(!customized, |this| this.max_w(relative(1.0)))
            .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                let changed = if *hovered {
                    let changed = this.hovered.as_deref() != Some(hover_id.as_str());
                    this.hovered = Some(hover_id.clone());
                    changed
                } else {
                    let changed = this.hovered.as_deref() == Some(hover_id.as_str());
                    if changed {
                        this.hovered = None;
                    }
                    changed
                };
                if changed {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.dismiss(card_id.clone(), cx);
                }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .h(px(1.0))
                    .bg(tokens.surface_rgb.with_alpha(0.18)),
            )
            .child(gloss)
            .child(icon)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(2.0))
                    .child(title)
                    .when_some(message, |this, message| this.child(message))
                    .when_some(progress_sub, |this, progress_sub| this.child(progress_sub)),
            )
            .when_some(copy_button, |this, button| this.child(button));

        let card = if removing {
            let offset_x = layout.exit_offset_x;
            let offset_y = layout.exit_offset_y;
            card.with_animation(
                ElementId::Name(SharedString::from(format!(
                    "notification-out-{}",
                    notification.id
                ))),
                Animation::new(Duration::from_millis(EXIT_MS)),
                move |this, delta| {
                    let t = (delta / 0.4).clamp(0.0, 1.0);
                    let eased = cubic_bezier(t, 0.4, 0.0, 0.6, 1.0);
                    this.opacity(1.0 - t)
                        .left(px(offset_x * eased))
                        .top(px(offset_y * eased))
                },
            )
            .into_any_element()
        } else {
            let offset_x = layout.entry_offset_x;
            let offset_y = layout.entry_offset_y;
            card.with_animation(
                ElementId::Name(SharedString::from(format!(
                    "notification-in-{}",
                    notification.id
                ))),
                Animation::new(Duration::from_millis(ENTRY_MS))
                    .with_easing(|t| cubic_bezier(t, 0.2, 0.85, 0.3, 1.0)),
                move |this, eased| {
                    this.opacity(eased)
                        .left(px(offset_x * (1.0 - eased)))
                        .top(px(offset_y * (1.0 - eased)))
                },
            )
            .into_any_element()
        };
        card
    }
}

impl Render for NotificationsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().absolute().top(px(0.0)).left(px(0.0)).size_full();
        if self.notifications.is_empty() {
            return root.into_any_element();
        }

        let customized = self.prefs.enabled;
        let layout = layout_position(&self.prefs);
        let (width, gap, padding) = if customized {
            let width = match self.prefs.size.as_str() {
                "normal" => 424.0,
                "wide" => 504.0,
                _ => 344.0,
            };
            (width, 8.0, 8.0)
        } else {
            (0.0, 15.0, 0.0)
        };
        let horizontal = match layout.horizontal {
            Horizontal::Left => "start",
            Horizontal::Center => "center",
            Horizontal::Right => "end",
        };
        let bottom = layout.bottom;

        let mut toasts: Vec<AnyElement> = Vec::new();
        let ordered: Vec<&Notification> = if bottom {
            self.notifications.iter().rev().collect()
        } else {
            self.notifications.iter().collect()
        };
        for notification in ordered {
            toasts.push(self.render_toast(notification, cx));
        }

        let mut column = div()
            .id("notification-column")
            .flex()
            .flex_col()
            .gap(px(gap))
            .max_h(relative(1.0))
            .overflow_y_scroll();
        if customized {
            column = column.w(px(width)).p(px(padding));
        }
        for toast in toasts {
            column = column.child(toast);
        }

        let outer = div()
            .absolute()
            .top(px(24.0))
            .bottom(px(24.0))
            .left(px(24.0))
            .right(px(24.0))
            .flex()
            .flex_col()
            .when(bottom, |this| this.justify_end())
            .when(!bottom, |this| this.justify_start())
            .when(horizontal == "start", |this| this.items_start())
            .when(horizontal == "center", |this| this.items_center())
            .when(horizontal == "end", |this| this.items_end())
            .child(column);

        root.child(outer).into_any_element()
    }
}

#[derive(Clone, Copy)]
enum Horizontal {
    Left,
    Center,
    Right,
}

struct LayoutPosition {
    horizontal: Horizontal,
    bottom: bool,
    entry_offset_x: f32,
    entry_offset_y: f32,
    exit_offset_x: f32,
    exit_offset_y: f32,
}

fn layout_position(prefs: &NotificationPreferences) -> LayoutPosition {
    let position = if prefs.enabled {
        prefs.position.as_str()
    } else {
        "top-right"
    };
    let horizontal = if position.ends_with("left") {
        Horizontal::Left
    } else if position.ends_with("center") {
        Horizontal::Center
    } else {
        Horizontal::Right
    };
    let bottom = position.starts_with("bottom");
    let entry_offset_x = match horizontal {
        Horizontal::Left => -24.0,
        Horizontal::Center => 0.0,
        Horizontal::Right => 28.0,
    };
    let entry_offset_y = if matches!(horizontal, Horizontal::Center) {
        if bottom { 12.0 } else { -12.0 }
    } else {
        0.0
    };
    let exit_offset_x = match horizontal {
        Horizontal::Left => -24.0,
        Horizontal::Center => 0.0,
        Horizontal::Right => 18.0,
    };
    let exit_offset_y = entry_offset_y;
    LayoutPosition {
        horizontal,
        bottom,
        entry_offset_x,
        entry_offset_y,
        exit_offset_x,
        exit_offset_y,
    }
}

fn ring_canvas(color: Hsla, fraction: Rc<Cell<f32>>) -> impl IntoElement {
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state: (), window, _cx| {
            let fraction = fraction.get().clamp(0.0, 1.0);
            if fraction <= 0.0 {
                return;
            }
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            let radius = width.min(height) / 2.0 - 1.2;
            if radius <= 0.0 {
                return;
            }
            let center_x = f32::from(bounds.left()) + width / 2.0;
            let center_y = f32::from(bounds.top()) + height / 2.0;
            let perimeter = 2.0 * std::f32::consts::PI * radius;
            let dash = perimeter * fraction;
            if dash <= 0.01 {
                return;
            }
            let mut builder =
                gpui::PathBuilder::stroke(px(1.8)).dash_array(&[px(dash), px(perimeter + 4.0)]);
            let corner = point(px(radius), px(radius));
            builder.move_to(point(px(center_x), px(center_y - radius)));
            builder.arc_to(
                corner,
                px(0.0),
                false,
                true,
                point(px(center_x + radius), px(center_y)),
            );
            builder.arc_to(
                corner,
                px(0.0),
                false,
                true,
                point(px(center_x), px(center_y + radius)),
            );
            builder.arc_to(
                corner,
                px(0.0),
                false,
                true,
                point(px(center_x - radius), px(center_y)),
            );
            builder.arc_to(
                corner,
                px(0.0),
                false,
                true,
                point(px(center_x), px(center_y - radius)),
            );
            builder.close();
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .top(px(-3.0))
    .left(px(-3.0))
    .w(px(38.0))
    .h(px(38.0))
}
