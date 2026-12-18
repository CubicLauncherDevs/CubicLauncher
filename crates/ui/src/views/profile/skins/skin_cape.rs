use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, DragMoveEvent, Entity, ExternalPaths, FileDropEvent,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Render,
    RenderImage, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::cape_list::{self, render_cape_list};
use super::catalog::SkinCatalogModal;
use super::cubview::{CubView, CubViewProps};
use super::skin_preview::{SkinPreviewProps, render_skin_preview};
use super::texture::{self, SkinModel, TextureSource};
use super::{
    Notice, NoticeKind, PendingSkin, model_locked_notice, model_selector, preview_cta,
    render_notice, round_icon_button, spinner, svg_icon,
};
use crate::services::mosaicary::{self, CatalogSkin};
use crate::services::profile::{self, MinecraftProfile, ProfileSkin};
use crate::services::tasks;
use crate::theme::Tokens;

pub struct SkinCapeManager {
    tokens: Tokens,
    uuid: String,
    profile: Option<MinecraftProfile>,
    loading: bool,
    processing: bool,
    notice: Option<Notice>,
    skin_model: SkinModel,
    original_variant: SkinModel,
    active_detected_model: Option<SkinModel>,
    pending_detected_model: Option<SkinModel>,
    original_cape_id: Option<String>,
    selected_cape_id: Option<String>,
    pending_skin: Option<PendingSkin>,
    motion_rotate: bool,
    motion_eyes: bool,
    has_eyes: bool,
    cape_images: HashMap<String, Option<Arc<RenderImage>>>,
    dragging_png: bool,
    drop_target_active: bool,
    viewer: Entity<CubView>,
    catalog: Entity<SkinCatalogModal>,
    generation: u64,
    profile_generation: u64,
    pending_generation: u64,
    detection_generation: u64,
    cape_images_epoch: u64,
}

impl SkinCapeManager {
    pub fn new(cx: &mut Context<Self>, tokens: Tokens, uuid: String) -> Self {
        let viewer = cx.new(|cx| CubView::new(cx, tokens.clone()));
        let catalog = cx.new(|cx| SkinCatalogModal::new(cx, tokens.clone()));
        {
            let weak = cx.weak_entity();
            catalog.update(cx, |modal, _cx| {
                modal.set_on_pick(Rc::new(move |skin, _window, cx| {
                    weak.update(cx, |view, cx| view.handle_catalog_pick(skin, cx))
                        .ok();
                }));
            });
        }
        let mut view = Self {
            tokens,
            uuid: String::new(),
            profile: None,
            loading: false,
            processing: false,
            notice: None,
            skin_model: SkinModel::Classic,
            original_variant: SkinModel::Classic,
            active_detected_model: None,
            pending_detected_model: None,
            original_cape_id: None,
            selected_cape_id: None,
            pending_skin: None,
            motion_rotate: true,
            motion_eyes: true,
            has_eyes: false,
            cape_images: HashMap::new(),
            dragging_png: false,
            drop_target_active: false,
            viewer,
            catalog,
            generation: 0,
            profile_generation: 0,
            pending_generation: 0,
            detection_generation: 0,
            cape_images_epoch: 0,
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
        self.pending_generation = self.pending_generation.wrapping_add(1);
        self.detection_generation = self.detection_generation.wrapping_add(1);
        self.cape_images_epoch = self.cape_images_epoch.wrapping_add(1);
        self.profile = None;
        self.loading = false;
        self.processing = false;
        self.notice = None;
        self.skin_model = SkinModel::Classic;
        self.original_variant = SkinModel::Classic;
        self.active_detected_model = None;
        self.pending_detected_model = None;
        self.original_cape_id = None;
        self.selected_cape_id = None;
        self.pending_skin = None;
        self.motion_rotate = true;
        self.motion_eyes = true;
        self.has_eyes = false;
        self.dragging_png = false;
        self.drop_target_active = false;
        self.cape_images.clear();
        self.cape_images.shrink_to_fit();
        self.viewer.update(cx, |viewer, cx| viewer.clear(cx));
        self.catalog.update(cx, |modal, cx| modal.reset(cx));
        if !self.uuid.is_empty() {
            self.load_profile(false, false, cx);
        } else {
            cx.notify();
        }
    }

    fn active_skin(&self) -> Option<&ProfileSkin> {
        self.profile
            .as_ref()?
            .skins
            .iter()
            .find(|skin| skin.state == "ACTIVE")
    }

    fn detected_model(&self) -> Option<SkinModel> {
        if self.pending_skin.is_some() {
            self.pending_detected_model
        } else {
            self.active_detected_model
        }
    }

    fn classic_locked(&self) -> bool {
        self.detected_model() == Some(SkinModel::Slim)
    }

    fn has_pending(&self) -> bool {
        self.pending_skin.is_some()
            || self.selected_cape_id != self.original_cape_id
            || self.skin_model != self.original_variant
    }

    fn has_skin(&self) -> bool {
        self.pending_skin.is_some() || self.active_skin().is_some_and(|skin| !skin.url.is_empty())
    }

    fn load_profile(&mut self, silent: bool, _force: bool, cx: &mut Context<Self>) {
        if self.uuid.is_empty() {
            return;
        }
        self.profile_generation = self.profile_generation.wrapping_add(1);
        let token = self.profile_generation;
        let account_token = self.generation;
        let uuid = self.uuid.clone();
        if !silent {
            self.loading = true;
        }
        cx.notify();
        let handle = tasks::spawn(async move { profile::minecraft_profile(&uuid).await });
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
                    Ok(profile) => view.apply_profile(profile, cx),
                    Err(error) => view.notice = Some(Notice::error(error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn apply_profile(&mut self, profile: MinecraftProfile, cx: &mut Context<Self>) {
        let active_skin = profile
            .skins
            .iter()
            .find(|skin| skin.state == "ACTIVE")
            .cloned();
        let variant = active_skin
            .as_ref()
            .map(|skin| SkinModel::from_variant(&skin.variant))
            .unwrap_or(SkinModel::Classic);
        let active_cape_id = profile
            .capes
            .iter()
            .find(|cape| cape.state == "ACTIVE")
            .map(|cape| cape.id.clone());
        self.profile = Some(profile);
        self.skin_model = variant;
        self.original_variant = variant;
        self.original_cape_id = active_cape_id.clone();
        self.selected_cape_id = active_cape_id;
        self.pending_skin = None;
        self.pending_detected_model = None;
        self.pending_generation = self.pending_generation.wrapping_add(1);
        self.active_detected_model = None;
        self.detection_generation = self.detection_generation.wrapping_add(1);
        let detection_token = self.detection_generation;
        let account_token = self.generation;
        if let Some(skin) = active_skin.filter(|skin| !skin.url.is_empty()) {
            let url = skin.url.clone();
            let handle = tasks::spawn(async move {
                match texture::load_url(&url).await {
                    Ok(texture) => texture::detect_skin_model(&texture),
                    Err(_) => None,
                }
            });
            cx.spawn(async move |this, cx| {
                let detected = match handle.await {
                    Ok(detected) => detected,
                    Err(_) => None,
                };
                this.update(cx, |view, cx| {
                    if view.generation != account_token
                        || view.detection_generation != detection_token
                    {
                        return;
                    }
                    if view.pending_skin.is_none() {
                        view.active_detected_model = detected;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        self.fetch_cape_images(cx);
        self.sync_viewer(true, cx);
    }

    fn fetch_cape_images(&mut self, cx: &mut Context<Self>) {
        self.cape_images_epoch = self.cape_images_epoch.wrapping_add(1);
        let token = self.cape_images_epoch;
        let account_token = self.generation;
        self.cape_images.clear();
        self.cape_images.shrink_to_fit();
        let Some(profile) = self.profile.as_ref() else {
            return;
        };
        let targets: Vec<(String, String)> = profile
            .capes
            .iter()
            .filter(|cape| !cape.url.is_empty())
            .map(|cape| (cape.id.clone(), cape.url.clone()))
            .collect();
        if targets.is_empty() {
            return;
        }
        let handle = tasks::spawn(async move {
            futures::future::join_all(targets.into_iter().map(|(id, url)| async move {
                let image = cape_list::fetch_cape_thumb(&url).await;
                (id, image)
            }))
            .await
        });
        cx.spawn(async move |this, cx| {
            let results = match handle.await {
                Ok(results) => results,
                Err(_) => return,
            };
            this.update(cx, |view, cx| {
                if view.cape_images_epoch != token || view.generation != account_token {
                    return;
                }
                for (id, image) in results {
                    view.cape_images.insert(id, image);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn sync_viewer(&mut self, reload: bool, cx: &mut Context<Self>) {
        let skin = if let Some(pending) = self.pending_skin.as_ref() {
            Some(pending.preview.clone())
        } else {
            self.active_skin()
                .filter(|skin| !skin.url.is_empty())
                .map(|skin| TextureSource::Url(skin.url.clone()))
        };
        let cape = self
            .selected_cape_id
            .as_ref()
            .and_then(|id| {
                self.profile
                    .as_ref()?
                    .capes
                    .iter()
                    .find(|cape| &cape.id == id)
            })
            .filter(|cape| !cape.url.is_empty())
            .map(|cape| TextureSource::Url(cape.url.clone()));
        let (animated, quality) = super::cubview::viewer_prefs();
        let weak_eyes = cx.weak_entity();
        let props = CubViewProps {
            skin,
            cape,
            model: self.skin_model,
            animated,
            interactive: true,
            quality,
            rotate: self.motion_rotate,
            eyes: self.motion_eyes,
            on_eyes_found: Some(Rc::new(move |found, cx| {
                weak_eyes
                    .update(cx, |view, cx| {
                        if view.has_eyes != found {
                            view.has_eyes = found;
                            cx.notify();
                        }
                    })
                    .ok();
            })),
        };
        let viewer = self.viewer.clone();
        viewer.update(cx, |viewer, cx| viewer.set_props(props, reload, cx));
    }

    fn toggle_motion_rotate(&mut self, cx: &mut Context<Self>) {
        self.motion_rotate = !self.motion_rotate;
        self.sync_viewer(false, cx);
        cx.notify();
    }

    fn toggle_motion_eyes(&mut self, cx: &mut Context<Self>) {
        self.motion_eyes = !self.motion_eyes;
        self.sync_viewer(false, cx);
        cx.notify();
    }

    fn select_cape(&mut self, cape_id: Option<String>, cx: &mut Context<Self>) {
        if self.processing {
            return;
        }
        self.selected_cape_id = cape_id;
        self.sync_viewer(false, cx);
        cx.notify();
    }

    fn handle_model_change(&mut self, model: SkinModel, cx: &mut Context<Self>) {
        if !texture::can_use_skin_model(self.detected_model(), model) {
            return;
        }
        if self.skin_model == model {
            return;
        }
        self.skin_model = model;
        self.sync_viewer(false, cx);
        cx.notify();
    }

    fn discard_changes(&mut self, cx: &mut Context<Self>) {
        self.pending_generation = self.pending_generation.wrapping_add(1);
        self.pending_skin = None;
        self.pending_detected_model = None;
        self.selected_cape_id = self.original_cape_id.clone();
        self.skin_model = self.original_variant;
        self.sync_viewer(false, cx);
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.processing || self.loading {
            return;
        }
        self.discard_changes(cx);
        self.load_profile(true, true, cx);
        cx.notify();
    }

    fn pick_file_dialog(&mut self, cx: &mut Context<Self>) {
        if self.processing {
            return;
        }
        let handle = tasks::spawn_blocking(|| {
            rfd::FileDialog::new()
                .add_filter("Minecraft Skin", &["png"])
                .pick_file()
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some(path)) = handle.await else {
                return;
            };
            let path = path.to_string_lossy().to_string();
            this.update(cx, |view, cx| view.handle_file_upload(path, cx))
                .ok();
        })
        .detach();
    }

    fn handle_file_upload(&mut self, path: String, cx: &mut Context<Self>) {
        if self.processing {
            return;
        }
        if !path.to_lowercase().ends_with(".png") {
            self.notice = Some(Notice::error("Solo se permiten archivos .png"));
            cx.notify();
            return;
        }
        self.pending_generation = self.pending_generation.wrapping_add(1);
        let token = self.pending_generation;
        let account_token = self.generation;
        let thread_path = path.clone();
        let handle = tasks::spawn_blocking(move || {
            texture::load_file(&thread_path).map(|texture| texture::detect_skin_model(&texture))
        });
        cx.spawn(async move |this, cx| {
            let result = match handle.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            this.update(cx, |view, cx| {
                if view.pending_generation != token || view.generation != account_token {
                    return;
                }
                match result {
                    Ok(detected) => {
                        if let Some(model) = detected {
                            view.skin_model = model;
                        }
                        view.pending_detected_model = detected;
                        view.pending_skin = Some(PendingSkin {
                            file_path: Some(path.clone()),
                            source_url: None,
                            preview: TextureSource::File(path),
                        });
                        view.notice = None;
                        view.sync_viewer(false, cx);
                        cx.notify();
                    }
                    Err(error) => {
                        view.notice = Some(Notice::error(error));
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn handle_dropped_paths(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let png = paths
            .into_iter()
            .find(|path| path.to_lowercase().ends_with(".png"));
        if let Some(path) = png {
            self.handle_file_upload(path, cx);
        } else {
            self.notice = Some(Notice::error("Solo se permiten archivos .png"));
            cx.notify();
        }
    }

    fn handle_catalog_pick(&mut self, skin: CatalogSkin, cx: &mut Context<Self>) {
        if self.processing {
            return;
        }
        let view_url = mosaicary::catalog_view_url(&skin.png);
        let source_url = skin.png.clone();
        let catalog_model = skin.model.clone();
        let view_url_for_load = view_url.clone();
        self.pending_generation = self.pending_generation.wrapping_add(1);
        let token = self.pending_generation;
        let account_token = self.generation;
        let handle = tasks::spawn(async move {
            match texture::load_url(&view_url_for_load).await {
                Ok(texture) => texture::detect_skin_model(&texture),
                Err(_) => None,
            }
        });
        cx.spawn(async move |this, cx| {
            let detected = match handle.await {
                Ok(detected) => detected,
                Err(_) => None,
            };
            this.update(cx, |view, cx| {
                if view.pending_generation != token || view.generation != account_token {
                    return;
                }
                view.skin_model = if detected == Some(SkinModel::Slim) {
                    SkinModel::Slim
                } else {
                    SkinModel::from_model(&catalog_model)
                };
                view.pending_detected_model = detected;
                view.pending_skin = Some(PendingSkin {
                    file_path: None,
                    source_url: Some(source_url),
                    preview: TextureSource::Url(view_url),
                });
                view.notice = None;
                view.sync_viewer(false, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn save_changes(&mut self, cx: &mut Context<Self>) {
        if self.processing {
            return;
        }
        if !texture::can_use_skin_model(self.detected_model(), self.skin_model) {
            self.notice = Some(Notice::error(
                "Skin delgada (Alex): no se puede cambiar a Clásico para evitar franjas negras en los brazos.",
            ));
            cx.notify();
            return;
        }
        self.processing = true;
        self.notice = None;
        let uuid = self.uuid.clone();
        let account_token = self.generation;
        let pending = self.pending_skin.clone();
        let original_variant = self.original_variant;
        let current_model = self.skin_model;
        let original_cape = self.original_cape_id.clone();
        let selected_cape = self.selected_cape_id.clone();
        let active_skin_url = self
            .active_skin()
            .map(|skin| skin.url.clone())
            .filter(|url| !url.is_empty());
        cx.notify();
        let handle = tasks::spawn(async move {
            let mut skin_changed = false;
            if let Some(pending) = pending {
                let variant = current_model.as_str();
                if let Some(url) = pending.source_url.as_deref() {
                    profile::upload_skin_url(&uuid, url, variant).await?;
                } else if let Some(path) = pending.file_path.as_deref() {
                    profile::upload_skin_file(&uuid, path, variant).await?;
                }
                skin_changed = true;
            } else if current_model != original_variant
                && let Some(url) = active_skin_url.as_deref()
            {
                profile::upload_skin_url(&uuid, url, current_model.as_str()).await?;
                skin_changed = true;
            }
            if selected_cape != original_cape {
                match selected_cape.as_deref() {
                    None => profile::unequip_cape(&uuid).await?,
                    Some(id) => profile::equip_cape(&uuid, id).await?,
                }
            }
            Ok::<bool, String>(skin_changed || selected_cape != original_cape)
        });
        cx.spawn(async move |this, cx| {
            let result = match handle.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            this.update(cx, |view, cx| {
                if view.generation != account_token {
                    return;
                }
                view.processing = false;
                match result {
                    Ok(changed) => {
                        if changed {
                            view.notice = Some(Notice::titled(
                                NoticeKind::Success,
                                "Cambios guardados",
                                "Tus cambios se aplicaron correctamente a tu cuenta.",
                            ));
                        }
                        view.discard_changes(cx);
                        view.load_profile(true, true, cx);
                        cx.notify();
                    }
                    Err(error) => {
                        if is_rate_limit_error(&error) {
                            view.notice = Some(Notice::titled(
                                NoticeKind::Error,
                                "Demasiados cambios",
                                "Estás haciendo cambios muy rápido. Esperá unos segundos antes de volver a intentarlo.",
                            ));
                        } else {
                            view.notice = Some(Notice::error(error));
                        }
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }
}

fn is_rate_limit_error(error: &str) -> bool {
    let message = error.to_lowercase();
    message.contains("429")
        || message.contains("too many requests")
        || message.contains("rate limit")
}

impl Render for SkinCapeManager {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens.clone();
        let loading = self.loading;
        let processing = self.processing;
        let profile = self.profile.clone();
        let classic_locked = self.classic_locked();
        let detected_model = self.detected_model();
        let has_pending_skin = self.pending_skin.is_some();
        let has_pending = self.has_pending();
        let has_skin = self.has_skin();
        let motion_rotate = self.motion_rotate;
        let motion_eyes = self.motion_eyes;
        let has_eyes = self.has_eyes;
        let motion_allowed = super::cubview::viewer_prefs().0;
        let dragging_png = self.dragging_png;
        let drop_target_active = self.drop_target_active;
        let selected_cape_id = self.selected_cape_id.clone();
        let cape_images = self.cape_images.clone();

        let refresh_disabled = processing || loading;
        let refresh = div()
            .id("skin-cape-refresh")
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.0))
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
            .text_color(tokens.text_secondary)
            .when(refresh_disabled, |this| {
                this.opacity(tokens.disabled_opacity).cursor_not_allowed()
            })
            .when(!refresh_disabled, |this| {
                this.cursor_pointer().hover(|style| {
                    style
                        .bg(tokens.surface_selected)
                        .text_color(tokens.text_primary)
                })
            })
            .aria_label("Cargando perfil de Minecraft...")
            .child(if loading {
                spinner(tokens.text_secondary, 12.0)
            } else {
                svg_icon("icons/ui/refresh.svg", 14.0, tokens.text_secondary)
            });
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
            .id("skin-cape-manager")
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .flex_1()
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
                            .text_size(px(10.5))
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_primary)
                            .child("SKIN Y CAPA"),
                    )
                    .child(refresh),
            );
        if let Some(notice) = self.notice.as_ref() {
            root = root.child(render_notice(&tokens, notice));
        }

        if loading && profile.is_none() {
            root = root.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .p(px(24.0))
                    .text_size(px(11.2))
                    .text_color(tokens.text_secondary)
                    .child(spinner(tokens.accent, 14.0))
                    .child("Cargando perfil de Minecraft..."),
            );
        } else if let Some(profile) = profile {
            let active_cape = profile
                .capes
                .iter()
                .find(|cape| cape.state == "ACTIVE")
                .cloned();
            let entity_rotate = cx.entity();
            let entity_model = cx.entity();
            let entity_pick = cx.entity();
            let entity_catalog = cx.entity();
            let entity_cape = cx.entity();
            let entity_discard = cx.entity();
            let entity_save = cx.entity();
            let rotate_handler: Rc<dyn Fn(&mut Window, &mut gpui::App)> =
                Rc::new(move |_window, cx| {
                    entity_rotate.update(cx, |view, cx| view.toggle_motion_rotate(cx));
                });
            let entity_eyes = cx.entity();
            let eyes_handler: Rc<dyn Fn(&mut Window, &mut gpui::App)> =
                Rc::new(move |_window, cx| {
                    entity_eyes.update(cx, |view, cx| view.toggle_motion_eyes(cx));
                });
            let model_handler: Rc<dyn Fn(SkinModel, &mut Window, &mut gpui::App)> =
                Rc::new(move |model, _window, cx| {
                    entity_model.update(cx, |view, cx| view.handle_model_change(model, cx));
                });
            let pick_handler: Rc<dyn Fn(&mut Window, &mut gpui::App)> =
                Rc::new(move |_window, cx| {
                    entity_pick.update(cx, |view, cx| view.pick_file_dialog(cx));
                });
            let catalog_handler: Rc<dyn Fn(&mut Window, &mut gpui::App)> =
                Rc::new(move |_window, cx| {
                    entity_catalog.update(cx, |view, cx| {
                        view.catalog
                            .update(cx, |modal, cx| modal.set_open(true, cx));
                    });
                });
            let cape_handler: Rc<dyn Fn(Option<String>, &mut Window, &mut gpui::App)> =
                Rc::new(move |cape_id, _window, cx| {
                    entity_cape.update(cx, |view, cx| view.select_cape(cape_id, cx));
                });
            let discard_handler: Rc<dyn Fn(&mut Window, &mut gpui::App)> =
                Rc::new(move |_window, cx| {
                    entity_discard.update(cx, |view, cx| view.discard_changes(cx));
                });
            let save_handler: Rc<dyn Fn(&mut Window, &mut gpui::App)> =
                Rc::new(move |_window, cx| {
                    entity_save.update(cx, |view, cx| view.save_changes(cx));
                });

            let preview = render_skin_preview(SkinPreviewProps {
                tokens: &tokens,
                viewer: self.viewer.clone(),
                has_skin,
                dragging_png,
                drop_target_active,
                rotate: motion_rotate,
                eyes: motion_eyes,
                has_eyes,
                motion_allowed,
                on_toggle_rotate: rotate_handler,
                on_toggle_eyes: eyes_handler,
            });
            let mut preview_card = div()
                .id("skin-cape-preview")
                .relative()
                .flex()
                .flex_col()
                .w_full()
                .min_h(px(260.0))
                .h(px(300.0))
                .bg(tokens.bg_card)
                .border_1()
                .border_color(tokens.border)
                .rounded(tokens.radius)
                .overflow_hidden()
                .on_drag_move::<ExternalPaths>(cx.listener(
                    |this, event: &DragMoveEvent<ExternalPaths>, _window, cx| {
                        let has_png = event
                            .dragged_item()
                            .downcast_ref::<ExternalPaths>()
                            .is_some_and(|paths| {
                                paths.paths().iter().any(|path| {
                                    path.to_string_lossy().to_lowercase().ends_with(".png")
                                })
                            });
                        let inside = event.bounds.contains(&event.event.position);
                        let drop_active = has_png && inside;
                        if this.dragging_png != has_png || this.drop_target_active != drop_active {
                            this.dragging_png = has_png;
                            this.drop_target_active = drop_active;
                            cx.notify();
                        }
                    },
                ))
                .on_file_drop_exit(cx.listener(|this, _event: &FileDropEvent, _window, cx| {
                    if this.dragging_png || this.drop_target_active {
                        this.dragging_png = false;
                        this.drop_target_active = false;
                        cx.notify();
                    }
                }))
                .on_drop::<ExternalPaths>(cx.listener(
                    |this, paths: &ExternalPaths, _window, cx| {
                        let list: Vec<String> = paths
                            .paths()
                            .iter()
                            .map(|path| path.to_string_lossy().to_string())
                            .collect();
                        this.dragging_png = false;
                        this.drop_target_active = false;
                        this.handle_dropped_paths(list, cx);
                    },
                ))
                .child(preview);
            if has_pending {
                preview_card = preview_card.child(
                    div()
                        .absolute()
                        .bottom(px(12.0))
                        .right(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(round_icon_button(
                            &tokens,
                            "skin-cape-discard",
                            false,
                            processing,
                            "icons/ui/close.svg",
                            "Descartar",
                            discard_handler,
                        ))
                        .child(round_icon_button(
                            &tokens,
                            "skin-cape-save",
                            true,
                            processing,
                            "icons/ui/check.svg",
                            "Guardar cambios",
                            save_handler,
                        )),
                );
            }
            let upload_label = if dragging_png && drop_target_active {
                "Suelta la skin aquí"
            } else {
                "Arrastra tu skin o haz clic para subirla"
            };
            preview_card = preview_card.child(
                div()
                    .absolute()
                    .left(px(12.0))
                    .bottom(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .max_w(gpui::relative(0.78))
                    .child(preview_cta(
                        &tokens,
                        "skin-cape-upload",
                        "icons/ui/upload.svg",
                        upload_label,
                        dragging_png && drop_target_active,
                        processing,
                        pick_handler,
                    ))
                    .child(preview_cta(
                        &tokens,
                        "skin-cape-catalog",
                        "icons/ui/search.svg",
                        "Catálogo",
                        false,
                        processing,
                        catalog_handler,
                    )),
            );
            preview_card =
                preview_card.child(div().absolute().top(px(12.0)).right(px(12.0)).child(
                    model_selector(
                        &tokens,
                        "skin-cape-model",
                        self.skin_model,
                        processing,
                        classic_locked,
                        model_handler,
                    ),
                ));
            root = root.child(preview_card);
            root = root.child(render_skin_preview_notice(
                &tokens,
                classic_locked,
                has_pending_skin && detected_model.is_some(),
            ));
            if !profile.capes.is_empty() {
                root = root.child(render_cape_list(
                    &tokens,
                    &profile.capes,
                    selected_cape_id.as_deref(),
                    active_cape.as_ref().map(|cape| cape.id.as_str()),
                    processing,
                    &cape_images,
                    cape_handler,
                ));
            }
        }
        root.child(self.catalog.clone())
    }
}

fn render_skin_preview_notice(
    tokens: &Tokens,
    classic_locked: bool,
    model_detected: bool,
) -> AnyElement {
    if classic_locked {
        return model_locked_notice(tokens);
    }
    if !model_detected {
        return div().into_any_element();
    }
    div()
        .flex()
        .items_start()
        .gap(px(8.0))
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_card)
        .text_size(px(10.08))
        .line_height(px(14.112))
        .text_color(tokens.text_secondary)
        .child(svg_icon(
            "icons/ui/check-circle.svg",
            14.0,
            tokens.text_muted,
        ))
        .child(
            div()
                .min_w(px(0.0))
                .child("Detectado según la skin. Podés cambiarlo."),
        )
        .into_any_element()
}
