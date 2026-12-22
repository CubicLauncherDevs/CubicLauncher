use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::cubview::{CubView, CubViewProps};
use super::skin_preview::rotate_button;
use super::svg_icon;
use super::texture::{SkinModel, TextureSource};
use crate::services::profile::{self, ElySkinProfile};
use crate::services::tasks;
use crate::theme::Tokens;

const CHANGE_URL: &str = "https://ely.by/skins";

pub struct ElySkinManager {
    tokens: Tokens,
    uuid: String,
    profile: Option<ElySkinProfile>,
    loading: bool,
    error: bool,
    viewer: Entity<CubView>,
    motion_rotate: bool,
    generation: u64,
    profile_generation: u64,
}

impl ElySkinManager {
    pub fn new(cx: &mut Context<Self>, tokens: Tokens, uuid: String) -> Self {
        let viewer = cx.new(|cx| CubView::new(cx, tokens));
        let mut view = Self {
            tokens,
            uuid: String::new(),
            profile: None,
            loading: false,
            error: false,
            viewer,
            motion_rotate: true,
            generation: 0,
            profile_generation: 0,
        };
        if !uuid.is_empty() {
            view.set_uuid(uuid, cx);
        }
        view
    }

    pub fn set_uuid(&mut self, uuid: String, cx: &mut Context<Self>) {
        if self.uuid == uuid {
            return;
        }
        self.uuid = uuid;
        self.generation = self.generation.wrapping_add(1);
        self.profile_generation = self.profile_generation.wrapping_add(1);
        self.profile = None;
        self.loading = false;
        self.error = false;
        self.motion_rotate = true;
        self.viewer.update(cx, |viewer, cx| viewer.clear(cx));
        if !self.uuid.is_empty() {
            self.refresh(cx);
        } else {
            cx.notify();
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.uuid.is_empty() {
            return;
        }
        self.loading = true;
        self.error = false;
        self.profile_generation = self.profile_generation.wrapping_add(1);
        let token = self.profile_generation;
        let account_token = self.generation;
        let uuid = self.uuid.clone();
        cx.notify();
        let handle = tasks::spawn(async move { profile::ely_skin_profile(&uuid).await });
        cx.spawn(async move |this, cx| {
            let result = match handle.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            this.update(cx, |view, cx| {
                if view.profile_generation != token || view.generation != account_token {
                    return;
                }
                view.loading = false;
                match result {
                    Ok(next) => {
                        view.profile = Some(next);
                        view.error = false;
                        view.sync_viewer(true, cx);
                    }
                    Err(_) => {
                        view.error = true;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn sync_viewer(&mut self, reload: bool, cx: &mut Context<Self>) {
        let (skin, model) = match self.profile.as_ref() {
            Some(profile) => {
                let source = if let Some(image) = profile.image.clone() {
                    Some(TextureSource::Image(image))
                } else {
                    profile
                        .skin_url
                        .clone()
                        .filter(|url| !url.is_empty())
                        .map(TextureSource::Url)
                };
                let model = if profile.model == "slim" {
                    SkinModel::Slim
                } else {
                    SkinModel::Classic
                };
                (source, model)
            }
            None => (None, SkinModel::Classic),
        };
        let (animated, quality) = super::cubview::viewer_prefs();
        let props = CubViewProps {
            skin,
            cape: None,
            model,
            animated,
            interactive: true,
            quality,
            rotate: self.motion_rotate,
        };
        self.viewer
            .update(cx, |viewer, cx| viewer.set_props(props, reload, cx));
    }

    fn toggle_motion_rotate(&mut self, cx: &mut Context<Self>) {
        self.motion_rotate = !self.motion_rotate;
        self.sync_viewer(false, cx);
        cx.notify();
    }

    fn has_skin(&self) -> bool {
        self.profile.as_ref().is_some_and(|profile| {
            profile.image.is_some()
                || profile
                    .skin_url
                    .as_deref()
                    .is_some_and(|url| !url.is_empty())
        })
    }
}

impl Render for ElySkinManager {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens;
        let loading = self.loading;
        let error = self.error;
        let has_skin = self.has_skin();
        let model_slim = self
            .profile
            .as_ref()
            .is_some_and(|profile| profile.model == "slim");
        let refresh_disabled = loading;
        let refresh = div()
            .id("ely-skin-refresh")
            .flex()
            .items_center()
            .justify_center()
            .p(px(6.0))
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .bg(tokens.bg_card)
            .when(refresh_disabled, |this| {
                this.opacity(tokens.disabled_opacity).cursor_not_allowed()
            })
            .when(!refresh_disabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(tokens.surface_hover).border_color(tokens.accent))
            })
            .aria_label("Actualizar skin y cabeza")
            .child(svg_icon("icons/ui/refresh.svg", 16.0, tokens.text_primary));
        let refresh = if refresh_disabled {
            refresh
        } else {
            refresh.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.refresh(cx);
                }),
            )
        };
        let mut root = div()
            .id("ely-skin-manager")
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .min_w(px(0.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .w_full()
                    .pb(px(8.0))
                    .border_b_1()
                    .border_color(tokens.border)
                    .child(
                        div()
                            .text_size(px(11.9))
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_primary)
                            .child("Skin de Ely.by"),
                    )
                    .child(refresh),
            );
        if error {
            root = root.child(
                div()
                    .text_size(px(10.92))
                    .line_height(px(16.38))
                    .text_color(tokens.error)
                    .child(
                        "No se pudo cargar la skin de Ely.by. Revisa tu conexión y vuelve a actualizar.",
                    ),
            );
        }
        let preview = if has_skin {
            div()
                .relative()
                .flex()
                .w_full()
                .h(px(300.0))
                .bg(tokens.bg_card)
                .border_1()
                .border_color(tokens.border)
                .rounded(tokens.radius)
                .overflow_hidden()
                .child(self.viewer.clone())
                .when(super::cubview::viewer_prefs().0, |this| {
                    let entity = cx.entity();
                    this.child(rotate_button(
                        &tokens,
                        self.motion_rotate,
                        Rc::new(move |_window, cx| {
                            entity.update(cx, |view, cx| view.toggle_motion_rotate(cx));
                        }),
                    ))
                })
        } else {
            div()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .h(px(300.0))
                .p(px(16.0))
                .text_center()
                .text_size(px(11.9))
                .text_color(tokens.text_secondary)
                .bg(tokens.bg_card)
                .border_1()
                .border_color(tokens.border)
                .rounded(tokens.radius)
                .overflow_hidden()
                .child(if loading {
                    "Cargando perfil de Minecraft..."
                } else if error {
                    "Vista previa no disponible"
                } else {
                    "Esta cuenta todavía no tiene una skin activa."
                })
        };
        root = root.child(preview);
        if has_skin {
            root = root.child(
                div()
                    .text_size(px(10.92))
                    .line_height(px(16.38))
                    .text_color(tokens.text_secondary)
                    .child(if model_slim { "Delgado" } else { "Clásico" }),
            );
        }
        root = root
            .child(
                div()
                    .text_size(px(10.92))
                    .line_height(px(16.38))
                    .text_color(tokens.text_secondary)
                    .child("Elige o sube una skin en Ely.by y aplícala a esta cuenta. Se abrirá el navegador; puede que tengas que iniciar sesión allí."),
            )
            .child(
                div()
                    .id("ely-skin-change")
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .w_full()
                    .px(tokens.button_padding_x)
                    .py(tokens.button_padding_y)
                    .border_1()
                    .border_color(tokens.accent)
                    .rounded(tokens.radius_sm)
                    .bg(tokens.accent)
                    .text_size(tokens.font_size_sm)
                    .font(tokens.font(tokens.font_weight_bold))
                    .text_color(tokens.accent_text)
                    .cursor_pointer()
                    .hover(|style| {
                        style
                            .bg(tokens.accent_hover)
                            .border_color(tokens.accent_hover)
                    })
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                        let _ = open::that_detached(CHANGE_URL);
                    })
                    .child(svg_icon(
                        "icons/instance/external-link.svg",
                        16.0,
                        tokens.accent_text,
                    ))
                    .child("Cambiar skin en Ely.by"),
            )
            .child(
                div()
                    .text_size(px(10.92))
                    .line_height(px(16.38))
                    .text_color(tokens.text_secondary)
                    .child("La vista y la cabeza se actualizan al volver al launcher. Si el cambio tarda en aparecer, pulsa Actualizar."),
            );
        root
    }
}
