use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, App, InteractiveElement, IntoElement, MouseDownEvent,
    ParentElement, Pixels, Styled, Window, div, px,
};

use crate::components::cubic_bezier;
use crate::theme::Tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerDirection {
    Bottom,
    Top,
    Left,
    Right,
}

impl DrawerDirection {
    fn closed_translate(self) -> f32 {
        match self {
            DrawerDirection::Bottom | DrawerDirection::Right => 100.0,
            DrawerDirection::Top | DrawerDirection::Left => -100.0,
        }
    }

    fn sign(self) -> f32 {
        match self {
            DrawerDirection::Bottom | DrawerDirection::Right => 1.0,
            DrawerDirection::Top | DrawerDirection::Left => -1.0,
        }
    }

    fn is_vertical(self) -> bool {
        matches!(self, DrawerDirection::Bottom | DrawerDirection::Top)
    }
}

pub struct DrawerState {
    pub open: bool,
    pub dismissed: bool,
    pub direction: DrawerDirection,
    pub dismissible: bool,
    pub resizable: bool,
    pub close_threshold: f32,
    pub width: f32,
    min_width: f32,
    max_width: f32,
    pub translate_pct: f32,
    pub dragging: bool,
    drag_start: Pixels,
    drag_size: f32,
    pub resizing: bool,
    resize_start_x: Pixels,
    resize_start_width: f32,
    resize_next_width: f32,
    animation_id: u64,
    animation_from: f32,
    animation_to: f32,
    animation_duration: f32,
    animation_started: Instant,
}

impl Default for DrawerState {
    fn default() -> Self {
        Self {
            open: false,
            dismissed: true,
            direction: DrawerDirection::Right,
            dismissible: true,
            resizable: false,
            close_threshold: 0.25,
            width: 340.0,
            min_width: 300.0,
            max_width: 760.0,
            translate_pct: 100.0,
            dragging: false,
            drag_start: px(0.0),
            drag_size: 0.0,
            resizing: false,
            resize_start_x: px(0.0),
            resize_start_width: 340.0,
            resize_next_width: 340.0,
            animation_id: 0,
            animation_from: 100.0,
            animation_to: 0.0,
            animation_duration: 0.35,
            animation_started: Instant::now(),
        }
    }
}

impl DrawerState {
    pub fn current_pct(&self) -> f32 {
        if self.animation_id == 0 {
            return self.translate_pct;
        }
        let elapsed = self.animation_started.elapsed().as_secs_f32();
        let progress = (elapsed / self.animation_duration.max(0.001)).clamp(0.0, 1.0);
        let eased = cubic_bezier(progress, 0.32, 0.72, 0.0, 1.0);
        self.animation_from + (self.animation_to - self.animation_from) * eased
    }

    pub fn open_drawer(&mut self, direction: DrawerDirection, resizable: bool) {
        if self.open && !self.dismissed {
            return;
        }
        let closed = direction.closed_translate();
        self.direction = direction;
        self.resizable = resizable;
        self.dismissible = true;
        self.open = true;
        self.dismissed = false;
        self.dragging = false;
        self.resizing = false;
        self.translate_pct = closed;
        self.animation_id = self.animation_id.wrapping_add(1);
        self.animation_from = closed;
        self.animation_to = closed;
        self.animation_duration = 0.001;
        self.animation_started = Instant::now();
    }

    pub fn start_open(&mut self) {
        if !self.open {
            return;
        }
        let from = self.current_pct();
        self.animation_id = self.animation_id.wrapping_add(1);
        self.animation_from = from;
        self.animation_to = 0.0;
        self.animation_duration = 0.35;
        self.animation_started = Instant::now();
    }

    pub fn close_drawer(&mut self) {
        if !self.dismissible || !self.open {
            return;
        }
        let from = self.current_pct();
        self.open = false;
        self.dragging = false;
        self.resizing = false;
        self.animation_id = self.animation_id.wrapping_add(1);
        self.animation_from = from;
        self.animation_to = self.direction.closed_translate();
        self.animation_duration = 0.25;
        self.animation_started = Instant::now();
    }

    pub fn normalize_animation(&mut self, pct: f32) {
        self.translate_pct = pct;
        self.animation_id = self.animation_id.wrapping_add(1);
        self.animation_from = pct;
        self.animation_to = pct;
        self.animation_duration = 0.001;
        self.animation_started = Instant::now();
    }

    pub fn animate_to(&mut self, to: f32, duration: f32) {
        let from = self.translate_pct;
        self.animation_id = self.animation_id.wrapping_add(1);
        self.animation_from = from;
        self.animation_to = to;
        self.animation_duration = duration;
        self.animation_started = Instant::now();
    }

    pub fn handle_drag_start(&mut self, x: f32, y: f32, viewport_width: f32, viewport_height: f32) {
        if !self.open || !self.dismissible || self.dragging || self.resizing {
            return;
        }
        self.drag_size = if self.direction.is_vertical() {
            (viewport_height * 0.85).max(1.0)
        } else {
            self.width.min(viewport_width * 0.9).max(1.0)
        };
        self.drag_start = px(if self.direction.is_vertical() { y } else { x });
        let pct = self.current_pct();
        self.normalize_animation(pct);
        self.dragging = true;
    }

    pub fn handle_drag_move(&mut self, x: f32, y: f32, viewport_height: f32) {
        if !self.dragging {
            return;
        }
        let current = px(if self.direction.is_vertical() { y } else { x });
        let delta = f32::from(current - self.drag_start);
        let dragged = delta * self.direction.sign();
        let size = if self.direction.is_vertical() {
            (viewport_height * 0.85).max(self.drag_size)
        } else {
            self.drag_size
        };
        self.translate_pct = (dragged / size.max(1.0) * 100.0).max(0.0);
    }

    pub fn handle_drag_end(&mut self, x: f32, y: f32, viewport_height: f32) -> bool {
        if !self.dragging {
            return false;
        }
        let current = px(if self.direction.is_vertical() { y } else { x });
        let delta = f32::from(current - self.drag_start);
        let size = if self.direction.is_vertical() {
            (viewport_height * 0.85).max(self.drag_size)
        } else {
            self.drag_size
        };
        let dragged_pct = self.translate_pct;
        self.dragging = false;
        self.normalize_animation(dragged_pct);
        if (delta * self.direction.sign()) / size.max(1.0) > self.close_threshold {
            true
        } else {
            self.animate_to(0.0, 0.35);
            false
        }
    }

    pub fn set_width_bounds(&mut self, min_width: f32, max_width: f32) {
        self.min_width = min_width.min(max_width);
        self.max_width = max_width.max(self.min_width);
        self.width = self.width.clamp(self.min_width, self.max_width);
    }

    fn clamp_width(&self, width: f32, viewport_width: f32) -> f32 {
        let max = self.max_width.min(viewport_width * 0.9);
        let min = self.min_width.min(max);
        width.clamp(min, max)
    }

    pub fn handle_resize_start(&mut self, x: f32) {
        if !self.resizable || self.direction.is_vertical() || !self.open || self.resizing {
            return;
        }
        let pct = self.current_pct();
        self.normalize_animation(pct);
        self.dragging = false;
        self.resizing = true;
        self.resize_start_x = px(x);
        self.resize_start_width = self.width;
        self.resize_next_width = self.width;
    }

    pub fn handle_resize_move(&mut self, x: f32, viewport_width: f32) {
        if !self.resizing {
            return;
        }
        let direction_sign = if self.direction == DrawerDirection::Right {
            -1.0
        } else {
            1.0
        };
        let delta = x - f32::from(self.resize_start_x);
        self.resize_next_width = self.clamp_width(
            self.resize_start_width + delta * direction_sign,
            viewport_width,
        );
        self.width = self.resize_next_width;
    }

    pub fn handle_resize_end(&mut self) {
        if !self.resizing {
            return;
        }
        self.resizing = false;
        self.width = self.resize_next_width;
        let pct = self.current_pct();
        self.normalize_animation(pct);
    }

    pub fn resize_step(&mut self, amount: f32, viewport_width: f32) {
        if !self.resizable || self.direction.is_vertical() {
            return;
        }
        let direction_sign = if self.direction == DrawerDirection::Right {
            -1.0
        } else {
            1.0
        };
        self.width = self.clamp_width(self.width + amount * direction_sign, viewport_width);
    }
}

pub struct DrawerHandlers {
    pub on_close: std::rc::Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_drag_start: std::rc::Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>,
    pub on_resize_start: std::rc::Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>,
    pub on_resize_step: std::rc::Rc<dyn Fn(f32, &mut Window, &mut App)>,
}

pub fn render(
    tokens: &Tokens,
    state: &DrawerState,
    handlers: &DrawerHandlers,
    viewport_width: f32,
    viewport_height: f32,
    content: AnyElement,
) -> Option<AnyElement> {
    if state.dismissed {
        return None;
    }
    let animated = !state.dragging && !state.resizing;
    let from = state.animation_from;
    let to = state.animation_to;
    let duration = state.animation_duration;
    let initial_pct = if animated { from } else { state.translate_pct };
    let overlay_opacity = (1.0 - initial_pct.abs() / 100.0).max(0.0);
    let overlay_color = tokens.bg_overlay;
    let close = handlers.on_close.clone();

    let overlay = div()
        .id("drawer-overlay")
        .occlude()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .bg(overlay_color.opacity(overlay_opacity))
        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
            close(window, cx)
        });
    let overlay = if animated {
        overlay
            .with_animation(
                ("drawer-overlay-anim", state.animation_id as usize),
                Animation::new(Duration::from_secs_f32(duration.min(0.25)))
                    .with_easing(|t| cubic_bezier(t, 0.25, 0.1, 0.25, 1.0)),
                move |this, progress| {
                    let pct = from + (to - from) * progress;
                    let opacity = (1.0 - pct.abs() / 100.0).max(0.0);
                    this.bg(overlay_color.opacity(opacity))
                },
            )
            .into_any_element()
    } else {
        overlay.into_any_element()
    };

    let offset = initial_pct / 100.0;
    let width = state
        .clamp_width(state.width, viewport_width)
        .min(viewport_width * 0.9);
    let direction = state.direction;
    let panel = match direction {
        DrawerDirection::Right => div()
            .id("drawer-panel")
            .occlude()
            .absolute()
            .top(px(0.0))
            .right(px(-width * offset))
            .h_full()
            .w(px(width))
            .bg(tokens.bg_sidebar)
            .border_l_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .shadow(vec![tokens.shadow_lg.to_box_shadow()])
            .flex()
            .flex_col()
            .overflow_hidden(),
        DrawerDirection::Left => div()
            .id("drawer-panel")
            .occlude()
            .absolute()
            .top(px(0.0))
            .left(px(width * offset))
            .h_full()
            .w(px(width))
            .bg(tokens.bg_sidebar)
            .border_r_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .shadow(vec![tokens.shadow_lg.to_box_shadow()])
            .flex()
            .flex_col()
            .overflow_hidden(),
        DrawerDirection::Bottom => div()
            .id("drawer-panel")
            .occlude()
            .absolute()
            .left(px(0.0))
            .bottom(px(-viewport_height * 0.85 * offset))
            .w_full()
            .max_h(px(viewport_height * 0.85))
            .bg(tokens.bg_sidebar)
            .border_t_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .shadow(vec![tokens.shadow_lg.to_box_shadow()])
            .flex()
            .flex_col()
            .overflow_hidden(),
        DrawerDirection::Top => div()
            .id("drawer-panel")
            .occlude()
            .absolute()
            .left(px(0.0))
            .top(px(viewport_height * 0.85 * offset))
            .w_full()
            .max_h(px(viewport_height * 0.85))
            .bg(tokens.bg_sidebar)
            .border_b_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .shadow(vec![tokens.shadow_lg.to_box_shadow()])
            .flex()
            .flex_col()
            .overflow_hidden(),
    };

    let drag_start = handlers.on_drag_start.clone();
    let panel = panel
        .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
            drag_start(event, window, cx)
        })
        .child(content);

    let resize_start = handlers.on_resize_start.clone();
    let resize_step = handlers.on_resize_step.clone();
    let panel = if state.resizable && !state.direction.is_vertical() {
        let handle_left = state.direction == DrawerDirection::Right;
        let group = gpui::SharedString::from("drawer-resize-handle");
        let hover_bg = tokens.accent_rgb.with_alpha(0.06);
        let accent = tokens.accent;
        let border = tokens.border;
        let handle = div()
            .id(group.clone())
            .group(group.clone())
            .occlude()
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .when(handle_left, |this| this.left(px(0.0)))
            .when(!handle_left, |this| this.right(px(0.0)))
            .w(px(14.0))
            .cursor_col_resize()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |style| style.bg(hover_bg))
            .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                cx.stop_propagation();
                resize_start(event, window, cx)
            })
            .on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "arrowleft" {
                    resize_step(-24.0, window, cx);
                } else if event.keystroke.key == "arrowright" {
                    resize_step(24.0, window, cx);
                }
            })
            .child(
                div()
                    .w(px(3.0))
                    .h(px(44.0))
                    .rounded_full()
                    .bg(border)
                    .opacity(0.55)
                    .group_hover(group, move |style| style.bg(accent).opacity(1.0)),
            );
        panel.child(handle)
    } else {
        panel
    };

    let panel = if animated {
        panel
            .with_animation(
                ("drawer-panel-anim", state.animation_id as usize),
                Animation::new(Duration::from_secs_f32(duration))
                    .with_easing(|t| cubic_bezier(t, 0.32, 0.72, 0.0, 1.0)),
                move |this, progress| {
                    let pct = from + (to - from) * progress;
                    let offset = pct / 100.0;
                    match direction {
                        DrawerDirection::Right => this.right(px(-width * offset)),
                        DrawerDirection::Left => this.left(px(width * offset)),
                        DrawerDirection::Bottom => {
                            this.bottom(px(-viewport_height * 0.85 * offset))
                        }
                        DrawerDirection::Top => this.top(px(viewport_height * 0.85 * offset)),
                    }
                },
            )
            .into_any_element()
    } else {
        panel.into_any_element()
    };

    Some(
        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .child(overlay)
            .child(panel)
            .into_any_element(),
    )
}
