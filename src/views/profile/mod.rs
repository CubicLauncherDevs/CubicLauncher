pub mod account_list;
pub mod auth;
pub mod skins;
pub mod yggdrasil;

use crate::callbacks::*;
use crate::services::i18n;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static NEXT_PROFILE_MOUNT: AtomicU64 = AtomicU64::new(1);

use gpui::Stateful;
use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, AppContext, Context, ElementId, Entity, FocusHandle,
    Focusable, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ObjectFit, ParentElement, Render, RenderImage, SharedString, StatefulInteractiveElement,
    Styled, StyledImage, Window, div, img, px, svg,
};

use crate::components::input::TextInput;
use crate::components::{Modal, PixelsOrPercent};
use crate::services::accounts::{self, AccountView, AccountsSnapshot};
use crate::services::profile;
use crate::services::tasks;
use crate::theme::Tokens;

use account_list::provider_label;
use auth::{AccountSetup, MicrosoftAuth, OfflineAuth};
use skins::{CubicAuthSkinManager, ElySkinManager, SkinCapeManager};
use yggdrasil::YggdrasilAuth;

pub(super) const USERNAME_PATTERN: &str = "El nombre debe tener entre 3 y 16 caracteres y solo contener letras, números y guiones bajos (_).";

pub(super) struct Notice {
    pub(super) title: String,
    pub(super) message: String,
}

#[derive(Clone)]
pub(super) struct AccountRow {
    pub(super) username: String,
    pub(super) uuid: String,
    pub(super) user_type: String,
    pub(super) provider: &'static str,
    pub(super) type_label: String,
    pub(super) server_label: String,
    pub(super) is_ely: bool,
    pub(super) avatar: Option<Arc<RenderImage>>,
    pub(super) is_active: bool,
}

pub struct ProfileView {
    tokens: Tokens,
    on_close: Callback,
    on_accounts_changed: Callback,
    focus_handle: FocusHandle,
    snapshot: AccountsSnapshot,
    loaded: bool,
    selected_idx: usize,
    editing_idx: Option<usize>,
    editing_name: String,
    editing_input: Entity<TextInput>,
    removing_uuid: Option<String>,
    account_working: bool,
    notice: Option<Notice>,
    setup: Option<AccountSetup>,
    modal_seq: u64,
    avatars: HashMap<String, Option<Arc<RenderImage>>>,
    avatar_pending: HashSet<String>,
    skin_cape: Entity<SkinCapeManager>,
    ely_skin: Entity<ElySkinManager>,
    cubic_skin: Entity<CubicAuthSkinManager>,
    last_skin_uuid: String,
    mount_id: u64,
    skin_anim_seq: u64,
    closing: bool,
}

impl ProfileView {
    pub fn new(
        cx: &mut Context<Self>,
        tokens: Tokens,
        on_close: Callback,
        on_accounts_changed: Callback,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let editing_input = {
            let weak = cx.weak_entity();
            cx.new(|cx| {
                TextInput::new(cx, tokens, "profile-edit-name", "", "").on_change(
                    move |value, _window, cx| {
                        let value = value.to_string();
                        weak.update(cx, |view, cx| {
                            view.editing_name = value;
                            cx.notify();
                        })
                        .ok();
                    },
                )
            })
        };
        let skin_cape = cx.new(|cx| SkinCapeManager::new(cx, tokens, String::new()));
        let ely_skin = cx.new(|cx| ElySkinManager::new(cx, tokens, String::new()));
        let cubic_skin = cx.new(|cx| CubicAuthSkinManager::new(cx, tokens, String::new()));

        let mut view = Self {
            tokens,
            on_close,
            on_accounts_changed,
            focus_handle,
            snapshot: AccountsSnapshot {
                users: Vec::new(),
                active_idx: 0,
            },
            loaded: false,
            selected_idx: 0,
            editing_idx: None,
            editing_name: String::new(),
            editing_input,
            removing_uuid: None,
            account_working: false,
            notice: None,
            setup: None,
            modal_seq: 0,
            avatars: HashMap::new(),
            avatar_pending: HashSet::new(),
            skin_cape,
            ely_skin,
            cubic_skin,
            last_skin_uuid: String::new(),
            mount_id: NEXT_PROFILE_MOUNT.fetch_add(1, Ordering::Relaxed),
            skin_anim_seq: 0,
            closing: false,
        };
        view.load_snapshot(cx);
        view
    }

    fn load_snapshot(&mut self, cx: &mut Context<Self>) {
        let handle = tasks::spawn_blocking(accounts::snapshot);
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |view, cx| {
                if let Ok(snapshot) = result {
                    view.selected_idx = snapshot.active_idx;
                    view.apply_snapshot(snapshot, cx);
                }
                view.loaded = true;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn apply_snapshot(&mut self, snapshot: AccountsSnapshot, cx: &mut Context<Self>) {
        let len = snapshot.users.len();
        self.snapshot = snapshot;
        if len == 0 {
            self.selected_idx = 0;
            self.editing_idx = None;
            self.removing_uuid = None;
        } else if self.selected_idx >= len {
            self.selected_idx = len - 1;
            self.editing_idx = None;
        }
        self.load_avatars(cx);
        self.sync_skin_uuid(cx);
    }

    pub(super) fn sync_skin_uuid(&mut self, cx: &mut Context<Self>) {
        let uuid = self
            .selected_user()
            .map(|user| user.uuid.clone())
            .unwrap_or_default();
        if uuid == self.last_skin_uuid {
            return;
        }
        self.last_skin_uuid = uuid.clone();
        self.skin_anim_seq = self.skin_anim_seq.wrapping_add(1);
        self.skin_cape
            .update(cx, |manager, cx| manager.set_uuid(uuid.clone(), cx));
        self.ely_skin
            .update(cx, |manager, cx| manager.set_uuid(uuid.clone(), cx));
        self.cubic_skin
            .update(cx, |manager, cx| manager.set_uuid(uuid, cx));
    }

    fn load_avatars(&mut self, cx: &mut Context<Self>) {
        let keys: Vec<(String, String)> = self
            .snapshot
            .users
            .iter()
            .filter(|user| user.user_type != "Cracked" && !user.uuid.is_empty())
            .map(|user| {
                (
                    user_key(&user.username, &user.uuid, &user.user_type),
                    user.uuid.clone(),
                )
            })
            .collect();
        for (key, uuid) in keys {
            if self.avatars.contains_key(&key) || self.avatar_pending.contains(&key) {
                continue;
            }
            self.avatar_pending.insert(key.clone());
            let task_key = key.clone();
            let handle = tasks::spawn(async move { profile::avatar_image(&uuid).await });
            cx.spawn(async move |this, cx| {
                let image = handle.await.unwrap_or(None);
                this.update(cx, |view, cx| {
                    view.avatar_pending.remove(&task_key);
                    view.avatars.insert(task_key, image);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    fn selected_user(&self) -> Option<&AccountView> {
        self.snapshot.users.get(self.selected_idx)
    }

    fn account_rows(&self) -> Vec<AccountRow> {
        self.snapshot
            .users
            .iter()
            .enumerate()
            .map(|(index, user)| {
                let key = user_key(&user.username, &user.uuid, &user.user_type);
                let avatar = self.avatars.get(&key).cloned().flatten();
                let provider = accounts::account_provider(user);
                let server_label = yggdrasil_server(user);
                let base = provider_label(provider);
                let type_label = if provider == "authinject" {
                    format!("{base} · {server_label}")
                } else {
                    base.to_string()
                };
                AccountRow {
                    username: user.username.clone(),
                    uuid: user.uuid.clone(),
                    user_type: user.user_type.clone(),
                    provider,
                    type_label,
                    server_label,
                    is_ely: accounts::is_ely_account(user),
                    avatar,
                    is_active: index == self.snapshot.active_idx,
                }
            })
            .collect()
    }

    fn close_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        cx.notify();
        let weak = cx.weak_entity();
        cx.spawn_in(window, async move |_this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(280))
                .await;
            weak.update_in(cx, |view, window, cx| {
                let on_close = view.on_close.clone();
                on_close(window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn handle_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.notice.is_some() {
            self.notice = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
            return;
        }
        if self.setup.is_some() {
            self.close_setup(cx);
            window.focus(&self.focus_handle, cx);
            return;
        }
        if self.editing_idx.is_some() {
            self.cancel_editing_name(cx);
            window.focus(&self.focus_handle, cx);
            return;
        }
        self.close_profile(window, cx);
    }

    pub(super) fn show_notice(
        &mut self,
        title: impl Into<String>,
        message: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        self.notice = Some(Notice {
            title: title.into(),
            message: message.into(),
        });
        cx.notify();
    }

    fn start_editing_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(user) = self.selected_user() else {
            return;
        };
        let name = user.username.clone();
        self.editing_name = name.clone();
        self.editing_idx = Some(self.selected_idx);
        self.editing_input
            .update(cx, |input, cx| input.set_value(name, cx));
        let handle = self.editing_input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    fn cancel_editing_name(&mut self, cx: &mut Context<Self>) {
        self.editing_idx = None;
        self.editing_name.clear();
        cx.notify();
    }

    fn save_editing_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.account_working {
            return;
        }
        let name = self.editing_name.clone();
        if !valid_username(&name) {
            self.show_notice("Nombre Inválido", USERNAME_PATTERN, cx);
            return;
        }
        let idx = self.selected_idx;
        self.account_working = true;
        let handle = tasks::spawn_blocking(move || accounts::rename_account(idx, &name));
        cx.spawn_in(window, async move |this, cx| {
            let result = handle.await;
            this.update_in(cx, |view, window, cx| {
                view.account_working = false;
                match result {
                    Ok(Ok(snapshot)) => {
                        view.editing_idx = None;
                        view.editing_name.clear();
                        view.apply_snapshot(snapshot, cx);
                        window.focus(&view.focus_handle, cx);
                        let changed = view.on_accounts_changed.clone();
                        changed(window, cx);
                    }
                    Ok(Err(error)) => view.show_notice("Error", error, cx),
                    Err(error) => view.show_notice("Error", error.to_string(), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn switch_account(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.account_working || idx == self.snapshot.active_idx {
            return;
        }
        self.account_working = true;
        let handle = tasks::spawn_blocking(move || accounts::switch_account(idx));
        cx.spawn_in(window, async move |this, cx| {
            let result = handle.await;
            this.update_in(cx, |view, window, cx| {
                view.account_working = false;
                match result {
                    Ok(Ok(snapshot)) => {
                        view.selected_idx = snapshot.active_idx;
                        view.editing_idx = None;
                        view.removing_uuid = None;
                        view.apply_snapshot(snapshot, cx);
                        let changed = view.on_accounts_changed.clone();
                        changed(window, cx);
                    }
                    Ok(Err(error)) => view.show_notice("Error", error, cx),
                    Err(error) => view.show_notice("Error", error.to_string(), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn logout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.account_working {
            return;
        }
        self.account_working = true;
        let handle = tasks::spawn_blocking(accounts::logout_active);
        cx.spawn_in(window, async move |this, cx| {
            let result = handle.await;
            this.update_in(cx, |view, window, cx| {
                view.account_working = false;
                match result {
                    Ok(Ok(snapshot)) => {
                        view.selected_idx = snapshot.active_idx;
                        view.editing_idx = None;
                        view.removing_uuid = None;
                        view.apply_snapshot(snapshot, cx);
                        let changed = view.on_accounts_changed.clone();
                        changed(window, cx);
                    }
                    Ok(Err(error)) => view.show_notice("Error", error, cx),
                    Err(error) => view.show_notice("Error", error.to_string(), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn remove_account(&mut self, uuid: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.account_working {
            return;
        }
        self.account_working = true;
        let handle = tasks::spawn_blocking(move || accounts::remove_account(&uuid));
        cx.spawn_in(window, async move |this, cx| {
            let result = handle.await;
            this.update_in(cx, |view, window, cx| {
                view.account_working = false;
                view.removing_uuid = None;
                match result {
                    Ok(Ok(snapshot)) => {
                        view.selected_idx = snapshot.active_idx;
                        view.editing_idx = None;
                        view.apply_snapshot(snapshot, cx);
                        let changed = view.on_accounts_changed.clone();
                        changed(window, cx);
                    }
                    Ok(Err(error)) => view.show_notice("Error", error, cx),
                    Err(error) => view.show_notice("Error", error.to_string(), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn render_hero(
        &self,
        rows: &[AccountRow],
        selected_idx: usize,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = &self.tokens;
        let Some(user) = rows.get(selected_idx) else {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .p(px(40.0))
                .text_center()
                .text_color(tokens.text_secondary)
                .child(div().opacity(0.7).child(svg_icon(
                    "icons/ui/search.svg",
                    48.0,
                    tokens.text_secondary,
                )))
                .child(
                    div()
                        .text_size(px(18.2))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .child("Sin cuentas"),
                )
                .child(
                    div()
                        .text_size(px(11.9))
                        .text_color(tokens.text_muted)
                        .child("Agregá una cuenta para comenzar"),
                )
                .into_any_element();
        };

        let editing = self.editing_idx == Some(selected_idx);
        let avatar = if user.user_type == "Cracked" {
            div()
                .size_full()
                .child(
                    img("images/offline-avatar.png")
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                )
                .into_any_element()
        } else if let Some(image) = user.avatar.clone() {
            div()
                .size_full()
                .child(img(image).size_full().object_fit(ObjectFit::Fill))
                .into_any_element()
        } else {
            div()
                .size_full()
                .child(
                    img("icons/brand/cubic.svg")
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element()
        };

        let mut meta = div().flex().flex_col().gap(px(4.0)).min_w(px(0.0)).flex_1();

        if editing {
            let input_wrap = div()
                .relative()
                .w(px(if narrow { 180.0 } else { 220.0 }))
                .child(self.editing_input.clone())
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter" {
                        cx.stop_propagation();
                        this.save_editing_name(window, cx);
                    } else if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.cancel_editing_name(cx);
                    }
                }));
            let check = div()
                .id("profile-edit-check")
                .flex()
                .items_center()
                .justify_center()
                .size(px(32.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(hsla_transparent(tokens.text_secondary))
                .text_size(px(14.0))
                .text_color(tokens.text_secondary)
                .cursor_pointer()
                .hover(|style| {
                    style
                        .bg(tokens.surface_hover)
                        .text_color(tokens.text_primary)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.save_editing_name(window, cx);
                        window.focus(&this.focus_handle, cx);
                    }),
                )
                .child("✓");
            let cancel = div()
                .id("profile-edit-cancel")
                .flex()
                .items_center()
                .justify_center()
                .size(px(32.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(hsla_transparent(tokens.text_secondary))
                .text_size(px(14.0))
                .text_color(tokens.text_secondary)
                .cursor_pointer()
                .hover(|style| {
                    style
                        .bg(tokens.surface_hover)
                        .text_color(tokens.text_primary)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.cancel_editing_name(cx);
                        window.focus(&this.focus_handle, cx);
                    }),
                )
                .child("✕");
            meta = meta.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .mb(px(4.0))
                    .child(input_wrap)
                    .child(check)
                    .child(cancel),
            );
        } else {
            let mut name_row = div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .flex_wrap()
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(if narrow { 19.6 } else { 22.4 }))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .line_height(px(if narrow { 23.52 } else { 26.88 }))
                        .child(user.username.clone()),
                );
            if selected_idx == self.snapshot.active_idx {
                name_row = name_row.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded_full()
                        .bg(tokens.accent)
                        .text_size(px(9.1))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.accent_text)
                        .child(i18n::t("userMenu.active").to_uppercase()),
                );
            }
            meta = meta.child(name_row);
        }
        meta = meta.child(
            div()
                .text_size(px(10.5))
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_secondary)
                .child(user.type_label.to_uppercase()),
        );

        let mut actions = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .flex_wrap()
            .flex_shrink_0()
            .ml_auto();

        if !user.is_active {
            let idx = selected_idx;
            actions = actions.child(
                button_action(
                    tokens,
                    "profile-activate",
                    ButtonKind::Primary,
                    false,
                    "Activar",
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.switch_account(idx, window, cx);
                    }),
                ),
            );
        }
        if user.user_type == "Microsoft" && user.is_active {
            actions = actions.child(
                button_action(
                    tokens,
                    "profile-logout",
                    ButtonKind::Secondary,
                    false,
                    "Cerrar sesión",
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.logout(window, cx);
                    }),
                ),
            );
        }
        if user.user_type == "Cracked" && !editing {
            actions = actions.child(
                button_action(
                    tokens,
                    "profile-edit-name",
                    ButtonKind::Secondary,
                    false,
                    "Editar nombre",
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.start_editing_name(window, cx);
                    }),
                ),
            );
        }
        let removing = self.removing_uuid.as_deref() == Some(user.uuid.as_str());
        if removing {
            let uuid = user.uuid.clone();
            actions = actions
                .child(
                    button_action(
                        tokens,
                        "profile-remove-yes",
                        ButtonKind::ConfirmYes,
                        false,
                        "Sí",
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.remove_account(uuid.clone(), window, cx);
                        }),
                    ),
                )
                .child(
                    button_action(
                        tokens,
                        "profile-remove-no",
                        ButtonKind::ConfirmNo,
                        false,
                        "No",
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.removing_uuid = None;
                            cx.notify();
                        }),
                    ),
                );
        } else {
            let uuid = user.uuid.clone();
            actions = actions.child(
                button_action(
                    tokens,
                    "profile-remove",
                    ButtonKind::Danger,
                    false,
                    "Eliminar",
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.removing_uuid = Some(uuid.clone());
                        cx.notify();
                    }),
                ),
            );
        }

        let identity = div()
            .flex()
            .items_center()
            .gap(px(if narrow { 14.0 } else { 16.0 }))
            .flex_wrap()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .size(px(if narrow { 56.0 } else { 64.0 }))
                    .rounded(tokens.radius)
                    .border_2()
                    .border_color(tokens.bg_main)
                    .bg(tokens.bg_card)
                    .overflow_hidden()
                    .child(avatar),
            )
            .child(meta)
            .child(actions);

        let mut stats = div().flex().gap(px(12.0)).flex_wrap().child(stat_card(
            tokens,
            div().child(rows.len().to_string()),
            div().child(if rows.len() == 1 {
                i18n::t("userMenu.accountSingular").to_uppercase()
            } else {
                i18n::t("userMenu.accountPlural").to_uppercase()
            }),
            false,
        ));
        stats = stats.child(stat_card(
            tokens,
            div().child(provider_label(user.provider)),
            div().child(i18n::t("userMenu.type").to_uppercase()),
            false,
        ));
        if user.user_type == "Yggdrasil" {
            stats = stats.child(stat_card(
                tokens,
                div().child(user.server_label.clone()),
                div().child(i18n::t("userMenu.server").to_uppercase()),
                true,
            ));
        }

        let mut content = div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(px(if narrow { 18.0 } else { 20.0 }))
            .px(px(if narrow { 20.0 } else { 28.0 }))
            .py(px(if narrow { 20.0 } else { 24.0 }))
            .child(identity)
            .child(stats);

        let skin_content: Option<AnyElement> = if user.user_type == "Microsoft" {
            Some(self.skin_cape.clone().into_any_element())
        } else if user.is_ely {
            Some(self.ely_skin.clone().into_any_element())
        } else if user.provider == "cubicAuth" {
            Some(self.cubic_skin.clone().into_any_element())
        } else {
            None
        };

        if let Some(skin) = skin_content {
            let key = if user.uuid.is_empty() {
                format!("{}:{}", user.username, user.user_type)
            } else {
                user.uuid.clone()
            };
            let fly = div()
                .w_full()
                .pt(px(4.0))
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .child(skin)
                .with_animation(
                    ElementId::Name(SharedString::from(format!(
                        "profile-skin-{key}-{}",
                        self.skin_anim_seq
                    ))),
                    Animation::new(Duration::from_millis(200)).with_easing(|t| {
                        let t = t.clamp(0.0, 1.0);
                        1.0 - (1.0 - t).powi(3)
                    }),
                    |this, delta| {
                        let t = delta.clamp(0.0, 1.0);
                        this.opacity(t).relative().top(px(40.0 * (1.0 - t)))
                    },
                );
            content = content.child(fly);
        }

        content.into_any_element()
    }
}

impl Render for ProfileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens;
        let narrow = f32::from(window.viewport_size().width) <= 900.0;
        let panel_height = f32::from(window.viewport_size().height);
        let rows = self.account_rows();
        let selected_idx = self.selected_idx;
        let active_idx = self.snapshot.active_idx;
        let loaded = self.loaded;

        let content: AnyElement = if !loaded {
            self.render_skeleton(&tokens, narrow)
        } else {
            let hero = self.render_hero(&rows, selected_idx, narrow, cx);
            let mut layout = div()
                .id("profile-layout-scroll")
                .flex()
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                .when(narrow, |this| this.flex_col().overflow_y_scroll());
            let hero_wrap = div()
                .id("profile-hero-scroll")
                .flex()
                .flex_col()
                .min_w(px(0.0))
                .bg(tokens.bg_main)
                .when(narrow, |this| this.flex_none())
                .when(!narrow, |this| {
                    this.flex_grow(3.0).flex_basis(px(0.0)).overflow_y_scroll()
                })
                .child(hero);
            layout = layout.child(hero_wrap);
            layout = layout.child(self.render_accounts_aside(
                &rows,
                selected_idx,
                active_idx,
                narrow,
                cx,
            ));
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(self.render_header(cx))
                .child(layout)
                .into_any_element()
        };

        let closing = self.closing;
        let animation_id = if closing {
            format!("profile-panel-out-{}", self.mount_id)
        } else {
            format!("profile-panel-{}", self.mount_id)
        };
        let panel = div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(tokens.bg_main)
            .child(content)
            .with_animation(
                ElementId::Name(SharedString::from(animation_id)),
                Animation::new(Duration::from_millis(280)).with_easing(|t| {
                    let t = t.clamp(0.0, 1.0);
                    1.0 - (1.0 - t).powi(3)
                }),
                move |this, delta| {
                    let t = delta.clamp(0.0, 1.0);
                    let offset = if closing { t } else { 1.0 - t };
                    this.top(px(offset * panel_height))
                },
            );

        let modal = if self.notice.is_some() {
            let weak = cx.weak_entity();
            let title = self
                .notice
                .as_ref()
                .map(|notice| notice.title.clone())
                .unwrap_or_default();
            let message = self
                .notice
                .as_ref()
                .map(|notice| notice.message.clone())
                .unwrap_or_default();
            let modal_el = Modal::new("profile-notice")
                .title(title)
                .width(PixelsOrPercent::Pixels(px(400.0)))
                .on_close(move |_window, cx| {
                    weak.update(cx, |view, cx| {
                        view.notice = None;
                        cx.notify();
                    })
                    .ok();
                });
            let body = div()
                .w_full()
                .text_size(px(14.0))
                .line_height(px(21.0))
                .text_color(tokens.text_primary)
                .child(message);
            let weak_ok = cx.weak_entity();
            let close = button_action(
                &tokens,
                "profile-notice-close",
                ButtonKind::Secondary,
                false,
                "Cerrar",
            )
            .on_mouse_down(MouseButton::Left, move |_event, _window, cx| {
                cx.stop_propagation();
                weak_ok
                    .update(cx, |view, cx| {
                        view.notice = None;
                        cx.notify();
                    })
                    .ok();
            });
            let footer = div()
                .flex()
                .items_center()
                .justify_end()
                .w_full()
                .child(close);
            Some(modal_el.render(&tokens, window, body, Some(footer.into_any_element()), None))
        } else {
            None
        };

        let setup_modal = match &self.setup {
            Some(AccountSetup::Offline(_)) => Some(auth::render_offline_modal(self, window, cx)),
            Some(AccountSetup::Microsoft(_)) => {
                Some(auth::render_microsoft_modal(self, window, cx))
            }
            Some(AccountSetup::Yggdrasil(_)) => {
                Some(yggdrasil::render_yggdrasil_modal(self, window, cx))
            }
            None => None,
        };

        div()
            .id("profile-view")
            .relative()
            .size_full()
            .overflow_hidden()
            .text_size(px(14.0))
            .text_color(tokens.text_primary)
            .font(tokens.font(tokens.font_weight_normal))
            .track_focus(&self.focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                }),
            )
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.handle_escape(window, cx);
                }
            }))
            .child(panel)
            .when_some(modal, |this, modal| this.child(modal))
            .when_some(setup_modal, |this, modal| this.child(modal))
    }
}

impl ProfileView {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let tokens = &self.tokens;
        let close = div()
            .id("profile-close")
            .flex()
            .items_center()
            .justify_center()
            .p(px(6.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(tokens.border)
            .bg(hsla_transparent(tokens.border))
            .text_color(tokens.text_secondary)
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(tokens.surface_selected)
                    .text_color(tokens.text_primary)
                    .border_color(tokens.text_muted)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.close_profile(window, cx);
                }),
            )
            .child(svg_icon("icons/ui/close.svg", 18.0, tokens.text_secondary));
        div()
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .px(px(28.0))
            .py(px(16.0))
            .border_b_1()
            .border_color(tokens.border)
            .bg(tokens.bg_card)
            .child(
                div()
                    .text_size(px(14.0))
                    .font(tokens.font(tokens.font_weight_bold))
                    .text_color(tokens.text_primary)
                    .child(i18n::t("userMenu.title").to_uppercase()),
            )
            .child(close)
            .into_any_element()
    }

    fn render_accounts_aside(
        &self,
        rows: &[AccountRow],
        selected_idx: usize,
        active_idx: usize,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = &self.tokens;
        let add_card = account_list::render_add_card(self, cx);
        let mut aside = div()
            .id("profile-list-panel")
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(20.0))
            .bg(tokens.bg_sidebar)
            .when(narrow, |this| {
                this.flex_none()
                    .w_full()
                    .min_w(px(0.0))
                    .border_t_1()
                    .border_color(tokens.border)
            })
            .when(!narrow, |this| {
                this.flex_grow(2.0)
                    .flex_basis(px(0.0))
                    .min_w(px(300.0))
                    .max_w(px(440.0))
                    .border_l_1()
                    .border_color(tokens.border)
                    .overflow_y_scroll()
            })
            .child(add_card);

        if rows.is_empty() {
            aside = aside.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_1()
                    .p(px(20.0))
                    .text_center()
                    .text_size(px(11.9))
                    .text_color(tokens.text_muted)
                    .child("Agregá tu primera cuenta"),
            );
        } else {
            aside = aside.child(
                div()
                    .text_size(px(10.5))
                    .font(tokens.font(tokens.font_weight_bold))
                    .text_color(tokens.text_secondary)
                    .child(i18n::t("userMenu.accountPlural").to_uppercase()),
            );
            let items: Vec<AnyElement> = rows
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    account_list::render_account_item(
                        self,
                        index,
                        row,
                        index == selected_idx,
                        index == active_idx,
                        cx,
                    )
                })
                .collect();
            aside = aside.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .flex_shrink_0()
                    .children(items),
            );
        }
        aside.into_any_element()
    }

    fn render_skeleton(&self, tokens: &Tokens, narrow: bool) -> AnyElement {
        let block = tokens.text_secondary.opacity(0.16);
        let bar = |width: f32, height: f32| {
            div()
                .w(px(width))
                .h(px(height))
                .rounded(tokens.radius_sm)
                .bg(block)
        };
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .px(px(28.0))
            .py(px(16.0))
            .border_b_1()
            .border_color(tokens.border)
            .bg(tokens.bg_card)
            .child(bar(140.0, 16.0))
            .child(div().size(px(30.0)).rounded(tokens.radius_sm).bg(block));
        let hero = div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(px(if narrow { 18.0 } else { 20.0 }))
            .px(px(if narrow { 20.0 } else { 28.0 }))
            .py(px(if narrow { 20.0 } else { 24.0 }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .flex_wrap()
                    .child(
                        div()
                            .size(px(64.0))
                            .flex_shrink_0()
                            .rounded(tokens.radius)
                            .bg(block),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .gap(px(6.0))
                            .min_w(px(160.0))
                            .child(bar(220.0, 26.0))
                            .child(bar(90.0, 10.0)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .ml_auto()
                            .child(bar(92.0, 32.0))
                            .child(bar(92.0, 32.0)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .flex_wrap()
                    .children((0..3).map(|index| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .min_w(px(if index == 2 { 160.0 } else { 110.0 }))
                            .when(index == 2, |this| this.flex_1())
                            .px(px(18.0))
                            .py(px(14.0))
                            .border_1()
                            .border_color(tokens.border)
                            .rounded(tokens.radius)
                            .bg(tokens.bg_card)
                            .child(bar(if index == 0 { 34.0 } else { 70.0 }, 12.0))
                            .child(bar(if index == 0 { 70.0 } else { 56.0 }, 8.0))
                    })),
            )
            .child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h(px(180.0))
                    .rounded(tokens.radius)
                    .bg(block),
            );
        let list = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(20.0))
            .bg(tokens.bg_sidebar)
            .when(narrow, |this| {
                this.flex_none()
                    .w_full()
                    .min_w(px(0.0))
                    .border_t_1()
                    .border_color(tokens.border)
            })
            .when(!narrow, |this| {
                this.flex_grow(2.0)
                    .flex_basis(px(0.0))
                    .min_w(px(300.0))
                    .max_w(px(440.0))
                    .border_l_1()
                    .border_color(tokens.border)
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .p(px(16.0))
                    .border_1()
                    .border_color(tokens.border)
                    .rounded(tokens.radius)
                    .bg(tokens.bg_card)
                    .child(bar(140.0, 12.0))
                    .child(bar(200.0, 8.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(36.0))
                            .mt(px(4.0))
                            .rounded(tokens.radius_sm)
                            .bg(block),
                    ),
            )
            .child(bar(120.0, 12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .children((0..3).map(|_| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .px(px(12.0))
                            .py(px(10.0))
                            .border_1()
                            .border_color(tokens.border)
                            .rounded(tokens.radius_sm)
                            .bg(tokens.bg_card)
                            .child(
                                div()
                                    .size(px(40.0))
                                    .flex_shrink_0()
                                    .rounded(tokens.radius_sm)
                                    .bg(block),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .gap(px(6.0))
                                    .child(bar(110.0, 10.0))
                                    .child(bar(64.0, 8.0)),
                            )
                            .child(div().w(px(54.0)).h(px(18.0)).rounded_full().bg(block))
                    })),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .overflow_hidden()
            .child(header)
            .child(
                div()
                    .id("profile-content-scroll")
                    .flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .when(narrow, |this| this.flex_col().overflow_y_scroll())
                    .child(hero)
                    .child(list),
            )
            .into_any_element()
    }
}

fn user_key(username: &str, uuid: &str, user_type: &str) -> String {
    if uuid.is_empty() {
        format!("{username}:{user_type}")
    } else {
        uuid.to_string()
    }
}

pub(super) fn valid_username(name: &str) -> bool {
    let len = name.chars().count();
    (3..=16).contains(&len)
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub(super) fn yggdrasil_server(user: &AccountView) -> String {
    let server = user
        .yggdrasil_server_url
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if server.is_empty() {
        return "Servidor".to_string();
    }
    let normalized = if server.contains("://") {
        server.clone()
    } else {
        format!("https://{server}")
    };
    match url::Url::parse(&normalized) {
        Ok(url) => match url.host_str() {
            Some(host) => match url.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_string(),
            },
            None => server,
        },
        Err(_) => server,
    }
}

fn hsla_transparent(reference: Hsla) -> Hsla {
    reference.opacity(0.0)
}

pub(super) fn svg_icon(path: &'static str, size: f32, color: Hsla) -> AnyElement {
    svg()
        .path(path)
        .size(px(size))
        .text_color(color)
        .into_any_element()
}

#[derive(Clone, Copy)]
pub(super) enum ButtonKind {
    Primary,
    Secondary,
    Danger,
    ConfirmYes,
    ConfirmNo,
}

pub(super) fn button_action(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    kind: ButtonKind,
    disabled: bool,
    label: impl Into<SharedString>,
) -> Stateful<gpui::Div> {
    let id: SharedString = id.into();
    let is_primary = matches!(kind, ButtonKind::Primary | ButtonKind::ConfirmYes);
    let base = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .text_size(tokens.font_size_sm)
        .cursor_pointer()
        .when(is_primary, |this| {
            this.bg(tokens.accent)
                .text_color(tokens.accent_text)
                .font(tokens.font(tokens.font_weight_bold))
                .border_0()
        })
        .when(
            matches!(kind, ButtonKind::Secondary | ButtonKind::ConfirmNo),
            |this| {
                this.bg(hsla_transparent(tokens.border))
                    .border_1()
                    .border_color(tokens.border)
                    .text_color(tokens.text_secondary)
                    .font(tokens.font(tokens.font_weight_medium))
            },
        )
        .when(matches!(kind, ButtonKind::Danger), |this| {
            this.bg(tokens.error_rgb.with_alpha(0.1))
                .border_1()
                .border_color(tokens.error_rgb.with_alpha(0.25))
                .text_color(tokens.error)
                .font(tokens.font(tokens.font_weight_medium))
        });
    let base = if disabled {
        base.opacity(tokens.disabled_opacity).cursor_not_allowed()
    } else {
        match kind {
            ButtonKind::Primary => base.hover(|style| style.bg(tokens.accent_hover)),
            ButtonKind::ConfirmYes => base.hover(|style| {
                style
                    .bg(tokens.success)
                    .text_color(tokens.bg_main)
                    .opacity(1.0)
            }),
            ButtonKind::Secondary => base.hover(|style| {
                style
                    .bg(tokens.bg_item_active)
                    .text_color(tokens.text_primary)
            }),
            ButtonKind::ConfirmNo => base.hover(|style| {
                style
                    .bg(tokens.error)
                    .text_color(tokens.bg_main)
                    .opacity(1.0)
            }),
            ButtonKind::Danger => base.hover(|style| style.bg(tokens.error_rgb.with_alpha(0.18))),
        }
    };
    base.child(label.into())
}

pub(super) fn stat_card(
    tokens: &Tokens,
    value: gpui::Div,
    label: gpui::Div,
    wide: bool,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .min_w(px(if wide { 160.0 } else { 110.0 }))
        .max_w(gpui::relative(1.0))
        .when(wide, |this| this.flex_1())
        .px(px(18.0))
        .py(px(14.0))
        .bg(tokens.bg_card)
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius)
        .child(
            value
                .text_size(px(15.4))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary),
        )
        .child(
            label
                .text_size(px(9.1))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_secondary),
        )
        .into_any_element()
}

pub(super) fn modal_header_logo(
    tokens: &Tokens,
    seq: u64,
    id: &'static str,
    content: AnyElement,
) -> AnyElement {
    let logo = div()
        .flex()
        .items_center()
        .justify_center()
        .p(px(14.0))
        .mb(px(21.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .shadow(vec![tokens.shadow_sm.to_box_shadow()])
        .child(content)
        .with_animation(
            ElementId::Name(SharedString::from(format!("{id}-{seq}"))),
            Animation::new(Duration::from_millis(500))
                .with_easing(|t| crate::components::cubic_bezier(t, 0.16, 1.0, 0.3, 1.0)),
            |this, delta| {
                let t = delta.clamp(0.0, 1.0);
                this.opacity(t).relative().top(px(-20.0 * (1.0 - t)))
            },
        );
    logo.into_any_element()
}

pub(super) fn brand_image(path: &'static str, size: f32) -> AnyElement {
    img(path)
        .size(px(size))
        .object_fit(ObjectFit::Contain)
        .into_any_element()
}

impl ProfileView {
    pub(super) fn open_setup(
        &mut self,
        provider: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.setup.is_some() {
            return;
        }
        self.modal_seq = self.modal_seq.wrapping_add(1);
        let seq = self.modal_seq;
        self.setup = Some(match provider {
            "offline" => AccountSetup::Offline(OfflineAuth::new(cx, &self.tokens)),
            "premium" => AccountSetup::Microsoft(MicrosoftAuth::new(seq)),
            "ely" | "cubicAuth" | "authinject" => {
                AccountSetup::Yggdrasil(YggdrasilAuth::new(cx, &self.tokens, provider, seq))
            }
            _ => return,
        });
        if matches!(&self.setup, Some(AccountSetup::Microsoft(_))) {
            self.start_microsoft_auth(window, cx);
        }
        let handle = match &self.setup {
            Some(AccountSetup::Offline(auth)) => Some(auth.input.read(cx).focus_handle(cx)),
            Some(AccountSetup::Yggdrasil(auth)) => {
                Some(auth.server_input.read(cx).focus_handle(cx))
            }
            _ => None,
        };
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    pub(super) fn close_setup(&mut self, cx: &mut Context<Self>) {
        if let Some(AccountSetup::Offline(auth)) = &self.setup
            && auth.saving
        {
            return;
        }
        if let Some(AccountSetup::Microsoft(auth)) = &mut self.setup {
            auth.attempt = auth.attempt.wrapping_add(1);
        }
        if let Some(AccountSetup::Yggdrasil(auth)) = &mut self.setup {
            auth.attempt = auth.attempt.wrapping_add(1);
        }
        self.setup = None;
        cx.notify();
    }

    pub(super) fn finish_setup_success(
        &mut self,
        snapshot: AccountsSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_idx = snapshot.active_idx;
        self.editing_idx = None;
        self.removing_uuid = None;
        self.apply_snapshot(snapshot, cx);
        window.focus(&self.focus_handle, cx);
        let changed = self.on_accounts_changed.clone();
        changed(window, cx);
        cx.notify();
    }
}
