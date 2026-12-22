use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, DragMoveEvent, Entity, ExternalPaths, FileDropEvent,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Render,
    RenderImage, ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::account_capes::{AccountCapesProps, render_account_capes};
use super::cape_list::{self, CapeListProps, render_cape_list};
use super::catalog::SkinCatalogModal;
use super::cubview::{CubView, CubViewProps};
use super::skin_preview::{SkinPreviewProps, render_skin_preview};
use super::texture::{self, SkinModel, TextureSource};
use super::{
    Notice, NoticeKind, PendingTexture, model_locked_notice, model_selector, preview_cta,
    render_notice, round_icon_button, spinner, svg_icon,
};
use crate::callbacks::*;
use crate::services::mosaicary::{self, CatalogKind, CatalogSkin};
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
    pending_skin: Option<PendingTexture>,
    motion_rotate: bool,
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
    cape_scroll: ScrollHandle,
    account_capes_open: bool,
    account_capes_loading: bool,
    account_capes_epoch: u64,
}

impl SkinCapeManager {
    pub fn new(cx: &mut Context<Self>, tokens: Tokens, uuid: String) -> Self {
        let viewer = cx.new(|cx| CubView::new(cx, tokens));
        let catalog = cx.new(|cx| SkinCatalogModal::new(cx, tokens, CatalogKind::Skins));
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
            cape_scroll: ScrollHandle::new(),
            account_capes_open: false,
            account_capes_loading: false,
            account_capes_epoch: 0,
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
        self.dragging_png = false;
        self.drop_target_active = false;
        self.account_capes_open = false;
        self.account_capes_loading = false;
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
        self.pending_skin.is_some() || self.skin_model != self.original_variant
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
        self.apply_active_cape(&profile);
        self.profile = Some(profile);
        self.skin_model = variant;
        self.original_variant = variant;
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
                let detected = handle.await.unwrap_or_default();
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

    fn apply_active_cape(&mut self, profile: &MinecraftProfile) {
        self.original_cape_id = profile
            .capes
            .iter()
            .find(|cape| cape.state == "ACTIVE")
            .map(|cape| cape.id.clone());
        self.selected_cape_id = self.original_cape_id.clone();
    }

    fn open_account_capes(&mut self, cx: &mut Context<Self>) {
        self.account_capes_open = true;
        self.reload_capes(cx);
        cx.notify();
    }

    /// Pide de nuevo las capas de la cuenta sin tocar la skin que esté sin guardar.
    fn reload_capes(&mut self, cx: &mut Context<Self>) {
        if self.account_capes_loading || self.processing {
            return;
        }
        self.account_capes_loading = true;
        let account_token = self.generation;
        let token = self.account_capes_epoch;
        let uuid = self.uuid.clone();
        let handle = tasks::spawn(async move { profile::minecraft_profile(&uuid).await });
        cx.spawn(async move |this, cx| {
            let result = match handle.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            this.update(cx, |view, cx| {
                if view.generation != account_token || view.account_capes_epoch != token {
                    return;
                }
                view.account_capes_loading = false;
                match result {
                    Ok(next) => {
                        view.apply_active_cape(&next);
                        if let Some(profile) = view.profile.as_mut() {
                            profile.capes = next.capes;
                        }
                        view.fetch_cape_images(cx);
                        view.sync_viewer(false, cx);
                    }
                    Err(error) => {
                        view.account_capes_open = false;
                        view.notice = Some(Notice::error(error));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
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
        let props = CubViewProps {
            skin,
            cape,
            model: self.skin_model,
            animated,
            interactive: true,
            quality,
            rotate: self.motion_rotate,
        };
        let viewer = self.viewer.clone();
        viewer.update(cx, |viewer, cx| viewer.set_props(props, reload, cx));
    }

    fn toggle_motion_rotate(&mut self, cx: &mut Context<Self>) {
        self.motion_rotate = !self.motion_rotate;
        self.sync_viewer(false, cx);
        cx.notify();
    }

    /// La capa se aplica al momento; la skin sí espera a que se guarde.
    fn select_cape(&mut self, cape_id: Option<String>, cx: &mut Context<Self>) {
        self.account_capes_open = false;
        if self.processing || self.selected_cape_id == cape_id {
            cx.notify();
            return;
        }
        // Una lista pedida antes de este cambio ya no vale.
        self.account_capes_epoch = self.account_capes_epoch.wrapping_add(1);
        self.account_capes_loading = false;
        self.processing = true;
        self.notice = None;
        self.selected_cape_id = cape_id.clone();
        self.viewer.update(cx, |viewer, _cx| viewer.face_back());
        self.sync_viewer(false, cx);
        cx.notify();
        let account_token = self.generation;
        let uuid = self.uuid.clone();
        let handle = tasks::spawn(async move {
            match cape_id.as_deref() {
                None => profile::unequip_cape(&uuid).await,
                Some(id) => profile::equip_cape(&uuid, id).await,
            }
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
                    Ok(()) => view.original_cape_id = view.selected_cape_id.clone(),
                    Err(error) => {
                        view.selected_cape_id = view.original_cape_id.clone();
                        view.notice = Some(save_error_notice(error));
                        view.sync_viewer(false, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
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
                .add_filter(
                    crate::services::i18n::t("filePicker.minecraftSkin"),
                    &["png"],
                )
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
                        view.pending_skin = Some(PendingTexture {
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
            let detected = handle.await.unwrap_or_default();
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
                view.pending_skin = Some(PendingTexture {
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
            Ok::<bool, String>(skin_changed)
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
                        view.notice = Some(save_error_notice(error));
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }
}

fn save_error_notice(error: String) -> Notice {
    if is_rate_limit_error(&error) {
        Notice::titled(
            NoticeKind::Error,
            "Demasiados cambios",
            "Estás haciendo cambios muy rápido. Esperá unos segundos antes de volver a intentarlo.",
        )
    } else {
        Notice::error(error)
    }
}

fn is_rate_limit_error(error: &str) -> bool {
    let message = error.to_lowercase();
    message.contains("429")
        || message.contains("too many requests")
        || message.contains("rate limit")
}

impl Render for SkinCapeManager {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens;
        let loading = self.loading;
        let processing = self.processing;
        let profile = self.profile.clone();
        let classic_locked = self.classic_locked();
        let detected_model = self.detected_model();
        let has_pending_skin = self.pending_skin.is_some();
        let has_pending = self.has_pending();
        let has_skin = self.has_skin();
        let motion_rotate = self.motion_rotate;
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
                            .child(
                                crate::services::i18n::t("userMenu.skinCape.title").to_uppercase(),
                            ),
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
            let entity_rotate = cx.entity();
            let entity_model = cx.entity();
            let entity_pick = cx.entity();
            let entity_catalog = cx.entity();
            let entity_cape = cx.entity();
            let entity_account_capes = cx.entity();
            let entity_discard = cx.entity();
            let entity_save = cx.entity();
            let rotate_handler: Callback = Rc::new(move |_window, cx| {
                entity_rotate.update(cx, |view, cx| view.toggle_motion_rotate(cx));
            });
            let model_handler: Callback1<SkinModel> = Rc::new(move |model, _window, cx| {
                entity_model.update(cx, |view, cx| view.handle_model_change(model, cx));
            });
            let pick_handler: Callback = Rc::new(move |_window, cx| {
                entity_pick.update(cx, |view, cx| view.pick_file_dialog(cx));
            });
            let catalog_handler: Callback = Rc::new(move |_window, cx| {
                entity_catalog.update(cx, |view, cx| {
                    view.catalog
                        .update(cx, |modal, cx| modal.set_open(true, cx));
                });
            });
            let cape_handler: Callback1<Option<String>> = Rc::new(move |cape_id, _window, cx| {
                entity_cape.update(cx, |view, cx| view.select_cape(cape_id, cx));
            });
            let discard_handler: Callback = Rc::new(move |_window, cx| {
                entity_discard.update(cx, |view, cx| view.discard_changes(cx));
            });
            let save_handler: Callback = Rc::new(move |_window, cx| {
                entity_save.update(cx, |view, cx| view.save_changes(cx));
            });

            let preview = render_skin_preview(SkinPreviewProps {
                tokens: &tokens,
                viewer: self.viewer.clone(),
                has_skin,
                dragging_png,
                drop_target_active,
                rotate: motion_rotate,
                motion_allowed,
                on_toggle_rotate: rotate_handler,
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
                // Mismo cierre que el overlay principal: el Ended no llega a
                // on_file_drop_exit y sin esto el estado quedaba pegado.
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _event, _window, cx| {
                        if this.dragging_png || this.drop_target_active {
                            this.dragging_png = false;
                            this.drop_target_active = false;
                            cx.notify();
                        }
                    }),
                )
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
                    CapeListProps {
                        capes: &profile.capes,
                        selected_cape_id: selected_cape_id.as_deref(),
                        active_cape_id: self.original_cape_id.as_deref(),
                        processing,
                        images: &cape_images,
                        scroll: &self.cape_scroll,
                        on_select: cape_handler,
                        on_delete: None,
                    },
                    window,
                ));
            }
            root = root.child(div().flex().child(preview_cta(
                &tokens,
                "account-capes-open",
                "icons/ui/search.svg",
                crate::services::i18n::t("userMenu.skinCape.catalog.capesTitle"),
                false,
                processing,
                Rc::new(move |_window, cx| {
                    entity_account_capes.update(cx, |view, cx| view.open_account_capes(cx));
                }),
            )));
            if self.account_capes_open {
                let entity_pick = cx.entity();
                let entity_close = cx.entity();
                root = root.child(render_account_capes(
                    AccountCapesProps {
                        tokens: &tokens,
                        capes: &profile.capes,
                        active_cape_id: self.original_cape_id.as_deref(),
                        images: &cape_images,
                        loading: self.account_capes_loading,
                        on_pick: Rc::new(move |cape_id, _window, cx| {
                            entity_pick.update(cx, |view, cx| view.select_cape(Some(cape_id), cx));
                        }),
                        on_close: Rc::new(move |_window, cx| {
                            entity_close.update(cx, |view, cx| {
                                view.account_capes_open = false;
                                cx.notify();
                            });
                        }),
                    },
                    window,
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
