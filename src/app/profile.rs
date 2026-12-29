use std::rc::Rc;

use gpui::{AppContext, Context};

use super::CubicApp;
use crate::callbacks::*;
use crate::services::accounts;
use crate::services::instances::ActiveUser;
use crate::views::profile::ProfileView;

impl CubicApp {
    pub(super) fn open_profile(&mut self, cx: &mut Context<Self>) {
        if self.profile_view.is_some() {
            return;
        }
        let weak_close = cx.weak_entity();
        let on_close: Callback = Rc::new(move |_window, cx| {
            if let Some(app) = weak_close.upgrade() {
                app.update(cx, |app, cx| {
                    app.profile_view = None;
                    cx.notify();
                });
            }
        });
        let weak_changed = cx.weak_entity();
        let on_accounts_changed: Callback = Rc::new(move |_window, cx| {
            if let Some(app) = weak_changed.upgrade() {
                app.update(cx, |app, cx| {
                    app.refresh_active_user(cx);
                    cx.notify();
                });
            }
        });
        let tokens = self.tokens;
        self.profile_view =
            Some(cx.new(|cx| ProfileView::new(cx, tokens, on_close, on_accounts_changed)));
        cx.notify();
    }

    pub(super) fn prompt_yggdrasil_relogin(&mut self, cx: &mut Context<Self>) {
        let Some(account) = accounts::snapshot().active().cloned() else {
            return;
        };
        if account.user_type != "Yggdrasil" {
            return;
        }
        let provider = accounts::account_provider(&account);
        let server = account.yggdrasil_server_url.clone().unwrap_or_default();
        let username = account.username.clone();
        self.open_profile(cx);
        let Some(view) = self.profile_view.clone() else {
            return;
        };
        let handle = self.window_handle;
        let _ = cx.update_window(handle, |_, window, cx| {
            view.update(cx, |view, cx| {
                view.open_yggdrasil_relogin(provider, &server, &username, window, cx);
            });
        });
    }

    pub(super) fn refresh_active_user(&mut self, cx: &mut Context<Self>) {
        let snapshot = accounts::snapshot();
        let Some(account) = snapshot.active() else {
            return;
        };
        let (status, premium) = match account.user_type.as_str() {
            "Microsoft" => ("Cuenta Premium".to_string(), true),
            "Yggdrasil" => ("Ely.by y más".to_string(), false),
            _ => ("No Premium".to_string(), false),
        };
        self.user = ActiveUser {
            username: account.username.clone(),
            status,
            premium,
            user_type: account.user_type.clone(),
        };
        if account.user_type == "Cracked" || account.uuid.is_empty() {
            self.user_avatar = None;
            self.user_avatar_uuid.clear();
            return;
        }
        if self.user_avatar_uuid == account.uuid && self.user_avatar.is_some() {
            return;
        }
        let uuid = account.uuid.clone();
        self.user_avatar_uuid = uuid.clone();
        let avatar_uuid = uuid.clone();
        let handle = crate::services::tasks::spawn(async move {
            crate::services::profile::avatar_image(&avatar_uuid).await
        });
        cx.spawn(async move |this, cx| {
            let image = handle.await.ok().flatten();
            this.update(cx, |app, cx| {
                if app.user_avatar_uuid == uuid {
                    app.user_avatar = image;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}
