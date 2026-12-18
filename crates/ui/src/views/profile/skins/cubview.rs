use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, ParentElement, Render, RenderImage, ScrollDelta, ScrollEvent,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px,
};

use super::fresh_eyes::{
    EYE_GAP_LEAST, EYE_GAP_MORE, EYE_STEPS, EYES_AT_REST, EyesPose, EyesRng, LiveEyes,
    eye_patches_of, move_of, pose_at, pose_key_of, read_eye_copy,
};
use super::spinner;
use super::texture::{self, SkinModel, Texture, TextureSource};
use crate::services::tasks;
use crate::theme::Tokens;

const DEFAULT_DISTANCE: f32 = 55.0;
const MIN_DISTANCE: f32 = 26.0;
const MAX_DISTANCE: f32 = 120.0;
const TURN_SPEED: f32 = 0.85;
const SWAY_SPEED: f32 = 2.2;
const IDLE_DURATION: Duration = Duration::from_millis(3000);
const HIGH_OUTPUT: u32 = 256;
const LOW_OUTPUT: u32 = 192;
const HIGH_SUPERSAMPLE: u32 = 2;
const LOW_SUPERSAMPLE: u32 = 1;
const ANIMATION_MS: u64 = 55;
const LIGHT_DIRECTION: [f32; 3] = [0.2815, 0.5228, 0.8048];

static NEXT_VIEW_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewerQuality {
    Low,
    High,
}

pub(super) fn viewer_prefs() -> (bool, ViewerQuality) {
    let saved = crate::services::instances::load_saved_settings();
    let animated = !saved
        .get("disable_skin3d_animations")
        .copied()
        .unwrap_or(false);
    let quality = if saved.get("reduce_skin3d_quality").copied().unwrap_or(false) {
        ViewerQuality::Low
    } else {
        ViewerQuality::High
    };
    (animated, quality)
}

#[derive(Clone)]
pub struct CubViewProps {
    pub skin: Option<TextureSource>,
    pub cape: Option<TextureSource>,
    pub model: SkinModel,
    pub animated: bool,
    pub interactive: bool,
    pub quality: ViewerQuality,
    pub rotate: bool,
    pub eyes: bool,
    pub on_eyes_found: Option<Rc<dyn Fn(bool, &mut App)>>,
}

pub struct CubView {
    id: SharedString,
    tokens: Tokens,
    props: CubViewProps,
    skin_tex: Option<Arc<Texture>>,
    cape_tex: Option<Arc<Texture>>,
    frame: Option<Arc<RenderImage>>,
    loading: bool,
    error: Option<String>,
    source_generation: u64,
    render_generation: u64,
    render_in_flight: bool,
    pending_render: bool,
    anim_generation: u64,
    eyes_generation: u64,
    live_eyes: Option<LiveEyes>,
    eyes_pose: EyesPose,
    eyes_reported: Option<bool>,
    yaw: f32,
    pitch: f32,
    distance: f32,
    sway_phase: f32,
    dragging: bool,
    last_drag_x: f32,
    last_drag_y: f32,
    last_tick: Instant,
    last_activity: Instant,
    idle: bool,
}

impl CubView {
    pub fn new(_cx: &mut Context<Self>, tokens: Tokens) -> Self {
        let id = NEXT_VIEW_ID.fetch_add(1, Ordering::Relaxed);
        Self {
            id: SharedString::from(format!("cubview-{id}")),
            tokens,
            props: CubViewProps {
                skin: None,
                cape: None,
                model: SkinModel::Classic,
                animated: true,
                interactive: true,
                quality: ViewerQuality::High,
                rotate: true,
                eyes: false,
                on_eyes_found: None,
            },
            skin_tex: None,
            cape_tex: None,
            frame: None,
            loading: false,
            error: None,
            source_generation: 0,
            render_generation: 0,
            render_in_flight: false,
            pending_render: false,
            anim_generation: 0,
            eyes_generation: 0,
            live_eyes: None,
            eyes_pose: EYES_AT_REST,
            eyes_reported: None,
            yaw: 0.0,
            pitch: 0.0,
            distance: DEFAULT_DISTANCE,
            sway_phase: 0.0,
            dragging: false,
            last_drag_x: 0.0,
            last_drag_y: 0.0,
            last_tick: Instant::now(),
            last_activity: Instant::now(),
            idle: false,
        }
    }

    pub fn set_props(&mut self, props: CubViewProps, reload: bool, cx: &mut Context<Self>) {
        let source_changed =
            reload || props.skin != self.props.skin || props.cape != self.props.cape;
        let model_changed = props.model != self.props.model;
        let quality_changed = props.quality != self.props.quality;
        let animation_changed = props.animated != self.props.animated;
        let rotate_changed = props.rotate != self.props.rotate;
        let eyes_changed = props.eyes != self.props.eyes;
        self.props = props;
        if source_changed {
            self.start_load(cx);
        } else if model_changed || quality_changed {
            self.request_render(cx);
            if animation_changed {
                self.restart_animation(cx);
                self.restart_eyes(cx);
            }
        } else if animation_changed || eyes_changed {
            if animation_changed {
                self.restart_animation(cx);
            }
            if !self.props.eyes || !self.props.animated {
                self.stop_eyes_pose(cx);
            } else {
                self.restart_eyes(cx);
            }
        } else if rotate_changed {
            self.restart_animation(cx);
        }
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.source_generation = self.source_generation.wrapping_add(1);
        self.render_generation = self.render_generation.wrapping_add(1);
        self.anim_generation = self.anim_generation.wrapping_add(1);
        self.eyes_generation = self.eyes_generation.wrapping_add(1);
        self.props.skin = None;
        self.props.cape = None;
        self.skin_tex = None;
        self.cape_tex = None;
        self.frame = None;
        self.loading = false;
        self.error = None;
        self.render_in_flight = false;
        self.pending_render = false;
        self.live_eyes = None;
        self.eyes_pose = EYES_AT_REST;
        self.eyes_reported = None;
        self.idle = false;
        cx.notify();
    }

    fn report_eyes(&mut self, found: bool, cx: &mut Context<Self>) {
        if self.eyes_reported == Some(found) {
            return;
        }
        self.eyes_reported = Some(found);
        if let Some(callback) = self.props.on_eyes_found.clone() {
            cx.defer(move |cx| callback(found, cx));
        }
    }

    fn set_live_eyes(&mut self, live_eyes: Option<LiveEyes>, cx: &mut Context<Self>) {
        self.eyes_generation = self.eyes_generation.wrapping_add(1);
        let found = live_eyes.is_some();
        self.live_eyes = live_eyes;
        self.eyes_pose = EYES_AT_REST;
        self.report_eyes(found, cx);
    }

    fn stop_eyes_pose(&mut self, cx: &mut Context<Self>) {
        self.eyes_generation = self.eyes_generation.wrapping_add(1);
        if self.eyes_pose != EYES_AT_REST {
            self.eyes_pose = EYES_AT_REST;
            self.request_render(cx);
        }
    }

    fn start_load(&mut self, cx: &mut Context<Self>) {
        self.source_generation = self.source_generation.wrapping_add(1);
        let token = self.source_generation;
        self.anim_generation = self.anim_generation.wrapping_add(1);
        self.eyes_generation = self.eyes_generation.wrapping_add(1);
        self.live_eyes = None;
        self.eyes_pose = EYES_AT_REST;
        self.error = None;
        self.skin_tex = None;
        self.cape_tex = None;
        let Some(skin_source) = self.props.skin.clone() else {
            self.frame = None;
            self.loading = false;
            self.report_eyes(false, cx);
            cx.notify();
            return;
        };
        self.loading = true;
        self.frame = None;
        cx.notify();
        let cape_source = self.props.cape.clone();
        let handle = tasks::spawn(async move {
            let skin = load_source(&skin_source).await?;
            let cape = match cape_source {
                Some(source) => load_source(&source).await.ok(),
                None => None,
            };
            Ok::<_, String>((skin, cape))
        });
        cx.spawn(async move |this, cx| {
            let result = match handle.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            this.update(cx, |view, cx| {
                if view.source_generation != token {
                    return;
                }
                view.loading = false;
                match result {
                    Ok((skin, cape)) => {
                        let live = read_eye_copy(&skin.rgba, skin.width, skin.height);
                        view.skin_tex = Some(skin);
                        view.cape_tex = cape;
                        view.error = None;
                        view.set_live_eyes(live, cx);
                        view.request_render(cx);
                        view.restart_animation(cx);
                        view.restart_eyes(cx);
                    }
                    Err(error) => {
                        view.skin_tex = None;
                        view.cape_tex = None;
                        view.frame = None;
                        view.set_live_eyes(None, cx);
                        view.error = Some(error);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn request_render(&mut self, cx: &mut Context<Self>) {
        let Some(skin) = self.skin_tex.clone() else {
            return;
        };
        if self.render_in_flight {
            self.pending_render = true;
            return;
        }
        self.render_in_flight = true;
        self.pending_render = false;
        self.render_generation = self.render_generation.wrapping_add(1);
        let token = self.render_generation;
        let source_token = self.source_generation;
        let cape = self.cape_tex.clone();
        let model = self.props.model;
        let quality = self.props.quality;
        let yaw = self.yaw + self.sway_offset();
        let pitch = self.pitch;
        let distance = self.distance;
        let eyes = if self.props.eyes && self.props.animated {
            self.live_eyes.clone().map(|live| (live, self.eyes_pose))
        } else {
            None
        };
        let handle = tasks::spawn_blocking(move || {
            let (output_size, supersample) = match quality {
                ViewerQuality::High => (HIGH_OUTPUT, HIGH_SUPERSAMPLE),
                ViewerQuality::Low => (LOW_OUTPUT, LOW_SUPERSAMPLE),
            };
            render_frame(&FrameRequest {
                skin: &skin,
                cape: cape.as_deref(),
                model,
                yaw,
                pitch,
                distance,
                output_size,
                supersample,
                eyes: eyes.as_ref().map(|(live, pose)| (live, *pose)),
            })
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |view, cx| {
                if view.source_generation != source_token || view.render_generation != token {
                    view.render_in_flight = false;
                    return;
                }
                view.render_in_flight = false;
                match result {
                    Ok((rgba, size)) => {
                        view.frame = Some(texture::render_image_from_rgba(rgba, size, size));
                    }
                    Err(error) => {
                        view.error = Some(error.to_string());
                    }
                }
                let again = view.pending_render;
                view.pending_render = false;
                if again && view.skin_tex.is_some() {
                    view.request_render(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn sway_offset(&self) -> f32 {
        if !self.props.rotate && self.props.animated {
            0.10 * self.sway_phase.sin()
        } else {
            0.0
        }
    }

    fn restart_animation(&mut self, cx: &mut Context<Self>) {
        self.anim_generation = self.anim_generation.wrapping_add(1);
        let token = self.anim_generation;
        self.idle = false;
        self.last_tick = Instant::now();
        self.last_activity = Instant::now();
        if !self.props.animated || self.skin_tex.is_none() {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(ANIMATION_MS))
                    .await;
                let keep = this
                    .update(cx, |view, cx| {
                        if view.anim_generation != token {
                            return false;
                        }
                        if !view.props.animated || view.skin_tex.is_none() {
                            return false;
                        }
                        if view.last_activity.elapsed() >= IDLE_DURATION && !view.dragging {
                            view.idle = true;
                            view.eyes_generation = view.eyes_generation.wrapping_add(1);
                            if view.eyes_pose != EYES_AT_REST {
                                view.eyes_pose = EYES_AT_REST;
                                view.request_render(cx);
                            }
                            return false;
                        }
                        let now = Instant::now();
                        let dt = now
                            .duration_since(view.last_tick)
                            .as_secs_f32()
                            .clamp(0.0, 0.15);
                        view.last_tick = now;
                        if view.props.rotate {
                            if !view.dragging {
                                view.yaw += dt * TURN_SPEED;
                            }
                        } else {
                            view.sway_phase += dt * SWAY_SPEED;
                        }
                        view.request_render(cx);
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

    fn restart_eyes(&mut self, cx: &mut Context<Self>) {
        self.eyes_generation = self.eyes_generation.wrapping_add(1);
        let token = self.eyes_generation;
        if !self.props.animated || !self.props.eyes || self.skin_tex.is_none() {
            return;
        }
        let Some(rows) = self.live_eyes.as_ref().map(|eyes| eyes.rows.len()) else {
            return;
        };
        if rows == 0 {
            return;
        }
        let seed = (SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0))
            ^ token.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut rng = EyesRng::new(seed);
        cx.spawn(async move |this, cx| {
            loop {
                let gap = EYE_GAP_LEAST + rng.next_f32() * EYE_GAP_MORE;
                cx.background_executor()
                    .timer(Duration::from_millis(gap as u64))
                    .await;
                let active_rows = this
                    .update(cx, |view, _cx| {
                        if view.eyes_generation != token
                            || view.idle
                            || !view.props.eyes
                            || !view.props.animated
                        {
                            return None;
                        }
                        view.live_eyes.as_ref().map(|eyes| eyes.rows.len())
                    })
                    .ok()
                    .flatten();
                let Some(rows) = active_rows else {
                    break;
                };
                let keys = move_of(rows, || rng.next_f32());
                let end = keys.last().map(|key| key.at).unwrap_or(0.0);
                let start = Instant::now();
                loop {
                    let time = start.elapsed().as_secs_f32() * 1000.0;
                    let pose = pose_at(&keys, time.min(end));
                    let keep = this
                        .update(cx, |view, cx| {
                            if view.eyes_generation != token
                                || view.idle
                                || !view.props.eyes
                                || !view.props.animated
                            {
                                return false;
                            }
                            let Some(rows) = view.live_eyes.as_ref().map(|eyes| eyes.rows.len())
                            else {
                                return false;
                            };
                            if pose_key_of(view.eyes_pose, rows) != pose_key_of(pose, rows) {
                                view.eyes_pose = pose;
                                view.request_render(cx);
                            }
                            true
                        })
                        .unwrap_or(false);
                    if !keep {
                        return;
                    }
                    if time >= end {
                        break;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(16))
                        .await;
                }
            }
        })
        .detach();
    }

    fn wake(&mut self, cx: &mut Context<Self>) {
        self.last_activity = Instant::now();
        if self.idle {
            self.idle = false;
            self.restart_animation(cx);
            self.restart_eyes(cx);
        }
    }
}

async fn load_source(source: &TextureSource) -> Result<Arc<Texture>, String> {
    match source {
        TextureSource::Url(url) => texture::load_url(url).await,
        TextureSource::File(path) => {
            let path = path.clone();
            tasks::spawn_blocking(move || texture::load_file(&path))
                .await
                .map_err(|error| error.to_string())?
        }
        TextureSource::Image(image) => Texture::from_render_image(image)
            .map(Arc::new)
            .ok_or_else(|| "No se pudo leer la textura".to_string()),
    }
}

impl Render for CubView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens.clone();
        let interactive = self.props.interactive;
        let loading = self.loading;
        let error = self.error.clone();
        let frame = self.frame.clone();
        let mut root = div()
            .id(self.id.clone())
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .min_w(px(180.0))
            .min_h(px(260.0))
            .overflow_hidden();
        if interactive {
            root = root
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.wake(cx);
                        this.dragging = true;
                        this.last_drag_x = f32::from(event.position.x);
                        this.last_drag_y = f32::from(event.position.y);
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                    if !this.dragging {
                        if this.idle {
                            this.wake(cx);
                            cx.notify();
                        }
                        return;
                    }
                    cx.stop_propagation();
                    let x = f32::from(event.position.x);
                    let y = f32::from(event.position.y);
                    let dx = x - this.last_drag_x;
                    let dy = y - this.last_drag_y;
                    this.last_drag_x = x;
                    this.last_drag_y = y;
                    this.yaw -= dx * 0.012;
                    this.pitch = (this.pitch + dy * 0.008).clamp(-0.85, 0.85);
                    this.wake(cx);
                    this.request_render(cx);
                    cx.notify();
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                        if this.dragging {
                            this.dragging = false;
                            this.wake(cx);
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                        if this.dragging {
                            this.dragging = false;
                            this.wake(cx);
                            cx.notify();
                        }
                    }),
                )
                .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                    cx.stop_propagation();
                    let delta = match event.delta {
                        ScrollDelta::Pixels(delta) => f32::from(delta.y),
                        ScrollDelta::Lines(delta) => delta.y * 10.0,
                    };
                    this.distance =
                        (this.distance - delta * 0.05).clamp(MIN_DISTANCE, MAX_DISTANCE);
                    this.wake(cx);
                    this.request_render(cx);
                    cx.notify();
                }))
                .on_hover(cx.listener(|this, hovered, _window, cx| {
                    if *hovered && this.idle {
                        this.wake(cx);
                        cx.notify();
                    }
                }));
        }
        let content = div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .size_full();
        let content = match frame {
            Some(frame) => content.child(
                img(frame)
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .when(loading, |this| this.opacity(0.2)),
            ),
            None => content,
        };
        root = root.child(content);
        if loading {
            root = root.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(spinner(tokens.accent, 24.0)),
            );
        }
        if let Some(error) = error {
            root = root.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(12.0))
                    .text_center()
                    .text_size(px(10.5))
                    .text_color(tokens.error)
                    .bg(tokens.bg_card)
                    .rounded(tokens.radius)
                    .child(error),
            );
        }
        root
    }
}

#[derive(Clone, Copy)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl Vec3 {
    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }

    fn mul(self, scale: f32) -> Self {
        Self::new(self.x * scale, self.y * scale, self.z * scale)
    }

    fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    fn normalize(self) -> Self {
        let length = self.length();
        if length > 1e-6 {
            self.mul(1.0 / length)
        } else {
            Self::new(0.0, 0.0, 0.0)
        }
    }
}

struct Face {
    verts: [Vec3; 4],
    uvs: [(f32, f32); 4],
    uv_rect: (f32, f32, f32, f32),
    normal: Vec3,
    cull: bool,
    overlay: bool,
}

fn push_face(
    faces: &mut Vec<Face>,
    normal: Vec3,
    verts: [Vec3; 4],
    uvs: [(f32, f32); 4],
    cull: bool,
    overlay: bool,
) {
    let min_u = uvs.iter().map(|(u, _)| *u).fold(f32::INFINITY, f32::min);
    let max_u = uvs
        .iter()
        .map(|(u, _)| *u)
        .fold(f32::NEG_INFINITY, f32::max);
    let min_v = uvs.iter().map(|(_, v)| *v).fold(f32::INFINITY, f32::min);
    let max_v = uvs
        .iter()
        .map(|(_, v)| *v)
        .fold(f32::NEG_INFINITY, f32::max);
    faces.push(Face {
        verts,
        uvs,
        uv_rect: (min_u, min_v, max_u, max_v),
        normal: normal.normalize(),
        cull,
        overlay,
    });
}

fn add_box(
    faces: &mut Vec<Face>,
    min: Vec3,
    max: Vec3,
    origin: (f32, f32),
    dims: (f32, f32, f32),
    inflate: f32,
    overlay: bool,
) {
    let center = Vec3::new(
        (min.x + max.x) * 0.5,
        (min.y + max.y) * 0.5,
        (min.z + max.z) * 0.5,
    );
    let half = Vec3::new(
        (max.x - min.x) * 0.5 + inflate,
        (max.y - min.y) * 0.5 + inflate,
        (max.z - min.z) * 0.5 + inflate,
    );
    let x0 = center.x - half.x;
    let x1 = center.x + half.x;
    let y0 = center.y - half.y;
    let y1 = center.y + half.y;
    let z0 = center.z - half.z;
    let z1 = center.z + half.z;
    let (u0, v0) = origin;
    let (w, h, d) = dims;
    let top = (u0 + d, u0 + d + w);
    let bottom = (u0 + d + w, u0 + d + w + w);
    let right = (u0, u0 + d);
    let front = (u0 + d, u0 + d + w);
    let left = (u0 + d + w, u0 + d + w + d);
    let back = (u0 + d + w + d, u0 + d + w + d + w);
    let row_top = (v0, v0 + d);
    let row_side = (v0 + d, v0 + d + h);
    let cull = !overlay;
    push_face(
        faces,
        Vec3::new(0.0, 1.0, 0.0),
        [
            Vec3::new(x0, y1, z0),
            Vec3::new(x1, y1, z0),
            Vec3::new(x1, y1, z1),
            Vec3::new(x0, y1, z1),
        ],
        [
            (top.0, row_top.0),
            (top.1, row_top.0),
            (top.1, row_top.1),
            (top.0, row_top.1),
        ],
        cull,
        overlay,
    );
    push_face(
        faces,
        Vec3::new(0.0, -1.0, 0.0),
        [
            Vec3::new(x0, y0, z1),
            Vec3::new(x1, y0, z1),
            Vec3::new(x1, y0, z0),
            Vec3::new(x0, y0, z0),
        ],
        [
            (bottom.0, row_top.0),
            (bottom.1, row_top.0),
            (bottom.1, row_top.1),
            (bottom.0, row_top.1),
        ],
        cull,
        overlay,
    );
    push_face(
        faces,
        Vec3::new(-1.0, 0.0, 0.0),
        [
            Vec3::new(x0, y1, z0),
            Vec3::new(x0, y1, z1),
            Vec3::new(x0, y0, z1),
            Vec3::new(x0, y0, z0),
        ],
        [
            (right.0, row_side.0),
            (right.1, row_side.0),
            (right.1, row_side.1),
            (right.0, row_side.1),
        ],
        cull,
        overlay,
    );
    push_face(
        faces,
        Vec3::new(0.0, 0.0, 1.0),
        [
            Vec3::new(x0, y1, z1),
            Vec3::new(x1, y1, z1),
            Vec3::new(x1, y0, z1),
            Vec3::new(x0, y0, z1),
        ],
        [
            (front.0, row_side.0),
            (front.1, row_side.0),
            (front.1, row_side.1),
            (front.0, row_side.1),
        ],
        cull,
        overlay,
    );
    push_face(
        faces,
        Vec3::new(1.0, 0.0, 0.0),
        [
            Vec3::new(x1, y1, z1),
            Vec3::new(x1, y1, z0),
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y0, z1),
        ],
        [
            (left.0, row_side.0),
            (left.1, row_side.0),
            (left.1, row_side.1),
            (left.0, row_side.1),
        ],
        cull,
        overlay,
    );
    push_face(
        faces,
        Vec3::new(0.0, 0.0, -1.0),
        [
            Vec3::new(x1, y1, z0),
            Vec3::new(x0, y1, z0),
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y0, z0),
        ],
        [
            (back.0, row_side.0),
            (back.1, row_side.0),
            (back.1, row_side.1),
            (back.0, row_side.1),
        ],
        cull,
        overlay,
    );
}

fn add_cape(faces: &mut Vec<Face>) {
    let tilt = 10.8_f32.to_radians();
    let pivot_y = 8.0;
    let rotate = |x: f32, y: f32, z: f32| -> Vec3 {
        let dy = y - pivot_y;
        Vec3::new(x, pivot_y + dy * tilt.cos(), z + dy * tilt.sin())
    };
    let uvs = [(0.0, 0.0), (10.0, 0.0), (10.0, 16.0), (0.0, 16.0)];
    let back_z = -2.9;
    let back = [
        rotate(5.0, 8.0, back_z),
        rotate(-5.0, 8.0, back_z),
        rotate(-5.0, -8.0, back_z),
        rotate(5.0, -8.0, back_z),
    ];
    push_face(faces, Vec3::new(0.0, 0.0, -1.0), back, uvs, true, true);
    let front_z = -2.72;
    let front = [
        rotate(-5.0, 8.0, front_z),
        rotate(5.0, 8.0, front_z),
        rotate(5.0, -8.0, front_z),
        rotate(-5.0, -8.0, front_z),
    ];
    push_face(faces, Vec3::new(0.0, 0.0, 1.0), front, uvs, true, true);
}

fn build_faces(model: SkinModel) -> Vec<Face> {
    let mut faces = Vec::with_capacity(72);
    let arm_width = if model == SkinModel::Slim { 3.0 } else { 4.0 };
    add_box(
        &mut faces,
        Vec3::new(-4.0, 8.0, -4.0),
        Vec3::new(4.0, 16.0, 4.0),
        (0.0, 0.0),
        (8.0, 8.0, 8.0),
        0.0,
        false,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0, 8.0, -4.0),
        Vec3::new(4.0, 16.0, 4.0),
        (32.0, 0.0),
        (8.0, 8.0, 8.0),
        0.5,
        true,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0, -4.0, -2.0),
        Vec3::new(4.0, 8.0, 2.0),
        (16.0, 16.0),
        (8.0, 12.0, 4.0),
        0.0,
        false,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0, -4.0, -2.0),
        Vec3::new(4.0, 8.0, 2.0),
        (16.0, 32.0),
        (8.0, 12.0, 4.0),
        0.25,
        true,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0 - arm_width, -4.0, -2.0),
        Vec3::new(-4.0, 8.0, 2.0),
        (40.0, 16.0),
        (arm_width, 12.0, 4.0),
        0.0,
        false,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0 - arm_width, -4.0, -2.0),
        Vec3::new(-4.0, 8.0, 2.0),
        (40.0, 32.0),
        (arm_width, 12.0, 4.0),
        0.25,
        true,
    );
    add_box(
        &mut faces,
        Vec3::new(4.0, -4.0, -2.0),
        Vec3::new(4.0 + arm_width, 8.0, 2.0),
        (32.0, 48.0),
        (arm_width, 12.0, 4.0),
        0.0,
        false,
    );
    add_box(
        &mut faces,
        Vec3::new(4.0, -4.0, -2.0),
        Vec3::new(4.0 + arm_width, 8.0, 2.0),
        (48.0, 48.0),
        (arm_width, 12.0, 4.0),
        0.25,
        true,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0, -16.0, -2.0),
        Vec3::new(0.0, -4.0, 2.0),
        (0.0, 16.0),
        (4.0, 12.0, 4.0),
        0.0,
        false,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0, -16.0, -2.0),
        Vec3::new(0.0, -4.0, 2.0),
        (0.0, 32.0),
        (4.0, 12.0, 4.0),
        0.25,
        true,
    );
    add_box(
        &mut faces,
        Vec3::new(0.0, -16.0, -2.0),
        Vec3::new(4.0, -4.0, 2.0),
        (16.0, 48.0),
        (4.0, 12.0, 4.0),
        0.0,
        false,
    );
    add_box(
        &mut faces,
        Vec3::new(0.0, -16.0, -2.0),
        Vec3::new(4.0, -4.0, 2.0),
        (0.0, 48.0),
        (4.0, 12.0, 4.0),
        0.25,
        true,
    );
    faces
}

struct Camera {
    position: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    focal: f32,
    center: f32,
}

fn make_camera(yaw: f32, pitch: f32, distance: f32, size: u32) -> Camera {
    let target = Vec3::new(0.0, 4.0, 0.0);
    let dir = Vec3::new(
        pitch.cos() * yaw.sin(),
        pitch.sin(),
        pitch.cos() * yaw.cos(),
    );
    let position = target.add(dir.mul(distance));
    let forward = target.sub(position).normalize();
    let right = forward.cross(Vec3::new(0.0, 1.0, 0.0)).normalize();
    let up = right.cross(forward);
    let fov = 50.0_f32.to_radians();
    Camera {
        position,
        right,
        up,
        forward,
        focal: (size as f32 * 0.5) / (fov * 0.5).tan(),
        center: size as f32 * 0.5,
    }
}

fn sample_nearest(
    tex: &Texture,
    uv_rect: (f32, f32, f32, f32),
    scale: f32,
    u: f32,
    v: f32,
) -> [f32; 4] {
    let x = (u * scale).floor() as i32;
    let y = (v * scale).floor() as i32;
    let min_x = (uv_rect.0 * scale).floor() as i32;
    let min_y = (uv_rect.1 * scale).floor() as i32;
    let max_x = ((uv_rect.2 * scale).ceil() as i32 - 1).max(min_x);
    let max_y = ((uv_rect.3 * scale).ceil() as i32 - 1).max(min_y);
    let x = x.clamp(min_x, max_x);
    let y = y.clamp(min_y, max_y);
    if x < 0 || y < 0 || x >= tex.width as i32 || y >= tex.height as i32 {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let index = ((y as u32 * tex.width + x as u32) * 4) as usize;
    [
        tex.rgba[index] as f32,
        tex.rgba[index + 1] as f32,
        tex.rgba[index + 2] as f32,
        tex.rgba[index + 3] as f32,
    ]
}

fn blend_pixel(framebuffer: &mut [u8], offset: usize, sample: [f32; 4], shade: f32) {
    let alpha = (sample[3] / 255.0).clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let sc = [
        (sample[0] * shade).clamp(0.0, 255.0),
        (sample[1] * shade).clamp(0.0, 255.0),
        (sample[2] * shade).clamp(0.0, 255.0),
    ];
    let da = framebuffer[offset + 3] as f32 / 255.0;
    let out_a = alpha + da * (1.0 - alpha);
    if out_a <= 0.0 {
        return;
    }
    for channel in 0..3 {
        let dst = framebuffer[offset + channel] as f32;
        let blended = (sc[channel] * alpha + dst * da * (1.0 - alpha)) / out_a;
        framebuffer[offset + channel] = blended.round().clamp(0.0, 255.0) as u8;
    }
    framebuffer[offset + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

fn raster_faces(
    faces: &[Face],
    texture: &Texture,
    camera: &Camera,
    size: u32,
    framebuffer: &mut [u8],
    zbuffer: &mut [f32],
    only_overlay: Option<bool>,
) {
    let scale = texture.width as f32 / 64.0;
    let light = Vec3::new(
        camera.right.x * LIGHT_DIRECTION[0] + camera.up.x * LIGHT_DIRECTION[1]
            - camera.forward.x * LIGHT_DIRECTION[2],
        camera.right.y * LIGHT_DIRECTION[0] + camera.up.y * LIGHT_DIRECTION[1]
            - camera.forward.y * LIGHT_DIRECTION[2],
        camera.right.z * LIGHT_DIRECTION[0] + camera.up.z * LIGHT_DIRECTION[1]
            - camera.forward.z * LIGHT_DIRECTION[2],
    )
    .normalize();
    for face in faces {
        if let Some(overlay) = only_overlay
            && face.overlay != overlay
        {
            continue;
        }
        let center = face
            .verts
            .iter()
            .fold(Vec3::new(0.0, 0.0, 0.0), |acc, vertex| acc.add(*vertex))
            .mul(0.25);
        let to_camera = camera.position.sub(center);
        let facing = face.normal.dot(to_camera);
        if face.cull && facing <= 0.0 {
            continue;
        }
        let normal = if facing >= 0.0 {
            face.normal
        } else {
            face.normal.mul(-1.0)
        };
        let shade = (0.80 + 0.20 * normal.dot(light).max(0.0)).clamp(0.0, 1.05);
        let mut projected = [(0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32); 4];
        let mut visible = true;
        for (index, vertex) in face.verts.iter().enumerate() {
            let relative = vertex.sub(camera.position);
            let depth = relative.dot(camera.forward);
            if depth <= 0.1 {
                visible = false;
                break;
            }
            let x = camera.center + camera.focal * relative.dot(camera.right) / depth;
            let y = camera.center - camera.focal * relative.dot(camera.up) / depth;
            let inv_depth = 1.0 / depth;
            let (u, v) = face.uvs[index];
            projected[index] = (x, y, inv_depth, u, v);
        }
        if !visible {
            continue;
        }
        for triangle in [[0, 1, 2], [0, 2, 3]] {
            let p = [
                projected[triangle[0]],
                projected[triangle[1]],
                projected[triangle[2]],
            ];
            let (x0, y0) = (p[0].0, p[0].1);
            let (x1, y1) = (p[1].0, p[1].1);
            let (x2, y2) = (p[2].0, p[2].1);
            let denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
            if denom.abs() < 1e-5 {
                continue;
            }
            let min_x = x0.min(x1).min(x2).floor().max(0.0) as i32;
            let max_x = x0.max(x1).max(x2).ceil().min(size as f32 - 1.0) as i32;
            let min_y = y0.min(y1).min(y2).floor().max(0.0) as i32;
            let max_y = y0.max(y1).max(y2).ceil().min(size as f32 - 1.0) as i32;
            if min_x > max_x || min_y > max_y {
                continue;
            }
            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let fx = px as f32 + 0.5;
                    let fy = py as f32 + 0.5;
                    let w0 = ((y1 - y2) * (fx - x2) + (x2 - x1) * (fy - y2)) / denom;
                    let w1 = ((y2 - y0) * (fx - x2) + (x0 - x2) * (fy - y2)) / denom;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -0.0001 || w1 < -0.0001 || w2 < -0.0001 {
                        continue;
                    }
                    let inv_depth = w0 * p[0].2 + w1 * p[1].2 + w2 * p[2].2;
                    if inv_depth <= 1e-6 {
                        continue;
                    }
                    let depth = 1.0 / inv_depth;
                    let pixel_index = (py as u32 * size + px as u32) as usize;
                    if depth >= zbuffer[pixel_index] {
                        continue;
                    }
                    let u = (w0 * p[0].3 * p[0].2 + w1 * p[1].3 * p[1].2 + w2 * p[2].3 * p[2].2)
                        / inv_depth;
                    let v = (w0 * p[0].4 * p[0].2 + w1 * p[1].4 * p[1].2 + w2 * p[2].4 * p[2].2)
                        / inv_depth;
                    let sample = sample_nearest(texture, face.uv_rect, scale, u, v);
                    if sample[3] <= 0.0 {
                        continue;
                    }
                    let offset = pixel_index * 4;
                    blend_pixel(framebuffer, offset, sample, shade);
                    if sample[3] >= 127.0 || !face.overlay {
                        zbuffer[pixel_index] = depth;
                    }
                }
            }
        }
    }
}

fn downsample(source: &[u8], source_size: u32, output_size: u32, factor: u32) -> Vec<u8> {
    if factor <= 1 {
        return source.to_vec();
    }
    let mut output = vec![0u8; (output_size * output_size * 4) as usize];
    let samples = (factor * factor) as f32;
    for y in 0..output_size {
        for x in 0..output_size {
            let mut sum = [0.0f32; 4];
            let mut alpha_sum = 0.0f32;
            for sy in 0..factor {
                for sx in 0..factor {
                    let src_x = x * factor + sx;
                    let src_y = y * factor + sy;
                    let index = ((src_y * source_size + src_x) * 4) as usize;
                    let alpha = source[index + 3] as f32 / 255.0;
                    alpha_sum += alpha;
                    sum[0] += source[index] as f32 * alpha;
                    sum[1] += source[index + 1] as f32 * alpha;
                    sum[2] += source[index + 2] as f32 * alpha;
                    sum[3] += alpha;
                }
            }
            let dst = ((y * output_size + x) * 4) as usize;
            if alpha_sum > 0.0 {
                for channel in 0..3 {
                    output[dst + channel] =
                        (sum[channel] / alpha_sum).round().clamp(0.0, 255.0) as u8;
                }
                output[dst + 3] = (alpha_sum / samples * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    output
}

struct FrameRequest<'a> {
    skin: &'a Texture,
    cape: Option<&'a Texture>,
    model: SkinModel,
    yaw: f32,
    pitch: f32,
    distance: f32,
    output_size: u32,
    supersample: u32,
    eyes: Option<(&'a LiveEyes, EyesPose)>,
}

fn eyes_texture(skin: &Texture, eyes: &LiveEyes, pose: EyesPose) -> Texture {
    let factor = EYE_STEPS;
    let width = skin.width * factor;
    let height = skin.height * factor;
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for y in 0..skin.height {
        for x in 0..skin.width {
            let src = ((y * skin.width + x) * 4) as usize;
            let pixel = [
                skin.rgba[src],
                skin.rgba[src + 1],
                skin.rgba[src + 2],
                skin.rgba[src + 3],
            ];
            for sy in 0..factor {
                for sx in 0..factor {
                    let dst = (((y * factor + sy) * width + (x * factor + sx)) * 4) as usize;
                    rgba[dst..dst + 4].copy_from_slice(&pixel);
                }
            }
        }
    }
    let scale = factor as f32;
    let round = |value: f32| (value + 0.5).floor() as i32;
    for patch in eye_patches_of(eyes, pose) {
        let x0 = round((8.0 + patch.x) * scale);
        let y0 = round((8.0 + patch.y) * scale);
        let x1 = round((8.0 + patch.x + patch.w) * scale);
        let y1 = round((8.0 + patch.y + patch.h) * scale);
        for y in y0..y1 {
            for x in x0..x1 {
                if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                    continue;
                }
                let index = ((y as u32 * width + x as u32) * 4) as usize;
                rgba[index] = patch.colour[0];
                rgba[index + 1] = patch.colour[1];
                rgba[index + 2] = patch.colour[2];
                rgba[index + 3] = 255;
            }
        }
    }
    Texture {
        width,
        height,
        rgba,
    }
}

fn render_frame(request: &FrameRequest<'_>) -> (Vec<u8>, u32) {
    let FrameRequest {
        skin,
        cape,
        model,
        yaw,
        pitch,
        distance,
        output_size,
        supersample,
        eyes,
    } = *request;
    if skin.width == 0 || skin.height == 0 || output_size == 0 || supersample == 0 {
        return (Vec::new(), output_size);
    }
    let painted_skin = eyes.and_then(|(live, pose)| {
        let rows = live.rows.len();
        (pose_key_of(pose, rows) != pose_key_of(EYES_AT_REST, rows))
            .then(|| eyes_texture(skin, live, pose))
    });
    let skin = painted_skin.as_ref().unwrap_or(skin);
    let internal_size = output_size * supersample;
    let mut framebuffer = vec![0u8; (internal_size * internal_size * 4) as usize];
    let mut zbuffer = vec![f32::MAX; (internal_size * internal_size) as usize];
    let camera = make_camera(yaw, pitch, distance, internal_size);
    let faces = build_faces(model);
    raster_faces(
        &faces,
        skin,
        &camera,
        internal_size,
        &mut framebuffer,
        &mut zbuffer,
        Some(false),
    );
    if let Some(cape_texture) = cape {
        let mut cape_faces = Vec::with_capacity(2);
        add_cape(&mut cape_faces);
        raster_faces(
            &cape_faces,
            cape_texture,
            &camera,
            internal_size,
            &mut framebuffer,
            &mut zbuffer,
            None,
        );
    }
    raster_faces(
        &faces,
        skin,
        &camera,
        internal_size,
        &mut framebuffer,
        &mut zbuffer,
        Some(true),
    );
    let rgba = downsample(&framebuffer, internal_size, output_size, supersample);
    (rgba, output_size)
}
