use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Render, RenderImage, ScrollHandle, StatefulInteractiveElement, Styled, Window,
    div, px,
};

use super::cape_list::{self, CapeListProps, render_cape_list};
use super::catalog::SkinCatalogModal;
use super::cubview::{CubView, CubViewProps};
use super::skin_preview::rotate_button;
use super::texture::{self, SkinModel, Texture, TextureSource};
use super::{
    Notice, NoticeKind, PendingTexture, model_locked_notice, model_selector, preview_cta,
    render_notice, round_icon_button, svg_icon,
};
use crate::callbacks::*;
use crate::services::mosaicary::{self, CatalogKind, CatalogSkin};
use crate::services::profile::{self, ProfileCape, YggdrasilSkinProfile};
use crate::services::{i18n, tasks};
use crate::theme::Tokens;

const CHANGE_URL: &str = "https://accounts.cubiclauncher.org/";

pub struct CubicAuthSkinManager {
    tokens: Tokens,
    uuid: String,
    profile: Option<YggdrasilSkinProfile>,
    loading: bool,
    error: bool,
    processing: bool,
    notice: Option<Notice>,
    skin_model: SkinModel,
    original_variant: SkinModel,
    detected_model: Option<SkinModel>,
    pending_skin: Option<PendingTexture>,
    capes: Vec<ProfileCape>,
    original_cape_id: Option<String>,
    selected_cape_id: Option<String>,
    cape_images: HashMap<String, Option<Arc<RenderImage>>>,
    viewer: Entity<CubView>,
    motion_rotate: bool,
    catalog: Entity<SkinCatalogModal>,
    cape_catalog: Entity<SkinCatalogModal>,
    cape_scroll: ScrollHandle,
    generation: u64,
    profile_generation: u64,
    pending_generation: u64,
    capes_generation: u64,
}

impl CubicAuthSkinManager {
    pub fn new(cx: &mut Context<Self>, tokens: Tokens, uuid: String) -> Self {
        let viewer = cx.new(|cx| CubView::new(cx, tokens));
        let catalog = cx.new(|cx| SkinCatalogModal::new(cx, tokens, CatalogKind::Skins));
        let cape_catalog = cx.new(|cx| SkinCatalogModal::new(cx, tokens, CatalogKind::Capes));
        {
            let weak = cx.weak_entity();
            cape_catalog.update(cx, |modal, _cx| {
                modal.set_on_pick(Rc::new(move |cape, _window, cx| {
                    weak.update(cx, |view, cx| view.handle_cape_pick(cape, cx))
                        .ok();
                }));
            });
        }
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
            error: false,
            processing: false,
            notice: None,
            skin_model: SkinModel::Classic,
            original_variant: SkinModel::Classic,
            detected_model: None,
            pending_skin: None,
            capes: Vec::new(),
            original_cape_id: None,
            selected_cape_id: None,
            cape_images: HashMap::new(),
            viewer,
            motion_rotate: true,
            catalog,
            cape_catalog,
            cape_scroll: ScrollHandle::new(),
            generation: 0,
            profile_generation: 0,
            pending_generation: 0,
            capes_generation: 0,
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
        self.profile = None;
        self.loading = false;
        self.error = false;
        self.processing = false;
        self.notice = None;
        self.skin_model = SkinModel::Classic;
        self.original_variant = SkinModel::Classic;
        self.detected_model = None;
        self.pending_skin = None;
        self.capes.clear();
        self.original_cape_id = None;
        self.selected_cape_id = None;
        self.cape_images.clear();
        self.motion_rotate = true;
        self.viewer.update(cx, |viewer, cx| viewer.clear(cx));
        self.catalog.update(cx, |modal, cx| modal.reset(cx));
        self.cape_catalog.update(cx, |modal, cx| modal.reset(cx));
        if !self.uuid.is_empty() {
            self.load_profile(cx);
        } else {
            cx.notify();
        }
    }

    fn classic_locked(&self) -> bool {
        self.detected_model == Some(SkinModel::Slim)
    }

    fn has_preview(&self) -> bool {
        self.pending_skin.is_some()
            || self.profile.as_ref().is_some_and(|profile| {
                profile.image.is_some()
                    || profile
                        .skin_url
                        .as_deref()
                        .is_some_and(|url| !url.is_empty())
            })
    }

    fn has_pending(&self) -> bool {
        self.pending_skin.is_some()
    }

    fn load_profile(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.uuid.is_empty() {
            return;
        }
        self.loading = true;
        self.error = false;
        self.load_capes(cx);
        self.profile_generation = self.profile_generation.wrapping_add(1);
        let token = self.profile_generation;
        let account_token = self.generation;
        let uuid = self.uuid.clone();
        cx.notify();
        let handle = tasks::spawn(async move { profile::cubic_auth_skin_profile(&uuid).await });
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
                        let detected = detect_profile_model(&next);
                        let original = SkinModel::from_model(&next.model);
                        view.original_variant = original;
                        view.profile = Some(next);
                        if view.pending_skin.is_none() {
                            view.skin_model = original;
                            view.detected_model = detected;
                        }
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

    fn load_capes(&mut self, cx: &mut Context<Self>) {
        self.capes_generation = self.capes_generation.wrapping_add(1);
        let token = self.capes_generation;
        let account_token = self.generation;
        let uuid = self.uuid.clone();
        let handle = tasks::spawn(async move {
            let loaded = profile::cubic_auth_capes(&uuid).await?;
            let images = futures::future::join_all(loaded.capes.iter().map(|cape| async move {
                (
                    cape.id.clone(),
                    cape_list::fetch_cape_thumb(&cape.url).await,
                )
            }))
            .await;
            Ok::<_, String>((loaded, images))
        });
        cx.spawn(async move |this, cx| {
            let result = match handle.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            this.update(cx, |view, cx| {
                if view.capes_generation != token || view.generation != account_token {
                    return;
                }
                match result {
                    Ok((loaded, images)) => {
                        view.capes = loaded.capes;
                        view.original_cape_id = loaded.selected.clone();
                        if let Some(index) = view
                            .capes
                            .iter()
                            .position(|cape| Some(&cape.id) == loaded.selected.as_ref())
                        {
                            view.cape_scroll.scroll_to_item(index);
                        }
                        view.selected_cape_id = loaded.selected;
                        view.cape_images = images.into_iter().collect();
                        view.sync_viewer(false, cx);
                    }
                    Err(error) => view.notice = Some(Notice::error(error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn cape_source(&self) -> Option<TextureSource> {
        let selected = self.selected_cape_id.as_ref()?;
        self.capes
            .iter()
            .find(|cape| &cape.id == selected)
            .map(|cape| TextureSource::Url(cape.url.clone()))
    }

    fn select_cape(&mut self, cape_id: Option<String>, cx: &mut Context<Self>) {
        if self.processing || self.selected_cape_id == cape_id {
            return;
        }
        self.selected_cape_id = cape_id.clone();
        let uuid = self.uuid.clone();
        self.apply_cape(
            async move { profile::select_cubic_auth_cape(&uuid, cape_id.as_deref()).await },
            cx,
        );
    }

    fn delete_cape(&mut self, cape_id: String, cx: &mut Context<Self>) {
        let uuid = self.uuid.clone();
        self.apply_cape(
            async move { profile::delete_cubic_auth_cape(&uuid, &cape_id).await },
            cx,
        );
    }

    fn handle_cape_pick(&mut self, cape: CatalogSkin, cx: &mut Context<Self>) {
        let uuid = self.uuid.clone();
        self.apply_cape(
            async move { profile::upload_cubic_auth_cape_url(&uuid, &cape.png).await },
            cx,
        );
    }

    fn handle_cape_file(&mut self, path: String, cx: &mut Context<Self>) {
        let uuid = self.uuid.clone();
        self.apply_cape(
            async move { profile::upload_cubic_auth_cape(&uuid, &path).await },
            cx,
        );
    }

    /// Los cambios de capa se envían al momento; la skin sí espera a que se guarde.
    fn apply_cape(
        &mut self,
        work: impl Future<Output = Result<(), String>> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.processing {
            return;
        }
        self.processing = true;
        self.notice = None;
        self.capes_generation = self.capes_generation.wrapping_add(1);
        self.viewer.update(cx, |viewer, _cx| viewer.face_back());
        self.sync_viewer(false, cx);
        cx.notify();
        let account_token = self.generation;
        let handle = tasks::spawn(work);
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
                    Ok(()) => {
                        view.original_cape_id = view.selected_cape_id.clone();
                        view.load_capes(cx);
                    }
                    Err(error) => {
                        view.selected_cape_id = view.original_cape_id.clone();
                        view.notice = Some(Notice::error(error));
                        view.sync_viewer(false, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.processing || self.loading {
            return;
        }
        self.load_profile(cx);
    }

    fn sync_viewer(&mut self, reload: bool, cx: &mut Context<Self>) {
        let source = if let Some(pending) = self.pending_skin.as_ref() {
            Some(pending.preview.clone())
        } else if let Some(profile) = self.profile.as_ref() {
            if let Some(image) = profile.image.clone() {
                Some(TextureSource::Image(image))
            } else {
                profile
                    .skin_url
                    .clone()
                    .filter(|url| !url.is_empty())
                    .map(TextureSource::Url)
            }
        } else {
            None
        };
        let (animated, quality) = super::cubview::viewer_prefs();
        let props = CubViewProps {
            skin: source,
            cape: self.cape_source(),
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

    fn pick_file_dialog(
        &mut self,
        filter: &'static str,
        on_file: fn(&mut Self, String, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        if self.processing {
            return;
        }
        let handle = tasks::spawn_blocking(move || {
            rfd::FileDialog::new()
                .add_filter(i18n::t(filter), &["png"])
                .pick_file()
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some(path)) = handle.await else {
                return;
            };
            let path = path.to_string_lossy().to_string();
            this.update(cx, |view, cx| on_file(view, path, cx)).ok();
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
                        view.detected_model = detected;
                        if let Some(model) = detected {
                            view.skin_model = model;
                        }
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
                view.detected_model = detected;
                view.skin_model = if detected == Some(SkinModel::Slim) {
                    SkinModel::Slim
                } else {
                    SkinModel::from_model(&catalog_model)
                };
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

    fn handle_model_change(&mut self, model: SkinModel, cx: &mut Context<Self>) {
        if !texture::can_use_skin_model(self.detected_model, model) {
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
        self.skin_model = self.original_variant;
        self.detected_model = self.profile.as_ref().and_then(detect_profile_model);
        self.sync_viewer(false, cx);
        cx.notify();
    }

    fn save_changes(&mut self, cx: &mut Context<Self>) {
        if !self.has_pending() || self.processing {
            return;
        }
        self.processing = true;
        self.notice = None;
        let uuid = self.uuid.clone();
        let account_token = self.generation;
        let pending = self.pending_skin.clone();
        let model = self.skin_model.as_str().to_string();
        cx.notify();
        let handle = tasks::spawn(async move {
            if let Some(pending) = pending {
                if let Some(url) = pending.source_url.as_deref() {
                    profile::upload_yggdrasil_skin_url(&uuid, url, &model).await?;
                } else if let Some(path) = pending.file_path.as_deref() {
                    profile::upload_yggdrasil_skin(&uuid, path, &model).await?;
                }
            }
            Ok::<(), String>(())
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
                    Ok(()) => {
                        view.pending_skin = None;
                        view.pending_generation = view.pending_generation.wrapping_add(1);
                        view.notice = Some(Notice::titled(
                            NoticeKind::Success,
                            &i18n::t("userMenu.skinCape.changesSaved"),
                            &i18n::t("userMenu.skinCape.changesSavedDesc"),
                        ));
                        view.load_profile(cx);
                    }
                    Err(error) => {
                        view.notice = Some(Notice::error(error));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl CubicAuthSkinManager {
    fn render_capes(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens;
        let entity_select = cx.entity();
        let entity_delete = cx.entity();
        let entity_file = cx.entity();
        let entity_catalog = cx.entity();
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .w_full()
            .min_w(px(0.0))
            .child(render_cape_list(
                &tokens,
                CapeListProps {
                    capes: &self.capes,
                    selected_cape_id: self.selected_cape_id.as_deref(),
                    active_cape_id: self.original_cape_id.as_deref(),
                    processing: self.processing,
                    images: &self.cape_images,
                    scroll: &self.cape_scroll,
                    on_select: Rc::new(move |cape_id, _window, cx| {
                        entity_select.update(cx, |view, cx| view.select_cape(cape_id, cx));
                    }),
                    on_delete: Some(Rc::new(move |cape_id, _window, cx| {
                        entity_delete.update(cx, |view, cx| view.delete_cape(cape_id, cx));
                    })),
                },
                window,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(preview_cta(
                        &tokens,
                        "cubic-cape-upload",
                        "icons/ui/upload.svg",
                        i18n::t("userMenu.skinCape.uploadCape"),
                        false,
                        self.processing,
                        Rc::new(move |_window, cx| {
                            entity_file.update(cx, |view, cx| {
                                view.pick_file_dialog(
                                    "filePicker.minecraftCape",
                                    Self::handle_cape_file,
                                    cx,
                                );
                            });
                        }),
                    ))
                    .child(preview_cta(
                        &tokens,
                        "cubic-cape-catalog",
                        "icons/ui/search.svg",
                        i18n::t("userMenu.skinCape.catalog.capesTitle"),
                        false,
                        self.processing,
                        Rc::new(move |_window, cx| {
                            entity_catalog.update(cx, |view, cx| {
                                view.cape_catalog
                                    .update(cx, |modal, cx| modal.set_open(true, cx));
                            });
                        }),
                    )),
            )
    }
}

fn detect_profile_model(profile: &YggdrasilSkinProfile) -> Option<SkinModel> {
    let image = profile.image.as_ref()?;
    let texture = Texture::from_render_image(image)?;
    texture::detect_skin_model(&texture)
}

impl Render for CubicAuthSkinManager {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens;
        let loading = self.loading;
        let error = self.error;
        let processing = self.processing;
        let has_preview = self.has_preview();
        let classic_locked = self.classic_locked();
        let has_pending = self.has_pending();
        let refresh_disabled = loading || processing;
        let refresh = div()
            .id("cubic-skin-refresh")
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
            .id("cubic-auth-skin")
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
                            .child("Skin de CubicAuth"),
                    )
                    .child(refresh),
            );
        if let Some(notice) = self.notice.as_ref() {
            root = root.child(render_notice(&tokens, notice));
        }
        if error {
            root = root.child(
                div()
                    .text_size(px(10.92))
                    .line_height(px(16.38))
                    .text_color(tokens.error)
                    .child("No se pudo cargar la skin de la cuenta. Revisa tu conexión y vuelve a actualizar."),
            );
        }
        let entity_model = cx.entity();
        let entity_pick = cx.entity();
        let entity_catalog = cx.entity();
        let entity_discard = cx.entity();
        let entity_save = cx.entity();
        let model_handler: Callback1<SkinModel> = Rc::new(move |model, _window, cx| {
            entity_model.update(cx, |view, cx| view.handle_model_change(model, cx));
        });
        let pick_handler: Callback = Rc::new(move |_window, cx| {
            entity_pick.update(cx, |view, cx| {
                view.pick_file_dialog("filePicker.minecraftSkin", Self::handle_file_upload, cx);
            });
        });
        let catalog_handler: Callback = Rc::new(move |_window, cx| {
            entity_catalog.update(cx, |view, cx| {
                view.catalog
                    .update(cx, |modal, cx| modal.set_open(true, cx));
            });
        });
        let discard_handler: Callback = Rc::new(move |_window, cx| {
            entity_discard.update(cx, |view, cx| view.discard_changes(cx));
        });
        let save_handler: Callback = Rc::new(move |_window, cx| {
            entity_save.update(cx, |view, cx| view.save_changes(cx));
        });
        let mut preview = div()
            .id("cubic-skin-preview")
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .h(px(300.0))
            .bg(tokens.bg_card)
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius)
            .overflow_hidden();
        if has_preview {
            preview =
                preview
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
                    });
            preview = preview.child(div().absolute().top(px(12.0)).right(px(12.0)).child(
                model_selector(
                    &tokens,
                    "cubic-skin-model",
                    self.skin_model,
                    processing,
                    classic_locked,
                    model_handler,
                ),
            ));
        } else {
            preview = preview.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size_full()
                    .p(px(16.0))
                    .text_center()
                    .text_size(px(11.9))
                    .text_color(tokens.text_secondary)
                    .child(if loading {
                        "Cargando perfil de Minecraft..."
                    } else if error {
                        "Vista previa no disponible"
                    } else {
                        "Esta cuenta todavía no tiene una skin activa."
                    }),
            );
        }
        if has_pending {
            preview = preview.child(
                div()
                    .absolute()
                    .right(px(12.0))
                    .bottom(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(round_icon_button(
                        &tokens,
                        "cubic-skin-discard",
                        false,
                        processing,
                        "icons/ui/close.svg",
                        "Descartar",
                        discard_handler,
                    ))
                    .child(round_icon_button(
                        &tokens,
                        "cubic-skin-save",
                        true,
                        processing,
                        "icons/ui/check.svg",
                        "Guardar cambios",
                        save_handler,
                    )),
            );
        }
        preview = preview.child(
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
                    "cubic-skin-upload",
                    "icons/ui/upload.svg",
                    "Arrastra tu skin o haz clic para subirla",
                    false,
                    processing,
                    pick_handler,
                ))
                .child(preview_cta(
                    &tokens,
                    "cubic-skin-catalog",
                    "icons/ui/search.svg",
                    "Catálogo",
                    false,
                    processing,
                    catalog_handler,
                )),
        );
        root = root.child(preview);
        if classic_locked {
            root = root.child(model_locked_notice(&tokens));
        }
        root = root.child(self.render_capes(window, cx));
        root = root
            .child(
                div()
                    .text_size(px(10.92))
                    .line_height(px(16.38))
                    .text_color(tokens.text_secondary)
                    .child("Subí una skin desde el launcher o administrala en tu cuenta de CubicAuth. Los cambios se aplican a esta cuenta."),
            )
            .child(
                div()
                    .id("cubic-skin-change")
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .w_full()
                    .px(tokens.button_padding_x)
                    .py(tokens.button_padding_y)
                    .border_1()
                    .border_color(tokens.border)
                    .rounded(tokens.radius_sm)
                    .bg(tokens.bg_card)
                    .text_size(tokens.font_size_sm)
                    .font(tokens.font(tokens.font_weight_medium))
                    .text_color(tokens.text_primary)
                    .cursor_pointer()
                    .hover(|style| {
                        style
                            .bg(tokens.bg_item_active)
                            .border_color(tokens.accent)
                    })
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                        let _ = open::that_detached(CHANGE_URL);
                    })
                    .child(svg_icon(
                        "icons/instance/external-link.svg",
                        16.0,
                        tokens.text_primary,
                    ))
                    .child("Cambiar skin en CubicAuth"),
            )
            .child(
                div()
                    .text_size(px(10.92))
                    .line_height(px(16.38))
                    .text_color(tokens.text_secondary)
                    .child("La vista y la cabeza se actualizan al volver al launcher. Si el cambio tarda en aparecer, pulsa Actualizar."),
            );
        root.child(self.catalog.clone())
            .child(self.cape_catalog.clone())
    }
}
