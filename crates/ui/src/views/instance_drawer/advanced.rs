use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Styled, Window, div, px,
};

use crate::components::input::TextInput;
use crate::theme::Tokens;

use super::{InstanceDrawerHandlers, InstanceDrawerState, checkbox_row, field_label};

fn stepper_button(
    tokens: &Tokens,
    id: SharedString,
    label: &'static str,
    enabled: bool,
    delta: f32,
    on_step: Rc<dyn Fn(f32, &mut Window, &mut App)>,
) -> AnyElement {
    let base = div()
        .id(id)
        .px(px(14.0))
        .py(px(8.0))
        .text_size(px(15.4))
        .line_height(px(15.4))
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.text_secondary)
        .child(label);
    if enabled {
        base.cursor_pointer()
            .hover(|style| style.text_color(tokens.text_primary))
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                on_step(delta, window, cx);
            })
            .into_any_element()
    } else {
        base.cursor_not_allowed().into_any_element()
    }
}

fn memory_stepper(
    tokens: &Tokens,
    id_prefix: &'static str,
    label: &'static str,
    input: Entity<TextInput>,
    enabled: bool,
    on_step: Rc<dyn Fn(f32, &mut Window, &mut App)>,
) -> AnyElement {
    let minus = stepper_button(
        tokens,
        SharedString::from(format!("{id_prefix}-minus")),
        "−",
        enabled,
        -0.5,
        on_step.clone(),
    );
    let plus = stepper_button(
        tokens,
        SharedString::from(format!("{id_prefix}-plus")),
        "+",
        enabled,
        0.5,
        on_step,
    );
    div()
        .flex()
        .flex_col()
        .min_w(px(0.0))
        .child(field_label(tokens, label))
        .child(
            div()
                .id(SharedString::from(id_prefix))
                .flex()
                .items_center()
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_input)
                .shadow(vec![tokens.shadow_inset.to_box_shadow()])
                .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                    cx.stop_propagation();
                })
                .child(minus)
                .child(div().flex_1().min_w(px(0.0)).child(input))
                .child(plus),
        )
        .into_any_element()
}

pub(super) fn render(
    tokens: &Tokens,
    state: &InstanceDrawerState,
    handlers: &InstanceDrawerHandlers,
) -> AnyElement {
    let enabled = state.use_overrides && !state.saving;
    let toggle_overrides = handlers.on_toggle_overrides.clone();

    let fields = div()
        .flex()
        .flex_col()
        .w_full()
        .when(!enabled, |this| this.opacity(0.45))
        .child(
            div()
                .w_full()
                .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                    cx.stop_propagation();
                })
                .child(state.java_select.clone()),
        )
        .child(
            div()
                .mt(px(8.0))
                .text_size(px(10.5))
                .text_color(tokens.text_secondary)
                .line_height(px(14.7))
                .child(
                    "Cubic elegirá la versión de Java recomendada para esta versión de Minecraft. Puede haber casos donde algunos mods sean incompatibles y requieran otra.",
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .mt(px(12.0))
                .child(field_label(tokens, "Argumentos JVM"))
                .child(
                    div()
                        .w_full()
                        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                            cx.stop_propagation();
                        })
                        .child(state.jvm_args.clone()),
                )
                .child(
                    div()
                        .mt(px(8.0))
                        .text_size(px(10.5))
                        .text_color(tokens.text_secondary)
                        .line_height(px(14.7))
                        .child(
                            "Argumentos JVM extra para esta instancia, se añaden después de los globales. Separa cada argumento con espacios o saltos de línea.",
                        ),
                ),
        )
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(15.0))
                .w_full()
                .mt(px(12.0))
                .child(memory_stepper(
                    tokens,
                    "instance-drawer-min-mem",
                    "Mínima (GB)",
                    state.min_mem.clone(),
                    enabled,
                    handlers.on_min_mem_step.clone(),
                ))
                .child(memory_stepper(
                    tokens,
                    "instance-drawer-max-mem",
                    "Máxima (GB)",
                    state.max_mem.clone(),
                    enabled,
                    handlers.on_max_mem_step.clone(),
                )),
        )
        .child(
            div()
                .mt(px(8.0))
                .px(px(4.0))
                .text_size(px(10.5))
                .text_color(tokens.text_muted)
                .line_height(px(15.75))
                .child(
                    "La memoria mínima es lo que Java reserva al inicio, la máxima es el límite que puede usar. Se usan dos valores para que Java pueda ajustar su uso entre ambos.",
                ),
        );

    div()
        .flex()
        .flex_col()
        .w_full()
        .child(div().mt(px(8.0)).mb(px(12.0)).child(checkbox_row(
            tokens,
            "instance-drawer-use-overrides",
            "Usar configuración personalizada",
            state.use_overrides,
            false,
            move |next, window, cx| toggle_overrides(next, window, cx),
        )))
        .child(fields)
        .into_any_element()
}
