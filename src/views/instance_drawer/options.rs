use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, div, px,
};

use crate::theme::Tokens;

use super::{
    DrawerButtonKind, InstanceDrawerHandlers, InstanceDrawerState, checkbox_row, drawer_button,
    field_label, hint_text,
};

pub(super) fn render(
    tokens: &Tokens,
    state: &InstanceDrawerState,
    handlers: &InstanceDrawerHandlers,
) -> AnyElement {
    let enabled = !(state.options_running || state.options_busy);
    let toggle_auto = handlers.on_options_auto_apply.clone();
    let apply_label = if state.options_busy {
        "Aplicando..."
    } else {
        "Aplicar ahora"
    };
    let apply_disabled = state.options_busy || state.options_running || !state.options_has_profile;

    let mut content = div()
        .flex()
        .flex_col()
        .w_full()
        .when(!enabled, |this| this.opacity(0.45))
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .mt(px(12.0))
                .child(field_label(tokens, "Perfil"))
                .child(
                    div()
                        .w_full()
                        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                            cx.stop_propagation();
                        })
                        .child(state.options_profile_select.clone()),
                ),
        )
        .child(
            div().mt(px(12.0)).child(checkbox_row(
                tokens,
                "instance-drawer-options-auto",
                "Aplicar automáticamente al lanzar",
                state.options_auto_apply,
                !enabled,
                move |next, window, cx| toggle_auto(next, window, cx),
            )),
        )
        .child(
            div().mt(px(8.0)).child(hint_text(
                tokens,
                "Reemplaza el options.txt de la instancia con el perfil cada vez que la lanzas. Los cambios que hagas dentro del juego se perderán.",
            )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .mt(px(14.0))
                .child(drawer_button(
                    tokens,
                    "instance-drawer-options-apply",
                    apply_label,
                    DrawerButtonKind::Action,
                    apply_disabled,
                    handlers.on_options_apply_now.clone(),
                ))
                .child(drawer_button(
                    tokens,
                    "instance-drawer-options-start-save",
                    "Guardar opciones actuales como perfil",
                    DrawerButtonKind::Action,
                    !enabled,
                    handlers.on_options_start_save.clone(),
                )),
        );

    if state.options_show_save_form {
        content = content.child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .mt(px(12.0))
                .child(field_label(tokens, "Nombre del nuevo perfil"))
                .child(
                    div()
                        .w_full()
                        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                            cx.stop_propagation();
                        })
                        .child(state.options_new_name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .mt(px(14.0))
                        .child(drawer_button(
                            tokens,
                            "instance-drawer-options-save-current",
                            "Crear perfil",
                            DrawerButtonKind::Action,
                            !enabled,
                            handlers.on_options_save_current.clone(),
                        ))
                        .child(drawer_button(
                            tokens,
                            "instance-drawer-options-cancel-save",
                            "Cancelar",
                            DrawerButtonKind::Action,
                            !enabled,
                            handlers.on_options_cancel_save.clone(),
                        )),
                ),
        );
    }

    content.into_any_element()
}
