use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, ParentElement, Render, RenderImage, ScrollDelta, ScrollEvent,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px,
};

use super::spinner;
use super::texture::{self, SkinModel, Texture, TextureSource};
use crate::services::tasks;
use crate::theme::Tokens;

const DEFAULT_DISTANCE: f32 = 68.0;
const MIN_DISTANCE: f32 = 28.0;
const MAX_DISTANCE: f32 = 130.0;
const TURN_SPEED: f32 = 0.75;
const IDLE_DURATION: Duration = Duration::from_millis(3000);

static NEXT_VIEWER_ID: AtomicU64 = AtomicU64::new(0);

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
pub struct Skin3dViewerProps {
    pub skin: Option<TextureSource>,
    pub cape: Option<TextureSource>,
    pub model: SkinModel,
    pub animated: bool,
    pub interactive: bool,
    pub quality: ViewerQuality,
    pub rotate: bool,
}

pub struct Skin3dViewer {
    id: SharedString,
    tokens: Tokens,
    props: Skin3dViewerProps,
    skin_tex: Option<Arc<Texture>>,
    cape_tex: Option<Arc<Texture>>,
    frame: Option<Arc<RenderImage>>,
    loading: bool,
    error: Option<String>,
    source_generation: u64,
    anim_generation: u64,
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

impl Skin3dViewer {
    pub fn new(_cx: &mut Context<Self>, tokens: Tokens) -> Self {
        let id = NEXT_VIEWER_ID.fetch_add(1, Ordering::Relaxed);
        Self {
            id: SharedString::from(format!("skin3d-viewer-{id}")),
            tokens,
            props: Skin3dViewerProps {
                skin: None,
                cape: None,
                model: SkinModel::Classic,
                animated: true,
                interactive: true,
                quality: ViewerQuality::High,
                rotate: true,
            },
            skin_tex: None,
            cape_tex: None,
            frame: None,
            loading: false,
            error: None,
            source_generation: 0,
            anim_generation: 0,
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

    pub fn set_props(&mut self, props: Skin3dViewerProps, reload: bool, cx: &mut Context<Self>) {
        let source_changed =
            reload || props.skin != self.props.skin || props.cape != self.props.cape;
        let model_or_quality_changed =
            props.model != self.props.model || props.quality != self.props.quality;
        self.props = props;
        if source_changed {
            self.start_load(cx);
        } else {
            if model_or_quality_changed && self.skin_tex.is_some() {
                self.render_frame();
            }
            self.restart_animation(cx);
        }
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.props.skin = None;
        self.props.cape = None;
        self.source_generation = self.source_generation.wrapping_add(1);
        self.anim_generation = self.anim_generation.wrapping_add(1);
        self.skin_tex = None;
        self.cape_tex = None;
        self.frame = None;
        self.loading = false;
        self.error = None;
        self.dragging = false;
        self.yaw = 0.0;
        self.pitch = 0.0;
        self.distance = DEFAULT_DISTANCE;
        self.idle = false;
        cx.notify();
    }

    fn start_load(&mut self, cx: &mut Context<Self>) {
        self.source_generation = self.source_generation.wrapping_add(1);
        let token = self.source_generation;
        self.anim_generation = self.anim_generation.wrapping_add(1);
        self.skin_tex = None;
        self.cape_tex = None;
        self.frame = None;
        self.error = None;
        self.idle = false;
        let Some(skin_source) = self.props.skin.clone() else {
            self.loading = false;
            cx.notify();
            return;
        };
        let cape_source = self.props.cape.clone();
        self.loading = true;
        cx.notify();
        let handle = tasks::spawn(async move {
            let skin = load_source(&skin_source)
                .await
                .map_err(|_| texture_error(&skin_source))?;
            let cape = match cape_source {
                Some(source) => Some(
                    load_source(&source)
                        .await
                        .map_err(|_| texture_error(&source))?,
                ),
                None => None,
            };
            Ok::<(Arc<Texture>, Option<Arc<Texture>>), String>((skin, cape))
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
                        view.skin_tex = Some(skin);
                        view.cape_tex = cape;
                        view.error = None;
                        view.render_frame();
                        view.restart_animation(cx);
                    }
                    Err(error) => {
                        view.skin_tex = None;
                        view.cape_tex = None;
                        view.frame = None;
                        view.error = Some(error);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn restart_animation(&mut self, cx: &mut Context<Self>) {
        self.anim_generation = self.anim_generation.wrapping_add(1);
        let token = self.anim_generation;
        if !self.props.animated || self.skin_tex.is_none() {
            return;
        }
        self.last_tick = Instant::now();
        self.last_activity = Instant::now();
        self.idle = false;
        let interval = if self.props.rotate { 41 } else { 83 };
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(interval))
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
                            return false;
                        }
                        let now = Instant::now();
                        let dt = now
                            .duration_since(view.last_tick)
                            .as_secs_f32()
                            .clamp(0.0, 0.12);
                        view.last_tick = now;
                        if view.props.rotate {
                            if !view.dragging {
                                view.yaw += dt * TURN_SPEED;
                            }
                        } else {
                            view.sway_phase += dt * 2.2;
                        }
                        view.render_frame();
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

    fn wake(&mut self, cx: &mut Context<Self>) {
        self.last_activity = Instant::now();
        if self.idle {
            self.idle = false;
            self.restart_animation(cx);
        }
    }

    fn render_frame(&mut self) {
        let Some(skin) = self.skin_tex.clone() else {
            self.frame = None;
            return;
        };
        let cape = self.cape_tex.clone();
        let size = match self.props.quality {
            ViewerQuality::High => 360,
            ViewerQuality::Low => 240,
        };
        let sway = if !self.props.rotate && self.props.animated {
            0.10 * self.sway_phase.sin()
        } else {
            0.0
        };
        let high = self.props.quality == ViewerQuality::High;
        let camera = make_camera(self.yaw + sway, self.pitch, self.distance, size);
        let rgba = render_character(
            &skin,
            cape.as_deref(),
            self.props.model,
            &camera,
            size,
            high,
        );
        self.frame = Some(texture::render_image_from_rgba(rgba, size, size));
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

fn texture_error(source: &TextureSource) -> String {
    if source.is_embedded() {
        "No se pudo cargar la textura embebida".to_string()
    } else {
        format!("No se pudo cargar la textura: {}", source.label())
    }
}

impl Render for Skin3dViewer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens.clone();
        let interactive = self.props.interactive;
        let loading = self.loading;
        let error = self.error.clone();
        let frame = self.frame.clone();
        let mut root = div()
            .id(self.id.clone())
            .relative()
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
                    this.render_frame();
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
                        (this.distance + delta * 0.06).clamp(MIN_DISTANCE, MAX_DISTANCE);
                    this.wake(cx);
                    this.render_frame();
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
    shade: f32,
}

fn push_face(faces: &mut Vec<Face>, normal: Vec3, verts: [Vec3; 4], uvs: [(f32, f32); 4]) {
    let light = Vec3::new(0.35, 0.55, 0.75).normalize();
    let shade = 0.68 + 0.32 * normal.dot(light).max(0.0);
    faces.push(Face { verts, uvs, shade });
}

fn add_box(
    faces: &mut Vec<Face>,
    min: Vec3,
    max: Vec3,
    origin: (f32, f32),
    dims: (f32, f32, f32),
    inflate: f32,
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
    );
}

fn build_faces(model: SkinModel) -> Vec<Face> {
    let mut faces = Vec::with_capacity(64);
    add_box(
        &mut faces,
        Vec3::new(-4.0, 8.0, -4.0),
        Vec3::new(4.0, 16.0, 4.0),
        (0.0, 0.0),
        (8.0, 8.0, 8.0),
        0.0,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0, 8.0, -4.0),
        Vec3::new(4.0, 16.0, 4.0),
        (32.0, 0.0),
        (8.0, 8.0, 8.0),
        0.35,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0, -4.0, -2.0),
        Vec3::new(4.0, 8.0, 2.0),
        (16.0, 16.0),
        (8.0, 12.0, 4.0),
        0.0,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0, -4.0, -2.0),
        Vec3::new(4.0, 8.0, 2.0),
        (16.0, 32.0),
        (8.0, 12.0, 4.0),
        0.3,
    );
    let arm_width = if model == SkinModel::Slim { 3.0 } else { 4.0 };
    add_box(
        &mut faces,
        Vec3::new(-4.0 - arm_width, -4.0, -2.0),
        Vec3::new(-4.0, 8.0, 2.0),
        (40.0, 16.0),
        (arm_width, 12.0, 4.0),
        0.0,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0 - arm_width, -4.0, -2.0),
        Vec3::new(-4.0, 8.0, 2.0),
        (40.0, 32.0),
        (arm_width, 12.0, 4.0),
        0.3,
    );
    add_box(
        &mut faces,
        Vec3::new(4.0, -4.0, -2.0),
        Vec3::new(4.0 + arm_width, 8.0, 2.0),
        (32.0, 48.0),
        (arm_width, 12.0, 4.0),
        0.0,
    );
    add_box(
        &mut faces,
        Vec3::new(4.0, -4.0, -2.0),
        Vec3::new(4.0 + arm_width, 8.0, 2.0),
        (48.0, 48.0),
        (arm_width, 12.0, 4.0),
        0.3,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0, -16.0, -2.0),
        Vec3::new(0.0, -4.0, 2.0),
        (0.0, 16.0),
        (4.0, 12.0, 4.0),
        0.0,
    );
    add_box(
        &mut faces,
        Vec3::new(-4.0, -16.0, -2.0),
        Vec3::new(0.0, -4.0, 2.0),
        (0.0, 32.0),
        (4.0, 12.0, 4.0),
        0.25,
    );
    add_box(
        &mut faces,
        Vec3::new(0.0, -16.0, -2.0),
        Vec3::new(4.0, -4.0, 2.0),
        (16.0, 48.0),
        (4.0, 12.0, 4.0),
        0.0,
    );
    add_box(
        &mut faces,
        Vec3::new(0.0, -16.0, -2.0),
        Vec3::new(4.0, -4.0, 2.0),
        (0.0, 48.0),
        (4.0, 12.0, 4.0),
        0.25,
    );
    faces
}

fn add_cape(faces: &mut Vec<Face>) {
    add_box(
        faces,
        Vec3::new(-5.0, -8.0, -3.5),
        Vec3::new(5.0, 8.0, -2.5),
        (0.0, 0.0),
        (10.0, 16.0, 1.0),
        0.0,
    );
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
    let world_up = Vec3::new(0.0, 1.0, 0.0);
    let right = forward.cross(world_up).normalize();
    let up = right.cross(forward);
    Camera {
        position,
        right,
        up,
        forward,
        focal: size as f32 * 1.6,
        center: size as f32 * 0.5,
    }
}

fn sample_nearest(tex: &Texture, u: f32, v: f32) -> [f32; 4] {
    let x = u.floor() as i32;
    let y = v.floor() as i32;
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

fn sample_bilinear(tex: &Texture, u: f32, v: f32) -> [f32; 4] {
    let x = u - 0.5;
    let y = v - 0.5;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let mut sum = [0.0f32; 4];
    for (dx, dy, weight) in [
        (0, 0, (1.0 - fx) * (1.0 - fy)),
        (1, 0, fx * (1.0 - fy)),
        (0, 1, (1.0 - fx) * fy),
        (1, 1, fx * fy),
    ] {
        let px = x0 + dx;
        let py = y0 + dy;
        let sample = if px < 0 || py < 0 || px >= tex.width as i32 || py >= tex.height as i32 {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            let index = ((py as u32 * tex.width + px as u32) * 4) as usize;
            [
                tex.rgba[index] as f32,
                tex.rgba[index + 1] as f32,
                tex.rgba[index + 2] as f32,
                tex.rgba[index + 3] as f32,
            ]
        };
        let alpha = sample[3] / 255.0;
        sum[0] += sample[0] * alpha * weight;
        sum[1] += sample[1] * alpha * weight;
        sum[2] += sample[2] * alpha * weight;
        sum[3] += sample[3] * weight;
    }
    let alpha = sum[3];
    if alpha <= 0.0 {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let inv_alpha = alpha / 255.0;
    [
        (sum[0] / inv_alpha).clamp(0.0, 255.0),
        (sum[1] / inv_alpha).clamp(0.0, 255.0),
        (sum[2] / inv_alpha).clamp(0.0, 255.0),
        alpha.clamp(0.0, 255.0),
    ]
}

fn raster_faces(
    faces: &[Face],
    texture: &Texture,
    bilinear: bool,
    camera: &Camera,
    size: u32,
    framebuffer: &mut [u8],
    zbuffer: &mut [f32],
) {
    let scale = texture.width as f32 / 64.0;
    for face in faces {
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
            projected[index] = (x, y, inv_depth, u * scale, v * scale);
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
                    let sample = if bilinear {
                        sample_bilinear(texture, u, v)
                    } else {
                        sample_nearest(texture, u, v)
                    };
                    let alpha = (sample[3] / 255.0).clamp(0.0, 1.0);
                    if alpha <= 0.0 {
                        continue;
                    }
                    let shade = face.shade;
                    let sc = [
                        (sample[0] * shade).clamp(0.0, 255.0),
                        (sample[1] * shade).clamp(0.0, 255.0),
                        (sample[2] * shade).clamp(0.0, 255.0),
                    ];
                    let offset = pixel_index * 4;
                    let da = framebuffer[offset + 3] as f32 / 255.0;
                    let out_a = alpha + da * (1.0 - alpha);
                    if out_a > 0.0 {
                        for channel in 0..3 {
                            let dst = framebuffer[offset + channel] as f32;
                            let blended = (sc[channel] * alpha + dst * da * (1.0 - alpha)) / out_a;
                            framebuffer[offset + channel] = blended.round().clamp(0.0, 255.0) as u8;
                        }
                        framebuffer[offset + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                    if alpha >= 0.5 {
                        zbuffer[pixel_index] = depth;
                    }
                }
            }
        }
    }
}

fn render_character(
    skin: &Texture,
    cape: Option<&Texture>,
    model: SkinModel,
    camera: &Camera,
    size: u32,
    high: bool,
) -> Vec<u8> {
    let mut framebuffer = vec![0u8; (size * size * 4) as usize];
    let mut zbuffer = vec![f32::MAX; (size * size) as usize];
    let skin_faces = build_faces(model);
    raster_faces(
        &skin_faces,
        skin,
        high,
        camera,
        size,
        &mut framebuffer,
        &mut zbuffer,
    );
    if let Some(cape_texture) = cape {
        let mut cape_faces = Vec::new();
        add_cape(&mut cape_faces);
        raster_faces(
            &cape_faces,
            cape_texture,
            false,
            camera,
            size,
            &mut framebuffer,
            &mut zbuffer,
        );
    }
    framebuffer
}
