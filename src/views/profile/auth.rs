use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, AppContext, Context, ElementId, Entity,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement,
    SharedString, Styled, Transformation, Window, div, percentage, px, svg,
};

use crate::components::Modal;
use crate::components::input::TextInput;
use crate::services::accounts;
use crate::services::tasks;
use crate::theme::Tokens;

use super::yggdrasil::YggdrasilAuth;
use super::{
    ButtonKind, ProfileView, USERNAME_PATTERN, brand_image, button_action, modal_header_logo,
    svg_icon, valid_username,
};

pub(super) enum AccountSetup {
    Offline(OfflineAuth),
    Microsoft(MicrosoftAuth),
    Yggdrasil(YggdrasilAuth),
}

pub(super) struct OfflineAuth {
    pub(super) input: Entity<TextInput>,
    pub(super) username: String,
    pub(super) saving: bool,
    pub(super) error: String,
}

impl OfflineAuth {
    pub(super) fn new(cx: &mut Context<ProfileView>, tokens: &Tokens) -> Self {
        let weak = cx.weak_entity();
        let input_tokens = *tokens;
        let input = cx.new(move |cx| {
            TextInput::new(cx, input_tokens, "account-offline-name", "Usuario", "").on_change(
                move |value, _window, cx| {
                    let value = value.to_string();
                    weak.update(cx, |view, cx| {
                        if let Some(AccountSetup::Offline(auth)) = &mut view.setup {
                            auth.username = value;
                            cx.notify();
                        }
                    })
                    .ok();
                },
            )
        });
        Self {
            input,
            username: String::new(),
            saving: false,
            error: String::new(),
        }
    }
}

pub(super) struct MicrosoftAuth {
    pub(super) seq: u64,
    pub(super) loading: bool,
    pub(super) error: Option<String>,
    pub(super) success: bool,
    pub(super) device_code: Option<(String, String)>,
    pub(super) code_copied: bool,
    pub(super) copy_token: u64,
    pub(super) attempt: u64,
}

impl MicrosoftAuth {
    pub(super) fn new(seq: u64) -> Self {
        Self {
            seq,
            loading: false,
            error: None,
            success: false,
            device_code: None,
            code_copied: false,
            copy_token: 0,
            attempt: 0,
        }
    }
}

pub(super) fn render_offline_modal(
    view: &ProfileView,
    window: &Window,
    cx: &mut Context<ProfileView>,
) -> AnyElement {
    let Some(AccountSetup::Offline(auth)) = view.setup.as_ref() else {
        return div().into_any_element();
    };
    let tokens = &view.tokens;
    let saving = auth.saving;
    let weak_close = cx.weak_entity();
    let modal = Modal::new("account-offline")
        .title("Offline")
        .close_disabled(saving)
        .on_close(move |_window, cx| {
            weak_close.update(cx, |view, cx| view.close_setup(cx)).ok();
        });
    let disabled = saving || auth.username.trim().is_empty();
    let submit = button_action(
        tokens,
        "account-offline-submit",
        ButtonKind::Primary,
        disabled,
        "Usar esta cuenta",
    )
    .w_full();
    let submit = if disabled {
        submit
    } else {
        submit.on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.submit_offline(window, cx);
            }),
        )
    };
    let mut form = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w_full()
        .min_w(px(0.0))
        .text_size(px(14.0))
        .text_color(tokens.text_primary)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "enter" {
                cx.stop_propagation();
                this.submit_offline(window, cx);
            }
        }))
        .child(
            div()
                .text_size(px(11.9))
                .text_color(tokens.text_primary)
                .child("Usuario"),
        )
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .when(saving, |this| this.opacity(0.5))
                .child(auth.input.clone()),
        );
    if !auth.error.is_empty() {
        form = form.child(
            div()
                .text_size(px(11.9))
                .line_height(px(17.85))
                .text_color(tokens.error)
                .child(auth.error.clone()),
        );
    }
    form = form.child(submit);
    modal.render(tokens, window, form, None, None)
}

impl ProfileView {
    pub(super) fn submit_offline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.setup {
            Some(AccountSetup::Offline(auth)) => {
                if auth.saving {
                    return;
                }
                auth.username.trim().to_string()
            }
            _ => return,
        };
        if name.is_empty() {
            return;
        }
        if !valid_username(&name) {
            if let Some(AccountSetup::Offline(auth)) = &mut self.setup {
                auth.error = USERNAME_PATTERN.to_string();
            }
            cx.notify();
            return;
        }
        if let Some(AccountSetup::Offline(auth)) = &mut self.setup {
            auth.saving = true;
            auth.error.clear();
        }
        cx.notify();
        let handle = tasks::spawn_blocking(move || accounts::add_offline(&name));
        cx.spawn_in(window, async move |this, cx| {
            let result = handle.await;
            this.update_in(cx, |view, window, cx| match result {
                Ok(Ok(snapshot)) => {
                    view.setup = None;
                    view.finish_setup_success(snapshot, window, cx);
                }
                Ok(Err(error)) => {
                    if let Some(AccountSetup::Offline(auth)) = &mut view.setup {
                        auth.saving = false;
                        auth.error = error;
                    }
                    cx.notify();
                }
                Err(error) => {
                    if let Some(AccountSetup::Offline(auth)) = &mut view.setup {
                        auth.saving = false;
                        auth.error = error.to_string();
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn start_microsoft_auth(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(AccountSetup::Microsoft(auth)) = &mut self.setup else {
            return;
        };
        auth.loading = true;
        auth.error = None;
        auth.success = false;
        auth.device_code = None;
        auth.code_copied = false;
        auth.copy_token = auth.copy_token.wrapping_add(1);
        auth.attempt = auth.attempt.wrapping_add(1);
        let attempt = auth.attempt;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let code_result = tasks::spawn_blocking(accounts::get_device_code).await;
            let code = match code_result {
                Ok(Ok(code)) => code,
                Ok(Err(error)) => {
                    this.update_in(cx, |view, _window, cx| {
                        if let Some(AccountSetup::Microsoft(auth)) = &mut view.setup
                            && auth.attempt == attempt
                        {
                            auth.loading = false;
                            auth.error = Some(error);
                        }
                        cx.notify();
                    })
                    .ok();
                    return;
                }
                Err(error) => {
                    let error = error.to_string();
                    this.update_in(cx, |view, _window, cx| {
                        if let Some(AccountSetup::Microsoft(auth)) = &mut view.setup
                            && auth.attempt == attempt
                        {
                            auth.loading = false;
                            auth.error = Some(error);
                        }
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            let accounts::DeviceCode {
                user_code,
                device_code,
                verification_uri,
                expires_in,
                interval,
            } = code;
            let still_current = this
                .update_in(cx, |view, _window, cx| {
                    if let Some(AccountSetup::Microsoft(auth)) = &mut view.setup
                        && auth.attempt == attempt
                    {
                        auth.device_code = Some((verification_uri, user_code));
                        cx.notify();
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false);
            if !still_current {
                return;
            }
            let auth_result = tasks::spawn(accounts::authenticate_with_device_code(
                device_code,
                interval,
                expires_in,
            ))
            .await;
            let outcome = match auth_result {
                Ok(Ok(snapshot)) => Ok(snapshot),
                Ok(Err(error)) => Err(error),
                Err(error) => Err(error.to_string()),
            };
            let success = this
                .update_in(cx, |view, window, cx| {
                    if !matches!(
                        &view.setup,
                        Some(AccountSetup::Microsoft(auth)) if auth.attempt == attempt
                    ) {
                        return false;
                    }
                    match outcome {
                        Ok(snapshot) => {
                            if let Some(AccountSetup::Microsoft(auth)) = &mut view.setup {
                                auth.loading = false;
                                auth.error = None;
                                auth.success = true;
                            }
                            view.finish_setup_success(snapshot, window, cx);
                            true
                        }
                        Err(error) => {
                            if let Some(AccountSetup::Microsoft(auth)) = &mut view.setup {
                                auth.loading = false;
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
                        Some(AccountSetup::Microsoft(auth))
                            if auth.attempt == attempt && auth.success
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

pub(super) fn render_microsoft_modal(
    view: &ProfileView,
    window: &Window,
    cx: &mut Context<ProfileView>,
) -> AnyElement {
    let Some(AccountSetup::Microsoft(auth)) = view.setup.as_ref() else {
        return div().into_any_element();
    };
    let tokens = &view.tokens;
    let weak_close = cx.weak_entity();
    let modal = Modal::new("account-microsoft")
        .title("Inicio de Sesión Microsoft")
        .on_close(move |_window, cx| {
            weak_close.update(cx, |view, cx| view.close_setup(cx)).ok();
        });
    let mut container = div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .text_center()
        .text_color(tokens.text_primary)
        .child(modal_header_logo(
            tokens,
            auth.seq,
            "auth-logo",
            brand_image("icons/brand/microsoft.svg", 48.0),
        ));

    if auth.loading {
        let subtitle = if auth.device_code.is_some() {
            "Para iniciar sesión con tu cuenta de Microsoft, copia el siguiente enlace e introduce el código que aparece a continuación:"
        } else {
            "Esperando autenticación..."
        };
        container = container.child(auth_loading(
            tokens,
            "Conectando con Microsoft...",
            Some(subtitle),
            "auth-loading",
        ));
        if let Some((uri, code)) = auth.device_code.as_ref() {
            let copied = auth.code_copied;
            let code_for_copy = code.clone();
            let code_box = div()
                .id("microsoft-device-code")
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .mt(px(14.0))
                .w_full()
                .max_w(px(340.0))
                .p(px(14.0))
                .rounded(tokens.radius)
                .border_1()
                .border_color(if copied { tokens.accent } else { tokens.border })
                .bg(tokens.bg_input)
                .cursor_pointer()
                .hover(|style| style.border_color(tokens.accent).bg(tokens.surface_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                            code_for_copy.clone(),
                        ));
                        let Some(AccountSetup::Microsoft(auth)) = &mut this.setup else {
                            return;
                        };
                        auth.code_copied = true;
                        auth.copy_token = auth.copy_token.wrapping_add(1);
                        let token = auth.copy_token;
                        cx.notify();
                        cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(Duration::from_secs(2)).await;
                            this.update(cx, |view, cx| {
                                if let Some(AccountSetup::Microsoft(auth)) = &mut view.setup
                                    && auth.copy_token == token
                                {
                                    auth.code_copied = false;
                                    cx.notify();
                                }
                            })
                            .ok();
                        })
                        .detach();
                    }),
                )
                .child(
                    div()
                        .text_size(px(11.9))
                        .text_color(tokens.text_secondary)
                        .child(uri.clone()),
                )
                .child(
                    div()
                        .text_size(px(25.2))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .child(code.clone()),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(if copied {
                            tokens.success
                        } else {
                            tokens.text_secondary
                        })
                        .child(if copied {
                            crate::services::i18n::t("userMenu.authModal.codeCopied")
                        } else {
                            crate::services::i18n::t("userMenu.authModal.copyCodeHint")
                        }),
                );
            container = container.child(code_box);
        }
    } else if let Some(error) = auth.error.as_ref() {
        let message = format!("Error al iniciar sesión: {error}");
        let retry = cx.listener(|this, _event: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            this.retry_microsoft_auth(window, cx);
        });
        container = container.child(auth_error_view(
            tokens,
            "Error de autenticación",
            &message,
            "auth-error",
            retry,
        ));
    } else if auth.success {
        container = container.child(auth_success_view(
            tokens,
            "¡Conectado!",
            "¡Sesión iniciada correctamente!",
            "auth-success",
        ));
    } else {
        container = container.child(auth_loading(
            tokens,
            "Conectando con Microsoft...",
            Some("Esperando autenticación..."),
            "auth-loading",
        ));
    }

    modal.render(tokens, window, container, None, None)
}

impl ProfileView {
    fn retry_microsoft_auth(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_microsoft_auth(window, cx);
    }
}

pub(super) fn state_fade(id: &'static str, content: AnyElement) -> AnyElement {
    div()
        .w_full()
        .child(content)
        .with_animation(
            ElementId::Name(SharedString::from(id)),
            Animation::new(Duration::from_millis(400))
                .with_easing(|t| crate::components::cubic_bezier(t, 0.25, 0.1, 0.25, 1.0)),
            |this, delta| {
                let t = delta.clamp(0.0, 1.0);
                this.opacity(t).relative().top(px(8.0 * (1.0 - t)))
            },
        )
        .into_any_element()
}

pub(super) fn auth_loading(
    tokens: &Tokens,
    title: &str,
    subtitle: Option<&str>,
    id: &'static str,
) -> AnyElement {
    let spinner = svg()
        .path("icons/ui/loader.svg")
        .size(px(32.0))
        .text_color(tokens.accent)
        .with_animation(
            ElementId::Name(SharedString::from("auth-spinner")),
            Animation::new(Duration::from_millis(700)).repeat_synced(),
            |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
        );
    let mut content = div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .child(div().mb(px(21.0)).child(spinner))
        .child(
            div()
                .text_size(px(16.8))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary)
                .mb(px(7.0))
                .child(title.to_string()),
        );
    if let Some(subtitle) = subtitle {
        content = content.child(
            div()
                .max_w(gpui::relative(0.8))
                .text_center()
                .text_size(px(11.9))
                .line_height(px(17.85))
                .text_color(tokens.text_secondary)
                .child(subtitle.to_string()),
        );
    }
    state_fade(id, content.into_any_element())
}

pub(super) fn auth_error_view(
    tokens: &Tokens,
    title: &str,
    message: &str,
    id: &'static str,
    on_retry: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let retry = div()
        .id(SharedString::from(format!("{id}-retry")))
        .flex()
        .items_center()
        .justify_center()
        .mt(px(21.0))
        .px(px(28.0))
        .py(px(9.1))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_input)
        .text_size(px(11.2))
        .font(tokens.font(gpui::FontWeight(600.0)))
        .text_color(tokens.text_primary)
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(tokens.surface_rgb.with_alpha(0.04))
                .text_color(tokens.text_primary)
                .border_color(tokens.text_muted)
        })
        .on_mouse_down(MouseButton::Left, on_retry)
        .child("Reintentar");
    let content = div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(64.0))
                .mb(px(21.0))
                .rounded_full()
                .bg(tokens.error_rgb.with_alpha(0.1))
                .child(svg_icon("icons/ui/error.svg", 32.0, tokens.error)),
        )
        .child(
            div()
                .text_size(px(16.8))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary)
                .mb(px(7.0))
                .child(title.to_string()),
        )
        .child(
            div()
                .max_w(gpui::relative(0.9))
                .text_center()
                .text_size(px(11.9))
                .line_height(px(17.85))
                .text_color(tokens.error)
                .child(message.to_string()),
        )
        .child(retry);
    state_fade(id, content.into_any_element())
}

pub(super) fn auth_success_view(
    tokens: &Tokens,
    title: &str,
    subtitle: &str,
    id: &'static str,
) -> AnyElement {
    let content = div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(64.0))
                .mb(px(21.0))
                .rounded_full()
                .bg(tokens.success_rgb.with_alpha(0.1))
                .child(svg_icon("icons/ui/check-circle.svg", 32.0, tokens.success)),
        )
        .child(
            div()
                .text_size(px(16.8))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary)
                .mb(px(7.0))
                .child(title.to_string()),
        )
        .child(
            div()
                .max_w(gpui::relative(0.8))
                .text_center()
                .text_size(px(11.9))
                .line_height(px(17.85))
                .text_color(tokens.text_secondary)
                .child(subtitle.to_string()),
        );
    state_fade(id, content.into_any_element())
}
