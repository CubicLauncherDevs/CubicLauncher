use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, Styled,
    div, px, svg,
};

use crate::services::minecraft_jar::JarMod;
use crate::theme::Tokens;
use crate::views::instance_drawer::version_selector::{
    VersionSelectorHandlers, VersionSelectorState, render_version_selector,
};

use super::{
    DrawerButtonKind, InstanceDrawerHandlers, InstanceDrawerState, checkbox_box, drawer_button,
    hint_text,
};

fn jar_hint(tokens: &Tokens, text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(11.2))
        .text_color(tokens.text_muted)
        .line_height(px(16.8))
        .child(text)
}

fn jar_icon_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    icon: &'static str,
    disabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let button = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .px(px(6.0))
        .py(px(4.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .text_color(tokens.text_secondary)
        .child(
            svg()
                .path(icon)
                .size(px(16.0))
                .text_color(tokens.text_secondary),
        );
    if disabled {
        button.opacity(tokens.disabled_opacity).cursor_not_allowed()
    } else {
        button.cursor_pointer().hover(|style| {
            style
                .bg(tokens.surface_hover)
                .text_color(tokens.text_primary)
        })
    }
}

pub(super) fn render(
    tokens: &Tokens,
    state: &InstanceDrawerState,
    handlers: &InstanceDrawerHandlers,
) -> AnyElement {
    let warning = div()
        .w_full()
        .px(px(12.0))
        .py(px(10.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.warning)
        .bg(tokens.warning_rgb.with_alpha(0.1))
        .text_size(px(11.2))
        .text_color(tokens.warning)
        .line_height(px(16.8))
        .child(
            "Cambiar la versión o el cargador puede dañar la instalación y hacer que los mods dejen de funcionar.",
        );

    let version_selector = render_version_selector(
        VersionSelectorState {
            tokens,
            loader: state.loader,
            mc_version: state.mc_version,
            loader_version: state.loader_version,
            mc_select: state.mc_select,
            loader_select: state.loader_select,
            loading: state.versions_loading,
            compact: true,
            source_error: state.versions_error,
            hovered_loader: state.hovered_loader,
        },
        VersionSelectorHandlers {
            on_select_loader: handlers.on_select_loader.clone(),
            on_hover_loader: handlers.on_hover_loader.clone(),
        },
    );

    let can_repair = !state.mc_version.is_empty()
        && (state.loader == "vanilla" || !state.loader_version.is_empty());
    let repair_disabled = state.repairing || state.versions_loading || !can_repair;
    let repair_handler = handlers.on_repair.clone();
    let repair_base = div()
        .id("instance-drawer-repair")
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .px(px(12.0))
        .py(px(10.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .text_size(px(13.6))
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(tokens.text_primary)
        .shadow(vec![tokens.shadow_sm.to_box_shadow()])
        .child(if state.version_installed {
            crate::services::i18n::t("instanceEditor.repair")
        } else {
            crate::services::i18n::t("versionDownloader.downloadBtn")
        });
    let repair_button = if repair_disabled {
        repair_base
            .opacity(tokens.disabled_opacity)
            .cursor_not_allowed()
            .into_any_element()
    } else {
        repair_base
            .cursor_pointer()
            .hover(|style| style.bg(tokens.bg_item_active))
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                repair_handler(window, cx);
            })
            .into_any_element()
    };

    let mut repair_section = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .w_full()
        .child(repair_button);
    if state.version_installed {
        repair_section = repair_section.child(hint_text(
            tokens,
            "Esto reinstala el cargador de mods y la versión del juego.",
        ));
    }

    let installation = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .w_full()
        .child(warning)
        .child(version_selector)
        .child(repair_section);

    installation
        .child(jar_section(tokens, state, handlers))
        .into_any_element()
}

fn jar_section(
    tokens: &Tokens,
    state: &InstanceDrawerState,
    handlers: &InstanceDrawerHandlers,
) -> AnyElement {
    let running = state.instance_running;
    let loading = state.jar_loading;
    let working = state.jar_working;
    let config = state.jar_config;
    let disabled = loading || working || running || config.is_none();

    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w_full()
        .pt(px(16.0))
        .mt(px(16.0))
        .border_t_1()
        .border_color(tokens.border)
        .child(
            div()
                .text_size(px(12.6))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary)
                .child("Minecraft.jar"),
        )
        .child(jar_hint(
            tokens,
            "Agrega mods al contenido de minecraft.jar o selecciona un JAR completo personalizado para esta instancia.",
        ));

    if running {
        section = section.child(jar_hint(
            tokens,
            "Cierra Minecraft antes de modificar el JAR.",
        ));
    }
    if loading {
        section = section.child(
            div()
                .text_size(px(11.2))
                .line_height(px(16.8))
                .text_color(tokens.text_primary)
                .child("Cargando configuración del JAR…"),
        );
    }
    if let Some(error) = state.jar_error {
        section = section.child(
            div()
                .text_size(px(11.2))
                .line_height(px(16.8))
                .text_color(tokens.error)
                .child(error.to_string()),
        );
        if config.is_none() {
            section = section.child(drawer_button(
                tokens,
                "instance-drawer-jar-retry",
                "Reintentar",
                DrawerButtonKind::Action,
                loading,
                handlers.on_jar_retry.clone(),
            ));
        }
    }

    if let Some(cfg) = config {
        let badge_text = cfg
            .replacement
            .as_ref()
            .map(|replacement| replacement.name.to_string())
            .unwrap_or_else(|| "Original de la versión".to_string());
        let restore_disabled = disabled || cfg.replacement.is_none();
        let current_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .mr(px(8.0))
                            .flex_shrink_0()
                            .text_size(px(11.2))
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_primary)
                            .child("JAR base:"),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(tokens.radius_sm)
                            .border_1()
                            .border_color(tokens.border)
                            .bg(tokens.surface_selected)
                            .text_size(px(10.5))
                            .text_color(tokens.text_primary)
                            .child(badge_text),
                    ),
            )
            .child(div().flex_shrink_0().child(drawer_button(
                tokens,
                "instance-drawer-jar-restore",
                "Restaurar JAR original",
                DrawerButtonKind::DangerSmall,
                restore_disabled,
                handlers.on_jar_restore.clone(),
            )));
        section = section.child(current_row);
    }

    let action_bar = div()
        .flex()
        .flex_wrap()
        .gap(px(8.0))
        .w_full()
        .child(drawer_button(
            tokens,
            "instance-drawer-jar-add",
            "Agregar a Minecraft.jar",
            DrawerButtonKind::Primary,
            disabled,
            handlers.on_jar_add.clone(),
        ))
        .child(drawer_button(
            tokens,
            "instance-drawer-jar-replace",
            "Reemplazar Minecraft.jar",
            DrawerButtonKind::Secondary,
            disabled,
            handlers.on_jar_replace.clone(),
        ));
    section = section.child(action_bar);

    if let Some(cfg) = config {
        if !cfg.mods.is_empty() {
            section = section.child(
                div()
                    .mt(px(8.0))
                    .text_size(px(11.9))
                    .text_color(tokens.text_secondary)
                    .child(crate::services::i18n::t_params(
                        "minecraftJar.modsCount",
                        &[("count", &cfg.mods.len().to_string())],
                    )),
            );
            let rows = cfg
                .mods
                .iter()
                .enumerate()
                .map(|(index, item)| jar_mod_row(tokens, state, handlers, index, item, disabled))
                .collect::<Vec<_>>();
            section = section.child(div().flex().flex_col().w_full().children(rows));
        } else {
            section = section.child(jar_hint(tokens, "No hay mods agregados al JAR."));
        }
    }

    if working {
        section = section.child(
            div()
                .text_size(px(11.2))
                .line_height(px(16.8))
                .text_color(tokens.text_primary)
                .child("Guardando cambios del JAR…"),
        );
    }

    section.into_any_element()
}

fn jar_mod_row(
    tokens: &Tokens,
    state: &InstanceDrawerState,
    handlers: &InstanceDrawerHandlers,
    index: usize,
    item: &JarMod,
    disabled: bool,
) -> AnyElement {
    let last = state
        .jar_config
        .is_some_and(|config| index + 1 == config.mods.len());

    let toggle = handlers.on_jar_toggle.clone();
    let toggle_file = item.archive.file.clone();
    let next_enabled = !item.enabled;
    let left_base = div()
        .id(SharedString::from(format!(
            "instance-drawer-jar-mod-{index}"
        )))
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_1()
        .min_w(px(0.0))
        .child(checkbox_box(tokens, item.enabled, 16.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(11.2))
                .text_color(tokens.text_primary)
                .child(item.archive.name.to_string()),
        );
    let left = if disabled {
        left_base.opacity(tokens.disabled_opacity)
    } else {
        left_base
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                toggle(toggle_file.clone(), next_enabled, window, cx);
            })
    };

    let up_disabled = disabled || index == 0;
    let move_up = handlers.on_jar_move.clone();
    let up_file = item.archive.file.clone();
    let up = jar_icon_button(
        tokens,
        format!("instance-drawer-jar-up-{index}"),
        "icons/log/chevron-up.svg",
        up_disabled,
    )
    .when(!up_disabled, move |this| {
        this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            move_up(up_file.clone(), -1, window, cx);
        })
    });

    let down_disabled = disabled || last;
    let move_down = handlers.on_jar_move.clone();
    let down_file = item.archive.file.clone();
    let down = jar_icon_button(
        tokens,
        format!("instance-drawer-jar-down-{index}"),
        "icons/log/chevron-down.svg",
        down_disabled,
    )
    .when(!down_disabled, move |this| {
        this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            move_down(down_file.clone(), 1, window, cx);
        })
    });

    let remove_action = handlers.on_jar_remove.clone();
    let remove_file = item.archive.file.clone();
    let remove = jar_icon_button(
        tokens,
        format!("instance-drawer-jar-remove-{index}"),
        "icons/ui/trash.svg",
        disabled,
    )
    .when(!disabled, move |this| {
        this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            remove_action(remove_file.clone(), window, cx);
        })
    });

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .w_full()
        .py(px(8.0))
        .border_b_1()
        .border_color(tokens.border)
        .child(left)
        .child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(4.0))
                .flex_shrink_0()
                .child(up)
                .child(down)
                .child(remove),
        )
        .into_any_element()
}
