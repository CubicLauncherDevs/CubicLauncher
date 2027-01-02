use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Styled, Window, div, px, svg,
};

use crate::components::Modal;
use crate::components::input::TextInput;
use crate::services::accounts::{self, AccountsSnapshot, YggdrasilServerInfo};
use crate::services::tasks;
use crate::theme::Tokens;

use super::account_list::{provider_label, server_preset};
use super::auth::{AccountSetup, auth_error_view, auth_loading, auth_success_view};
use super::{ButtonKind, ProfileView, button_action, modal_header_logo};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum YggStep {
    Server,
    Login,
    Loading,
    Error,
    Success,
}

pub(super) struct YggdrasilAuth {
    pub(super) provider: &'static str,
    pub(super) seq: u64,
    pub(super) server_url: String,
    pub(super) server_input: Entity<TextInput>,
    pub(super) username: String,
    pub(super) username_input: Entity<TextInput>,
    pub(super) password: String,
    pub(super) password_input: Entity<TextInput>,
    pub(super) server_info: Option<YggdrasilServerInfo>,
    pub(super) step: YggStep,
    pub(super) error: Option<String>,
    pub(super) attempt: u64,
}

impl YggdrasilAuth {
    pub(super) fn new(
        cx: &mut Context<ProfileView>,
        tokens: &Tokens,
        provider: &'static str,
        seq: u64,
    ) -> Self {
        let preset = server_preset(provider).to_string();
        let server_initial = preset.clone();
        let weak = cx.weak_entity();
        let server_tokens = *tokens;
        let weak_server = weak.clone();
        let server_input = cx.new(move |cx| {
            TextInput::new(
                cx,
                server_tokens,
                "ygg-server-url",
                "ej: littlesk.in",
                server_initial,
            )
            .on_change(move |value, _window, cx| {
                let value = value.to_string();
                weak_server
                    .update(cx, |view, cx| {
                        if let Some(AccountSetup::Yggdrasil(auth)) = &mut view.setup {
                            auth.server_url = value;
                            cx.notify();
                        }
                    })
                    .ok();
            })
        });
        let username_placeholder = if provider == "cubicAuth" {
            "Tu usuario"
        } else {
            "correo@ejemplo.com"
        };
        let username_tokens = *tokens;
        let weak_username = weak.clone();
        let username_input = cx.new(move |cx| {
            TextInput::new(
                cx,
                username_tokens,
                "ygg-username",
                username_placeholder,
                "",
            )
            .on_change(move |value, _window, cx| {
                let value = value.to_string();
                weak_username
                    .update(cx, |view, cx| {
                        if let Some(AccountSetup::Yggdrasil(auth)) = &mut view.setup {
                            auth.username = value;
                            cx.notify();
                        }
                    })
                    .ok();
            })
        });
        let password_tokens = *tokens;
        let password_input = cx.new(move |cx| {
            TextInput::new(cx, password_tokens, "ygg-password", "••••••••", "")
                .masked()
                .on_change(move |value, _window, cx| {
                    let value = value.to_string();
                    weak.update(cx, |view, cx| {
                        if let Some(AccountSetup::Yggdrasil(auth)) = &mut view.setup {
                            auth.password = value;
                            cx.notify();
                        }
                    })
                    .ok();
                })
        });
        Self {
            provider,
            seq,
            server_url: preset,
            server_input,
            username: String::new(),
            username_input,
            password: String::new(),
            password_input,
            server_info: None,
            step: YggStep::Server,
            error: None,
            attempt: 0,
        }
    }
}

impl ProfileView {
    /// Abre el modal de login con el servidor y el usuario de la cuenta ya
    /// cargados, para cuando el token guardado dejó de ser válido.
    pub(crate) fn open_yggdrasil_relogin(
        &mut self,
        provider: &'static str,
        server_url: &str,
        username: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.setup.is_some() {
            return;
        }
        self.modal_seq = self.modal_seq.wrapping_add(1);
        let seq = self.modal_seq;
        let mut auth = YggdrasilAuth::new(cx, &self.tokens, provider, seq);
        auth.server_url = server_url.to_string();
        auth.server_input
            .update(cx, |input, cx| input.set_value(server_url.to_string(), cx));
        auth.username = username.to_string();
        auth.username_input
            .update(cx, |input, cx| input.set_value(username.to_string(), cx));
        let focus = auth.server_input.read(cx).focus_handle(cx);
        self.setup = Some(AccountSetup::Yggdrasil(auth));
        window.focus(&focus, cx);
        cx.notify();
    }

    pub(super) fn ygg_connect_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(AccountSetup::Yggdrasil(auth)) = &mut self.setup else {
            return;
        };
        let url = auth.server_url.trim().to_string();
        if url.is_empty() {
            return;
        }
        auth.step = YggStep::Loading;
        auth.error = None;
        auth.attempt = auth.attempt.wrapping_add(1);
        let attempt = auth.attempt;
        cx.notify();
        let handle = tasks::spawn(accounts::yggdrasil_server_info(url));
        cx.spawn_in(window, async move |this, cx| {
            let result = handle.await;
            let downloaded = match result {
                Ok(Ok(info)) => Ok(info),
                Ok(Err(error)) => Err(error),
                Err(error) => Err(error.to_string()),
            };
            this.update_in(cx, |view, window, cx| {
                let current = matches!(
                    &view.setup,
                    Some(AccountSetup::Yggdrasil(auth))
                        if auth.attempt == attempt && auth.step == YggStep::Loading
                );
                if !current {
                    return;
                }
                match downloaded {
                    Ok(info) => {
                        let focus = if let Some(AccountSetup::Yggdrasil(auth)) = &mut view.setup {
                            auth.server_info = Some(info);
                            auth.step = YggStep::Login;
                            Some(auth.username_input.read(cx).focus_handle(cx))
                        } else {
                            None
                        };
                        if let Some(handle) = focus {
                            window.focus(&handle, cx);
                        }
                    }
                    Err(error) => {
                        if let Some(AccountSetup::Yggdrasil(auth)) = &mut view.setup {
                            auth.error = Some(error);
                            auth.step = YggStep::Error;
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn ygg_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (server_url, username, password, attempt) = match &mut self.setup {
            Some(AccountSetup::Yggdrasil(auth)) => {
                let username = auth.username.trim().to_string();
                if username.is_empty() || auth.password.is_empty() {
                    return;
                }
                let server_url = auth.server_url.trim().to_string();
                let password = auth.password.clone();
                auth.step = YggStep::Loading;
                auth.error = None;
                auth.attempt = auth.attempt.wrapping_add(1);
                (server_url, username, password, auth.attempt)
            }
            _ => return,
        };
        cx.notify();
        let handle = tasks::spawn(accounts::yggdrasil_authenticate(
            server_url, username, password,
        ));
        cx.spawn_in(window, async move |this, cx| {
            let result = handle.await;
            let outcome: Result<AccountsSnapshot, String> = match result {
                Ok(Ok(snapshot)) => Ok(snapshot),
                Ok(Err(error)) => Err(error),
                Err(error) => Err(error.to_string()),
            };
            let success = this
                .update_in(cx, |view, window, cx| {
                    let current = matches!(
                        &view.setup,
                        Some(AccountSetup::Yggdrasil(auth)) if auth.attempt == attempt
                    );
                    if !current {
                        return false;
                    }
                    match outcome {
                        Ok(snapshot) => {
                            if let Some(AccountSetup::Yggdrasil(auth)) = &mut view.setup {
                                auth.step = YggStep::Success;
                                auth.error = None;
                            }
                            view.finish_setup_success(snapshot, window, cx);
                            true
                        }
                        Err(error) => {
                            if let Some(AccountSetup::Yggdrasil(auth)) = &mut view.setup {
                                auth.step = YggStep::Error;
                                auth.error = Some(error);
                            }
                            cx.notify();
                            false
                        }
                    }
                })
                .unwrap_or(false);
            if success {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                this.update_in(cx, |view, _window, cx| {
                    let should_close = matches!(
                        &view.setup,
                        Some(AccountSetup::Yggdrasil(auth))
                            if auth.attempt == attempt && auth.step == YggStep::Success
                    );
                    if should_close {
                        view.setup = None;
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }
}

pub(super) fn render_yggdrasil_modal(
    view: &ProfileView,
    window: &Window,
    cx: &mut Context<ProfileView>,
) -> AnyElement {
    let Some(AccountSetup::Yggdrasil(auth)) = view.setup.as_ref() else {
        return div().into_any_element();
    };
    let tokens = &view.tokens;
    let weak_close = cx.weak_entity();
    let modal = Modal::new("account-yggdrasil")
        .title(provider_label(auth.provider))
        .on_close(move |_window, cx| {
            weak_close.update(cx, |view, cx| view.close_setup(cx)).ok();
        });
    let logo = modal_header_logo(
        tokens,
        auth.seq,
        "ygg-logo",
        svg()
            .path("icons/ui/layers.svg")
            .size(px(48.0))
            .text_color(tokens.accent)
            .into_any_element(),
    );
    let container = div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .text_center()
        .text_color(tokens.text_primary)
        .child(logo);

    let body: AnyElement = match auth.step {
        YggStep::Loading => {
            let subtitle = auth
                .server_info
                .as_ref()
                .map(|info| info.server_name.clone());
            auth_loading(tokens, "Conectando...", subtitle.as_deref(), "ygg-loading")
        }
        YggStep::Error => {
            let message = auth
                .error
                .clone()
                .unwrap_or_else(|| "Error desconocido".to_string());
            let retry = cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let focus = if let Some(AccountSetup::Yggdrasil(auth)) = &mut this.setup {
                    auth.step = YggStep::Server;
                    auth.error = None;
                    Some(auth.server_input.read(cx).focus_handle(cx))
                } else {
                    None
                };
                if let Some(handle) = focus {
                    window.focus(&handle, cx);
                }
                cx.notify();
            });
            auth_error_view(tokens, "Error", &message, "ygg-error", retry)
        }
        YggStep::Success => auth_success_view(
            tokens,
            "¡Conectado!",
            "Tu cuenta ha sido vinculada.",
            "ygg-success",
        ),
        YggStep::Server => {
            let insecure = auth.server_url.trim().to_lowercase().starts_with("http://");
            let instruction = if auth.provider == "cubicAuth" {
                "Conectá tu cuenta al servidor CubicAuth preconfigurado: auth.cubiclauncher.org."
            } else {
                "Ingresa la URL del servidor de autenticación Yggdrasil."
            };
            let disabled = auth.server_url.trim().is_empty();
            let connect = button_action(
                tokens,
                "ygg-connect",
                ButtonKind::Primary,
                disabled,
                "Conectar",
            );
            let connect = if disabled {
                connect
            } else {
                connect.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.ygg_connect_server(window, cx);
                    }),
                )
            };
            let form = div()
                .flex()
                .flex_col()
                .items_center()
                .w_full()
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter" {
                        cx.stop_propagation();
                        this.ygg_connect_server(window, cx);
                    }
                }))
                .child(
                    div()
                        .px(px(7.0))
                        .mb(px(17.5))
                        .text_size(px(11.9))
                        .line_height(px(19.04))
                        .text_color(tokens.text_secondary)
                        .child(instruction),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .w_full()
                        .max_w(px(340.0))
                        .gap(px(5.6))
                        .mb(px(14.0))
                        .child(
                            div()
                                .text_size(px(9.8))
                                .font(tokens.font(tokens.font_weight_bold))
                                .text_color(tokens.text_secondary)
                                .child(
                                    crate::services::i18n::t("userMenu.server")
                                        .to_uppercase(),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.0))
                                .child(auth.server_input.clone()),
                        )
                        .when(insecure, |this| {
                            this.child(
                                div()
                                    .w_full()
                                    .text_left()
                                    .text_size(px(10.08))
                                    .line_height(px(14.11))
                                    .text_color(tokens.warning)
                                    .child("HTTP solo se permite en localhost o redes privadas. Las credenciales se enviarán sin cifrar."),
                            )
                        }),
                )
                .child(connect);
            form.into_any_element()
        }
        YggStep::Login => {
            let non_email = auth
                .server_info
                .as_ref()
                .is_some_and(|info| info.non_email_login);
            let use_username = auth.provider == "cubicAuth" || non_email;
            let username_label = if use_username {
                "Usuario"
            } else {
                "Correo electrónico"
            };
            let password_label = if auth.provider == "cubicAuth" {
                "Token"
            } else {
                "Contraseña"
            };
            let disabled = auth.username.trim().is_empty() || auth.password.is_empty();
            let login = button_action(
                tokens,
                "ygg-login",
                ButtonKind::Primary,
                disabled,
                "Iniciar sesión",
            )
            .flex_1();
            let login = if disabled {
                login
            } else {
                login.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.ygg_login(window, cx);
                    }),
                )
            };
            let back = button_action(tokens, "ygg-back", ButtonKind::Secondary, false, "Atrás")
                .flex_1()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let focus = if let Some(AccountSetup::Yggdrasil(auth)) = &mut this.setup {
                            auth.step = YggStep::Server;
                            auth.server_info = None;
                            Some(auth.server_input.read(cx).focus_handle(cx))
                        } else {
                            None
                        };
                        if let Some(handle) = focus {
                            window.focus(&handle, cx);
                        }
                        cx.notify();
                    }),
                );
            let mut form =
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .w_full()
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "enter" {
                            cx.stop_propagation();
                            this.ygg_login(window, cx);
                        }
                    }));
            if let Some(info) = auth.server_info.as_ref() {
                form = form.child(
                    div()
                        .mb(px(14.0))
                        .px(px(14.0))
                        .py(px(8.0))
                        .rounded(tokens.radius_sm)
                        .bg(tokens.accent)
                        .text_size(px(11.2))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.accent_text)
                        .child(info.server_name.clone()),
                );
            }
            form = form
                .child(
                    div()
                        .px(px(7.0))
                        .mb(px(17.5))
                        .text_size(px(11.9))
                        .line_height(px(19.04))
                        .text_color(tokens.text_secondary)
                        .child("Ingresa tus credenciales para iniciar sesión."),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .w_full()
                        .max_w(px(340.0))
                        .gap(px(5.6))
                        .mb(px(14.0))
                        .child(
                            div()
                                .text_size(px(9.8))
                                .font(tokens.font(tokens.font_weight_bold))
                                .text_color(tokens.text_secondary)
                                .child(username_label.to_uppercase()),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.0))
                                .child(auth.username_input.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .w_full()
                        .max_w(px(340.0))
                        .gap(px(5.6))
                        .mb(px(14.0))
                        .child(
                            div()
                                .text_size(px(9.8))
                                .font(tokens.font(tokens.font_weight_bold))
                                .text_color(tokens.text_secondary)
                                .child(password_label.to_uppercase()),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.0))
                                .child(auth.password_input.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .w_full()
                        .max_w(px(340.0))
                        .child(back)
                        .child(login),
                );
            if auth.provider == "cubicAuth" {
                let signup = div()
                    .id("ygg-signup")
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(21.0))
                    .py(px(8.4))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(tokens.accent)
                    .bg(tokens.bg_input)
                    .text_size(px(11.2))
                    .font(tokens.font(gpui::FontWeight(600.0)))
                    .text_color(tokens.accent)
                    .cursor_pointer()
                    .hover(|style| style.bg(tokens.surface_selected))
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                        let _ = open::that_detached("https://accounts.cubiclauncher.org/");
                    })
                    .child("Crear cuenta");
                form = form.child(div().w_full().max_w(px(340.0)).mt(px(8.0)).child(signup));
            }
            form.into_any_element()
        }
    };

    modal.render(tokens, window, container.child(body), None, None)
}
